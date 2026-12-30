//! The service's folder, `%ProgramData%\MaTools`, kept to the service.
//!
//! Windows lets every user add files under `%ProgramData%`, and the service
//! acts on what it finds in its own folder (which servers to start, whose
//! rights they have). So before the service reads anything there, it makes
//! sure that only SYSTEM and administrators can write in it, and sets aside
//! whatever somebody else put there. Users can read the settings and the
//! logs, but not `data\private`, which holds passwords and keys.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetSecurityInfo,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, GetFileInformationByHandle,
};
use windows::core::{BOOL, PCWSTR};

use super::users::{ADMINISTRATORS, SYSTEM, sid_text};

/// Full access for SYSTEM and Administrators, reading for users; nothing
/// inherited from `%ProgramData%`.
const READABLE: &str = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";
/// SYSTEM and Administrators only.
const PRIVATE: &str = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

const READ_ATTRIBUTES: u32 = 0x80;
const READ_CONTROL: u32 = 0x2_0000;
const WRITE_DAC: u32 = 0x4_0000;
/// Opens a folder, and a link itself rather than where it leads.
const FOLDER_OR_LINK: u32 = 0x0200_0000 | 0x0020_0000;
const REPARSE_POINT: u32 = 0x400;

/// Set if the folder couldn't be secured: then nothing in it is used.
static UNSAFE: AtomicBool = AtomicBool::new(false);

/// `%ProgramData%\MaTools`.
fn top() -> PathBuf {
    let program_data = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(program_data).join("MaTools")
}

pub(super) fn data() -> PathBuf {
    top().join("data")
}

/// Where passwords and keys are kept.
pub(super) fn private() -> PathBuf {
    data().join("private")
}

/// Fails if the folder couldn't be secured.
pub(super) fn usable() -> io::Result<()> {
    if UNSAFE.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the MaTools data folder could not be secured, so it is not used",
        ));
    }
    Ok(())
}

/// Secures the folder. To call as the service (or the setup program, as an
/// administrator) starts, before anything in it is read or written. What
/// was set aside is returned, for the log.
pub fn secure() -> io::Result<Vec<PathBuf>> {
    let result = secure_at(&top());
    UNSAFE.store(result.is_err(), Ordering::Relaxed);
    result
}

fn secure_at(top: &Path) -> io::Result<Vec<PathBuf>> {
    let mut aside = Vec::new();
    // From the outside in: once a folder is locked, nobody can swap what is
    // in it.
    for (folder, access) in [
        (top.to_path_buf(), READABLE),
        (top.join("data"), READABLE),
        (top.join("data").join("private"), PRIVATE),
        (top.join("logs"), READABLE),
    ] {
        lock(&folder, access, &mut aside)?;
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            let already = path.extension().is_some_and(|e| e == ASIDE);
            if !already && !trusted(&path).unwrap_or(false) {
                aside.push(set_aside(&path)?);
            }
        }
    }
    Ok(aside)
}

/// Makes `folder`, or takes over the one there, with `access`.
fn lock(folder: &Path, access: &str, aside: &mut Vec<PathBuf>) -> io::Result<()> {
    let descriptor = Descriptor::new(access)?;
    for _ in 0..3 {
        match create(folder, &descriptor) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        if trusted(folder).unwrap_or(false) && folder.is_dir() {
            return descriptor.apply(folder);
        }
        // Somebody else made it: start with one of our own.
        aside.push(set_aside(folder)?);
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{} keeps being replaced", folder.display()),
    ))
}

const ASIDE: &str = "refused";

fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let to = path.with_file_name(format!("{name}.{stamp}.{ASIDE}"));
    std::fs::rename(path, &to)?;
    Ok(to)
}

/// Whether SYSTEM or an administrator (elevated) made `path`, and it is no
/// link of any kind to somewhere else.
fn trusted(path: &Path) -> io::Result<bool> {
    let file = std::fs::OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | READ_CONTROL)
        .custom_flags(FOLDER_OR_LINK)
        .open(path)?;
    let metadata = file.metadata()?;
    if metadata.file_attributes() & REPARSE_POINT != 0 {
        return Ok(false);
    }
    let handle = HANDLE(file.as_raw_handle());
    if metadata.is_file() {
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: an open file and a buffer of the right type.
        unsafe { GetFileInformationByHandle(handle, &mut information) }?;
        if information.nNumberOfLinks != 1 {
            return Ok(false);
        }
    }
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `owner` points into `descriptor`, freed below.
    unsafe {
        GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let sid = sid_text(owner);
        LocalFree(Some(HLOCAL(descriptor.0)));
        let sid = sid?;
        Ok(sid == SYSTEM || sid == ADMINISTRATORS)
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn create(folder: &Path, descriptor: &Descriptor) -> io::Result<()> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0.0,
        bInheritHandle: false.into(),
    };
    let path = wide(folder);
    // SAFETY: both outlive the call.
    if unsafe { CreateDirectoryW(PCWSTR(path.as_ptr()), Some(&attributes)) }.is_err() {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A security descriptor made from its text; freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion in `new`.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

impl Descriptor {
    fn new(sddl: &str) -> io::Result<Descriptor> {
        let text: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `text` is NUL-terminated.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        Ok(Descriptor(descriptor))
    }

    /// Gives `folder`, and what is in it, this access.
    fn apply(&self, folder: &Path) -> io::Result<()> {
        let mut present = BOOL::default();
        let mut defaulted = BOOL::default();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: `dacl` points into the descriptor, which outlives its use.
        unsafe { GetSecurityDescriptorDacl(self.0, &mut present, &mut dacl, &mut defaulted) }?;
        let handle = std::fs::OpenOptions::new()
            .access_mode(READ_ATTRIBUTES | READ_CONTROL | WRITE_DAC)
            .custom_flags(FOLDER_OR_LINK)
            .open(folder)?;
        // SAFETY: an open folder and a valid list.
        unsafe {
            SetSecurityInfo(
                HANDLE(handle.as_raw_handle()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(dacl),
                None,
            )
        }
        .ok()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs an administrator"]
    fn only_administrators_can_write_and_what_others_put_there_is_set_aside() {
        let top = std::env::temp_dir().join(format!("matools-secure-{}", std::process::id()));
        let data = top.join("data");
        std::fs::create_dir_all(&data).unwrap();
        for name in ["ours.json", "planted.json", "linked.json"] {
            std::fs::write(data.join(name), "{}").unwrap();
        }
        let elsewhere = top.with_extension("elsewhere");
        std::fs::write(&elsewhere, "theirs").unwrap();
        std::fs::remove_file(data.join("linked.json")).unwrap();
        std::fs::hard_link(&elsewhere, data.join("linked.json")).unwrap();
        let icacls = |arguments: &[&str]| {
            assert!(
                std::process::Command::new(crate::windows::system_tool("icacls"))
                    .args(arguments)
                    .output()
                    .unwrap()
                    .status
                    .success(),
                "{arguments:?}"
            )
        };
        let text = |path: &Path| path.to_string_lossy().into_owned();
        icacls(&[&text(&top), "/setowner", "*S-1-5-32-544", "/T"]);
        icacls(&[&text(&data.join("planted.json")), "/setowner", "*S-1-5-19"]);

        let aside = secure_at(&top).unwrap();
        let again = secure_at(&top).unwrap();

        let left: Vec<String> = std::fs::read_dir(&data)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with(ASIDE))
            .collect();
        let access = |path: &Path| {
            let output = std::process::Command::new(crate::windows::system_tool("icacls"))
                .arg(path)
                .args(["/save", &text(&top.with_extension("acl"))])
                .output()
                .unwrap();
            assert!(output.status.success());
            let bytes = std::fs::read(top.with_extension("acl")).unwrap();
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            String::from_utf16_lossy(&units)
        };
        let ours = access(&data.join("ours.json"));
        let private = access(&data.join("private"));
        let _ = std::fs::remove_file(top.with_extension("acl"));
        std::fs::remove_dir_all(&top).unwrap();
        std::fs::remove_file(&elsewhere).unwrap();

        assert_eq!(aside.len(), 2, "{aside:?}");
        assert!(again.is_empty(), "{again:?}");
        assert_eq!(
            {
                let mut left = left;
                left.sort();
                left
            },
            ["ours.json", "private"]
        );
        assert!(ours.contains("0x1200a9;;;BU"), "users read: {ours}");
        assert_eq!(ours.matches(";;;BU").count(), 1, "and no more: {ours}");
        assert!(!private.contains(";;;BU"), "{private}");
    }
}

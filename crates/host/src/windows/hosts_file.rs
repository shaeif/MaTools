use std::io;
use std::path::{Path, PathBuf};

use super::{WindowsHost, elevated};
use crate::elevation::{Script, quote, system_program};
use crate::hosts_file::BACKUP_NAME;
use crate::{Fixes, HostsFile};

fn folder() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join(r"System32\drivers\etc")
}

/// Saves with one prompt. The new contents wait in a file the elevated
/// script reads: it writes them only if they are, byte for byte, what was
/// asked (their SHA-256 is part of the script), so a program that swaps the
/// file meanwhile changes nothing.
pub(super) fn save_asking(
    folder: &Path,
    after: &[u8],
    flush_dns: bool,
) -> io::Result<Option<bool>> {
    let program_data = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let waiting =
        PathBuf::from(program_data).join(format!("MaTools-hosts-{}.tmp", std::process::id()));
    std::fs::write(&waiting, after)?;
    let hosts = folder.join("hosts");
    let mut script = Script::new();
    script.step(
        "saving the hosts file",
        format!(
            "$b=[IO.File]::ReadAllBytes({waiting});\
             $h=[BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($b));\
             if($h -ne '{hash}'){{throw 'changed'}};\
             [IO.File]::Copy({hosts},{backup},$true);[IO.File]::WriteAllBytes({hosts},$b)",
            waiting = quote(&waiting.to_string_lossy()),
            hash = sha256(after)?,
            hosts = quote(&hosts.to_string_lossy()),
            backup = quote(&folder.join(BACKUP_NAME).to_string_lossy()),
        ),
    );
    if flush_dns {
        // The file is saved by now: a cache that stays isn't a failure.
        script.step(
            "flushing the DNS cache",
            format!(
                "$o=& {} /flushdns;if($LASTEXITCODE -ne 0){{exit {NOT_FLUSHED}}}",
                system_program("ipconfig")
            ),
        );
    }
    let code = elevated::run_for_code(&script);
    let _ = std::fs::remove_file(&waiting);
    match code? {
        NOT_FLUSHED => Ok(Some(false)),
        code => script.outcome(code).map(|()| flush_dns.then_some(true)),
    }
}

/// Exit code for a hosts file saved without the DNS cache being emptied.
const NOT_FLUSHED: u32 = 50;

/// SHA-256 as .NET's `BitConverter` writes it: `AB-CD-…`.
fn sha256(bytes: &[u8]) -> io::Result<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut hash = [0u8; 32];
    // SAFETY: plain buffers; the handle is one of Windows' own.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) }
        .ok()
        .map_err(io::Error::other)?;
    Ok(hash.map(|b| format!("{b:02X}")).join("-"))
}

impl HostsFile for WindowsHost {
    fn save_hosts(&self, before: &[u8], after: &[u8], flush_dns: bool) -> io::Result<Option<bool>> {
        if self.asks {
            return save_asking(&folder(), after, flush_dns);
        }
        self.back_up_hosts(before)?;
        self.write_hosts(after)?;
        Ok(flush_dns.then(|| self.flush_dns().is_ok()))
    }

    fn read_hosts(&self) -> io::Result<Vec<u8>> {
        std::fs::read(folder().join("hosts"))
    }

    fn back_up_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(folder().join(BACKUP_NAME), bytes)
    }

    fn write_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(folder().join("hosts"), bytes)
    }
}

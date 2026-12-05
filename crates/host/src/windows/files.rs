use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::WindowsHost;
use crate::Files;
use crate::files::{FileInfo, FolderEntry, NewFile};

impl Files for WindowsHost {
    fn append_to_file(&self, folder: &Path, name: &str, data: &[u8]) -> io::Result<u64> {
        std::fs::create_dir_all(folder)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join(name))?;
        file.write_all(data)?;
        Ok(file.metadata()?.len())
    }

    fn list_files(&self, folder: &Path) -> io::Result<Vec<FileInfo>> {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            let metadata = entry.metadata()?;
            if metadata.is_file() {
                files.push(FileInfo {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    size: metadata.len(),
                    modified: metadata.modified()?,
                });
            }
        }
        Ok(files)
    }

    fn remove_file(&self, folder: &Path, name: &str) -> io::Result<()> {
        match std::fs::remove_file(folder.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
    fn folder_exists(&self, folder: &Path) -> bool {
        folder.is_dir()
    }

    fn resolve_folder(&self, folder: &Path) -> io::Result<PathBuf> {
        let resolved = folder.canonicalize()?;
        if !resolved.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(resolved)
    }

    fn system_folder(&self, folder: &Path) -> bool {
        let folder = comparable(&resolved_as_far_as_possible(folder));
        system_folders().iter().any(|system| {
            let system = comparable(&resolved_as_far_as_possible(system));
            overlaps(&folder, &system)
        })
    }

    fn open_file(
        &self,
        root: &Path,
        parts: &[String],
    ) -> io::Result<(Box<dyn io::Read + Send>, u64)> {
        let path = join(root, parts)?;
        // Links or junctions could still lead out of the root.
        inside(root, &path.canonicalize()?)?;
        let file = std::fs::File::open(&path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok((Box::new(io::BufReader::new(file)), metadata.len()))
    }

    fn create_file(
        &self,
        root: &Path,
        parts: &[String],
        overwrite: bool,
    ) -> io::Result<Box<dyn NewFile>> {
        let (name, folders) = parts
            .split_last()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        // One folder at a time, each checked before going deeper, so a link
        // or junction can't lead to folders being made outside the root.
        let mut folder = root.to_path_buf();
        inside(root, &folder.canonicalize()?)?;
        for part in folders {
            folder.push(part);
            if !folder.exists() {
                std::fs::create_dir(&folder)?;
            }
            inside(root, &folder.canonicalize()?)?;
        }
        let path = folder.join(name);
        if !overwrite && path.exists() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let (temp, file) = temporary(&folder, name)?;
        Ok(Box::new(WindowsNewFile {
            file: Some(io::BufWriter::new(file)),
            temp,
            path,
            overwrite,
        }))
    }

    fn list_folder(&self, root: &Path, parts: &[String]) -> io::Result<Vec<FolderEntry>> {
        let folder = parts
            .iter()
            .fold(root.to_path_buf(), |path, part| path.join(part));
        let canonical = folder.canonicalize()?;
        inside(root, &canonical)?;
        if !canonical.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&canonical)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_temporary(&name) {
                continue;
            }
            // Through links, as opening them does.
            let Ok(metadata) = std::fs::metadata(entry.path()) else {
                continue;
            };
            entries.push(FolderEntry {
                name,
                folder: metadata.is_dir(),
                size: if metadata.is_dir() { 0 } else { metadata.len() },
                modified: metadata.modified()?,
            });
        }
        Ok(entries)
    }

    fn make_folder(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        // One folder at a time, each checked, as in `create_file`.
        let mut folder = root.to_path_buf();
        inside(root, &folder.canonicalize()?)?;
        for part in parts {
            folder.push(part);
            if !folder.exists() {
                std::fs::create_dir(&folder)?;
            } else if !folder.is_dir() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            inside(root, &folder.canonicalize()?)?;
        }
        Ok(())
    }

    fn delete_file(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        let path = join(root, parts)?;
        let canonical = path.canonicalize()?;
        inside(root, &canonical)?;
        if !canonical.is_file() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        std::fs::remove_file(&path)
    }

    fn rename(
        &self,
        root: &Path,
        from: &[String],
        to: &[String],
        overwrite: bool,
    ) -> io::Result<()> {
        let source = join(root, from)?;
        inside(root, &source.canonicalize()?)?;
        let target = join(root, to)?;
        let folder = target
            .parent()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        inside(root, &folder.canonicalize()?)?;
        if target.exists() && (!overwrite || target.is_dir() || source.is_dir()) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        // Replaces a file already there, in one step.
        std::fs::rename(&source, &target)
    }
}

/// Whether `name` is a file still being written (see [`temporary`]).
fn is_temporary(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".part")
}

/// A new, empty file next to where `name` goes, named so it can't be
/// mistaken for it: `.name.<n>.part`.
fn temporary(folder: &Path, name: &str) -> io::Result<(PathBuf, std::fs::File)> {
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or_default();
    for n in start..start.saturating_add(100) {
        let temp = folder.join(format!(".{name}.{n}.part"));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// See [`NewFile`]: written to a temporary file, renamed into place when
/// kept, deleted when dropped.
struct WindowsNewFile {
    file: Option<io::BufWriter<std::fs::File>>,
    temp: PathBuf,
    path: PathBuf,
    overwrite: bool,
}

impl WindowsNewFile {
    fn file(&mut self) -> io::Result<&mut io::BufWriter<std::fs::File>> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

impl Write for WindowsNewFile {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file()?.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file()?.flush()
    }
}

impl NewFile for WindowsNewFile {
    fn keep(mut self: Box<Self>) -> io::Result<()> {
        let file = self.file.take().expect("not kept yet");
        file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        if !self.overwrite && self.path.exists() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        // Replaces a file (or a link) already there, in one step.
        std::fs::rename(&self.temp, &self.path)
    }
}

impl Drop for WindowsNewFile {
    fn drop(&mut self) {
        self.file = None;
        // Gone already if kept.
        let _ = std::fs::remove_file(&self.temp);
    }
}

fn join(root: &Path, parts: &[String]) -> io::Result<std::path::PathBuf> {
    if parts.is_empty() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    Ok(parts
        .iter()
        .fold(root.to_path_buf(), |path, part| path.join(part)))
}

/// Fails unless `path` (canonical) is in `root`. A root resolved earlier
/// ([`Files::resolve_folder`]) must still resolve to itself: one that has
/// since been replaced by a link is refused.
fn inside(root: &Path, path: &Path) -> io::Result<()> {
    let resolved = root.canonicalize()?;
    let pinned = root.as_os_str().to_string_lossy().starts_with(r"\\?\");
    if (pinned && resolved != root) || !path.starts_with(&resolved) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(())
}

/// Windows' own folders: Windows, Program Files (both) and ProgramData.
fn system_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect();
    folders.extend(
        [
            r"C:\Windows",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\ProgramData",
        ]
        .map(PathBuf::from),
    );
    folders
}

/// `path` with links followed as far as it exists; the rest as written.
fn resolved_as_far_as_possible(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(resolved) = existing.canonicalize() {
            return rest
                .iter()
                .rev()
                .fold(resolved, |path: PathBuf, part| path.join(part));
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Lower case, without `\\?\` and a trailing `\`, for comparing.
fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase();
    let text = match text.strip_prefix(r"\\?\unc\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    };
    text.trim_end_matches('\\').to_string()
}

/// Whether one of two comparable paths is the other or inside it.
fn overlaps(a: &str, b: &str) -> bool {
    let inside = |path: &str, folder: &str| {
        path == folder
            || path
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('\\'))
    };
    inside(a, b) || inside(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_lists_and_removes_files() {
        let folder = std::env::temp_dir().join(format!("matools-files-{}", std::process::id()));
        let host = WindowsHost::new();

        assert_eq!(host.list_files(&folder).unwrap(), vec![], "no folder yet");
        assert_eq!(
            host.append_to_file(&folder, "a.log", b"one\r\n").unwrap(),
            5
        );
        assert_eq!(
            host.append_to_file(&folder, "a.log", b"two\r\n").unwrap(),
            10
        );
        assert_eq!(
            std::fs::read(folder.join("a.log")).unwrap(),
            b"one\r\ntwo\r\n"
        );
        let listed = host.list_files(&folder).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].name.as_str(), listed[0].size), ("a.log", 10));

        host.remove_file(&folder, "a.log").unwrap();
        host.remove_file(&folder, "a.log").unwrap();
        assert!(host.list_files(&folder).unwrap().is_empty());
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn reads_and_writes_files_under_a_root_only() {
        let root = std::env::temp_dir().join(format!("matools-root-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let host = WindowsHost::new();
        let parts = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        let mut file = host
            .create_file(&root, &parts(&["cfg", "a.txt"]), false)
            .unwrap();
        file.write_all(b"hello").unwrap();
        file.keep().unwrap();
        let (mut reader, size) = host.open_file(&root, &parts(&["cfg", "a.txt"])).unwrap();
        let mut read = String::new();
        io::Read::read_to_string(&mut reader, &mut read).unwrap();
        drop(reader);

        assert_eq!((read.as_str(), size), ("hello", 5));
        assert_eq!(
            host.create_file(&root, &parts(&["cfg", "a.txt"]), false)
                .err()
                .map(|e| e.kind()),
            Some(io::ErrorKind::AlreadyExists)
        );
        // Replacing: the old file stays until the new one is kept.
        let mut file = host
            .create_file(&root, &parts(&["cfg", "a.txt"]), true)
            .unwrap();
        file.write_all(b"half").unwrap();
        drop(file);
        assert_eq!(
            std::fs::read(root.join("cfg").join("a.txt")).unwrap(),
            b"hello"
        );
        let mut file = host
            .create_file(&root, &parts(&["cfg", "a.txt"]), true)
            .unwrap();
        file.write_all(b"new").unwrap();
        file.keep().unwrap();
        assert_eq!(
            std::fs::read(root.join("cfg").join("a.txt")).unwrap(),
            b"new"
        );
        assert_eq!(
            std::fs::read_dir(root.join("cfg")).unwrap().count(),
            1,
            "no temporary files left"
        );
        assert_eq!(
            host.open_file(&root, &parts(&["missing"]))
                .err()
                .map(|e| e.kind()),
            Some(io::ErrorKind::NotFound)
        );
        assert!(host.folder_exists(&root));
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!host.folder_exists(&root));
    }

    #[test]
    fn lists_makes_renames_and_deletes_under_a_root() {
        let root = std::env::temp_dir().join(format!("matools-browse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let host = WindowsHost::new();
        let parts = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        host.make_folder(&root, &parts(&["cfg", "old"])).unwrap();
        host.make_folder(&root, &parts(&["cfg"])).unwrap();
        std::fs::write(root.join("cfg").join("a.txt"), b"hello").unwrap();
        std::fs::write(root.join("cfg").join(".b.txt.7.part"), b"half").unwrap();

        let mut listed = host.list_folder(&root, &parts(&["cfg"])).unwrap();
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = listed
            .iter()
            .map(|e| (e.name.as_str(), e.folder, e.size))
            .collect();
        assert_eq!(names, vec![("a.txt", false, 5), ("old", true, 0)]);
        assert_eq!(host.list_folder(&root, &[]).unwrap().len(), 1);
        assert_eq!(
            host.list_folder(&root, &parts(&["missing"]))
                .err()
                .map(|e| e.kind()),
            Some(io::ErrorKind::NotFound)
        );

        std::fs::write(root.join("cfg").join("b.txt"), b"bee").unwrap();
        assert_eq!(
            host.rename(
                &root,
                &parts(&["cfg", "b.txt"]),
                &parts(&["cfg", "a.txt"]),
                false
            )
            .err()
            .map(|e| e.kind()),
            Some(io::ErrorKind::AlreadyExists)
        );
        host.rename(
            &root,
            &parts(&["cfg", "b.txt"]),
            &parts(&["cfg", "a.txt"]),
            true,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(root.join("cfg").join("a.txt")).unwrap(),
            b"bee"
        );
        host.rename(
            &root,
            &parts(&["cfg", "a.txt"]),
            &parts(&["moved.txt"]),
            false,
        )
        .unwrap();
        host.delete_file(&root, &parts(&["moved.txt"])).unwrap();
        assert_eq!(
            host.delete_file(&root, &parts(&["moved.txt"]))
                .err()
                .map(|e| e.kind()),
            Some(io::ErrorKind::NotFound)
        );
        assert_eq!(
            host.delete_file(&root, &parts(&["cfg"]))
                .err()
                .map(|e| e.kind()),
            Some(io::ErrorKind::NotFound),
            "folders aren't deleted"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn windows_own_folders_and_what_holds_them_are_system_folders() {
        let host = WindowsHost::new();
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let drive = windows.ancestors().last().unwrap().to_path_buf();

        assert!(host.system_folder(&windows));
        assert!(host.system_folder(&windows.join("System32")));
        assert!(host.system_folder(&windows.join("not-there").join("deeper")));
        assert!(host.system_folder(&drive), "{drive:?} holds Windows");
        assert!(host.system_folder(Path::new(r"c:\program files\")));
        assert!(host.system_folder(Path::new(r"C:\ProgramData\MaTools")));
        assert!(!host.system_folder(Path::new(r"C:\TFTP")));
        assert!(!host.system_folder(Path::new(r"C:\Windows-files")));
        assert!(!host.system_folder(&std::env::temp_dir()));
    }

    #[test]
    fn a_junction_to_a_system_folder_is_a_system_folder() {
        let base = std::env::temp_dir().join(format!("matools-sys-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let link = base.join("win");
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(std::env::var_os("SystemRoot").unwrap())
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let host = WindowsHost::new();

        let system = host.system_folder(&link.join("System32"));

        std::fs::remove_dir(&link).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
        assert!(system);
    }

    #[test]
    fn a_resolved_root_replaced_by_a_junction_is_refused() {
        let base = std::env::temp_dir().join(format!("matools-pin-{}", std::process::id()));
        let root = base.join("root");
        let elsewhere = base.join("elsewhere");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("a.txt"), b"secret").unwrap();
        let host = WindowsHost::new();
        let pinned = host.resolve_folder(&root).unwrap();
        let parts = vec!["a.txt".to_string()];
        std::fs::write(root.join("a.txt"), b"mine").unwrap();
        assert!(host.open_file(&pinned, &parts).is_ok());

        std::fs::remove_dir_all(&root).unwrap();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&root)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let opened = host.open_file(&pinned, &parts).err().map(|e| e.kind());

        std::fs::remove_dir(&root).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(opened, Some(io::ErrorKind::PermissionDenied));
        assert_eq!(
            host.resolve_folder(&base).err().map(|e| e.kind()),
            Some(io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn a_junction_out_of_the_root_is_refused_before_any_folder_is_made() {
        let base = std::env::temp_dir().join(format!("matools-junction-{}", std::process::id()));
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(root.join("link"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let host = WindowsHost::new();
        let parts: Vec<String> = ["link", "deeper", "a.txt"].map(String::from).to_vec();

        let result = host.create_file(&root, &parts, false);

        assert_eq!(
            result.err().map(|e| e.kind()),
            Some(io::ErrorKind::PermissionDenied)
        );
        assert!(!outside.join("deeper").exists());
        std::fs::remove_dir(root.join("link")).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
    }
}

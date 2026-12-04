use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use super::WindowsHost;
use crate::Files;
use crate::files::FileInfo;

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
    ) -> io::Result<Box<dyn io::Write + Send>> {
        let path = join(root, parts)?;
        let folder = path
            .parent()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        std::fs::create_dir_all(folder)?;
        inside(root, &folder.canonicalize()?)?;
        let mut options = OpenOptions::new();
        options.write(true);
        if overwrite {
            options.create(true).truncate(true);
        } else {
            options.create_new(true);
        }
        Ok(Box::new(io::BufWriter::new(options.open(&path)?)))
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

/// Fails unless `path` (canonical) is in `root`.
fn inside(root: &Path, path: &Path) -> io::Result<()> {
    if path.starts_with(root.canonicalize()?) {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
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
        drop(file);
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
        assert!(
            host.create_file(&root, &parts(&["cfg", "a.txt"]), true)
                .is_ok()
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
}

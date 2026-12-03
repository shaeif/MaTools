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
}

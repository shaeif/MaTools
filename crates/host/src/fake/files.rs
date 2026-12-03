use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::FakeHost;
use crate::Files;
use crate::files::FileInfo;

impl Files for FakeHost {
    fn append_to_file(&self, folder: &Path, name: &str, data: &[u8]) -> io::Result<u64> {
        let mut state = self.state();
        if state.read_only_folders.iter().any(|f| f == folder) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let now = state.now;
        let file = state
            .files
            .entry(folder.to_path_buf())
            .or_default()
            .entry(name.to_string())
            .or_insert_with(|| (Vec::new(), now));
        file.0.extend_from_slice(data);
        file.1 = now;
        Ok(file.0.len() as u64)
    }

    fn list_files(&self, folder: &Path) -> io::Result<Vec<FileInfo>> {
        Ok(self
            .state()
            .files
            .get(folder)
            .map(|files| {
                files
                    .iter()
                    .map(|(name, (contents, modified))| FileInfo {
                        name: name.clone(),
                        size: contents.len() as u64,
                        modified: *modified,
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn remove_file(&self, folder: &Path, name: &str) -> io::Result<()> {
        if let Some(files) = self.state().files.get_mut(folder) {
            files.remove(name);
        }
        Ok(())
    }
}

impl FakeHost {
    /// Puts a file in a folder, last written at `modified`.
    pub fn set_file(
        &self,
        folder: impl Into<PathBuf>,
        name: &str,
        contents: &[u8],
        modified: SystemTime,
    ) {
        self.state()
            .files
            .entry(folder.into())
            .or_default()
            .insert(name.to_string(), (contents.to_vec(), modified));
    }

    /// The contents of a file, if it exists.
    pub fn file(&self, folder: impl AsRef<Path>, name: &str) -> Option<Vec<u8>> {
        self.state()
            .files
            .get(folder.as_ref())
            .and_then(|files| files.get(name))
            .map(|(contents, _)| contents.clone())
    }

    /// The names of the files in a folder, sorted.
    pub fn file_names(&self, folder: impl AsRef<Path>) -> Vec<String> {
        self.state()
            .files
            .get(folder.as_ref())
            .map(|files| files.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Writing to this folder fails from now on.
    pub fn set_folder_read_only(&self, folder: impl Into<PathBuf>) {
        self.state().read_only_folders.push(folder.into());
    }
}

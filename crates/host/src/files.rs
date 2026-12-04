//! Files in folders the technician chooses (saved syslog messages, the
//! TFTP Server's root folder).
//! Paths are as typed on Windows, e.g. `C:\Logs\Syslog`.

use std::io;
use std::path::Path;
use std::time::SystemTime;

/// A file in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    /// When it was last written.
    pub modified: SystemTime,
}

pub trait Files {
    /// Adds `data` to the end of `name` in `folder`, creating both if
    /// needed. Returns the file's size afterwards.
    fn append_to_file(&self, folder: &Path, name: &str, data: &[u8]) -> io::Result<u64>;

    /// The files directly in `folder` (not its subfolders); none if the
    /// folder doesn't exist.
    fn list_files(&self, folder: &Path) -> io::Result<Vec<FileInfo>>;

    /// Deletes `name` in `folder`. A file that is already gone is fine.
    fn remove_file(&self, folder: &Path, name: &str) -> io::Result<()>;

    /// Whether `folder` exists.
    fn folder_exists(&self, folder: &Path) -> bool;

    /// Opens the file at `parts` (folder names, then the file name, each
    /// already checked) under `root` for reading: the file and its size.
    /// Fails with [`io::ErrorKind::NotFound`] if it doesn't exist and
    /// [`io::ErrorKind::PermissionDenied`] if it leads outside `root`.
    fn open_file(
        &self,
        root: &Path,
        parts: &[String],
    ) -> io::Result<(Box<dyn io::Read + Send>, u64)>;

    /// Creates the file at `parts` under `root`, and its folders. Fails
    /// with [`io::ErrorKind::AlreadyExists`] if it exists and `overwrite`
    /// is false, and [`io::ErrorKind::PermissionDenied`] if it leads
    /// outside `root`.
    fn create_file(
        &self,
        root: &Path,
        parts: &[String],
        overwrite: bool,
    ) -> io::Result<Box<dyn io::Write + Send>>;
}

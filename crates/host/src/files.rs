//! Files in folders the technician chooses (saved syslog messages, the
//! File Server's root folder).
//! Paths are as typed on Windows, e.g. `C:\Logs\Syslog`.
//!
//! The service works in those folders as the user who chose them
//! ([`FilesAs`]), and never in Windows' own folders ([`Files::system_folder`]).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::Host;
use crate::users::User;

/// A file in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    /// When it was last written.
    pub modified: SystemTime,
}

/// A file or folder in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    /// A folder rather than a file.
    pub folder: bool,
    /// 0 for a folder.
    pub size: u64,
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

    /// The folder's full path with every link followed, to serve from.
    /// Fails with [`io::ErrorKind::NotFound`] if there is no such folder.
    /// Once resolved, a root that later turns into a link is refused by
    /// the methods below.
    fn resolve_folder(&self, folder: &Path) -> io::Result<PathBuf>;

    /// Whether `folder` is, is in, or holds one of Windows' own folders
    /// (Windows, Program Files, ProgramData), following links. The service
    /// never serves or saves files there.
    fn system_folder(&self, folder: &Path) -> bool;

    /// Opens the file at `parts` (folder names, then the file name, each
    /// already checked) under `root` for reading: the file and its size.
    /// Fails with [`io::ErrorKind::NotFound`] if it doesn't exist and
    /// [`io::ErrorKind::PermissionDenied`] if it leads outside `root`.
    fn open_file(
        &self,
        root: &Path,
        parts: &[String],
    ) -> io::Result<(Box<dyn io::Read + Send>, u64)>;

    /// Starts writing the file at `parts` under `root`, creating its
    /// folders. Nothing is replaced until the new file is kept (see
    /// [`NewFile`]). Fails with [`io::ErrorKind::AlreadyExists`] if the
    /// file exists and `overwrite` is false, and
    /// [`io::ErrorKind::PermissionDenied`] if it leads outside `root`.
    fn create_file(
        &self,
        root: &Path,
        parts: &[String],
        overwrite: bool,
    ) -> io::Result<Box<dyn NewFile>>;

    /// What is in the folder at `parts` under `root` (the root itself for
    /// no parts): its files and folders, in no set order. Files still being
    /// written are left out. Fails with [`io::ErrorKind::NotFound`] if there
    /// is no such folder and [`io::ErrorKind::PermissionDenied`] if it leads
    /// outside `root`.
    fn list_folder(&self, root: &Path, parts: &[String]) -> io::Result<Vec<FolderEntry>>;

    /// Makes the folder at `parts` under `root`, and any above it. A folder
    /// already there is fine; a file there fails with
    /// [`io::ErrorKind::AlreadyExists`].
    fn make_folder(&self, root: &Path, parts: &[String]) -> io::Result<()>;

    /// Deletes the file at `parts` under `root`. Fails with
    /// [`io::ErrorKind::NotFound`] if there is no such file.
    fn delete_file(&self, root: &Path, parts: &[String]) -> io::Result<()>;

    /// Moves the file or folder at `from` to `to`, both under `root`. Fails
    /// with [`io::ErrorKind::AlreadyExists`] if something is at `to` and
    /// `overwrite` is false (a folder is never replaced), and
    /// [`io::ErrorKind::NotFound`] if nothing is at `from` or `to`'s folder
    /// doesn't exist.
    fn rename(
        &self,
        root: &Path,
        from: &[String],
        to: &[String],
        overwrite: bool,
    ) -> io::Result<()>;
}

/// A file being written by [`Files::create_file`]. It takes its place only
/// when kept; dropped without being kept (a failed or stopped transfer) it
/// is thrown away, and a file it would have replaced stays as it was.
pub trait NewFile: io::Write + Send {
    /// Puts the written file in its place. Fails with
    /// [`io::ErrorKind::AlreadyExists`] if a file appeared there meanwhile
    /// and overwriting wasn't allowed.
    fn keep(self: Box<Self>) -> io::Result<()>;
}

/// [`Files`] as a user: each call runs as them ([`User::act`]), so it can
/// only reach what they could. Without a user, as the service itself (only
/// in tests, and for servers started in the service's own process).
pub struct FilesAs {
    host: Arc<dyn Host>,
    user: Option<User>,
}

impl FilesAs {
    pub fn new(host: Arc<dyn Host>, user: Option<User>) -> Self {
        FilesAs { host, user }
    }

    pub fn user(&self) -> Option<&User> {
        self.user.as_ref()
    }

    fn run<R>(&self, work: impl FnOnce(&dyn Host) -> io::Result<R>) -> io::Result<R> {
        let host = self.host.as_ref();
        match &self.user {
            Some(user) => user.act(|| work(host))?,
            None => work(host),
        }
    }
}

impl Files for FilesAs {
    fn append_to_file(&self, folder: &Path, name: &str, data: &[u8]) -> io::Result<u64> {
        self.run(|host| host.append_to_file(folder, name, data))
    }

    fn list_files(&self, folder: &Path) -> io::Result<Vec<FileInfo>> {
        self.run(|host| host.list_files(folder))
    }

    fn remove_file(&self, folder: &Path, name: &str) -> io::Result<()> {
        self.run(|host| host.remove_file(folder, name))
    }

    fn folder_exists(&self, folder: &Path) -> bool {
        self.run(|host| Ok(host.folder_exists(folder)))
            .unwrap_or(false)
    }

    fn resolve_folder(&self, folder: &Path) -> io::Result<PathBuf> {
        self.run(|host| host.resolve_folder(folder))
    }

    fn system_folder(&self, folder: &Path) -> bool {
        // As the service, so links the user can't follow are still seen.
        self.host.system_folder(folder)
    }

    fn open_file(
        &self,
        root: &Path,
        parts: &[String],
    ) -> io::Result<(Box<dyn io::Read + Send>, u64)> {
        self.run(|host| host.open_file(root, parts))
    }

    fn create_file(
        &self,
        root: &Path,
        parts: &[String],
        overwrite: bool,
    ) -> io::Result<Box<dyn NewFile>> {
        let file = self.run(|host| host.create_file(root, parts, overwrite))?;
        Ok(Box::new(NewFileAs {
            file: Some(file),
            user: self.user.clone(),
        }))
    }

    fn list_folder(&self, root: &Path, parts: &[String]) -> io::Result<Vec<FolderEntry>> {
        self.run(|host| host.list_folder(root, parts))
    }

    fn make_folder(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        self.run(|host| host.make_folder(root, parts))
    }

    fn delete_file(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        self.run(|host| host.delete_file(root, parts))
    }

    fn rename(
        &self,
        root: &Path,
        from: &[String],
        to: &[String],
        overwrite: bool,
    ) -> io::Result<()> {
        self.run(|host| host.rename(root, from, to, overwrite))
    }
}

/// A [`NewFile`] whose keeping (a rename) and throwing away (a delete) run
/// as the same user as its making.
struct NewFileAs {
    file: Option<Box<dyn NewFile>>,
    user: Option<User>,
}

impl NewFileAs {
    fn file(&mut self) -> &mut Box<dyn NewFile> {
        self.file.as_mut().expect("not kept yet")
    }
}

impl io::Write for NewFileAs {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file().write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file().flush()
    }
}

impl NewFile for NewFileAs {
    fn keep(mut self: Box<Self>) -> io::Result<()> {
        let file = self.file.take().expect("not kept yet");
        let Some(user) = &self.user else {
            return file.keep();
        };
        let mut slot = Some(file);
        let kept = user.act(|| slot.take().expect("once").keep());
        if let Some(file) = slot {
            // Couldn't act as the user: leave the file as it is rather than
            // let the service throw it away.
            std::mem::forget(file);
        }
        kept?
    }
}

impl Drop for NewFileAs {
    fn drop(&mut self) {
        let Some(file) = self.file.take() else {
            return;
        };
        let Some(user) = &self.user else {
            return drop(file);
        };
        let mut slot = Some(file);
        if user.act(|| drop(slot.take())).is_err() {
            // Not as the service: leave the part-written file in place.
            std::mem::forget(slot.take());
            tracing::warn!("could not remove a part-written file as its user");
        }
    }
}

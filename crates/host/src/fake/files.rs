use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use super::FakeHost;
use crate::Files;
use crate::files::{FileInfo, FolderEntry, NewFile};

/// The fake's folders and files.
#[derive(Debug, Default)]
pub(super) struct Store {
    /// Files by folder, then name: contents and last change.
    files: BTreeMap<PathBuf, BTreeMap<String, (Vec<u8>, SystemTime)>>,
    /// Folders that exist, with or without files.
    folders: BTreeSet<PathBuf>,
    /// Folders that can't be written to.
    read_only_folders: Vec<PathBuf>,
    /// Folders a user may not open, by their SID (see [`crate::User::act`]).
    off_limits: Vec<(String, PathBuf)>,
    /// Users signed in at the screen, by SID.
    pub(super) signed_in: Vec<String>,
    /// Accounts that aren't administrators, by SID (see [`crate::Rights`]).
    rights: Vec<(String, crate::Rights)>,
}

impl Store {
    fn exists(&self, folder: &Path, name: &str) -> bool {
        self.files
            .get(folder)
            .is_some_and(|files| files.contains_key(name))
    }

    fn folder_exists(&self, folder: &Path) -> bool {
        self.folders.iter().any(|f| f.starts_with(folder))
            || self.files.keys().any(|f| f.starts_with(folder))
    }

    /// The folders directly in `folder`.
    fn subfolders(&self, folder: &Path) -> BTreeSet<String> {
        self.folders
            .iter()
            .chain(self.files.keys())
            .filter_map(|path| path.strip_prefix(folder).ok()?.components().next())
            .map(|first| first.as_os_str().to_string_lossy().into_owned())
            .collect()
    }

    /// Fails if the user the thread acts as may not open `path`.
    fn reachable(&self, path: &Path) -> io::Result<()> {
        let Some(sid) = crate::users::acting_user() else {
            return Ok(());
        };
        if self
            .off_limits
            .iter()
            .any(|(user, folder)| *user == sid && path.starts_with(folder))
        {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }

    fn writable(&self, folder: &Path) -> io::Result<()> {
        self.reachable(folder)?;
        if self.read_only_folders.iter().any(|f| folder.starts_with(f)) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }
}

/// `root` joined with every part but the last, and the last.
fn split(root: &Path, parts: &[String]) -> io::Result<(PathBuf, String)> {
    let (name, folders) = parts
        .split_last()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    Ok((
        folders.iter().fold(root.to_path_buf(), |p, f| p.join(f)),
        name.clone(),
    ))
}

impl Files for FakeHost {
    fn append_to_file(&self, folder: &Path, name: &str, data: &[u8]) -> io::Result<u64> {
        let now = self.state().now;
        let mut store = self.store();
        store.writable(folder)?;
        let file = store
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
        self.store().reachable(folder)?;
        Ok(self
            .store()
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
        self.store().writable(folder)?;
        if let Some(files) = self.store().files.get_mut(folder) {
            files.remove(name);
        }
        Ok(())
    }

    fn folder_exists(&self, folder: &Path) -> bool {
        let store = self.store();
        store.reachable(folder).is_ok() && store.folder_exists(folder)
    }

    fn resolve_folder(&self, folder: &Path) -> io::Result<PathBuf> {
        let store = self.store();
        store.reachable(folder)?;
        if !store.folder_exists(folder) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(folder.to_path_buf())
    }

    fn system_folder(&self, folder: &Path) -> bool {
        let folder = folder.to_string_lossy().to_lowercase();
        let folder = folder.trim_end_matches('\\');
        [r"c:\windows", r"c:\program files", r"c:\programdata"]
            .iter()
            .any(|system| {
                let inside = |path: &str, of: &str| {
                    path == of
                        || path
                            .strip_prefix(of)
                            .is_some_and(|rest| rest.starts_with('\\') || rest.starts_with(" ("))
                };
                inside(folder, system) || inside(system, folder)
            })
    }

    fn open_file(
        &self,
        root: &Path,
        parts: &[String],
    ) -> io::Result<(Box<dyn io::Read + Send>, u64)> {
        let (folder, name) = split(root, parts)?;
        self.store().reachable(&folder)?;
        let contents = self
            .store()
            .files
            .get(&folder)
            .and_then(|files| files.get(&name))
            .map(|(contents, _)| contents.clone())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let size = contents.len() as u64;
        Ok((Box::new(io::Cursor::new(contents)), size))
    }

    fn create_file(
        &self,
        root: &Path,
        parts: &[String],
        overwrite: bool,
    ) -> io::Result<Box<dyn NewFile>> {
        let (folder, name) = split(root, parts)?;
        let store = self.store();
        store.writable(&folder)?;
        if store.exists(&folder, &name) && !overwrite {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        Ok(Box::new(FakeNewFile {
            store: self.files.clone(),
            folder,
            name,
            overwrite,
            contents: Vec::new(),
            now: self.state().now,
        }))
    }

    fn list_folder(&self, root: &Path, parts: &[String]) -> io::Result<Vec<FolderEntry>> {
        let folder = parts.iter().fold(root.to_path_buf(), |p, f| p.join(f));
        let now = self.state().now;
        let store = self.store();
        store.reachable(&folder)?;
        if !store.folder_exists(&folder) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        let mut entries: Vec<FolderEntry> = store
            .subfolders(&folder)
            .into_iter()
            .map(|name| FolderEntry {
                name,
                folder: true,
                size: 0,
                modified: now,
            })
            .collect();
        if let Some(files) = store.files.get(&folder) {
            entries.extend(
                files
                    .iter()
                    .map(|(name, (contents, modified))| FolderEntry {
                        name: name.clone(),
                        folder: false,
                        size: contents.len() as u64,
                        modified: *modified,
                    }),
            );
        }
        Ok(entries)
    }

    fn make_folder(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        let mut store = self.store();
        let mut folder = root.to_path_buf();
        for part in parts {
            if store.exists(&folder, part) {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            folder.push(part);
        }
        store.writable(&folder)?;
        store.folders.insert(folder);
        Ok(())
    }

    fn delete_file(&self, root: &Path, parts: &[String]) -> io::Result<()> {
        let (folder, name) = split(root, parts)?;
        let mut store = self.store();
        store.writable(&folder)?;
        store
            .files
            .get_mut(&folder)
            .and_then(|files| files.remove(&name))
            .map(drop)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn rename(
        &self,
        root: &Path,
        from: &[String],
        to: &[String],
        overwrite: bool,
    ) -> io::Result<()> {
        let (from_folder, from_name) = split(root, from)?;
        let (to_folder, to_name) = split(root, to)?;
        let mut store = self.store();
        store.writable(&from_folder)?;
        store.writable(&to_folder)?;
        if !store.folder_exists(&to_folder) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        let target_is_folder = store.folder_exists(&to_folder.join(&to_name));
        let target_is_file = store.exists(&to_folder, &to_name);
        if store.exists(&from_folder, &from_name) {
            if target_is_folder || (target_is_file && !overwrite) {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            let file = store
                .files
                .get_mut(&from_folder)
                .and_then(|files| files.remove(&from_name))
                .expect("checked");
            store
                .files
                .entry(to_folder)
                .or_default()
                .insert(to_name, file);
            return Ok(());
        }
        let source = from_folder.join(&from_name);
        if !store.folder_exists(&source) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        if target_is_folder || target_is_file {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let target = to_folder.join(&to_name);
        let moved = |path: &PathBuf| match path.strip_prefix(&source) {
            Ok(rest) => target.join(rest),
            Err(_) => path.clone(),
        };
        store.folders = store.folders.iter().map(moved).collect();
        store.files = std::mem::take(&mut store.files)
            .into_iter()
            .map(|(path, files)| (moved(&path), files))
            .collect();
        Ok(())
    }
}

/// A file being written: kept aside until kept, then put in the store.
struct FakeNewFile {
    store: Arc<Mutex<Store>>,
    folder: PathBuf,
    name: String,
    overwrite: bool,
    contents: Vec<u8>,
    now: SystemTime,
}

impl io::Write for FakeNewFile {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.contents.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl NewFile for FakeNewFile {
    fn keep(self: Box<Self>) -> io::Result<()> {
        let mut store = self.store.lock().expect("fake files");
        if store.exists(&self.folder, &self.name) && !self.overwrite {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        store
            .files
            .entry(self.folder)
            .or_default()
            .insert(self.name, (self.contents, self.now));
        Ok(())
    }
}

impl FakeHost {
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.files.lock().expect("fake files")
    }

    /// Puts a file in a folder, last written at `modified`.
    pub fn set_file(
        &self,
        folder: impl Into<PathBuf>,
        name: &str,
        contents: &[u8],
        modified: SystemTime,
    ) {
        self.store()
            .files
            .entry(folder.into())
            .or_default()
            .insert(name.to_string(), (contents.to_vec(), modified));
    }

    /// The contents of a file, if it exists.
    pub fn file(&self, folder: impl AsRef<Path>, name: &str) -> Option<Vec<u8>> {
        self.store()
            .files
            .get(folder.as_ref())
            .and_then(|files| files.get(name))
            .map(|(contents, _)| contents.clone())
    }

    /// The names of the files in a folder, sorted.
    pub fn file_names(&self, folder: impl AsRef<Path>) -> Vec<String> {
        self.store()
            .files
            .get(folder.as_ref())
            .map(|files| files.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Makes an empty folder exist.
    pub fn add_folder(&self, folder: impl Into<PathBuf>) {
        self.store().folders.insert(folder.into());
    }

    /// The user with this SID may not open this folder (or its subfolders),
    /// as if its permissions left them out.
    pub fn set_folder_off_limits(&self, sid: &str, folder: impl Into<PathBuf>) {
        self.store()
            .off_limits
            .push((sid.to_string(), folder.into()));
    }

    /// The user with this SID is signed in at the PC's screen.
    pub fn sign_in(&self, sid: &str) {
        self.store().signed_in.push(sid.to_string());
    }

    /// What the account with this SID may have the service change. Every
    /// account is an administrator until set otherwise.
    pub fn set_rights(&self, sid: &str, rights: crate::Rights) {
        let mut store = self.store();
        store.rights.retain(|(known, _)| known != sid);
        store.rights.push((sid.to_string(), rights));
    }

    /// Writing to this folder (and its subfolders) fails from now on.
    pub fn set_folder_read_only(&self, folder: impl Into<PathBuf>) {
        self.store().read_only_folders.push(folder.into());
    }
}

impl crate::Users for FakeHost {
    fn signed_in_user(&self, sid: &str) -> Option<crate::User> {
        self.store()
            .signed_in
            .iter()
            .any(|signed_in| signed_in == sid)
            .then(|| crate::User::named(sid))
    }

    fn asks_permission(&self) -> bool {
        self.asks()
    }

    fn rights(&self, user: &crate::User) -> crate::Rights {
        self.store()
            .rights
            .iter()
            .find(|(sid, _)| sid == user.sid())
            .map_or(crate::Rights::Administrator, |(_, rights)| *rights)
    }
}

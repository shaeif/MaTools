//! Documents in `%ProgramData%\MaTools\data`, one `<name>.json` file each;
//! those with secrets in its `private` folder, which only the service and
//! administrators can read (see [`super::data_folder`]).
//! Without the service they are the user's own, in `%LOCALAPPDATA%\MaTools\data`;
//! one not saved there yet is read from the service's folder, so settings
//! made with the website version carry over (but no secrets).

use std::io;
use std::path::{Path, PathBuf};

use super::{WindowsHost, data_folder};
use crate::Storage;

fn users_folder() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::other("the user has no LOCALAPPDATA folder"))?;
    Ok(PathBuf::from(local).join("MaTools").join("data"))
}

/// What the service notes for its own next start; not settings.
const SERVICE_NOTES: [&str; 3] = ["resume", "kept_rules", "sharing"];

/// Documents with secrets: the File Server's password, and its SFTP keys.
const SECRET: [&str; 2] = ["tftp", "sftp-host-keys"];

/// Where the service keeps `name`.
fn folder_of(name: &str) -> PathBuf {
    if SECRET.contains(&name) {
        data_folder::private()
    } else {
        data_folder::data()
    }
}

fn read(folder: &Path, name: &str) -> io::Result<Option<String>> {
    match std::fs::read_to_string(folder.join(format!("{name}.json"))) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn write(folder: &Path, name: &str, contents: &str) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    // Write beside it, then swap in, so a crash never leaves half a file.
    let partial = folder.join(format!("{name}.json.partial"));
    std::fs::write(&partial, contents)?;
    std::fs::rename(&partial, folder.join(format!("{name}.json")))
}

/// Moves documents with secrets that 0.2.19 and older kept where every user
/// can read them. Written anew: a moved file would keep who may read it.
/// To call once the folder is secured ([`data_folder::secure`]).
pub fn move_secrets() -> io::Result<()> {
    for name in SECRET {
        let old = data_folder::data();
        if let Some(contents) = read(&old, name)? {
            if read(&data_folder::private(), name)?.is_none() {
                write(&data_folder::private(), name, &contents)?;
            }
            std::fs::remove_file(old.join(format!("{name}.json")))?;
        }
    }
    Ok(())
}

impl Storage for WindowsHost {
    fn load(&self, name: &str) -> io::Result<Option<String>> {
        if !self.asks {
            data_folder::usable()?;
            return read(&folder_of(name), name);
        }
        match read(&users_folder()?, name)? {
            // Also where 0.2.19 and older kept those with secrets.
            None if !SERVICE_NOTES.contains(&name) => {
                Ok(read(&data_folder::data(), name).ok().flatten())
            }
            own => Ok(own),
        }
    }

    fn save(&self, name: &str, contents: &str) -> io::Result<()> {
        if self.asks {
            return write(&users_folder()?, name, contents);
        }
        data_folder::usable()?;
        write(&folder_of(name), name, contents)
    }
}

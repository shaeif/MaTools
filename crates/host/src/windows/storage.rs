//! Documents in `%ProgramData%\MaTools\data`, one `<name>.json` file each.
//! Without the service they are the user's own, in `%LOCALAPPDATA%\MaTools\data`;
//! one not saved there yet is read from the service's folder, so settings
//! made with the website version carry over.

use std::io;
use std::path::PathBuf;

use super::WindowsHost;
use crate::Storage;

fn folder() -> PathBuf {
    let program_data = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(program_data).join("MaTools").join("data")
}

fn users_folder() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::other("the user has no LOCALAPPDATA folder"))?;
    Ok(PathBuf::from(local).join("MaTools").join("data"))
}

/// What the service notes for its own next start; not settings.
const SERVICE_NOTES: [&str; 3] = ["resume", "kept_rules", "sharing"];

fn read(folder: PathBuf, name: &str) -> io::Result<Option<String>> {
    match std::fs::read_to_string(folder.join(format!("{name}.json"))) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl Storage for WindowsHost {
    fn load(&self, name: &str) -> io::Result<Option<String>> {
        if !self.asks {
            return read(folder(), name);
        }
        match read(users_folder()?, name)? {
            None if !SERVICE_NOTES.contains(&name) => Ok(read(folder(), name).ok().flatten()),
            own => Ok(own),
        }
    }

    fn save(&self, name: &str, contents: &str) -> io::Result<()> {
        let folder = if self.asks { users_folder()? } else { folder() };
        std::fs::create_dir_all(&folder)?;
        // Write beside it, then swap in, so a crash never leaves half a file.
        let partial = folder.join(format!("{name}.json.partial"));
        std::fs::write(&partial, contents)?;
        std::fs::rename(&partial, folder.join(format!("{name}.json")))
    }
}

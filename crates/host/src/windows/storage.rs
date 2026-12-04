//! Documents in `%ProgramData%\MaTools\data`, one `<name>.json` file each.

use std::io;
use std::path::PathBuf;

use super::WindowsHost;
use crate::Storage;

fn folder() -> PathBuf {
    let program_data = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(program_data).join("MaTools").join("data")
}

impl Storage for WindowsHost {
    fn load(&self, name: &str) -> io::Result<Option<String>> {
        match std::fs::read_to_string(folder().join(format!("{name}.json"))) {
            Ok(contents) => Ok(Some(contents)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn save(&self, name: &str, contents: &str) -> io::Result<()> {
        let folder = folder();
        std::fs::create_dir_all(&folder)?;
        // Write beside it, then swap in, so a crash never leaves half a file.
        let partial = folder.join(format!("{name}.json.partial"));
        std::fs::write(&partial, contents)?;
        std::fs::rename(&partial, folder.join(format!("{name}.json")))
    }
}

//! The service's machine-wide data (Presets, server settings, leases, …):
//! small named documents, shared by every user of the PC.

use std::io;

pub trait Storage {
    /// The document called `name` (e.g. `presets`), or `None` if it was
    /// never saved.
    fn load(&self, name: &str) -> io::Result<Option<String>>;

    /// Replaces the document called `name`. Never leaves a half-written
    /// document behind.
    fn save(&self, name: &str, contents: &str) -> io::Result<()>;
}

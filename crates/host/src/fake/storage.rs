use std::io;

use super::FakeHost;
use crate::Storage;

/// Documents live in memory, so a new service on the same fake host sees
/// what the last one saved, as after a restart.
impl Storage for FakeHost {
    fn load(&self, name: &str) -> io::Result<Option<String>> {
        Ok(self.state().documents.get(name).cloned())
    }

    fn save(&self, name: &str, contents: &str) -> io::Result<()> {
        self.state()
            .documents
            .insert(name.to_string(), contents.to_string());
        Ok(())
    }
}

impl FakeHost {
    /// Puts a document in storage, as if saved by an earlier version.
    pub fn set_document(&self, name: &str, contents: &str) {
        self.state()
            .documents
            .insert(name.to_string(), contents.to_string());
    }

    /// A stored document, as the service last saved it.
    pub fn document(&self, name: &str) -> Option<String> {
        self.state().documents.get(name).cloned()
    }
}

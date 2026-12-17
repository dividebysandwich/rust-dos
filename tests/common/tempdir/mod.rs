//! A folder in the system's temp directory for one test.

use std::ops::Deref;
use std::path::{Path, PathBuf};

/// A new, empty folder, deleted when this is dropped, also when the test
/// fails. Make it before what uses the folder (a machine, an emulator),
/// which is then dropped first: Windows doesn't delete open files.
pub struct TempDir(PathBuf);

impl TempDir {
    /// `name` is the test's own: tests of one process run side by side.
    pub fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("rust-dos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

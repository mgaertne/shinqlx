//! What the user is asked by the operating system.

use std::path::{Path, PathBuf};

/// Asks the user for a folder or a file.
pub trait FolderPicker {
    /// The chosen folder, `None` if the user gave up.
    fn pick(&self, title: &str, start: Option<&Path>) -> Option<PathBuf>;

    /// The chosen file, `None` if the user gave up or no file can be asked for.
    fn pick_file(&self, _title: &str) -> Option<PathBuf> {
        None
    }
}

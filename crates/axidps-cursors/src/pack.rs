//! Cursor packs: cursor files an enabled plugin brings (its manifest's `cursors`). The Cursors
//! page lists them under the plugin's name, after the player's own files.

use std::path::PathBuf;

/// One enabled plugin's cursor files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub id: String,
    pub name: String,
    /// Its version, so an update re-reads the files.
    pub version: String,
    /// Each listed path that is a file inside the plugin's folder, with that file.
    pub files: Vec<(String, PathBuf)>,
}

impl Pack {
    /// The file listed as `rel`, if the pack has it.
    pub fn file(&self, rel: &str) -> Option<&PathBuf> {
        self.files.iter().find(|(r, _)| r == rel).map(|(_, p)| p)
    }
}

/// A plugin id as saved with a choice: 3-64 characters of a-z 0-9 . - (looser than the
/// manifest's rule; it only has to match a pack's id).
pub fn valid_id(s: &str) -> bool {
    (3..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
}

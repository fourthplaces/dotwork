//! Projects opened lately, newest first, for File ▸ Open Recent.

use std::path::{Path, PathBuf};

use crate::prefs;

/// How many the menu offers.
const LIMIT: usize = 10;

/// The projects still on disk. One that has been moved or deleted since isn't offered.
pub fn list() -> Vec<PathBuf> {
    prefs::recent_projects().into_iter().filter(|p| p.is_file()).collect()
}

/// Put `path` at the top, once.
pub fn add(path: &Path) {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let mut paths = list();
    paths.retain(|p| *p != path);
    paths.insert(0, path);
    paths.truncate(LIMIT);
    prefs::set_recent_projects(&paths);
}

pub fn clear() {
    prefs::set_recent_projects(&[]);
}

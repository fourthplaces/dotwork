//! Projects opened lately, newest first, kept in the app's defaults for File ▸ Open Recent.

use std::path::{Path, PathBuf};

use objc2_foundation::{NSArray, NSString, NSUserDefaults};

const KEY: &str = "RecentProjects";
const LIMIT: usize = 10;

pub fn list() -> Vec<PathBuf> {
    let Some(paths) = NSUserDefaults::standardUserDefaults().stringArrayForKey(&NSString::from_str(KEY)) else {
        return Vec::new();
    };
    paths.iter().map(|p| PathBuf::from(p.to_string())).collect()
}

fn save(paths: &[PathBuf]) {
    let strings: Vec<_> = paths.iter().map(|p| NSString::from_str(&p.to_string_lossy())).collect();
    let array = NSArray::from_retained_slice(&strings);
    unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&array), &NSString::from_str(KEY)) };
}

/// Put `path` at the top, once.
pub fn add(path: &Path) {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let mut paths = list();
    paths.retain(|p| *p != path);
    paths.insert(0, path);
    paths.truncate(LIMIT);
    save(&paths);
}

pub fn clear() {
    save(&[]);
}

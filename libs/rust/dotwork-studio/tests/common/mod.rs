//! Helpers the integration tests share: repository fixtures (read only) and throwaway folders.
//! Nothing here writes into the repository: every test copies what it changes into a unique folder
//! under Cargo's test temp dir (or the system temp dir) and removes it afterwards.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dotwork_studio::MemoryStore;
use serde_json::{Map, Value};

pub fn repo() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

pub fn examples() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../dotwork-runtime/tests/fixtures/workspace"))
}

/// dotwork-export's `glow` module fixture and the spice drawer, to build real `.dotwork` bundles.
pub fn glow_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../dotwork-compiler/tests/fixtures/glow"))
}

pub fn spices() -> PathBuf {
    repo().join("libs/spices")
}

/// A folder that is removed when dropped. Its path is canonical (macOS's `/var` is `/private/var`),
/// so it is the path the file store reports.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> TempDir {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = option_env!("CARGO_TARGET_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        let dir = base.join(format!(
            "dotwork-studio-{label}-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(std::fs::canonicalize(&dir).unwrap())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Copies a folder from disk, every file at every depth.
pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Puts a folder from disk into a memory store at `to`.
pub fn seed(store: &MemoryStore, from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            seed(store, &entry.path(), &target);
        } else {
            store.insert(target, std::fs::read(entry.path()).unwrap());
        }
    }
}

/// A JSON object literal as a map, for the APIs that take one.
pub fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

pub fn text(path: &Path) -> String {
    path.display().to_string()
}

//! A polling watcher on its own thread: sleeps for the interval, then asks the studio what to
//! watch and diffs against the last scan. Runs entirely through the [`ProjectStore`] (the file
//! system is never touched directly), so a path outside the roots can't be reported.
//!
//! The watcher is cheap: one `list` per folder, no hashing until a size or mtime changed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use std::{mem, thread};

use dotwork_studio::{ProjectStore, Rev, StoreEntry};

use crate::host::{ExternalChange, StudioHost, WatchSet};

/// The maximum depth into a folder tree.
const MAX_DEPTH: usize = 6;

/// The most entries in one scan (a budget so a giant tree doesn't block everything).
const MAX_ENTRIES: usize = 5_000;

/// The most entries in a gallery scan (broader but still bounded).
const MAX_GALLERY: usize = 50_000;

/// Force a full re-hash of a board file at least this often (ticks), even if its stat didn't
/// change. 10 at 300 ms ≈ 3 seconds.
const REHASH_EVERY: u64 = 10;

/// A file's identity in a stat (no hash).
#[derive(Clone, Debug, PartialEq)]
struct Sig {
    size: u64,
    modified: Option<f64>,
}

impl From<&StoreEntry> for Sig {
    fn from(entry: &StoreEntry) -> Sig {
        Sig { size: entry.size, modified: entry.modified }
    }
}

/// One board file: stat and content hash.
#[derive(Clone, Debug)]
struct BoardCache {
    sig: Sig,
    rev: Rev,
    tick: u64,
}

/// The watcher's state between polls.
struct WatcherState {
    store: Arc<dyn ProjectStore + Send + Sync>,
    gallery_every: u32,
    ticks: Arc<AtomicU64>,
    tick: u64,
    boards: HashMap<PathBuf, BoardCache>,
    folder_trees: HashMap<PathBuf, HashMap<PathBuf, Sig>>,
    file_sigs: HashMap<PathBuf, Sig>,
    gallery_tree: HashMap<PathBuf, Sig>,
}

impl WatcherState {
    fn new(store: Arc<dyn ProjectStore + Send + Sync>, gallery_every: u32, ticks: Arc<AtomicU64>) -> WatcherState {
        WatcherState {
            store,
            gallery_every,
            ticks,
            tick: 0,
            boards: HashMap::new(),
            folder_trees: HashMap::new(),
            file_sigs: HashMap::new(),
            gallery_tree: HashMap::new(),
        }
    }

    fn poll(&mut self, host: &StudioHost) {
        self.tick += 1;
        let set = match host.watch_set() {
            Ok(set) => set,
            Err(_) => return,
        };
        let change = self.diff(&set, &host.roots());
        if !change.is_empty() {
            let _ = host.external_change(change);
        }
        self.ticks.store(self.tick, Ordering::Relaxed);
    }

    fn diff(&mut self, set: &WatchSet, roots: &[PathBuf]) -> ExternalChange {
        let mut change = ExternalChange::default();

        // Board files: compare disk rev to session rev.
        let mut keep = HashMap::new();
        for watched in &set.boards {
            let entry = match self.board_rev(&watched.path) {
                Some(entry) => entry,
                None => {
                    // Deleted or unreadable: report if the session had a revision.
                    if watched.rev.is_some() && watched.external.is_none() {
                        change.boards.push(watched.path.clone());
                    }
                    continue;
                }
            };
            if watched.external.as_ref() == Some(&Some(entry.rev.clone())) {
                // Already reported, still the same external.
                keep.insert(watched.path.clone(), entry);
                continue;
            }
            if Some(&entry.rev) != watched.rev.as_ref() {
                change.boards.push(watched.path.clone());
            }
            keep.insert(watched.path.clone(), entry);
        }
        self.boards = keep;

        // Look folders and project folders.
        let mut keep_folders: HashMap<PathBuf, HashMap<PathBuf, Sig>> = HashMap::new();
        for folder in &set.folders {
            let tree = scan(&*self.store, folder, MAX_DEPTH, MAX_ENTRIES);
            let old = self.folder_trees.get(folder);
            if let Some(old) = old {
                for (path, sig) in &tree {
                    let changed = old.get(path) != Some(sig);
                    if changed {
                        change.files.push(path.clone());
                    }
                }
                for path in old.keys() {
                    if !tree.contains_key(path) {
                        change.files.push(path.clone());
                    }
                }
            }
            keep_folders.insert(folder.clone(), tree);
        }
        self.folder_trees = keep_folders;

        // Single files (projects where file == path).
        let mut keep_files = HashMap::new();
        for file in &set.files {
            let sig = file_sig(&*self.store, file);
            if let Some(sig) = sig {
                let old = self.file_sigs.get(file);
                if old.is_some_and(|was| *was != sig) {
                    change.files.push(file.clone());
                }
                keep_files.insert(file.clone(), sig);
            } else if self.file_sigs.contains_key(file) {
                // Deleted.
                change.files.push(file.clone());
            }
        }
        self.file_sigs = keep_files;

        // Gallery: everything else in the roots.
        if self.gallery_every > 0 && self.tick.is_multiple_of(u64::from(self.gallery_every)) {
            let mut tree = HashMap::new();
            for root in roots {
                let entries = scan(&*self.store, root, 8, MAX_GALLERY.saturating_sub(tree.len()));
                for (path, sig) in entries {
                    if !set.covers(&path) {
                        tree.insert(path, sig);
                    }
                }
            }
            let old = mem::replace(&mut self.gallery_tree, tree);
            if !old.is_empty() {
                for (path, sig) in &self.gallery_tree {
                    if old.get(path) != Some(sig) {
                        change.gallery.push(path.clone());
                    }
                }
                for path in old.keys() {
                    if !self.gallery_tree.contains_key(path) {
                        change.gallery.push(path.clone());
                    }
                }
            }
        }

        change
    }

    /// The on-disk revision of a board file: stat first, hash only when changed or stale.
    fn board_rev(&mut self, path: &Path) -> Option<BoardCache> {
        let sig = file_sig(&*self.store, path)?;
        if let Some(cached) = self.boards.get(path) {
            if cached.sig == sig && self.tick.saturating_sub(cached.tick) < REHASH_EVERY {
                return Some(cached.clone());
            }
        }
        let rev = match self.store.read(path) {
            Ok(stored) => stored.rev,
            Err(_) => return None,
        };
        Some(BoardCache { sig, rev, tick: self.tick })
    }
}

/// A file's size and mtime from a store listing of its parent.
fn file_sig(store: &dyn ProjectStore, path: &Path) -> Option<Sig> {
    let parent = path.parent()?;
    let name = path.file_name()?.to_string_lossy();
    let entries = store.list(parent).ok()?;
    entries.iter().find(|entry| entry.name == *name && !entry.is_dir).map(Sig::from)
}

/// All files in a folder tree, up to `depth` levels and `budget` entries total.
fn scan(store: &dyn ProjectStore, root: &Path, depth: usize, budget: usize) -> HashMap<PathBuf, Sig> {
    let mut tree = HashMap::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, level)) = stack.pop() {
        if tree.len() >= budget {
            break;
        }
        let entries = match store.list(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries {
            if entry.name.starts_with('.') {
                continue;
            }
            if entry.is_dir {
                if level < depth {
                    stack.push((entry.path.clone(), level + 1));
                }
            } else {
                tree.insert(entry.path.clone(), Sig::from(&entry));
                if tree.len() >= budget {
                    break;
                }
            }
        }
    }
    tree
}

/// A handle on the watcher thread. Setting `stop` ends it on the next sleep.
pub(crate) struct Watching {
    stop: Arc<AtomicBool>,
    _thread: thread::JoinHandle<()>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Start the polling watcher: returns a handle whose drop stops it.
pub(crate) fn start(
    host: StudioHost,
    gallery_every: u32,
    interval: Duration,
    ticks: Arc<AtomicU64>,
) -> Watching {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::Builder::new()
        .name("dotwork-watcher".into())
        .spawn(move || {
            let store: Arc<dyn ProjectStore + Send + Sync> = host.store();
            let mut state = WatcherState::new(store, gallery_every, ticks);
            while !flag.load(Ordering::Relaxed) {
                thread::sleep(interval);
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                state.poll(&host);
            }
        })
        .expect("watcher thread");
    Watching { stop, _thread: thread }
}

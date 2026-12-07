//! A polling watcher on its own thread: sleeps for the interval, then asks the studio what to
//! watch and diffs against the last scan. Runs entirely through the [`ProjectStore`] (the file
//! system is never touched directly), so a path outside the roots can't be reported.
//!
//! The watcher is cheap: one `list` per folder, no hashing until a size or mtime changed.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, UNIX_EPOCH};
use std::{mem, thread};

use dotwork_studio::{ProjectStore, Rev, StoreEntry};

use crate::host::{ExternalChange, StudioHost, WatchSet};
use crate::sessions::SessionStore;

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

/// Direct filesystem stat signature for `.pc` files watched by [`SessionPcWatcher`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskSig {
    size: u64,
    modified_nanos: Option<u128>,
}

fn disk_sig(path: &Path) -> Option<DiskSig> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Some(DiskSig {
        size: meta.len(),
        modified_nanos,
    })
}

/// Collects `(rel_path, abs_path)` pairs for all `.pc` files under `root`.
fn scan_pc_dir(root: &Path, max_depth: usize, budget: usize) -> Vec<(String, PathBuf)> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, level)) = stack.pop() {
        if out.len() >= budget {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name.starts_with('.')
                || matches!(
                    name.as_ref(),
                    "node_modules" | "target" | "dist" | "dist-embed" | "build"
                )
            {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.into_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if ft.is_dir() {
                if level < max_depth {
                    stack.push((path, rel, level + 1));
                }
            } else if ft.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
                out.push((rel, path));
                if out.len() >= budget {
                    break;
                }
            }
        }
    }
    out
}

/// Polls filesystem-backed sessions in [`SessionStore`] for external `.pc` edits (e.g. `git
/// checkout`, VS Code save) and routes them through [`SessionStore::ingest_external_pc_change`]
/// so SHA-256 self-echo suppression prevents feedback loops and `refactorSuggestions` are emitted
/// on the session event stream (`SubscribeEvents` / WebSocket).
#[derive(Default)]
pub(crate) struct SessionPcWatcher {
    sigs: HashMap<(String, String), DiskSig>,
    /// Sessions that have already been seeded once; on first sight of a session we record existing
    /// on-disk signatures WITHOUT ingesting so unsaved in-memory Studio state is never overwritten.
    seeded_sessions: HashSet<String>,
}

impl SessionPcWatcher {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Scans all active filesystem-backed sessions once and ingests any externally modified `.pc`
    /// files. Returns the number of external `.pc` changes actually committed (after SHA-256
    /// self-echo and stale-disk ABA suppression).
    pub(crate) fn poll(&mut self, sessions: &SessionStore) -> usize {
        let open_sessions: HashSet<String> = sessions
            .list_sessions()
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        let targets = sessions.watched_pc_targets();
        let mut keep: HashMap<(String, String), DiskSig> = HashMap::new();
        let mut ingested = 0usize;

        for target in targets {
            let is_initial_seed = !self.seeded_sessions.contains(&target.session_id);
            self.seeded_sessions.insert(target.session_id.clone());

            let files: Vec<(String, PathBuf)> = match target.only_rel_paths {
                Some(rels) => rels
                    .into_iter()
                    .map(|rel| {
                        let full = target.root_dir.join(&rel);
                        (rel, full)
                    })
                    .collect(),
                None => scan_pc_dir(&target.root_dir, MAX_DEPTH, MAX_ENTRIES),
            };

            for (rel, full) in files {
                let Some(sig) = disk_sig(&full) else {
                    continue;
                };
                let key = (target.session_id.clone(), rel.clone());
                if is_initial_seed {
                    // Seed baseline signatures on first sight without overwriting in-memory state.
                    keep.insert(key, sig);
                    continue;
                }
                if self.sigs.get(&key) == Some(&sig) {
                    keep.insert(key, sig);
                    continue;
                }
                match std::fs::read_to_string(&full) {
                    Ok(content) => {
                        match sessions.ingest_external_pc_change(&target.session_id, &rel, &content)
                        {
                            Ok(Some(_outcome)) => {
                                ingested += 1;
                                keep.insert(key, sig);
                            }
                            Ok(None) => {
                                // Self-echo or stale Studio flush — advance sig so we don't re-read.
                                keep.insert(key, sig);
                            }
                            Err(_) => {
                                // Cache the failing signature so a persistent parse/policy error
                                // does not spin and re-emit conflicts every 300ms until the file
                                // changes again.
                                keep.insert(key, sig);
                            }
                        }
                    }
                    Err(_) => {
                        if let Some(prev) = self.sigs.get(&key).cloned() {
                            keep.insert(key, prev);
                        }
                    }
                }
            }
        }

        // Only evict seeded state when a session is actually closed in `SessionStore` — NEVER on
        // a transient filesystem stat miss during `git checkout` or atomic save-by-rename!
        self.sigs = keep;
        self.seeded_sessions.retain(|sid| open_sessions.contains(sid));
        ingested
    }
}

/// The watcher's state between polls.
struct WatcherState {
    store: Arc<dyn ProjectStore + Send + Sync>,
    sessions: Option<Arc<SessionStore>>,
    session_pc: SessionPcWatcher,
    gallery_every: u32,
    ticks: Arc<AtomicU64>,
    tick: u64,
    boards: HashMap<PathBuf, BoardCache>,
    folder_trees: HashMap<PathBuf, HashMap<PathBuf, Sig>>,
    file_sigs: HashMap<PathBuf, Sig>,
    gallery_tree: HashMap<PathBuf, Sig>,
}

impl WatcherState {
    fn new(
        store: Arc<dyn ProjectStore + Send + Sync>,
        sessions: Option<Arc<SessionStore>>,
        gallery_every: u32,
        ticks: Arc<AtomicU64>,
    ) -> WatcherState {
        WatcherState {
            store,
            sessions,
            session_pc: SessionPcWatcher::new(),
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
        if let Ok(set) = host.watch_set() {
            let mut change = self.diff(&set, &host.roots());
            if let Some(ref sessions) = self.sessions {
                if !change.files.is_empty() {
                    let targets = sessions.watched_pc_targets();
                    // Filter out `.pc` files owned by active Studio sessions without reading them
                    // here — `self.session_pc.poll(sessions)` below is the single authority that
                    // handles seeding, SHA-256 self-echo suppression, and ordered ABA protection.
                    change.files.retain(|path| {
                        !SessionStore::owns_external_pc_path_with_targets(path, &targets)
                    });
                }
            }
            if !change.is_empty() {
                let _ = host.external_change(change);
            }
        }
        if let Some(ref sessions) = self.sessions {
            self.session_pc.poll(sessions);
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

/// A handle on the watcher thread. Dropping wakes the thread immediately and joins it cleanly.
pub(crate) struct Watching {
    stop: Arc<AtomicBool>,
    wake_tx: Option<mpsc::SyncSender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Drop the sender so `recv_timeout` returns immediately instead of sleeping `interval`.
        self.wake_tx.take();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Start the polling watcher: returns a handle whose drop stops and joins it cleanly.
pub(crate) fn start(
    host: StudioHost,
    sessions: Option<Arc<SessionStore>>,
    gallery_every: u32,
    interval: Duration,
    ticks: Arc<AtomicU64>,
) -> Watching {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (wake_tx, wake_rx) = mpsc::sync_channel::<()>(0);
    let thread = thread::Builder::new()
        .name("dotwork-watcher".into())
        .spawn(move || {
            let store: Arc<dyn ProjectStore + Send + Sync> = host.store();
            let mut state = WatcherState::new(store, sessions, gallery_every, ticks);
            while !flag.load(Ordering::Relaxed) {
                match wake_rx.recv_timeout(interval) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                state.poll(&host);
            }
        })
        .expect("watcher thread");
    Watching {
        stop,
        wake_tx: Some(wake_tx),
        thread: Some(thread),
    }
}

/// Start a lightweight `.pc`-only disk watcher for an embedded [`SessionStore`] (used by
/// `EmbeddedSessionServer` / Dotwork Desktop where there is no legacy `StudioHost` thread).
pub(crate) fn start_session_pc_watcher(
    sessions: Arc<SessionStore>,
    interval: Duration,
) -> Watching {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (wake_tx, wake_rx) = mpsc::sync_channel::<()>(0);
    let thread = thread::Builder::new()
        .name("dotwork-pc-watcher".into())
        .spawn(move || {
            let mut watcher = SessionPcWatcher::new();
            while !flag.load(Ordering::Relaxed) {
                match wake_rx.recv_timeout(interval) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                watcher.poll(&sessions);
            }
        })
        .expect("pc watcher thread");
    Watching {
        stop,
        wake_tx: Some(wake_tx),
        thread: Some(thread),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designer::LlmDesignerProvider;
    use crate::dotproj::{DotprojArchive, PcEntrypoint};
    use crate::sessions::OpenSessionInput;
    use crate::vision::AutoVisionProvider;

    fn test_store() -> Arc<SessionStore> {
        SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        )
    }

    #[test]
    fn session_pc_watcher_ingests_external_edit_emits_refactor_suggestions_and_suppresses_echo() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("demo.dotproj");

        let ui_v1 = "target html\n\npublic component Badge {\n  render span { text \"ok\" }\n}\n";
        let page_v1 =
            "target html\nimport \"./ui.pc\" as ui\n\npublic component Page {\n  render div { ui.Badge() }\n}\n";

        let mut archive = DotprojArchive::new("demo", "Demo");
        archive.manifest.engine = Some("html".to_string());
        archive.manifest.pc_entries = vec![
            PcEntrypoint {
                id: "page".into(),
                path: "page.pc".into(),
                target: "html".into(),
                label: "Page".into(),
                active: true,
            },
            PcEntrypoint {
                id: "ui".into(),
                path: "ui.pc".into(),
                target: "html".into(),
                label: "UI".into(),
                active: false,
            },
        ];
        archive.pc_files.insert("ui.pc".into(), ui_v1.into());
        archive.pc_files.insert("page.pc".into(), page_v1.into());
        archive.write_dir(&proj_dir).unwrap();

        let store = test_store();
        let (sid, initial_rev, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj_dir.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut rx = store.subscribe();
        let mut watcher = SessionPcWatcher::new();

        // 1. Initial poll seeds sigs; SHA-256 matches in-memory workspace -> 0 ingests, 0 rev bump.
        assert_eq!(watcher.poll(&store), 0);
        let rev_after_seed = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_seed, initial_rev);

        // 2. Self-echo suppression: Studio edits ui.pc in-memory, then writes the exact same bytes
        //    to disk (changing file size/mtime). Watcher must NOT re-ingest or bump rev again!
        let ui_studio =
            "target html\n\npublic component Badge {\n  render span { text \"studio\" }\n}\n";
        store
            .write_pc_file(&sid, "ui.pc", ui_studio, "designer")
            .unwrap();
        let rev_after_studio = store.snapshot(&sid).unwrap().0;
        // Drain Studio's own events before testing watcher echo suppression.
        while rx.try_recv().is_ok() {}
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_studio).unwrap();
        assert_eq!(watcher.poll(&store), 0, "self-echo write must be suppressed");
        let rev_after_echo = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_echo, rev_after_studio);
        assert!(rx.try_recv().is_err(), "self-echo must emit zero session events");

        // 3. External disk edit renaming `Badge` -> `Pill` must ingest & emit `refactorSuggestions`
        //    inside `pc_updated` over the session event stream!
        let ui_external =
            "target html\n\npublic component Pill {\n  render span { text \"external\" }\n}\n";
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_external).unwrap();
        assert_eq!(watcher.poll(&store), 1);

        let mut saw_suggestions = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.session_id == sid && ev.event_type == "pc_updated" {
                if let Some(arr) = ev
                    .payload
                    .get("refactorSuggestions")
                    .and_then(|v| v.as_array())
                {
                    if !arr.is_empty() {
                        saw_suggestions = true;
                    }
                }
            }
        }
        assert!(
            saw_suggestions,
            "external disk rename must emit non-empty refactorSuggestions on pc_updated event stream"
        );
    }

    #[test]
    fn single_file_session_ignores_unrelated_sibling_pc_files() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let sibling_pc = tmp.path().join("unrelated.pc");
        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"hi\" }\n}\n",
        )
        .unwrap();
        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"other\" }\n}\n",
        )
        .unwrap();

        let store = test_store();
        let (_sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);

        // Edit unrelated sibling file -> must be ignored.
        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"changed\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 0);
        assert!(!store.ingest_external_pc_path(&sibling_pc));

        // Edit main.pc -> must be ingested.
        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"updated\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert!(store.ingest_external_pc_path(&main_pc));
    }

    #[test]
    fn watcher_never_overwrites_unsaved_studio_state_on_seed_or_stale_disk_aba() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let v0 = "target html\n\npublic component Main {\n  render div { text \"v0\" }\n}\n";
        let v_a = "target html\n\npublic component Main {\n  render div { text \"studio-A\" }\n}\n";
        let v_b = "target html\n\npublic component Main {\n  render div { text \"studio-B\" }\n}\n";
        let v_ext = "target html\n\npublic component Main {\n  render div { text \"external-C\" }\n}\n";
        std::fs::write(&main_pc, v0).unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();

        // 1. Studio commits A in memory (unsaved to disk yet), THEN watcher starts & seeds.
        store.write_pc_file(&sid, "main.pc", v_a, "studio").unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(
            watcher.poll(&store),
            0,
            "initial seed poll must NEVER overwrite unsaved in-memory Studio state"
        );
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        // 2. Studio rapidly commits B in memory, THEN delayed disk flush for A arrives on disk (ABA).
        store.write_pc_file(&sid, "main.pc", v_b, "studio").unwrap();
        std::fs::write(&main_pc, v_a).unwrap();
        assert_eq!(
            watcher.poll(&store),
            0,
            "delayed disk flush of earlier Studio commit A must NOT revert Studio commit B"
        );
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_b));

        // 3. Once disk catches up to B, the pending Studio frontier clears — so a legitimate
        //    external revert (e.g. `git checkout` or VS Code undo back to A) IS ingested!
        std::fs::write(&main_pc, v_b).unwrap();
        assert_eq!(watcher.poll(&store), 0, "catch-up flush to B is a self-echo");
        std::fs::write(&main_pc, v_a).unwrap();
        assert_eq!(
            watcher.poll(&store),
            1,
            "legitimate external revert back to A AFTER disk caught up to B MUST be ingested"
        );
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        // 4. Genuine external edit C on disk MUST also be ingested cleanly!
        std::fs::write(&main_pc, v_ext).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_ext));
    }
}

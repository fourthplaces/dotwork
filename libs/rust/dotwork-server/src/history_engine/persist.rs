//! Git-clean local disk persistence (`blobs/`, `trees/`, `journal-gN.jsonl`, `head.json`)
//! for [`GraphHistoryStore`].
//!
//! Strictly separated so `store.rs` stays 100% pure zero-I/O memory (WASM-ready!).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use dotwork_workspace_core::{
    CompanionFileState, ReachableBlobs, RefEntryV2, RefVisibility,
};
use serde::{Deserialize, Serialize};

use crate::workspace_store::BlobStore;

use super::compose::RequestedScope;
use super::store::{BeatNote, GraphHistoryStore, HistoryBeat, TreeSnapshot, MAIN_REF};

/// Serializable host-disk publication provenance for a non-`.pc` workspace path at a beat
/// (`C6 P1-01`), ensuring server restart preserves exact prior bytes, deletion tombstones, and
/// `MemoryOnly` suppression across Undo/Redo/Restore!
///
/// Phase 2 adds [`Self::PublishedBlob`] so large host images live in the CAS `BlobStore`
/// (walked by `GraphVisitor` & verified/healed on save/load) instead of bloating `head.json`
/// with multi-MB inline base64! Legacy [`Self::Published`] remains supported on read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PersistedHostDiskProvenance {
    Published { dst: String, bytes_b64: String },
    PublishedBlob { dst: String, sha256: String },
    PublishedDeleted { dst: String },
    MemoryOnly,
}

/// Draft guard & review metadata committed atomically inside `head.json` alongside the journal
/// pointer and DAG refs so baselines, requested scopes, unresolved metadata conflicts, host
/// publication provenance, beat-keyed companion provenance, and refs can never drift across
/// crashes or restarts (`P0-05`, `C6 P1-01`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedDraftMeta {
    #[serde(default)]
    pub disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub beat_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub pending_deletes: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub requested_scopes: BTreeMap<String, RequestedScope>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hydrated_meta_conflicts: BTreeMap<String, Vec<super::compose::CompositionConflict>>,
    /// M31 (`P1-02`): Durable per-beat hydrated metadata conflict snapshots (including explicit
    /// empty `Vec::new()` tombstones at beats that resolved all conflicts so ancestor walks never
    /// resurrect resolved fields after restart!).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub beat_hydrated_meta_conflicts: BTreeMap<String, Vec<super::compose::CompositionConflict>>,
    /// C6 (`P1-01`): Durable per-beat host disk publication provenance so reopening a session
    /// with a resumed `main` DAG restores exact Undo/Redo host-file images!
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub beat_host_disk_images: BTreeMap<String, BTreeMap<String, PersistedHostDiskProvenance>>,
    /// C6 (`P1-01`): Durable last Dotwork-flushed non-`.pc` disk fingerprints so Undo/Redo after
    /// restart updates published host code/engine files and detects post-restart IDE edits!
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub last_disk_flushed_non_pc: BTreeMap<String, String>,
    /// Phase 2 beat-keyed companion file provenance (`beat_id -> companion_rel -> CompanionFileState`).
    /// Stored here (NOT inside `TreeSnapshot`) so companion states never drift tree hashes!
    /// `CompanionFileState::Absent` entries are omitted so ordinary Keeps stay v1!
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub companion_states: BTreeMap<String, BTreeMap<String, CompanionFileState>>,
}

impl PersistedDraftMeta {
    /// Collect all CAS blob SHAs referenced by `beat_host_disk_images` (`PublishedBlob`)
    /// and `companion_states` (`Generated { content_sha256 }`).
    pub fn collect_reachable_blobs(&self, out: &mut BTreeSet<String>) {
        for beat_map in self.beat_host_disk_images.values() {
            for prov in beat_map.values() {
                if let PersistedHostDiskProvenance::PublishedBlob { sha256, .. } = prov {
                    if !sha256.is_empty() {
                        out.insert(sha256.clone());
                    }
                }
            }
        }
        for beat_map in self.companion_states.values() {
            for state in beat_map.values() {
                if let Some(sha) = state.generated_blob_sha() {
                    out.insert(sha.to_string());
                }
            }
        }
    }

    pub fn has_v2_features(&self) -> bool {
        let has_blob_images = self.beat_host_disk_images.values().any(|m| {
            m.values()
                .any(|p| matches!(p, PersistedHostDiskProvenance::PublishedBlob { .. }))
        });
        let has_companions = self.companion_states.values().any(|m| {
            m.values().any(|s| !s.is_absent())
        });
        has_blob_images || has_companions
    }
}

/// Phase 2 durable journal record for beat annotations (`HistoryAnnotationPlan` — Gate B11),
/// ensuring bookmarks and notes on older beats survive incremental append, compaction & restart!
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationMutationRecord {
    #[serde(rename = "recordKind")]
    pub record_kind: String,
    pub beat_id: String,
    pub bookmarked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark_note: Option<String>,
    #[serde(default)]
    pub notes: Vec<BeatNote>,
}

impl AnnotationMutationRecord {
    pub const KIND: &'static str = "annotationMutation";

    pub fn from_beat(beat: &HistoryBeat) -> Self {
        Self {
            record_kind: Self::KIND.to_string(),
            beat_id: beat.id.clone(),
            bookmarked: beat.bookmarked,
            bookmark_note: beat.bookmark_note.clone(),
            notes: beat.notes.clone(),
        }
    }
}

/// Decode either a standard v1 `refs` map or structural v2 `refsV2` map from `head.json`,
/// enforcing strict mutual exclusion (`refs` XOR `refsV2` for `generation > 0`; preserving
/// legacy empty `generation == 0` heads per `persist.rs:1064,1078–1080`).
fn decode_head_refs(
    generation: u64,
    live_beat_id: &str,
    refs_v1: Option<BTreeMap<String, String>>,
    refs_v2: Option<BTreeMap<String, RefEntryV2>>,
    context: &str,
) -> Result<(BTreeMap<String, String>, BTreeMap<String, RefVisibility>), String> {
    if refs_v1.is_some() && refs_v2.is_some() {
        return Err(format!(
            "corrupt head.json{context}: contains BOTH legacy `refs` and structural v2 `refsV2`"
        ));
    }
    let (mut refs, mut visibilities) = match (refs_v1, refs_v2) {
        (Some(map), None) => {
            let mut vis = BTreeMap::new();
            for name in map.keys() {
                if name.starts_with("explore/") {
                    vis.insert(name.clone(), RefVisibility::SystemHidden);
                }
            }
            (map, vis)
        }
        (None, Some(map_v2)) => {
            let mut refs = BTreeMap::new();
            let mut vis = BTreeMap::new();
            for (name, entry) in map_v2 {
                refs.insert(name.clone(), entry.beat_id);
                if !entry.visibility.is_public() {
                    vis.insert(name, entry.visibility);
                }
            }
            (refs, vis)
        }
        (None, None) if generation > 0 => {
            return Err(format!(
                "corrupt head.json{context}: missing required `refs` (or `refsV2`) map on generation-stamped head"
            ));
        }
        (None, None) => (BTreeMap::new(), BTreeMap::new()),
        (Some(_), Some(_)) => unreachable!(),
    };
    if let Some(main_beat) = refs.get(MAIN_REF) {
        if main_beat != live_beat_id {
            return Err(format!(
                "corrupt head.json{context}: refs[\"main\"] (`{main_beat}`) disagrees with live_beat_id (`{live_beat_id}`)"
            ));
        }
    } else if generation > 0 {
        return Err(format!(
            "corrupt head.json{context}: modern `refs` map is missing required `main` entry"
        ));
    } else {
        refs.insert(MAIN_REF.to_string(), live_beat_id.to_string());
    }
    // Ensure `main` never accidentally carries hidden visibility.
    visibilities.remove(MAIN_REF);
    Ok((refs, visibilities))
}

/// Loaded history store + its exact `head.json` generation and embedded draft metadata.
pub struct LoadedHistoryWithMeta {
    pub store: GraphHistoryStore,
    pub generation: u64,
    pub draft_meta: PersistedDraftMeta,
    pub had_embedded_meta: bool,
}

/// Zero-leak in-process exclusive path lock backed by `Mutex<HashSet<PathBuf>> + Condvar` (P2-6).
/// Removes its entry immediately on `Drop`, guaranteeing bounded memory across arbitrary workspaces.
struct InprocPathLockGuard {
    key: PathBuf,
}

fn inproc_persist_lock_table() -> &'static (Mutex<std::collections::HashSet<PathBuf>>, std::sync::Condvar) {
    static LOCKS: OnceLock<(Mutex<std::collections::HashSet<PathBuf>>, std::sync::Condvar)> =
        OnceLock::new();
    LOCKS.get_or_init(|| (Mutex::new(std::collections::HashSet::new()), std::sync::Condvar::new()))
}

/// M30 (`P1-07`): Default bounded wait for persistence and destination lock acquisition
/// (overridable via `DOTWORK_LOCK_TIMEOUT_MS` for deterministic timeout testing).
pub(crate) fn lock_acquire_timeout() -> std::time::Duration {
    if let Ok(raw) = std::env::var("DOTWORK_LOCK_TIMEOUT_MS") {
        if let Ok(ms) = raw.trim().parse::<u64>() {
            return std::time::Duration::from_millis(ms.max(10));
        }
    }
    std::time::Duration::from_secs(15)
}

fn acquire_inproc_persist_lock(
    canon: &Path,
    deadline: std::time::Instant,
) -> Result<InprocPathLockGuard, String> {
    let (mu, cv) = inproc_persist_lock_table();
    let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
    while held.contains(canon) {
        let now = std::time::Instant::now();
        if now >= deadline {
            return Err(format!(
                "Timed out waiting for in-process persistence lock on `{}`.",
                canon.display()
            ));
        }
        let wait_for = deadline.saturating_duration_since(now);
        let (next, _) = cv
            .wait_timeout(held, wait_for)
            .unwrap_or_else(|p| p.into_inner());
        held = next;
    }
    let key = canon.to_path_buf();
    held.insert(key.clone());
    Ok(InprocPathLockGuard { key })
}

impl Drop for InprocPathLockGuard {
    fn drop(&mut self) {
        let (mu, cv) = inproc_persist_lock_table();
        let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
        held.remove(&self.key);
        cv.notify_all();
    }
}

/// Serializes generation check + journal/head publication across both threads (in-process) and
/// separate OS processes (via OS-backed exclusive `File::lock()`, automatically released by the
/// kernel on crash with zero age-based reclamation race).
///
/// P1.9: Carries the canonical protected directory identity so locked persistence APIs fail closed
/// if a caller passes a lock acquired for a different directory.
pub struct PersistDirLock {
    canon_dir: PathBuf,
    _inproc: InprocPathLockGuard,
    _lock_file: fs::File,
}

impl PersistDirLock {
    /// M28 (`P0-11`): Canonical absolute persistence directory protected by this held lock.
    pub fn dir(&self) -> &Path {
        &self.canon_dir
    }

    fn assert_matches(&self, dir: &Path) -> Result<(), String> {
        let target = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if self.canon_dir != target {
            return Err(format!(
                "PersistDirLock mismatch: lock protects `{}` but write targeted `{}`.",
                self.canon_dir.display(),
                target.display()
            ));
        }
        Ok(())
    }

    /// M27 (`P0-2`): Verify this held `PersistDirLock` owns the parent persist directory of a
    /// `disk-tx` journal directory, making unlocked journal writes impossible at the type boundary!
    pub(crate) fn assert_matches_tx_dir(&self, tx_dir: &Path) -> Result<(), String> {
        let Some(parent) = tx_dir.parent() else {
            return Err(format!(
                "Invalid disk-tx directory `{}` (missing parent persist directory).",
                tx_dir.display()
            ));
        };
        let target = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        if self.canon_dir != target {
            return Err(format!(
                "PersistDirLock mismatch for disk-tx journal: lock protects `{}` but journal parent is `{}`.",
                self.canon_dir.display(),
                target.display()
            ));
        }
        Ok(())
    }
}

pub fn acquire_persist_lock(dir: &Path) -> Result<PersistDirLock, String> {
    acquire_persist_lock_with_timeout(dir, lock_acquire_timeout())
}

/// M30 (`P1-07`): Acquire the persistence directory lock with an explicit bounded deadline across
/// BOTH in-process condvar wait and OS exclusive file lock (`try_lock` + short backoff).
pub fn acquire_persist_lock_with_timeout(
    dir: &Path,
    timeout: std::time::Duration,
) -> Result<PersistDirLock, String> {
    let deadline = std::time::Instant::now() + timeout;
    create_dir_all_durable(dir)
        .map_err(|e| format!("create persist dir {}: {e}", dir.display()))?;
    let canon_dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let inproc = acquire_inproc_persist_lock(&canon_dir, deadline)?;
    let lock_path = canon_dir.join(".dotwork-persist.lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| format!("open persist lock {}: {e}", lock_path.display()))?;
    let mut backoff_ms: u64 = 1;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) => {
                let now = std::time::Instant::now();
                if now >= deadline {
                    return Err(format!(
                        "Timed out waiting for OS persistence lock `{}`.",
                        lock_path.display()
                    ));
                }
                let sleep_dur = std::time::Duration::from_millis(backoff_ms)
                    .min(deadline.saturating_duration_since(now));
                std::thread::sleep(sleep_dur);
                backoff_ms = (backoff_ms * 2).min(10);
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(format!("acquire OS exclusive lock {}: {e}", lock_path.display()));
            }
        }
    }
    Ok(PersistDirLock {
        canon_dir,
        _inproc: inproc,
        _lock_file: file,
    })
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let d = fs::File::open(dir)?;
        d.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

/// Durably create `dir` and every missing ancestor, then `fsync` every containing directory from
/// the deepest pre-existing ancestor down through `dir` so newly created directory entries survive
/// power loss!
///
/// P1-3 + P1-7: Uses fail-closed `symlink_metadata`, keys durably confirmed directories by real
/// filesystem identity (`(dev, ino)` on Unix, never bare pathname alone so recreated directories
/// are never falsely cached as synced!), and walks upward without an arbitrary depth cap until
/// reaching a confirmed ancestor or filesystem root!
pub(crate) fn create_dir_all_durable(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    type DirIdentity = (u64, u64);
    #[cfg(not(unix))]
    type DirIdentity = PathBuf;

    let dir_identity = |p: &Path| -> std::io::Result<DirIdentity> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = fs::metadata(p)?;
            Ok((meta.dev(), meta.ino()))
        }
        #[cfg(not(unix))]
        {
            Ok(p.to_path_buf())
        }
    };

    static CONFIRMED_SYNCED_DIRS: OnceLock<Mutex<std::collections::HashSet<DirIdentity>>> =
        OnceLock::new();
    let confirmed =
        CONFIRMED_SYNCED_DIRS.get_or_init(|| Mutex::new(std::collections::HashSet::new()));

    let mut missing: Vec<PathBuf> = Vec::new();
    let mut cur = dir;
    loop {
        match fs::symlink_metadata(cur) {
            Ok(meta) => {
                if !meta.is_dir() {
                    // Follow symlinks (e.g. macOS `/var -> /private/var`) via `fs::metadata`
                    let target_meta = fs::metadata(cur)?;
                    if !target_meta.is_dir() {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::NotADirectory,
                            format!("{} exists and is not a directory", cur.display()),
                        ));
                    }
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(cur.to_path_buf());
                match cur.parent() {
                    Some(p) if !p.as_os_str().is_empty() && p != cur => cur = p,
                    _ => break,
                }
            }
            Err(e) => return Err(e),
        }
    }
    let first_existing_parent_canon: Option<PathBuf> = if !missing.is_empty() {
        missing
            .last()
            .and_then(|top_missing| top_missing.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .and_then(|p| fs::canonicalize(p).ok())
    } else {
        None
    };
    if !missing.is_empty() {
        // M28 (`P1-01`): Invalidate `first_existing_parent_canon` in `CONFIRMED_SYNCED_DIRS`
        // BEFORE mutating its directory entries via `create_dir_all`. If syncing that parent
        // subsequently fails and a caller retries after the child directory already exists, the
        // retry cannot falsely stop at a stale cached parent confirmation!
        if let Some(ref parent_canon) = first_existing_parent_canon {
            if let Ok(parent_ident) = dir_identity(parent_canon) {
                let mut guard = confirmed.lock().unwrap_or_else(|p| p.into_inner());
                guard.remove(&parent_ident);
            }
        }
        fs::create_dir_all(dir)?;
    }

    // Collect EVERY unconfirmed directory from `dir` upward until hitting a confirmed directory
    // identity (`(dev, ino)`) or the filesystem root (NO arbitrary depth cap!).
    // M27 (`P0-4`): Whenever `!missing.is_empty()`, ALWAYS include `first_existing_parent_canon`
    // even if its `(dev, ino)` was previously confirmed, because creating a new child directory
    // mutated its directory entries!
    let canon_leaf = fs::canonicalize(dir)?;
    let mut to_sync: Vec<(PathBuf, DirIdentity)> = Vec::new();
    {
        let guard = confirmed.lock().unwrap_or_else(|p| p.into_inner());
        let mut walk: Option<&Path> = Some(&canon_leaf);
        let mut passed_first_existing_parent = first_existing_parent_canon.is_none();
        while let Some(p) = walk {
            let ident = dir_identity(p)?;
            let is_mutated_parent = first_existing_parent_canon
                .as_deref()
                .is_some_and(|parent| parent == p);
            if passed_first_existing_parent && !is_mutated_parent && guard.contains(&ident) {
                break;
            }
            to_sync.push((p.to_path_buf(), ident));
            if is_mutated_parent {
                passed_first_existing_parent = true;
            }
            walk = p
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty() && *parent != p);
        }
    }
    for (d, ident) in to_sync.into_iter().rev() {
        sync_dir(&d)?;
        let mut guard = confirmed.lock().unwrap_or_else(|p| p.into_inner());
        if guard.len() > 4096 {
            guard.clear();
        }
        guard.insert(ident);
    }
    Ok(())
}

fn write_file_atomic(dst: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(parent) = dst.parent() {
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".dotwork-hist-tmp-{}-{seq}", std::process::id()));
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        if let Err(err) = fs::rename(&tmp, dst) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        sync_dir(parent)?;
        return Ok(());
    }
    let mut f = fs::File::create(dst)?;
    f.write_all(bytes)?;
    f.sync_all()
}

pub(crate) fn sync_dir_checked(dir: &Path) -> Result<(), String> {
    crate::sessions::maybe_inject_test_cas_dir_sync_fault()?;
    sync_dir(dir).map_err(|e| format!("fsync CAS directory {}: {e}", dir.display()))
}

/// Atomically install `head.json`: returns `Err` ONLY if temp write or `rename` fails (before
/// `head.json` changes on disk). Once `fs::rename` succeeds, `head.json` IS installed at the new
/// generation; if the subsequent parent-directory `sync_dir` fails, returns `Ok(Some(warning))`
/// instead of `Err` so callers reconcile `persisted_draft_gen` and NEVER roll back in-memory refs
/// against an already-advanced on-disk head!
fn write_head_atomic(dst: &Path, bytes: &[u8]) -> std::io::Result<Option<String>> {
    use std::io::Write;
    static HEAD_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(parent) = dst.parent() {
        let seq = HEAD_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".dotwork-head-tmp-{}-{seq}", std::process::id()));
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        if let Err(err) = fs::rename(&tmp, dst) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        if let Err(err) = crate::sessions::maybe_inject_test_cas_dir_sync_fault() {
            return Ok(Some(format!(
                "head.json installed at {}, but directory fsync failed: {err}",
                dst.display()
            )));
        }
        if let Err(err) = sync_dir(parent) {
            return Ok(Some(format!(
                "head.json installed at {}, but directory fsync failed: {err}",
                dst.display()
            )));
        }
        return Ok(None);
    }
    let mut f = fs::File::create(dst)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(None)
}

const LEGACY_JOURNAL_FILE: &str = "journal.jsonl";
const MAX_COMMITTED_TX_RING: usize = 64;

/// Strictly read `head.json`'s `(generation, last_committed_tx_id, committed_tx_ids)`:
/// - `Ok(None)` ONLY when `head.json` does not exist (`NotFound`).
/// - `Err(...)` when `head.json` exists but is unreadable, corrupt, or structurally invalid (e.g.
///   missing required `live_beat_id` / `live_tree_sha256` such as `{}`).
pub fn read_head_commit_info_strict(
    dir: &Path,
) -> Result<Option<(u64, Option<String>, Vec<String>)>, String> {
    #[derive(Deserialize)]
    struct HeadGenCheck {
        #[serde(default)]
        generation: u64,
        live_beat_id: String,
        live_tree_sha256: String,
        #[serde(default)]
        refs: Option<BTreeMap<String, String>>,
        #[serde(default, rename = "refsV2")]
        refs_v2: Option<BTreeMap<String, RefEntryV2>>,
        #[serde(default)]
        last_committed_tx_id: Option<String>,
        #[serde(default)]
        committed_tx_ids: Vec<String>,
    }
    let path = dir.join("head.json");
    match fs::read(&path) {
        Ok(raw) => {
            let parsed: HeadGenCheck = serde_json::from_slice(&raw)
                .map_err(|e| format!("corrupt head.json at {}: {e}", path.display()))?;
            if parsed.live_beat_id.trim().is_empty() || parsed.live_tree_sha256.trim().is_empty() {
                return Err(format!(
                    "corrupt head.json at {}: missing live beat or tree identity",
                    path.display()
                ));
            }
            let ctx = format!(" at {}", path.display());
            let _ = decode_head_refs(
                parsed.generation,
                &parsed.live_beat_id,
                parsed.refs,
                parsed.refs_v2,
                &ctx,
            )?;
            Ok(Some((
                parsed.generation,
                parsed.last_committed_tx_id,
                parsed.committed_tx_ids,
            )))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("read {}: {e}", path.display())),
    }
}

pub fn read_head_generation_strict(dir: &Path) -> Result<Option<u64>, String> {
    Ok(read_head_commit_info_strict(dir)?.map(|(g, _, _)| g))
}

fn push_committed_tx_ring(
    mut ring: Vec<String>,
    prev_last: Option<String>,
    new_tx_id: Option<&str>,
) -> Vec<String> {
    if let Some(prev) = prev_last {
        if !prev.is_empty() && !ring.contains(&prev) {
            ring.push(prev);
        }
    }
    if let Some(tx) = new_tx_id {
        if !tx.is_empty() && !ring.iter().any(|x| x == tx) {
            ring.push(tx.to_string());
        }
    }
    if ring.len() > MAX_COMMITTED_TX_RING {
        let drop_n = ring.len() - MAX_COMMITTED_TX_RING;
        ring.drain(0..drop_n);
    }
    ring
}

/// P0.2 + P1.9 + P1.10: Fail-closed CAS exclusion against unresolved `disk-tx/pending.json` OR
/// retained `disk-tx/pending-priors` (unconfirmed journal unlink dir-fsync)!
/// Only proven `NotFound` on BOTH permits an unrelated CAS head write!
fn ensure_no_conflicting_pending_disk_tx(
    dir: &Path,
    allowed_tx_id: Option<&str>,
) -> Result<(), String> {
    let tx_dir = dir.join("disk-tx");
    let pending = tx_dir.join("pending.json");
    match fs::symlink_metadata(&pending) {
        Ok(meta) if meta.is_file() => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct PendingCasPeek {
                #[serde(default)]
                cas_commit: Option<PendingCasMarkerPeek>,
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct PendingCasMarkerPeek {
                #[serde(default)]
                tx_id: String,
            }
            let raw = fs::read(&pending)
                .map_err(|e| format!("read pending disk-tx {}: {e}", pending.display()))?;
            let parsed: PendingCasPeek = serde_json::from_slice(&raw)
                .map_err(|e| format!("corrupt pending disk-tx {}: {e}", pending.display()))?;
            if let (Some(want), Some(marker)) = (allowed_tx_id, parsed.cas_commit.as_ref()) {
                if !want.is_empty() && marker.tx_id == want {
                    return Ok(());
                }
            }
            return Err(format!(
                "Unresolved disk-transaction recovery journal exists at {}; recover workspace before advancing CAS head.",
                pending.display()
            ));
        }
        Ok(_) => {
            return Err(format!(
                "Refusing CAS write: unexpected non-regular file at {}.",
                pending.display()
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "Refusing CAS write: cannot inspect pending disk-tx {}: {e}",
                pending.display()
            ));
        }
    }
    // P1.10: Even if `pending.json` was unlinked, retained `pending-priors` indicates an
    // unconfirmed `tx_dir` fsync; block unrelated CAS writes until recovery confirms durability!
    let priors = tx_dir.join("pending-priors");
    match fs::symlink_metadata(&priors) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err(format!(
            "Unconfirmed disk-transaction cleanup (pending-priors retained) at {}; recover workspace before advancing CAS head.",
            priors.display()
        )),
        Err(e) => Err(format!(
            "Refusing CAS write: cannot inspect disk-tx priors {}: {e}",
            priors.display()
        )),
    }
}

/// P0.2: Verify existing on-disk CAS blob bytes match `sha`; if missing or truncated/corrupted,
/// retrieve verified bytes via `blobs.get_checked(sha)` and atomically write/heal `blobs/<sha>`!
fn ensure_cas_blob_verified(
    blobs_dir: &Path,
    sha: &str,
    blobs: &BlobStore,
    context: &str,
) -> Result<(), String> {
    let p = blobs_dir.join(sha);
    match fs::read(&p) {
        Ok(existing) => {
            if crate::dotproj::sha256_hex(&existing) == sha {
                return Ok(());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "CAS integrity error reading existing blob `{sha}` ({context}): {e}"
            ));
        }
    }
    let bytes = blobs
        .get_checked(sha)
        .map_err(|e| format!("Cannot persist {context}: {e}"))?;
    write_file_atomic(&p, bytes.as_ref()).map_err(|e| format!("write blob {sha}: {e}"))
}

/// P0.2: Verify existing on-disk CAS tree JSON parses and matches `tree_sha`; if missing or
/// corrupted, serialize `tree` and atomically write/heal `trees/<tree_sha>.json`!
fn ensure_cas_tree_verified(
    trees_dir: &Path,
    tree_sha: &str,
    tree: &TreeSnapshot,
) -> Result<(), String> {
    let p = trees_dir.join(format!("{tree_sha}.json"));
    match fs::read(&p) {
        Ok(existing) => {
            if serde_json::from_slice::<TreeSnapshot>(&existing)
                .ok()
                .is_some_and(|parsed| parsed.compute_hash() == tree_sha)
            {
                return Ok(());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "CAS integrity error reading existing tree `{tree_sha}`: {e}"
            ));
        }
    }
    let raw = serde_json::to_vec(tree).map_err(|e| format!("serialize tree {tree_sha}: {e}"))?;
    write_file_atomic(&p, &raw).map_err(|e| format!("write tree {tree_sha}: {e}"))
}

pub fn read_head_generation(dir: &Path) -> Option<u64> {
    read_head_generation_strict(dir).ok().flatten()
}

pub(crate) fn next_head_generation_strict(dir: &Path) -> Result<u64, String> {
    Ok(read_head_generation_strict(dir)?
        .unwrap_or(0)
        .saturating_add(1))
}

fn prune_old_journals(dir: &Path, keep_name: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str != keep_name
            && (name_str == LEGACY_JOURNAL_FILE
                || (name_str.starts_with("journal-g") && name_str.ends_with(".jsonl")))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl GraphHistoryStore {
    // ── Git-clean Local Disk Persistence (`blobs/`, `trees/`, `journal-gN.jsonl`, `head.json`) ──

    pub fn save_to_dir(&self, dir: &Path) -> Result<(), String> {
        let _ = self.save_to_dir_with_meta(dir, None)?;
        Ok(())
    }

    pub fn save_to_dir_with_meta(
        &self,
        dir: &Path,
        draft_meta: Option<&PersistedDraftMeta>,
    ) -> Result<(u64, Option<String>), String> {
        self.save_to_dir_with_meta_and_tx(dir, draft_meta, None)
    }

    pub fn save_to_dir_with_meta_and_tx(
        &self,
        dir: &Path,
        draft_meta: Option<&PersistedDraftMeta>,
        committed_tx_id: Option<&str>,
    ) -> Result<(u64, Option<String>), String> {
        let lock = acquire_persist_lock(dir)?;
        self.save_to_dir_with_meta_and_tx_locked(dir, &lock, draft_meta, committed_tx_id)
    }

    /// P1.1 + P1.2: Shared object verification & directory durability barrier used by BOTH full
    /// and incremental CAS publication so every tree and blob that `load_from_dir_with_meta`
    /// requires is verified/healed on disk AND both `blobs/` and `trees/` directories are
    /// unconditionally fsynced before `head.json` can advance (closing retry durability windows).
    fn ensure_cas_objects_verified(
        &self,
        blobs_dir: &Path,
        trees_dir: &Path,
        include_unreferenced_pool: bool,
        draft_meta: Option<&PersistedDraftMeta>,
    ) -> Result<(), String> {
        create_dir_all_durable(blobs_dir).map_err(|e| format!("create blobs dir: {e}"))?;
        create_dir_all_durable(trees_dir).map_err(|e| format!("create trees dir: {e}"))?;

        let mut verified_blobs: BTreeSet<String> = BTreeSet::new();
        let mut verified_trees: BTreeSet<String> = BTreeSet::new();
        let mut check_blob = |sha: &str, context: &str| -> Result<(), String> {
            if verified_blobs.insert(sha.to_string()) {
                ensure_cas_blob_verified(blobs_dir, sha, &self.blobs, context)?;
            }
            Ok(())
        };

        if include_unreferenced_pool {
            for sha in self.blobs.all_hashes() {
                check_blob(&sha, "store blob")?;
            }
        }

        // Verify the exact canonical hierarchical closure `load_from_dir_with_meta` requires:
        // live tree, every journaled beat's tree (doc blobs + DesignMembership::Explicit asset &
        // slot blobs), every beat's surface snapshots, AND draft_meta blob refs (`PublishedBlob` +
        // beat-keyed `companion_states`).
        let mut required_tree_shas: Vec<&str> = Vec::with_capacity(self.beats.len() + 1);
        required_tree_shas.push(&self.live_tree_sha256);
        for beat in &self.beats {
            required_tree_shas.push(&beat.tree_sha256);
        }
        if include_unreferenced_pool {
            for sha in self.trees.keys() {
                required_tree_shas.push(sha.as_str());
            }
        }
        for tree_sha in required_tree_shas {
            if !verified_trees.insert(tree_sha.to_string()) {
                continue;
            }
            let tree = self.trees.get(tree_sha).ok_or_else(|| {
                format!("CAS integrity error: required tree `{tree_sha}` missing from store.")
            })?;
            let mut tree_blobs = BTreeSet::new();
            tree.collect_reachable_blobs(&mut tree_blobs);
            for blob_sha in tree_blobs {
                check_blob(&blob_sha, &format!("tree `{tree_sha}` reachable blob"))?;
            }
            ensure_cas_tree_verified(trees_dir, tree_sha, tree.as_ref())?;
        }
        for beat in &self.beats {
            for snap in &beat.surface_snaps {
                check_blob(
                    &snap.png_sha256,
                    &format!("beat `{}` surface snap png", beat.id),
                )?;
                if let Some(ref rects_sha) = snap.rects_sha256 {
                    check_blob(
                        rects_sha,
                        &format!("beat `{}` surface snap rects", beat.id),
                    )?;
                }
            }
        }
        if let Some(meta) = draft_meta {
            let mut meta_blobs = BTreeSet::new();
            meta.collect_reachable_blobs(&mut meta_blobs);
            for sha in meta_blobs {
                check_blob(&sha, "draft_meta provenance/companion blob")?;
            }
        }

        // P1.2: Always fsync both object directories even when pre-existing object bytes already
        // matched on disk, so a retry after an earlier object-directory fsync failure still
        // establishes namespace durability before `head.json` is installed!
        sync_dir(blobs_dir)
            .map_err(|e| format!("fsync CAS blobs directory {}: {e}", blobs_dir.display()))?;
        sync_dir(trees_dir)
            .map_err(|e| format!("fsync CAS trees directory {}: {e}", trees_dir.display()))?;
        Ok(())
    }

    fn requires_v2_head_format(
        &self,
        draft_meta: Option<&PersistedDraftMeta>,
        has_annotation_mutations: bool,
    ) -> bool {
        if has_annotation_mutations {
            return true;
        }
        if draft_meta.is_some_and(PersistedDraftMeta::has_v2_features) {
            return true;
        }
        if self.ref_visibilities.values().any(|v| !v.is_public()) {
            return true;
        }
        if self.beats.iter().any(|b| {
            !b.visibility.is_public()
                || !b.parent_disclosure.is_public()
                || !b.merge_parent_disclosures.is_empty()
                || !b.private_compacted_ancestors.is_empty()
                || b.private_compacted_parent_hops > 0
        }) {
            return true;
        }
        if !self.live_meta.design_membership.is_legacy()
            || self
                .trees
                .values()
                .any(|t| !t.meta.design_membership.is_legacy())
        {
            return true;
        }
        false
    }

    fn serialize_head_json(
        &self,
        generation: u64,
        journal_file: &str,
        committed_journal_bytes: u64,
        last_committed_tx_id: Option<&str>,
        committed_tx_ids: &Vec<String>,
        draft_meta: Option<&PersistedDraftMeta>,
        has_annotation_mutations: bool,
    ) -> Result<Vec<u8>, String> {
        let use_v2 = self.requires_v2_head_format(draft_meta, has_annotation_mutations);
        if use_v2 {
            let mut refs_v2: BTreeMap<String, RefEntryV2> = BTreeMap::new();
            for (name, beat_id) in &self.refs {
                refs_v2.insert(
                    name.clone(),
                    RefEntryV2 {
                        beat_id: beat_id.clone(),
                        visibility: self.ref_visibility(name),
                    },
                );
            }
            #[derive(Serialize)]
            struct HeadMetaV2<'a> {
                #[serde(rename = "schemaVersion")]
                schema_version: u32,
                generation: u64,
                journal_file: &'a str,
                live_beat_id: &'a str,
                live_tree_sha256: &'a str,
                #[serde(rename = "refsV2")]
                refs_v2: &'a BTreeMap<String, RefEntryV2>,
                undo_stack: &'a [String],
                undo_cursor: usize,
                rev: u64,
                next_seq: u64,
                committed_journal_bytes: u64,
                #[serde(skip_serializing_if = "Option::is_none")]
                last_committed_tx_id: Option<&'a str>,
                #[serde(skip_serializing_if = "Vec::is_empty")]
                committed_tx_ids: &'a Vec<String>,
                #[serde(skip_serializing_if = "Option::is_none")]
                draft_meta: Option<&'a PersistedDraftMeta>,
            }
            serde_json::to_vec_pretty(&HeadMetaV2 {
                schema_version: 2,
                generation,
                journal_file,
                live_beat_id: &self.live_beat_id,
                live_tree_sha256: &self.live_tree_sha256,
                refs_v2: &refs_v2,
                undo_stack: &self.undo_stack,
                undo_cursor: self.undo_cursor,
                rev: self.rev,
                next_seq: self.next_seq,
                committed_journal_bytes,
                last_committed_tx_id,
                committed_tx_ids,
                draft_meta,
            })
            .map_err(|e| format!("serialize v2 head.json: {e}"))
        } else {
            #[derive(Serialize)]
            struct HeadMetaV1<'a> {
                generation: u64,
                journal_file: &'a str,
                live_beat_id: &'a str,
                live_tree_sha256: &'a str,
                refs: &'a BTreeMap<String, String>,
                undo_stack: &'a [String],
                undo_cursor: usize,
                rev: u64,
                next_seq: u64,
                committed_journal_bytes: u64,
                #[serde(skip_serializing_if = "Option::is_none")]
                last_committed_tx_id: Option<&'a str>,
                #[serde(skip_serializing_if = "Vec::is_empty")]
                committed_tx_ids: &'a Vec<String>,
                #[serde(skip_serializing_if = "Option::is_none")]
                draft_meta: Option<&'a PersistedDraftMeta>,
            }
            serde_json::to_vec_pretty(&HeadMetaV1 {
                generation,
                journal_file,
                live_beat_id: &self.live_beat_id,
                live_tree_sha256: &self.live_tree_sha256,
                refs: &self.refs,
                undo_stack: &self.undo_stack,
                undo_cursor: self.undo_cursor,
                rev: self.rev,
                next_seq: self.next_seq,
                committed_journal_bytes,
                last_committed_tx_id,
                committed_tx_ids,
                draft_meta,
            })
            .map_err(|e| format!("serialize head.json: {e}"))
        }
    }

    pub fn save_to_dir_with_meta_and_tx_locked(
        &self,
        dir: &Path,
        lock: &PersistDirLock,
        draft_meta: Option<&PersistedDraftMeta>,
        committed_tx_id: Option<&str>,
    ) -> Result<(u64, Option<String>), String> {
        lock.assert_matches(dir)?;
        ensure_no_conflicting_pending_disk_tx(dir, committed_tx_id)?;
        let blobs_dir = dir.join("blobs");
        let trees_dir = dir.join("trees");
        self.ensure_cas_objects_verified(&blobs_dir, &trees_dir, true, draft_meta)?;
        let mut journal = String::new();
        for beat in &self.beats {
            let line = serde_json::to_string(beat)
                .map_err(|e| format!("serialize beat {}: {e}", beat.id))?;
            journal.push_str(&line);
            journal.push('\n');
        }
        let prev_info = read_head_commit_info_strict(dir)?;
        let generation = prev_info
            .as_ref()
            .map(|(g, _, _)| *g)
            .unwrap_or(0)
            .saturating_add(1);
        let (prev_last_tx, prev_ring) = match prev_info {
            Some((_, last_tx, ring)) => (last_tx, ring),
            None => (None, Vec::new()),
        };
        let effective_last_tx: Option<String> = committed_tx_id
            .map(str::to_string)
            .or_else(|| prev_last_tx.clone());
        let committed_tx_ids = push_committed_tx_ring(prev_ring, prev_last_tx, committed_tx_id);

        let journal_file = format!("journal-g{generation}.jsonl");
        write_file_atomic(&dir.join(&journal_file), journal.as_bytes())
            .map_err(|e| format!("write journal: {e}"))?;
        let committed_journal_bytes = journal.len() as u64;

        let head_json = self.serialize_head_json(
            generation,
            &journal_file,
            committed_journal_bytes,
            effective_last_tx.as_deref(),
            &committed_tx_ids,
            draft_meta,
            false,
        )?;
        crate::sessions::maybe_inject_test_cas_pre_rename_fault()?;
        let head_sync_warn = write_head_atomic(&dir.join("head.json"), &head_json)
            .map_err(|e| format!("write head.json: {e}"))?;
        if head_sync_warn.is_none() {
            prune_old_journals(dir, &journal_file);
        }
        Ok((generation, head_sync_warn))
    }

    /// Durable incremental persistence for `HistoryAnnotationPlan` (`bookmark_beat` /
    /// `add_beat_note` — Gate B11): appends an [`AnnotationMutationRecord`] to the active journal
    /// (upgrading `head.json` to structural v2 `refsV2` so v1 readers fail closed instead of
    /// failing to parse annotation records), or falls back to a full rewrite when needed.
    pub fn append_annotation_mutation_locked(
        &self,
        dir: &Path,
        lock: &PersistDirLock,
        beat_id: &str,
        draft_meta: Option<&PersistedDraftMeta>,
    ) -> Result<(u64, Option<String>), String> {
        use std::io::Write as _;
        lock.assert_matches(dir)?;
        ensure_no_conflicting_pending_disk_tx(dir, None)?;
        let Some(beat) = self.get_beat(beat_id) else {
            return Err(format!("Cannot persist annotation: beat `{beat_id}` not found."));
        };
        let head_path = dir.join("head.json");
        let head_raw = match fs::read(&head_path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
            }
            Err(e) => return Err(format!("read {}: {e}", head_path.display())),
        };
        #[derive(Deserialize)]
        struct PrevAnnHead {
            #[serde(default)]
            generation: u64,
            #[serde(default)]
            journal_file: Option<String>,
            live_beat_id: String,
            live_tree_sha256: String,
            #[serde(default)]
            refs: Option<BTreeMap<String, String>>,
            #[serde(default, rename = "refsV2")]
            refs_v2: Option<BTreeMap<String, RefEntryV2>>,
            #[serde(default)]
            committed_journal_bytes: Option<u64>,
            #[serde(default)]
            last_committed_tx_id: Option<String>,
            #[serde(default)]
            committed_tx_ids: Vec<String>,
        }
        let prev: PrevAnnHead = serde_json::from_slice(&head_raw)
            .map_err(|e| format!("corrupt head.json at {}: {e}", head_path.display()))?;
        let ctx = format!(" at {}", head_path.display());
        let _ = decode_head_refs(
            prev.generation,
            &prev.live_beat_id,
            prev.refs,
            prev.refs_v2,
            &ctx,
        )?;
        let journal_file = prev
            .journal_file
            .clone()
            .unwrap_or_else(|| LEGACY_JOURNAL_FILE.to_string());
        let journal_path = dir.join(&journal_file);
        let physical_len = match fs::metadata(&journal_path) {
            Ok(m) => m.len(),
            Err(_) => {
                return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
            }
        };
        if prev.committed_journal_bytes != Some(physical_len)
            || prev.live_beat_id != self.live_beat_id
            || prev.live_tree_sha256 != self.live_tree_sha256
        {
            return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
        }
        let rec = AnnotationMutationRecord::from_beat(beat);
        let mut line = serde_json::to_string(&rec)
            .map_err(|e| format!("serialize annotation mutation for {beat_id}: {e}"))?;
        line.push('\n');
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(&journal_path)
            .map_err(|e| format!("open journal for annotation append: {e}"))?;
        f.write_all(line.as_bytes())
            .map_err(|e| format!("append annotation mutation: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("sync journal after annotation append: {e}"))?;
        let committed_journal_bytes = f
            .metadata()
            .map_err(|e| format!("stat journal: {e}"))?
            .len();
        let next_gen = prev.generation.saturating_add(1);
        let committed_tx_ids =
            push_committed_tx_ring(prev.committed_tx_ids, prev.last_committed_tx_id.clone(), None);
        let head_json = self.serialize_head_json(
            next_gen,
            &journal_file,
            committed_journal_bytes,
            prev.last_committed_tx_id.as_deref(),
            &committed_tx_ids,
            draft_meta,
            true,
        )?;
        let head_sync_warn = write_head_atomic(&head_path, &head_json)
            .map_err(|e| format!("write head.json: {e}"))?;
        Ok((next_gen, head_sync_warn))
    }

    /// Incremental persistence: writes newly added blobs/trees for the latest beat and referenced
    /// trees before atomically updating `head.json`. Falls back to a fresh generation `save_to_dir`
    /// whenever `main` changed, sibling refs diverged (e.g. post-hydration beat-ID reassignment),
    /// or the physical journal length differs from `committed_journal_bytes` (e.g. a torn tail
    /// from an interrupted prior append). Fails closed if an existing `head.json` is corrupt.
    pub fn append_latest_beat_to_dir(&self, dir: &Path) -> Result<(), String> {
        let _ = self.append_latest_beat_to_dir_with_meta(dir, None)?;
        Ok(())
    }

    pub fn append_latest_beat_to_dir_with_meta(
        &self,
        dir: &Path,
        draft_meta: Option<&PersistedDraftMeta>,
    ) -> Result<(u64, Option<String>), String> {
        let lock = acquire_persist_lock(dir)?;
        self.append_latest_beat_to_dir_with_meta_locked(dir, &lock, draft_meta)
    }

    pub fn append_latest_beat_to_dir_with_meta_locked(
        &self,
        dir: &Path,
        lock: &PersistDirLock,
        draft_meta: Option<&PersistedDraftMeta>,
    ) -> Result<(u64, Option<String>), String> {
        use std::io::Write as _;
        lock.assert_matches(dir)?;
        ensure_no_conflicting_pending_disk_tx(dir, None)?;
        let blobs_dir = dir.join("blobs");
        let trees_dir = dir.join("trees");
        let head_path = dir.join("head.json");
        let head_raw = match fs::read(&head_path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
            }
            Err(e) => return Err(format!("read {}: {e}", head_path.display())),
        };
        let Some(latest) = self.beats.last() else {
            return read_head_generation_strict(dir).map(|g| (g.unwrap_or(0), None));
        };
        #[derive(Deserialize)]
        struct PrevHeadCheck {
            #[serde(default)]
            generation: u64,
            #[serde(default)]
            journal_file: Option<String>,
            live_beat_id: String,
            live_tree_sha256: String,
            #[serde(default)]
            refs: Option<BTreeMap<String, String>>,
            #[serde(default, rename = "refsV2")]
            refs_v2: Option<BTreeMap<String, RefEntryV2>>,
            next_seq: u64,
            #[serde(default)]
            committed_journal_bytes: Option<u64>,
            #[serde(default)]
            last_committed_tx_id: Option<String>,
            #[serde(default)]
            committed_tx_ids: Vec<String>,
        }
        let prev: PrevHeadCheck = serde_json::from_slice(&head_raw)
            .map_err(|e| format!("corrupt head.json at {}: {e}", head_path.display()))?;
        let ctx = format!(" at {}", head_path.display());
        let prev_was_v2 = prev.refs_v2.is_some();
        let (prev_refs, _) = decode_head_refs(
            prev.generation,
            &prev.live_beat_id,
            prev.refs,
            prev.refs_v2,
            &ctx,
        )?;
        let journal_file = prev
            .journal_file
            .clone()
            .unwrap_or_else(|| LEGACY_JOURNAL_FILE.to_string());
        let journal_path = dir.join(&journal_file);
        let physical_len = match fs::metadata(&journal_path) {
            Ok(m) => m.len(),
            Err(_) => {
                return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
            }
        };
        // Every ref other than the single ref pointing to `latest.id` must match `prev_refs`
        // exactly; otherwise beat IDs or sibling refs diverged and require a clean generation.
        let mut refs_compatible = true;
        for (k, prev_beat) in &prev_refs {
            match self.refs.get(k) {
                Some(cur_beat) if cur_beat == prev_beat || cur_beat == &latest.id => {}
                _ => {
                    refs_compatible = false;
                    break;
                }
            }
        }
        if refs_compatible {
            for (k, cur_beat) in &self.refs {
                if !prev_refs.contains_key(k) && cur_beat != &latest.id {
                    refs_compatible = false;
                    break;
                }
            }
        }
        let needs_full_sync = prev.live_beat_id != self.live_beat_id
            || prev.live_tree_sha256 != self.live_tree_sha256
            || prev.next_seq + 1 != self.next_seq
            || !refs_compatible
            || prev.committed_journal_bytes != Some(physical_len);
        if needs_full_sync {
            return self.save_to_dir_with_meta_and_tx_locked(dir, lock, draft_meta, None);
        }
        self.ensure_cas_objects_verified(&blobs_dir, &trees_dir, false, draft_meta)?;
        let mut line = serde_json::to_string(latest)
            .map_err(|e| format!("serialize beat {}: {e}", latest.id))?;
        line.push('\n');
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(&journal_path)
            .map_err(|e| format!("open journal for append: {e}"))?;
        f.write_all(line.as_bytes())
            .map_err(|e| format!("append journal: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("sync journal: {e}"))?;
        let committed_journal_bytes = f
            .metadata()
            .map_err(|e| format!("stat journal: {e}"))?
            .len();

        let next_gen = prev.generation.saturating_add(1);
        let committed_tx_ids =
            push_committed_tx_ring(prev.committed_tx_ids, prev.last_committed_tx_id.clone(), None);
        let head_json = self.serialize_head_json(
            next_gen,
            &journal_file,
            committed_journal_bytes,
            prev.last_committed_tx_id.as_deref(),
            &committed_tx_ids,
            draft_meta,
            prev_was_v2,
        )?;
        let head_sync_warn = write_head_atomic(&dir.join("head.json"), &head_json)
            .map_err(|e| format!("write head.json: {e}"))?;
        Ok((next_gen, head_sync_warn))
    }

    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        Ok(Self::load_from_dir_with_meta(dir)?.store)
    }

    pub fn load_from_dir_with_meta(dir: &Path) -> Result<LoadedHistoryWithMeta, String> {
        #[derive(Deserialize)]
        struct HeadMeta {
            #[serde(default)]
            generation: u64,
            #[serde(default)]
            journal_file: Option<String>,
            live_beat_id: String,
            live_tree_sha256: String,
            #[serde(default)]
            refs: Option<BTreeMap<String, String>>,
            #[serde(default, rename = "refsV2")]
            refs_v2: Option<BTreeMap<String, RefEntryV2>>,
            undo_stack: Vec<String>,
            undo_cursor: usize,
            rev: u64,
            next_seq: u64,
            #[serde(default)]
            committed_journal_bytes: Option<u64>,
            #[serde(default)]
            draft_meta: Option<PersistedDraftMeta>,
        }
        let head_raw = fs::read(dir.join("head.json")).map_err(|e| format!("read head.json: {e}"))?;
        let head: HeadMeta =
            serde_json::from_slice(&head_raw).map_err(|e| format!("parse head.json: {e}"))?;
        let (refs, ref_visibilities) = decode_head_refs(
            head.generation,
            &head.live_beat_id,
            head.refs,
            head.refs_v2,
            "",
        )?;

        let journal_name = head
            .journal_file
            .as_deref()
            .filter(|s| !s.is_empty() && !s.contains('/') && !s.contains('\\'))
            .unwrap_or(LEGACY_JOURNAL_FILE);
        let mut journal_bytes =
            fs::read(dir.join(journal_name)).map_err(|e| format!("read {journal_name}: {e}"))?;
        if let Some(committed_len) = head.committed_journal_bytes {
            let max_len = committed_len as usize;
            if journal_bytes.len() < max_len {
                return Err(format!(
                    "journal `{journal_name}` truncated ({} bytes < committed {max_len} bytes)",
                    journal_bytes.len()
                ));
            }
            if journal_bytes.len() > max_len {
                // Trim any torn/uncommitted tail appended after the last atomic `head.json`.
                // Subsequent persistence sees `physical_len != committed_journal_bytes` and writes
                // a brand-new clean generation file instead of appending onto the torn tail.
                journal_bytes.truncate(max_len);
            }
        }
        let journal_raw = String::from_utf8(journal_bytes)
            .map_err(|e| format!("decode journal utf8: {e}"))?;
        let mut beats: Vec<HistoryBeat> = Vec::new();
        let mut beat_index: HashMap<String, usize> = HashMap::new();
        for (line_no, line) in journal_raw.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            // Phase 2: replay durable `AnnotationMutationRecord` lines onto existing beats!
            if line.contains("\"recordKind\"") && line.contains(AnnotationMutationRecord::KIND) {
                let ann: AnnotationMutationRecord = serde_json::from_str(line)
                    .map_err(|e| format!("parse annotation line {}: {e}", line_no + 1))?;
                if let Some(&idx) = beat_index.get(&ann.beat_id) {
                    if let Some(beat) = beats.get_mut(idx) {
                        beat.bookmarked = ann.bookmarked;
                        beat.bookmark_note = ann.bookmark_note;
                        beat.notes = ann.notes;
                    }
                }
                continue;
            }
            let beat: HistoryBeat = serde_json::from_str(line)
                .map_err(|e| format!("parse journal line {}: {e}", line_no + 1))?;
            beat_index.insert(beat.id.clone(), beats.len());
            beats.push(beat);
        }

        // Validate every ref in `head.refs` points to a real beat in the journal (fail closed on
        // dangling refs so corrupt heads never silently drop Takes!).
        for (ref_name, beat_id) in &refs {
            if !beat_index.contains_key(beat_id) {
                return Err(format!(
                    "dangling ref `{ref_name}` points to missing beat `{beat_id}`"
                ));
            }
        }

        let mut trees = HashMap::new();
        let mut needed_blobs = BTreeSet::new();
        let mut load_tree = |sha: &str, blobs_out: &mut BTreeSet<String>| -> Result<(), String> {
            if trees.contains_key(sha) {
                return Ok(());
            }
            let raw = fs::read(dir.join("trees").join(format!("{sha}.json")))
                .map_err(|e| format!("read tree {sha}: {e}"))?;
            let tree: TreeSnapshot =
                serde_json::from_slice(&raw).map_err(|e| format!("parse tree {sha}: {e}"))?;
            let computed = tree.compute_hash();
            if computed != sha {
                return Err(format!(
                    "corrupt CAS tree `{sha}`: computed hash `{computed}` does not match"
                ));
            }
            tree.collect_reachable_blobs(blobs_out);
            trees.insert(sha.to_string(), Arc::new(tree));
            Ok(())
        };

        load_tree(&head.live_tree_sha256, &mut needed_blobs)?;
        for beat in &beats {
            load_tree(&beat.tree_sha256, &mut needed_blobs)?;
            for snap in &beat.surface_snaps {
                needed_blobs.insert(snap.png_sha256.clone());
                if let Some(ref r) = snap.rects_sha256 {
                    needed_blobs.insert(r.clone());
                }
            }
        }
        if let Some(ref meta) = head.draft_meta {
            meta.collect_reachable_blobs(&mut needed_blobs);
        }

        let live_tree = trees
            .get(&head.live_tree_sha256)
            .ok_or_else(|| "Missing live tree after reload".to_string())?
            .clone();
        let live_text_shas: std::collections::HashSet<&str> = live_tree
            .docs
            .values()
            .filter(|d| d.kind == crate::workspace_store::DocKind::Text)
            .map(|d| d.sha256.as_str())
            .collect();

        let mut blobs = BlobStore::default();
        for sha in needed_blobs {
            let bytes = fs::read(dir.join("blobs").join(&sha))
                .map_err(|e| format!("read blob {sha}: {e}"))?;
            let actual_sha = crate::dotproj::sha256_hex(&bytes);
            if actual_sha != sha {
                return Err(format!(
                    "corrupt CAS blob `{sha}`: actual sha256 `{actual_sha}` does not match"
                ));
            }
            if live_text_shas.contains(sha.as_str()) {
                blobs.put_resident_with_hash(sha, bytes)?;
            } else {
                blobs.put_with_hash(sha, bytes)?;
            }
        }

        let had_embedded_meta = head.draft_meta.is_some();
        let draft_meta = head.draft_meta.unwrap_or_default();

        Ok(LoadedHistoryWithMeta {
            store: Self {
                blobs,
                trees,
                beats,
                beat_index,
                live_docs: live_tree.docs.clone(),
                live_meta: live_tree.meta.clone(),
                live_beat_id: head.live_beat_id,
                live_tree_sha256: head.live_tree_sha256,
                refs,
                ref_visibilities,
                undo_stack: head.undo_stack,
                undo_cursor: head.undo_cursor,
                rev: head.rev,
                next_seq: head.next_seq,
                last_coalesce_key: None,
                defer_auto_compact: false,
            },
            generation: head.generation,
            draft_meta,
            had_embedded_meta,
        })
    }
}

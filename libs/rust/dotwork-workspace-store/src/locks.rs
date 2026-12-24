//! Host-global OS locks and cross-anchor ownership records for `dotwork-workspace-store`.
//!
//! Enforces the global strict lock hierarchy (Contract 2.1):
//! 1. `PersistDirGuard` (`.dotwork-persist.lock` — in-process condvar + OS exclusive `flock`)
//! 2. `SortedPhysicalDestGuards` (host-global, preserving ALL SIX guarantees):
//!    1. Host-global OS `flock` (`try_lock` + short backoff) keyed by canonical physical destination
//!    2. Process-local zero-leak condvar exclusion
//!    3. Canonical symlink-free deduplicated lexically sorted destination identities
//!    4. Bounded acquisition deadlines (`DOTWORK_LOCK_TIMEOUT_MS`, default 15s)
//!    5. Persistent active-owner markers (`dest-<sha>.owner.json`)
//!    6. Foreign-owner recovery checks across independent persistence anchors

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::faults::maybe_trigger_test_dest_lock_barrier;
use crate::fs_durable::{
    canonical_or_absolute, create_dir_all_durable, fsync_dir_checked, lock_acquire_timeout,
    remove_file_not_found_ok, sha256_hex, write_file_synced_exclusive,
};

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
const UNIX_O_NOFOLLOW: i32 = 0x0100;

#[cfg(target_os = "linux")]
const UNIX_O_NOFOLLOW: i32 = 0x20000;

#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly",
        target_os = "linux"
    ))
))]
const UNIX_O_NOFOLLOW: i32 = 0;

// ═════════════════════════════════════════════════════════════════════════════
// 1. PersistDirGuard (`.dotwork-persist.lock`)
// ═════════════════════════════════════════════════════════════════════════════

struct InprocPersistGuard {
    key: PathBuf,
}

fn inproc_persist_lock_table() -> &'static (Mutex<HashSet<PathBuf>>, Condvar) {
    static LOCKS: OnceLock<(Mutex<HashSet<PathBuf>>, Condvar)> = OnceLock::new();
    LOCKS.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

fn acquire_inproc_persist_lock(
    canon: &Path,
    deadline: Instant,
) -> Result<InprocPersistGuard, String> {
    let (mu, cv) = inproc_persist_lock_table();
    let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
    while held.contains(canon) {
        let now = Instant::now();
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
    Ok(InprocPersistGuard { key })
}

impl Drop for InprocPersistGuard {
    fn drop(&mut self) {
        let (mu, cv) = inproc_persist_lock_table();
        let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
        held.remove(&self.key);
        cv.notify_all();
    }
}

/// Exclusive persistence-directory guard (`.dotwork-persist.lock`) serializing BOTH in-process
/// threads (condvar) AND cross-process writers (OS exclusive `File::try_lock()`).
///
/// Carries the canonical protected directory identity so locked journal & CAS APIs fail closed
/// if passed a guard acquired for a different directory.
pub struct PersistDirGuard {
    canon_dir: PathBuf,
    _inproc: InprocPersistGuard,
    _lock_file: fs::File,
}

impl PersistDirGuard {
    /// Canonical absolute persistence directory protected by this held lock.
    pub fn dir(&self) -> &Path {
        &self.canon_dir
    }

    pub fn assert_matches(&self, dir: &Path) -> Result<(), String> {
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

    /// Verify this held guard owns the parent persist directory of a `disk-tx` journal directory,
    /// making unlocked journal writes impossible at the type boundary.
    pub fn assert_matches_tx_dir(&self, tx_dir: &Path) -> Result<(), String> {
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

/// Acquire `<dir>/.dotwork-persist.lock` using the default bounded deadline (`DOTWORK_LOCK_TIMEOUT_MS`).
pub fn acquire_persist_lock(dir: &Path) -> Result<PersistDirGuard, String> {
    acquire_persist_lock_with_timeout(dir, lock_acquire_timeout())
}

/// Acquire `<dir>/.dotwork-persist.lock` with an explicit bounded deadline across BOTH
/// in-process condvar wait and OS exclusive file lock (`try_lock` + short backoff).
pub fn acquire_persist_lock_with_timeout(
    dir: &Path,
    timeout: Duration,
) -> Result<PersistDirGuard, String> {
    let deadline = Instant::now() + timeout;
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
                let now = Instant::now();
                if now >= deadline {
                    return Err(format!(
                        "Timed out waiting for OS persistence lock `{}`.",
                        lock_path.display()
                    ));
                }
                let sleep_dur = Duration::from_millis(backoff_ms)
                    .min(deadline.saturating_duration_since(now));
                std::thread::sleep(sleep_dur);
                backoff_ms = (backoff_ms * 2).min(10);
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(format!(
                    "acquire OS exclusive lock {}: {e}",
                    lock_path.display()
                ));
            }
        }
    }
    Ok(PersistDirGuard {
        canon_dir,
        _inproc: inproc,
        _lock_file: file,
    })
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. Host-Global SortedPhysicalDestGuards & Persistent Active-Owner Markers
// ═════════════════════════════════════════════════════════════════════════════

struct InprocDestLockGuard {
    key: PathBuf,
}

fn inproc_dest_lock_table() -> &'static (Mutex<HashSet<PathBuf>>, Condvar) {
    static DEST_LOCKS: OnceLock<(Mutex<HashSet<PathBuf>>, Condvar)> = OnceLock::new();
    DEST_LOCKS.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

fn acquire_inproc_dest_lock(
    canon: &Path,
    deadline: Instant,
) -> Result<InprocDestLockGuard, String> {
    let (mu, cv) = inproc_dest_lock_table();
    let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
    while held.contains(canon) {
        let now = Instant::now();
        if now >= deadline {
            return Err(format!(
                "Timed out waiting for in-process destination lock on `{}`.",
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
    Ok(InprocDestLockGuard { key })
}

impl Drop for InprocDestLockGuard {
    fn drop(&mut self) {
        let (mu, cv) = inproc_dest_lock_table();
        let mut held = mu.lock().unwrap_or_else(|p| p.into_inner());
        held.remove(&self.key);
        cv.notify_all();
    }
}

/// Host-global exclusive locks keyed by canonical physical destination path (acquired strictly in
/// ascending lexicographic order AFTER any `PersistDirGuard`), shared by forward publication,
/// crash recovery, room persistence, artifact sidecars, and remote Save-As!
pub struct SortedPhysicalDestGuards {
    locked_paths: BTreeSet<PathBuf>,
    _guards: Vec<(InprocDestLockGuard, fs::File)>,
}

impl SortedPhysicalDestGuards {
    pub fn empty() -> Self {
        Self {
            locked_paths: BTreeSet::new(),
            _guards: Vec::new(),
        }
    }

    pub fn locked_paths(&self) -> &BTreeSet<PathBuf> {
        &self.locked_paths
    }

    pub fn is_empty(&self) -> bool {
        self.locked_paths.is_empty()
    }
}

/// Resolve the persistent, non-`/tmp` destination lock & ownership coordination directory.
/// Priority:
/// 1. `DOTWORK_DEST_LOCKS_DIR`
/// 2. `$XDG_STATE_HOME/dotwork/dest-locks`
/// 3. `$HOME/.dotwork/dest-locks` (Unix) / `%LOCALAPPDATA%\dotwork\dest-locks` (Windows)
pub fn resolve_physical_dest_lock_dir() -> Result<PathBuf, String> {
    if let Some(explicit) = std::env::var_os("DOTWORK_DEST_LOCKS_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(explicit));
    }
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join("dotwork").join("dest-locks"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home).join(".dotwork").join("dest-locks"));
    }
    #[cfg(windows)]
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(local_app).join("dotwork").join("dest-locks"));
    }
    Err(
        "Cannot establish persistent destination lock namespace: set DOTWORK_DEST_LOCKS_DIR, XDG_STATE_HOME, or HOME."
            .to_string(),
    )
}

/// Validate (and optionally create with `0o700`) the persistent destination lock directory without
/// ever following symlinks or relaxing permissions to world-writable modes.
pub fn ensure_safe_dest_lock_dir(create: bool) -> Result<PathBuf, String> {
    let dir = resolve_physical_dest_lock_dir()?;
    match fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "Refusing symlink destination coordination directory `{}`.",
                    dir.display()
                ));
            }
            if !meta.is_dir() {
                return Err(format!(
                    "Destination coordination path `{}` is not a directory.",
                    dir.display()
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = meta.permissions().mode();
                if (mode & 0o002) != 0 {
                    return Err(format!(
                        "Refusing world-writable destination coordination directory `{}` (mode {:o}).",
                        dir.display(),
                        mode & 0o7777
                    ));
                }
            }
            Ok(dir)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !create {
                return Ok(dir);
            }
            let mut cur = dir.parent();
            while let Some(anc) = cur {
                match fs::symlink_metadata(anc) {
                    Ok(m) => {
                        if m.file_type().is_symlink() && anc == dir.parent().unwrap_or(anc) {
                            return Err(format!(
                                "Refusing symlink parent `{}` for destination coordination directory.",
                                anc.display()
                            ));
                        }
                        break;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        cur = anc.parent();
                    }
                    Err(err) => {
                        return Err(format!(
                            "Cannot inspect destination coordination parent `{}`: {err}",
                            anc.display()
                        ));
                    }
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                let mut missing: Vec<PathBuf> = Vec::new();
                let mut cur = dir.as_path();
                loop {
                    match fs::symlink_metadata(cur) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() || !meta.is_dir() {
                                return Err(format!(
                                    "Destination coordination ancestor `{}` is not a regular directory.",
                                    cur.display()
                                ));
                            }
                            break;
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                            missing.push(cur.to_path_buf());
                            match cur.parent() {
                                Some(p) if !p.as_os_str().is_empty() && p != cur => cur = p,
                                _ => break,
                            }
                        }
                        Err(err) => {
                            return Err(format!(
                                "Cannot inspect destination coordination path `{}`: {err}",
                                cur.display()
                            ));
                        }
                    }
                }
                for to_create in missing.into_iter().rev() {
                    let mut builder = fs::DirBuilder::new();
                    builder.mode(0o700);
                    match builder.create(&to_create) {
                        Ok(()) => {}
                        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(err) => {
                            return Err(format!(
                                "create persistent destination coordination dir {}: {err}",
                                to_create.display()
                            ));
                        }
                    }
                    if let Some(parent) = to_create.parent() {
                        if !parent.as_os_str().is_empty() {
                            fsync_dir_checked(parent).map_err(|err| {
                                format!(
                                    "fsync parent of destination coordination dir {}: {err}",
                                    to_create.display()
                                )
                            })?;
                        }
                    }
                }
                fsync_dir_checked(&dir).map_err(|err| {
                    format!(
                        "fsync destination coordination dir {}: {err}",
                        dir.display()
                    )
                })?;
            }
            #[cfg(not(unix))]
            {
                create_dir_all_durable(&dir).map_err(|err| {
                    format!(
                        "create persistent destination coordination dir {}: {err}",
                        dir.display()
                    )
                })?;
            }
            let meta = fs::symlink_metadata(&dir).map_err(|err| {
                format!(
                    "verify persistent destination coordination dir {}: {err}",
                    dir.display()
                )
            })?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "Destination coordination path `{}` is not a regular directory.",
                    dir.display()
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = meta.permissions().mode();
                if (mode & 0o002) != 0 {
                    return Err(format!(
                        "Refusing world-writable destination coordination directory `{}` (mode {:o}).",
                        dir.display(),
                        mode & 0o7777
                    ));
                }
            }
            Ok(dir)
        }
        Err(e) => Err(format!(
            "Cannot inspect destination coordination directory `{}`: {e}",
            dir.display()
        )),
    }
}

/// Durable cross-anchor ownership record written alongside `dest-<hash>.lock` while a disk
/// transaction holds an unresolved `pending.json` journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DestActiveTxOwner {
    pub tx_id: String,
    pub tx_dir: String,
    pub canon_dst: String,
}

pub fn dest_owner_record_path(canon: &Path) -> Result<PathBuf, String> {
    let dir = ensure_safe_dest_lock_dir(false)?;
    let key_hash = sha256_hex(canon.to_string_lossy().as_bytes());
    Ok(dir.join(format!("dest-{key_hash}.owner.json")))
}

pub fn read_dest_active_owner(canon: &Path) -> Result<Option<DestActiveTxOwner>, String> {
    let owner_path = dest_owner_record_path(canon)?;
    match fs::symlink_metadata(&owner_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "Refusing symlink destination owner record `{}`.",
                    owner_path.display()
                ));
            }
            let raw = fs::read(&owner_path).map_err(|e| {
                format!(
                    "read destination owner record {}: {e}",
                    owner_path.display()
                )
            })?;
            let owner: DestActiveTxOwner = serde_json::from_slice(&raw).map_err(|e| {
                format!(
                    "corrupt destination owner record {}: {e}",
                    owner_path.display()
                )
            })?;
            Ok(Some(owner))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "stat destination owner record {}: {e}",
            owner_path.display()
        )),
    }
}

pub fn write_dest_active_owners(
    canon_dsts: &BTreeSet<PathBuf>,
    tx_id: &str,
    tx_dir: &Path,
    pid: u32,
    nonce: u128,
) -> Result<(), String> {
    let lock_dir = ensure_safe_dest_lock_dir(true)?;
    let canon_tx_dir = canonical_or_absolute(tx_dir);
    for (idx, canon_dst) in canon_dsts.iter().enumerate() {
        let owner_path = dest_owner_record_path(canon_dst)?;
        if let Ok(m) = fs::symlink_metadata(&owner_path) {
            if m.file_type().is_symlink() {
                return Err(format!(
                    "Refusing to overwrite symlink destination owner record {}",
                    owner_path.display()
                ));
            }
        }
        let tmp = lock_dir.join(format!(".owner-{pid}-{nonce}-{idx}.tmp"));
        let payload = serde_json::to_vec(&DestActiveTxOwner {
            tx_id: tx_id.to_string(),
            tx_dir: canon_tx_dir.to_string_lossy().to_string(),
            canon_dst: canon_dst.to_string_lossy().to_string(),
        })
        .map_err(|e| format!("serialize destination owner: {e}"))?;
        write_file_synced_exclusive(&tmp, &payload)
            .map_err(|e| format!("write destination owner temp {}: {e}", tmp.display()))?;
        if let Err(e) = fs::rename(&tmp, &owner_path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "install destination owner {}: {e}",
                owner_path.display()
            ));
        }
    }
    fsync_dir_checked(&lock_dir)
}

pub fn clear_dest_active_owners(canon_dsts: &BTreeSet<PathBuf>, expected_tx_id: &str) {
    if expected_tx_id.is_empty() || canon_dsts.is_empty() {
        return;
    }
    let mut removed_any = false;
    for canon_dst in canon_dsts {
        if let Ok(Some(owner)) = read_dest_active_owner(canon_dst) {
            if owner.tx_id == expected_tx_id {
                if let Ok(owner_path) = dest_owner_record_path(canon_dst) {
                    if remove_file_not_found_ok(&owner_path).is_ok() {
                        removed_any = true;
                    }
                }
            }
        }
    }
    if removed_any {
        if let Ok(lock_dir) = ensure_safe_dest_lock_dir(false) {
            let _ = fsync_dir_checked(&lock_dir);
        }
    }
}

/// Inspect active-owner markers for `canon_dsts` while holding `SortedPhysicalDestGuards`:
/// fails closed if a foreign unresolved `pending.json` / `pending-priors` transaction still
/// claims any destination, and cleans up stale owner markers whose journal has already cleared.
pub fn check_foreign_active_owners(
    canon_dsts: &BTreeSet<PathBuf>,
    current_tx_dir: Option<&Path>,
    current_tx_id: Option<&str>,
) -> Result<(), String> {
    let canon_cur_tx = current_tx_dir.map(canonical_or_absolute);
    for canon_dst in canon_dsts {
        let Some(owner) = read_dest_active_owner(canon_dst)? else {
            continue;
        };
        if let Some(cur_id) = current_tx_id {
            if owner.tx_id == cur_id {
                continue;
            }
        }
        let owner_tx_dir = PathBuf::from(&owner.tx_dir);
        let same_anchor = canon_cur_tx
            .as_ref()
            .is_some_and(|cur| cur == &owner_tx_dir);
        if same_anchor {
            continue;
        }
        let pending_exists = !matches!(
            fs::symlink_metadata(owner_tx_dir.join("pending.json")),
            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
        );
        let priors_exists = !matches!(
            fs::symlink_metadata(owner_tx_dir.join("pending-priors")),
            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
        );
        if pending_exists || priors_exists {
            return Err(format!(
                "Refusing write to `{}`: unresolved cross-anchor disk transaction `{}` at `{}` requires recovery first.",
                canon_dst.display(),
                owner.tx_id,
                owner_tx_dir.display()
            ));
        }
        // Foreign journal is provably gone -> clear stale owner marker cleanly.
        if let Ok(owner_path) = dest_owner_record_path(canon_dst) {
            let _ = remove_file_not_found_ok(&owner_path);
        }
    }
    Ok(())
}

/// Acquire host-global sorted destination locks using the default bounded deadline.
pub fn acquire_physical_dest_locks(
    sorted_canon_dsts: &BTreeSet<PathBuf>,
) -> Result<SortedPhysicalDestGuards, String> {
    acquire_physical_dest_locks_with_timeout(sorted_canon_dsts, lock_acquire_timeout())
}

/// Acquire sorted host-global destination locks with an explicit bounded deadline across BOTH
/// in-process condvar waits and OS file locks (`try_lock` + short backoff). On timeout or error,
/// dropping `guards` atomically releases every partially acquired lock.
pub fn acquire_physical_dest_locks_with_timeout(
    sorted_canon_dsts: &BTreeSet<PathBuf>,
    timeout: Duration,
) -> Result<SortedPhysicalDestGuards, String> {
    if sorted_canon_dsts.is_empty() {
        return Ok(SortedPhysicalDestGuards {
            locked_paths: BTreeSet::new(),
            _guards: Vec::new(),
        });
    }
    let deadline = Instant::now() + timeout;
    let lock_dir = ensure_safe_dest_lock_dir(true)?;
    let mut guards = Vec::with_capacity(sorted_canon_dsts.len());
    for canon in sorted_canon_dsts {
        let inproc = acquire_inproc_dest_lock(canon, deadline)?;
        let key_hash = sha256_hex(canon.to_string_lossy().as_bytes());
        let lock_path = lock_dir.join(format!("dest-{key_hash}.lock"));
        if let Ok(m) = fs::symlink_metadata(&lock_path) {
            if m.file_type().is_symlink() {
                return Err(format!(
                    "Refusing symlink destination lock file `{}`.",
                    lock_path.display()
                ));
            }
        }
        let mut opts = fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
            if UNIX_O_NOFOLLOW != 0 {
                opts.custom_flags(UNIX_O_NOFOLLOW);
            }
        }
        let file = opts
            .open(&lock_path)
            .map_err(|e| format!("open destination lock {}: {e}", lock_path.display()))?;
        let mut backoff_ms: u64 = 1;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(format!(
                            "Timed out waiting for OS destination lock `{}`.",
                            lock_path.display()
                        ));
                    }
                    let sleep_dur = Duration::from_millis(backoff_ms)
                        .min(deadline.saturating_duration_since(now));
                    std::thread::sleep(sleep_dur);
                    backoff_ms = (backoff_ms * 2).min(10);
                }
                Err(fs::TryLockError::Error(e)) => {
                    return Err(format!(
                        "acquire OS destination lock {}: {e}",
                        lock_path.display()
                    ));
                }
            }
        }
        guards.push((inproc, file));
    }
    maybe_trigger_test_dest_lock_barrier();
    Ok(SortedPhysicalDestGuards {
        locked_paths: sorted_canon_dsts.clone(),
        _guards: guards,
    })
}

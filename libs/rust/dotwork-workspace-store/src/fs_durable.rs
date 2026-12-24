//! Safe OS durability helpers (`fsync`, atomic directory creation, canonical path resolution,
//! SHA-256 hashing, and bounded lock timeout configuration).

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Lowercase 64-char SHA-256 hex digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Default bounded wait for persistence and destination lock acquisition
/// (overridable via `DOTWORK_LOCK_TIMEOUT_MS` for deterministic timeout testing).
pub fn lock_acquire_timeout() -> Duration {
    if let Ok(raw) = std::env::var("DOTWORK_LOCK_TIMEOUT_MS") {
        if let Ok(ms) = raw.trim().parse::<u64>() {
            return Duration::from_millis(ms.max(10));
        }
    }
    Duration::from_secs(15)
}

/// Canonicalize `path` if it exists; otherwise canonicalize the deepest existing ancestor and
/// lexically normalize the remaining relative segments (`..` popped, `.` skipped).
pub fn canonical_or_absolute(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return c;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = abs.as_path();
    let base = loop {
        if let Ok(c) = fs::canonicalize(cur) {
            break c;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => break cur.to_path_buf(),
        }
    };
    let mut out = base;
    for seg in tail.into_iter().rev() {
        out.push(seg);
    }
    // Lexically clean any `.` / `..` segments that remained on non-existent roots.
    let mut normalized = PathBuf::new();
    for comp in out.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

#[cfg(unix)]
pub fn fsync_dir_checked(dir: &Path) -> Result<(), String> {
    let f = fs::File::open(dir)
        .map_err(|e| format!("open dir {} for fsync: {e}", dir.display()))?;
    f.sync_all()
        .map_err(|e| format!("fsync dir {}: {e}", dir.display()))
}

#[cfg(not(unix))]
pub fn fsync_dir_checked(_dir: &Path) -> Result<(), String> {
    Ok(())
}

/// Fail-closed parent-directory fsync (NEVER collapses metadata errors via `.is_dir()`!).
/// Skips ONLY when the directory is proven absent (`ErrorKind::NotFound`).
pub fn fsync_parent_dir_fail_closed(dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => fsync_dir_checked(dir),
        Ok(_) => Err(format!(
            "cannot fsync parent {}: path is not a directory",
            dir.display()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("stat parent dir {} for fsync: {e}", dir.display())),
    }
}

pub fn write_file_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_file_synced_with_mode(path, bytes, None)
}

pub fn write_file_synced_with_mode(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    f.write_all(bytes)?;
    #[cfg(unix)]
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(m))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    f.sync_all()
}

pub fn write_file_synced_exclusive(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Explicit `remove_file` treating ONLY `ErrorKind::NotFound` as absent and propagating
/// every other filesystem error.
pub fn remove_file_not_found_ok(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove {}: {e}", path.display())),
    }
}

fn sync_dir_io(dir: &Path) -> std::io::Result<()> {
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
/// Uses fail-closed `symlink_metadata` and keys durably confirmed directories by real filesystem
/// identity (`(dev, ino)` on Unix) so recreated directories are never falsely cached as synced.
pub fn create_dir_all_durable(dir: &Path) -> std::io::Result<()> {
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

    static CONFIRMED_SYNCED_DIRS: OnceLock<Mutex<HashSet<DirIdentity>>> = OnceLock::new();
    let confirmed = CONFIRMED_SYNCED_DIRS.get_or_init(|| Mutex::new(HashSet::new()));

    let mut missing: Vec<PathBuf> = Vec::new();
    let mut cur = dir;
    loop {
        match fs::symlink_metadata(cur) {
            Ok(meta) => {
                if !meta.is_dir() {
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
        if let Some(ref parent_canon) = first_existing_parent_canon {
            if let Ok(parent_ident) = dir_identity(parent_canon) {
                let mut guard = confirmed.lock().unwrap_or_else(|p| p.into_inner());
                guard.remove(&parent_ident);
            }
        }
        fs::create_dir_all(dir)?;
    }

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
        sync_dir_io(&d)?;
        let mut guard = confirmed.lock().unwrap_or_else(|p| p.into_inner());
        if guard.len() > 4096 {
            guard.clear();
        }
        guard.insert(ident);
    }
    Ok(())
}

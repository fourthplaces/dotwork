//! The local disk as a [`ProjectStore`] (native targets only; wasm builds leave this module out).
//!
//! - **Paths.** Every path is absolute; `..` is applied by name, then links are resolved for the
//!   part that exists ([`std::fs::canonicalize`]), so neither `..` nor a symlink reaches outside what
//!   the [`Roots`] allow. Under [`AccessPolicy::RootsOnly`] that is the configured roots; under
//!   [`AccessPolicy::LocalDesktop`] also the documents the designer opened.
//! - **Blobs** live under their own root, `<blob root>/sha256/<2 hex>/<64 hex>`, written once and
//!   checked against their id on every read. Path methods never reach the blob root, even when it
//!   sits inside a workspace root: blob bytes change only through [`ProjectStore::put_blob`].
//! - **Writes** take an exclusive OS lock ([`File::lock`]: `flock` on macOS and Linux, `LockFileEx`
//!   on Windows) on `.<name>.lock` beside the file, read the current revision, compare it with the
//!   expected one, write a temporary file in the same folder, `fsync` it, rename it over the file and
//!   `fsync` the folder. Writers in other processes and threads queue on the lock, so exactly one
//!   writer wins each revision; readers never see a half-written file. The lock file stays behind on
//!   purpose: deleting it while another writer waits on it would let two writers in at once.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::ids::random_u64;
use crate::sha256::content_hash;
use crate::store::{normalize, AccessPolicy, BlobId, ExpectedRev, ProjectStore, Rev, Roots, StoreEntry, StoreError, Stored};

/// The local disk, with [`Roots`] and a blob root.
#[derive(Clone, Debug)]
pub struct FileSystemStore {
    roots: Roots,
    blob_root: PathBuf,
    policy: AccessPolicy,
}

impl FileSystemStore {
    /// `blob_root` should be absolute; it is created when the first blob is put.
    pub fn new(roots: Roots, blob_root: impl Into<PathBuf>, policy: AccessPolicy) -> FileSystemStore {
        let blob_root = blob_root.into();
        let blob_root = normalize(&blob_root).unwrap_or(blob_root);
        FileSystemStore { roots, blob_root, policy }
    }

    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    pub fn policy(&self) -> AccessPolicy {
        self.policy
    }

    pub fn blob_root(&self) -> &Path {
        &self.blob_root
    }

    /// Where a blob's bytes are, for a host that serves them straight from disk.
    pub fn blob_path(&self, id: &BlobId) -> PathBuf {
        let hex = id.hex();
        self.blob_root.join("sha256").join(&hex[..2]).join(hex)
    }

    fn resolved_blob_root(&self) -> PathBuf {
        resolve_existing(&self.blob_root).unwrap_or_else(|_| self.blob_root.clone())
    }

    /// The lexically normal path and where it really is on disk, after the access rules.
    fn resolve(&self, path: &Path) -> Result<(PathBuf, PathBuf), StoreError> {
        let normal = normalize(path).ok_or_else(|| StoreError::denied(path, "a store path is absolute."))?;
        let resolved = resolve_existing(&normal).map_err(|error| io_error(&normal, error))?;
        if normal.starts_with(&self.blob_root) || resolved.starts_with(self.resolved_blob_root()) {
            return Err(StoreError::denied(&normal, "it is inside the blob store, which is reached only by blob id."));
        }
        let opened = self.policy == AccessPolicy::LocalDesktop;
        let allowed = self.roots.all(opened).iter().any(|root| {
            let root = resolve_existing(root).unwrap_or_else(|_| root.clone());
            resolved.starts_with(root)
        });
        if !allowed {
            let reason = match self.policy {
                AccessPolicy::RootsOnly => "it is outside the workspace's roots.",
                AccessPolicy::LocalDesktop => "it is outside the workspace's roots and the documents opened.",
            };
            return Err(StoreError::denied(&normal, reason));
        }
        Ok((normal, resolved))
    }
}

/// The deepest part of `path` that exists, with links resolved, and the rest of `path` after it.
/// The rest holds only plain names: [`normalize`] already applied every `..`.
fn resolve_existing(path: &Path) -> io::Result<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        match fs::canonicalize(&existing) {
            Ok(mut out) => {
                for part in rest.iter().rev() {
                    out.push(part);
                }
                return Ok(out);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(name) = existing.file_name() else { return Err(error) };
                rest.push(name.to_os_string());
                if !existing.pop() {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn io_error(path: &Path, error: io::Error) -> StoreError {
    if error.kind() == io::ErrorKind::NotFound {
        StoreError::NotFound(path.to_path_buf())
    } else {
        StoreError::Io { path: path.to_path_buf(), message: error.to_string() }
    }
}

/// The store's own lock and temporary files, which `list` leaves out and paths can't name.
fn is_scratch(name: &str) -> bool {
    name.starts_with('.') && (name.ends_with(".lock") || name.ends_with(".tmp"))
}

/// A temporary name in the target's folder, unique to this process and call.
fn temp_name(name: &str) -> String {
    format!(".{name}.{}.{:016x}.tmp", std::process::id(), random_u64())
}

/// Writes `bytes` to `temp` (which must not exist), keeps `target`'s permissions when it exists,
/// flushes to disk and renames over `target`.
fn write_and_rename(temp: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    file.write_all(bytes)?;
    if let Ok(metadata) = fs::metadata(target) {
        file.set_permissions(metadata.permissions())?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(temp, target)
}

/// Makes a rename durable: `fsync` on the folder. Best effort (Windows can't open a folder as a file).
fn sync_dir(dir: &Path) {
    if let Ok(dir) = File::open(dir) {
        let _ = dir.sync_all();
    }
}

impl ProjectStore for FileSystemStore {
    fn list(&self, dir: &Path) -> Result<Vec<StoreEntry>, StoreError> {
        let (normal, resolved) = self.resolve(dir)?;
        let blob_root = self.resolved_blob_root();
        let reader = fs::read_dir(&resolved).map_err(|error| io_error(&normal, error))?;
        let mut out = Vec::new();
        for item in reader {
            let item = item.map_err(|error| io_error(&normal, error))?;
            let name = item.file_name().to_string_lossy().into_owned();
            if is_scratch(&name) || item.path() == blob_root {
                continue;
            }
            // Follows links; a dangling one isn't listed.
            let Ok(metadata) = fs::metadata(item.path()) else { continue };
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|since| since.as_secs_f64());
            out.push(StoreEntry {
                path: normal.join(&name),
                name,
                is_dir: metadata.is_dir(),
                size: if metadata.is_dir() { 0 } else { metadata.len() },
                modified,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn read(&self, path: &Path) -> Result<Stored, StoreError> {
        let (normal, resolved) = self.resolve(path)?;
        let bytes = fs::read(&resolved).map_err(|error| io_error(&normal, error))?;
        Ok(Stored::new(bytes))
    }

    fn write(&self, path: &Path, bytes: &[u8], expected: &ExpectedRev) -> Result<Rev, StoreError> {
        let (normal, target) = self.resolve(path)?;
        let name = match target.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => return Err(StoreError::denied(&normal, "it names no file.")),
        };
        if is_scratch(&name) {
            return Err(StoreError::denied(&normal, "it is one of the store's own lock or temporary files."));
        }
        let Some(parent) = target.parent().map(Path::to_path_buf) else {
            return Err(StoreError::denied(&normal, "it has no folder."));
        };
        fs::create_dir_all(&parent).map_err(|error| io_error(&normal, error))?;
        let lock_path = parent.join(format!(".{name}.lock"));
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|error| io_error(&lock_path, error))?;
        lock.lock().map_err(|error| io_error(&lock_path, error))?;
        let result = write_locked(&normal, &target, &parent, &name, bytes, expected);
        let _ = lock.unlock();
        result
    }

    fn put_blob(&self, bytes: &[u8]) -> Result<BlobId, StoreError> {
        let id = BlobId::of(bytes);
        let path = self.blob_path(&id);
        if let Ok(existing) = fs::read(&path) {
            if content_hash(&existing) == id.as_str() {
                return Ok(id);
            }
        }
        let Some(dir) = path.parent().map(Path::to_path_buf) else {
            return Err(StoreError::denied(&path, "the blob root has no folder."));
        };
        fs::create_dir_all(&dir).map_err(|error| io_error(&dir, error))?;
        let temp = dir.join(temp_name(id.hex()));
        if let Err(error) = write_and_rename(&temp, &path, bytes) {
            let _ = fs::remove_file(&temp);
            return Err(io_error(&path, error));
        }
        sync_dir(&dir);
        Ok(id)
    }

    fn get_blob(&self, id: &BlobId) -> Result<Vec<u8>, StoreError> {
        let path = self.blob_path(id);
        let bytes = fs::read(&path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => StoreError::NotFound(PathBuf::from(id.as_str())),
            _ => StoreError::Io { path: path.clone(), message: error.to_string() },
        })?;
        let actual = content_hash(&bytes);
        if actual != id.as_str() {
            return Err(StoreError::Corrupt { id: id.to_string(), actual });
        }
        Ok(bytes)
    }
}

/// The part of a write done while holding the file's lock.
fn write_locked(
    shown: &Path,
    target: &Path,
    parent: &Path,
    name: &str,
    bytes: &[u8],
    expected: &ExpectedRev,
) -> Result<Rev, StoreError> {
    let current = match fs::read(target) {
        Ok(existing) => Some(Rev::of(&existing)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(io_error(shown, error)),
    };
    if !expected.admits(current.as_ref()) {
        return Err(StoreError::Conflict { path: shown.to_path_buf(), expected: expected.clone(), actual: current });
    }
    let temp = parent.join(temp_name(name));
    if let Err(error) = write_and_rename(&temp, target, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(shown, error));
    }
    sync_dir(parent);
    Ok(Rev::of(bytes))
}

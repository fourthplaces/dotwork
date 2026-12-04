//! Where projects live: the five-method [`ProjectStore`] every host gives the studio (the local disk,
//! a server, the browser's storage), and what it speaks: revisions, blob ids and errors.
//!
//! - A file's [`Rev`] is `sha256:<hex>` of its bytes, so two hosts agree on it without a clock.
//! - [`ProjectStore::write`] takes an [`ExpectedRev`]: the write lands only if the file is still at
//!   the revision the writer read (or absent, or anything). A writer that lost the race gets
//!   [`StoreError::Conflict`] with the revision that won, reads again and decides; [`write_with_retry`]
//!   does that loop for edits that can be re-applied.
//! - Blobs (pictures, posters, baked assets) are content-addressed: [`BlobId`] is `sha256:<hex>`, the
//!   same form dotwork-export hashes assets with, and the only way to reach one. A blob id is checked
//!   to be exactly that form before it becomes a path, so it can't name anything else.
//! - [`Roots`] are the folders a workspace may read and write, plus the documents the designer opened
//!   on purpose elsewhere ([`AccessPolicy::LocalDesktop`]). Hosts share one [`Roots`] between the
//!   store and the [`WorkspaceHost`](crate::WorkspaceHost).
//!
//! This module has no filesystem code, so it builds for wasm. [`MemoryStore`] keeps everything in
//! memory with the same rules; the native `FileSystemStore` is in `fs_store`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::sha256::{content_hash, hash_hex};

/// A file's revision: `sha256:<hex>` of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rev(String);

impl Rev {
    pub fn of(bytes: &[u8]) -> Rev {
        Rev(content_hash(bytes))
    }

    /// A revision a host sent back: exactly `sha256:` and 64 lower-case hex digits.
    pub fn parse(text: &str) -> Option<Rev> {
        hash_hex(text).map(|_| Rev(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Rev {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a writer believes is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedRev {
    /// Write whatever is there (last writer wins). For files no one else edits.
    Any,
    /// Create only: refuse when the file exists.
    Absent,
    /// Replace only this revision.
    Is(Rev),
}

impl ExpectedRev {
    /// The revision a read returned, or [`ExpectedRev::Absent`] when the read found nothing.
    pub fn from_read(rev: Option<Rev>) -> ExpectedRev {
        rev.map_or(ExpectedRev::Absent, ExpectedRev::Is)
    }

    /// The wire form: missing is `Any`, `"absent"` is `Absent`, a `sha256:` revision is `Is`.
    pub fn parse(text: Option<&str>) -> Result<ExpectedRev, StoreError> {
        match text {
            None => Ok(ExpectedRev::Any),
            Some("absent") => Ok(ExpectedRev::Absent),
            Some(text) => Rev::parse(text)
                .map(ExpectedRev::Is)
                .ok_or_else(|| StoreError::BadRev(text.to_string())),
        }
    }

    /// Whether a file at `current` (`None`: absent) may be replaced.
    pub fn admits(&self, current: Option<&Rev>) -> bool {
        match self {
            ExpectedRev::Any => true,
            ExpectedRev::Absent => current.is_none(),
            ExpectedRev::Is(rev) => current == Some(rev),
        }
    }
}

impl fmt::Display for ExpectedRev {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExpectedRev::Any => f.write_str("any revision"),
            ExpectedRev::Absent => f.write_str("no file"),
            ExpectedRev::Is(rev) => write!(f, "{rev}"),
        }
    }
}

/// A file as read, with the revision to write it back at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub bytes: Vec<u8>,
    pub rev: Rev,
}

impl Stored {
    pub fn new(bytes: Vec<u8>) -> Stored {
        let rev = Rev::of(&bytes);
        Stored { bytes, rev }
    }

    pub fn text(&self) -> Result<&str, StoreError> {
        std::str::from_utf8(&self.bytes).map_err(|_| StoreError::NotText)
    }
}

/// One item in a listed folder.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Bytes, for files.
    pub size: u64,
    /// Seconds since the Unix epoch, when the store knows.
    pub modified: Option<f64>,
}

/// A blob's id: `sha256:<hex>` of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobId(String);

impl BlobId {
    pub fn of(bytes: &[u8]) -> BlobId {
        BlobId(content_hash(bytes))
    }

    /// Exactly `sha256:` and 64 lower-case hex digits; anything else (a path, `..`, upper case) is
    /// refused before it can name a file.
    pub fn parse(text: &str) -> Result<BlobId, StoreError> {
        match hash_hex(text) {
            Some(_) => Ok(BlobId(text.to_string())),
            None => Err(StoreError::BadBlobId(text.to_string())),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The 64 hex digits.
    pub fn hex(&self) -> &str {
        &self.0[crate::sha256::HASH_PREFIX.len()..]
    }
}

impl fmt::Display for BlobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StoreError {
    NotFound(PathBuf),
    /// The file wasn't at the expected revision. `actual` is what is there (`None`: nothing).
    Conflict { path: PathBuf, expected: ExpectedRev, actual: Option<Rev> },
    /// The path is outside what this store may touch, or names its blob storage.
    Denied { path: PathBuf, reason: String },
    BadBlobId(String),
    BadRev(String),
    /// A blob's bytes no longer hash to its id.
    Corrupt { id: String, actual: String },
    NotText,
    Io { path: PathBuf, message: String },
}

impl StoreError {
    /// A stable word for JSON and tests.
    pub fn kind(&self) -> &'static str {
        match self {
            StoreError::NotFound(_) => "not_found",
            StoreError::Conflict { .. } => "conflict",
            StoreError::Denied { .. } => "denied",
            StoreError::BadBlobId(_) => "bad_blob_id",
            StoreError::BadRev(_) => "bad_rev",
            StoreError::Corrupt { .. } => "corrupt",
            StoreError::NotText => "not_text",
            StoreError::Io { .. } => "io",
        }
    }

    pub fn is_conflict(&self) -> bool {
        matches!(self, StoreError::Conflict { .. })
    }

    pub(crate) fn denied(path: &Path, reason: impl Into<String>) -> StoreError {
        StoreError::Denied { path: path.to_path_buf(), reason: reason.into() }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::NotFound(path) => write!(f, "Nothing at {}.", path.display()),
            StoreError::Conflict { path, expected, actual } => write!(
                f,
                "{} changed since it was read: expected {expected}, found {}. Read it again and retry.",
                path.display(),
                actual.as_ref().map_or_else(|| "no file".to_string(), Rev::to_string)
            ),
            StoreError::Denied { path, reason } => write!(f, "Can't use {}: {reason}", path.display()),
            StoreError::BadBlobId(id) => write!(f, "\"{id}\" isn't a blob id (sha256: and 64 hex digits)."),
            StoreError::BadRev(rev) => write!(f, "\"{rev}\" isn't a revision (sha256: and 64 hex digits, or \"absent\")."),
            StoreError::Corrupt { id, actual } => write!(f, "Blob {id} is damaged: its bytes hash to {actual}."),
            StoreError::NotText => f.write_str("The file isn't UTF-8 text."),
            StoreError::Io { path, message } => write!(f, "{}: {message}", path.display()),
        }
    }
}

impl std::error::Error for StoreError {}

/// Where projects live. Paths are absolute. Five methods, so a server, the browser's storage or a
/// test can stand in for the disk.
pub trait ProjectStore: Send + Sync {
    /// The items directly in a folder, sorted by name.
    fn list(&self, dir: &Path) -> Result<Vec<StoreEntry>, StoreError>;
    fn read(&self, path: &Path) -> Result<Stored, StoreError>;
    /// Replace or create a file, only if it is at `expected`. Returns the new revision. Atomic: a
    /// reader sees the old bytes or the new ones, never part of either.
    fn write(&self, path: &Path, bytes: &[u8], expected: &ExpectedRev) -> Result<Rev, StoreError>;
    /// Keep bytes under their content hash. Storing the same bytes twice keeps one copy.
    fn put_blob(&self, bytes: &[u8]) -> Result<BlobId, StoreError>;
    fn get_blob(&self, id: &BlobId) -> Result<Vec<u8>, StoreError>;
}

/// Read, change, write at the revision read; when another writer got in first, read again and
/// re-apply, up to `attempts` times. `edit` gets the current bytes (`None`: no file).
pub fn write_with_retry(
    store: &dyn ProjectStore,
    path: &Path,
    attempts: usize,
    mut edit: impl FnMut(Option<&[u8]>) -> Result<Vec<u8>, StoreError>,
) -> Result<Rev, StoreError> {
    let mut last = None;
    for _ in 0..attempts.max(1) {
        let current = match store.read(path) {
            Ok(stored) => Some(stored),
            Err(StoreError::NotFound(_)) => None,
            Err(error) => return Err(error),
        };
        let bytes = edit(current.as_ref().map(|stored| stored.bytes.as_slice()))?;
        let expected = ExpectedRev::from_read(current.map(|stored| stored.rev));
        match store.write(path, &bytes, &expected) {
            Ok(rev) => return Ok(rev),
            Err(error) if error.is_conflict() => last = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(last.unwrap_or_else(|| StoreError::NotFound(path.to_path_buf())))
}

/// Who may open what.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AccessPolicy {
    /// Only inside the configured roots: a server, a shared or remote workspace, the browser.
    #[default]
    RootsOnly,
    /// The roots, plus any document the designer opens on purpose (File > Open, a double-click): the
    /// Mac app and the local CLI. An open grants that document (a look folder, a board's folder and
    /// the look folders it names, a `.dotwork` file) and nothing else.
    LocalDesktop,
}

impl AccessPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            AccessPolicy::RootsOnly => "roots_only",
            AccessPolicy::LocalDesktop => "local_desktop",
        }
    }

    pub fn parse(text: &str) -> Option<AccessPolicy> {
        match text {
            "roots_only" => Some(AccessPolicy::RootsOnly),
            "local_desktop" => Some(AccessPolicy::LocalDesktop),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
struct RootLists {
    configured: BTreeSet<PathBuf>,
    /// Each path granted by an open, with how many opens hold it.
    opened: BTreeMap<PathBuf, usize>,
}

/// The workspace's configured root folders and the documents opened outside them, shared (cloned
/// handles see the same lists) between a store and its [`WorkspaceHost`](crate::WorkspaceHost).
/// Paths are kept absolute and lexically normal (no `.` or `..`).
#[derive(Clone, Debug, Default)]
pub struct Roots(Arc<RwLock<RootLists>>);

impl Roots {
    pub fn new(configured: impl IntoIterator<Item = PathBuf>) -> Roots {
        let roots = Roots::default();
        for path in configured {
            roots.add(&path);
        }
        roots
    }

    pub fn configured(&self) -> Vec<PathBuf> {
        self.0.read().unwrap_or_else(PoisonError::into_inner).configured.iter().cloned().collect()
    }

    /// The paths opens have granted, each once however many opens hold it.
    pub fn opened(&self) -> Vec<PathBuf> {
        self.0.read().unwrap_or_else(PoisonError::into_inner).opened.keys().cloned().collect()
    }

    /// Adds a root. `false` when the path isn't absolute or is already a root.
    pub fn add(&self, path: &Path) -> bool {
        let Some(path) = normalize(path) else { return false };
        self.0.write().unwrap_or_else(PoisonError::into_inner).configured.insert(path)
    }

    pub fn remove(&self, path: &Path) -> bool {
        let Some(path) = normalize(path) else { return false };
        self.0.write().unwrap_or_else(PoisonError::into_inner).configured.remove(&path)
    }

    /// Lets a document outside the roots be read and written (an explicit open): one more open holds
    /// it. `true` when this made it reachable (no open held it before).
    pub(crate) fn grant(&self, path: &Path) -> bool {
        let Some(path) = normalize(path) else { return false };
        let mut lists = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let holders = lists.opened.entry(path).or_insert(0);
        *holders += 1;
        *holders == 1
    }

    /// One open lets go of a grant (it closed, or turned out not to be a project). The path stays
    /// reachable while another open holds it. `true` when this was the last holder. The configured
    /// roots are never touched.
    pub(crate) fn revoke(&self, path: &Path) -> bool {
        let Some(path) = normalize(path) else { return false };
        let mut lists = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let Some(holders) = lists.opened.get_mut(&path) else { return false };
        *holders -= 1;
        if *holders > 0 {
            return false;
        }
        lists.opened.remove(&path);
        true
    }

    /// Whether a lexically normal path is inside a root (or, with `opened`, an opened document).
    pub fn admits(&self, path: &Path, opened: bool) -> bool {
        let lists = self.0.read().unwrap_or_else(PoisonError::into_inner);
        lists.configured.iter().any(|root| path.starts_with(root))
            || (opened && lists.opened.keys().any(|granted| path.starts_with(granted)))
    }

    /// Every root and opened path, for a store to check after resolving links.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn all(&self, opened: bool) -> Vec<PathBuf> {
        let lists = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let mut all: Vec<PathBuf> = lists.configured.iter().cloned().collect();
        if opened {
            all.extend(lists.opened.keys().cloned());
        }
        all
    }
}

/// An absolute path with `.` dropped and `..` applied by name, or `None` for a relative path.
pub fn normalize(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// Everything in memory, with the file store's rules: the same revisions, expected-revision writes,
/// blob ids and access checks. For the browser's in-tab workspace and for tests.
#[derive(Debug, Default)]
pub struct MemoryStore {
    files: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
    roots: Roots,
    policy: AccessPolicy,
}

impl MemoryStore {
    pub fn new(roots: Roots, policy: AccessPolicy) -> MemoryStore {
        MemoryStore { files: Mutex::default(), blobs: Mutex::default(), roots, policy }
    }

    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    /// Puts a file in place without the access check, as a host seeding the store would.
    pub fn insert(&self, path: impl Into<PathBuf>, bytes: impl Into<Vec<u8>>) {
        if let Some(path) = normalize(&path.into()) {
            self.files.lock().unwrap_or_else(PoisonError::into_inner).insert(path, bytes.into());
        }
    }

    fn check(&self, path: &Path) -> Result<PathBuf, StoreError> {
        let normal = normalize(path).ok_or_else(|| StoreError::denied(path, "a store path is absolute."))?;
        if self.roots.admits(&normal, self.policy == AccessPolicy::LocalDesktop) {
            Ok(normal)
        } else {
            Err(StoreError::denied(path, "it is outside the workspace's roots."))
        }
    }
}

impl ProjectStore for MemoryStore {
    fn list(&self, dir: &Path) -> Result<Vec<StoreEntry>, StoreError> {
        let dir = self.check(dir)?;
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let mut entries: BTreeMap<String, StoreEntry> = BTreeMap::new();
        for (path, bytes) in files.range(dir.clone()..) {
            let Ok(rest) = path.strip_prefix(&dir) else { break };
            let mut parts = rest.components();
            let Some(first) = parts.next() else { continue };
            let name = first.as_os_str().to_string_lossy().into_owned();
            let is_dir = parts.next().is_some();
            entries.entry(name.clone()).or_insert_with(|| StoreEntry {
                path: dir.join(&name),
                name,
                is_dir,
                size: if is_dir { 0 } else { bytes.len() as u64 },
                modified: None,
            });
        }
        if entries.is_empty() && !files.contains_key(&dir) {
            let exists = files.keys().any(|path| path.starts_with(&dir));
            if !exists {
                return Err(StoreError::NotFound(dir));
            }
        }
        Ok(entries.into_values().collect())
    }

    fn read(&self, path: &Path) -> Result<Stored, StoreError> {
        let normal = self.check(path)?;
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        files.get(&normal).map(|bytes| Stored::new(bytes.clone())).ok_or(StoreError::NotFound(normal))
    }

    fn write(&self, path: &Path, bytes: &[u8], expected: &ExpectedRev) -> Result<Rev, StoreError> {
        let normal = self.check(path)?;
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let current = files.get(&normal).map(|bytes| Rev::of(bytes));
        if !expected.admits(current.as_ref()) {
            return Err(StoreError::Conflict { path: normal, expected: expected.clone(), actual: current });
        }
        files.insert(normal, bytes.to_vec());
        Ok(Rev::of(bytes))
    }

    fn put_blob(&self, bytes: &[u8]) -> Result<BlobId, StoreError> {
        let id = BlobId::of(bytes);
        self.blobs.lock().unwrap_or_else(PoisonError::into_inner).entry(id.0.clone()).or_insert_with(|| bytes.to_vec());
        Ok(id)
    }

    fn get_blob(&self, id: &BlobId) -> Result<Vec<u8>, StoreError> {
        let blobs = self.blobs.lock().unwrap_or_else(PoisonError::into_inner);
        let bytes = blobs.get(id.as_str()).cloned().ok_or_else(|| StoreError::NotFound(PathBuf::from(id.as_str())))?;
        let actual = content_hash(&bytes);
        if actual != id.as_str() {
            return Err(StoreError::Corrupt { id: id.to_string(), actual });
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> MemoryStore {
        MemoryStore::new(Roots::new([PathBuf::from("/work")]), AccessPolicy::RootsOnly)
    }

    #[test]
    fn writes_land_only_on_the_revision_read() {
        let store = store();
        let path = Path::new("/work/a.txt");
        let first = store.write(path, b"one", &ExpectedRev::Absent).unwrap();
        assert_eq!(first, Rev::of(b"one"));
        let again = store.write(path, b"two", &ExpectedRev::Absent).unwrap_err();
        assert_eq!(again.kind(), "conflict");
        let second = store.write(path, b"two", &ExpectedRev::Is(first.clone())).unwrap();
        let stale = store.write(path, b"three", &ExpectedRev::Is(first)).unwrap_err();
        match stale {
            StoreError::Conflict { actual, .. } => assert_eq!(actual, Some(second)),
            other => panic!("{other}"),
        }
        assert_eq!(store.read(path).unwrap().bytes, b"two");
    }

    #[test]
    fn paths_stay_inside_the_roots() {
        let store = store();
        assert_eq!(store.write(Path::new("/work/../etc/x"), b"x", &ExpectedRev::Any).unwrap_err().kind(), "denied");
        assert_eq!(store.read(Path::new("work/a")).unwrap_err().kind(), "denied");
        store.write(Path::new("/work/./d/e.txt"), b"x", &ExpectedRev::Any).unwrap();
        let listed = store.list(Path::new("/work")).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].is_dir && listed[0].name == "d");
        // An opened document counts only under the desktop policy.
        store.roots().grant(Path::new("/elsewhere/board.dotwork-board"));
        assert_eq!(store.read(Path::new("/elsewhere/board.dotwork-board")).unwrap_err().kind(), "denied");
        let desktop = MemoryStore::new(store.roots().clone(), AccessPolicy::LocalDesktop);
        desktop.write(Path::new("/elsewhere/board.dotwork-board"), b"{}", &ExpectedRev::Absent).unwrap();
        assert_eq!(desktop.write(Path::new("/elsewhere/other"), b"{}", &ExpectedRev::Any).unwrap_err().kind(), "denied");
    }

    #[test]
    fn a_grant_lasts_while_any_open_holds_it_and_never_touches_the_roots() {
        let roots = Roots::new([PathBuf::from("/work")]);
        let look = Path::new("/elsewhere/look");
        assert!(roots.grant(look), "the first holder makes it reachable");
        assert!(!roots.grant(Path::new("/elsewhere/./look")), "a second holder of the same path");
        assert!(!roots.revoke(look), "one holder is left");
        assert!(roots.admits(Path::new("/elsewhere/look/look.json"), true));
        assert!(roots.revoke(look), "the last holder");
        assert!(!roots.admits(Path::new("/elsewhere/look/look.json"), true) && roots.opened().is_empty());
        assert!(!roots.revoke(look), "nothing left to let go of");
        assert!(!roots.revoke(Path::new("/work")), "a configured root isn't a grant");
        assert_eq!(roots.configured(), [PathBuf::from("/work")]);
    }

    #[test]
    fn blobs_are_their_hash() {
        let store = store();
        let id = store.put_blob(b"picture").unwrap();
        assert_eq!(store.put_blob(b"picture").unwrap(), id);
        assert_eq!(store.get_blob(&id).unwrap(), b"picture");
        assert_eq!(BlobId::parse("sha256:../../x").unwrap_err().kind(), "bad_blob_id");
        assert_eq!(BlobId::parse(id.as_str()).unwrap(), id);
        assert_eq!(id.hex().len(), 64);
    }

    #[test]
    fn retry_reapplies_an_edit_after_losing_a_race() {
        let store = store();
        let path = Path::new("/work/count");
        store.write(path, b"0", &ExpectedRev::Any).unwrap();
        let mut sneaked = false;
        write_with_retry(&store, path, 3, |current| {
            let n: u32 = std::str::from_utf8(current.unwrap()).unwrap().parse().unwrap();
            if !sneaked {
                // Another writer lands between this read and this write.
                sneaked = true;
                store.write(path, b"10", &ExpectedRev::Any).unwrap();
            }
            Ok((n + 1).to_string().into_bytes())
        })
        .unwrap();
        assert_eq!(store.read(path).unwrap().bytes, b"11");
        assert_eq!(ExpectedRev::parse(Some("absent")).unwrap(), ExpectedRev::Absent);
        assert_eq!(ExpectedRev::parse(Some("v1")).unwrap_err().kind(), "bad_rev");
    }
}

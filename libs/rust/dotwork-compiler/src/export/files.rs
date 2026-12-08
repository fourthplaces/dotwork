//! Writing exports so a reader never sees half of one, and nothing lands outside where it was asked.
//!
//! - A file is written to a uniquely named temporary file created exclusively beside it (`tempfile`,
//!   `O_EXCL`), flushed, then renamed over it: another process, or a file left by an earlier crash,
//!   can never be written into or collide.
//! - A folder is built in a uniquely named temporary folder beside its destination and renamed into
//!   place once complete; dropped uncommitted, it is removed, so a failed export leaves nothing.
//! - Every path inside a staged folder goes through [`is_safe_entry_path`] at one boundary
//!   ([`Staging::path`]): relative, no `..`, no backslashes or drive letters. No step of it may be a
//!   symbolic link, and a file copied in must really be inside the folder it was read from.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use tempfile::{Builder, TempDir};

use crate::export::container::is_safe_entry_path;
use crate::export::error::{ExportError, Result};

/// The folder a file is in: `.` for a bare file name.
pub(crate) fn parent_of(path: &Path) -> &Path {
    path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `Ok(true)` when something is at `path` and it is a symbolic link; a missing path is `Ok(false)`;
/// any other failure to look is an error.
pub(crate) fn is_symlink(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.file_type().is_symlink()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ExportError::io(path, error)),
    }
}

/// Writes `bytes` to `path` atomically. The parent folder is made if needed. A symbolic link or a
/// folder at `path` is refused rather than followed or replaced.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = parent_of(path);
    fs::create_dir_all(parent).map_err(|error| ExportError::io(parent, error))?;
    if is_symlink(path)? {
        return Err(ExportError::Refused(format!("{} is a symbolic link; write to the file itself.", path.display())));
    }
    if path.is_dir() {
        return Err(ExportError::Refused(format!("{} is a folder, not a file.", path.display())));
    }
    let mut file = Builder::new()
        .prefix(&format!(".{}.", file_name(path)))
        .suffix(".partial")
        .tempfile_in(parent)
        .map_err(|error| ExportError::io(parent, error))?;
    file.write_all(bytes).map_err(|error| ExportError::io(file.path(), error))?;
    file.as_file().sync_all().map_err(|error| ExportError::io(file.path(), error))?;
    file.persist(path).map_err(|error| ExportError::io(path, error.error))?;
    Ok(())
}

/// The refusal `Export.prepare` gives (Export.swift): a destination is a new folder, or an empty one
/// (`.DS_Store` aside). Only a destination that isn't there at all counts as new; one that can't be
/// looked at is an error, and a symbolic link is refused.
pub fn check_destination(destination: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(destination) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(ExportError::io(destination, error)),
        Ok(meta) => meta,
    };
    if meta.file_type().is_symlink() {
        return Err(ExportError::Refused(format!(
            "{} is a symbolic link. Export into a real folder.",
            destination.display()
        )));
    }
    if !meta.is_dir() {
        return Err(ExportError::Refused(format!("{} is a file, not a folder.", destination.display())));
    }
    let entries = fs::read_dir(destination).map_err(|error| ExportError::io(destination, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| ExportError::io(destination, error))?;
        if entry.file_name() != ".DS_Store" {
            return Err(ExportError::Refused(format!(
                "{} isn't empty. Export into a new folder, or empty this one first.",
                destination.display()
            )));
        }
    }
    Ok(())
}

/// `from`, resolved, when it is a file inside `root` (resolved too); a symbolic link that leads out of
/// `root` is refused before anything is read.
pub fn file_inside(root: &Path, from: &Path) -> Result<PathBuf> {
    let base = fs::canonicalize(root).map_err(|error| ExportError::io(root, error))?;
    let real = fs::canonicalize(from).map_err(|error| ExportError::io(from, error))?;
    if !real.starts_with(&base) {
        return Err(ExportError::Refused(format!(
            "{} leads outside {}; an export only copies what is inside it.",
            from.display(),
            root.display()
        )));
    }
    if !real.is_file() {
        return Err(ExportError::Refused(format!("{} isn't a file.", from.display())));
    }
    Ok(real)
}

/// A folder being built beside its destination. [`Staging::commit`] renames it into place; dropping
/// it uncommitted removes it.
pub struct Staging {
    destination: PathBuf,
    dir: Option<TempDir>,
    root: PathBuf,
    written: Vec<String>,
}

impl Staging {
    /// Checks the destination ([`check_destination`]) and makes the staging folder beside it.
    pub fn new(destination: &Path) -> Result<Staging> {
        check_destination(destination)?;
        let parent = parent_of(destination);
        fs::create_dir_all(parent).map_err(|error| ExportError::io(parent, error))?;
        let dir = Builder::new()
            .prefix(&format!(".{}.export-", file_name(destination)))
            .tempdir_in(parent)
            .map_err(|error| ExportError::io(parent, error))?;
        let root = fs::canonicalize(dir.path()).map_err(|error| ExportError::io(dir.path(), error))?;
        Ok(Staging { destination: destination.to_path_buf(), dir: Some(dir), root, written: Vec::new() })
    }

    /// Where a path inside the export lands while staging. The one boundary every write goes
    /// through: the path must be [`is_safe_entry_path`], and no step of it that exists may be a
    /// symbolic link.
    pub fn path(&self, relative: &str) -> Result<PathBuf> {
        if !is_safe_entry_path(relative) {
            return Err(ExportError::Refused(format!(
                "\"{}\" isn't a path inside the export.",
                relative.escape_debug()
            )));
        }
        let mut at = self.root.clone();
        for part in relative.split('/') {
            at.push(part);
            if is_symlink(&at)? {
                return Err(ExportError::Refused(format!("{} is a symbolic link inside the export.", at.display())));
            }
        }
        Ok(at)
    }

    /// Writes (or rewrites) a file of the export.
    pub fn write(&mut self, relative: &str, bytes: &[u8]) -> Result<()> {
        let target = self.path(relative)?;
        let parent = parent_of(&target).to_path_buf();
        fs::create_dir_all(&parent).map_err(|error| ExportError::io(&parent, error))?;
        let real = fs::canonicalize(&parent).map_err(|error| ExportError::io(&parent, error))?;
        if !real.starts_with(&self.root) {
            return Err(ExportError::Refused(format!("{} leads outside the export.", parent.display())));
        }
        if target.exists() {
            fs::remove_file(&target).map_err(|error| ExportError::io(&target, error))?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| ExportError::io(&target, error))?;
        file.write_all(bytes).map_err(|error| ExportError::io(&target, error))?;
        if !self.has(relative) {
            self.written.push(relative.to_string());
        }
        Ok(())
    }

    /// Copies `from`, which must be a file inside `root` ([`file_inside`]), into the export.
    pub fn copy(&mut self, root: &Path, from: &Path, relative: &str) -> Result<()> {
        let real = file_inside(root, from)?;
        let bytes = fs::read(&real).map_err(|error| ExportError::io(&real, error))?;
        self.write(relative, &bytes)
    }

    /// Reads back a file already written.
    pub fn read(&self, relative: &str) -> Result<Vec<u8>> {
        let path = self.path(relative)?;
        fs::read(&path).map_err(|error| ExportError::io(&path, error))
    }

    pub fn has(&self, relative: &str) -> bool {
        self.written.iter().any(|path| path == relative)
    }

    /// Moves the finished folder into place and returns what it holds, sorted. A destination that
    /// exists is empty (checked again here): its `.DS_Store` goes, then the folder itself.
    pub fn commit(mut self) -> Result<Vec<String>> {
        check_destination(&self.destination)?;
        if self.destination.is_dir() {
            let store = self.destination.join(".DS_Store");
            if store.exists() {
                fs::remove_file(&store).map_err(|error| ExportError::io(&store, error))?;
            }
            fs::remove_dir(&self.destination).map_err(|error| ExportError::io(&self.destination, error))?;
        }
        let dir = self.dir.take();
        fs::rename(&self.root, &self.destination).map_err(|error| ExportError::io(&self.destination, error))?;
        // The folder has moved; dropping the handle finds nothing left to remove.
        drop(dir);
        let mut files = std::mem::take(&mut self.written);
        files.sort();
        Ok(files)
    }
}

/// `Export.tree`: every file under `folder`, as `/`-separated paths relative to it, sorted, skipping
/// hidden files and folders. Symbolic links are followed only when they stay inside `folder`.
pub fn tree(folder: &Path) -> Result<Vec<String>> {
    let base = fs::canonicalize(folder).map_err(|error| ExportError::io(folder, error))?;
    let mut out = Vec::new();
    walk(&base, &base, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk(base: &Path, folder: &Path, out: &mut Vec<String>) -> Result<()> {
    let entries = fs::read_dir(folder).map_err(|error| ExportError::io(folder, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| ExportError::io(folder, error))?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(path) = fs::canonicalize(entry.path()) else { continue };
        let Some(relative) = relative(&path, base) else { continue };
        if relative.is_empty() {
            continue;
        }
        if path.is_dir() {
            walk(base, &path, out)?;
        } else if path.is_file() {
            out.push(relative);
        }
    }
    Ok(())
}

/// `Export.relative`: `path` under `folder` as `/`-separated components (`""` for the folder itself),
/// or `None` when it isn't inside. Both are taken as written: `.` steps are dropped, `..` steps pop.
pub fn relative(path: &Path, folder: &Path) -> Option<String> {
    let parts = normal(path);
    let base = normal(folder);
    if parts.len() < base.len() || parts[..base.len()] != base[..] {
        return None;
    }
    Some(parts[base.len()..].join("/"))
}

fn normal(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part.to_string_lossy().into_owned()),
            Component::RootDir | Component::Prefix(_) => out.push(component.as_os_str().to_string_lossy().into_owned()),
        }
    }
    out
}

/// `Export.join`.
pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

//! Single-owner OS lock per canonical project root (`#![forbid(unsafe_code)]`).
//!
//! Uses Rust stdlib `std::fs::File::try_lock()` (exclusive advisory OS lock) so at most ONE
//! Dotwork daemon can own a project root's SQLite WAL ledger and host-disk workspace at a time.
//! Multiple Studio tabs, Live Bars, CLIs, and MCP/Channel agents attach to that single daemon.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use dotwork_workspace_core::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::error::StoreError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LockMetadata {
    pid: u32,
    project_root: String,
    acquired_at_ms: u64,
}

/// Exclusive RAII lock guarding single-owner access to one canonical project root.
#[derive(Debug)]
pub struct ProjectRootLock {
    lock_file: File,
    lock_path: PathBuf,
    canonical_root: PathBuf,
}

impl ProjectRootLock {
    /// Acquire the exclusive single-owner lock scoped strictly to the canonical `project_root`
    /// (keyed by `sha256(canonical_root)` in a deterministic host lock directory, independent of
    /// `state_dir`, so two processes opening the same project root with different `state_dir`s
    /// ALWAYS collide on the exact same OS lock!). Fails immediately with
    /// [`StoreError::AlreadyLocked`] if another live daemon or handle already holds the lock.
    pub fn acquire(
        project_root: impl AsRef<Path>,
        _state_dir: impl AsRef<Path>,
        now_ms: u64,
    ) -> Result<Self, StoreError> {
        let canonical_root = fs::canonicalize(project_root.as_ref())?;
        let root_str = canonical_root.to_string_lossy().into_owned();
        let root_hash = sha256_hex(root_str.as_bytes());
        let lock_dir = std::env::temp_dir().join("dotwork-project-locks");
        fs::create_dir_all(&lock_dir)?;
        let lock_path = lock_dir.join(format!("{root_hash}.lock"));

        let mut lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;

        match lock_file.try_lock() {
            Ok(()) => {
                // Lock acquired: write our PID + canonical root metadata cleanly.
                let meta = LockMetadata {
                    pid: std::process::id(),
                    project_root: root_str,
                    acquired_at_ms: now_ms,
                };
                let bytes = serde_json::to_vec_pretty(&meta)?;
                lock_file.set_len(0)?;
                lock_file.seek(SeekFrom::Start(0))?;
                lock_file.write_all(&bytes)?;
                lock_file.sync_all()?;
                Ok(Self {
                    lock_file,
                    lock_path,
                    canonical_root,
                })
            }
            Err(TryLockError::WouldBlock) => {
                let mut existing = String::new();
                let _ = lock_file.read_to_string(&mut existing);
                let holder_pid = serde_json::from_str::<LockMetadata>(&existing)
                    .ok()
                    .map(|m| m.pid);
                Err(StoreError::AlreadyLocked {
                    root: canonical_root,
                    holder_pid,
                })
            }
            Err(TryLockError::Error(e)) => Err(StoreError::Io(e)),
        }
    }

    pub fn canonical_root(&self) -> &Path {
        &self.canonical_root
    }

    pub fn lock_path(&self) -> &Path {
        &self.lock_path
    }
}

impl Drop for ProjectRootLock {
    fn drop(&mut self) {
        let _ = self.lock_file.unlock();
    }
}

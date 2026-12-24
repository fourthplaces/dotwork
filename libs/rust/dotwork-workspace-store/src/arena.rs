//! Detached in-memory candidate blob arena + store-owned spill cache (strictly separate from
//! durable history CAS `blobs/`).
//!
//! During pure Phase 2/3 planning, large candidate blobs are staged exclusively inside
//! [`CandidateBlobArena`] in memory (ZERO disk I/O!). Only in Phase 5 (after `LockedObservation`
//! is acquired and before publication) may large blobs be flushed to the store-owned spill dir,
//! and [`prune_orphan_spills`] reclaims any unreferenced spill files safely.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::fs_durable::{
    create_dir_all_durable, remove_file_not_found_ok, sha256_hex, write_file_synced,
};

/// Pure in-memory candidate blob staging arena used during Phase 2/3 planning.
#[derive(Debug, Clone, Default)]
pub struct CandidateBlobArena {
    blobs: BTreeMap<String, Arc<[u8]>>,
}

impl CandidateBlobArena {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stage `bytes` in memory, returning `(sha256, bytes_len)` with zero disk I/O.
    pub fn stage(&mut self, bytes: impl Into<Vec<u8>>) -> (String, usize) {
        let vec = bytes.into();
        let len = vec.len();
        let sha = sha256_hex(&vec);
        self.blobs
            .entry(sha.clone())
            .or_insert_with(|| Arc::from(vec.into_boxed_slice()));
        (sha, len)
    }

    pub fn insert_prehashed(&mut self, sha256: String, bytes: Arc<[u8]>) {
        self.blobs.entry(sha256).or_insert(bytes);
    }

    pub fn get(&self, sha256: &str) -> Option<&Arc<[u8]>> {
        self.blobs.get(sha256)
    }

    pub fn len(&self) -> usize {
        self.blobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Arc<[u8]>)> {
        self.blobs.iter()
    }

    /// Flush blobs larger than `spill_threshold_bytes` into a store-owned spill cache directory
    /// (distinct from durable CAS `blobs/`) using atomic temp-write + rename.
    pub fn flush_large_to_spill_dir(
        &self,
        spill_dir: &Path,
        spill_threshold_bytes: usize,
    ) -> Result<Vec<String>, String> {
        let mut flushed = Vec::new();
        let mut dir_ready = false;
        for (sha, bytes) in &self.blobs {
            if bytes.len() < spill_threshold_bytes {
                continue;
            }
            if !dir_ready {
                create_dir_all_durable(spill_dir)
                    .map_err(|e| format!("create spill dir {}: {e}", spill_dir.display()))?;
                dir_ready = true;
            }
            let dst = spill_dir.join(sha);
            if matches!(fs::symlink_metadata(&dst), Ok(m) if m.is_file() && m.len() as usize == bytes.len())
            {
                flushed.push(sha.clone());
                continue;
            }
            let tmp = spill_dir.join(format!(".{sha}.{}.tmp", std::process::id()));
            write_file_synced(&tmp, bytes)
                .map_err(|e| format!("write spill blob {}: {e}", tmp.display()))?;
            if let Err(e) = fs::rename(&tmp, &dst) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("install spill blob {}: {e}", dst.display()));
            }
            flushed.push(sha.clone());
        }
        Ok(flushed)
    }
}

/// Remove any spill-cache files inside `spill_dir` whose filename (SHA-256) is not in `keep_shas`.
/// Never touches durable CAS `blobs/`.
pub fn prune_orphan_spills(spill_dir: &Path, keep_shas: &BTreeSet<String>) -> Result<usize, String> {
    let entries = match fs::read_dir(spill_dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("read spill dir {}: {e}", spill_dir.display())),
    };
    let mut removed = 0usize;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read spill entry: {e}"))?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !keep_shas.contains(name_str.as_ref()) {
            remove_file_not_found_ok(&entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

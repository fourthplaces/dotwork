//! Single live CAS publication authority for `dotwork-workspace-store` (Organ 2).
//!
//! Enforces at compile time that every CAS object/journal/`head.json` publication holds a
//! [`PersistDirGuard`] (`.dotwork-persist.lock`), verifies/heals reachable blobs and trees,
//! fsyncs `blobs/` and `trees/` directories unconditionally, atomically renames `head.json`,
//! and NEVER returns `Err` after the irreversible `head.json` rename commit point.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::faults::{
    maybe_inject_test_cas_dir_sync_fault, maybe_inject_test_cas_pre_rename_fault,
};
use crate::fs_durable::{create_dir_all_durable, fsync_dir_checked, sha256_hex, write_file_synced};
use crate::locks::PersistDirGuard;

pub const MISSING_DISK_FP: &str = "__MISSING__";

/// Read-only blob-healing callback passed inside [`SealedCasPayload`] so CAS publication can heal
/// any missing/corrupt on-disk blob discovered during verification without depending on server types.
pub type BlobHealingProvider = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Journal mutation strategy for [`SealedCasPayload`].
#[derive(Debug, Clone)]
pub enum JournalWriteOp {
    /// Write a fresh generation journal file (full rewrite) and prune obsolete journals.
    WriteFull {
        journal_file: String,
        bytes: Vec<u8>,
    },
    /// Append exact line bytes to an existing active journal file (requires `expected_prev_len`).
    Append {
        journal_file: String,
        expected_prev_len: u64,
        append_bytes: Vec<u8>,
    },
}

/// Plain-data sealed CAS payload (zero `dotwork-server` types).
#[derive(Clone)]
pub struct SealedCasPayload {
    pub expected_prev_gen: Option<u64>,
    pub next_gen: u64,
    pub required_blobs: BTreeMap<String, Vec<u8>>,
    pub required_trees: BTreeMap<String, Vec<u8>>,
    pub verify_blob_shas: BTreeSet<String>,
    pub blob_healer: Option<BlobHealingProvider>,
    pub journal_op: JournalWriteOp,
    pub sealed_head_json: Vec<u8>,
}

impl std::fmt::Debug for SealedCasPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedCasPayload")
            .field("expected_prev_gen", &self.expected_prev_gen)
            .field("next_gen", &self.next_gen)
            .field("required_blobs", &self.required_blobs.len())
            .field("required_trees", &self.required_trees.len())
            .field("verify_blob_shas", &self.verify_blob_shas.len())
            .field("has_healer", &self.blob_healer.is_some())
            .finish()
    }
}

/// Optional borrowed healers for zero-copy server CAS publication through [`publish_cas_locked_with_healer`].
pub struct CasObjectHealers<'a> {
    pub blob_healer: &'a dyn Fn(&str) -> Result<Vec<u8>, String>,
    pub verify_tree_shas: &'a BTreeSet<String>,
    pub tree_validator: &'a dyn Fn(&[u8], &str) -> bool,
    pub tree_healer: &'a dyn Fn(&str) -> Result<Vec<u8>, String>,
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
            && (name_str == "journal.jsonl"
                || (name_str.starts_with("journal-g") && name_str.ends_with(".jsonl")))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn ensure_cas_objects_with_healing_inner(
    persist_dir: &Path,
    cas: &SealedCasPayload,
    healers: Option<&CasObjectHealers<'_>>,
) -> Result<(), String> {
    let extra_trees = healers.map(|h| h.verify_tree_shas.len()).unwrap_or(0);
    if cas.required_blobs.is_empty()
        && cas.verify_blob_shas.is_empty()
        && cas.required_trees.is_empty()
        && extra_trees == 0
    {
        return Ok(());
    }
    let blobs_dir = persist_dir.join("blobs");
    let trees_dir = persist_dir.join("trees");
    create_dir_all_durable(&blobs_dir).map_err(|e| format!("create blobs dir: {e}"))?;
    create_dir_all_durable(&trees_dir).map_err(|e| format!("create trees dir: {e}"))?;

    for (sha, bytes) in &cas.required_blobs {
        let p = blobs_dir.join(sha);
        if matches!(fs::symlink_metadata(&p), Ok(m) if m.is_file() && m.len() as usize == bytes.len())
        {
            continue;
        }
        let tmp = blobs_dir.join(format!(".{sha}.{}.tmp", std::process::id()));
        write_file_synced(&tmp, bytes).map_err(|e| format!("write blob {sha}: {e}"))?;
        if let Err(e) = fs::rename(&tmp, &p) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("rename blob {sha}: {e}"));
        }
    }

    for sha in &cas.verify_blob_shas {
        let p = blobs_dir.join(sha);
        let ok_on_disk = match fs::read(&p) {
            Ok(raw) => sha256_hex(&raw) == *sha,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(format!(
                    "CAS integrity error reading existing blob `{sha}`: {e}"
                ));
            }
        };
        if !ok_on_disk {
            let healed = if let Some(h) = healers {
                (h.blob_healer)(sha)?
            } else if let Some(ref healer) = cas.blob_healer {
                healer(sha).ok_or_else(|| {
                    format!(
                        "Missing or corrupt CAS blob `{sha}` on disk and healer could not supply bytes."
                    )
                })?
            } else {
                return Err(format!(
                    "Missing or corrupt CAS blob `{sha}` on disk and no healing provider available."
                ));
            };
            if sha256_hex(&healed) != *sha {
                return Err(format!(
                    "Healed bytes for CAS blob `{sha}` failed SHA-256 verification."
                ));
            }
            let tmp = blobs_dir.join(format!(".{sha}.{}.heal.tmp", std::process::id()));
            write_file_synced(&tmp, &healed).map_err(|e| format!("heal blob {sha}: {e}"))?;
            if let Err(e) = fs::rename(&tmp, &p) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("rename healed blob {sha}: {e}"));
            }
        }
    }

    for (sha, bytes) in &cas.required_trees {
        let p = trees_dir.join(format!("{sha}.json"));
        if matches!(fs::symlink_metadata(&p), Ok(m) if m.is_file() && m.len() as usize == bytes.len())
        {
            continue;
        }
        let tmp = trees_dir.join(format!(".{sha}.{}.tmp", std::process::id()));
        write_file_synced(&tmp, bytes).map_err(|e| format!("write tree {sha}: {e}"))?;
        if let Err(e) = fs::rename(&tmp, &p) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("rename tree {sha}: {e}"));
        }
    }

    if let Some(h) = healers {
        for sha in h.verify_tree_shas {
            let p = trees_dir.join(format!("{sha}.json"));
            let ok_on_disk = match fs::read(&p) {
                Ok(raw) => (h.tree_validator)(&raw, sha),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => {
                    return Err(format!(
                        "CAS integrity error reading existing tree `{sha}`: {e}"
                    ));
                }
            };
            if !ok_on_disk {
                let bytes = (h.tree_healer)(sha)?;
                let tmp = trees_dir.join(format!(".{sha}.{}.heal.tmp", std::process::id()));
                write_file_synced(&tmp, &bytes).map_err(|e| format!("write tree {sha}: {e}"))?;
                if let Err(e) = fs::rename(&tmp, &p) {
                    let _ = fs::remove_file(&tmp);
                    return Err(format!("rename tree {sha}: {e}"));
                }
            }
        }
    }

    // Always fsync BOTH object directories even when pre-existing object bytes already matched
    // on disk so retries after an earlier directory-fsync failure still establish durability.
    fsync_dir_checked(&blobs_dir)?;
    fsync_dir_checked(&trees_dir)?;
    Ok(())
}

/// Single live CAS publication authority. Requires a held [`PersistDirGuard`] proving exclusive
/// ownership of `persist_dir`. Returns `Ok((next_gen, dir_sync_warning))` once `head.json` is
/// atomically renamed. Any failure BEFORE `fs::rename` returns `Err`; any directory-fsync failure
/// AFTER `fs::rename` returns `Ok((next_gen, Some(warning)))` so callers never roll back after the
/// irreversible commit point.
pub fn publish_cas_locked(
    persist_guard: &PersistDirGuard,
    cas: &SealedCasPayload,
) -> Result<(u64, Option<String>), String> {
    publish_cas_locked_with_healer(persist_guard, cas, None)
}

/// Zero-copy borrowed-healer variant of [`publish_cas_locked`] used by `history_engine::persist`.
pub fn publish_cas_locked_with_healer(
    persist_guard: &PersistDirGuard,
    cas: &SealedCasPayload,
    healers: Option<&CasObjectHealers<'_>>,
) -> Result<(u64, Option<String>), String> {
    let persist_dir = persist_guard.dir();
    if let Some(expected_gen) = cas.expected_prev_gen {
        let actual_gen = crate::disk_tx::read_head_commit_info_strict(persist_dir)?
            .map(|(g, _, _)| g);
        if actual_gen != Some(expected_gen) {
            return Err(format!(
                "CAS head generation drift (expected {expected_gen}, found {:?}).",
                actual_gen
            ));
        }
    }
    let pid = std::process::id();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    ensure_cas_objects_with_healing_inner(persist_dir, cas, healers)?;
    let full_journal_keep: Option<&str> = match &cas.journal_op {
        JournalWriteOp::WriteFull {
            journal_file,
            bytes,
        } => {
            let jpath = persist_dir.join(journal_file);
            let tmp = persist_dir.join(format!(".{journal_file}.{pid}.{nonce}.tmp"));
            write_file_synced(&tmp, bytes)
                .map_err(|e| format!("write journal {journal_file}: {e}"))?;
            if let Err(e) = fs::rename(&tmp, &jpath) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("rename journal {journal_file}: {e}"));
            }
            fsync_dir_checked(persist_dir)?;
            Some(journal_file.as_str())
        }
        JournalWriteOp::Append {
            journal_file,
            expected_prev_len,
            append_bytes,
        } => {
            let jpath = persist_dir.join(journal_file);
            let meta = fs::metadata(&jpath)
                .map_err(|e| format!("stat active journal {journal_file}: {e}"))?;
            if meta.len() != *expected_prev_len {
                return Err(format!(
                    "Active journal `{journal_file}` length drift (expected {expected_prev_len}, found {}).",
                    meta.len()
                ));
            }
            let mut f = fs::OpenOptions::new()
                .append(true)
                .open(&jpath)
                .map_err(|e| format!("open journal {journal_file} for append: {e}"))?;
            f.write_all(append_bytes)
                .map_err(|e| format!("append journal {journal_file}: {e}"))?;
            f.sync_all()
                .map_err(|e| format!("sync journal {journal_file}: {e}"))?;
            None
        }
    };

    let tmp_head = persist_dir.join(format!(".head-{pid}-{nonce}.json.tmp"));
    write_file_synced(&tmp_head, &cas.sealed_head_json)
        .map_err(|e| format!("write temp head.json: {e}"))?;
    if let Err(e) = maybe_inject_test_cas_pre_rename_fault() {
        let _ = fs::remove_file(&tmp_head);
        return Err(e);
    }
    // ATOMIC COMMIT POINT
    if let Err(e) = fs::rename(&tmp_head, persist_dir.join("head.json")) {
        let _ = fs::remove_file(&tmp_head);
        return Err(format!("atomic rename head.json: {e}"));
    }

    // POST-COMMIT POINT (IRREVERSIBLE): directory fsync failure yields a warning, NEVER Err.
    let head_sync_warn = match maybe_inject_test_cas_dir_sync_fault()
        .and_then(|_| fsync_dir_checked(persist_dir))
    {
        Ok(()) => None,
        Err(e) => Some(format!(
            "head.json installed at {}, but directory fsync failed: {e}",
            persist_dir.join("head.json").display()
        )),
    };
    if head_sync_warn.is_none() {
        if let Some(keep_name) = full_journal_keep {
            prune_old_journals(persist_dir, keep_name);
        }
    }
    Ok((cas.next_gen, head_sync_warn))
}

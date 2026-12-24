//! Plain-data 2PC publication seam for `dotwork-workspace-store` (Contract 2.1 & 2.4).
//!
//! Enforces at compile time:
//! - Every journaled host write (`HostOnly` / `HostAndCas`) AND every CAS write (`CasOnly`)
//!   MUST hold a [`PersistDirGuard`] (`.dotwork-persist.lock`).
//! - Every host destination MUST be locked under host-global [`SortedPhysicalDestGuards`]
//!   acquired strictly AFTER [`PersistDirGuard`].
//! - [`PreparedPublication`] has private fields and can ONLY be constructed by [`prepare`],
//!   guaranteeing zero unlocked journal or CAS writes across crate boundaries!

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::faults::{
    maybe_inject_test_cas_dir_sync_fault, maybe_inject_test_cas_pre_rename_fault,
    maybe_inject_test_journal_dir_sync_fault, maybe_inject_test_pending_unlink_after_cas_fault,
    take_disk_op_fault_if_matching, TestDiskBatchFault,
};
use crate::fs_durable::{
    canonical_or_absolute, create_dir_all_durable, fsync_dir_checked, fsync_parent_dir_fail_closed,
    remove_file_not_found_ok, sha256_hex, write_file_synced, write_file_synced_with_mode,
};
use crate::locks::{
    acquire_persist_lock, acquire_physical_dest_locks, check_foreign_active_owners,
    clear_dest_active_owners, write_dest_active_owners, PersistDirGuard, SortedPhysicalDestGuards,
};

pub const MISSING_DISK_FP: &str = "__MISSING__";

/// Read-only blob-healing callback passed inside [`SealedCasPayload`] so `publish()` can heal any
/// missing/corrupt on-disk CAS blob discovered during verification without depending on server types.
pub type BlobHealingProvider = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Typed rejection reason for pre-commit / clean-rollback failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    StaleCasGen {
        expected: Option<u64>,
        actual: Option<u64>,
    },
    ExternalDiskDrift {
        path: PathBuf,
        expected_fp: String,
        actual_fp: String,
    },
    ArchiveKeepRefused,
    NonConvergentPreparation,
    Conflict(String),
    IoFailure(String),
}

/// Error returned by [`lock_and_observe`] or [`prepare`] (always before any host/CAS mutation!).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareError {
    Rejected(RejectReason),
}

impl PrepareError {
    pub fn into_outcome(self) -> PublishOutcome {
        match self {
            Self::Rejected(reason) => PublishOutcome::RejectedClean { reason },
        }
    }
}

/// Exhaustive 2PC publication outcome (Contract 2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishOutcome {
    RejectedClean {
        reason: RejectReason,
    },
    RejectedJournalPending {
        reason: RejectReason,
        warning: String,
        write_fenced: bool,
    },
    RejectedRecoveryRequired {
        reason: String,
    },
    CommittedMemoryOnly,
    CommittedRoomSidecarOnly,
    CommittedArtifactSidecarOnly,
    CommittedHostOnly {
        warning: Option<String>,
        write_fenced: bool,
    },
    CommittedCas {
        generation: u64,
        tx_id: String,
        host_written: bool,
        warning: Option<String>,
        write_fenced: bool,
    },
    ExportedArchive {
        destination: PathBuf,
    },
}

impl PublishOutcome {
    /// True iff the mutation crossed the commit point and MUST be installed in memory.
    pub fn must_install(&self) -> bool {
        matches!(
            self,
            Self::CommittedMemoryOnly
                | Self::CommittedRoomSidecarOnly
                | Self::CommittedArtifactSidecarOnly
                | Self::CommittedHostOnly { .. }
                | Self::CommittedCas { .. }
                | Self::ExportedArchive { .. }
        )
    }

    pub fn is_rejected(&self) -> bool {
        !self.must_install()
    }

    pub fn write_fenced(&self) -> bool {
        match self {
            Self::RejectedJournalPending { write_fenced, .. }
            | Self::CommittedHostOnly { write_fenced, .. }
            | Self::CommittedCas { write_fenced, .. } => *write_fenced,
            Self::RejectedRecoveryRequired { .. } => true,
            _ => false,
        }
    }

    pub fn warning(&self) -> Option<&str> {
        match self {
            Self::RejectedJournalPending { warning, .. } => Some(warning.as_str()),
            Self::CommittedHostOnly { warning, .. } | Self::CommittedCas { warning, .. } => {
                warning.as_deref()
            }
            _ => None,
        }
    }
}

/// Single host file write inside [`CasPublicationRequest`].
#[derive(Debug, Clone)]
pub struct HostWriteOp {
    pub dst: PathBuf,
    pub bytes: Vec<u8>,
    pub expected_prior_fp: Option<String>,
}

/// Single host file removal inside [`CasPublicationRequest`].
#[derive(Debug, Clone)]
pub struct HostDeleteOp {
    pub dst: PathBuf,
    pub expected_prior_fp: Option<String>,
}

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

/// Plain-data sealed CAS payload prepared BEFORE [`prepare`] / [`publish`] (zero server types!).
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

/// Plain-data cross-crate publication request (`dotwork-workspace-store` — zero `dotwork-server` dep).
#[derive(Debug, Clone)]
pub struct CasPublicationRequest {
    pub tx_id: String,
    pub host_writes: Vec<HostWriteOp>,
    pub host_deletes: Vec<HostDeleteOp>,
    pub cas_payload: Option<SealedCasPayload>,
}

/// Locked observation captured under held [`PersistDirGuard`] + [`SortedPhysicalDestGuards`].
/// Consumed by [`prepare`] so guards remain held continuously across `seal()` -> `prepare()` -> `publish()`.
pub struct LockedObservation {
    pub persist_guard: PersistDirGuard,
    pub dest_guards: SortedPhysicalDestGuards,
    pub before_images: BTreeMap<PathBuf, Option<Vec<u8>>>,
    pub before_fps: BTreeMap<PathBuf, String>,
    pub locked_cas_gen: Option<u64>,
    pub prev_committed_tx_ids: Vec<String>,
    pub prev_last_committed_tx_id: Option<String>,
    pub prev_journal_file: Option<String>,
    pub prev_journal_len: Option<u64>,
}

#[derive(Deserialize)]
struct ObservedHeadMeta {
    #[serde(default)]
    generation: u64,
    #[serde(default)]
    journal_file: Option<String>,
    #[serde(default)]
    committed_journal_bytes: Option<u64>,
    #[serde(default)]
    last_committed_tx_id: Option<String>,
    #[serde(default)]
    committed_tx_ids: Vec<String>,
}

/// Phase 4 store primitive: acquires [`PersistDirGuard`] FIRST, checks unresolved journals,
/// acquires host-global [`SortedPhysicalDestGuards`] SECOND, verifies foreign active-owner markers,
/// captures locked disk before-images & fingerprints, and observes locked `head.json` metadata.
pub fn lock_and_observe(
    persist_dir: &Path,
    dest_paths: &BTreeSet<PathBuf>,
) -> Result<LockedObservation, PrepareError> {
    let persist_guard = acquire_persist_lock(persist_dir)
        .map_err(|e| PrepareError::Rejected(RejectReason::IoFailure(e)))?;
    let canon_persist = persist_guard.dir().to_path_buf();
    let tx_dir = canon_persist.join("disk-tx");

    // Fail closed if an unresolved crash journal still sits under this persist dir!
    let pending_exists = !matches!(
        fs::symlink_metadata(tx_dir.join("pending.json")),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
    );
    let priors_exists = !matches!(
        fs::symlink_metadata(tx_dir.join("pending-priors")),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
    );
    if pending_exists || priors_exists {
        return Err(PrepareError::Rejected(RejectReason::Conflict(format!(
            "Unresolved pending disk-tx journal at `{}` requires recovery before new writes.",
            tx_dir.display()
        ))));
    }

    let sorted_canon_dsts: BTreeSet<PathBuf> = dest_paths
        .iter()
        .map(|p| canonical_or_absolute(p))
        .collect();
    let dest_guards = acquire_physical_dest_locks(&sorted_canon_dsts)
        .map_err(|e| PrepareError::Rejected(RejectReason::IoFailure(e)))?;

    check_foreign_active_owners(&sorted_canon_dsts, Some(&tx_dir), None)
        .map_err(|e| PrepareError::Rejected(RejectReason::Conflict(e)))?;

    let mut before_images = BTreeMap::new();
    let mut before_fps = BTreeMap::new();
    for canon in &sorted_canon_dsts {
        match fs::symlink_metadata(canon) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(PrepareError::Rejected(RejectReason::Conflict(format!(
                        "Refusing to mutate symlink destination `{}`.",
                        canon.display()
                    ))));
                }
                let bytes = fs::read(canon).map_err(|e| {
                    PrepareError::Rejected(RejectReason::IoFailure(format!(
                        "read locked destination {}: {e}",
                        canon.display()
                    )))
                })?;
                let fp = sha256_hex(&bytes);
                before_images.insert(canon.clone(), Some(bytes));
                before_fps.insert(canon.clone(), fp);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                before_images.insert(canon.clone(), None);
                before_fps.insert(canon.clone(), MISSING_DISK_FP.to_string());
            }
            Err(e) => {
                return Err(PrepareError::Rejected(RejectReason::IoFailure(format!(
                    "stat locked destination {}: {e}",
                    canon.display()
                ))));
            }
        }
    }

    // Observe locked `head.json` metadata (if present).
    let head_path = canon_persist.join("head.json");
    let (
        locked_cas_gen,
        prev_committed_tx_ids,
        prev_last_committed_tx_id,
        prev_journal_file,
        prev_journal_len,
    ) = match fs::read(&head_path) {
        Ok(raw) => {
            let meta: ObservedHeadMeta = serde_json::from_slice(&raw).map_err(|e| {
                PrepareError::Rejected(RejectReason::IoFailure(format!(
                    "corrupt head.json at {}: {e}",
                    head_path.display()
                )))
            })?;
            (
                Some(meta.generation),
                meta.committed_tx_ids,
                meta.last_committed_tx_id,
                meta.journal_file,
                meta.committed_journal_bytes,
            )
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, Vec::new(), None, None, None),
        Err(e) => {
            return Err(PrepareError::Rejected(RejectReason::IoFailure(format!(
                "read head.json at {}: {e}",
                head_path.display()
            ))));
        }
    };

    Ok(LockedObservation {
        persist_guard,
        dest_guards,
        before_images,
        before_fps,
        locked_cas_gen,
        prev_committed_tx_ids,
        prev_last_committed_tx_id,
        prev_journal_file,
        prev_journal_len,
    })
}

/// Opaque prepared 2PC publication unit (only constructible via [`prepare`], compile-time proving
/// both [`PersistDirGuard`] and [`SortedPhysicalDestGuards`] are held and all preconditions passed).
pub struct PreparedPublication {
    req: CasPublicationRequest,
    obs: LockedObservation,
    canon_ops: Vec<PreparedHostOp>,
}

enum PreparedHostOp {
    Write { dst: PathBuf, bytes: Vec<u8> },
    Remove { dst: PathBuf },
}

/// Phase 5 store primitive: validates all destination locks, expected prior disk fingerprints, and
/// expected CAS generation under the held [`LockedObservation`], returning an opaque
/// [`PreparedPublication`] ready for [`publish`].
pub fn prepare(
    req: CasPublicationRequest,
    obs: LockedObservation,
) -> Result<PreparedPublication, PrepareError> {
    if let Some(ref cas) = req.cas_payload {
        if cas.expected_prev_gen != obs.locked_cas_gen {
            return Err(PrepareError::Rejected(RejectReason::StaleCasGen {
                expected: cas.expected_prev_gen,
                actual: obs.locked_cas_gen,
            }));
        }
    }

    let mut canon_ops = Vec::with_capacity(req.host_writes.len() + req.host_deletes.len());
    for w in &req.host_writes {
        let canon = canonical_or_absolute(&w.dst);
        if !obs.dest_guards.locked_paths().contains(&canon) {
            return Err(PrepareError::Rejected(RejectReason::Conflict(format!(
                "Unlocked host write destination `{}` — must be covered by LockedObservation.",
                canon.display()
            ))));
        }
        if let Some(ref expected) = w.expected_prior_fp {
            let actual = obs
                .before_fps
                .get(&canon)
                .map(String::as_str)
                .unwrap_or(MISSING_DISK_FP);
            if actual != expected.as_str() {
                return Err(PrepareError::Rejected(RejectReason::ExternalDiskDrift {
                    path: canon,
                    expected_fp: expected.clone(),
                    actual_fp: actual.to_string(),
                }));
            }
        }
        canon_ops.push(PreparedHostOp::Write {
            dst: canon,
            bytes: w.bytes.clone(),
        });
    }
    for d in &req.host_deletes {
        let canon = canonical_or_absolute(&d.dst);
        if !obs.dest_guards.locked_paths().contains(&canon) {
            return Err(PrepareError::Rejected(RejectReason::Conflict(format!(
                "Unlocked host delete destination `{}` — must be covered by LockedObservation.",
                canon.display()
            ))));
        }
        if let Some(ref expected) = d.expected_prior_fp {
            let actual = obs
                .before_fps
                .get(&canon)
                .map(String::as_str)
                .unwrap_or(MISSING_DISK_FP);
            if actual != expected.as_str() {
                return Err(PrepareError::Rejected(RejectReason::ExternalDiskDrift {
                    path: canon,
                    expected_fp: expected.clone(),
                    actual_fp: actual.to_string(),
                }));
            }
        }
        canon_ops.push(PreparedHostOp::Remove { dst: canon });
    }

    Ok(PreparedPublication {
        req,
        obs,
        canon_ops,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorePendingJournal {
    tx_id: String,
    entries: Vec<StorePendingEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorePendingEntry {
    dst: String,
    prior_existed: bool,
    prior_sha256: Option<String>,
    prior_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_mode: Option<u32>,
    target_sha256: Option<String>,
}

fn rollback_host_ops(
    applied: &[(&Path, Option<&[u8]>, Option<u32>)],
    tx_dir: &Path,
    locked_dsts: &BTreeSet<PathBuf>,
    tx_id: &str,
    reason: RejectReason,
) -> PublishOutcome {
    let mut rollback_errors = Vec::new();
    let mut touched_parents = BTreeSet::new();
    for (dst, prior_bytes, prior_mode) in applied.iter().rev() {
        if let Some(parent) = dst.parent() {
            touched_parents.insert(parent.to_path_buf());
        }
        match prior_bytes {
            Some(bytes) => {
                if let Some(parent) = dst.parent() {
                    if let Err(e) = create_dir_all_durable(parent) {
                        rollback_errors.push(format!("mkdir {}: {e}", parent.display()));
                        continue;
                    }
                }
                let tmp = dst.with_extension(format!("dotwork-rb-{}.tmp", std::process::id()));
                if let Err(e) = write_file_synced_with_mode(&tmp, bytes, *prior_mode) {
                    rollback_errors.push(format!("write rollback {}: {e}", tmp.display()));
                    continue;
                }
                if let Err(e) = fs::rename(&tmp, dst) {
                    let _ = fs::remove_file(&tmp);
                    rollback_errors.push(format!("rename rollback {}: {e}", dst.display()));
                }
            }
            None => {
                if let Err(e) = remove_file_not_found_ok(dst) {
                    rollback_errors.push(e);
                }
            }
        }
    }
    for parent in &touched_parents {
        if let Err(e) = fsync_parent_dir_fail_closed(parent) {
            rollback_errors.push(e);
        }
    }
    if !rollback_errors.is_empty() {
        return PublishOutcome::RejectedRecoveryRequired {
            reason: format!(
                "Host rollback incomplete ({reason:?}): {}",
                rollback_errors.join("; ")
            ),
        };
    }

    // Priors fully restored -> clean up pending journal + priors + active-owner markers.
    let cleanup_warn = cleanup_tx_journal(tx_dir, locked_dsts, tx_id);
    match cleanup_warn {
        Ok(None) => PublishOutcome::RejectedClean { reason },
        Ok(Some(warn)) => PublishOutcome::RejectedJournalPending {
            reason,
            warning: warn,
            write_fenced: true,
        },
        Err(err) => PublishOutcome::RejectedJournalPending {
            reason,
            warning: err,
            write_fenced: true,
        },
    }
}

fn cleanup_tx_journal(
    tx_dir: &Path,
    locked_dsts: &BTreeSet<PathBuf>,
    tx_id: &str,
) -> Result<Option<String>, String> {
    if let Err(e) = maybe_inject_test_pending_unlink_after_cas_fault() {
        return Err(e);
    }
    remove_file_not_found_ok(&tx_dir.join("pending.json"))?;
    let priors_dir = tx_dir.join("pending-priors");
    match fs::remove_dir_all(&priors_dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("remove pending-priors: {e}")),
    }
    let dir_sync_warn = match maybe_inject_test_journal_dir_sync_fault()
        .and_then(|_| fsync_dir_checked(tx_dir))
    {
        Ok(()) => None,
        Err(e) => Some(e),
    };
    clear_dest_active_owners(locked_dsts, tx_id);
    Ok(dir_sync_warn)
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

/// Optional borrowed healers for zero-copy server CAS publication through [`publish_cas_locked_with_healer`].
pub struct CasObjectHealers<'a> {
    pub blob_healer: &'a dyn Fn(&str) -> Result<Vec<u8>, String>,
    pub verify_tree_shas: &'a BTreeSet<String>,
    pub tree_validator: &'a dyn Fn(&[u8], &str) -> bool,
    pub tree_healer: &'a dyn Fn(&str) -> Result<Vec<u8>, String>,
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

    // Verify every reachable blob SHA on disk, healing any missing or corrupt blob via provider!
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

    // P1.2: Always fsync BOTH object directories even when pre-existing object bytes already
    // matched on disk, so a retry after an earlier object-directory fsync failure still
    // establishes namespace durability before `head.json` is installed!
    fsync_dir_checked(&blobs_dir)?;
    fsync_dir_checked(&trees_dir)?;
    Ok(())
}

/// Single live CAS publication authority shared by [`publish`] AND `dotwork-server`'s
/// `history_engine::persist` (eliminating dual CAS write paths — Audit P0-1!).
///
/// Requires a held [`PersistDirGuard`] proving exclusive ownership of `persist_dir`.
/// Returns `Ok((next_gen, dir_sync_warning))` once `head.json` has been atomically renamed.
/// Any failure BEFORE `fs::rename(&tmp_head, head.json)` returns `Err(...)`.
/// Any directory-fsync failure AFTER `head.json` rename returns `Ok((next_gen, Some(warning)))`
/// so callers NEVER roll back after the irreversible CAS commit point!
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
    // ATOMIC COMMIT POINT!
    if let Err(e) = fs::rename(&tmp_head, persist_dir.join("head.json")) {
        let _ = fs::remove_file(&tmp_head);
        return Err(format!("atomic rename head.json: {e}"));
    }

    // POST-COMMIT POINT (IRREVERSIBLE): directory fsync failure yields a warning, NEVER Err!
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

/// Phase 6 store primitive: executes the prepared 2PC publication under the held guards,
/// respecting the exact Contract 2.4 transition table (host-ok/CAS-fail before swap rolls back
/// host files; post-CAS swap is IRREVERSIBLE and NEVER rolls back host files!).
pub fn publish(prepared: PreparedPublication) -> PublishOutcome {
    let PreparedPublication {
        req,
        obs,
        canon_ops,
    } = prepared;
    let persist_dir = obs.persist_guard.dir().to_path_buf();
    let tx_dir = persist_dir.join("disk-tx");
    let locked_dsts = obs.dest_guards.locked_paths().clone();
    let has_host_ops = !canon_ops.is_empty();
    let pid = std::process::id();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    // 1. Journal host priors & write active-owner markers (only if host files are being mutated).
    let mut prior_modes: BTreeMap<PathBuf, Option<u32>> = BTreeMap::new();
    if has_host_ops {
        if let Err(e) = create_dir_all_durable(&tx_dir) {
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(format!("create disk-tx dir: {e}")),
            };
        }
        let priors_dir = tx_dir.join("pending-priors");
        if let Err(e) = create_dir_all_durable(&priors_dir) {
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(format!("create pending-priors dir: {e}")),
            };
        }
        let mut entries = Vec::with_capacity(canon_ops.len());
        for (idx, op) in canon_ops.iter().enumerate() {
            let (dst, target_sha) = match op {
                PreparedHostOp::Write { dst, bytes } => (dst, Some(sha256_hex(bytes))),
                PreparedHostOp::Remove { dst } => (dst, None),
            };
            let prior_bytes = obs.before_images.get(dst).and_then(|o| o.as_deref());
            #[cfg(unix)]
            let mode = fs::symlink_metadata(dst).ok().map(|m| {
                use std::os::unix::fs::PermissionsExt;
                m.permissions().mode() & 0o7777
            });
            #[cfg(not(unix))]
            let mode: Option<u32> = None;
            prior_modes.insert(dst.clone(), mode);

            let (prior_existed, prior_sha, prior_file) = match prior_bytes {
                Some(bytes) => {
                    let fname = format!("prior-{idx}.bin");
                    let ppath = priors_dir.join(&fname);
                    if let Err(e) = write_file_synced(&ppath, bytes) {
                        let _ = fs::remove_dir_all(&priors_dir);
                        return PublishOutcome::RejectedClean {
                            reason: RejectReason::IoFailure(format!("write prior {fname}: {e}")),
                        };
                    }
                    (true, Some(sha256_hex(bytes)), Some(fname))
                }
                None => (false, None, None),
            };
            entries.push(StorePendingEntry {
                dst: dst.to_string_lossy().to_string(),
                prior_existed,
                prior_sha256: prior_sha,
                prior_file,
                prior_mode: mode,
                target_sha256: target_sha,
            });
        }
        if let Err(e) = fsync_dir_checked(&priors_dir) {
            let _ = fs::remove_dir_all(&priors_dir);
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(e),
            };
        }
        let journal = StorePendingJournal {
            tx_id: req.tx_id.clone(),
            entries,
        };
        let journal_bytes = match serde_json::to_vec_pretty(&journal) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_dir_all(&priors_dir);
                return PublishOutcome::RejectedClean {
                    reason: RejectReason::IoFailure(format!("serialize pending.json: {e}")),
                };
            }
        };
        let tmp_pending = tx_dir.join(format!(".pending-{pid}-{nonce}.tmp"));
        if let Err(e) = write_file_synced(&tmp_pending, &journal_bytes)
            .map_err(|e| e.to_string())
            .and_then(|_| fs::rename(&tmp_pending, tx_dir.join("pending.json")).map_err(|e| e.to_string()))
            .and_then(|_| fsync_dir_checked(&tx_dir))
        {
            let _ = fs::remove_file(&tmp_pending);
            let _ = fs::remove_dir_all(&priors_dir);
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(format!("install pending.json: {e}")),
            };
        }
        if let Err(e) = write_dest_active_owners(&locked_dsts, &req.tx_id, &tx_dir, pid, nonce) {
            let _ = remove_file_not_found_ok(&tx_dir.join("pending.json"));
            let _ = fs::remove_dir_all(&priors_dir);
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(e),
            };
        }
    }

    // 2. Apply host writes/removals with deterministic fault injection & clean rollback on error.
    let mut applied: Vec<(&Path, Option<&[u8]>, Option<u32>)> = Vec::new();
    let mut touched_parents: BTreeSet<PathBuf> = BTreeSet::new();
    for (idx, op) in canon_ops.iter().enumerate() {
        let op_no = idx + 1;
        let (dst, step_res) = match op {
            PreparedHostOp::Write { dst, bytes } => {
                let mode = prior_modes.get(dst).copied().flatten();
                let res = (|| -> Result<(), String> {
                    if let Some(parent) = dst.parent() {
                        create_dir_all_durable(parent)
                            .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                    }
                    let tmp = dst.with_extension(format!("dotwork-{pid}-{nonce}-{idx}.tmp"));
                    write_file_synced_with_mode(&tmp, bytes, mode)
                        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
                    if let Err(e) = fs::rename(&tmp, dst) {
                        let _ = fs::remove_file(&tmp);
                        return Err(format!("rename {} -> {}: {e}", tmp.display(), dst.display()));
                    }
                    Ok(())
                })();
                (dst.as_path(), res)
            }
            PreparedHostOp::Remove { dst } => (dst.as_path(), remove_file_not_found_ok(dst)),
        };
        if let Err(e) = step_res {
            return rollback_host_ops(
                &applied,
                &tx_dir,
                &locked_dsts,
                &req.tx_id,
                RejectReason::IoFailure(e),
            );
        }
        let prior = obs.before_images.get(dst).and_then(|o| o.as_deref());
        let mode = prior_modes.get(dst).copied().flatten();
        applied.push((dst, prior, mode));
        if let Some(parent) = dst.parent() {
            touched_parents.insert(parent.to_path_buf());
        }
        if let Some(fault) = take_disk_op_fault_if_matching(op_no) {
            match fault {
                TestDiskBatchFault::SimulateCrashAfterFirstOp => {
                    // Intentionally leave pending.json + priors on disk for crash-recovery testing!
                    return PublishOutcome::RejectedJournalPending {
                        reason: RejectReason::IoFailure(
                            "Injected simulated crash after first disk op".into(),
                        ),
                        warning: "Simulated crash left pending disk-tx journal".into(),
                        write_fenced: true,
                    };
                }
                TestDiskBatchFault::FailAfterDiskOp(_) => {
                    return rollback_host_ops(
                        &applied,
                        &tx_dir,
                        &locked_dsts,
                        &req.tx_id,
                        RejectReason::IoFailure(format!(
                            "Injected test failure after disk op {op_no}"
                        )),
                    );
                }
                TestDiskBatchFault::ExternalEditBeforeRollback { target, bytes, .. } => {
                    let _ = write_file_synced(&target, &bytes);
                    return rollback_host_ops(
                        &applied,
                        &tx_dir,
                        &locked_dsts,
                        &req.tx_id,
                        RejectReason::IoFailure("Injected external edit before rollback".into()),
                    );
                }
                _ => {}
            }
        }
    }
    for parent in &touched_parents {
        if let Err(e) = fsync_parent_dir_fail_closed(parent) {
            return rollback_host_ops(
                &applied,
                &tx_dir,
                &locked_dsts,
                &req.tx_id,
                RejectReason::IoFailure(e),
            );
        }
    }

    // 3. Host-only commit path (no CAS payload).
    let Some(cas) = req.cas_payload else {
        if !has_host_ops {
            return PublishOutcome::CommittedHostOnly {
                warning: None,
                write_fenced: false,
            };
        }
        return match cleanup_tx_journal(&tx_dir, &locked_dsts, &req.tx_id) {
            Ok(None) => PublishOutcome::CommittedHostOnly {
                warning: None,
                write_fenced: false,
            },
            Ok(Some(warn)) => PublishOutcome::CommittedHostOnly {
                warning: Some(warn),
                write_fenced: true,
            },
            Err(err) => rollback_host_ops(
                &applied,
                &tx_dir,
                &locked_dsts,
                &req.tx_id,
                RejectReason::IoFailure(format!("host-only journal unlink failed: {err}")),
            ),
        };
    };

    // 4. CAS publication phase — delegates to the single `publish_cas_locked` authority!
    let cas_res = publish_cas_locked(&obs.persist_guard, &cas);
    let (next_gen, cas_dir_warn) = match cas_res {
        Ok(pair) => pair,
        Err(err) => {
            if has_host_ops {
                return rollback_host_ops(
                    &applied,
                    &tx_dir,
                    &locked_dsts,
                    &req.tx_id,
                    RejectReason::IoFailure(err),
                );
            }
            return PublishOutcome::RejectedClean {
                reason: RejectReason::IoFailure(err),
            };
        }
    };

    // 5. POST-CAS FINALIZER — IRREVERSIBLE! NEVER roll back host files after `head.json` swapped!
    let mut warnings = Vec::new();
    if let Some(w) = cas_dir_warn {
        warnings.push(w);
    }
    if has_host_ops {
        match cleanup_tx_journal(&tx_dir, &locked_dsts, &req.tx_id) {
            Ok(None) => {}
            Ok(Some(w)) => warnings.push(w),
            Err(e) => warnings.push(format!("post-CAS journal cleanup unconfirmed: {e}")),
        }
    }
    let warning = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join("; "))
    };
    let write_fenced = warning.is_some();

    PublishOutcome::CommittedCas {
        generation: next_gen,
        tx_id: req.tx_id,
        host_written: has_host_ops,
        warning,
        write_fenced,
    }
}

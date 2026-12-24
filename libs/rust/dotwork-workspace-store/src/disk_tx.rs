//! Single authoritative two-phase disk publication & crash-recovery journal for `dotwork-server`.
//!
//! Owns:
//! - Cross-session & cross-process sorted canonical [`PhysicalDestLocks`] (shared by BOTH forward
//!   publication AND crash recovery so separately anchored sessions never race on the same file).
//! - Conflict-aware, permission-preserving [`apply_disk_batch_atomic_two_phase`] + [`PreparedDiskTxCommit`].
//! - Crash recovery [`recover_pending_disk_tx_if_present`] with CAS dir-fsync retry, unconditional
//!   destination parent-directory fsync (even on retried `Skip` entries), and fail-closed metadata checks.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dotwork_workspace_core::RefEntryV2;
use serde::{Deserialize, Serialize};

use crate::faults::{
    maybe_inject_crash_after_first_op, maybe_inject_pre_op_disk_fault,
    maybe_inject_test_cas_dir_sync_fault, maybe_inject_test_journal_dir_sync_fault,
    maybe_inject_test_pending_unlink_after_cas_fault as maybe_inject_test_pending_unlink_fault,
    maybe_inject_test_recovery_parent_sync_fault,
};
use crate::fs_durable::{
    canonical_or_absolute, create_dir_all_durable, fsync_dir_checked,
    fsync_parent_dir_fail_closed, remove_file_not_found_ok, sha256_hex, write_file_synced,
    write_file_synced_with_mode,
};
use crate::locks::{
    acquire_physical_dest_locks as store_acquire_physical_dest_locks, clear_dest_active_owners,
    dest_owner_record_path, read_dest_active_owner, write_dest_active_owners, PersistDirGuard,
    SortedPhysicalDestGuards as PhysicalDestLocks,
};

fn read_head_commit_info_strict_for_recovery(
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
    match std::fs::read(&path) {
        Ok(raw) => {
            let parsed: HeadGenCheck = serde_json::from_slice(&raw)
                .map_err(|e| format!("corrupt head.json at {}: {e}", path.display()))?;
            if parsed.live_beat_id.trim().is_empty() || parsed.live_tree_sha256.trim().is_empty() {
                return Err(format!(
                    "corrupt head.json at {}: missing live beat or tree identity",
                    path.display()
                ));
            }
            if parsed.refs.is_some() && parsed.refs_v2.is_some() {
                return Err(format!(
                    "corrupt head.json at {}: contains BOTH legacy `refs` and structural v2 `refsV2`",
                    path.display()
                ));
            }
            let main_beat = match (&parsed.refs, &parsed.refs_v2) {
                (Some(r1), None) => r1.get("main").map(String::as_str),
                (None, Some(r2)) => r2.get("main").map(|e| e.beat_id.as_str()),
                (None, None) if parsed.generation > 0 => {
                    return Err(format!(
                        "corrupt head.json at {}: missing required `refs` (or `refsV2`) map on generation-stamped head",
                        path.display()
                    ));
                }
                _ => None,
            };
            if let Some(mb) = main_beat {
                if mb != parsed.live_beat_id {
                    return Err(format!(
                        "corrupt head.json at {}: main ref (`{mb}`) disagrees with live_beat_id (`{}`)",
                        path.display(),
                        parsed.live_beat_id
                    ));
                }
            } else if parsed.generation > 0 {
                return Err(format!(
                    "corrupt head.json at {}: modern `refs` map is missing required `main` entry",
                    path.display()
                ));
            }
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

/// One file operation inside an all-or-nothing transactional disk batch.

fn sync_cas_dir_with_fault(dir: &Path) -> Result<(), String> {
    maybe_inject_test_cas_dir_sync_fault()?;
    fsync_dir_checked(dir)
}

pub enum DiskBatchOp {
    Write { dst: PathBuf, bytes: Vec<u8> },
    Remove { dst: PathBuf },
}

fn tx_dir_has_unresolved_journal(tx_dir: &Path) -> Result<bool, String> {
    for name in ["pending.json", "pending-priors"] {
        let p = tx_dir.join(name);
        match std::fs::symlink_metadata(&p) {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "Cannot inspect cross-anchor disk-tx journal {}: {e}",
                    p.display()
                ));
            }
        }
    }
    Ok(false)
}

/// P0-1: Validate a physical mutation destination ONCE so locking, ownership markers, prior
/// capture, journal entry, `rename(2)`, rollback, and recovery all refer to the EXACT same
/// filesystem object!
fn validate_mutation_dest_not_symlink(dst: &Path) -> Result<PathBuf, String> {
    if !dst.is_absolute() {
        return Err(format!(
            "Refusing non-absolute disk mutation destination `{}`.",
            dst.display()
        ));
    }
    match std::fs::symlink_metadata(dst) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "Refusing to mutate symlink destination `{}` (resolve or replace symlink explicitly).",
                dst.display()
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!("stat mutation destination {}: {e}", dst.display()));
        }
    }
    let Some(file_name) = dst.file_name() else {
        return Err(format!(
            "Refusing disk mutation destination without filename: `{}`.",
            dst.display()
        ));
    };
    let parent = dst.parent().ok_or_else(|| {
        format!(
            "Refusing disk mutation destination without parent directory: `{}`.",
            dst.display()
        )
    })?;
    let canon_parent = canonical_or_absolute(parent);
    Ok(canon_parent.join(file_name))
}

/// P0-1 + P1-3: Read-only check that `canon_dst` is NOT currently owned by an unresolved
/// cross-anchor disk transaction. Safe to call without holding `PhysicalDestLocks` (e.g. startup
/// inspection) because it NEVER deletes any ownership marker file!
pub fn check_no_unresolved_dest_owner_readonly(canon_dst: &Path) -> Result<(), String> {
    let Some(owner) = read_dest_active_owner(canon_dst)? else {
        return Ok(());
    };
    let owner_tx_dir = PathBuf::from(&owner.tx_dir);
    if tx_dir_has_unresolved_journal(&owner_tx_dir)? {
        return Err(format!(
            "Destination `{}` is held by an unresolved disk transaction `{}` at {}; recover that workspace before modifying or loading this file.",
            canon_dst.display(),
            owner.tx_id,
            owner_tx_dir.display()
        ));
    }
    Ok(())
}

/// P0-1 + P1-3: Verify that `canon_dst` is NOT currently owned by an unresolved cross-anchor
/// disk transaction. MUST ONLY be called while holding `PhysicalDestLocks` on `canon_dst`;
/// revalidates `owner.tx_id` before removing any stale finalized ownership marker!
pub fn check_no_unresolved_dest_owner_locked(canon_dst: &Path) -> Result<(), String> {
    let Some(owner) = read_dest_active_owner(canon_dst)? else {
        return Ok(());
    };
    let owner_tx_dir = PathBuf::from(&owner.tx_dir);
    if tx_dir_has_unresolved_journal(&owner_tx_dir)? {
        return Err(format!(
            "Destination `{}` is held by an unresolved disk transaction `{}` at {}; recover that workspace before modifying or loading this file.",
            canon_dst.display(),
            owner.tx_id,
            owner_tx_dir.display()
        ));
    }
    if let Ok(Some(rechecked)) = read_dest_active_owner(canon_dst) {
        if rechecked.tx_id == owner.tx_id {
            if let Ok(owner_path) = dest_owner_record_path(canon_dst) {
                let _ = remove_file_not_found_ok(&owner_path);
            }
        }
    }
    Ok(())
}

fn next_unique_tx_nonce() -> u128 {
    static NEXT_NONCE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = NEXT_NONCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u128;
    // Combine wall-clock timestamp with a strictly monotonic in-process counter so concurrent
    // threads on microsecond-granularity clocks (macOS) NEVER collide on `.tmp` filenames or `tx_id`!
    (ts << 24) | (seq & 0x00ff_ffff)
}

pub fn acquire_physical_dest_locks(
    sorted_canon_dsts: &BTreeSet<PathBuf>,
) -> Result<PhysicalDestLocks, String> {
    store_acquire_physical_dest_locks(sorted_canon_dsts)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskTxManifestEntry {
    idx: usize,
    dst: String,
    prior_kind: String, // "file" | "missing"
    prior_file: Option<String>,
    #[serde(default)]
    prior_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_mode: Option<u32>,
    #[serde(default)]
    op_kind: String, // "write" | "remove"
    #[serde(default)]
    expected_after_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskTxCasCommitMarker {
    pub cas_dir: String,
    pub target_generation: u64,
    pub tx_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskTxManifest {
    version: u32,
    #[serde(default)]
    tx_id: String,
    entries: Vec<DiskTxManifestEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cas_commit: Option<DiskTxCasCommitMarker>,
}

/// Atomically clear the durable commit-authority marker (`pending.json`) FIRST.
/// Once `pending.json` is unlinked, the disk batch IS committed in-process:
/// - Calls `fsync_dir_checked(tx_dir)` unconditionally (P1.3: never bypassing via `.is_dir()`!).
/// - If `fsync_dir_checked(tx_dir)` succeeds, cleans up `pending-priors/` and fsyncs `tx_dir` again.
/// - If `fsync_dir_checked(tx_dir)` fails, RETAINS `pending-priors/` (fencing subsequent CAS
///   writers until recovery confirms durability — P1.10) and returns `Ok(Some(warning))`!
fn finalize_disk_tx_commit(tx_dir: &Path) -> Result<Option<String>, String> {
    let pending = tx_dir.join("pending.json");
    match std::fs::symlink_metadata(&pending) {
        Ok(m) if m.is_file() => {
            std::fs::remove_file(&pending)
                .map_err(|e| format!("remove disk-tx pending.json {}: {e}", pending.display()))?;
        }
        Ok(_) => {
            return Err(format!(
                "unexpected non-regular file at disk-tx pending.json {}",
                pending.display()
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "stat disk-tx pending.json {}: {e}",
                pending.display()
            ));
        }
    }
    // P1.3: Always execute the mandatory `tx_dir` fsync unconditionally (never skipping on
    // metadata errors via `if tx_dir.is_dir()`!).
    let dir_sync_res = maybe_inject_test_journal_dir_sync_fault()
        .and_then(|_| fsync_dir_checked(tx_dir));
    if let Err(err) = dir_sync_res {
        return Ok(Some(format!(
            "Disk batch committed, but fsync of {} failed (recovery priors retained): {err}",
            tx_dir.display()
        )));
    }
    let priors_dir = tx_dir.join("pending-priors");
    match std::fs::symlink_metadata(&priors_dir) {
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&priors_dir);
            let _ = fsync_dir_checked(tx_dir);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {}
    }
    Ok(None)
}

fn cleanup_disk_tx_dir(tx_dir: &Path) -> Result<(), String> {
    let _ = finalize_disk_tx_commit(tx_dir)?;
    Ok(())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Conflict-aware crash recovery for an unfinished `disk-tx/pending.json` (or retained
/// `pending-priors/` after an unconfirmed unlink dir-fsync) left behind by a prior crash:
/// 1. Fail closed on metadata errors (never collapsing errors into `NotFound`).
/// 2. If `pending.json` is absent (`NotFound`) but `pending-priors/` remains, retry
///    `fsync_dir_checked(tx_dir)?`, remove `pending-priors/`, and sync `tx_dir` again.
/// 3. For 2PC CAS commits (`manifest.cas_commit`): check exact durable `tx_id` match AND retry
///    `sync_dir_checked(&cas_dir)?` BEFORE removing `pending.json`.
/// 4. P0.1: Acquire sorted [`PhysicalDestLocks`] across ALL manifest destinations BEFORE reading
///    target file states or running rollback, holding them through parent fsync & journal cleanup!
/// 5. P0.2: Synchronize EVERY manifest destination's parent directory (including `Skip` entries!)
///    BEFORE clearing the journal so retried recovery never discards unconfirmed directory durability.
pub fn recover_pending_disk_tx_if_present(
    tx_dir: &Path,
    allowed_roots: &[PathBuf],
) -> Result<bool, String> {
    let pending_path = tx_dir.join("pending.json");
    match std::fs::symlink_metadata(&pending_path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => {
            return Err(format!(
                "Crash recovery refused: unexpected non-regular file at {}.",
                pending_path.display()
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let priors_dir = tx_dir.join("pending-priors");
            match std::fs::symlink_metadata(&priors_dir) {
                Err(pe) if pe.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Ok(_) => {
                    maybe_inject_test_journal_dir_sync_fault()?;
                    fsync_dir_checked(tx_dir)?;
                    std::fs::remove_dir_all(&priors_dir).map_err(|re| {
                        format!("remove retained disk-tx priors {}: {re}", priors_dir.display())
                    })?;
                    let _ = fsync_dir_checked(tx_dir);
                    return Ok(true);
                }
                Err(pe) => {
                    return Err(format!(
                        "Crash recovery refused: cannot inspect disk-tx priors {}: {pe}",
                        priors_dir.display()
                    ));
                }
            }
        }
        Err(e) => {
            return Err(format!(
                "Crash recovery refused: cannot inspect {}: {e}",
                pending_path.display()
            ));
        }
    }
    let raw = std::fs::read(&pending_path)
        .map_err(|e| format!("read pending disk-tx {}: {e}", pending_path.display()))?;
    let manifest: DiskTxManifest = serde_json::from_slice(&raw)
        .map_err(|e| format!("parse pending disk-tx {}: {e}", pending_path.display()))?;
    // P1-6: Support both legacy M24 version-2 manifests (no `dest-*.owner.json` records) and
    // current version-3 manifests (strict `tx_id` + `dest-*.owner.json` ownership records).
    if manifest.version != 2 && manifest.version != 3 {
        return Err(format!(
            "Unsupported disk-tx manifest version {} in {} (expected 2 or 3).",
            manifest.version,
            pending_path.display()
        ));
    }
    let require_dest_owner_record = manifest.version >= 3;
    // M27 (`P1-2`): Version >= 3 manifests MUST carry a non-empty `tx_id` agreeing with any
    // `cas_commit.tx_id`; never silently downgrade to unowned v2 behavior on missing `tx_id`!
    let effective_tx_id = if !manifest.tx_id.is_empty() {
        manifest.tx_id.clone()
    } else {
        manifest
            .cas_commit
            .as_ref()
            .map(|m| m.tx_id.clone())
            .unwrap_or_default()
    };
    if require_dest_owner_record {
        if effective_tx_id.trim().is_empty() {
            return Err(format!(
                "Crash recovery refused in {}: version {} manifest has empty `txId`.",
                tx_dir.display(),
                manifest.version
            ));
        }
        if let Some(ref marker) = manifest.cas_commit {
            if !manifest.tx_id.is_empty() && marker.tx_id != manifest.tx_id {
                return Err(format!(
                    "Crash recovery refused in {}: manifest txId `{}` disagrees with casCommit txId `{}`.",
                    tx_dir.display(),
                    manifest.tx_id,
                    marker.tx_id
                ));
            }
        }
    }
    // P0-2 + M27 (`P1-3`): Validate every manifest destination is strictly absolute, NOT a leaf
    // symlink (using the exact same `validate_mutation_dest_not_symlink` validator as publication),
    // unique, and confined to `allowed_roots` BEFORE acquiring locks or touching the filesystem!
    let mut conflicts: Vec<String> = Vec::new();
    let mut seen_indices: BTreeSet<usize> = BTreeSet::new();
    let mut seen_dsts: BTreeSet<PathBuf> = BTreeSet::new();
    let mut validated_dsts: BTreeMap<usize, PathBuf> = BTreeMap::new();
    let canon_allowed_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .map(|r| canonical_or_absolute(r))
        .collect();
    for entry in &manifest.entries {
        if !seen_indices.insert(entry.idx) {
            conflicts.push(format!("duplicate manifest entry idx `{}`", entry.idx));
            continue;
        }
        let raw_dst = Path::new(&entry.dst);
        if !raw_dst.is_absolute() {
            conflicts.push(format!(
                "refusing relative recovery destination `{}` in manifest",
                entry.dst
            ));
            continue;
        }
        let canon_dst = match validate_mutation_dest_not_symlink(raw_dst) {
            Ok(p) => p,
            Err(err) => {
                conflicts.push(err);
                continue;
            }
        };
        if !canon_allowed_roots.is_empty()
            && !canon_allowed_roots.iter().any(|root| canon_dst.starts_with(root))
        {
            conflicts.push(format!(
                "recovery destination `{}` is outside authorized workspace roots",
                canon_dst.display()
            ));
            continue;
        }
        if !seen_dsts.insert(canon_dst.clone()) {
            conflicts.push(format!(
                "duplicate canonical recovery destination `{}`",
                canon_dst.display()
            ));
            continue;
        }
        validated_dsts.insert(entry.idx, canon_dst);
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "Crash recovery conflict in {} (refusing to use malformed or out-of-root manifest): {}",
            tx_dir.display(),
            conflicts.join("; ")
        ));
    }
    let _dest_locks = acquire_physical_dest_locks(&seen_dsts)?;

    if let Some(ref marker) = manifest.cas_commit {
        let cas_dir = PathBuf::from(&marker.cas_dir);
        // M28 (`P0-11`): Require canonical absolute `cas_dir` matching this journal's owning
        // persistence directory so cwd changes or mismatched markers can never cause a committed
        // transaction to be misclassified as missing and rolled back!
        if !cas_dir.is_absolute() {
            return Err(format!(
                "Crash recovery refused in {}: embedded CAS commit marker path `{}` is not absolute.",
                tx_dir.display(),
                cas_dir.display()
            ));
        }
        let expected_owner_dir = tx_dir.parent().ok_or_else(|| {
            format!(
                "Crash recovery refused in {}: journal directory has no owning persistence parent.",
                tx_dir.display()
            )
        })?;
        let canon_marker_dir = canonical_or_absolute(&cas_dir);
        let canon_owner_dir = canonical_or_absolute(expected_owner_dir);
        if canon_marker_dir != canon_owner_dir {
            return Err(format!(
                "Crash recovery refused in {}: CAS commit marker `{}` does not match owning persistence directory `{}`.",
                tx_dir.display(),
                canon_marker_dir.display(),
                canon_owner_dir.display()
            ));
        }
        let commit_info =
            read_head_commit_info_strict_for_recovery(&canon_marker_dir)?;
        if let Some((cas_gen, head_tx_id, committed_tx_ids)) = commit_info {
            let tx_recorded = !marker.tx_id.is_empty()
                && (head_tx_id.as_deref() == Some(marker.tx_id.as_str())
                    || committed_tx_ids.iter().any(|id| id == &marker.tx_id));
            if cas_gen >= marker.target_generation && tx_recorded {
                sync_cas_dir_with_fault(&canon_marker_dir)?;
                if let Some(warn) = finalize_disk_tx_commit(tx_dir)? {
                    return Err(format!(
                        "Crash recovery finalized CAS head sync, but disk-tx journal directory fsync failed: {warn}"
                    ));
                }
                clear_dest_active_owners(&seen_dsts, &effective_tx_id);
                return Ok(true);
            }
        }
    }

    enum RecoveryAction {
        Skip,
        RollbackToMissing,
        RollbackToFile(Vec<u8>),
    }
    let mut plan: Vec<(&DiskTxManifestEntry, RecoveryAction)> =
        Vec::with_capacity(manifest.entries.len());
    for entry in &manifest.entries {
        let dst = PathBuf::from(&entry.dst);
        match entry.op_kind.as_str() {
            "write" => match entry.expected_after_sha256.as_deref() {
                Some(sha) if is_valid_sha256_hex(sha) => {}
                _ => {
                    conflicts.push(format!(
                        "{}: write entry has missing or malformed expectedAfterSha256 in manifest",
                        dst.display()
                    ));
                    continue;
                }
            },
            "remove" => {
                if entry.expected_after_sha256.is_some() {
                    conflicts.push(format!(
                        "{}: remove entry unexpectedly specifies expectedAfterSha256",
                        dst.display()
                    ));
                    continue;
                }
            }
            other => {
                conflicts.push(format!("{}: invalid opKind `{other}`", dst.display()));
                continue;
            }
        }
        let verified_prior: Option<Vec<u8>> = match entry.prior_kind.as_str() {
            "missing" => {
                if entry.prior_file.is_some() || entry.prior_sha256.is_some() {
                    conflicts.push(format!(
                        "{}: missing priorKind unexpectedly specifies priorFile/priorSha256",
                        dst.display()
                    ));
                    continue;
                }
                None
            }
            "file" => {
                let Some(ref rel_prior) = entry.prior_file else {
                    conflicts.push(format!("{}: missing priorFile in manifest", dst.display()));
                    continue;
                };
                let Some(ref expected_prior_sha) = entry.prior_sha256 else {
                    conflicts.push(format!("{}: missing priorSha256 in manifest", dst.display()));
                    continue;
                };
                if !is_valid_sha256_hex(expected_prior_sha) {
                    conflicts.push(format!(
                        "{}: malformed priorSha256 in manifest",
                        dst.display()
                    ));
                    continue;
                }
                let prior_path = tx_dir.join("pending-priors").join(rel_prior);
                match std::fs::read(&prior_path) {
                    Ok(orig_bytes) => {
                        let actual_prior_sha = sha256_hex(&orig_bytes);
                        if actual_prior_sha != *expected_prior_sha {
                            conflicts.push(format!(
                                "Corrupt recovery prior {} for {} (expected {}, found {})",
                                prior_path.display(),
                                dst.display(),
                                expected_prior_sha.chars().take(12).collect::<String>(),
                                actual_prior_sha.chars().take(12).collect::<String>()
                            ));
                            continue;
                        }
                        Some(orig_bytes)
                    }
                    Err(e) => {
                        conflicts.push(format!(
                            "Missing or unreadable recovery prior {} for {}: {e}",
                            prior_path.display(),
                            dst.display()
                        ));
                        continue;
                    }
                }
            }
            other => {
                conflicts.push(format!("{}: unknown priorKind `{other}`", dst.display()));
                continue;
            }
        };

        let canon_dst = validated_dsts
            .get(&entry.idx)
            .cloned()
            .unwrap_or_else(|| dst.clone());
        // M27 (`P1-3`): Use `symlink_metadata` (never following `metadata`) so recovery NEVER
        // validates a symlink target and then overwrites the symlink entry itself!
        let actual_sha = match std::fs::symlink_metadata(&canon_dst) {
            Ok(meta) if meta.file_type().is_symlink() => {
                conflicts.push(format!(
                    "{}: leaf symlink now exists at recovery target",
                    canon_dst.display()
                ));
                continue;
            }
            Ok(meta) if meta.is_file() => {
                let bytes = std::fs::read(&canon_dst)
                    .map_err(|e| format!("read recovery target {}: {e}", canon_dst.display()))?;
                Some(sha256_hex(&bytes))
            }
            Ok(_) => {
                conflicts.push(format!(
                    "{}: non-regular file now exists at target",
                    canon_dst.display()
                ));
                continue;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("stat recovery target {}: {e}", canon_dst.display())),
        };
        let matches_prior = match entry.prior_kind.as_str() {
            "missing" => actual_sha.is_none(),
            "file" => actual_sha.as_deref() == entry.prior_sha256.as_deref(),
            _ => false,
        };
        if matches_prior {
            plan.push((entry, RecoveryAction::Skip));
            continue;
        }
        let matches_after = match entry.op_kind.as_str() {
            "remove" => actual_sha.is_none(),
            "write" => actual_sha == entry.expected_after_sha256,
            _ => false,
        };
        if matches_after {
            // P0-1 + P1-6 + M27 (`P1-2`): For version >= 3 manifests, strictly require matching
            // durable cross-anchor ownership (`dest-*.owner.json`) agreeing on `tx_id`, `tx_dir`,
            // and `canon_dst` before rolling back matching bytes!
            let canon_tx_dir_str = canonical_or_absolute(tx_dir)
                .to_string_lossy()
                .to_string();
            let canon_dst_str = canon_dst.to_string_lossy().to_string();
            match read_dest_active_owner(&canon_dst)? {
                Some(owner)
                    if !effective_tx_id.is_empty()
                        && owner.tx_id == effective_tx_id
                        && canonical_or_absolute(Path::new(&owner.tx_dir))
                            .to_string_lossy()
                            == canon_tx_dir_str
                        && owner.canon_dst == canon_dst_str => {}
                Some(owner) => {
                    conflicts.push(format!(
                        "{}: destination is owned by a different transaction/anchor `{}` at `{}` (expected `{}` at `{}`)",
                        canon_dst.display(),
                        owner.tx_id,
                        owner.tx_dir,
                        effective_tx_id,
                        canon_tx_dir_str
                    ));
                    continue;
                }
                None if require_dest_owner_record => {
                    conflicts.push(format!(
                        "{}: missing durable destination ownership record for transaction `{}` (refusing to roll back unowned bytes)",
                        canon_dst.display(),
                        effective_tx_id
                    ));
                    continue;
                }
                None => {}
            }
            match verified_prior {
                None => plan.push((entry, RecoveryAction::RollbackToMissing)),
                Some(orig_bytes) => plan.push((entry, RecoveryAction::RollbackToFile(orig_bytes))),
            }
        } else {
            conflicts.push(format!(
                "{} changed on disk after interrupted batch (found {}, neither prior nor expected batch output)",
                dst.display(),
                actual_sha
                    .as_deref()
                    .map(|s| s.chars().take(12).collect::<String>())
                    .unwrap_or_else(|| "missing".to_string())
            ));
        }
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "Crash recovery conflict in {} (refusing to overwrite post-crash disk changes or use corrupt priors): {}",
            tx_dir.display(),
            conflicts.join("; ")
        ));
    }

    let pid = std::process::id();
    let nonce = next_unique_tx_nonce();
    // P0.2: Collect EVERY manifest entry's parent directory (including `Skip` entries!) so a
    // retried recovery after an earlier post-rename parent-fsync failure STILL confirms every
    // destination parent directory's durability BEFORE clearing `pending.json`!
    let mut touched_parents: BTreeSet<PathBuf> = BTreeSet::new();
    let mut errors: Vec<String> = Vec::new();
    for (entry, action) in plan.into_iter().rev() {
        let dst = PathBuf::from(&entry.dst);
        if let Some(parent) = dst.parent() {
            touched_parents.insert(parent.to_path_buf());
        }
        match action {
            RecoveryAction::Skip => continue,
            RecoveryAction::RollbackToMissing => {
                if let Err(e) = remove_file_not_found_ok(&dst) {
                    errors.push(e);
                }
            }
            RecoveryAction::RollbackToFile(orig_bytes) => {
                if let Some(parent) = dst.parent() {
                    if let Err(e) = create_dir_all_durable(parent) {
                        errors.push(format!("create_dir_all_durable {}: {e}", parent.display()));
                        continue;
                    }
                }
                let fname = dst.file_name().and_then(OsStr::to_str).unwrap_or("file");
                let rb_tmp = dst
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(".{fname}.dotwork-recover-{pid}-{nonce}-{}.tmp", entry.idx));
                if let Err(e) =
                    write_file_synced_with_mode(&rb_tmp, &orig_bytes, entry.prior_mode)
                {
                    let _ = std::fs::remove_file(&rb_tmp);
                    errors.push(format!("write recovery temp {}: {e}", rb_tmp.display()));
                    continue;
                }
                if let Err(e) = std::fs::rename(&rb_tmp, &dst) {
                    let _ = std::fs::remove_file(&rb_tmp);
                    errors.push(format!(
                        "rename recovery {} -> {}: {e}",
                        rb_tmp.display(),
                        dst.display()
                    ));
                }
            }
        }
    }
    if let Err(e) = maybe_inject_test_recovery_parent_sync_fault() {
        errors.push(e);
    }
    for parent in &touched_parents {
        if let Err(e) = fsync_parent_dir_fail_closed(parent) {
            errors.push(e);
        }
    }
    if !errors.is_empty() {
        return Err(format!(
            "Incomplete crash recovery for {}: {}",
            tx_dir.display(),
            errors.join("; ")
        ));
    }
    if let Some(warn) = finalize_disk_tx_commit(tx_dir)? {
        return Err(format!(
            "Crash recovery rolled back disk, but disk-tx journal directory fsync failed: {warn}"
        ));
    }
    clear_dest_active_owners(&seen_dsts, &effective_tx_id);
    Ok(true)
}

// Fault-injection hooks live in `dotwork_workspace_store::faults` (re-exported at top of module).

enum DiskBatchPriorState {
    Missing,
    File(Vec<u8>),
}

struct AppliedOpRecord {
    dst: PathBuf,
    prior: DiskBatchPriorState,
    prior_mode: Option<u32>,
    op_kind: &'static str,
    expected_after_sha256: Option<String>,
}

/// Live 2PC disk-batch commit handle returned by [`apply_disk_batch_atomic_two_phase`]:
/// holds canonical physical destination locks (`_dest_locks`) across BOTH disk staging and
/// CAS head installation while `tx_dir/pending.json` remains on disk until either:
/// - [`PreparedDiskTxCommit::finalize_after_cas_commit`] (IRREVERSIBLE — NEVER rolls back!), OR
/// - [`PreparedDiskTxCommit::rollback`] (pre-CAS failure: conflict-aware restores before-images).
pub struct PreparedDiskTxCommit {
    tx_dir: Option<PathBuf>,
    tx_id: String,
    owned_dsts: BTreeSet<PathBuf>,
    records: Vec<AppliedOpRecord>,
    touched_parents: BTreeSet<PathBuf>,
    applied_count: usize,
    pid: u32,
    nonce: u128,
    _dest_locks: PhysicalDestLocks,
}

impl PreparedDiskTxCommit {
    /// P0-2: Return the exact before-images captured UNDER `PhysicalDestLocks` during Phase 1,
    /// keyed by validated canonical destination path (`None` = file did not exist prior to batch).
    pub fn verified_priors(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut out = BTreeMap::new();
        for rec in &self.records {
            let bytes = match &rec.prior {
                DiskBatchPriorState::File(b) => Some(b.clone()),
                DiskBatchPriorState::Missing => None,
            };
            out.insert(rec.dst.clone(), bytes);
        }
        out
    }

    /// Finalize a standalone disk-only batch (no paired CAS commit): if unlinking `pending.json`
    /// fails while `pending.json` is still on disk, performs conflict-aware rollback.
    pub fn finalize_disk_only(self) -> Result<Option<String>, String> {
        let Some(ref dir) = self.tx_dir else {
            return Ok(None);
        };
        match finalize_disk_tx_commit(dir) {
            Ok(warn) => {
                if warn.is_none() {
                    clear_dest_active_owners(&self.owned_dsts, &self.tx_id);
                }
                Ok(warn)
            }
            Err(err) => self.rollback(err),
        }
    }

    /// Irreversible post-CAS finalizer! Once CAS `head.json` has been installed, cleanup MUST
    /// NEVER roll back already-committed disk files.
    pub fn finalize_after_cas_commit(self, cas_dir_synced: bool) -> Option<String> {
        let Some(ref dir) = self.tx_dir else {
            return None;
        };
        if !cas_dir_synced {
            return Some(format!(
                "CAS head directory fsync unconfirmed; retained disk-tx journal at {} until recovery confirms durability.",
                dir.display()
            ));
        }
        if let Err(err) = maybe_inject_test_pending_unlink_fault() {
            return Some(format!(
                "Disk + CAS committed, but clearing disk-tx pending.json failed (disk NOT rolled back; recovery will finalize): {err}"
            ));
        }
        match finalize_disk_tx_commit(dir) {
            Ok(warn) => {
                if warn.is_none() {
                    clear_dest_active_owners(&self.owned_dsts, &self.tx_id);
                }
                warn
            }
            Err(err) => Some(format!(
                "Disk + CAS committed, but clearing disk-tx pending.json failed (disk NOT rolled back; recovery will finalize): {err}"
            )),
        }
    }

    pub fn rollback(self, err: String) -> Result<Option<String>, String> {
        rollback_applied_disk_batch(
            &self.records,
            &self.touched_parents,
            self.tx_dir.as_deref(),
            &self.tx_id,
            &self.owned_dsts,
            self.applied_count,
            self.pid,
            self.nonce,
            err,
        )
    }
}

fn make_disk_batch_tmp(dst: &Path, pid: u32, nonce: u128, idx: usize) -> Result<PathBuf, String> {
    let parent = dst
        .parent()
        .ok_or_else(|| format!("invalid target path without parent: {}", dst.display()))?;
    let fname = dst
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("invalid target filename: {}", dst.display()))?;
    Ok(parent.join(format!(".{fname}.dotwork-tmp-{pid}-{nonce}-{idx}")))
}

/// Conflict-aware runtime rollback: inspects EVERY applied destination BEFORE restoring any file.
/// If an external editor modified an already-applied destination after rename, aborts rollback,
/// retains `pending.json`, and preserves the external editor's file!
fn rollback_applied_disk_batch(
    records: &[AppliedOpRecord],
    touched_parents: &BTreeSet<PathBuf>,
    tx_dir: Option<&Path>,
    tx_id: &str,
    owned_dsts: &BTreeSet<PathBuf>,
    applied_count: usize,
    pid: u32,
    nonce: u128,
    err: String,
) -> Result<Option<String>, String> {
    let mut conflicts: Vec<String> = Vec::new();
    let mut safe_indices: Vec<usize> = Vec::with_capacity(applied_count);
    for ridx in (0..applied_count).rev() {
        let rec = &records[ridx];
        let cur_state = match std::fs::metadata(&rec.dst) {
            Ok(meta) if meta.is_file() => match std::fs::read(&rec.dst) {
                Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
                Err(e) => Err(format!("read {} during rollback check: {e}", rec.dst.display())),
            },
            Ok(_) => Err(format!(
                "{} is no longer a regular file during rollback check",
                rec.dst.display()
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("stat {} during rollback check: {e}", rec.dst.display())),
        };
        let cur_sha = match cur_state {
            Ok(s) => s,
            Err(e) => {
                conflicts.push(e);
                continue;
            }
        };
        let prior_sha = match &rec.prior {
            DiskBatchPriorState::Missing => None,
            DiskBatchPriorState::File(orig) => Some(sha256_hex(orig)),
        };
        if cur_sha == prior_sha {
            continue;
        }
        let matches_after = match rec.op_kind {
            "write" => cur_sha.is_some() && cur_sha == rec.expected_after_sha256,
            "remove" => cur_sha.is_none(),
            _ => false,
        };
        if matches_after {
            safe_indices.push(ridx);
        } else {
            conflicts.push(format!(
                "{} was modified externally after publication started (preserving external edit)",
                rec.dst.display()
            ));
        }
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "{err} (runtime rollback aborted due to conflict: {}; recovery journal retained)",
            conflicts.join("; ")
        ));
    }

    let mut rollback_errors: Vec<String> = Vec::new();
    for ridx in safe_indices {
        let rec = &records[ridx];
        match &rec.prior {
            DiskBatchPriorState::Missing => {
                if let Err(e) = remove_file_not_found_ok(&rec.dst) {
                    rollback_errors.push(e);
                }
            }
            DiskBatchPriorState::File(orig_bytes) => {
                match make_disk_batch_tmp(&rec.dst, pid, nonce, 100_000 + ridx) {
                    Ok(rb_tmp) => {
                        if let Err(e) =
                            write_file_synced_with_mode(&rb_tmp, orig_bytes, rec.prior_mode)
                        {
                            let _ = std::fs::remove_file(&rb_tmp);
                            rollback_errors
                                .push(format!("write rollback temp {}: {e}", rb_tmp.display()));
                        } else if let Err(e) = std::fs::rename(&rb_tmp, &rec.dst) {
                            let _ = std::fs::remove_file(&rb_tmp);
                            rollback_errors.push(format!(
                                "rename rollback {} -> {}: {e}",
                                rb_tmp.display(),
                                rec.dst.display()
                            ));
                        }
                    }
                    Err(e) => rollback_errors.push(e),
                }
            }
        }
    }
    for parent in touched_parents {
        if let Err(e) = fsync_parent_dir_fail_closed(parent) {
            rollback_errors.push(e);
        }
    }
    if rollback_errors.is_empty() {
        // P1-8: Preserve durable destination ownership until journal cleanup has been durably
        // confirmed (unlink `pending.json` + fsync `tx_dir` + remove `pending-priors`).
        if let Some(dir) = tx_dir {
            match finalize_disk_tx_commit(dir) {
                Ok(None) => {
                    clear_dest_active_owners(owned_dsts, tx_id);
                    return Err(err);
                }
                Ok(Some(warn)) => {
                    return Err(format!(
                        "{err} (rollback restored disk priors, but journal cleanup durability unconfirmed; ownership retained: {warn})"
                    ));
                }
                Err(clean_err) => {
                    return Err(format!(
                        "{err} (rollback restored disk priors, but journal cleanup failed; ownership retained: {clean_err})"
                    ));
                }
            }
        }
        clear_dest_active_owners(owned_dsts, tx_id);
        return Err(err);
    }
    Err(format!(
        "{err} (rollback also encountered errors: {}; recovery journal retained)",
        rollback_errors.join("; ")
    ))
}

/// Apply a multi-file disk batch through Phase 1 (sorted physical destination locking, complete
/// prior fingerprint verification, before-image + CAS 2PC journal, immediate re-verification,
/// permission-preserving rename/remove, and fail-closed parent fsync).
pub fn apply_disk_batch_atomic_two_phase(
    ops: &[DiskBatchOp],
    tx_journal: Option<(&Path, &PersistDirGuard)>,
    expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
    cas_commit: Option<DiskTxCasCommitMarker>,
) -> Result<PreparedDiskTxCommit, String> {
    if let Some((dir, lock)) = tx_journal {
        lock.assert_matches_tx_dir(dir)?;
    }
    let tx_dir = tx_journal.map(|(d, _)| d);
    let pid = std::process::id();
    let nonce = next_unique_tx_nonce();
    if ops.is_empty() {
        return Ok(PreparedDiskTxCommit {
            tx_dir: None,
            tx_id: String::new(),
            owned_dsts: BTreeSet::new(),
            records: Vec::new(),
            touched_parents: BTreeSet::new(),
            applied_count: 0,
            pid,
            nonce,
            _dest_locks: PhysicalDestLocks::empty(),
        });
    }
    // P0-1: Validate every destination ONCE (rejecting leaf symlinks via `symlink_metadata` and
    // normalizing canonical parent + leaf name) so locking, ownership markers, prior reads,
    // `pending.json`, `rename(2)`, rollback, and recovery all address the EXACT same object!
    let mut resolved_dsts: Vec<PathBuf> = Vec::with_capacity(ops.len());
    let mut seen_dsts: BTreeSet<PathBuf> = BTreeSet::new();
    for op in ops {
        let raw_dst = match op {
            DiskBatchOp::Write { dst, .. } | DiskBatchOp::Remove { dst } => dst,
        };
        let validated = validate_mutation_dest_not_symlink(raw_dst)?;
        if !seen_dsts.insert(validated.clone()) {
            return Err(format!(
                "Refusing disk batch with duplicate physical destination `{}`.",
                validated.display()
            ));
        }
        resolved_dsts.push(validated);
    }
    let dest_locks = acquire_physical_dest_locks(&seen_dsts)?;
    // P0-1 + P1-3: Check durable cross-anchor active-tx ownership UNDER `PhysicalDestLocks`!
    for canon in &seen_dsts {
        check_no_unresolved_dest_owner_locked(canon)?;
    }
    let batch_tx_id = cas_commit
        .as_ref()
        .map(|m| m.tx_id.clone())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| format!("disk-{pid}-{nonce}"));
    if let Some(dir) = tx_dir {
        let pending_p = dir.join("pending.json");
        match std::fs::symlink_metadata(&pending_p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(format!(
                    "Pending disk-transaction recovery journal exists at {}; reopen or recover the workspace before publishing a new batch.",
                    dir.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "Cannot inspect disk-transaction journal at {}: {e}",
                    pending_p.display()
                ));
            }
        }
        let priors_p = dir.join("pending-priors");
        match std::fs::symlink_metadata(&priors_p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(format!(
                    "Unconfirmed disk-transaction cleanup (pending-priors retained) exists at {}; recover the workspace before publishing a new batch.",
                    dir.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "Cannot inspect disk-transaction priors at {}: {e}",
                    priors_p.display()
                ));
            }
        }
    }
    let cleanup_tmps = |tmps: &[Option<PathBuf>]| {
        for t in tmps.iter().flatten() {
            let _ = std::fs::remove_file(t);
        }
    };

    let mut records: Vec<AppliedOpRecord> = Vec::with_capacity(ops.len());
    let mut prior_fps: Vec<String> = Vec::with_capacity(ops.len());
    let mut staged_tmps: Vec<Option<PathBuf>> = Vec::with_capacity(ops.len());
    let mut touched_parents: BTreeSet<PathBuf> = BTreeSet::new();

    for (idx, op) in ops.iter().enumerate() {
        let raw_dst = match op {
            DiskBatchOp::Write { dst, .. } | DiskBatchOp::Remove { dst } => dst,
        };
        let dst = &resolved_dsts[idx];
        if let Some(parent) = dst.parent() {
            touched_parents.insert(parent.to_path_buf());
        }
        // P0-1: Re-check `symlink_metadata` UNDER `PhysicalDestLocks`!
        let (prior, prior_mode) = match std::fs::symlink_metadata(dst) {
            Ok(meta) if meta.file_type().is_symlink() => {
                cleanup_tmps(&staged_tmps);
                return Err(format!(
                    "Refusing to mutate symlink destination `{}`.",
                    dst.display()
                ));
            }
            Ok(meta) if meta.is_file() => match std::fs::read(dst) {
                Ok(bytes) => {
                    #[cfg(unix)]
                    let mode = {
                        use std::os::unix::fs::PermissionsExt;
                        Some(meta.permissions().mode())
                    };
                    #[cfg(not(unix))]
                    let mode = None;
                    (DiskBatchPriorState::File(bytes), mode)
                }
                Err(e) => {
                    cleanup_tmps(&staged_tmps);
                    return Err(format!("read prior {}: {e}", dst.display()));
                }
            },
            Ok(_) => {
                cleanup_tmps(&staged_tmps);
                return Err(format!("target path is not a regular file: {}", dst.display()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (DiskBatchPriorState::Missing, None)
            }
            Err(e) => {
                cleanup_tmps(&staged_tmps);
                return Err(format!("stat prior {}: {e}", dst.display()));
            }
        };
        let actual_fp = match &prior {
            DiskBatchPriorState::File(bytes) => sha256_hex(bytes),
            DiskBatchPriorState::Missing => "__MISSING__".to_string(),
        };
        if let Some(exp_map) = expected_prior_fps {
            let expected_fp = exp_map
                .get(dst)
                .or_else(|| exp_map.get(raw_dst))
                .or_else(|| exp_map.get(&canonical_or_absolute(raw_dst)));
            let Some(expected_fp) = expected_fp else {
                cleanup_tmps(&staged_tmps);
                return Err(format!(
                    "Optimistic concurrency error: missing expected prior disk fingerprint for `{}`.",
                    dst.display()
                ));
            };
            if actual_fp != *expected_fp {
                cleanup_tmps(&staged_tmps);
                return Err(format!(
                    "Optimistic concurrency conflict: `{}` changed on disk before publication (expected {}, found {}).",
                    dst.display(),
                    expected_fp.chars().take(12).collect::<String>(),
                    actual_fp.chars().take(12).collect::<String>()
                ));
            }
        }
        let (op_kind, expected_after_sha256) = match op {
            DiskBatchOp::Write { bytes, .. } => ("write", Some(sha256_hex(bytes))),
            DiskBatchOp::Remove { .. } => ("remove", None),
        };
        records.push(AppliedOpRecord {
            dst: dst.clone(),
            prior,
            prior_mode,
            op_kind,
            expected_after_sha256,
        });
        prior_fps.push(actual_fp);

        match op {
            DiskBatchOp::Write { bytes, .. } => {
                if let Some(parent) = dst.parent() {
                    if let Err(e) = create_dir_all_durable(parent) {
                        cleanup_tmps(&staged_tmps);
                        return Err(format!("create_dir_all_durable {}: {e}", parent.display()));
                    }
                }
                let tmp = match make_disk_batch_tmp(dst, pid, nonce, idx) {
                    Ok(t) => t,
                    Err(e) => {
                        cleanup_tmps(&staged_tmps);
                        return Err(e);
                    }
                };
                if let Err(e) = write_file_synced_with_mode(&tmp, bytes, prior_mode) {
                    let _ = std::fs::remove_file(&tmp);
                    cleanup_tmps(&staged_tmps);
                    return Err(format!("write temp file {}: {e}", tmp.display()));
                }
                staged_tmps.push(Some(tmp));
            }
            DiskBatchOp::Remove { .. } => {
                staged_tmps.push(None);
            }
        }
    }

    if let Some(dir) = tx_dir {
        let priors_dir = dir.join("pending-priors");
        if let Err(e) = create_dir_all_durable(&priors_dir) {
            cleanup_tmps(&staged_tmps);
            return Err(format!("create disk-tx priors dir {}: {e}", priors_dir.display()));
        }
        let mut entries = Vec::with_capacity(records.len());
        for (idx, rec) in records.iter().enumerate() {
            // P0-2: ALWAYS persist canonical absolute destination paths in `pending.json` so
            // crash recovery is completely independent of process working directory!
            let canon_dst_str = canonical_or_absolute(&rec.dst)
                .to_string_lossy()
                .to_string();
            match &rec.prior {
                DiskBatchPriorState::Missing => entries.push(DiskTxManifestEntry {
                    idx,
                    dst: canon_dst_str,
                    prior_kind: "missing".to_string(),
                    prior_file: None,
                    prior_sha256: None,
                    prior_mode: None,
                    op_kind: rec.op_kind.to_string(),
                    expected_after_sha256: rec.expected_after_sha256.clone(),
                }),
                DiskBatchPriorState::File(orig_bytes) => {
                    let rel_file = format!("op-{idx}.bin");
                    let prior_path = priors_dir.join(&rel_file);
                    if let Err(e) = write_file_synced(&prior_path, orig_bytes) {
                        cleanup_tmps(&staged_tmps);
                        let _ = cleanup_disk_tx_dir(dir);
                        return Err(format!("write disk-tx prior {}: {e}", prior_path.display()));
                    }
                    entries.push(DiskTxManifestEntry {
                        idx,
                        dst: canon_dst_str,
                        prior_kind: "file".to_string(),
                        prior_file: Some(rel_file),
                        prior_sha256: Some(sha256_hex(orig_bytes)),
                        prior_mode: rec.prior_mode,
                        op_kind: rec.op_kind.to_string(),
                        expected_after_sha256: rec.expected_after_sha256.clone(),
                    });
                }
            }
        }
        if let Err(e) = fsync_dir_checked(&priors_dir) {
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(e);
        }
        let manifest = DiskTxManifest {
            version: 3,
            tx_id: batch_tx_id.clone(),
            entries,
            cas_commit,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("serialize disk-tx manifest: {e}"))?;
        let pending_tmp = dir.join(format!(".pending-{pid}-{nonce}.tmp"));
        if let Err(e) = write_file_synced(&pending_tmp, &manifest_bytes) {
            let _ = std::fs::remove_file(&pending_tmp);
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(format!("write disk-tx manifest {}: {e}", pending_tmp.display()));
        }
        let pending_path = dir.join("pending.json");
        if let Err(e) = std::fs::rename(&pending_tmp, &pending_path) {
            let _ = std::fs::remove_file(&pending_tmp);
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(format!("commit disk-tx manifest {}: {e}", pending_path.display()));
        }
        if let Err(e) = fsync_dir_checked(dir) {
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(e);
        }
        // P0-1: Durably register cross-anchor active ownership for every destination BEFORE
        // performing any rename/remove so separately anchored sessions see this journal!
        if let Err(e) = write_dest_active_owners(&seen_dsts, &batch_tx_id, dir, pid, nonce) {
            cleanup_tmps(&staged_tmps);
            clear_dest_active_owners(&seen_dsts, &batch_tx_id);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(e);
        }
    }

    let mut applied_count: usize = 0;
    for (idx, op) in ops.iter().enumerate() {
        let dst = &resolved_dsts[idx];
        if expected_prior_fps.is_some() {
            let current_fp = match std::fs::symlink_metadata(dst) {
                Ok(meta) if meta.file_type().is_symlink() => Err(format!(
                    "Refusing to mutate symlink destination `{}`.",
                    dst.display()
                )),
                Ok(meta) if meta.is_file() => match std::fs::read(dst) {
                    Ok(bytes) => Ok(sha256_hex(&bytes)),
                    Err(e) => Err(format!("re-read prior {}: {e}", dst.display())),
                },
                Ok(_) => Err(format!("target path is not a regular file: {}", dst.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("__MISSING__".to_string()),
                Err(e) => Err(format!("re-stat prior {}: {e}", dst.display())),
            };
            match current_fp {
                Ok(fp) if fp == prior_fps[idx] => {}
                Ok(fp) => {
                    cleanup_tmps(&staged_tmps[idx..]);
                    let err = format!(
                        "Optimistic concurrency conflict: `{}` changed externally during publication (expected {}, found {}).",
                        dst.display(),
                        prior_fps[idx].chars().take(12).collect::<String>(),
                        fp.chars().take(12).collect::<String>()
                    );
                    rollback_applied_disk_batch(
                        &records,
                        &touched_parents,
                        tx_dir,
                        &batch_tx_id,
                        &seen_dsts,
                        applied_count,
                        pid,
                        nonce,
                        err,
                    )?;
                    unreachable!();
                }
                Err(err) => {
                    cleanup_tmps(&staged_tmps[idx..]);
                    rollback_applied_disk_batch(
                        &records,
                        &touched_parents,
                        tx_dir,
                        &batch_tx_id,
                        &seen_dsts,
                        applied_count,
                        pid,
                        nonce,
                        err,
                    )?;
                    unreachable!();
                }
            }
        }
        let injected_err = maybe_inject_pre_op_disk_fault(applied_count);
        if let Some(err) = injected_err {
            cleanup_tmps(&staged_tmps[idx..]);
            rollback_applied_disk_batch(
                &records,
                &touched_parents,
                tx_dir,
                &batch_tx_id,
                &seen_dsts,
                applied_count,
                pid,
                nonce,
                err,
            )?;
            unreachable!();
        }
        let step_res = match op {
            DiskBatchOp::Write { .. } => {
                let tmp = staged_tmps[idx].as_ref().expect("staged temp file");
                std::fs::rename(tmp, dst)
                    .map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), dst.display()))
            }
            DiskBatchOp::Remove { .. } => remove_file_not_found_ok(dst),
        };
        if let Err(err) = step_res {
            cleanup_tmps(&staged_tmps[idx..]);
            rollback_applied_disk_batch(
                &records,
                &touched_parents,
                tx_dir,
                &batch_tx_id,
                &seen_dsts,
                applied_count,
                pid,
                nonce,
                err,
            )?;
            unreachable!();
        }
        applied_count += 1;
        if applied_count == 1 && maybe_inject_crash_after_first_op() {
            cleanup_tmps(&staged_tmps[(idx + 1)..]);
            return Err("Simulated process crash after first disk op (journal retained)".to_string());
        }
    }

    for parent in &touched_parents {
        if let Err(err) = fsync_parent_dir_fail_closed(parent) {
            rollback_applied_disk_batch(
                &records,
                &touched_parents,
                tx_dir,
                &batch_tx_id,
                &seen_dsts,
                applied_count,
                pid,
                nonce,
                err,
            )?;
            unreachable!();
        }
    }
    Ok(PreparedDiskTxCommit {
        tx_dir: tx_dir.map(Path::to_path_buf),
        tx_id: batch_tx_id,
        owned_dsts: seen_dsts,
        records,
        touched_parents,
        applied_count,
        pid,
        nonce,
        _dest_locks: dest_locks,
    })
}

/// Apply a standalone multi-file disk batch with complete prior fingerprint verification,
/// guard-backed durable recovery journal (`P0-2`), and immediate disk-only finalization.
pub fn apply_disk_batch_atomic_with_journal_checked(
    ops: &[DiskBatchOp],
    tx_journal: Option<(&Path, &PersistDirGuard)>,
    expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
) -> Result<Option<String>, String> {
    let guard = apply_disk_batch_atomic_two_phase(ops, tx_journal, expected_prior_fps, None)?;
    guard.finalize_disk_only()
}

//! OS-boundary persistence primitives for Dotwork (Organ 2).
//!
//! Enforced by Wall 15g (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero HTTP, Axum, `dotwork-server`, `paperclip`, or GPU dependencies.

#![forbid(unsafe_code)]

pub mod arena;
pub mod disk_tx;
pub mod error;
pub mod faults;
pub mod fs_durable;
pub mod locks;
pub mod path_guard;
pub mod publish;
pub mod resolver;
pub mod startup;

pub use arena::{prune_orphan_spills, CandidateBlobArena};
pub use disk_tx::{
    apply_disk_batch_atomic_two_phase, apply_disk_batch_atomic_with_journal_checked,
    check_no_unresolved_dest_owner_locked, check_no_unresolved_dest_owner_readonly,
    recover_pending_disk_tx_if_present, DiskBatchOp, DiskTxCasCommitMarker, PreparedDiskTxCommit,
};
pub use error::StoreError;
pub use faults::{
    __test_install_disk_batch_fault, maybe_inject_crash_after_first_op,
    maybe_inject_pre_op_disk_fault, maybe_inject_test_cas_dir_sync_fault,
    maybe_inject_test_cas_pre_rename_fault, maybe_inject_test_journal_dir_sync_fault,
    maybe_inject_test_pending_unlink_after_cas_fault, maybe_inject_test_recovery_parent_sync_fault,
    maybe_trigger_test_dest_lock_barrier, take_disk_op_fault_if_matching, TestDiskBatchFault,
    TestDiskBatchFaultGuard,
};
pub use fs_durable::{
    canonical_or_absolute, create_dir_all_durable, fsync_dir_checked,
    fsync_parent_dir_fail_closed, lock_acquire_timeout, remove_file_not_found_ok, sha256_hex,
    write_file_synced, write_file_synced_exclusive, write_file_synced_with_mode,
};
pub use locks::{
    acquire_persist_lock, acquire_persist_lock_with_timeout, acquire_physical_dest_locks,
    acquire_physical_dest_locks_with_timeout, check_foreign_active_owners,
    clear_dest_active_owners, dest_owner_record_path, ensure_safe_dest_lock_dir,
    read_dest_active_owner, resolve_physical_dest_lock_dir, write_dest_active_owners,
    DestActiveTxOwner, PersistDirGuard, SortedPhysicalDestGuards,
};
pub use path_guard::resolve_safe_host_path;
pub use publish::{
    lock_and_observe, prepare, publish, publish_cas_locked, publish_cas_locked_with_healer,
    BlobHealingProvider, CasObjectHealers, CasPublicationRequest, HostDeleteOp, HostWriteOp,
    JournalWriteOp, LockedObservation, PrepareError, PreparedPublication, PublishOutcome,
    RejectReason, SealedCasPayload, MISSING_DISK_FP,
};
pub use resolver::{PhysicalPathResolver, ReservedStoreRoots};
pub use startup::{OpenResult, RecoveryFailure, StartupDisposition};

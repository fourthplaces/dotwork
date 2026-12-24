//! Pure, zero-I/O workspace state, DAG history, beat-owned provenance, concurrency reconciler,
//! `attest` receipts, and Tinkertank Rust state machines for Dotwork.
//!
//! Enforced by Wall 15f (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero filesystem, socket, SQLite, tokio, or wall-clock I/O.

#![forbid(unsafe_code)]

pub mod commit;
pub mod history;
pub mod machines;
pub mod paths;
pub mod provenance;
pub mod receipts;
pub mod reconciler;

pub use commit::{
    compute_tree_and_meta_sha256, resolve_stale_pc_replace, three_way_merge_project_meta,
    CommitError, CommitIntent, EffectiveTakeIntent, FileMutation, NavigateAction,
    StalePcReplaceOutcome, WorkspaceEffect,
};
pub use history::{
    collect_meta_changed_field_paths, BeatKind, CommitOutcome, DesignMetaState, DocKind, DocOp,
    DocRef, HistoryBeat, HistoryError, HistoryGraph, HistoryOp, MainAbortSnapshot, MemoryBlobStore,
    NavOutcome, PcEntrypoint, ProjectMetaState, RetentionPolicy, TakeAbortSnapshot, TreeSnapshot,
    WorkspaceTx, AUTO_COMPACT_KEEP_UNPROTECTED, AUTO_COMPACT_TRIGGER_BEATS, MAIN_REF,
};
pub use machines::{StagedDraftRules, TakeLifecycleRules};
pub use paths::{
    IncarnationId, PathError, PcIncarnationHistory, PcPathConfig, PcRelPath, WorkspacePath,
    MAX_PC_REV_HISTORY,
};
pub use provenance::{sha256_hex, BeatProvenance, ConflictProvenance, HostDiskState, MetaConflict};
pub use receipts::{
    issue_confirm_metadata_receipt, issue_prepared_keep_receipt, issue_staged_draft_receipt,
    verify_confirm_metadata_receipt, verify_prepared_keep_receipt, verify_staged_draft_receipt,
    ConfirmMetadataBasis, PreparedKeepBasis, ReceiptError, SerializedReceipt, StagedDraftBasis,
};
pub use reconciler::{
    validate_base_rev, Actor, ConcurrencyEntry, ConflictPolicy, ConflictReason, FieldConflict,
    FieldLease, FieldLock, FieldPath, Reconciler, MAX_RETAINED_RECONCILE_ENTRIES,
};

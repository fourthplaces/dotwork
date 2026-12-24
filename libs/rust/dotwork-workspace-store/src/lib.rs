//! Single-owner OS lock, ACID SQLite WAL ledger, crash-recoverable `durable` host-disk publisher,
//! and unified [`WorkspaceCommitKernel`] for Dotwork.
//!
//! Enforced by Wall 15g (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero HTTP / `axum` / `dotwork-server` / GPU dependencies.

#![forbid(unsafe_code)]

pub mod error;
pub mod kernel;
pub mod ledger;
pub mod lock;
pub mod publisher;

pub use error::StoreError;
pub use kernel::{KernelOutcome, PreparedKeepResult, StagedDraftPayload, WorkspaceCommitKernel};
pub use ledger::{LoadedLedgerState, PersistedPreparedKeep, PersistedStagedDraft, SqliteLedger};
pub use lock::ProjectRootLock;
pub use publisher::{
    resolve_safe_host_path, HostDiskPublisher, HostPublishOp, HostPublishReport,
    PublishHostBatchEvent,
};

//! Error types for `dotwork-workspace-store`.

use std::path::PathBuf;

use dotwork_workspace_core::{CommitError, FieldConflict, HistoryError, PathError, ReceiptError};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("project root `{root}` is already owned by another Dotwork daemon (pid={holder_pid:?})")]
    AlreadyLocked {
        root: PathBuf,
        holder_pid: Option<u32>,
    },
    #[error("SQLite ledger error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("durable publisher error: {0}")]
    Durable(#[from] durable::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("history error: {0}")]
    History(#[from] HistoryError),
    #[error("commit error: {0}")]
    Commit(#[from] CommitError),
    #[error("receipt verification failed: {0}")]
    Receipt(#[from] ReceiptError),
    #[error("invalid workspace path: {0}")]
    Path(#[from] PathError),
    #[error("host path `{path}` escapes project root `{root}` or crosses a symlink")]
    PathEscape { path: String, root: PathBuf },
    #[error("concurrency conflict on {} field(s)", conflicts.len())]
    Conflict { conflicts: Vec<FieldConflict> },
    #[error("corrupt persisted workspace state: {0}")]
    CorruptState(String),
    #[error("illegal lifecycle transition: {0}")]
    InvalidTransition(String),
    #[error("not found: {0}")]
    NotFound(String),
}

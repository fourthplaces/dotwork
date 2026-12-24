//! Error types for `dotwork-workspace-store`.

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("project root `{root}` is already owned by another Dotwork daemon (pid={holder_pid:?})")]
    AlreadyLocked {
        root: PathBuf,
        holder_pid: Option<u32>,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("host path `{path}` escapes project root `{root}` or crosses a symlink")]
    PathEscape { path: String, root: PathBuf },
}

//! Error types for `dotwork-workspace-store`.

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("host path `{path}` escapes project root `{root}` or crosses a symlink")]
    PathEscape { path: String, root: PathBuf },
    #[error("host path `{path}` targets reserved store root `{reserved_root}`")]
    ReservedStorePath { path: PathBuf, reserved_root: PathBuf },
    #[error("companion path `{path}` cannot be written as a raw workspace document")]
    ReservedCompanionPath { path: PathBuf },
    #[error("{0}")]
    Lock(String),
    #[error("{0}")]
    Protocol(String),
}

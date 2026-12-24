//! Error types for `dotwork-workspace-store`.

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("host path `{path}` escapes project root `{root}` or crosses a symlink")]
    PathEscape { path: String, root: PathBuf },
}

//! OS-boundary project-root exclusive locking and symlink-free host path containment for Dotwork.
//!
//! Enforced by Wall 15g (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero HTTP, Axum, `dotwork-server`, or GPU dependencies.

#![forbid(unsafe_code)]

pub mod error;
pub mod lock;
pub mod path_guard;

pub use error::StoreError;
pub use lock::ProjectRootLock;
pub use path_guard::resolve_safe_host_path;

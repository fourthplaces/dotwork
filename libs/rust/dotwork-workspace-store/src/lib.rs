//! OS-boundary symlink-free host path containment for Dotwork.
//!
//! Enforced by Wall 15g (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero HTTP, Axum, `dotwork-server`, or GPU dependencies.

#![forbid(unsafe_code)]

pub mod error;
pub mod path_guard;

pub use error::StoreError;
pub use path_guard::resolve_safe_host_path;

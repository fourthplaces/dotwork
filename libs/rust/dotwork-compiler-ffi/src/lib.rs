//! `dotwork-compiler-ffi`: stateless macOS C ABI shell over [`dotwork_compiler::service`].
//!
//! Never linked into iOS apps (`DotworkPlayer` links only `dotwork-player-ffi`).

#![deny(unsafe_code)]

pub use dotwork_compiler::service::*;

#[allow(unsafe_code)]
pub mod cabi;

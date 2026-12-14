//! `dotwork-runtime`: pure, zero-I/O Dotwork domain, schema, evaluator, and safe player core.
//!
//! Compiles cleanly to WASM (`pkg-player`, `legacy-codecs` disabled), Apple (macOS/iOS),
//! Android, and native CLI with zero `std::fs`, `naga`, `zip`, `image`, or `wgpu` dependencies.

#![cfg_attr(not(test), forbid(unsafe_code))]

pub mod brushwork;
pub mod core;
pub mod dwpt;
pub mod eval;
pub mod player;
pub mod schema;

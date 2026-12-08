//! `dotwork-player-ffi`: thin C ABI shell over [`dotwork_runtime::player`].
//!
//! All safe Rust player logic lives in `dotwork-runtime::player`. This crate exposes only the
//! `extern "C"` boundary (`cabi`) for Apple (`DotworkPlayerFFI.xcframework`) and Android JNI.

#![deny(unsafe_code)]

pub use dotwork_runtime::player::*;

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
pub mod cabi;

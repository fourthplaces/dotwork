//! `dotwork-compiler`: CPU-only Dotwork shader compiler, `.dotwork` bundle exporter, and
//! stateless `compile` / `check` / `inspect` service.
//!
//! Strictly `wgpu`-free and `paperclip`-free. Headless GPU rendering lives in the leaf crate
//! `dotwork-headless-render` (used only by `dotwork-cli`).

#![forbid(unsafe_code)]

pub mod code_bundler;
pub mod export;
pub mod service;
pub mod shader;

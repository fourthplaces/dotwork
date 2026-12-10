//! Paperclip (`.pc`) -> Rust GPUI 0.3 (`RenderOnce`) compiler.
//!
//! Pure, zero-I/O, Dotwork-agnostic code generator: compiles Paperclip `TokenFile` (`target any`)
//! and component documents (`target html` / `target gpui`) into idiomatic, stateless GPUI
//! `RenderOnce` structs, typed variant enums, theme token structs (Dark / Light / Compact),
//! and embedded SVG asset tables.

#![forbid(unsafe_code)]

pub mod codegen;
pub mod color;

pub use codegen::{compile_gpui, compile_gpui_with_options, GpuiOptions, GpuiOutput};

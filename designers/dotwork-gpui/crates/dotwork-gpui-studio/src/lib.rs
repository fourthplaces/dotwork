//! Embeddable Dotwork Studio GPUI core crate.
//!
//! Compiles to BOTH native macOS (`dotwork-gpui-desktop`) and Web WASM (`dotwork-gpui-web`)
//! from one codebase:
//! - `.pc`-compiled GPUI `RenderOnce` design system (`pc::*`)
//! - `@fourthplaces/machine` Rust state core (`dotwork_studio_machine`)
//! - Live multi-engine stage (`stage::StageRuntime`, executing real `dotwork_runtime::Player`)

pub mod engines;
pub mod pc;
pub mod stage;
pub mod views;

pub use views::{DotworkStudioView, StudioLaunchOptions};

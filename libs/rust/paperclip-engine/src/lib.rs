//! `paperclip-engine`: 100% target-agnostic Paperclip rendering engine protocol, declarative
//! [`EngineCapabilities`], zero-Rust [`lower_generic_json`] fallback, and
//! [`PaperclipTargetEngine`] registry.
//!
//! Pure Rust (`paperclip` + `serde` + `serde_json` only — zero HTML/CSS, zero Dotwork,
//! zero wgpu, zero DOM). Every concrete target (`paperclip-html`, `dotwork-paperclip`, or
//! custom third-party renderers) plugs into [`EngineRegistry`].

#![forbid(unsafe_code)]

pub mod generic;
pub mod protocol;
pub mod traits;

pub use generic::lower_generic_json;
pub use protocol::{
    ArtifactKey, BindingSource, Box2D, BoxInsets, ClockModel, CompiledMountArtifact,
    ComponentPreviewPolicy, ComputedNodeState, EngineCapabilities, EngineCompileOutput,
    EngineCompositionCapabilities, EngineInteractionCapabilities, EngineModeSpec,
    EngineSurfaceKind, MountInterface, MountParamSpec, MountSizing, MountVariantSpec, NodeRect,
    RenderedNode, VariantPin,
};
pub use traits::{
    default_mount_interface, EngineCompileContext, EngineRegistry, PaperclipTargetEngine,
};

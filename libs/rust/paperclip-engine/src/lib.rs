//! `paperclip-engine`: Universal Paperclip rendering engine protocol, declarative
//! [`EngineCapabilities`], VDOM/CSSOM structural differ ([`diff_html`] → [`HtmlPatch`]),
//! zero-Rust [`lower_generic_json`] fallback, and [`PaperclipTargetEngine`] registry.
//!
//! Pure Rust (`paperclip` + `serde` + `serde_json` only — zero Dotwork, zero wgpu, zero DOM).

#![forbid(unsafe_code)]

pub mod generic;
pub mod html_diff;
pub mod protocol;
pub mod traits;

pub use generic::lower_generic_json;
pub use html_diff::{
    build_html_rendered_tree, collect_non_root_css_rules, diff_html, effective_frames,
    extract_root_tokens, format_css_rule, HtmlPatch,
};
pub use protocol::{
    html_capabilities, Box2D, BoxInsets, ComputedNodeState, EngineCapabilities,
    EngineCompileOutput, NodeRect, RenderedNode,
};
pub use traits::{EngineRegistry, HtmlTargetEngine, PaperclipTargetEngine};

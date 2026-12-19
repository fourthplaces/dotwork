//! `paperclip-html`: First-party `target html` output compiler and VDOM/CSSOM differ for
//! [`paperclip`] + [`paperclip_engine`].
//!
//! HTML/CSS is strictly an output target plugin — never baked into `paperclip` or
//! `paperclip-engine` core.

#![forbid(unsafe_code)]

pub mod css;
pub mod diff;
pub mod dom;
pub mod engine;
pub mod import;
pub mod lens;
pub mod lint;
pub mod live;
pub mod schema;
pub mod style_model;

pub use css::{
    emit_html_matrix_sheet, emit_html_preview, emit_html_preview_with, emit_react_dts,
    emit_react_dts_with_import_ext,
    emit_react_tsx, emit_react_tsx_with, emit_react_tsx_with_options, lower_html_css,
    lower_html_css_with_options, render_fonts_css, render_output_css, validate_emitted_css_vars,
    CompiledFont, CompiledHtmlTimeline, CompiledHtmlTimelineKeyframe, CompiledHtmlTimelineStop,
    CssRule, FrameBounds, HtmlCssOutput, HtmlLowerOptions, HtmlNode, LoweredComponent,
    LoweredScript, MountCodegen, ReactCodegenOptions, ReactComponentCall,
};
pub use diff::{
    build_html_rendered_tree, collect_non_root_css_rules, diff_html, effective_frames,
    extract_root_tokens, format_css_rule, DomParityNode, HtmlPatch, PatchedHtmlState,
};
pub use dom::{dom_direct_setters, emit_dom_js, emit_dom_ts, DomCodegenOptions};
pub use engine::{html_capabilities, HtmlTargetEngine};
pub use import::{
    import_css_tokens_to_pc, import_html_to_pc, ColorRoleHint, ComponentImportEntry,
    ContractBinding, ImportDiagnostic, ImportOptions, ImportResult, ImportTarget, ProposedToken,
    SnappedToken, StyleMixinCatalog, StyleMixinEntry, TokenCatalog, TokenEntry, TokenKind,
};
pub use lens::{
    apply_html_lens_three_way, apply_html_lens_three_way_for_path, apply_html_lens_to_pc,
    compute_lens_base_hash, diff_html_lens_to_ops, diff_html_lens_to_ops_for_path,
    extract_lens_base_hash, project_pc_to_html_lens, project_pc_to_html_lens_for_path,
    LensApplyResult, LensDiffSummary, LensOpsResult, LensProjection, LensThreeWayResult,
};
pub use lint::HtmlLinter;
pub use live::{sanitize_live_css, HtmlLiveTarget};
pub use schema::html_target_schema;
pub use style_model::{HtmlStyleModel, HTML_INHERITABLE_PROPS, HTML_SHORTHAND_MAP};

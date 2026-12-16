//! `dotwork-paperclip`: Dotwork target adapter for [`paperclip`].
//!
//! Registers and lowers Dotwork's two first-party `.pc` targets:
//! - `target dotwork/skin` (`skin.rs`): canonical `dotwork.skin/v1` IR (validated via
//!   `dotwork_core` + `dotwork_schema`) + reverse `skin_to_pc` emitter.
//! - `target dotwork/brushwork` (`book.rs`): canonical `dotwork_brushwork::book::BookDocument`
//!   with normalized cast entities, multi-form variants, 3D spheres/landscapes/flows/arrows,
//!   `Scene extends` inheritance, `omit`, backplates, and `Enter / Change / Exit` transitions.

#![forbid(unsafe_code)]

pub use paperclip;
pub use paperclip::engine as paperclip_engine;
pub use paperclip_html;
pub use paperclip_native;

pub mod agent_context;
pub mod book;
pub mod engine;
pub mod kit;
pub mod lottie;
pub mod portable_gpu;
pub mod scaffold;
pub mod schema;
pub mod skin;
pub mod slice;
pub mod verify;

pub use agent_context::{
    merge_agents_md, merge_claude_settings_hook, merge_mcp_json, render_agents_md_block,
    render_claude_skill_md, render_cursor_rule_mdc, synthesize_agent_briefing,
    synthesize_live_ast_map, AgentBriefing, AgentContextRequest, AgentContextSummary, LiveAstMap,
    LiveComponentEntry, AGENTS_MD_END_MARKER, AGENTS_MD_START_MARKER,
};
pub use book::{
    book_theme_to_pc, book_to_pc, lower_book, lower_book_with_paintings,
    lower_book_with_source_map, LoweredBook,
};
pub use engine::{
    brushwork_capabilities, dotwork_engine_registry, dotwork_mount_codegen,
    dotwork_mount_codegen_for_graph, dotwork_mount_codegen_for_graph_with_schemas,
    skin_capabilities, BrushworkTargetEngine, SkinTargetEngine,
};
pub use kit::{
    detect_workspace_token_file, find_kit_primitive, kit_primitives, plan_kit_install,
    relative_pc_import, KitInstallPlan, KitInstallRequest, KitPrimitiveSpec, KitTarget,
    KitTokenBinding,
};
pub use lottie::{
    bake_lottie_json, parse_svg_path_to_lottie_bezier, BakedLottieAsset, LottieBakeOptions,
    LottieColorSlotSpec, LottiePlaybackSpec,
};
pub use portable_gpu::{
    compile_portable_gpu_pc_bundle, discover_portable_gpu_engine_files, hydrate_book_paintings,
    load_brushwork_paintings,
};
pub use scaffold::{
    app_starters, component_name_from_title, find_app_starter, plan_custom_engine_scaffold,
    sanitize_slug, scaffold_app_files, title_from_slug, AppStarterInfo, AppStarterSpec,
    CustomEngineScaffoldSpec, ScaffoldFile, ScaffoldedApp, ScaffoldedCustomEngine,
};
pub use schema::{
    brushwork_target_schema, default_dotwork_theme_bindings, dotwork_linter_registry,
    dotwork_schema_registry, dotwork_schema_registry_for_dir,
    dotwork_schema_registry_for_dir_bounded, portable_engine_fallback_matrix,
    portable_gpu_fallback_chain, skin_target_schema,
};
pub use skin::{
    lower_skin, lower_skin_with_overrides, prepare_virtual_skin_entries, skin_from_module_json,
    skin_to_pc, skin_to_pc_with_theme,
};
pub use slice::{
    compile_ui_slice, compile_ui_slice_streaming, infer_slice_source, merge_doc_imports,
    merge_ui_foundation, sanitize_component_name, strip_code_fences, CompiledUiSlice,
    UiFoundationSpec, UiImportSpec, UiSliceSource, UiSliceSpec,
};
pub use verify::{sanitize_rel_pc_path, verify_pc_workspace, VerifyRequest, VerifyResult};

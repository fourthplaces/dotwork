//! `paperclip`: 100% target-agnostic Paperclip (`.pc`) language frontend — AST, parser,
//! serializer, collaborative AST mutator, multi-file semantic graph, and pluggable
//! [`TargetSchema`] validator.
//!
//! `paperclip` knows **nothing** about HTML, CSS, React, or any specific renderer (`serde` +
//! `serde_json` only). Every output format — `paperclip-html` (`target html`),
//! `dotwork-paperclip` (`dotwork/skin`, `dotwork/brushwork`), or any third-party renderer —
//! plugs in cleanly as an external target adapter.

#![forbid(unsafe_code)]

pub mod a2ui;
pub mod agent_assist;
pub mod assets;
pub mod ast;
pub mod config;
pub mod contracts;
pub mod doc_diff;
pub mod engine;
pub mod eval;
pub mod expand;
pub mod graft;
pub mod graph_mutate;
pub mod index;
pub mod infer;
pub mod inspect;
pub mod lint;
pub mod live;
pub mod lower;
pub mod matrix;
pub mod mutate;
pub mod outline;
pub mod overrides;
pub mod parser;
pub mod provenance;
pub mod raw_expr;
pub mod resolver;
pub mod schema;
pub mod semantic;
pub mod serialize;
pub mod source_map;
pub mod spec;
pub mod suggest;
pub mod tokens_export;
pub mod tree;
pub mod typecheck;

pub use a2ui::{
    export_a2ui_catalog, export_a2ui_catalog_json, is_uax31_identifier, A2uiCatalogOptions,
    A2uiFunctionCaller, A2uiFunctionSpec,
};
pub use matrix::{
    enumerate_document_matrix, MatrixCase, MatrixOptions, DEFAULT_MAX_CASES_PER_COMPONENT,
};
pub use agent_assist::{
    diagnose_parse_error_hint, host_call_sites_for_document, normalize_llm_pc_draft, HostCallSite,
    NormalizedDraft, NormalizedSlip,
};
pub use assets::{
    css_font_format, encode_base64, is_external_or_data_url, mime_for_path, short_asset_hash,
    AssetResolver, FsAssetResolver, HttpUrlAssetResolver, MemoryAssetResolver, NoopAssetResolver,
    ResolvedAsset,
};
pub use ast::{
    collect_document_ids, collect_element_ids, expr_to_json_value, expr_to_seconds,
    is_lifecycle_variant_name, is_portable_trigger_name, is_universal_query_atom,
    is_universal_trigger_combos, parse_universal_query_atom, reid_element_subtree,
    validate_global_style_target, validate_style_pseudo, BlendDecl, BlendStopDecl, CallArg,
    ChildNode, ComponentDecl, Decl, DocAnnotation, DocComment, DocVariantDecl, Document,
    ElementNode, Expr, FontDecl, ImportDecl, LintAllowDirective, NamespaceDecl, OverrideNode,
    PcFileKind, PrimitiveType, PropDecl, PropNamespaceDecl, RefPath, ScriptDecl, SignalDecl,
    SignalForward, SignalParam, Span, StyleBlock,
    TokenDecl, TokenVariantBlock, TokenVariantOverride, TransitionDecl, TriggerAtom, TriggerDecl,
    TypeDecl, TypeExpr, TypeField, TypeLiteral, UniversalQuery, VariantDecl, VariantKind,
};
pub use lint::{
    apca_min_lc, apply_safe_fixes, collect_document_frames, evaluate_readability,
    find_preceding_frame_annotation_span, infer_canvas_frame_gap, lint_graph, lookup_rule_meta,
    next_canvas_append_origin, next_non_overlapping_frame_origin, solve_minimal_lightness,
    solve_scrim_opacity, validate_graph_with_lint, ActiveAllowance, AiStandardsConfig,
    CanvasFrameRect, ContrastPolicy, DesignSystemReport, DiagnosticSpan, LayerRule, LintConfig,
    LintContext, LintFinding, LintFix, LintLevel, LintPreset, LintReport, LinterRegistry,
    PathLintOverride, RawLintFinding, ReadabilityVerdict, Rgba, RuleCategory, RuleMeta,
    TargetLinter, ValidationReport, ALL_RULES, DEFAULT_FRAME_GAP_PX,
};
pub use config::{
    AssetPolicy, CssMode, DotworkProjectConfig, ExportProjectConfig, FontConfig, McpProjectConfig,
    SurfaceProjectConfig, WebSurfaceConfig,
    PackageMountConfig, PackageSelfConfig, PaperclipProjectConfig, TargetEmitConfig,
    DOTWORK_CONFIG_FILENAME,
};
pub use contracts::{
    check_multi_target_parity, normalize_target_id, resolve_configured_targets, TargetParityReport,
};
pub use doc_diff::{
    apply_refactor_after_raw_edit, diff_documents, suggest_graph_refactors, RefactorSuggestion,
    SemanticChange,
};
pub use eval::{
    eval_derived_variants, eval_expr_with_props, eval_math_expr, eval_prop_triggers,
    evaluate_component, evaluate_node_by_id, resolve_expr_member_path, resolve_prefer_fallback,
    resolve_select_expr, shaded_palette_hex, EvalContext, EvaluatedNode, EvaluatedValue,
    PropertyOrigin,
};
pub use overrides::{
    collect_overridable_parts, forward_scoped_overrides, resolve_instance_overrides,
    resolve_variant_activations, strip_prefix_for_part, OverridablePart, OverridablePartKind,
    ResolvedChildComponentOverride, ResolvedInstanceOverrides, ResolvedNodeOverride,
    ResolvedVariantActivations, ScopedOverride,
};
pub use provenance::{
    normalize_prop_key, push_property_with_shorthands, split_important_value, Appearance,
    BaselineProp, ContrastLevel, EnvironmentContext, InactiveAssignment, InactiveReason,
    IneffectiveHint, LayerMode, LayerOrigin, LayerStatus, LayoutDir, OriginCause, PropHop,
    PropertyLayer, PropertyStack, SchemaStyleModel, StyleModelRegistry, TargetStyleModel,
    TextScale, ValueFidelity,
};
pub use expand::{
    collect_declared_slots, make_virt_id, partition_instance_slots, resolve_instance_component,
    CycleStack, DeclaredSlot, InstanceSlotPartition, ResolvedInstanceSlot, SlotFillWarning,
    SlotState, UnmatchedInstanceChild, MAX_EXPANSION_DEPTH,
};
pub use graft::{
    analyze_blast_radius, collect_element_dependency_cone, diff_graphs,
    find_element_across_graphs, graft_element_from_history, BlastRadiusEntry,
    ElementDependencyCone, ElementLocation, ElementMatchKind, GraftOutcome, GraftStrategy,
    GraftWarning, GraphDiffReport, ModifiedSymbol,
};
pub use graph_mutate::{
    apply_graph_inverse, apply_graph_op, check_acyclic, compute_relative_import, AnchorRewrite,
    DeletePolicy, ExternalApiImpact, GraphInverse, GraphMutationError, GraphMutationOp,
    GraphMutationOutcome, ImpactReport, ImpactSite,
};
pub use index::{
    extract_component_slice, format_live_screen_map, ComponentSlice, IndexedComponent,
    IndexedToken, LiveUiNode, PcSemanticIndex, SearchConfidence, SearchHit, SearchRequest,
    SearchResponse, ShowcaseUsage,
};
pub use infer::{
    classify_token_category, infer_component_interface, infer_graph_interface,
    infer_type_from_expr, infer_workspace_graph_interface,
    infer_workspace_graph_interface_with_mounts, infer_workspace_graph_interface_with_schemas,
    is_target_compatible, type_expr_to_ts_type, ComponentInterface, ComponentUsage, GraphInterface,
    InferredDocVariant, InferredDriver, InferredNamedNode, InferredProp, InferredSlot,
    InferredToken, InferredTransition, InferredType, InferredTypeDecl, InferredTypeField,
    InferredTypeSchema, InferredUnionBranch, InferredVariant, PropConstraints, PropUsage,
    TokenCategory, TokenDependent, TypeOrigin,
};
pub use inspect::{
    inspect_node, inspect_node_with_options, inspect_node_with_registry, inspect_style_mixin,
    materialize_slot_fallback, InspectOptions, InspectedNode, InspectedSlotInfo,
    InspectedStyleMixin,
};
pub use mutate::{apply_mutation, apply_mutation_with_inverse, MovePosition, MutationOp};
pub use outline::{outline_graph, AstOutline, OutlineOptions};
pub use parser::{parse_document, parse_document_streaming, ParseError};
pub use raw_expr::{
    find_matching_paren, parse_raw_ref_path, rewrite_raw_var_refs, split_top_level_comma,
    visit_raw_var_refs,
};
pub use resolver::{
    is_bare_specifier, split_package_specifier, validate_package_exports, PackageAccess,
    PackageFileLoader, PackageMeta, ResolvedImportTarget,
};
pub use schema::{
    validate_graph, ArgSpec, Diagnostic, DiagnosticAltitude, DiagnosticSeverity, ElementRole,
    ElementSchema, EmbedMode, InstanceFieldSpec, MotionSchema, PlatformAdapterBinding, PointerMode,
    ReactiveThemeBinding, RendererFallbackTier, TargetRuntimeKind, TargetSchema,
    TargetSchemaRegistry, TextEdit, TriggerSchema,
};
pub use semantic::{
    is_cross_paradigm_fallback, ContractCoverageEntry, ContractTargetStatus, FileLoader,
    FsFileLoader, MemoryFileLoader, ParsedDocCache, PcGraph,
};
pub use serialize::{format_source, serialize_document};
pub use spec::{
    estimate_token_count, render_language_card, render_language_card_with_schemas,
    LANGUAGE_CARD_MAX_BYTES, LANGUAGE_CARD_MAX_TOKENS,
};
pub use suggest::{
    damerau_levenshtein, did_you_mean_suffix, format_available_list, suggest_closest,
    suggest_top_k,
};
pub use tokens_export::{
    collect_exported_tokens, export_tokens, format_exported_tokens, ResolvedToken,
    TokenExportFormat, TokenKind,
};
pub use tree::{
    project_layer_tree, project_layer_tree_with_schemas, PcLayerKind, PcLayerNode, PcLayerTree,
};
pub use typecheck::{
    extract_discriminated_union, is_blend_driven_variant, is_identifier_safe_tag,
    is_literal_union, is_prop_derived_variant, DiscriminatedUnionInfo,
    REGISTERED_DESIGNER_CONTROLS,
};

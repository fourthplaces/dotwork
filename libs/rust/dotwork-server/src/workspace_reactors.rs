//! Pluggable, engine-blind [`WorkspaceReactor`] registry.
//!
//! Mirrors Paperclip's decoupled domain-engine pattern (`paperclip/libs/workspace/src/server`):
//! the workspace document store only commits, undoes, or redoes transactions and reports
//! `changed_paths`. Each engine registers a [`WorkspaceReactor`] that declares the paths it
//! watches, reads virtual documents via [`WorkspaceReader`], maintains its own derived cache &
//! differ, and emits minimal engine-specific patches/events.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::code_bundler::{bundle_code_entry, BundleTarget, CodeDiagnostic};
use crate::dotproj::PcEntrypoint;
use crate::engine_policy::{
    is_brushwork_target, is_html_target, is_swiftui_target, is_token_only_target,
    stamp_mount_read_only, MountDependencyIndex, TARGET_ANY, TARGET_BRUSHWORK, TARGET_HTML,
    TARGET_SKIN, TARGET_SWIFTUI,
};
use crate::workspace_store::{WorkspaceDocumentStore, WorkspaceReader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceChangeReason {
    Commit,
    Undo,
    Redo,
    Restore,
}

#[derive(Debug, Clone)]
pub struct ReactorEvent {
    pub event_type: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Default)]
pub struct ReactorReport {
    pub events: Vec<ReactorEvent>,
    pub hot_reloaded: bool,
    pub pc_diagnostics: Vec<paperclip::Diagnostic>,
    pub code_diagnostics: Vec<CodeDiagnostic>,
    pub bundle_ok: bool,
    pub bundler: Option<String>,
    pub html_output: Option<paperclip_html::HtmlCssOutput>,
    pub html_outputs_by_canvas: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pub html_patches: Option<Vec<paperclip_html::HtmlPatch>>,
    pub html_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>>,
    pub live_envelopes: Vec<paperclip::live::LivePatchEnvelope>,
    pub nodes: Option<Vec<paperclip::engine::RenderedNode>>,
    /// Updated skin params from a Token File edit (`param_id -> Value`).
    pub skin_param_updates: BTreeMap<String, Value>,
    /// Recompiled cross-target child artifacts affected by this edit (keyed by `ArtifactKey::lookup_key`).
    /// Emitted atomically inside the same `pc_updated` envelope as `htmlPatchesByCanvas`.
    pub mounted_artifacts_updated: BTreeMap<String, paperclip::engine::CompiledMountArtifact>,
    /// Optional engine switch requested by a reactor (e.g. Brushwork `.pc` compiled `book.json`).
    pub inferred_engine: Option<String>,
    /// Generalized engine-blind per-reactor projection envelopes (`reactor_id -> JSON payload`).
    /// New engines publish here without ever adding engine-specific fields to [`ReactorReport`].
    pub outputs: BTreeMap<String, Value>,
}

pub struct ReactorContext<'a> {
    pub workspace: &'a mut WorkspaceDocumentStore,
    pub html_cache: &'a mut BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pub pc_ast_cache: &'a mut paperclip::ParsedDocCache,
    pub pc_entries: &'a mut Vec<PcEntrypoint>,
    pub mount_index: &'a mut MountDependencyIndex,
    pub project_root: Option<&'a Path>,
    pub current_engine: Option<&'a str>,
    pub rev: u64,
    pub reason: WorkspaceChangeReason,
}

pub trait WorkspaceReactor: Send + Sync {
    fn id(&self) -> &str;
    fn interests(&self, changed_paths: &[String]) -> bool;
    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    );
}

pub struct WorkspaceReactorRegistry {
    reactors: Vec<Box<dyn WorkspaceReactor>>,
}

impl WorkspaceReactorRegistry {
    pub fn with_builtins() -> Self {
        Self {
            reactors: vec![
                Box::new(PaperclipSyncReactor),
                Box::new(HtmlReactor),
                Box::new(SwiftUiMountReactor),
                Box::new(BrushworkReactor),
                Box::new(SkinTokenReactor),
                Box::new(CodeBundlerReactor),
                Box::new(CustomEngineReactor),
            ],
        }
    }

    pub fn register(&mut self, reactor: Box<dyn WorkspaceReactor>) {
        self.reactors.push(reactor);
    }

    pub fn react(&self, ctx: &mut ReactorContext<'_>, changed_paths: &[String]) -> ReactorReport {
        let mut report = ReactorReport {
            bundle_ok: true,
            ..ReactorReport::default()
        };
        if changed_paths.is_empty() {
            return report;
        }
        for reactor in &self.reactors {
            if reactor.interests(changed_paths) {
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    reactor.react(ctx, changed_paths, &mut report);
                }));
                if let Err(payload) = res {
                    let msg = payload
                        .downcast_ref::<&str>()
                        .map(|s| (*s).to_string())
                        .or_else(|| payload.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "unknown reactor panic".to_string());
                    report.bundle_ok = false;
                    report.pc_diagnostics.push(paperclip::Diagnostic {
                        severity: paperclip::DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: changed_paths.first().cloned().unwrap_or_default(),
                        line: 1,
                        col: 1,
                        code: "reactor.panic".to_string(),
                        message: format!("Workspace reactor faulted safely: {msg}"),
                        hint: None,
                        fix: None,
                    });
                }
            }
        }
        report
    }
}

fn pc_loader_from_workspace(workspace: &WorkspaceDocumentStore) -> paperclip::MemoryFileLoader {
    let mut mem = paperclip::MemoryFileLoader::default();
    for (rel, content) in workspace.text_map_under("pc/") {
        mem = mem.with_file(rel, content);
    }
    mem
}

fn changed_pc_rel_paths(changed_paths: &[String]) -> Vec<String> {
    changed_paths
        .iter()
        .filter_map(|p| p.strip_prefix("pc/"))
        .filter(|rel| rel.ends_with(".pc"))
        .map(str::to_string)
        .collect()
}

/// Keeps `pc_entries` targets/labels in sync with `pc/*.pc` documents and validates them.
struct PaperclipSyncReactor;

impl WorkspaceReactor for PaperclipSyncReactor {
    fn id(&self) -> &str {
        "paperclip-sync"
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths.iter().any(|p| {
            (p.starts_with("pc/") && p.ends_with(".pc"))
                || (p.starts_with("engines/") && p.ends_with("schema.json"))
        })
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        let schema_changed = changed_paths
            .iter()
            .any(|p| p.starts_with("engines/") && p.ends_with("schema.json"));
        let mut rels = changed_pc_rel_paths(changed_paths);
        if schema_changed {
            for rel in ctx.workspace.text_map_under("pc/").keys() {
                if rel.ends_with(".pc") && !rels.contains(rel) {
                    rels.push(rel.clone());
                }
            }
            rels.sort();
        }
        let mem = pc_loader_from_workspace(ctx.workspace);
        let engine_files = ctx.workspace.text_map_under("engines/");
        let mut reg = dotwork_paperclip::dotwork_engine_registry();
        for (path, content) in &engine_files {
            if path.ends_with("schema.json") {
                if let Err(err) = reg.register_json_schema(content) {
                    report.pc_diagnostics.push(paperclip::Diagnostic {
                        severity: paperclip::DiagnosticSeverity::Warning,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: format!("engines/{path}"),
                        line: 1,
                        col: 1,
                        code: "engine.invalid_schema".to_string(),
                        message: format!("Failed to register engine schema engines/{path}: {err}"),
                        hint: Some(
                            "Ensure schema.json conforms to TargetSchema (e.g. \"type\"/\"options\" for args and \"runtime\"/\"mountable\" fields)."
                                .to_string(),
                        ),
                        fix: None,
                    });
                }
            }
        }
        let schemas = reg.schema_registry();

        for rel in &rels {
            let full = format!("pc/{rel}");
            let Some(content) = ctx.workspace.read_text(&full) else {
                ctx.pc_entries.retain(|e| e.path != *rel);
                ctx.html_cache.remove(rel);
                ctx.mount_index.artifacts.retain(|_, v| v.artifact_key.source_file != *rel);
                continue;
            };
            match ctx.pc_ast_cache.parse_cached(rel, &content, &mem) {
                Ok(parsed) => {
                    let target = parsed.effective_target().to_string();
                    let stem = Path::new(rel)
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("main")
                        .to_string();
                    if let Some(existing) = ctx.pc_entries.iter_mut().find(|e| e.path == *rel) {
                        existing.target = target;
                    } else {
                        ctx.pc_entries.push(PcEntrypoint {
                            id: stem.clone(),
                            path: rel.clone(),
                            target,
                            label: stem,
                            active: false,
                        });
                    }
                    if let Ok(graph) = paperclip::PcGraph::load_cached(rel, &mem, ctx.pc_ast_cache) {
                        let diags = paperclip::validate_graph(&graph, &schemas);
                        report.pc_diagnostics.extend(diags);
                    }
                }
                Err(err) => {
                    report.pc_diagnostics.push(paperclip::Diagnostic {
                        severity: paperclip::DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: rel.clone(),
                        line: 1,
                        col: 1,
                        code: "pc.parse_error".to_string(),
                        message: err,
                        hint: None,
                        fix: None,
                    });
                }
            }
        }
    }
}

/// HTML / React Engine Reactor: lowers affected `target html` canvases, diffs against
/// `html_cache`, and emits minimal incremental `HtmlPatch`es!
#[derive(Default)]
pub struct HtmlDiffBatch {
    pub html_output: Option<paperclip_html::HtmlCssOutput>,
    pub html_outputs_by_canvas: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pub html_patches: Option<Vec<paperclip_html::HtmlPatch>>,
    pub html_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>>,
    pub live_envelopes: Vec<paperclip::live::LivePatchEnvelope>,
    pub nodes: Option<Vec<paperclip::engine::RenderedNode>>,
    pub total_patches: usize,
}

/// Shared lowering + incremental `HtmlPatch` diffing kernel used by both committed
/// `HtmlReactor` updates and ephemeral live-streaming `dotwork_pc_stream` updates.
///
/// Uses `pc_ast_cache` to avoid re-parsing unchanged `.pc` files, and emits **patch-only**
/// updates for canvases already seeded in `html_cache` (omitting full `htmlOutputsByCanvas`
/// payloads on incremental diffs for a 95–99% WS bandwidth cut).
pub fn lower_and_diff_html_entries(
    mem: &dyn paperclip::FileLoader,
    html_entries: &[String],
    html_cache: &mut BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pc_ast_cache: &mut paperclip::ParsedDocCache,
) -> HtmlDiffBatch {
    lower_and_diff_html_entries_with_overlays(
        mem,
        html_entries,
        html_cache,
        pc_ast_cache,
        &BTreeMap::new(),
    )
}

/// Single-parse lowering + incremental `HtmlPatch` diffing kernel that consumes pre-parsed
/// ephemeral streaming [`paperclip::Document`] overlays directly without re-serializing or
/// re-parsing streaming buffers.
pub fn lower_and_diff_html_entries_with_overlays(
    mem: &dyn paperclip::FileLoader,
    html_entries: &[String],
    html_cache: &mut BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pc_ast_cache: &mut paperclip::ParsedDocCache,
    overlays: &BTreeMap<String, paperclip::Document>,
) -> HtmlDiffBatch {
    let mut batch = HtmlDiffBatch::default();
    for html_path in html_entries {
        if let Ok(graph) = paperclip::PcGraph::load_cached_with_overlays(
            html_path,
            mem,
            pc_ast_cache,
            overlays,
        ) {
            let preview_opts = paperclip_html::HtmlLowerOptions {
                preview_mode: true,
                ..paperclip_html::HtmlLowerOptions::default()
            };
            if let Ok(next_out) = paperclip_html::lower_html_css_with_options(&graph, &preview_opts) {
                let (had_cached, tier) = if let Some(prev_out) = html_cache.get(html_path) {
                    let patches = paperclip_html::diff_html(prev_out, &next_out);
                    let css_changed = prev_out.rules != next_out.rules
                        || prev_out.keyframes != next_out.keyframes
                        || prev_out.property_rules != next_out.property_rules;
                    let tier = if patches.is_empty() && !css_changed {
                        paperclip::live::PatchTier::NoOp
                    } else if patches.iter().all(|p| {
                        matches!(
                            p,
                            paperclip_html::HtmlPatch::SetRootTokens { .. }
                                | paperclip_html::HtmlPatch::InsertCssRule { .. }
                                | paperclip_html::HtmlPatch::DeleteCssRule { .. }
                                | paperclip_html::HtmlPatch::ReplaceCssRule { .. }
                        )
                    }) {
                        paperclip::live::PatchTier::StyleOnly
                    } else {
                        paperclip::live::PatchTier::Structural
                    };

                    batch.total_patches += patches.len();
                    if batch.html_patches.is_none() {
                        batch.html_patches = Some(patches.clone());
                    }
                    batch
                        .html_patches_by_canvas
                        .insert(html_path.clone(), patches);
                    (true, tier)
                } else {
                    (false, paperclip::live::PatchTier::Structural)
                };

                if tier != paperclip::live::PatchTier::NoOp {
                    let rendered_css = paperclip_html::render_output_css(&next_out);
                    let live_css = paperclip_html::sanitize_live_css(&rendered_css);
                    let style_hash = paperclip::live::content_hash_hex(live_css.as_bytes());
                    batch.live_envelopes.push(paperclip::live::LivePatchEnvelope {
                        protocol_version: paperclip::live::LIVE_PROTOCOL_VERSION,
                        target: "html".to_string(),
                        file: html_path.clone(),
                        base_rev: 0,
                        rev: 1,
                        actor_id: Some("dotwork-server".to_string()),
                        tier,
                        structural_fingerprint: String::new(),
                        style_hash,
                        style_payload: Some(live_css),
                        artifacts: BTreeMap::new(),
                        ok: true,
                        error: None,
                        diagnostics: Vec::new(),
                    });
                }

                if batch.nodes.is_none() {
                    batch.nodes = Some(paperclip_html::build_html_rendered_tree(&next_out));
                }
                html_cache.insert(html_path.clone(), next_out.clone());
                // Only emit the full lowered output on cold unseeded canvases; warm canvases
                // already hydrated via `compile_pc_engine` receive minimal `HtmlPatch[]` only.
                if !had_cached {
                    batch
                        .html_outputs_by_canvas
                        .insert(html_path.clone(), next_out.clone());
                    if batch.html_output.is_none() {
                        batch.html_output = Some(next_out);
                    }
                }
            }
        }
    }
    batch
}

/// Recompile affected cross-target child artifacts for `canvases` via
/// [`paperclip::engine::EngineRegistry::compile_with_mounts`] using optional streaming overlays.
///
/// When `mount_index` is `Some`, updates the committed [`MountDependencyIndex`] and returns only
/// artifacts whose hash/tokens/read-only/error state changed (or whose transitive file closure
/// intersects `changed_rels`). When `mount_index` is `None` (ephemeral streaming), returns every
/// compiled artifact whose source/dependencies intersect `changed_rels` without mutating committed
/// state.
#[allow(clippy::too_many_arguments)]
pub fn compile_mounted_artifacts_for_canvases(
    mem: &dyn paperclip::FileLoader,
    canvases: &[String],
    changed_rels: &[String],
    pc_ast_cache: &mut paperclip::ParsedDocCache,
    overlays: &BTreeMap<String, paperclip::Document>,
    engine_files: &BTreeMap<String, String>,
    workspace_pc_files: &BTreeMap<String, String>,
    project_root: Option<&Path>,
    mount_index: Option<&mut MountDependencyIndex>,
) -> BTreeMap<String, paperclip::engine::CompiledMountArtifact> {
    compile_mounted_artifacts_for_canvases_with_assets(
        mem,
        canvases,
        changed_rels,
        pc_ast_cache,
        overlays,
        engine_files,
        None,
        workspace_pc_files,
        project_root,
        mount_index,
    )
}

#[allow(clippy::too_many_arguments)]
fn compile_mounted_artifacts_for_canvases_with_assets(
    mem: &dyn paperclip::FileLoader,
    canvases: &[String],
    changed_rels: &[String],
    pc_ast_cache: &mut paperclip::ParsedDocCache,
    overlays: &BTreeMap<String, paperclip::Document>,
    engine_files: &BTreeMap<String, String>,
    asset_files: Option<&BTreeMap<String, Vec<u8>>>,
    workspace_pc_files: &BTreeMap<String, String>,
    project_root: Option<&Path>,
    mut mount_index: Option<&mut MountDependencyIndex>,
) -> BTreeMap<String, paperclip::engine::CompiledMountArtifact> {
    if canvases.is_empty() {
        return BTreeMap::new();
    }
    let mut reg: Option<paperclip::engine::EngineRegistry> = None;
    let ctx = paperclip::engine::EngineCompileContext::default();
    let mut updated = BTreeMap::new();

    for canvas_path in canvases {
        let Ok(graph) = paperclip::PcGraph::load_cached_with_overlays(
            canvas_path,
            mem,
            pc_ast_cache,
            overlays,
        ) else {
            continue;
        };
        // Fast path: pure-HTML (or single-target) graphs with zero cross-target imported docs
        // cannot contain any cross-target `<Mount>` artifacts — skip the redundant full
        // `compile_with_mounts` pass (which would otherwise re-lower the entire HTML tree).
        let entry_target = graph
            .documents
            .get(&graph.entry)
            .map(|d| d.effective_target())
            .unwrap_or("html");
        let has_cross_target_doc = graph.documents.values().any(|d| {
            let t = d.effective_target();
            t != "any" && t != entry_target
        });
        if !has_cross_target_doc {
            if let Some(ref mut idx) = mount_index {
                idx.clear_canvas(canvas_path);
            }
            continue;
        }
        let reg_ref = reg.get_or_insert_with(|| {
            let mut r = dotwork_paperclip::dotwork_engine_registry();
            for (path, content) in engine_files {
                if path.ends_with("schema.json") {
                    let _ = r.register_json_schema(content);
                }
            }
            r
        });
        let Ok(mut compiled) = reg_ref.compile_with_mounts(&graph, &ctx) else {
            continue;
        };
        if is_swiftui_target(entry_target) && !compiled.mounted_artifacts.is_empty() {
            let mut extra_assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            if let Some(assets) = asset_files {
                for (rel, bytes) in assets {
                    extra_assets.insert(format!("assets/{rel}"), bytes.clone());
                }
            }
            for (rel, text) in engine_files {
                extra_assets.insert(format!("engines/{rel}"), text.as_bytes().to_vec());
            }
            enrich_swiftui_mounted_artifacts(
                &graph,
                &mut compiled.mounted_artifacts,
                project_root,
                if extra_assets.is_empty() {
                    None
                } else {
                    Some(&extra_assets)
                },
            );
        }
        stamp_mount_read_only(
            &mut compiled.mounted_artifacts,
            workspace_pc_files,
            project_root,
        );
        if let Some(ref mut idx) = mount_index {
            let affected_keys = idx.affected_artifact_keys_for_files(changed_rels);
            let changed_now = idx.record_canvas_compile(canvas_path, &compiled, &graph);
            for (k, v) in changed_now {
                updated.insert(k, v);
            }
            for k in affected_keys {
                if let Some(v) = compiled.mounted_artifacts.get(&k) {
                    updated.entry(k).or_insert_with(|| v.clone());
                }
            }
        } else {
            // Ephemeral streaming: emit all mounted artifacts from affected canvases so drilled-in
            // child slider drags update mounted canvases at 60fps.
            for (k, v) in compiled.mounted_artifacts {
                updated.insert(k, v);
            }
        }
    }
    updated
}

/// Enrich cross-target child artifacts mounted inside a `target swiftui` canvas with their
/// native Apple runtime assets:
/// - `dotwork/brushwork` & `dotwork/skin` -> compiled `.dotwork` bundle targeting Apple Metal
///   (`Platform::Ios` -> `ShaderTarget::MetalMsl`, shared by iOS & macOS via `DotworkPlayer`),
///   with Brushwork sampled paintings hydrated from `assets/book.json` / `assets/paintings/*.json`.
/// - `custom/lottie` -> deterministic standard Bodymovin `.json` asset (procedural or external
///   with Paperclip tokens & `<ColorSlot>` overrides resolved for `lottie-ios`).
/// - Any `runtime: "portable-gpu"` custom engine (`custom/watercolor`, `custom/marker`, etc.) ->
///   compiled `.dotwork` bundle (`runtimeClass: "portable-gpu"` + Naga Apple Metal MSL + bundled
///   `engine.js` + embedded lowered `.pc` scene) playable natively via `DotworkPortableGpuRenderer`.
pub fn enrich_swiftui_mounted_artifacts(
    parent_graph: &paperclip::PcGraph,
    mounted_artifacts: &mut BTreeMap<String, paperclip::engine::CompiledMountArtifact>,
    project_root: Option<&Path>,
    extra_files: Option<&BTreeMap<String, Vec<u8>>>,
) {
    use base64::Engine as _;
    use dotwork_compiler::export::{
        bundle_for_book, bundle_from_skin_source_with_remix, BuildOptions, Container, ExportError,
        Remix, Runners,
    };
    use dotwork_runtime::schema::skin::SKIN_FILE;
    use dotwork_runtime::schema::Platform;

    let mut cached_paintings: Option<serde_json::Map<String, Value>> = None;

    for artifact in mounted_artifacts.values_mut() {
        if artifact.error.is_some() {
            continue;
        }
        let child_file = &artifact.artifact_key.source_file;
        let comp_name = &artifact.artifact_key.component_name;
        let stem = Path::new(child_file)
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or(comp_name)
            .to_string();
        let child_graph = paperclip::PcGraph {
            entry: child_file.clone(),
            documents: parent_graph.documents.clone(),
            resolved_imports: parent_graph.resolved_imports.clone(),
            resolved_import_targets: parent_graph.resolved_import_targets.clone(),
            file_packages: parent_graph.file_packages.clone(),
            file_module_ids: parent_graph.file_module_ids.clone(),
        };

        match artifact.target_id.as_str() {
            TARGET_BRUSHWORK => {
                match serde_json::from_value::<dotwork_brushwork::book::BookDocument>(
                    artifact.payload.clone(),
                ) {
                    Ok(mut book) => {
                        let paintings = cached_paintings.get_or_insert_with(|| {
                            dotwork_paperclip::load_brushwork_paintings(project_root, extra_files)
                        });
                        dotwork_paperclip::hydrate_book_paintings(&mut book, paintings);
                        let opts = BuildOptions {
                            platforms: vec![Platform::Ios],
                            ..BuildOptions::default()
                        };
                        match bundle_for_book(&book, &stem, &opts)
                            .and_then(|packed| packed.to_bytes(Container::Zip))
                        {
                            Ok(bytes) => {
                                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                                if let Some(obj) = artifact.payload.as_object_mut() {
                                    obj.insert(
                                        "appleBundle".to_string(),
                                        json!({
                                            "stem": stem,
                                            "filename": format!("{stem}.dotwork"),
                                            "runtimeClass": "brushwork",
                                            "platforms": ["ios", "macos"],
                                            "shaderTargets": ["metal-msl"],
                                            "byteLength": bytes.len(),
                                            "bundleBase64": b64,
                                        }),
                                    );
                                }
                            }
                            Err(e) => {
                                artifact.error = Some(format!(
                                    "Apple Metal Brushwork bundle failed for {child_file}: {e}"
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        artifact.error = Some(format!(
                            "Brushwork payload decode failed for {child_file}: {e}"
                        ));
                    }
                }
            }
            TARGET_SKIN => {
                match dotwork_paperclip::lower_skin(&child_graph, None) {
                    Ok(skin) => {
                        let base_dir = project_root
                            .map(Path::to_path_buf)
                            .or_else(|| Path::new(child_file).parent().map(Path::to_path_buf))
                            .unwrap_or_else(|| PathBuf::from("."));
                        let (virtual_skin, remapped) =
                            dotwork_paperclip::prepare_virtual_skin_entries(&base_dir, &skin);
                        match serde_json::to_vec(&virtual_skin) {
                            Ok(skin_json) => {
                                let virtual_skin_path = base_dir.join(SKIN_FILE);
                                let read = |path: &Path| {
                                    if path == virtual_skin_path {
                                        return Ok(skin_json.clone());
                                    }
                                    let target_path =
                                        remapped.get(path).map(PathBuf::as_path).unwrap_or(path);
                                    if let Some(extra) = extra_files {
                                        if let Ok(rel) = target_path.strip_prefix(&base_dir) {
                                            let rel_str =
                                                rel.to_string_lossy().replace('\\', "/");
                                            if let Some(bytes) = extra
                                                .get(&rel_str)
                                                .or_else(|| extra.get(&format!("assets/{rel_str}")))
                                            {
                                                return Ok(bytes.clone());
                                            }
                                        }
                                        if let Some(file_name) =
                                            target_path.file_name().and_then(OsStr::to_str)
                                        {
                                            if let Some((_, bytes)) = extra.iter().find(|(k, _)| {
                                                k.as_str() == file_name
                                                    || k.ends_with(&format!("/{file_name}"))
                                            }) {
                                                return Ok(bytes.clone());
                                            }
                                        }
                                    }
                                    std::fs::read(target_path).map_err(|e| ExportError::Io {
                                        path: target_path.to_path_buf(),
                                        message: e.to_string(),
                                    })
                                };
                                let opts = BuildOptions {
                                    platforms: vec![Platform::Ios],
                                    ..BuildOptions::default()
                                };
                                let remix = Remix {
                                    platforms: Some(vec![Platform::Ios]),
                                    ..Remix::default()
                                };
                                match bundle_from_skin_source_with_remix(
                                    &base_dir,
                                    &read,
                                    None,
                                    &opts,
                                    &remix,
                                    Runners::new(),
                                )
                                .and_then(|(packed, _)| {
                                    let skin_hash = packed.bundle.skin_hash.clone();
                                    packed.to_bytes(Container::Auto).map(|bytes| (skin_hash, bytes))
                                }) {
                                    Ok((skin_hash, bytes)) => {
                                        let b64 =
                                            base64::engine::general_purpose::STANDARD.encode(&bytes);
                                        if let Some(obj) = artifact.payload.as_object_mut() {
                                            obj.insert(
                                                "appleBundle".to_string(),
                                                json!({
                                                    "stem": stem,
                                                    "filename": format!("{stem}.dotwork"),
                                                    "runtimeClass": "skin",
                                                    "platforms": ["ios", "macos"],
                                                    "shaderTargets": ["metal-msl"],
                                                    "skinHash": skin_hash,
                                                    "byteLength": bytes.len(),
                                                    "bundleBase64": b64,
                                                }),
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        artifact.error = Some(format!(
                                            "Apple Metal Skin bundle failed for {child_file}: {e}"
                                        ));
                                    }
                                }
                            }
                            Err(e) => {
                                artifact.error = Some(format!(
                                    "Skin JSON serialization failed for {child_file}: {e}"
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        artifact.error =
                            Some(format!("Skin lowering failed for {child_file}: {e}"));
                    }
                }
            }
            "custom/lottie" => {
                let bake_opts = dotwork_paperclip::LottieBakeOptions {
                    component: Some(comp_name.as_str()),
                    asset_stem: Some(stem.as_str()),
                    base_dir: project_root,
                    extra_files,
                };
                match dotwork_paperclip::bake_lottie_json(&child_graph, &bake_opts) {
                    Ok(baked) => {
                        if let Some(obj) = artifact.payload.as_object_mut() {
                            obj.insert(
                                "lottieBaked".to_string(),
                                serde_json::to_value(&baked).unwrap_or(Value::Null),
                            );
                        }
                    }
                    Err(e) => {
                        artifact.error =
                            Some(format!("Lottie JSON baking failed for {child_file}: {e}"));
                    }
                }
            }
            other => match dotwork_paperclip::compile_portable_gpu_pc_bundle(
                &child_graph,
                other,
                Some(comp_name.as_str()),
                project_root,
                extra_files,
            ) {
                Ok(Some(bytes)) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    if let Some(obj) = artifact.payload.as_object_mut() {
                        obj.insert(
                            "appleBundle".to_string(),
                            json!({
                                "stem": stem,
                                "filename": format!("{stem}.dotwork"),
                                "runtimeClass": "portable-gpu",
                                "platforms": ["ios", "macos"],
                                "shaderTargets": ["metal-msl"],
                                "byteLength": bytes.len(),
                                "bundleBase64": b64,
                            }),
                        );
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    artifact.error = Some(format!(
                        "Portable-GPU Apple bundle failed for {child_file} ({other}): {e}"
                    ));
                }
            },
        }
    }
}

/// SwiftUI Mounted Artifact Reactor: compiles imported `dotwork/brushwork`, `dotwork/skin`,
/// `custom/lottie`, and any `runtime: "portable-gpu"` custom engine child mounts for affected
/// `target swiftui` canvases whenever a `.pc` file, engine source, or painting asset changes.
struct SwiftUiMountReactor;

impl WorkspaceReactor for SwiftUiMountReactor {
    fn id(&self) -> &str {
        TARGET_SWIFTUI
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths.iter().any(|p| {
            (p.starts_with("pc/") && p.ends_with(".pc"))
                || p.starts_with("engines/")
                || p == "assets/book.json"
                || (p.starts_with("assets/paintings/") && p.ends_with(".json"))
        })
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        let engine_or_asset_changed = changed_paths.iter().any(|p| {
            p.starts_with("engines/")
                || p == "assets/book.json"
                || (p.starts_with("assets/paintings/") && p.ends_with(".json"))
        });
        let mut rels = changed_pc_rel_paths(changed_paths);
        if engine_or_asset_changed {
            for rel in ctx.workspace.text_map_under("pc/").keys() {
                if rel.ends_with(".pc") && !rels.contains(rel) {
                    rels.push(rel.clone());
                }
            }
            rels.sort();
        }
        if rels.is_empty() {
            return;
        }

        let mut candidate_swiftui_entries = Vec::new();
        for entry in ctx
            .pc_entries
            .iter()
            .filter(|e| e.active && is_swiftui_target(&e.target))
        {
            if !candidate_swiftui_entries.contains(&entry.path) {
                candidate_swiftui_entries.push(entry.path.clone());
            }
        }
        for entry in ctx.pc_entries.iter() {
            if is_swiftui_target(&entry.target) && !candidate_swiftui_entries.contains(&entry.path) {
                candidate_swiftui_entries.push(entry.path.clone());
            }
        }
        if candidate_swiftui_entries.is_empty() {
            return;
        }

        let mem = pc_loader_from_workspace(ctx.workspace);
        let workspace_pc_files = ctx.workspace.text_map_under("pc/");
        let engine_files = ctx.workspace.text_map_under("engines/");

        let mut swiftui_entries = ctx
            .pc_ast_cache
            .affected_entries(&rels, &candidate_swiftui_entries, &mem);
        for canvas in ctx.mount_index.affected_canvases_for_files(&rels) {
            if candidate_swiftui_entries.contains(&canvas) && !swiftui_entries.contains(&canvas) {
                swiftui_entries.push(canvas);
            }
        }
        if swiftui_entries.is_empty() {
            return;
        }

        let asset_files = ctx.workspace.bytes_map_under("assets/");
        let mounted_updated = compile_mounted_artifacts_for_canvases_with_assets(
            &mem,
            &swiftui_entries,
            &rels,
            ctx.pc_ast_cache,
            &BTreeMap::new(),
            &engine_files,
            if asset_files.is_empty() {
                None
            } else {
                Some(&asset_files)
            },
            &workspace_pc_files,
            ctx.project_root,
            Some(ctx.mount_index),
        );
        if !mounted_updated.is_empty() {
            for (k, v) in mounted_updated {
                report.mounted_artifacts_updated.insert(k, v);
            }
            report.hot_reloaded = true;
            report.outputs.insert(
                self.id().to_string(),
                json!({
                    "affectedCanvases": swiftui_entries.len(),
                    "mountedArtifactsUpdated": report.mounted_artifacts_updated.len(),
                }),
            );
            // Update any already-emitted `pc_updated` event payload so subscribers see the
            // newly compiled SwiftUI child artifacts atomically!
            for ev in &mut report.events {
                if ev.event_type == "pc_updated" {
                    if let Some(obj) = ev.payload.as_object_mut() {
                        obj.insert("hotReloaded".to_string(), Value::Bool(true));
                        obj.insert(
                            "mountedArtifactsUpdated".to_string(),
                            json!(report.mounted_artifacts_updated),
                        );
                    }
                }
            }
        }
    }
}

struct HtmlReactor;

impl WorkspaceReactor for HtmlReactor {
    fn id(&self) -> &str {
        TARGET_HTML
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths.iter().any(|p| {
            (p.starts_with("pc/") && p.ends_with(".pc"))
                || (p.starts_with("engines/") && p.ends_with("schema.json"))
        })
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        let schema_changed = changed_paths
            .iter()
            .any(|p| p.starts_with("engines/") && p.ends_with("schema.json"));
        let mut rels = changed_pc_rel_paths(changed_paths);
        if schema_changed {
            for rel in ctx.workspace.text_map_under("pc/").keys() {
                if rel.ends_with(".pc") && !rels.contains(rel) {
                    rels.push(rel.clone());
                }
            }
            rels.sort();
        }
        let mem = pc_loader_from_workspace(ctx.workspace);
        let workspace_pc_files = ctx.workspace.text_map_under("pc/");
        let engine_files = ctx.workspace.text_map_under("engines/");

        let mut candidate_html_entries = Vec::new();
        let mut primary_target = TARGET_ANY.to_string();

        // Prioritize the active HTML canvas first so the user's visible artboard diffs first.
        for entry in ctx
            .pc_entries
            .iter()
            .filter(|e| e.active && is_html_target(&e.target))
        {
            if !candidate_html_entries.contains(&entry.path) {
                candidate_html_entries.push(entry.path.clone());
            }
        }
        for rel in &rels {
            let target = ctx
                .pc_entries
                .iter()
                .find(|e| e.path == *rel)
                .map(|e| e.target.as_str())
                .unwrap_or(TARGET_ANY);
            if is_token_only_target(&primary_target) && !is_token_only_target(target) {
                primary_target = target.to_string();
            }
            if is_html_target(target) && !candidate_html_entries.contains(rel) {
                candidate_html_entries.push(rel.clone());
            }
        }
        for entry in ctx.pc_entries.iter() {
            if is_html_target(&entry.target) && !candidate_html_entries.contains(&entry.path) {
                candidate_html_entries.push(entry.path.clone());
            }
        }
        // Dependency-pruned fan-out: ONLY re-lower & diff `target html` canvases that are
        // directly edited, transitively import one of `rels`, or mount an indexed child
        // artifact whose transitive closure intersects `rels`!
        let mut html_entries = ctx
            .pc_ast_cache
            .affected_entries(&rels, &candidate_html_entries, &mem);
        for canvas in ctx.mount_index.affected_canvases_for_files(&rels) {
            if !html_entries.contains(&canvas) {
                html_entries.push(canvas);
            }
        }

        let batch = lower_and_diff_html_entries(
            &mem,
            &html_entries,
            ctx.html_cache,
            ctx.pc_ast_cache,
        );
        let mounted_updated = compile_mounted_artifacts_for_canvases(
            &mem,
            &html_entries,
            &rels,
            ctx.pc_ast_cache,
            &BTreeMap::new(),
            &engine_files,
            &workspace_pc_files,
            ctx.project_root,
            Some(ctx.mount_index),
        );
        if !mounted_updated.is_empty() {
            report.mounted_artifacts_updated = mounted_updated;
            report.hot_reloaded = true;
        }
        if !batch.html_outputs_by_canvas.is_empty() || !batch.html_patches_by_canvas.is_empty() {
            let first_canvas = batch
                .html_patches_by_canvas
                .keys()
                .next()
                .or_else(|| batch.html_outputs_by_canvas.keys().next());
            if let Some(first_canvas) = first_canvas {
                report.outputs.insert(
                    self.id().to_string(),
                    json!({
                        "canvas": first_canvas,
                        "patchCount": batch.html_patches_by_canvas.get(first_canvas.as_str()).map_or(0, Vec::len),
                        "affectedCanvases": html_entries.len(),
                        "mountedArtifactsUpdated": report.mounted_artifacts_updated.len(),
                    }),
                );
            }
            report.html_output = batch.html_output;
            report.html_outputs_by_canvas = batch.html_outputs_by_canvas;
            report.html_patches = batch.html_patches;
            report.html_patches_by_canvas = batch.html_patches_by_canvas;
            report.live_envelopes = batch.live_envelopes;
            if report.nodes.is_none() {
                report.nodes = batch.nodes;
            }
            report.hot_reloaded = true;
        }

        // Also emit a per-file live CSS envelope for any directly edited pure Token File (`target any`),
        // e.g. `tokens.pc`, so self-hosting Studio & live apps replace `tokens.pc.css` atomically.
        for rel in &rels {
            let is_already_emitted = report.live_envelopes.iter().any(|e| e.file == *rel);
            if !is_already_emitted {
                if let Ok(graph) = paperclip::PcGraph::load_cached(rel, &mem, ctx.pc_ast_cache) {
                    let preview_opts = paperclip_html::HtmlLowerOptions {
                        preview_mode: true,
                        ..paperclip_html::HtmlLowerOptions::default()
                    };
                    if let Ok(tok_out) = paperclip_html::lower_html_css_with_options(&graph, &preview_opts) {
                        let rendered_css = paperclip_html::render_output_css(&tok_out);
                        let live_css = paperclip_html::sanitize_live_css(&rendered_css);
                        if !live_css.trim().is_empty() {
                            let sh = paperclip::live::content_hash_hex(live_css.as_bytes());
                            report.live_envelopes.push(paperclip::live::LivePatchEnvelope {
                                protocol_version: paperclip::live::LIVE_PROTOCOL_VERSION,
                                target: TARGET_HTML.to_string(),
                                file: rel.clone(),
                                base_rev: 0,
                                rev: ctx.rev.max(1),
                                actor_id: Some("dotwork-server".to_string()),
                                tier: paperclip::live::PatchTier::StyleOnly,
                                structural_fingerprint: String::new(),
                                style_hash: sh,
                                style_payload: Some(live_css),
                                artifacts: BTreeMap::new(),
                                ok: true,
                                error: None,
                                diagnostics: Vec::new(),
                            });
                        }
                    }
                }
            }
        }

        // Stamp monotonic session rev on all live envelopes
        for env in &mut report.live_envelopes {
            env.rev = ctx.rev.max(1);
        }

        if let Some(first_rel) = rels.first() {
            let target = ctx
                .pc_entries
                .iter()
                .find(|e| e.path == *first_rel)
                .map(|e| e.target.clone())
                .unwrap_or(primary_target);
            report.events.push(ReactorEvent {
                event_type: "pc_updated".to_string(),
                payload: json!({
                    "path": first_rel,
                    "target": target,
                    "hotReloaded": report.hot_reloaded,
                    "diagnostics": report.pc_diagnostics,
                    "htmlOutput": report.html_output,
                    "htmlOutputsByCanvas": report.html_outputs_by_canvas,
                    "htmlPatches": if report.html_patches_by_canvas.is_empty() {
                        json!(report.html_patches)
                    } else {
                        Value::Null
                    },
                    "htmlPatchesByCanvas": report.html_patches_by_canvas,
                    "mountedArtifactsUpdated": report.mounted_artifacts_updated,
                    "liveEnvelopes": report.live_envelopes,
                    "rev": ctx.rev,
                }),
            });
        }
    }
}

/// Brushwork Engine Reactor: re-lowers `assets/book.json` (preserving sampled paintings!)
/// whenever a `target dotwork/brushwork` or pure Token File changes directly.
struct BrushworkReactor;

impl WorkspaceReactor for BrushworkReactor {
    fn id(&self) -> &str {
        TARGET_BRUSHWORK
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        // If `assets/book.json` was ALREADY written explicitly (e.g. by BrushworkSynthesizer or
        // Undo/Redo restoring the exact checkpointed `book.json`), don't clobber it!
        if changed_paths.iter().any(|p| p == "assets/book.json") {
            return false;
        }
        changed_paths
            .iter()
            .any(|p| p.starts_with("pc/") && p.ends_with(".pc"))
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        // On Undo/Redo/Restore, `WorkspaceDocumentStore` already restored the exact checkpointed
        // `assets/book.json` blob from `BlobStore` — never overwrite it by re-lowering!
        if ctx.reason != WorkspaceChangeReason::Commit {
            return;
        }
        let rels = changed_pc_rel_paths(changed_paths);
        let mem = pc_loader_from_workspace(ctx.workspace);

        // Candidate Books: directly-changed Brushwork files plus every Brushwork entry whose
        // (transitive) import graph contains a changed `.pc` — so editing a shared component
        // library or theme token file re-lowers the importing Book.
        let mut direct = Vec::new();
        let mut include_all = false;
        for rel in &rels {
            let target = ctx
                .pc_entries
                .iter()
                .find(|e| e.path == *rel)
                .map(|e| e.target.as_str())
                .unwrap_or(TARGET_ANY);
            if is_brushwork_target(target) {
                if !direct.contains(rel) {
                    direct.push(rel.clone());
                }
            } else if is_token_only_target(target) {
                include_all = true;
            }
        }
        let all_brushwork: Vec<(String, bool)> = ctx
            .pc_entries
            .iter()
            .filter(|e| is_brushwork_target(&e.target))
            .map(|e| (e.path.clone(), e.active))
            .collect();
        let changed_norm: Vec<String> = rels.iter().map(|r| paperclip::semantic::normalize_path(r)).collect();
        let mut dependents = Vec::new();
        for (path, _) in &all_brushwork {
            if direct.contains(path) {
                continue;
            }
            if let Ok(graph) = paperclip::PcGraph::load_cached(path, &mem, ctx.pc_ast_cache) {
                if changed_norm.iter().any(|c| graph.documents.contains_key(c)) {
                    dependents.push(path.clone());
                }
            }
        }
        let mut brushwork_entries: Vec<String> = direct.clone();
        brushwork_entries.extend(dependents);
        if include_all && brushwork_entries.is_empty() {
            brushwork_entries = all_brushwork.iter().map(|(p, _)| p.clone()).collect();
        }
        // Single `assets/book.json`: prefer the active entry, then directly-edited files, then
        // dependents; the first candidate that lowers to a non-empty Book wins so an unrelated
        // (or Book-less library) entry never clobbers it.
        let is_active =
            |p: &String| all_brushwork.iter().any(|(path, active)| path == p && *active);
        brushwork_entries.sort_by_key(|p| (!is_active(p), !direct.contains(p)));

        for bw_path in brushwork_entries {
            if let Ok(graph) = paperclip::PcGraph::load_cached(&bw_path, &mem, ctx.pc_ast_cache) {
                if let Ok(book) = dotwork_paperclip::lower_book_with_paintings(
                    &graph,
                    None,
                    &serde_json::Map::new(),
                ) {
                    if !book.scenes.is_empty() {
                        // Fill sampled paintings, calibrated `look` / `changes`, multiplane
                        // `backplates`, `layeredManifest`, and `editGroup` links the source
                        // doesn't author, so hot-reloads never drop linked assets.
                        let mut merged_json = serde_json::from_str::<Value>(&book.to_json())
                            .unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
                        crate::brushwork_assets::hydrate(&mut merged_json, &*ctx.workspace);
                        let serialized = serde_json::to_vec(&merged_json)
                            .unwrap_or_else(|_| book.to_json().into_bytes());
                        let attach = ctx.reason == WorkspaceChangeReason::Commit;
                        let _ = ctx.workspace.put_derived_blob(
                            "assets/book.json",
                            &serialized,
                            Some("application/json"),
                            attach,
                        );
                        report.inferred_engine = Some("particle".to_string());
                        report.hot_reloaded = true;
                        report.outputs.insert(
                            self.id().to_string(),
                            json!({
                                "source": bw_path,
                                "asset": "assets/book.json",
                                "sceneCount": book.scenes.len(),
                            }),
                        );
                        break;
                    }
                }
            }
        }
    }
}

/// WGSL Skin Reactor: syncs shared Token File color variables onto active WGSL Skin parameters.
struct SkinTokenReactor;

impl WorkspaceReactor for SkinTokenReactor {
    fn id(&self) -> &str {
        TARGET_SKIN
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths
            .iter()
            .any(|p| p.starts_with("pc/") && p.ends_with(".pc"))
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        if ctx.current_engine != Some("render-module") {
            return;
        }
        let rels = changed_pc_rel_paths(changed_paths);
        let mem = pc_loader_from_workspace(ctx.workspace);
        let token_rels: Vec<String> = rels
            .into_iter()
            .filter(|rel| {
                is_token_only_target(
                    ctx.pc_entries
                        .iter()
                        .find(|e| e.path == *rel)
                        .map(|e| e.target.as_str())
                        .unwrap_or(TARGET_ANY),
                )
            })
            .collect();
        if token_rels.is_empty() {
            return;
        }
        let active_entry = ctx
            .pc_entries
            .iter()
            .find(|e| e.active && !is_token_only_target(&e.target))
            .or_else(|| ctx.pc_entries.iter().find(|e| !is_token_only_target(&e.target)))
            .map(|e| e.path.clone());
        let active_iface = active_entry
            .as_deref()
            .and_then(|ep| paperclip::PcGraph::load_cached(ep, &mem, ctx.pc_ast_cache).ok())
            .and_then(|g| paperclip::infer_graph_interface(&g).ok());

        for rel in token_rels {
            if let Ok(graph) = paperclip::PcGraph::load_cached(&rel, &mem, ctx.pc_ast_cache) {
                let tokens = graph.collect_visible_tokens(&rel);
                for (k, expr) in tokens {
                    let resolved_val = paperclip::expr_to_json_value(&expr);
                    let leaf = k.rsplit('-').next().unwrap_or(k.as_str());
                    if let Some(ref iface) = active_iface {
                        let mut matched = false;
                        for lookup in [k.as_str(), leaf] {
                            if let Some(deps) = iface.token_dependents.get(lookup) {
                                for dep in deps {
                                    if dep.target_kind == "prop" {
                                        report
                                            .skin_param_updates
                                            .insert(dep.target_name.clone(), resolved_val.clone());
                                        report.hot_reloaded = true;
                                        matched = true;
                                    }
                                }
                            }
                        }
                        if !matched {
                            // Also match any component prop whose bare name equals the token leaf
                            for comp in &iface.components {
                                for prop in &comp.props {
                                    if prop.name == leaf || prop.id == k {
                                        report
                                            .skin_param_updates
                                            .insert(prop.id.clone(), resolved_val.clone());
                                        report.hot_reloaded = true;
                                    }
                                }
                            }
                        }
                    } else if let Some(hex) = expr.as_str_like() {
                        report
                            .skin_param_updates
                            .insert(leaf.to_string(), Value::String(hex.to_string()));
                        report.hot_reloaded = true;
                    }
                }
            }
        }
    }
}

/// JavaScript / TypeScript Reactor: automatically bundles modified `code/*` modules to ESM
/// on edits AND Undo/Redo, broadcasting live diagnostics + hot-reload events!
struct CodeBundlerReactor;

impl WorkspaceReactor for CodeBundlerReactor {
    fn id(&self) -> &str {
        "code-bundler"
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths.iter().any(|p| p.starts_with("code/"))
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        let all_code = ctx.workspace.text_map_under("code/");
        for full in changed_paths {
            let Some(rel) = full.strip_prefix("code/") else {
                continue;
            };
            if !all_code.contains_key(rel) {
                report.events.push(ReactorEvent {
                    event_type: "code_updated".to_string(),
                    payload: json!({
                        "path": rel,
                        "deleted": true,
                        "bundleOk": true,
                        "diagnostics": [],
                        "rev": ctx.rev,
                    }),
                });
                report.hot_reloaded = true;
                continue;
            }
            let bundle = bundle_code_entry(&all_code, rel, BundleTarget::WebEsm);
            if !bundle.ok {
                report.bundle_ok = false;
            }
            report.bundler = Some(bundle.bundler.clone());
            report.code_diagnostics.extend(bundle.diagnostics.clone());
            report.events.push(ReactorEvent {
                event_type: "code_updated".to_string(),
                payload: json!({
                    "path": rel,
                    "bundleOk": bundle.ok,
                    "diagnostics": bundle.diagnostics,
                    "rev": ctx.rev,
                }),
            });
            report.hot_reloaded = true;
        }
    }
}

/// Custom Project Engine Reactor: bundles modified `engines/*` scripts and broadcasts reloads.
struct CustomEngineReactor;

impl WorkspaceReactor for CustomEngineReactor {
    fn id(&self) -> &str {
        "custom-engine"
    }

    fn interests(&self, changed_paths: &[String]) -> bool {
        changed_paths.iter().any(|p| p.starts_with("engines/"))
    }

    fn react(
        &self,
        ctx: &mut ReactorContext<'_>,
        changed_paths: &[String],
        report: &mut ReactorReport,
    ) {
        let all_engines = ctx.workspace.text_map_under("engines/");
        for full in changed_paths {
            let Some(rel) = full.strip_prefix("engines/") else {
                continue;
            };
            let is_schema = rel.ends_with("schema.json");
            let folder = rel.split('/').next().unwrap_or("");
            let folder_entry = if !folder.is_empty() {
                ["engine.ts", "engine.tsx", "engine.js", "engine.mjs"]
                    .iter()
                    .map(|name| format!("{folder}/{name}"))
                    .find(|cand| all_engines.contains_key(cand))
            } else {
                None
            };
            let is_script = rel.ends_with(".ts") || rel.ends_with(".tsx") || rel.ends_with(".js");
            let bundle_target = if !is_schema {
                folder_entry.as_deref().or(if is_script { Some(rel) } else { None })
            } else {
                None
            };
            let (bundle_ok, diags) = if let Some(target_entry) = bundle_target {
                if all_engines.contains_key(target_entry) {
                    let b = bundle_code_entry(&all_engines, target_entry, BundleTarget::WebEsm);
                    if !b.ok {
                        report.bundle_ok = false;
                    }
                    report.code_diagnostics.extend(b.diagnostics.clone());
                    (b.ok, b.diagnostics)
                } else {
                    (true, Vec::new())
                }
            } else {
                (true, Vec::new())
            };
            report.events.push(ReactorEvent {
                event_type: "engine_updated".to_string(),
                payload: json!({
                    "path": rel,
                    "entryPath": bundle_target,
                    "schemaUpdated": is_schema,
                    "bundleOk": bundle_ok,
                    "diagnostics": diags,
                    "rev": ctx.rev,
                }),
            });
            report.hot_reloaded = true;
        }
    }
}

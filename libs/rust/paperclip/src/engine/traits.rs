//! Common Rust trait and registry for Paperclip rendering engines.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::{
    ast::{expr_to_json_value, ChildNode, ElementNode, VariantKind},
    provenance::{StyleModelRegistry, TargetStyleModel},
    AssetResolver, FontConfig, PcGraph, TargetSchema, TargetSchemaRegistry,
};
use serde_json::Value;

use crate::engine::generic::lower_generic_json;
use crate::engine::protocol::{
    ArtifactKey, CompiledMountArtifact, EngineCapabilities, EngineCompileOutput, MountInterface,
    MountParamSpec, MountVariantSpec,
};

/// Optional host-supplied compilation context passed uniformly to any [`PaperclipTargetEngine`].
/// Eliminates target-specific branching (e.g. `if target_id == "html"`) in server orchestration.
#[derive(Default)]
pub struct EngineCompileContext<'a> {
    pub asset_resolver: Option<&'a dyn AssetResolver>,
    pub extra_fonts: &'a [FontConfig],
    pub global_styles: &'a [String],
    pub schema_registry: Option<&'a TargetSchemaRegistry>,
}

/// Trait implemented by every Paperclip target output engine
/// (`paperclip-html`, `dotwork-paperclip`, or custom renderers).
pub trait PaperclipTargetEngine: Send + Sync {
    fn target_id(&self) -> &str;
    fn schema(&self) -> TargetSchema;
    fn capabilities(&self) -> EngineCapabilities;
    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String>;

    /// Context-aware compilation (asset resolver, fonts, global styles). Defaults to [`Self::compile`].
    fn compile_with_context(
        &self,
        graph: &PcGraph,
        _ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        self.compile(graph)
    }

    /// Child-owned mount interface describing how parent targets pass params/variants to `component`.
    /// Defaults to reading `PropDecl.constraints` and `VariantDecl`s from the Paperclip AST.
    fn mount_interface(
        &self,
        graph: &PcGraph,
        component: &str,
    ) -> Result<MountInterface, String> {
        default_mount_interface(graph, component)
    }

    /// Optional target-owned [`TargetStyleModel`] providing platform baseline defaults,
    /// inheritance propagation rules, and shorthand maps for computed property inspection.
    fn style_model(&self) -> Option<Arc<dyn TargetStyleModel>> {
        None
    }
}

/// Default engine-neutral [`MountInterface`] extractor built directly from `crate::ast`.
pub fn default_mount_interface(
    graph: &PcGraph,
    component_name: &str,
) -> Result<MountInterface, String> {
    let doc = graph.entry_doc()?;
    let target_id = doc.effective_target().to_string();
    let comp = doc
        .components
        .iter()
        .find(|c| c.name == component_name)
        .or_else(|| doc.components.iter().find(|c| c.is_public))
        .or_else(|| doc.components.first())
        .ok_or_else(|| format!("component `{component_name}` not found in `{}`", graph.entry))?;

    let mut params = Vec::new();
    for (ns, p) in comp.all_props() {
        let name = match ns {
            Some(ns_name) => format!("{ns_name}.{}", p.name),
            None => p.name.clone(),
        };
        let bind = p
            .constraint("bind")
            .and_then(|e| e.as_str_like())
            .map(ToOwned::to_owned);
        let default = p.default.as_ref().map(|e| {
            let resolved = graph.resolve_expr(&graph.entry, e);
            expr_to_json_value(&resolved)
        });
        let param_type = p
            .prop_type
            .clone()
            .unwrap_or_else(|| infer_param_type_str(default.as_ref()));
        let mut constraints = BTreeMap::new();
        for c in &p.constraints {
            let resolved = graph.resolve_expr(&graph.entry, &c.value);
            constraints.insert(c.name.clone(), expr_to_json_value(&resolved));
        }
        params.push(MountParamSpec {
            name,
            bind,
            param_type,
            default,
            constraints,
        });
    }

    let mut variants = Vec::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => variants.push(MountVariantSpec {
                name: name.clone(),
                states: Vec::new(),
                initial: None,
            }),
            VariantKind::Exclusive {
                group,
                states,
                initial,
                ..
            } => variants.push(MountVariantSpec {
                name: group.clone(),
                states: states.clone(),
                initial: Some(initial.clone()),
            }),
        }
    }

    Ok(MountInterface {
        target_id,
        component_name: comp.name.clone(),
        sizing: None,
        params,
        variants,
        scenes: Vec::new(),
    })
}

fn infer_param_type_str(default: Option<&Value>) -> String {
    match default {
        Some(Value::Number(_)) => "number".to_string(),
        Some(Value::Bool(_)) => "bool".to_string(),
        Some(Value::String(s)) if s.starts_with('#') => "color".to_string(),
        _ => "string".to_string(),
    }
}

fn hash_artifact_docs(graph: &PcGraph, entry: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(entry.as_bytes());
    for (file, doc) in &graph.documents {
        feed(file.as_bytes());
        feed(crate::serialize_document(doc).as_bytes());
    }
    format!("{h:016x}")
}

fn collect_cross_target_refs_in_el(
    graph: &PcGraph,
    from_file: &str,
    entry_target: &str,
    el: &ElementNode,
    out: &mut BTreeSet<(String, String)>,
) {
    if let Some((target_file, target_comp)) =
        graph.resolve_component(from_file, el.namespace.as_deref(), &el.tag)
    {
        if let Some(target_doc) = graph.documents.get(&target_file) {
            let child_target = target_doc.effective_target();
            if child_target != "any" && child_target != entry_target {
                out.insert((target_file, target_comp.name.clone()));
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(child_el) => {
                collect_cross_target_refs_in_el(graph, from_file, entry_target, child_el, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for c in children {
                    if let ChildNode::Element(cel) = c {
                        collect_cross_target_refs_in_el(graph, from_file, entry_target, cel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn collect_cross_target_refs(graph: &PcGraph, entry_target: &str) -> BTreeSet<(String, String)> {
    let mut refs = BTreeSet::new();
    for (file, doc) in &graph.documents {
        if doc.effective_target() != entry_target {
            continue;
        }
        for comp in &doc.components {
            if let Some(ref render) = comp.render {
                collect_cross_target_refs_in_el(graph, file, entry_target, render, &mut refs);
            }
        }
        for frame in &doc.frames {
            collect_cross_target_refs_in_el(graph, file, entry_target, frame, &mut refs);
        }
    }
    refs
}

fn build_token_matrix(graph: &PcGraph) -> BTreeMap<String, BTreeMap<String, Value>> {
    let mut matrix = BTreeMap::new();
    let empty = BTreeSet::new();
    let base: BTreeMap<String, Value> = graph
        .collect_canonical_tokens_for_variants(&empty)
        .into_iter()
        .map(|(k, expr)| (k, expr_to_json_value(&expr)))
        .collect();
    if !base.is_empty() {
        matrix.insert(String::new(), base);
    }
    for (display_name, owner_file, dv) in graph.collect_visible_doc_variants(&graph.entry) {
        let segs: Vec<String> = display_name.split('.').map(ToOwned::to_owned).collect();
        let ns_prefix = if segs.len() > 1 {
            // Strip import alias when owner_file != entry
            let start = if owner_file != graph.entry { 1 } else { 0 };
            if segs.len() > start + 1 {
                &segs[start..segs.len() - 1]
            } else {
                &[]
            }
        } else {
            &[]
        };
        let canonical_id = graph.canonical_doc_variant_id(&owner_file, ns_prefix, &dv.name);
        let mut active = BTreeSet::new();
        active.insert(canonical_id.clone());
        let resolved: BTreeMap<String, Value> = graph
            .collect_canonical_tokens_for_variants(&active)
            .into_iter()
            .map(|(k, expr)| (k, expr_to_json_value(&expr)))
            .collect();
        if !resolved.is_empty() {
            matrix.insert(canonical_id, resolved);
        }
    }
    matrix
}

/// Unified target-agnostic registry of Paperclip target engines + JSON-only custom schemas.
#[derive(Default)]
pub struct EngineRegistry {
    engines: BTreeMap<String, Box<dyn PaperclipTargetEngine>>,
    json_schemas: BTreeMap<String, TargetSchema>,
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, engine: Box<dyn PaperclipTargetEngine>) {
        let id = engine.target_id().to_string();
        self.json_schemas.remove(&id);
        self.engines.insert(id, engine);
    }

    /// Register a zero-Rust custom renderer via its [`TargetSchema`] JSON; graphs targeting it
    /// compile through [`lower_generic_json`].
    pub fn register_json_schema(&mut self, json: &str) -> Result<(), String> {
        let schema: TargetSchema =
            serde_json::from_str(json).map_err(|e| format!("invalid TargetSchema JSON: {e}"))?;
        self.json_schemas.insert(schema.id.clone(), schema);
        Ok(())
    }

    pub fn capabilities_list(&self) -> Vec<EngineCapabilities> {
        let mut out: Vec<EngineCapabilities> =
            self.engines.values().map(|e| e.capabilities()).collect();
        for schema in self.json_schemas.values() {
            out.push(EngineCapabilities {
                target_id: schema.id.clone(),
                label: schema.label.clone(),
                supports_node_rects: true,
                supports_computed_props: true,
                supports_variants: true,
                supports_multi_surface: true,
                composition: Some(super::EngineCompositionCapabilities {
                    mountable: schema.mountable,
                    accepts_child_targets: Vec::new(),
                    intrinsic_aspect: None,
                }),
                ..EngineCapabilities::default()
            });
        }
        out
    }

    pub fn schema_registry(&self) -> TargetSchemaRegistry {
        let mut reg = TargetSchemaRegistry::new();
        for engine in self.engines.values() {
            reg.register(engine.schema());
        }
        for schema in self.json_schemas.values() {
            reg.register(schema.clone());
        }
        reg
    }

    pub fn style_model_registry(&self) -> StyleModelRegistry {
        let mut reg = StyleModelRegistry::new();
        for engine in self.engines.values() {
            if let Some(model) = engine.style_model() {
                reg.register(model);
            }
        }
        reg
    }

    /// Compile any `.pc` graph using its matching registered engine, falling back to
    /// [`lower_generic_json`] for custom/JSON-registered targets.
    pub fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        self.compile_with_context(graph, &EngineCompileContext::default())
    }

    /// Context-aware compilation for any `.pc` graph.
    pub fn compile_with_context(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        let doc = graph.entry_doc()?;
        let target = doc.effective_target();
        if let Some(engine) = self.engines.get(target) {
            if ctx.schema_registry.is_some() {
                engine.compile_with_context(graph, ctx)
            } else {
                let owned_schemas = self.schema_registry();
                let enriched = EngineCompileContext {
                    asset_resolver: ctx.asset_resolver,
                    extra_fonts: ctx.extra_fonts,
                    global_styles: ctx.global_styles,
                    schema_registry: Some(&owned_schemas),
                };
                engine.compile_with_context(graph, &enriched)
            }
        } else {
            lower_generic_json(graph)
        }
    }

    /// Extract the child-owned [`MountInterface`] for `component` in `graph`.
    pub fn mount_interface(
        &self,
        graph: &PcGraph,
        component: &str,
    ) -> Result<MountInterface, String> {
        let doc = graph.entry_doc()?;
        let target = doc.effective_target();
        if let Some(engine) = self.engines.get(target) {
            engine.mount_interface(graph, component)
        } else {
            default_mount_interface(graph, component)
        }
    }

    /// Recursively compile `graph` and every cross-target child component it mounts (when the
    /// entry engine advertises `capabilities.supports_child_mounts`).
    ///
    /// A failing child artifact records per-mount diagnostics/error without failing the parent.
    pub fn compile_with_mounts(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        let mut visited = BTreeSet::new();
        visited.insert(graph.entry.clone());
        self.compile_with_mounts_inner(graph, ctx, &mut visited)
    }

    fn compile_with_mounts_inner(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
        visited: &mut BTreeSet<String>,
    ) -> Result<EngineCompileOutput, String> {
        let owned_schemas;
        let schema_reg = match ctx.schema_registry {
            Some(r) => r,
            None => {
                owned_schemas = self.schema_registry();
                &owned_schemas
            }
        };
        let enriched_ctx = EngineCompileContext {
            asset_resolver: ctx.asset_resolver,
            extra_fonts: ctx.extra_fonts,
            global_styles: ctx.global_styles,
            schema_registry: Some(schema_reg),
        };
        let mut out = self.compile_with_context(graph, &enriched_ctx)?;
        if !out.capabilities.supports_child_mounts {
            return Ok(out);
        }

        let refs = collect_cross_target_refs(graph, &out.target_id);
        for (child_file, comp_name) in refs {
            if !visited.insert(format!("{child_file}::{comp_name}")) {
                continue;
            }
            let child_graph = PcGraph {
                entry: child_file.clone(),
                documents: graph.documents.clone(),
                resolved_imports: graph.resolved_imports.clone(),
                resolved_import_targets: graph.resolved_import_targets.clone(),
                file_packages: graph.file_packages.clone(),
                file_module_ids: graph.file_module_ids.clone(),
            };
            let content_hash = hash_artifact_docs(&child_graph, &child_file);
            let artifact_key = ArtifactKey {
                source_file: child_file.clone(),
                component_name: comp_name.clone(),
                content_hash,
            };
            let lookup = artifact_key.lookup_key();
            let diags = crate::validate_graph(&child_graph, &schema_reg);
            let token_matrix = build_token_matrix(&child_graph);
            let child_target = child_graph
                .entry_doc()
                .map(|d| d.effective_target().to_string())
                .unwrap_or_else(|_| "unknown".to_string());
            let interface = self
                .mount_interface(&child_graph, &comp_name)
                .unwrap_or_else(|_| MountInterface {
                    target_id: child_target.clone(),
                    component_name: comp_name.clone(),
                    ..MountInterface::default()
                });

            match self.compile_with_mounts_inner(&child_graph, ctx, visited) {
                Ok(child_out) => {
                    let nested = child_out.mounted_artifacts;
                    out.mounted_artifacts.insert(
                        lookup,
                        CompiledMountArtifact {
                            artifact_key,
                            target_id: child_out.target_id,
                            capabilities: child_out.capabilities,
                            nodes: child_out.nodes,
                            payload: child_out.payload,
                            interface,
                            token_matrix,
                            diagnostics: diags,
                            error: None,
                            read_only: false,
                        },
                    );
                    out.mounted_artifacts.extend(nested);
                }
                Err(err) => {
                    out.mounted_artifacts.insert(
                        lookup,
                        CompiledMountArtifact {
                            artifact_key,
                            target_id: child_target.clone(),
                            capabilities: EngineCapabilities {
                                target_id: child_target,
                                label: comp_name.clone(),
                                ..EngineCapabilities::default()
                            },
                            nodes: Vec::new(),
                            payload: Value::Null,
                            interface,
                            token_matrix,
                            diagnostics: diags,
                            error: Some(err),
                            read_only: false,
                        },
                    );
                }
            }
        }
        Ok(out)
    }
}

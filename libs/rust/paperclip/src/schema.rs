//! Pluggable Target Schema registry and multi-altitude `.pc` validator + linter.
//!
//! Validates across every altitude so Studio, CLI, and MCP agents get crisp, actionable
//! diagnostics before runtime:
//! - **Syntax** (`parse_document` / `parse_document_streaming`)
//! - **Target** (pure token files, unknown targets, cross-target style/trigger/mount incompatibility)
//! - **Graph** (unresolved imports/components/mixins/tokens — both `var(...)` and modern bare `ns.tok`, cyclic component graphs)
//! - **Component** (duplicate components/slots, empty render, unknown slots on `insert`, invalid exclusive variant values, unknown props/args)
//! - **Style** (undeclared variant combos)
//! - **Lint** (unused imports, legacy `var(...)` syntax hints)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::PcGraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticAltitude {
    Syntax,
    Target,
    #[default]
    Graph,
    Component,
    Style,
    Lint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    #[serde(default)]
    pub altitude: DiagnosticAltitude,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementSchema {
    pub tag: String,
    #[serde(default)]
    pub description: String,
    /// Allowed argument keys on `Tag(k: v)`. Empty means any key is permitted unless `strict_args` is true.
    #[serde(default)]
    pub allowed_args: Vec<String>,
    #[serde(default)]
    pub strict_args: bool,
    /// Allowed `style { k: v }` keys (empty = open/unconstrained).
    #[serde(default)]
    pub allowed_styles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerSchema {
    pub kind: String,
    pub example: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSchema {
    pub id: String,
    pub label: String,
    pub description: String,
    #[serde(default)]
    pub allow_unknown_elements: bool,
    /// Whether this target can mount components authored for a different target engine.
    #[serde(default)]
    pub supports_child_mounts: bool,
    #[serde(default)]
    pub elements: Vec<ElementSchema>,
    #[serde(default)]
    pub triggers: Vec<TriggerSchema>,
}

#[derive(Debug, Clone, Default)]
pub struct TargetSchemaRegistry {
    schemas: BTreeMap<String, TargetSchema>,
}

impl TargetSchemaRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, schema: TargetSchema) {
        self.schemas.insert(schema.id.clone(), schema);
    }

    pub fn register_json(&mut self, json: &str) -> Result<(), String> {
        let schema: TargetSchema =
            serde_json::from_str(json).map_err(|e| format!("invalid TargetSchema JSON: {e}"))?;
        self.register(schema);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&TargetSchema> {
        self.schemas.get(id)
    }

    pub fn list(&self) -> Vec<&TargetSchema> {
        self.schemas.values().collect()
    }
}

impl ElementSchema {
    pub fn new(tag: &str, description: &str, allowed_args: &[&str], strict_args: bool) -> Self {
        Self {
            tag: tag.to_string(),
            description: description.to_string(),
            allowed_args: allowed_args.iter().map(|s| (*s).to_string()).collect(),
            strict_args,
            allowed_styles: Vec::new(),
        }
    }
}

impl TriggerSchema {
    pub fn new(kind: &str, example: &str, description: &str) -> Self {
        Self {
            kind: kind.to_string(),
            example: example.to_string(),
            description: description.to_string(),
        }
    }
}

/// Validate every loaded document in a [`PcGraph`] across all altitudes.
pub fn validate_graph(graph: &PcGraph, registry: &TargetSchemaRegistry) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (file, doc) in &graph.documents {
        let target = doc.effective_target();
        if target == "any" {
            validate_token_file_purity(file, &doc.styles, &doc.triggers, &doc.namespaces, &mut diags);
            continue;
        }
        let Some(schema) = registry.get(target) else {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Target,
                file: file.clone(),
                line: 1,
                col: 1,
                code: "pc.unknown_target".to_string(),
                message: format!("Unregistered target `{target}` (no schema registered)."),
                hint: Some("Register a TargetSchema for this custom renderer to enable full validation.".to_string()),
            });
            continue;
        };

        let known_prefixes = collect_token_prefixes(doc);
        let mut used_imports = BTreeSet::new();

        for tok in &doc.tokens {
            validate_expr_refs(
                graph,
                file,
                &tok.value,
                tok.span,
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }
        for st in &doc.styles {
            validate_style_block(
                graph,
                file,
                target,
                st,
                &BTreeSet::new(),
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }
        validate_namespace_decls(
            graph,
            file,
            target,
            &doc.namespaces,
            &known_prefixes,
            &mut used_imports,
            &mut diags,
        );

        let mut seen_components = BTreeSet::new();
        for comp in &doc.components {
            if !seen_components.insert(comp.name.clone()) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.duplicate_component".to_string(),
                    message: format!("Duplicate component declaration `{}`.", comp.name),
                    hint: Some("Rename or merge one of the duplicate component definitions.".to_string()),
                });
            }

            for (_, prop) in comp.all_props() {
                if let Some(ref def) = prop.default {
                    validate_expr_refs(
                        graph,
                        file,
                        def,
                        prop.span,
                        &known_prefixes,
                        &mut used_imports,
                        &mut diags,
                    );
                }
                for constraint in &prop.constraints {
                    validate_expr_refs(
                        graph,
                        file,
                        &constraint.value,
                        constraint.span,
                        &known_prefixes,
                        &mut used_imports,
                        &mut diags,
                    );
                }
            }

            validate_component_triggers(graph, file, target, comp, &mut used_imports, &mut diags);
            let declared_variants = collect_declared_variants(comp);

            if let Some(ref render) = comp.render {
                let mut seen_slots = BTreeSet::new();
                collect_and_check_duplicate_slots(file, &comp.name, render, &mut seen_slots, &mut diags);
                validate_element(
                    graph,
                    file,
                    doc,
                    render,
                    schema,
                    &declared_variants,
                    &known_prefixes,
                    &mut used_imports,
                    &mut diags,
                );
            } else {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    altitude: DiagnosticAltitude::Component,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.empty_render".to_string(),
                    message: format!("Component `{}` has no `render` block.", comp.name),
                    hint: Some("Add a `render <element> root { ... }` block so this component renders.".to_string()),
                });
            }
        }

        for frame in &doc.frames {
            validate_element(
                graph,
                file,
                doc,
                frame,
                schema,
                &BTreeSet::new(),
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }

        // Lint: unused imports (only when the file has at least one component/frame/style)
        if !doc.components.is_empty() || !doc.frames.is_empty() || !doc.styles.is_empty() {
            for imp in &doc.imports {
                if !used_imports.contains(&imp.namespace) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Lint,
                        file: file.clone(),
                        line: imp.span.line,
                        col: imp.span.col,
                        code: "pc.unused_import".to_string(),
                        message: format!(
                            "Unused import `{}` from \"{}\".",
                            imp.namespace, imp.path
                        ),
                        hint: Some("Remove the unused import or reference a token, style, or component from it.".to_string()),
                    });
                }
            }
        }
    }

    // Graph altitude: detect cyclic component instantiation across all loaded files
    detect_component_cycles(graph, &mut diags);

    diags
}

fn collect_token_prefixes(doc: &Document) -> BTreeSet<String> {
    let mut prefixes = BTreeSet::new();
    for imp in &doc.imports {
        prefixes.insert(imp.namespace.clone());
    }
    for ns in &doc.namespaces {
        prefixes.insert(ns.name.clone());
    }
    prefixes
}

fn collect_declared_variants(comp: &ComponentDecl) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                set.insert(name.clone());
            }
            VariantKind::Exclusive { states, .. } => {
                for s in states {
                    set.insert(s.clone());
                }
            }
        }
    }
    set
}

fn collect_component_slots(el: &ElementNode, out: &mut BTreeSet<String>) {
    for ch in &el.children {
        match ch {
            ChildNode::Slot { name, children, .. } => {
                out.insert(name.clone());
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_slots(nel, out);
                    }
                }
            }
            ChildNode::Element(cel) => collect_component_slots(cel, out),
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_slots(nel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn collect_and_check_duplicate_slots(
    file: &str,
    comp_name: &str,
    el: &ElementNode,
    seen: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ch in &el.children {
        match ch {
            ChildNode::Slot {
                name,
                children,
                span,
                ..
            } => {
                if !seen.insert(name.clone()) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        code: "pc.duplicate_slot".to_string(),
                        message: format!(
                            "Component `{comp_name}` declares duplicate slot `{name}`."
                        ),
                        hint: Some("Give each slot inside a component a unique name.".to_string()),
                    });
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_and_check_duplicate_slots(file, comp_name, nel, seen, diags);
                    }
                }
            }
            ChildNode::Element(cel) => {
                collect_and_check_duplicate_slots(file, comp_name, cel, seen, diags);
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_and_check_duplicate_slots(file, comp_name, nel, seen, diags);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_element(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    el: &ElementNode,
    schema: &TargetSchema,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let target = doc.effective_target();
    for st in &el.styles {
        validate_style_block(
            graph,
            file,
            target,
            st,
            declared_variants,
            known_prefixes,
            used_imports,
            diags,
        );
    }

    for (_, arg_expr) in &el.args {
        validate_expr_refs(graph, file, arg_expr, el.span, known_prefixes, used_imports, diags);
    }

    if let Some(ref ns) = el.namespace {
        used_imports.insert(ns.clone());
    }

    let resolved_component = graph.resolve_component(file, el.namespace.as_deref(), &el.tag);
    if let Some((target_file, target_comp)) = resolved_component {
        // Cross-target child mount compatibility check
        if let Some(target_doc) = graph.documents.get(&target_file) {
            let child_target = target_doc.effective_target();
            if child_target != "any"
                && child_target != target
                && !schema.supports_child_mounts
            {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Target,
                    file: file.to_string(),
                    line: el.span.line,
                    col: el.span.col,
                    code: "pc.incompatible_child_target".to_string(),
                    message: format!(
                        "Cannot mount `{}` (target `{child_target}`) inside target `{target}`.",
                        target_comp.name
                    ),
                    hint: Some(format!(
                        "Target `{target}` does not support foreign-target child mounts; compose it inside an `html` frame or use a `{target}` component."
                    )),
                });
            }
        }
        validate_component_instance_args(file, el, target_comp, diags);
        validate_component_instance_inserts(file, el, target_comp, diags);
    } else if el.namespace.is_some() {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            code: "pc.unknown_component".to_string(),
            message: format!(
                "Unknown imported component `{}.{}`.",
                el.namespace.as_deref().unwrap_or(""),
                el.tag
            ),
            hint: Some("Check the import alias and ensure the component is marked `public`.".to_string()),
        });
    } else if let Some(elem_schema) = schema.elements.iter().find(|e| e.tag == el.tag) {
        if elem_schema.strict_args {
            for (k, _) in &el.args {
                if !elem_schema.allowed_args.iter().any(|a| a == k) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: el.span.line,
                        col: el.span.col,
                        code: "pc.invalid_arg".to_string(),
                        message: format!(
                            "`{}` in target `{}` does not accept argument `{k}`.",
                            el.tag, schema.id
                        ),
                        hint: Some(format!(
                            "Allowed arguments: {}",
                            elem_schema.allowed_args.join(", ")
                        )),
                    });
                }
            }
        }
    } else if !schema.allow_unknown_elements
        && !doc.components.iter().any(|c| c.name == el.tag)
    {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            code: "pc.unknown_element".to_string(),
            message: format!(
                "Unknown element `{}` for target `{}`.",
                el.tag, schema.id
            ),
            hint: Some(format!(
                "Built-in elements for `{}`: {}",
                schema.id,
                schema
                    .elements
                    .iter()
                    .map(|e| e.tag.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        });
    }

    for ch in &el.children {
        match ch {
            ChildNode::Element(child_el) => {
                validate_element(
                    graph,
                    file,
                    doc,
                    child_el,
                    schema,
                    declared_variants,
                    known_prefixes,
                    used_imports,
                    diags,
                );
            }
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    validate_style_block(
                        graph,
                        file,
                        target,
                        st,
                        declared_variants,
                        known_prefixes,
                        used_imports,
                        diags,
                    );
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        validate_element(
                            graph,
                            file,
                            doc,
                            nel,
                            schema,
                            declared_variants,
                            known_prefixes,
                            used_imports,
                            diags,
                        );
                    }
                }
            }
        }
    }
}

fn validate_component_instance_inserts(
    file: &str,
    el: &ElementNode,
    target_comp: &ComponentDecl,
    diags: &mut Vec<Diagnostic>,
) {
    let mut declared_slots = BTreeSet::new();
    if let Some(ref render) = target_comp.render {
        collect_component_slots(render, &mut declared_slots);
    }
    for ch in &el.children {
        if let ChildNode::Insert { name, span, .. } = ch {
            if !declared_slots.contains(name) {
                let hint = if declared_slots.is_empty() {
                    format!("Component `{}` does not declare any `slot`s.", target_comp.name)
                } else {
                    format!(
                        "Available slots on `{}`: {}",
                        target_comp.name,
                        declared_slots.iter().cloned().collect::<Vec<_>>().join(", ")
                    )
                };
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unknown_slot".to_string(),
                    message: format!(
                        "Component `{}` has no slot named `{name}`.",
                        target_comp.name
                    ),
                    hint: Some(hint),
                });
            }
        }
    }
}

type ComponentKey = (String, String);
type ComponentEdge = (String, String, Span);
type ComponentAdj = BTreeMap<ComponentKey, Vec<ComponentEdge>>;

fn detect_component_cycles(graph: &PcGraph, diags: &mut Vec<Diagnostic>) {
    let mut adj: ComponentAdj = BTreeMap::new();
    for (file, doc) in &graph.documents {
        for comp in &doc.components {
            let mut edges = Vec::new();
            if let Some(ref render) = comp.render {
                collect_component_edges(graph, file, render, &mut edges);
            }
            adj.insert((file.clone(), comp.name.clone()), edges);
        }
    }

    let mut visited = BTreeSet::new();
    let mut reported_cycles = BTreeSet::new();
    for node in adj.keys().cloned().collect::<Vec<_>>() {
        if visited.contains(&node) {
            continue;
        }
        let mut stack = Vec::new();
        let mut on_stack = BTreeSet::new();
        dfs_cycle(
            &node,
            &adj,
            &mut visited,
            &mut on_stack,
            &mut stack,
            &mut reported_cycles,
            diags,
        );
    }
}

fn collect_component_edges(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    out: &mut Vec<(String, String, Span)>,
) {
    if let Some((target_file, target_comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        out.push((target_file, target_comp.name.clone(), el.span));
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_component_edges(graph, file, cel, out),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_edges(graph, file, nel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn dfs_cycle(
    node: &ComponentKey,
    adj: &ComponentAdj,
    visited: &mut BTreeSet<ComponentKey>,
    on_stack: &mut BTreeSet<ComponentKey>,
    stack: &mut Vec<ComponentKey>,
    reported: &mut BTreeSet<ComponentKey>,
    diags: &mut Vec<Diagnostic>,
) {
    visited.insert(node.clone());
    on_stack.insert(node.clone());
    stack.push(node.clone());

    if let Some(edges) = adj.get(node) {
        for (target_file, target_comp, span) in edges {
            let next = (target_file.clone(), target_comp.clone());
            if on_stack.contains(&next) {
                if reported.insert((node.0.clone(), format!("{}->{}", node.1, next.1))) {
                    let cycle_chain: Vec<String> = stack
                        .iter()
                        .skip_while(|k| *k != &next)
                        .map(|(_, name)| name.clone())
                        .chain(std::iter::once(next.1.clone()))
                        .collect();
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Graph,
                        file: node.0.clone(),
                        line: span.line,
                        col: span.col,
                        code: "pc.cyclic_component".to_string(),
                        message: format!(
                            "Cyclic component instantiation detected: {}.",
                            cycle_chain.join(" -> ")
                        ),
                        hint: Some("Break the cycle with a `slot` instead of instantiating the component recursively.".to_string()),
                    });
                }
            } else if !visited.contains(&next) {
                dfs_cycle(&next, adj, visited, on_stack, stack, reported, diags);
            }
        }
    }

    stack.pop();
    on_stack.remove(node);
}

fn validate_token_file_purity(
    file: &str,
    styles: &[StyleBlock],
    triggers: &[TriggerDecl],
    namespaces: &[NamespaceDecl],
    diags: &mut Vec<Diagnostic>,
) {
    for st in styles {
        let name = st.name.as_deref().unwrap_or("<style>");
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Target,
            file: file.to_string(),
            line: st.span.line,
            col: st.span.col,
            code: "pc.token_file_forbids_engine_decl".to_string(),
            message: format!(
                "Untargeted token file cannot declare `style {name}` (styles are engine-specific)."
            ),
            hint: Some(
                "Keep token files pure `token`s so every engine can share them, or add `target <engine>` to declare styles."
                    .to_string(),
            ),
        });
    }
    for tr in triggers {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Target,
            file: file.to_string(),
            line: tr.span.line,
            col: tr.span.col,
            code: "pc.token_file_forbids_engine_decl".to_string(),
            message: format!(
                "Untargeted token file cannot declare `trigger {}` (triggers are engine-specific).",
                tr.name
            ),
            hint: Some(
                "Move triggers into a targeted style library (e.g. `target html`) so token files remain universal."
                    .to_string(),
            ),
        });
    }
    for ns in namespaces {
        validate_token_file_purity(file, &ns.styles, &ns.triggers, &ns.namespaces, diags);
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_namespace_decls(
    graph: &PcGraph,
    file: &str,
    target: &str,
    namespaces: &[NamespaceDecl],
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ns in namespaces {
        for tok in &ns.tokens {
            validate_expr_refs(
                graph,
                file,
                &tok.value,
                tok.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
        for st in &ns.styles {
            validate_style_block(
                graph,
                file,
                target,
                st,
                &BTreeSet::new(),
                known_prefixes,
                used_imports,
                diags,
            );
        }
        validate_namespace_decls(
            graph,
            file,
            target,
            &ns.namespaces,
            known_prefixes,
            used_imports,
            diags,
        );
    }
}

fn validate_component_triggers(
    graph: &PcGraph,
    file: &str,
    current_target: &str,
    comp: &ComponentDecl,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for v in &comp.variants {
        let combos = match &v.kind {
            VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                triggers
            }
        };
        for combo in combos {
            for atom in combo {
                if let TriggerAtom::Reference(path) = atom {
                    if let Some(first) = path.segments.first() {
                        used_imports.insert(first.clone());
                    }
                    if let Some((owner_file, _)) = graph.resolve_trigger(file, path) {
                        if let Some(owner_doc) = graph.documents.get(&owner_file) {
                            let owner_target = owner_doc.effective_target();
                            if owner_target != "any" && owner_target != current_target {
                                diags.push(Diagnostic {
                                    severity: DiagnosticSeverity::Error,
                                    altitude: DiagnosticAltitude::Target,
                                    file: file.to_string(),
                                    line: v.span.line,
                                    col: v.span.col,
                                    code: "pc.cross_target_trigger".to_string(),
                                    message: format!(
                                        "Cannot use trigger `{}` from target `{owner_target}` inside target `{current_target}`.",
                                        path.display()
                                    ),
                                    hint: Some(format!(
                                        "Triggers must come from a `{current_target}` file."
                                    )),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_style_block(
    graph: &PcGraph,
    file: &str,
    current_target: &str,
    style: &StyleBlock,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for and_group in &style.variant_combos {
        for v in and_group {
            if !declared_variants.is_empty() && !declared_variants.contains(v) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    altitude: DiagnosticAltitude::Style,
                    file: file.to_string(),
                    line: style.span.line,
                    col: style.span.col,
                    code: "pc.unknown_variant".to_string(),
                    message: format!("Style references undeclared variant `{v}`."),
                    hint: Some(format!(
                        "Declare `variant {v}` on the component or check spelling."
                    )),
                });
            }
        }
    }
    for ext in &style.extends {
        if let Some(first) = ext.segments.first() {
            used_imports.insert(first.clone());
        }
        match graph.resolve_style_mixin(file, ext) {
            None => {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: file.to_string(),
                    line: style.span.line,
                    col: style.span.col,
                    code: "pc.unknown_style_mixin".to_string(),
                    message: format!("Cannot resolve `style extends {}`.", ext.display()),
                    hint: Some("Make sure the mixin exists and is marked `public` if imported.".to_string()),
                });
            }
            Some((owner_file, _)) => {
                if let Some(owner_doc) = graph.documents.get(&owner_file) {
                    let owner_target = owner_doc.effective_target();
                    if owner_target != "any" && owner_target != current_target {
                        diags.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            altitude: DiagnosticAltitude::Target,
                            file: file.to_string(),
                            line: style.span.line,
                            col: style.span.col,
                            code: "pc.cross_target_style".to_string(),
                            message: format!(
                                "Cannot extend style `{}` from target `{owner_target}` inside target `{current_target}`.",
                                ext.display()
                            ),
                            hint: Some(format!(
                                "Style mixins are engine-specific and must come from a `{current_target}` file."
                            )),
                        });
                    }
                }
            }
        }
    }
    for decl in &style.declarations {
        validate_expr_refs(
            graph,
            file,
            &decl.value,
            decl.span,
            known_prefixes,
            used_imports,
            diags,
        );
    }
}

fn validate_expr_refs(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    span: Span,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Var(path) => {
            if let Some(first) = path.segments.first() {
                used_imports.insert(first.clone());
            }
            if graph.resolve_token(file, path).is_none() {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unknown_token".to_string(),
                    message: format!("Unresolved token `var({})`.", path.display()),
                    hint: Some("Check the token name/namespace and ensure imported tokens are `public`.".to_string()),
                });
            }
        }
        Expr::Reference(path) => {
            if path.segments.len() >= 2 {
                let prefix = &path.segments[0];
                if known_prefixes.contains(prefix) {
                    used_imports.insert(prefix.clone());
                    if graph.resolve_token(file, path).is_none()
                        && graph.resolve_style_mixin(file, path).is_none()
                        && graph.resolve_trigger(file, path).is_none()
                        && graph.resolve_transition(file, path).is_none()
                    {
                        diags.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            altitude: DiagnosticAltitude::Graph,
                            file: file.to_string(),
                            line: span.line,
                            col: span.col,
                            code: "pc.unknown_token".to_string(),
                            message: format!("Unresolved token `{}`.", path.display()),
                            hint: Some("Check the token name/namespace and ensure imported tokens are `public`.".to_string()),
                        });
                    }
                }
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                validate_expr_refs(graph, file, item, span, known_prefixes, used_imports, diags);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                validate_expr_refs(graph, file, v, span, known_prefixes, used_imports, diags);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                validate_expr_refs(graph, file, &a.value, span, known_prefixes, used_imports, diags);
            }
        }
        _ => {}
    }
}

fn validate_component_instance_args(
    file: &str,
    el: &ElementNode,
    target_comp: &ComponentDecl,
    diags: &mut Vec<Diagnostic>,
) {
    let mut allowed = BTreeSet::new();
    let mut exclusive_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for common in ["id", "at", "size", "on", "as", "change", "enter", "exit", "className", "style"] {
        allowed.insert(common.to_string());
    }
    for (ns, p) in target_comp.all_props() {
        allowed.insert(p.name.clone());
        if let Some(ns_name) = ns {
            allowed.insert(format!("{ns_name}.{}", p.name));
        }
        if let Some(bind) = p.constraint("bind").and_then(Expr::as_str_like) {
            allowed.insert(bind.to_string());
        }
    }
    for v in &target_comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                allowed.insert(name.clone());
            }
            VariantKind::Exclusive { group, states, .. } => {
                allowed.insert(group.clone());
                exclusive_groups.insert(group.clone(), states.clone());
                for s in states {
                    allowed.insert(s.clone());
                }
            }
        }
    }
    for (k, val_expr) in &el.args {
        if !allowed.contains(k) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.unknown_prop".to_string(),
                message: format!(
                    "Component `{}` has no prop or variant named `{k}`.",
                    target_comp.name
                ),
                hint: None,
            });
            continue;
        }
        // Validate exclusive variant group literal values (e.g. `BadgePill(tone: "bogus")`)
        if let Some(valid_states) = exclusive_groups.get(k) {
            let literal = match val_expr {
                Expr::Str(s) | Expr::Keyword(s) => Some(s.as_str()),
                _ => None,
            };
            if let Some(chosen) = literal {
                if !valid_states.iter().any(|s| s == chosen) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: el.span.line,
                        col: el.span.col,
                        code: "pc.invalid_variant_value".to_string(),
                        message: format!(
                            "Invalid value `{chosen}` for variant `{k}` on `{}`.",
                            target_comp.name
                        ),
                        hint: Some(format!("Valid values: {}", valid_states.join(" | "))),
                    });
                }
            }
        }
    }
}

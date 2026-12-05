//! Pluggable Target Schema registry and compile-time `.pc` validator.
//!
//! Every target (`html`, `dotwork/skin`, `dotwork/brushwork`, or any custom vibe-coded
//! renderer loaded from JSON) declares its allowed elements, attributes, style properties,
//! and trigger vocabulary. `validate_graph` checks `.pc` documents against the target's
//! schema so Studio, CLI, and MCP agents get instant diagnostics before runtime.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::PcGraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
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
    /// Registry populated with Paperclip's built-in `html` target schema.
    ///
    /// Target adapters (such as `dotwork-paperclip` for `dotwork/skin` and `dotwork/brushwork`)
    /// call [`Self::register`] or [`Self::register_json`] to add their schemas.
    pub fn builtin() -> Self {
        let mut reg = Self::default();
        reg.register(html_target_schema());
        reg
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

pub fn html_target_schema() -> TargetSchema {
    TargetSchema {
        id: "html".to_string(),
        label: "HTML / CSS / React".to_string(),
        description: "Explicit zero-cascade DOM + CSS with DNF variant triggers, physical spring linear() easings, scroll blends, and cross-target component mounts.".to_string(),
        allow_unknown_elements: true,
        elements: vec![
            ElementSchema::new("div", "Generic layout container", &[], false),
            ElementSchema::new("article", "Card / self-contained composition", &[], false),
            ElementSchema::new("section", "Document section", &[], false),
            ElementSchema::new("header", "Header block", &[], false),
            ElementSchema::new("footer", "Footer block", &[], false),
            ElementSchema::new("button", "Interactive button", &["type", "disabled", "aria-label"], false),
            ElementSchema::new("a", "Hyperlink", &["href", "target", "rel"], false),
            ElementSchema::new("img", "Image element", &["src", "alt", "width", "height"], false),
            ElementSchema::new("span", "Inline text wrapper", &[], false),
            ElementSchema::new("h1", "Heading 1", &[], false),
            ElementSchema::new("h2", "Heading 2", &[], false),
            ElementSchema::new("h3", "Heading 3", &[], false),
            ElementSchema::new("p", "Paragraph", &[], false),
        ],
        triggers: vec![
            TriggerSchema::new("css-pseudo", "\":hover\"", "Pseudo-class or attribute selector on component root"),
            TriggerSchema::new("css-media", "\"@media (max-width: 640px)\"", "Responsive CSS media query"),
            TriggerSchema::new("css-container", "\"@container (min-width: 400px)\"", "CSS container query"),
            TriggerSchema::new("css-ancestor", "\".dark &\"", "Ancestor context selector"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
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

/// Validate every loaded document in a [`PcGraph`] against the registered [`TargetSchema`]s.
pub fn validate_graph(graph: &PcGraph, registry: &TargetSchemaRegistry) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (file, doc) in &graph.documents {
        let target = doc.effective_target();
        if target == "any" {
            continue;
        }
        let Some(schema) = registry.get(target) else {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                file: file.clone(),
                line: 1,
                col: 1,
                code: "pc.unknown_target".to_string(),
                message: format!("Unregistered target `{target}` (no schema registered)."),
                hint: Some("Register a TargetSchema for this custom renderer to enable full validation.".to_string()),
            });
            continue;
        };

        for comp in &doc.components {
            let declared_variants = collect_declared_variants(comp);
            if let Some(ref render) = comp.render {
                validate_element(
                    graph,
                    file,
                    doc,
                    render,
                    schema,
                    &declared_variants,
                    &mut diags,
                );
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
                &mut diags,
            );
        }
    }
    diags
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

#[allow(clippy::too_many_arguments)]
fn validate_element(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    el: &ElementNode,
    schema: &TargetSchema,
    declared_variants: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    // Validate styles attached to this element
    for st in &el.styles {
        validate_style_block(graph, file, st, declared_variants, diags);
    }

    // Check if this element instantiates a local or imported component (including cross-target mounts!)
    if let Some((_target_file, target_comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        validate_component_instance_args(file, el, target_comp, diags);
    } else if el.namespace.is_some() {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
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
                    diags,
                );
            }
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    validate_style_block(graph, file, st, declared_variants, diags);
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
                            diags,
                        );
                    }
                }
            }
        }
    }
}

fn validate_style_block(
    graph: &PcGraph,
    file: &str,
    style: &StyleBlock,
    declared_variants: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for and_group in &style.variant_combos {
        for v in and_group {
            if !declared_variants.is_empty() && !declared_variants.contains(v) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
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
        if graph.resolve_style_mixin(file, ext).is_none() {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.unknown_style_mixin".to_string(),
                message: format!("Cannot resolve `style extends {}`.", ext.display()),
                hint: Some("Make sure the mixin exists and is marked `public` if imported.".to_string()),
            });
        }
    }
    for decl in &style.declarations {
        validate_expr_vars(graph, file, &decl.value, decl.span, diags);
    }
}

fn validate_expr_vars(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Var(path) => {
            if graph.resolve_token(file, path).is_none() {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unknown_token".to_string(),
                    message: format!("Unresolved token `var({})`.", path.display()),
                    hint: Some("Check the token name/namespace and ensure imported tokens are `public`.".to_string()),
                });
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                validate_expr_vars(graph, file, item, span, diags);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                validate_expr_vars(graph, file, v, span, diags);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                validate_expr_vars(graph, file, &a.value, span, diags);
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
    // Standard placement/instance keys for Brushwork & HTML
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
                for s in states {
                    allowed.insert(s.clone());
                }
            }
        }
    }
    for (k, _) in &el.args {
        if !allowed.contains(k) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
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
        }
    }
}

//! Target-agnostic AST inference engine (`paperclip::infer`).
//!
//! Walks any multi-file [`PcGraph`] to extract a canonical [`GraphInterface`]:
//! - Every component's `props` with explicit, default-derived, constraint-derived, AND
//!   **usage-based** inferred types + ranges/swatches/options (`min`, `max`, `step`, `sweet`, `options`),
//! - Declared `variants` (boolean flags & exclusive groups + triggers),
//! - `slots` and `named_nodes` (override targets),
//! - Inferred `drivers` (from `blend` declarations and comparison triggers) and `transitions`,
//! - Visible design `tokens` and the reverse `token_dependents` map showing which props/styles
//!   consume each token.
//!
//! One source of truth feeds:
//! 1. The Designer's dynamic Inspector, Token Swatches, and Component Instantiation palette,
//! 2. Generated TypeScript / Swift / Rust type definitions,
//! 3. AI / Voice-LLM introspection (MCP) without per-engine hardcoding.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::*;
use crate::semantic::PcGraph;

/// Structured, target-agnostic inferred value type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InferredType {
    Number {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Angle {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Color,
    Bool,
    String,
    Enum {
        options: Vec<String>,
    },
    Vec2,
    Vec3,
    List,
    Object,
    Unknown,
}

impl InferredType {
    /// Canonical short type name matching `PcGraph::infer_prop_type` and `DotworkParam.kind`.
    pub fn as_type_name(&self) -> &'static str {
        match self {
            InferredType::Number { .. } => "number",
            InferredType::Angle { .. } => "angle",
            InferredType::Color => "color",
            InferredType::Bool => "bool",
            InferredType::String => "string",
            InferredType::Enum { .. } => "enum",
            InferredType::Vec2 => "vec2",
            InferredType::Vec3 => "vec3",
            InferredType::List => "list",
            InferredType::Object => "object",
            InferredType::Unknown => "unknown",
        }
    }

    /// TypeScript type expression for generated `.d.ts` / React prop interfaces.
    pub fn to_ts_type(&self) -> String {
        match self {
            InferredType::Number { .. } | InferredType::Angle { .. } => "number".to_string(),
            InferredType::Bool => "boolean".to_string(),
            InferredType::Enum { options } if !options.is_empty() => options
                .iter()
                .map(|o| format!("\"{}\"", o.replace('"', "\\\"")))
                .collect::<Vec<_>>()
                .join(" | "),
            InferredType::Vec2 => "[number, number]".to_string(),
            InferredType::Vec3 => "[number, number, number]".to_string(),
            InferredType::List => "unknown[]".to_string(),
            InferredType::Object => "Record<string, unknown>".to_string(),
            InferredType::Color | InferredType::String | InferredType::Enum { .. } | InferredType::Unknown => {
                "string".to_string()
            }
        }
    }
}

/// How a prop's type was determined (useful for diagnostics & UI confidence).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TypeOrigin {
    Explicit,
    Constraint,
    DefaultValue,
    UsageSite,
    Fallback,
}

/// Constraints and UI metadata declared on or inferred for a component prop or type field.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropConstraints {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Explicit Designer control kind override from `/** @control("slider") */` or `where { control: "..." }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// Display unit hint from `/** @unit("px") */` or `where { unit: "px" }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Paired horizontal row group key from `/** @row("size") */` (e.g. Width + Height 2-up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
}

/// Resolved, cycle-guarded field descriptor inside a structured [`InferredTypeSchema`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredTypeField {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    pub type_expr: TypeExpr,
    pub schema: InferredTypeSchema,
    #[serde(default)]
    pub constraints: PropConstraints,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_text: Option<String>,
}

/// One branch of a resolved discriminated union inside [`InferredTypeSchema`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredUnionBranch {
    pub tag: String,
    pub fields: Vec<InferredTypeField>,
}

/// Cycle-guarded resolved type schema feeding Studio's Lego Inspector and AI/MCP introspection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InferredTypeSchema {
    Primitive {
        primitive: PrimitiveType,
    },
    Enum {
        options: Vec<String>,
    },
    Record {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        fields: Vec<InferredTypeField>,
    },
    DiscriminatedUnion {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        discriminator: String,
        branches: Vec<InferredUnionBranch>,
    },
    Array {
        element: Box<InferredTypeSchema>,
    },
    Tuple {
        elements: Vec<InferredTypeSchema>,
    },
    Optional {
        inner: Box<InferredTypeSchema>,
    },
    Ref {
        name: String,
    },
}

/// Visible reusable `type` declaration in a [`GraphInterface`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredTypeDecl {
    pub name: String,
    pub qualified_name: String,
    pub file: String,
    pub is_public: bool,
    pub type_expr: TypeExpr,
    pub schema: InferredTypeSchema,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_text: Option<String>,
}

/// Where in a component's render AST a prop is consumed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PropUsage {
    StyleDecl { property: String, element_id: String },
    ElementArg { tag: String, arg: String, element_id: String },
    ComponentArg { component: String, arg: String, element_id: String },
    TextContent { node_id: String },
}

/// Complete inferred metadata for one component prop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredProp {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    pub source_id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    pub inferred_type: InferredType,
    pub type_name: String,
    pub ts_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_expr: Option<TypeExpr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_schema: Option<InferredTypeSchema>,
    pub type_origin: TypeOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_token: Option<String>,
    /// Nested dot-path -> `var(token.path)` refs preserved inside structured record/insets defaults
    /// (e.g. `{"gap": "var(theme.space03)", "radius": "var(theme.radiusPill)"}`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_token_refs: BTreeMap<String, String>,
    pub required: bool,
    pub constraints: PropConstraints,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_in: Vec<PropUsage>,
}

/// Inferred component variant (boolean flag or exclusive enum group).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InferredVariant {
    Boolean {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        triggers: Vec<String>,
        /// True when triggered by component props (e.g. `trigger { layout.display == "flex" }`),
        /// meaning it is computed automatically from props rather than an independent manual flag.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        derived: bool,
    },
    Exclusive {
        id: String,
        group: String,
        states: Vec<String>,
        initial: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        triggers: Vec<String>,
    },
}

/// Inferred child insertion slot (`slot header { ... }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredSlot {
    pub name: String,
    pub source_id: String,
    pub has_fallback: bool,
}

/// Named inner element inside a component that callers can customize via `override`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredNamedNode {
    pub name: String,
    pub source_id: String,
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_ref: Option<String>,
}

/// Continuous external driver inferred from `blend` or threshold `trigger` clauses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredDriver {
    pub id: String,
    pub source: String,
}

/// Transition declared between states/variants on a component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredTransition {
    pub from: String,
    pub to: String,
    pub bidirectional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_trigger: Option<String>,
}

/// Complete inferred interface of a single Paperclip component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInterface {
    pub file: String,
    pub id: String,
    pub name: String,
    pub is_public: bool,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_tag: Option<String>,
    /// True when `root_tag` is declared with `ElementRole::Document` in the target's `TargetSchema`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_document_root: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_alias: Option<String>,
    /// Relative import path from the active entrypoint when this component lives in another file
    /// (e.g. `"./primitives.pc"`), enabling 1-click auto-import when inserting global components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_import_path: Option<String>,
    /// Collision-free import namespace alias for the active entrypoint (equals `import_alias` when
    /// already imported, or a clean derived identifier like `"primitives"` when unimported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_import_alias: Option<String>,
    /// Owning Paperclip package name when this component lives in an external/workspace package
    /// (e.g. `"@mothership/kit"`), `None` for project-local components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// True when this component belongs to a read-only installed package (`node_modules`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_text: Option<String>,
    /// Optional shared `public type ...Props` contract implemented by this component (e.g. `"api.FeedStoryCardProps"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implements: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<InferredProp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<InferredVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<InferredSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_nodes: Vec<InferredNamedNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<InferredDriver>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<InferredTransition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referenced_tokens: Vec<String>,
}

/// Semantic design-token category derived once by the compiler so Studio, LSP,
/// and exporters share one canonical classification without string-matching duplication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenCategory {
    Color,
    Radius,
    Spacing,
    Typography,
    Length,
    Angle,
    Duration,
    Number,
    #[default]
    Other,
}

/// Classify a resolved design token into its canonical semantic [`TokenCategory`].
pub fn classify_token_category(name: &str, inferred_type: &InferredType) -> TokenCategory {
    let lower = name.to_ascii_lowercase();
    match inferred_type {
        InferredType::Color => TokenCategory::Color,
        InferredType::Number {
            unit: Some(unit), ..
        } => {
            let u = unit.to_ascii_lowercase();
            if matches!(u.as_str(), "deg" | "rad" | "turn") {
                return TokenCategory::Angle;
            }
            if matches!(u.as_str(), "s" | "ms") {
                return TokenCategory::Duration;
            }
            if matches!(u.as_str(), "px" | "rem" | "em" | "%" | "vw" | "vh") {
                if lower.contains("radius") || lower.contains("round") || lower.contains("corner") {
                    return TokenCategory::Radius;
                }
                if lower.contains("font")
                    || lower.contains("text")
                    || lower.contains("leading")
                    || lower.contains("tracking")
                    || lower.contains("lineheight")
                    || lower.contains("line_height")
                {
                    return TokenCategory::Typography;
                }
                if lower.contains("spac")
                    || lower.contains("gap")
                    || lower.contains("pad")
                    || lower.contains("margin")
                    || lower.contains("inset")
                {
                    return TokenCategory::Spacing;
                }
                return TokenCategory::Length;
            }
            TokenCategory::Number
        }
        InferredType::Number { unit: None, .. } => TokenCategory::Number,
        InferredType::String if lower.contains("font") => TokenCategory::Typography,
        _ => TokenCategory::Other,
    }
}

/// Visible resolved design token ready for Designer swatches & token pickers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredToken {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_path: Option<String>,
    pub inferred_type: InferredType,
    pub type_name: String,
    #[serde(default)]
    pub category: TokenCategory,
    pub value: Value,
}

/// Reverse dependency link showing which component prop or style consumes a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDependent {
    pub file: String,
    pub component: String,
    pub target_kind: String,
    pub target_name: String,
}

/// Reverse reference showing where a component is instantiated across the workspace graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentUsage {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_component: Option<String>,
    pub element_id: String,
    pub line: usize,
}

/// Global / document-level variant exposed for Studio's Global Modes switcher (`light`, `compact`, `mobile`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredDocVariant {
    pub name: String,
    pub qualified_name: String,
    pub file: String,
    pub is_public: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_text: Option<String>,
    pub has_triggers: bool,
    pub override_count: usize,
}

/// One selectable state inside an exclusive document-level variant axis (`public variant page = coconut | sand`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredDocVariantState {
    /// Canonical collision-free runtime variant ID (`page--sand`).
    pub id: String,
    /// Bare state name (`sand`).
    pub name: String,
    /// Qualified reference (`page.sand`).
    pub qualified_name: String,
    /// Human display label (`Sand`).
    pub label: String,
    pub is_default: bool,
    pub has_triggers: bool,
    /// Primary hex swatch color sampled for this state (e.g. `ground` for `page`, `accentColor` for `accent`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swatch_color: Option<String>,
    pub override_count: usize,
}

/// Exclusive document-level variant axis (`public variant page = coconut | almond | sand`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredDocVariantGroup {
    pub name: String,
    pub label: String,
    pub file: String,
    pub is_public: bool,
    pub default_state: String,
    pub has_triggers: bool,
    pub has_system_trigger: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_text: Option<String>,
    pub states: Vec<InferredDocVariantState>,
}

/// Structured typography preview metadata for reusable Text Style pickers (no string parsing).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredTypographyPreview {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
}

/// Inferred reusable Paperclip `style` mixin (for Text Styles & shared style presets).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferredStyleMixin {
    pub name: String,
    pub qualified_name: String,
    pub file: String,
    pub is_public: bool,
    pub is_typography: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<InferredTypographyPreview>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<String>,
}

/// Complete inferred interface for an entire multi-file [`PcGraph`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphInterface {
    pub entry: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<InferredToken>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<InferredTypeDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_mixins: Vec<InferredStyleMixin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doc_variants: Vec<InferredDocVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doc_variant_groups: Vec<InferredDocVariantGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentInterface>,
    /// Public components from other target engines that can be cross-target mounted inside the
    /// active entry target (filtered by the host engine's `composition.accepts_child_targets`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mountable_components: Vec<ComponentInterface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_transitions: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub token_dependents: BTreeMap<String, Vec<TokenDependent>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub component_usages: BTreeMap<String, Vec<ComponentUsage>>,
}

/// Infer the complete [`GraphInterface`] for `graph`'s entry document and its visible imports.
/// Normalize a Paperclip target identifier for compatibility comparisons.
fn normalize_target_id(target: &str) -> String {
    let lower = target.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" | "any" | "*" => "any".to_string(),
        "brushwork" | "dotwork/brushwork" => "dotwork/brushwork".to_string(),
        "skin" | "dotwork/skin" => "dotwork/skin".to_string(),
        other => other.to_string(),
    }
}

/// Returns `true` when a component authored for `component_target` can be instantiated directly
/// inside a document targeting `active_target`.
///
/// Exact target matches and target-agnostic (`"any"`) components/documents are compatible;
/// distinct engine targets (e.g. `dotwork/brushwork` vs `html`) are filtered out.
pub fn is_target_compatible(active_target: &str, component_target: &str) -> bool {
    let active = normalize_target_id(active_target);
    let comp = normalize_target_id(component_target);
    active == "any" || comp == "any" || active == comp
}

fn derive_unique_import_alias(file_path: &str, used: &mut BTreeSet<String>) -> String {
    let stem = std::path::Path::new(file_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("lib");
    let mut base = String::new();
    let mut upper_next = false;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            if base.is_empty() {
                if ch.is_ascii_alphabetic() {
                    base.push(ch.to_ascii_lowercase());
                } else {
                    base.push_str("pc");
                    base.push(ch);
                }
                upper_next = false;
            } else if upper_next {
                base.push(ch.to_ascii_uppercase());
                upper_next = false;
            } else {
                base.push(ch);
            }
        } else if !base.is_empty() {
            upper_next = true;
        }
    }
    if base.is_empty() {
        base = "lib".to_string();
    }
    const RESERVED: &[&str] = &[
        "as", "blend", "component", "extends", "false", "font", "frame", "import", "insert",
        "namespace", "override", "prop", "public", "render", "slot", "style", "target", "text",
        "token", "transition", "trigger", "true", "variant",
    ];
    if RESERVED.contains(&base.as_str()) {
        base.push_str("Lib");
    }
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let cand = format!("{base}{n}");
        if used.insert(cand.clone()) {
            return cand;
        }
        n += 1;
    }
}

pub fn infer_graph_interface(graph: &PcGraph) -> Result<GraphInterface, String> {
    infer_graph_interface_inner(graph, None, &[], None)
}

/// Infer the complete [`GraphInterface`] for `graph.entry` enriched with **all target-compatible
/// global `public component`s** across every `.pc` document in `workspace_docs` (including files
/// not yet imported by `graph.entry`), plus cross-workspace where-used references and collision-free
/// suggested import paths/aliases for 1-click insertion.
pub fn infer_workspace_graph_interface(
    graph: &PcGraph,
    workspace_docs: &BTreeMap<String, Document>,
) -> Result<GraphInterface, String> {
    infer_graph_interface_inner(graph, Some(workspace_docs), &[], None)
}

/// Same as [`infer_workspace_graph_interface`], plus populates `mountable_components` with public
/// cross-target components accepted by `mountable_targets` (from the entry engine's
/// `EngineCapabilities.composition.accepts_child_targets`).
pub fn infer_workspace_graph_interface_with_mounts(
    graph: &PcGraph,
    workspace_docs: &BTreeMap<String, Document>,
    mountable_targets: &[&str],
) -> Result<GraphInterface, String> {
    infer_graph_interface_inner(graph, Some(workspace_docs), mountable_targets, None)
}

/// Same as [`infer_workspace_graph_interface_with_mounts`], plus stamps schema-derived metadata
/// (such as `is_document_root` from `ElementRole::Document`) using `schemas`.
pub fn infer_workspace_graph_interface_with_schemas(
    graph: &PcGraph,
    workspace_docs: &BTreeMap<String, Document>,
    mountable_targets: &[&str],
    schemas: &crate::schema::TargetSchemaRegistry,
) -> Result<GraphInterface, String> {
    infer_graph_interface_inner(graph, Some(workspace_docs), mountable_targets, Some(schemas))
}

fn is_mountable_target(component_target: &str, mountable_targets: &[&str]) -> bool {
    let comp = normalize_target_id(component_target);
    if comp == "any" {
        return false;
    }
    mountable_targets.iter().any(|t| {
        let norm = normalize_target_id(t);
        norm == "any" || norm == comp
    })
}

fn infer_graph_interface_inner(
    graph: &PcGraph,
    workspace_docs: Option<&BTreeMap<String, Document>>,
    mountable_targets: &[&str],
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
) -> Result<GraphInterface, String> {
    // When workspace_docs are supplied, build a merged PcGraph view so inference resolves tokens,
    // props, slots, and where-used references across EVERY `.pc` file in the project!
    let merged_holder: Option<PcGraph> = workspace_docs.map(|extra| {
        let mut docs = graph.documents.clone();
        for (path, doc) in extra {
            let norm = crate::semantic::normalize_path(path);
            docs.entry(norm).or_insert_with(|| doc.clone());
        }
        PcGraph {
            entry: graph.entry.clone(),
            documents: docs,
            resolved_imports: graph.resolved_imports.clone(),
            resolved_import_targets: graph.resolved_import_targets.clone(),
            file_packages: graph.file_packages.clone(),
            file_module_ids: graph.file_module_ids.clone(),
        }
    });
    let active_graph = merged_holder.as_ref().unwrap_or(graph);

    let entry_doc = active_graph.entry_doc()?;
    let target = entry_doc.effective_target().to_string();

    // 1. Collect all visible tokens with inferred types & resolved JSON values
    let mut tokens = Vec::new();
    for (name, ref_path, expr) in active_graph.collect_visible_token_entries(&active_graph.entry) {
        let inferred_type = infer_type_from_expr(&expr);
        let type_name = inferred_type.as_type_name().to_string();
        let category = classify_token_category(&name, &inferred_type);
        tokens.push(InferredToken {
            name,
            ref_path: Some(ref_path),
            inferred_type,
            type_name,
            category,
            value: expr_to_json_value(&expr),
        });
    }

    // 2. Collect local components + imported public components + all workspace-global public components
    //    filtered strictly by `is_target_compatible(&target, comp_target)`.
    let mut components = Vec::new();
    let mut mountable_components = Vec::new();
    let mut token_dependents: BTreeMap<String, Vec<TokenDependent>> = BTreeMap::new();
    let mut visited_files: BTreeSet<String> = BTreeSet::new();
    visited_files.insert(active_graph.entry.clone());

    let mut used_aliases: BTreeSet<String> = BTreeSet::new();
    for imp in &entry_doc.imports {
        used_aliases.insert(imp.namespace.clone());
    }
    for ns in &entry_doc.namespaces {
        used_aliases.insert(ns.name.clone());
    }

    for comp in &entry_doc.components {
        let ci = infer_component_interface(
            active_graph,
            &active_graph.entry,
            comp,
            None,
            &mut token_dependents,
            0,
        );
        components.push(ci);
    }

    for imp in &entry_doc.imports {
        if let Some((imp_file, imp_doc)) =
            active_graph.resolve_import_doc(&active_graph.entry, &imp.namespace)
        {
            visited_files.insert(imp_file.clone());
            let same_target = is_target_compatible(&target, imp_doc.effective_target());
            let mountable = !same_target
                && is_mountable_target(imp_doc.effective_target(), mountable_targets);
            if !same_target && !mountable {
                continue;
            }
            for comp in &imp_doc.components {
                if comp.is_public {
                    let mut ci = infer_component_interface(
                        active_graph,
                        &imp_file,
                        comp,
                        Some(imp.namespace.clone()),
                        &mut token_dependents,
                        0,
                    );
                    ci.suggested_import_path = Some(imp.path.clone());
                    ci.suggested_import_alias = Some(imp.namespace.clone());
                    if same_target {
                        components.push(ci);
                    } else {
                        mountable_components.push(ci);
                    }
                }
            }
        }
    }

    // Scan remaining unimported workspace `.pc` files for target-compatible global public components
    // (and cross-target mountable public components when `mountable_targets` is supplied).
    if workspace_docs.is_some() {
        for (doc_file, doc) in &active_graph.documents {
            if visited_files.contains(doc_file) {
                continue;
            }
            let same_target = is_target_compatible(&target, doc.effective_target());
            let mountable =
                !same_target && is_mountable_target(doc.effective_target(), mountable_targets);
            if !same_target && !mountable {
                continue;
            }
            let public_comps: Vec<&ComponentDecl> =
                doc.components.iter().filter(|c| c.is_public).collect();
            if public_comps.is_empty() {
                continue;
            }
            let rel_path = if let Some(pkg) = active_graph.file_packages.get(doc_file) {
                let rel = std::path::Path::new(doc_file)
                    .strip_prefix(&pkg.pc_dir)
                    .or_else(|_| std::path::Path::new(doc_file).strip_prefix(&pkg.root_dir))
                    .map(|p| crate::semantic::normalize_path(&p.to_string_lossy()))
                    .unwrap_or_else(|_| doc_file.clone());
                let stem = rel.strip_suffix(".pc").unwrap_or(&rel);
                format!("{}/{}", pkg.name, stem.trim_start_matches('/'))
            } else {
                crate::graph_mutate::compute_relative_import(&active_graph.entry, doc_file)
            };
            let alias = derive_unique_import_alias(doc_file, &mut used_aliases);
            for comp in public_comps {
                let mut ci = infer_component_interface(
                    active_graph,
                    doc_file,
                    comp,
                    None,
                    &mut token_dependents,
                    0,
                );
                ci.suggested_import_path = Some(rel_path.clone());
                ci.suggested_import_alias = Some(alias.clone());
                if same_target {
                    components.push(ci);
                } else {
                    mountable_components.push(ci);
                }
            }
        }
    }

    let named_transitions = active_graph
        .collect_local_transitions(&active_graph.entry)
        .into_iter()
        .map(|(name, _)| name)
        .collect();

    if let Some(reg) = schemas {
        for c in components.iter_mut().chain(mountable_components.iter_mut()) {
            if let Some(ref tag) = c.root_tag {
                c.is_document_root = reg.is_document_root(&c.target, tag);
            }
        }
    }

    // 3. Collect where-used reverse references for every component across ALL workspace files
    let mut component_usages: BTreeMap<String, Vec<ComponentUsage>> = BTreeMap::new();
    for (doc_file, doc) in &active_graph.documents {
        for comp in &doc.components {
            if let Some(ref render) = comp.render {
                collect_component_usages_in_el(
                    active_graph,
                    doc_file,
                    Some(&comp.name),
                    render,
                    &mut component_usages,
                );
            }
        }
        for frame in &doc.frames {
            collect_component_usages_in_el(
                active_graph,
                doc_file,
                None,
                frame,
                &mut component_usages,
            );
        }
    }

    // 4. Collect document-level variants & exclusive variant axes across the graph
    let all_tv = active_graph.collect_all_token_variants();
    let mut doc_variants = Vec::new();
    let mut doc_variant_groups = Vec::new();
    let format_axis_label = |raw: &str| -> String {
        let mut out = String::with_capacity(raw.len() + 4);
        for (i, ch) in raw.chars().enumerate() {
            if i == 0 {
                out.extend(ch.to_uppercase());
            } else if ch == '_' || ch == '-' {
                out.push(' ');
            } else if ch.is_uppercase() {
                out.push(' ');
                out.push(ch);
            } else {
                out.push(ch);
            }
        }
        out
    };
    let has_system_trigger_atoms = |combos: &[Vec<TriggerAtom>]| -> bool {
        combos.iter().flatten().any(|a| match a {
            TriggerAtom::Reference(p) => p.segments.first().map(String::as_str) == Some("system"),
            TriggerAtom::Compare { left, .. } => {
                left.segments.first().map(String::as_str) == Some("system")
            }
            TriggerAtom::Str(s) => s.contains("prefers-color-scheme") || s.contains("prefers-"),
            _ => false,
        })
    };

    for (qualified_name, owner_file, dv) in
        active_graph.collect_graph_doc_variants(&active_graph.entry)
    {
        if dv.is_exclusive() {
            let default_st = dv.default_state().unwrap_or("").to_string();
            // Find the primary color token overridden by this group (used for live swatch dots in Studio!)
            let mut primary_color_token: Option<(String, RefPath)> = None;
            for (tv_file, block) in &all_tv {
                let hits_group = block.variant_combos.iter().any(|combo| {
                    combo.len() == 1
                        && active_graph
                            .resolve_doc_variant_state(tv_file, &combo[0])
                            .is_some_and(|(rf, _, rdv, st)| {
                                rf == owner_file && rdv.name == dv.name && st.is_some()
                            })
                });
                if hits_group {
                    for ov in &block.overrides {
                        if let Some((_, val)) = active_graph.resolve_token_value_for_variants(
                            tv_file,
                            &ov.target,
                            &BTreeSet::new(),
                        ) {
                            if crate::lint::color::parse_color_expr(&val).is_some() {
                                primary_color_token = Some((tv_file.clone(), ov.target.clone()));
                                break;
                            }
                        }
                    }
                }
                if primary_color_token.is_some() {
                    break;
                }
            }

            let mut group_has_system = has_system_trigger_atoms(&dv.triggers);
            let mut states_out = Vec::with_capacity(dv.states.len());
            for st in &dv.states {
                let canonical_id =
                    active_graph.canonical_doc_variant_state_id(&owner_file, &[], &dv.name, st);
                let st_triggers = dv.triggers_for_state(st);
                if has_system_trigger_atoms(st_triggers) {
                    group_has_system = true;
                }
                let mut override_count = 0usize;
                for (tv_file, block) in &all_tv {
                    let hits = block.variant_combos.iter().any(|combo| {
                        combo.iter().any(|vp| {
                            active_graph
                                .resolve_doc_variant_state(tv_file, vp)
                                .is_some_and(|(rf, _, rdv, rst)| {
                                    rf == owner_file
                                        && rdv.name == dv.name
                                        && rst.as_deref() == Some(st.as_str())
                                })
                        })
                    });
                    if hits {
                        override_count += block.overrides.len();
                    }
                }
                let swatch_color = primary_color_token.as_ref().and_then(|(tf, tpath)| {
                    let mut active = BTreeSet::new();
                    if st != &default_st {
                        active.insert(canonical_id.clone());
                    }
                    active_graph
                        .resolve_token_value_for_variants(tf, tpath, &active)
                        .and_then(|(_, expr)| crate::lint::color::parse_color_expr(&expr))
                        .map(|rgba| {
                            let r = (rgba.r * 255.0).round().clamp(0.0, 255.0) as u8;
                            let g = (rgba.g * 255.0).round().clamp(0.0, 255.0) as u8;
                            let b = (rgba.b * 255.0).round().clamp(0.0, 255.0) as u8;
                            format!("#{r:02x}{g:02x}{b:02x}")
                        })
                });
                let st_qname = format!("{}.{st}", dv.name);
                states_out.push(InferredDocVariantState {
                    id: canonical_id,
                    name: st.clone(),
                    qualified_name: st_qname,
                    label: format_axis_label(st),
                    is_default: st == &default_st,
                    has_triggers: !st_triggers.is_empty(),
                    swatch_color,
                    override_count,
                });
            }
            let group_label = dv
                .doc
                .as_ref()
                .and_then(|d| d.string_annotation("label"))
                .unwrap_or_else(|| format_axis_label(&dv.name));
            doc_variant_groups.push(InferredDocVariantGroup {
                name: dv.name.clone(),
                label: group_label,
                file: owner_file,
                is_public: dv.is_public,
                default_state: default_st,
                has_triggers: dv.has_any_triggers(),
                has_system_trigger: group_has_system,
                doc_text: dv
                    .doc
                    .as_ref()
                    .map(|d| d.text.trim().to_string())
                    .filter(|s| !s.is_empty()),
                states: states_out,
            });
            continue;
        }

        let mut override_count = 0usize;
        for (tv_file, block) in &all_tv {
            let hits = block.variant_combos.iter().any(|group| {
                group.iter().any(|vp| {
                    active_graph
                        .resolve_doc_variant(tv_file, vp)
                        .is_some_and(|(rf, rdv)| rf == owner_file && rdv.name == dv.name)
                })
            });
            if hits {
                override_count += block.overrides.len();
            }
        }
        doc_variants.push(InferredDocVariant {
            name: dv.name.clone(),
            qualified_name,
            file: owner_file,
            is_public: dv.is_public,
            doc_text: dv
                .doc
                .as_ref()
                .map(|d| d.text.trim().to_string())
                .filter(|s| !s.is_empty()),
            has_triggers: !dv.triggers.is_empty(),
            override_count,
        });
    }

    let types = collect_visible_inferred_types(active_graph, &active_graph.entry);
    let style_mixins = collect_visible_style_mixins(active_graph, &active_graph.entry);

    Ok(GraphInterface {
        entry: active_graph.entry.clone(),
        target,
        tokens,
        types,
        style_mixins,
        doc_variants,
        doc_variant_groups,
        components,
        mountable_components,
        named_transitions,
        token_dependents,
        component_usages,
    })
}

fn is_typography_decl_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "font"
            | "fontfamily"
            | "font-family"
            | "fontsize"
            | "font-size"
            | "fontweight"
            | "font-weight"
            | "fontstyle"
            | "font-style"
            | "lineheight"
            | "line-height"
            | "letterspacing"
            | "letter-spacing"
            | "textalign"
            | "text-align"
            | "texttransform"
            | "text-transform"
            | "textdecoration"
            | "text-decoration"
            | "lineclamp"
            | "line-clamp"
            | "-webkit-line-clamp"
    )
}

fn collect_flattened_mixin_decls<'a>(
    graph: &'a PcGraph,
    file: &str,
    sb: &'a StyleBlock,
    visited: &mut BTreeSet<(String, String)>,
    out: &mut Vec<(String, &'a crate::ast::Decl)>,
) {
    for ext in &sb.extends {
        if let Some((target_file, parent)) = graph.resolve_style_mixin(file, ext) {
            let key = (target_file.clone(), parent.id.clone());
            if visited.insert(key) {
                collect_flattened_mixin_decls(graph, &target_file, parent, visited, out);
            }
        }
    }
    for d in &sb.declarations {
        out.push((file.to_string(), d));
    }
}

fn extract_typography_preview(
    graph: &PcGraph,
    file: &str,
    sb: &StyleBlock,
) -> Option<InferredTypographyPreview> {
    let mut visited = BTreeSet::new();
    visited.insert((file.to_string(), sb.id.clone()));
    let mut decls = Vec::new();
    collect_flattened_mixin_decls(graph, file, sb, &mut visited, &mut decls);

    let mut prev = InferredTypographyPreview::default();
    for (decl_file, d) in decls {
        let lower = d.name.to_ascii_lowercase();
        let resolved = graph.resolve_expr(&decl_file, &d.value);
        if lower == "font" {
            if let Expr::Map(entries) = resolved {
                for (k, v) in entries {
                    match k.to_ascii_lowercase().as_str() {
                        "family" => {
                            if let Some(fam) = extract_primary_font_family_expr(&v) {
                                prev.font_family = Some(fam);
                            }
                        }
                        "size" => prev.font_size = Some(crate::serialize::format_expr(&v)),
                        "weight" => prev.font_weight = Some(crate::serialize::format_expr(&v)),
                        "style" => {
                            if let Some(s) = v.as_str_like() {
                                prev.font_style = Some(s.trim().to_ascii_lowercase());
                            }
                        }
                        "italic" => {
                            if matches!(v, Expr::Bool(true)) {
                                prev.font_style = Some("italic".to_string());
                            } else if matches!(v, Expr::Bool(false)) {
                                prev.font_style = Some("normal".to_string());
                            }
                        }
                        _ => {}
                    }
                }
            }
        } else if lower == "font-family" || lower == "fontfamily" {
            if let Some(fam) = extract_primary_font_family_expr(&resolved) {
                prev.font_family = Some(fam);
            }
        } else if lower == "font-size" || lower == "fontsize" {
            prev.font_size = Some(crate::serialize::format_expr(&resolved));
        } else if lower == "font-weight" || lower == "fontweight" {
            prev.font_weight = Some(crate::serialize::format_expr(&resolved));
        } else if lower == "font-style" || lower == "fontstyle" {
            if let Some(s) = resolved.as_str_like() {
                prev.font_style = Some(s.trim().to_ascii_lowercase());
            }
        }
    }
    if prev.font_family.is_some()
        || prev.font_size.is_some()
        || prev.font_weight.is_some()
        || prev.font_style.is_some()
    {
        Some(prev)
    } else {
        None
    }
}

fn extract_primary_font_family_expr(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Comma(items) => items.iter().find_map(extract_primary_font_family_expr),
        Expr::Spaced(items) => {
            let joined = items
                .iter()
                .filter_map(|e| e.as_str_like())
                .collect::<Vec<_>>()
                .join(" ");
            let trimmed = joined.trim().trim_matches('"').trim_matches('\'').trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        other => other.as_str_like().and_then(|s| {
            let first = s
                .split(',')
                .next()
                .unwrap_or(s)
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim();
            (!first.is_empty()).then(|| first.to_string())
        }),
    }
}

fn summarize_style_mixin(graph: &PcGraph, file: &str, sb: &StyleBlock) -> Option<String> {
    let mut visited = BTreeSet::new();
    visited.insert((file.to_string(), sb.id.clone()));
    let mut decls = Vec::new();
    collect_flattened_mixin_decls(graph, file, sb, &mut visited, &mut decls);

    let mut parts = Vec::new();
    for (_decl_file, d) in decls {
        if parts.len() >= 4 {
            break;
        }
        if d.name == "font" {
            if let Expr::Map(entries) = &d.value {
                for (k, v) in entries {
                    if parts.len() >= 4 {
                        break;
                    }
                    if matches!(
                        k.as_str(),
                        "family" | "size" | "weight" | "lineHeight" | "line-height"
                    ) {
                        parts.push(crate::serialize::format_expr(v));
                    }
                }
            }
        } else if is_typography_decl_name(&d.name) {
            parts.push(crate::serialize::format_expr(&d.value));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

fn collect_visible_style_mixins(graph: &PcGraph, entry: &str) -> Vec<InferredStyleMixin> {
    let Some(entry_doc) = graph.documents.get(entry) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    let build_mixin = |file: &str, name: &str, qualified: String, st: &StyleBlock| {
        let mut visited = BTreeSet::new();
        visited.insert((file.to_string(), st.id.clone()));
        let mut flat = Vec::new();
        collect_flattened_mixin_decls(graph, file, st, &mut visited, &mut flat);
        let mut prop_set = BTreeSet::new();
        let mut props = Vec::new();
        for (_f, d) in &flat {
            if prop_set.insert(d.name.clone()) {
                props.push(d.name.clone());
            }
        }
        let is_typography = props.iter().any(|p| is_typography_decl_name(p));
        InferredStyleMixin {
            name: name.to_string(),
            qualified_name: qualified,
            file: file.to_string(),
            is_public: st.is_public,
            is_typography,
            summary: summarize_style_mixin(graph, file, st),
            preview: if is_typography {
                extract_typography_preview(graph, file, st)
            } else {
                None
            },
            properties: props,
        }
    };

    // 1. Entry document named styles
    for st in &entry_doc.styles {
        let Some(ref name) = st.name else { continue };
        if !seen.insert(name.clone()) {
            continue;
        }
        out.push(build_mixin(entry, name, name.clone(), st));
    }

    // 2. Imported public styles (`alias.styleName`)
    for imp in &entry_doc.imports {
        let Some((imp_file, imp_doc)) = graph.resolve_import_doc(entry, &imp.namespace) else {
            continue;
        };
        for st in &imp_doc.styles {
            if !st.is_public {
                continue;
            }
            let Some(ref name) = st.name else { continue };
            let qualified = format!("{}.{name}", imp.namespace);
            if !seen.insert(qualified.clone()) {
                continue;
            }
            out.push(build_mixin(&imp_file, name, qualified, st));
        }
    }

    out
}

fn collect_component_usages_in_el(
    graph: &PcGraph,
    file: &str,
    in_component: Option<&str>,
    el: &ElementNode,
    out: &mut BTreeMap<String, Vec<ComponentUsage>>,
) {
    if let Some((_, target_comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        out.entry(target_comp.name.clone()).or_default().push(ComponentUsage {
            file: file.to_string(),
            in_component: in_component.map(str::to_string),
            element_id: el.id.clone(),
            line: el.span.line,
        });
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => {
                collect_component_usages_in_el(graph, file, in_component, cel, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_usages_in_el(graph, file, in_component, nel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

/// Infer a single component's full [`ComponentInterface`].
pub fn infer_component_interface(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    import_alias: Option<String>,
    token_dependents: &mut BTreeMap<String, Vec<TokenDependent>>,
    depth: usize,
) -> ComponentInterface {
    let target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target().to_string())
        .unwrap_or_else(|| "any".to_string());

    // Build lookup set of declared prop identifiers (both bare and qualified `ns.prop`)
    let mut prop_keys: BTreeSet<String> = BTreeSet::new();
    let mut alias_to_id: BTreeMap<String, String> = BTreeMap::new();
    for (ns, p) in comp.all_props() {
        let qid = match ns {
            Some(ns_name) => format!("{ns_name}.{}", p.name),
            None => p.name.clone(),
        };
        prop_keys.insert(qid.clone());
        alias_to_id.insert(qid.clone(), qid.clone());
        alias_to_id.entry(p.name.clone()).or_insert(qid);
    }

    let mut usages_by_prop: BTreeMap<String, Vec<PropUsage>> = BTreeMap::new();
    let mut slots: Vec<InferredSlot> = Vec::new();
    let mut named_nodes: Vec<InferredNamedNode> = Vec::new();
    let mut referenced_tokens: BTreeSet<String> = BTreeSet::new();

    if let Some(ref root) = comp.render {
        walk_element_for_inference(
            graph,
            file,
            &comp.name,
            root,
            &alias_to_id,
            &mut usages_by_prop,
            &mut slots,
            &mut named_nodes,
            &mut referenced_tokens,
            token_dependents,
        );
    }

    let mut props = Vec::new();
    for (ns, p) in comp.all_props() {
        let qid = match ns {
            Some(ns_name) => format!("{ns_name}.{}", p.name),
            None => p.name.clone(),
        };
        let used_in = usages_by_prop.remove(&qid).unwrap_or_default();
        let mut constraints = extract_prop_constraints(graph, file, p, ns);

        // Track if prop default directly references a design token (e.g. `prop accent = var(theme.accent)`)
        let default_token = p.default.as_ref().and_then(extract_token_ref_path);
        if let Some(ref tok_path) = default_token {
            referenced_tokens.insert(tok_path.clone());
            record_token_dependent(
                token_dependents,
                tok_path,
                TokenDependent {
                    file: file.to_string(),
                    component: comp.name.clone(),
                    target_kind: "prop".to_string(),
                    target_name: qid.clone(),
                },
            );
        }

        let resolved_default = p.default.as_ref().map(|e| graph.resolve_expr(file, e));
        let default_value = resolved_default.as_ref().map(expr_to_json_value);
        let mut default_token_refs = BTreeMap::new();
        if let Some(ref def_expr) = p.default {
            collect_nested_token_refs(def_expr, "", &mut default_token_refs);
        }

        let (inferred_type, type_origin) = resolve_prop_inferred_type(
            graph,
            file,
            p,
            resolved_default.as_ref(),
            &constraints,
            &used_in,
            depth,
        );

        // Apply gentle default numeric bounds when inferred purely from an opacity/ratio usage site
        if matches!(inferred_type, InferredType::Number { .. })
            && constraints.min.is_none()
            && constraints.max.is_none()
            && used_in.iter().any(is_normalized_ratio_usage)
        {
            constraints.min = Some(0.0);
            constraints.max = Some(1.0);
        }

        let type_schema = p.type_expr.as_ref().map(|te| {
            let mut visited = BTreeSet::new();
            let base = resolve_type_schema(graph, file, te, &mut visited);
            if p.optional && !matches!(base, InferredTypeSchema::Optional { .. }) {
                InferredTypeSchema::Optional {
                    inner: Box::new(base),
                }
            } else {
                base
            }
        });
        let type_name = inferred_type.as_type_name().to_string();
        let ts_type = p
            .type_expr
            .as_ref()
            .map(type_expr_to_ts_type)
            .unwrap_or_else(|| inferred_type.to_ts_type());
        props.push(InferredProp {
            id: qid,
            name: p.name.clone(),
            namespace: ns.map(str::to_string),
            source_id: p.id.clone(),
            optional: p.optional,
            inferred_type,
            type_name,
            ts_type,
            type_expr: p.type_expr.clone(),
            type_schema,
            type_origin,
            default_value,
            default_token,
            default_token_refs,
            required: p.default.is_none() && !p.optional,
            constraints,
            used_in,
        });
    }

    let mut drivers_map: BTreeMap<String, InferredDriver> = BTreeMap::new();
    let mut variants = Vec::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, triggers } => {
                collect_drivers_from_triggers(triggers, &mut drivers_map);
                let derived = crate::typecheck::is_prop_derived_variant(comp, v);
                variants.push(InferredVariant::Boolean {
                    id: v.id.clone(),
                    name: name.clone(),
                    triggers: format_trigger_combos(triggers),
                    derived,
                });
            }
            VariantKind::Exclusive {
                group,
                states,
                initial,
                triggers,
                ..
            } => {
                collect_drivers_from_triggers(triggers, &mut drivers_map);
                variants.push(InferredVariant::Exclusive {
                    id: v.id.clone(),
                    group: group.clone(),
                    states: states.clone(),
                    initial: initial.clone(),
                    triggers: format_trigger_combos(triggers),
                });
            }
        }
    }

    for blend in &comp.blends {
        drivers_map
            .entry(blend.driver.clone())
            .or_insert_with(|| InferredDriver {
                id: blend.driver.clone(),
                source: "blend".to_string(),
            });
    }

    let transitions = comp
        .transitions
        .iter()
        .map(|tr| InferredTransition {
            from: tr.from.clone(),
            to: tr.to.clone(),
            bidirectional: tr.bidirectional,
            on_trigger: tr.on_trigger.clone(),
        })
        .collect();

    let doc_text = comp
        .doc
        .as_ref()
        .map(|d| d.text.trim().to_string())
        .filter(|s| !s.is_empty());

    let pkg_meta = graph.file_packages.get(file);
    ComponentInterface {
        file: file.to_string(),
        id: comp.id.clone(),
        name: comp.name.clone(),
        is_public: comp.is_public,
        target,
        root_tag: comp.render.as_ref().map(|r| r.tag.clone()),
        is_document_root: false,
        root_source_id: comp.render.as_ref().map(|r| r.id.clone()),
        import_alias,
        suggested_import_path: None,
        suggested_import_alias: None,
        package: pkg_meta.map(|p| p.name.clone()),
        read_only: pkg_meta.is_some_and(|p| p.is_read_only()),
        doc_text,
        implements: comp.implements.as_ref().map(|r| r.segments.join(".")),
        props,
        variants,
        slots,
        named_nodes,
        drivers: drivers_map.into_values().collect(),
        transitions,
        referenced_tokens: referenced_tokens.into_iter().collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_element_for_inference(
    graph: &PcGraph,
    file: &str,
    component_name: &str,
    el: &ElementNode,
    alias_to_id: &BTreeMap<String, String>,
    usages_by_prop: &mut BTreeMap<String, Vec<PropUsage>>,
    slots: &mut Vec<InferredSlot>,
    named_nodes: &mut Vec<InferredNamedNode>,
    referenced_tokens: &mut BTreeSet<String>,
    token_dependents: &mut BTreeMap<String, Vec<TokenDependent>>,
) {
    let is_component_ref = graph
        .resolve_component(file, el.namespace.as_deref(), &el.tag)
        .is_some();

    if let Some(ref node_name) = el.name {
        let comp_ref = if is_component_ref {
            Some(match &el.namespace {
                Some(ns) => format!("{ns}.{}", el.tag),
                None => el.tag.clone(),
            })
        } else {
            None
        };
        named_nodes.push(InferredNamedNode {
            name: node_name.clone(),
            source_id: el.id.clone(),
            tag: el.tag.clone(),
            component_ref: comp_ref,
        });
    }

    for (arg_name, expr) in &el.args {
        collect_tokens_in_expr(expr, file, component_name, "arg", arg_name, referenced_tokens, token_dependents);
        for prop_id in find_prop_refs_in_expr(expr, alias_to_id) {
            let usage = if is_component_ref {
                let comp_label = match &el.namespace {
                    Some(ns) => format!("{ns}.{}", el.tag),
                    None => el.tag.clone(),
                };
                PropUsage::ComponentArg {
                    component: comp_label,
                    arg: arg_name.clone(),
                    element_id: el.id.clone(),
                }
            } else {
                PropUsage::ElementArg {
                    tag: el.tag.clone(),
                    arg: arg_name.clone(),
                    element_id: el.id.clone(),
                }
            };
            usages_by_prop.entry(prop_id).or_default().push(usage);
        }
    }

    for st in &el.styles {
        for decl in &st.declarations {
            collect_tokens_in_expr(
                &decl.value,
                file,
                component_name,
                "style",
                &decl.name,
                referenced_tokens,
                token_dependents,
            );
            for prop_id in find_prop_refs_in_expr(&decl.value, alias_to_id) {
                usages_by_prop
                    .entry(prop_id)
                    .or_default()
                    .push(PropUsage::StyleDecl {
                        property: decl.name.clone(),
                        element_id: el.id.clone(),
                    });
            }
        }
    }

    for ov in &el.overrides {
        for (arg_name, expr) in &ov.attrs {
            collect_tokens_in_expr(expr, file, component_name, "override", arg_name, referenced_tokens, token_dependents);
            for prop_id in find_prop_refs_in_expr(expr, alias_to_id) {
                usages_by_prop
                    .entry(prop_id)
                    .or_default()
                    .push(PropUsage::ElementArg {
                        tag: el.tag.clone(),
                        arg: arg_name.clone(),
                        element_id: ov.id.clone(),
                    });
            }
        }
        for st in &ov.styles {
            for decl in &st.declarations {
                collect_tokens_in_expr(
                    &decl.value,
                    file,
                    component_name,
                    "override-style",
                    &decl.name,
                    referenced_tokens,
                    token_dependents,
                );
                for prop_id in find_prop_refs_in_expr(&decl.value, alias_to_id) {
                    usages_by_prop
                        .entry(prop_id)
                        .or_default()
                        .push(PropUsage::StyleDecl {
                            property: decl.name.clone(),
                            element_id: ov.id.clone(),
                        });
                }
            }
        }
        if let Some(ref txt) = ov.text {
            for prop_id in find_prop_refs_in_expr(txt, alias_to_id) {
                usages_by_prop
                    .entry(prop_id)
                    .or_default()
                    .push(PropUsage::TextContent {
                        node_id: ov.id.clone(),
                    });
            }
        }
    }

    for child in &el.children {
        walk_child_for_inference(
            graph,
            file,
            component_name,
            child,
            alias_to_id,
            usages_by_prop,
            slots,
            named_nodes,
            referenced_tokens,
            token_dependents,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_child_for_inference(
    graph: &PcGraph,
    file: &str,
    component_name: &str,
    child: &ChildNode,
    alias_to_id: &BTreeMap<String, String>,
    usages_by_prop: &mut BTreeMap<String, Vec<PropUsage>>,
    slots: &mut Vec<InferredSlot>,
    named_nodes: &mut Vec<InferredNamedNode>,
    referenced_tokens: &mut BTreeSet<String>,
    token_dependents: &mut BTreeMap<String, Vec<TokenDependent>>,
) {
    match child {
        ChildNode::Element(el) => walk_element_for_inference(
            graph,
            file,
            component_name,
            el,
            alias_to_id,
            usages_by_prop,
            slots,
            named_nodes,
            referenced_tokens,
            token_dependents,
        ),
        ChildNode::Text {
            id, value, styles, ..
        } => {
            for prop_id in find_prop_refs_in_expr(value, alias_to_id) {
                usages_by_prop
                    .entry(prop_id)
                    .or_default()
                    .push(PropUsage::TextContent {
                        node_id: id.clone(),
                    });
            }
            for st in styles {
                for decl in &st.declarations {
                    collect_tokens_in_expr(
                        &decl.value,
                        file,
                        component_name,
                        "text-style",
                        &decl.name,
                        referenced_tokens,
                        token_dependents,
                    );
                    for prop_id in find_prop_refs_in_expr(&decl.value, alias_to_id) {
                        usages_by_prop
                            .entry(prop_id)
                            .or_default()
                            .push(PropUsage::StyleDecl {
                                property: decl.name.clone(),
                                element_id: id.clone(),
                            });
                    }
                }
            }
        }
        ChildNode::Slot { id, name, children, .. } => {
            if !slots.iter().any(|s| s.name == *name) {
                slots.push(InferredSlot {
                    name: name.clone(),
                    source_id: id.clone(),
                    has_fallback: !children.is_empty(),
                });
            }
            for c in children {
                walk_child_for_inference(
                    graph,
                    file,
                    component_name,
                    c,
                    alias_to_id,
                    usages_by_prop,
                    slots,
                    named_nodes,
                    referenced_tokens,
                    token_dependents,
                );
            }
        }
        ChildNode::Insert { children, .. } => {
            for c in children {
                walk_child_for_inference(
                    graph,
                    file,
                    component_name,
                    c,
                    alias_to_id,
                    usages_by_prop,
                    slots,
                    named_nodes,
                    referenced_tokens,
                    token_dependents,
                );
            }
        }
    }
}

fn collect_nested_token_refs(expr: &Expr, prefix: &str, out: &mut BTreeMap<String, String>) {
    if let Expr::Map(entries) = expr {
        for (k, v) in entries {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            if let Some(tok) = extract_token_ref_path(v) {
                out.insert(path, format!("var({tok})"));
            } else {
                collect_nested_token_refs(v, &path, out);
            }
        }
    }
}

fn extract_token_ref_path(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Var(path) => Some(path.display()),
        _ => None,
    }
}

fn record_token_dependent(
    map: &mut BTreeMap<String, Vec<TokenDependent>>,
    tok_path: &str,
    dep: TokenDependent,
) {
    // Index by both full path (`theme.accent`) and leaf token name (`accent`) so
    // hot-reload reactors find dependents regardless of import alias.
    let keys = if let Some(leaf) = tok_path.rsplit('.').next() {
        if leaf != tok_path {
            vec![tok_path.to_string(), leaf.to_string()]
        } else {
            vec![tok_path.to_string()]
        }
    } else {
        vec![tok_path.to_string()]
    };
    for key in keys {
        let list = map.entry(key).or_default();
        if !list.contains(&dep) {
            list.push(dep.clone());
        }
    }
}

fn collect_tokens_in_expr(
    expr: &Expr,
    file: &str,
    component: &str,
    target_kind: &str,
    target_name: &str,
    referenced_tokens: &mut BTreeSet<String>,
    token_dependents: &mut BTreeMap<String, Vec<TokenDependent>>,
) {
    match expr {
        Expr::Var(path) => {
            let p = path.display();
            referenced_tokens.insert(p.clone());
            record_token_dependent(
                token_dependents,
                &p,
                TokenDependent {
                    file: file.to_string(),
                    component: component.to_string(),
                    target_kind: target_kind.to_string(),
                    target_name: target_name.to_string(),
                },
            );
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_tokens_in_expr(
                    &a.value,
                    file,
                    component,
                    target_kind,
                    target_name,
                    referenced_tokens,
                    token_dependents,
                );
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for i in items {
                collect_tokens_in_expr(
                    i,
                    file,
                    component,
                    target_kind,
                    target_name,
                    referenced_tokens,
                    token_dependents,
                );
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_tokens_in_expr(
                    v,
                    file,
                    component,
                    target_kind,
                    target_name,
                    referenced_tokens,
                    token_dependents,
                );
            }
        }
        Expr::Range { min, max } => {
            collect_tokens_in_expr(min, file, component, target_kind, target_name, referenced_tokens, token_dependents);
            collect_tokens_in_expr(max, file, component, target_kind, target_name, referenced_tokens, token_dependents);
        }
        _ => {}
    }
}

fn find_prop_refs_in_expr(expr: &Expr, alias_to_id: &BTreeMap<String, String>) -> Vec<String> {
    let mut found = Vec::new();
    collect_prop_refs_rec(expr, alias_to_id, &mut found);
    found
}

fn collect_prop_refs_rec(expr: &Expr, alias_to_id: &BTreeMap<String, String>, out: &mut Vec<String>) {
    match expr {
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(pid) = alias_to_id.get(&key) {
                if !out.contains(pid) {
                    out.push(pid.clone());
                }
            }
        }
        Expr::Keyword(word) => {
            let trimmed = word.strip_prefix('$').unwrap_or(word);
            if let Some(pid) = alias_to_id.get(trimmed) {
                if !out.contains(pid) {
                    out.push(pid.clone());
                }
            }
        }
        Expr::Var(path) => {
            let key = path.display();
            if let Some(pid) = alias_to_id.get(&key) {
                if !out.contains(pid) {
                    out.push(pid.clone());
                }
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_prop_refs_rec(&a.value, alias_to_id, out);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for i in items {
                collect_prop_refs_rec(i, alias_to_id, out);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_prop_refs_rec(v, alias_to_id, out);
            }
        }
        Expr::Range { min, max } => {
            collect_prop_refs_rec(min, alias_to_id, out);
            collect_prop_refs_rec(max, alias_to_id, out);
        }
        _ => {}
    }
}

fn extract_constraints_from_decls_and_doc(
    graph: &PcGraph,
    file: &str,
    constraints: &[Decl],
    doc: Option<&DocComment>,
    ns: Option<&str>,
) -> PropConstraints {
    let find_c = |name: &str| {
        constraints
            .iter()
            .find(|c| c.name == name)
            .map(|c| graph.resolve_expr(file, &c.value))
    };
    let mut c = PropConstraints::default();
    if let Some(Expr::Range { min, max }) = find_c("range") {
        c.min = min.as_f64();
        c.max = max.as_f64();
    }
    if let Some(v) = find_c("min") {
        c.min = v.as_f64();
    }
    if let Some(v) = find_c("max") {
        c.max = v.as_f64();
    }
    if let Some(v) = find_c("step") {
        c.step = v.as_f64();
    }
    if let Some(v) = find_c("sweet") {
        c.sweet = match v {
            Expr::Range { min, max } => match (min.as_f64(), max.as_f64()) {
                (Some(a), Some(b)) => Some([a, b]),
                _ => None,
            },
            Expr::List(items) if items.len() == 2 => match (items[0].as_f64(), items[1].as_f64()) {
                (Some(a), Some(b)) => Some([a, b]),
                _ => None,
            },
            _ => None,
        };
    }
    if let Some(Expr::List(items)) = find_c("options") {
        for item in items {
            if let Some(s) = item.as_str_like() {
                c.options.push(s.to_string());
            }
        }
    }
    if let Some(v) = find_c("label") {
        c.label = v.as_str_like().map(str::to_string);
    }
    if let Some(v) = find_c("group") {
        c.group = v.as_str_like().map(str::to_string);
    }
    if let Some(v) = find_c("role") {
        c.role = v.as_str_like().map(str::to_string);
    }
    if let Some(v) = find_c("control") {
        c.control = v.as_str_like().map(str::to_string);
    }
    if let Some(v) = find_c("unit") {
        c.unit = v.as_str_like().map(str::to_string);
    }
    if let Some(v) = find_c("row") {
        c.row = v.as_str_like().map(str::to_string);
    }
    if let Some(Expr::Bool(b)) = find_c("hidden") {
        c.hidden = b;
    }
    if let Some(doc) = doc {
        if c.min.is_none() || c.max.is_none() {
            if let Some([a, b]) = doc.range_annotation("range") {
                if c.min.is_none() {
                    c.min = Some(a);
                }
                if c.max.is_none() {
                    c.max = Some(b);
                }
            }
        }
        if c.min.is_none() {
            c.min = doc.number_annotation("min");
        }
        if c.max.is_none() {
            c.max = doc.number_annotation("max");
        }
        if c.step.is_none() {
            c.step = doc.number_annotation("step");
        }
        if c.sweet.is_none() {
            c.sweet = doc.range_annotation("sweet");
        }
        if c.control.is_none() {
            c.control = doc.string_annotation("control");
        }
        if c.unit.is_none() {
            c.unit = doc.string_annotation("unit");
        }
        if c.row.is_none() {
            c.row = doc.string_annotation("row");
        }
        if c.label.is_none() {
            c.label = doc.string_annotation("label");
        }
        if c.group.is_none() {
            c.group = doc.string_annotation("group");
        }
        if c.role.is_none() {
            c.role = doc.string_annotation("role");
        }
        if !c.hidden && doc.bool_annotation("hidden") == Some(true) {
            c.hidden = true;
        }
    }
    if c.group.is_none() {
        c.group = ns.map(str::to_string);
    }
    c
}

fn extract_prop_constraints(
    graph: &PcGraph,
    file: &str,
    prop: &PropDecl,
    ns: Option<&str>,
) -> PropConstraints {
    extract_constraints_from_decls_and_doc(graph, file, &prop.constraints, prop.doc.as_ref(), ns)
}

fn resolve_type_schema(
    graph: &PcGraph,
    file: &str,
    ty: &TypeExpr,
    visited: &mut BTreeSet<(String, String)>,
) -> InferredTypeSchema {
    match ty {
        TypeExpr::Primitive { primitive } => InferredTypeSchema::Primitive {
            primitive: *primitive,
        },
        TypeExpr::Literal { value } => InferredTypeSchema::Enum {
            options: vec![match value {
                TypeLiteral::Str(s) => s.clone(),
                other => other.format_inline(),
            }],
        },
        TypeExpr::Named { path } => {
            let Some((owner, qname, decl)) = graph.resolve_type_canonical(file, path) else {
                return InferredTypeSchema::Ref {
                    name: path.display(),
                };
            };
            let key = (owner.clone(), qname.clone());
            if !visited.insert(key.clone()) {
                return InferredTypeSchema::Ref {
                    name: path.display(),
                };
            }
            let mut inner = resolve_type_schema(graph, &owner, &decl.ty, visited);
            visited.remove(&key);
            match &mut inner {
                InferredTypeSchema::Record { name, .. }
                | InferredTypeSchema::DiscriminatedUnion { name, .. } => {
                    if name.is_none() {
                        *name = Some(decl.name.clone());
                    }
                }
                _ => {}
            }
            inner
        }
        TypeExpr::Record { fields } => InferredTypeSchema::Record {
            name: None,
            fields: fields
                .iter()
                .map(|f| resolve_type_field(graph, file, f, visited))
                .collect(),
        },
        TypeExpr::Array { element } => InferredTypeSchema::Array {
            element: Box::new(resolve_type_schema(graph, file, element, visited)),
        },
        TypeExpr::Tuple { elements } => InferredTypeSchema::Tuple {
            elements: elements
                .iter()
                .map(|e| resolve_type_schema(graph, file, e, visited))
                .collect(),
        },
        TypeExpr::Optional { inner } => InferredTypeSchema::Optional {
            inner: Box::new(resolve_type_schema(graph, file, inner, visited)),
        },
        TypeExpr::Union { variants } => {
            if crate::typecheck::is_literal_union(variants) {
                let options = variants
                    .iter()
                    .filter_map(|v| match v {
                        TypeExpr::Literal {
                            value: TypeLiteral::Str(s),
                        } => Some(s.clone()),
                        TypeExpr::Literal { value } => Some(value.format_inline()),
                        _ => None,
                    })
                    .collect();
                return InferredTypeSchema::Enum { options };
            }
            if let Some(du) = crate::typecheck::extract_discriminated_union(graph, file, variants) {
                let branches = du
                    .branches
                    .into_iter()
                    .map(|(tag, branch_owner, fields)| InferredUnionBranch {
                        tag,
                        fields: fields
                            .iter()
                            .map(|f| resolve_type_field(graph, &branch_owner, f, visited))
                            .collect(),
                    })
                    .collect();
                return InferredTypeSchema::DiscriminatedUnion {
                    name: None,
                    discriminator: du.discriminator,
                    branches,
                };
            }
            InferredTypeSchema::Ref {
                name: ty.format_inline(),
            }
        }
    }
}

fn resolve_type_field(
    graph: &PcGraph,
    file: &str,
    field: &TypeField,
    visited: &mut BTreeSet<(String, String)>,
) -> InferredTypeField {
    let schema = resolve_type_schema(graph, file, &field.ty, visited);
    let constraints = extract_constraints_from_decls_and_doc(
        graph,
        file,
        &field.constraints,
        field.doc.as_ref(),
        None,
    );
    let doc_text = field
        .doc
        .as_ref()
        .map(|d| d.text.trim().to_string())
        .filter(|s| !s.is_empty());
    InferredTypeField {
        name: field.name.clone(),
        optional: field.optional,
        type_expr: field.ty.clone(),
        schema,
        constraints,
        doc_text,
    }
}

fn collect_visible_inferred_types(graph: &PcGraph, entry_file: &str) -> Vec<InferredTypeDecl> {
    let mut out = Vec::new();
    let Some(doc) = graph.documents.get(entry_file) else {
        return out;
    };
    push_doc_types(graph, entry_file, doc, "", false, &mut out);
    for imp in &doc.imports {
        if let Some((target_file, target_doc)) = graph.resolve_import_doc(entry_file, &imp.namespace)
        {
            push_doc_types(
                graph,
                &target_file,
                target_doc,
                &imp.namespace,
                true,
                &mut out,
            );
        }
    }
    out
}

fn push_doc_types(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    prefix: &str,
    require_public: bool,
    out: &mut Vec<InferredTypeDecl>,
) {
    for td in &doc.types {
        if !require_public || td.is_public {
            let qualified_name = if prefix.is_empty() {
                td.name.clone()
            } else {
                format!("{prefix}.{}", td.name)
            };
            let mut visited = BTreeSet::new();
            visited.insert((file.to_string(), td.name.clone()));
            let mut schema = resolve_type_schema(graph, file, &td.ty, &mut visited);
            match &mut schema {
                InferredTypeSchema::Record { name, .. }
                | InferredTypeSchema::DiscriminatedUnion { name, .. } => {
                    if name.is_none() {
                        *name = Some(td.name.clone());
                    }
                }
                _ => {}
            }
            out.push(InferredTypeDecl {
                name: td.name.clone(),
                qualified_name,
                file: file.to_string(),
                is_public: td.is_public,
                type_expr: td.ty.clone(),
                schema,
                doc_text: td
                    .doc
                    .as_ref()
                    .map(|d| d.text.trim().to_string())
                    .filter(|s| !s.is_empty()),
            });
        }
    }
    for ns in &doc.namespaces {
        if !require_public || ns.is_public {
            let next = if prefix.is_empty() {
                ns.name.clone()
            } else {
                format!("{prefix}.{}", ns.name)
            };
            push_ns_types(graph, file, ns, &next, require_public, out);
        }
    }
}

fn push_ns_types(
    graph: &PcGraph,
    file: &str,
    ns: &NamespaceDecl,
    prefix: &str,
    require_public: bool,
    out: &mut Vec<InferredTypeDecl>,
) {
    for td in &ns.types {
        if !require_public || td.is_public {
            let qualified_name = format!("{prefix}.{}", td.name);
            let mut visited = BTreeSet::new();
            visited.insert((file.to_string(), qualified_name.clone()));
            let mut schema = resolve_type_schema(graph, file, &td.ty, &mut visited);
            match &mut schema {
                InferredTypeSchema::Record { name, .. }
                | InferredTypeSchema::DiscriminatedUnion { name, .. } => {
                    if name.is_none() {
                        *name = Some(td.name.clone());
                    }
                }
                _ => {}
            }
            out.push(InferredTypeDecl {
                name: td.name.clone(),
                qualified_name,
                file: file.to_string(),
                is_public: td.is_public,
                type_expr: td.ty.clone(),
                schema,
                doc_text: td
                    .doc
                    .as_ref()
                    .map(|d| d.text.trim().to_string())
                    .filter(|s| !s.is_empty()),
            });
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            push_ns_types(graph, file, child, &next, require_public, out);
        }
    }
}

/// Convert a Paperclip [`TypeExpr`] to its canonical TypeScript representation.
pub fn type_expr_to_ts_type(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Color | PrimitiveType::Asset => {
                "string".to_string()
            }
            PrimitiveType::Seed => "string | number".to_string(),
            PrimitiveType::Int | PrimitiveType::Number => "number".to_string(),
            PrimitiveType::Bool => "boolean".to_string(),
            PrimitiveType::Length | PrimitiveType::Percent | PrimitiveType::Angle => {
                "number | string".to_string()
            }
            PrimitiveType::Insets => {
                "number | string | { top: number | string; right: number | string; bottom: number | string; left: number | string }"
                    .to_string()
            }
            PrimitiveType::Vec2 => "[number, number]".to_string(),
            PrimitiveType::Vec3 => "[number, number, number]".to_string(),
            PrimitiveType::Slot => "unknown".to_string(),
        },
        TypeExpr::Literal { value } => value.format_inline(),
        TypeExpr::Named { path } => path.display(),
        TypeExpr::Record { fields } => {
            if fields.is_empty() {
                "Record<string, never>".to_string()
            } else {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| {
                        let opt = if f.optional { "?" } else { "" };
                        format!("{}{}: {}", f.name, opt, type_expr_to_ts_type(&f.ty))
                    })
                    .collect();
                format!("{{ {} }}", parts.join("; "))
            }
        }
        TypeExpr::Array { element } => match element.as_ref() {
            TypeExpr::Union { .. } | TypeExpr::Optional { .. } => {
                format!("({})[]", type_expr_to_ts_type(element))
            }
            _ => format!("{}[]", type_expr_to_ts_type(element)),
        },
        TypeExpr::Tuple { elements } => format!(
            "[{}]",
            elements
                .iter()
                .map(type_expr_to_ts_type)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeExpr::Union { variants } => variants
            .iter()
            .map(type_expr_to_ts_type)
            .collect::<Vec<_>>()
            .join(" | "),
        TypeExpr::Optional { inner } => format!("{} | undefined", type_expr_to_ts_type(inner)),
    }
}

fn inferred_type_from_type_expr(graph: &PcGraph, file: &str, ty: &TypeExpr) -> InferredType {
    let Some((_, resolved)) = graph.resolve_type_expr(file, ty) else {
        return InferredType::Unknown;
    };
    match resolved {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Seed | PrimitiveType::Asset | PrimitiveType::Slot => {
                InferredType::String
            }
            PrimitiveType::Int | PrimitiveType::Number | PrimitiveType::Length => {
                InferredType::Number { unit: None }
            }
            PrimitiveType::Percent => InferredType::Number {
                unit: Some("%".to_string()),
            },
            PrimitiveType::Angle => InferredType::Angle {
                unit: Some("deg".to_string()),
            },
            PrimitiveType::Bool => InferredType::Bool,
            PrimitiveType::Color => InferredType::Color,
            PrimitiveType::Vec2 => InferredType::Vec2,
            PrimitiveType::Vec3 => InferredType::Vec3,
            PrimitiveType::Insets => InferredType::Object,
        },
        TypeExpr::Literal { value } => match value {
            TypeLiteral::Str(s) => InferredType::Enum { options: vec![s] },
            TypeLiteral::Int(_) | TypeLiteral::Number(_) => InferredType::Number { unit: None },
            TypeLiteral::Bool(_) => InferredType::Bool,
        },
        TypeExpr::Record { .. } => InferredType::Object,
        TypeExpr::Array { .. } => InferredType::List,
        TypeExpr::Tuple { elements } => match elements.len() {
            2 => InferredType::Vec2,
            3 => InferredType::Vec3,
            _ => InferredType::List,
        },
        TypeExpr::Union { variants } => {
            if crate::typecheck::is_literal_union(&variants) {
                let options = variants
                    .iter()
                    .filter_map(|v| match v {
                        TypeExpr::Literal {
                            value: TypeLiteral::Str(s),
                        } => Some(s.clone()),
                        TypeExpr::Literal { value } => Some(value.format_inline()),
                        _ => None,
                    })
                    .collect();
                InferredType::Enum { options }
            } else {
                InferredType::Object
            }
        }
        TypeExpr::Optional { inner } => inferred_type_from_type_expr(graph, file, &inner),
        TypeExpr::Named { .. } => InferredType::Unknown,
    }
}

fn parse_explicit_type(explicit: &str, options: &[String]) -> InferredType {
    match explicit.trim().to_ascii_lowercase().as_str() {
        "number" | "float" | "int" | "f32" | "f64" | "length" | "size" => {
            InferredType::Number { unit: None }
        }
        "angle" | "deg" | "rad" => InferredType::Angle { unit: None },
        "color" | "colour" | "hex" => InferredType::Color,
        "bool" | "boolean" => InferredType::Bool,
        "enum" => InferredType::Enum {
            options: options.to_vec(),
        },
        "vec2" => InferredType::Vec2,
        "vec3" => InferredType::Vec3,
        "list" | "array" => InferredType::List,
        "object" | "map" => InferredType::Object,
        "string" | "str" | "text" | "seed" => InferredType::String,
        _ => InferredType::String,
    }
}

/// Infer an [`InferredType`] directly from a resolved [`Expr`].
pub fn infer_type_from_expr(expr: &Expr) -> InferredType {
    match expr {
        Expr::HexColor(_) => InferredType::Color,
        Expr::Bool(_) => InferredType::Bool,
        Expr::Number(_) => InferredType::Number { unit: None },
        Expr::Measurement { unit, .. } => {
            if unit == "deg" || unit == "rad" || unit == "turn" {
                InferredType::Angle {
                    unit: Some(unit.clone()),
                }
            } else {
                InferredType::Number {
                    unit: Some(unit.clone()),
                }
            }
        }
        Expr::List(items) if !items.is_empty() && items.iter().all(|i| i.as_f64().is_some()) => {
            match items.len() {
                2 => InferredType::Vec2,
                3 => InferredType::Vec3,
                _ => InferredType::List,
            }
        }
        Expr::List(_) => InferredType::List,
        Expr::Map(_) => InferredType::Object,
        Expr::FunctionCall { name, .. }
            if matches!(
                name.as_str(),
                "rgb" | "rgba" | "hsl" | "hsla" | "oklch" | "color-mix"
            ) =>
        {
            InferredType::Color
        }
        Expr::Str(_) | Expr::Keyword(_) | Expr::Raw(_) => InferredType::String,
        _ => InferredType::Unknown,
    }
}

fn resolve_prop_inferred_type(
    graph: &PcGraph,
    file: &str,
    prop: &PropDecl,
    resolved_default: Option<&Expr>,
    constraints: &PropConstraints,
    used_in: &[PropUsage],
    depth: usize,
) -> (InferredType, TypeOrigin) {
    if let Some(ref te) = prop.type_expr {
        let inferred = inferred_type_from_type_expr(graph, file, te);
        if inferred != InferredType::Unknown {
            return (inferred, TypeOrigin::Explicit);
        }
    }
    if let Some(ref explicit) = prop.prop_type {
        return (
            parse_explicit_type(explicit, &constraints.options),
            TypeOrigin::Explicit,
        );
    }
    if !constraints.options.is_empty() {
        return (
            InferredType::Enum {
                options: constraints.options.clone(),
            },
            TypeOrigin::Constraint,
        );
    }
    if let Some(def) = resolved_default {
        let from_def = infer_type_from_expr(def);
        if from_def != InferredType::Unknown {
            return (from_def, TypeOrigin::DefaultValue);
        }
    }
    // Usage-based AST inference when default/type is omitted!
    for usage in used_in {
        if let Some(ty) = infer_type_from_usage(graph, file, usage, depth) {
            return (ty, TypeOrigin::UsageSite);
        }
    }
    if constraints.min.is_some() || constraints.max.is_some() || constraints.step.is_some() {
        return (InferredType::Number { unit: None }, TypeOrigin::Constraint);
    }
    (InferredType::String, TypeOrigin::Fallback)
}

fn infer_type_from_usage(
    graph: &PcGraph,
    file: &str,
    usage: &PropUsage,
    depth: usize,
) -> Option<InferredType> {
    match usage {
        PropUsage::TextContent { .. } => Some(InferredType::String),
        PropUsage::ComponentArg { component, arg, .. } if depth < 4 => {
            let (ns, name) = match component.split_once('.') {
                Some((a, b)) => (Some(a), b),
                None => (None, component.as_str()),
            };
            let (target_file, target_comp) = graph.resolve_component(file, ns, name)?;
            let mut dummy_deps = BTreeMap::new();
            let target_iface = infer_component_interface(
                graph,
                &target_file,
                target_comp,
                None,
                &mut dummy_deps,
                depth + 1,
            );
            target_iface
                .props
                .into_iter()
                .find(|p| p.name == *arg || p.id == *arg)
                .map(|p| p.inferred_type)
        }
        PropUsage::StyleDecl { property, .. } | PropUsage::ElementArg { arg: property, .. } => {
            infer_type_from_property_name(property)
        }
        _ => None,
    }
}

fn infer_type_from_property_name(raw: &str) -> Option<InferredType> {
    let key = raw.trim().to_ascii_lowercase();
    if matches!(
        key.as_str(),
        "color"
            | "colour"
            | "background"
            | "background-color"
            | "border-color"
            | "outline-color"
            | "fill"
            | "stroke"
            | "tint"
            | "bg"
            | "ground"
            | "accent"
    ) || key.ends_with("-color")
        || key.ends_with("color")
    {
        return Some(InferredType::Color);
    }
    if matches!(key.as_str(), "angle" | "rotate" | "rotation" | "hue") {
        return Some(InferredType::Angle { unit: None });
    }
    if matches!(key.as_str(), "at" | "offset" | "parallax" | "drift") {
        return Some(InferredType::Vec2);
    }
    if matches!(key.as_str(), "axis" | "move") {
        return Some(InferredType::Vec3);
    }
    if matches!(
        key.as_str(),
        "solid" | "returns" | "loop" | "reverse" | "visible" | "disabled" | "checked" | "hidden"
    ) {
        return Some(InferredType::Bool);
    }
    if matches!(
        key.as_str(),
        "opacity"
            | "alpha"
            | "width"
            | "height"
            | "size"
            | "padding"
            | "margin"
            | "gap"
            | "radius"
            | "border-radius"
            | "font-size"
            | "line-height"
            | "z-index"
            | "duration"
            | "speed"
            | "dots"
            | "brush"
            | "depth"
            | "scale"
            | "far"
            | "waves"
            | "paper"
            | "relief"
            | "dab"
            | "grain"
            | "dry"
            | "twinkle"
            | "glow"
            | "vivid"
    ) {
        return Some(InferredType::Number { unit: None });
    }
    if matches!(
        key.as_str(),
        "label" | "title" | "name" | "src" | "href" | "alt" | "placeholder" | "text"
    ) {
        return Some(InferredType::String);
    }
    None
}

fn is_normalized_ratio_usage(usage: &PropUsage) -> bool {
    match usage {
        PropUsage::StyleDecl { property, .. } | PropUsage::ElementArg { arg: property, .. } => {
            matches!(
                property.to_ascii_lowercase().as_str(),
                "opacity" | "alpha" | "paper" | "relief" | "dab" | "grain" | "dry" | "twinkle"
            )
        }
        _ => false,
    }
}

fn collect_drivers_from_triggers(
    combos: &[Vec<TriggerAtom>],
    out: &mut BTreeMap<String, InferredDriver>,
) {
    for combo in combos {
        for atom in combo {
            if let TriggerAtom::Compare { left, .. } = atom {
                let id = left.display();
                out.entry(id.clone()).or_insert_with(|| InferredDriver {
                    id,
                    source: "trigger".to_string(),
                });
            }
        }
    }
}

fn format_trigger_combos(combos: &[Vec<TriggerAtom>]) -> Vec<String> {
    combos
        .iter()
        .map(|combo| {
            combo
                .iter()
                .map(|atom| match atom {
                    TriggerAtom::Str(s) => s.clone(),
                    TriggerAtom::Reference(r) => r.display(),
                    TriggerAtom::Bool(b) => b.to_string(),
                    TriggerAtom::Call { name, args } => {
                        let rendered_args: Vec<String> = args
                            .iter()
                            .map(|a| expr_to_json_value(&a.value).to_string())
                            .collect();
                        format!("{name}({})", rendered_args.join(", "))
                    }
                    TriggerAtom::Compare { left, op, right } => {
                        format!("{} {op} {}", left.display(), expr_to_json_value(right))
                    }
                })
                .collect::<Vec<_>>()
                .join(" + ")
        })
        .collect()
}

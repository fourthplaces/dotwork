//! `target html` lowerer (Benchmark #1): lowers `.pc` documents into explicit zero-cascade
//! scoped DOM + CSS stylesheets, one-way React/TSX codegen, and self-contained HTML previews.
//!
//! Features:
//! - True DNF variant/trigger compilation (`style variant a + b, c + d, e, f`) with Cartesian
//!   product across manual + triggered variants (`:hover`, `:focus-visible`, `.dark &`,
//!   `@media`, `@container`, `@supports`, `true`).
//! - Instance-scoped `override a.b.c` (never leaks across sibling instances).
//! - `:root` CSS custom properties for visible tokens with safe compile-time fallbacks.
//! - Physical spring `linear(...)` easings (closed-form perceptual `(duration, bounce)`
//!   oscillator) & scroll blends.
//! - Cross-target mounting: `target html` components can import & mount components from other
//!   targets with typed props via configurable [`MountCodegen`].

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use paperclip::assets::{
    css_font_format, is_external_or_data_url, AssetResolver, NoopAssetResolver,
};
use paperclip::ast::{expr_to_json_value, expr_to_seconds, *};
use paperclip::config::FontConfig;
use paperclip::expand::{make_virt_id, SlotState, MAX_EXPANSION_DEPTH};
use paperclip::semantic::PcGraph;
use paperclip::serialize::{format_expr, format_number};
use paperclip::engine::{BindingSource, MountInterface, VariantPin};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssRule {
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<String>,
    /// When `true`, wraps this rule inside `@starting-style { ... }` and emits it strictly after
    /// non-starting-style rules so entry animations fire reliably in browsers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starting_style: bool,
    /// Optional CSS `@position-try <name>` wrapper for anchor positioning fallbacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_try: Option<String>,
    pub declarations: Vec<(String, String)>,
}

/// Exported `public style <name>` compiled into atomic class entries for deterministic
/// last-wins composition via `pcStyle(...)` in TypeScript/React.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedStyle {
    pub name: String,
    /// Map from canonical `(condition_key|longhand_prop)` slot key -> deterministic atomic class name.
    pub entries: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoweredScript {
    pub src: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Structured per-part override metadata emitted onto React component calls
/// so `override path.to.part { text ...; attr: ...; variant ... }` compiles
/// losslessly into typed React props (including N-hop nested components).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactPartOverride {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, Expr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Expr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class_names: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bool_variants: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exclusive_variants: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nested: BTreeMap<String, ReactPartOverride>,
}

impl ReactPartOverride {
    pub fn is_empty(&self) -> bool {
        self.attrs.is_empty()
            && self.text.is_none()
            && self.class_names.is_empty()
            && self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
            && self.nested.is_empty()
    }
}

/// Preserved component instantiation metadata for React/framework codegen while
/// `HtmlNode::Element` still carries the flattened DOM for live Shadow DOM preview & diffing.
/// External target binding for bodyless `script(...)` components (`render: None`).
/// Caller-site codegen emits direct ES imports (`import { Card } from "@fourthplaces/prism-ui"`)
/// instead of barrel re-exports from declaration-only `.pc` files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalReactBinding {
    /// Package or module specifier (e.g. `"@fourthplaces/prism-ui"`).
    pub src: String,
    /// Exported symbol name (e.g. `"Card"`), or default local hint when `is_default` is true.
    pub export_name: String,
    /// True when importing the module's default export (`import Card from "..."`).
    #[serde(default)]
    pub is_default: bool,
    /// Outer style attachment mode (`"direct"` default, or `"wrapper"` wrapping only call sites with outer `style`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_mode: Option<String>,
    /// Dev-only provenance attachment (`"wrapper"` default `display: contents`, `"attr"` React Aria collection-safe, or `"none"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_mode: Option<String>,
    /// True when the caller attached outer `style { ... }` rules onto this call site.
    #[serde(default)]
    pub has_outer_styles: bool,
    /// True when `@trapsFocus` is declared on the component doc comment.
    #[serde(default)]
    pub traps_focus: bool,
    /// Optional `@reveal(ancestor: <Self>, prop: <p>, value: <v>)` rule as `(prop, json_value)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal_rule: Option<(String, String)>,
    /// Optional render-prop slot parameter lists (`slotRenderParams: { footer: ["close"] }`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slot_render_params: BTreeMap<String, Vec<String>>,
    /// Declared disabled prop name on the external React component (`"isDisabled"` or `"disabled"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_prop: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactComponentCall {
    pub component_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_namespace: Option<String>,
    pub scope_class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_name: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub static_args: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub static_expr_args: BTreeMap<String, Expr>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prop_args: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bool_variants: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, Vec<HtmlNode>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub explicit_empty_slots: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part_overrides: BTreeMap<String, ReactPartOverride>,
    /// Direct external component import binding when the target component has `render: None` + `script(...)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_script: Option<ExternalReactBinding>,
    /// Prop values resolved to imported JS symbols (e.g. `icon(react: "@fourthplaces/prism-ui#AddIcon")` -> `icon={AddIcon}`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub external_symbol_args: BTreeMap<String, (String, String)>,
    /// Signal forwards declared directly on this component call (`on press -> save`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signal_forwards: Vec<paperclip::SignalForward>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcModuleImport {
    pub namespace: String,
    pub path: String,
    pub has_html_components: bool,
    pub has_tokens: bool,
    #[serde(default)]
    pub has_public_types: bool,
    /// Resolved JS/TSX module specifier when importing from a Paperclip package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub react_import: Option<String>,
    /// Resolved CSS module specifier when importing tokens from a Paperclip package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_import: Option<String>,
    /// Actionable warning when the target package's `package.json#exports` blocks the emitted subpath.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exports_warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentRefMeta {
    pub file: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HtmlNode {
    Element {
        source_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        virt_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_file: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        instance_path: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component_ref: Option<ComponentRefMeta>,
        tag: String,
        class_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attrs: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attr_props: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        react_instance: Option<ReactComponentCall>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<HtmlNode>,
    },
    Text {
        source_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        virt_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_file: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        instance_path: Vec<String>,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prop_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        class_name: Option<String>,
    },
    /// Opening DOM Comment anchor for a Paperclip `slot` boundary (valid inside `<select>`,
    /// `<table>`, `<svg>`, encloses bare DOM `Text` nodes, nests arbitrarily, and never perturbs
    /// CSS `:empty` / `:*-child` selectors).
    SlotStart {
        virt_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_id: Option<String>,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner_virt_id: Option<String>,
        state: SlotState,
    },
    /// Closing DOM Comment anchor paired with [`HtmlNode::SlotStart`].
    SlotEnd {
        virt_id: String,
        name: String,
    },
    /// Cross-target mount of another target renderer component directly inside an HTML/React tree.
    MountedTarget {
        /// Per-instance virtual identity (`make_virt_id`), unique even when the same component
        /// is mounted multiple times on a single page or inside repeated instances.
        #[serde(default)]
        virt_id: String,
        source_id: String,
        target: String,
        component_name: String,
        source_file: String,
        class_name: String,
        /// Resolved base value snapshot (keyed by canonical `.pc` prop name).
        #[serde(default)]
        params: Map<String, Value>,
        /// Authoritative engine-neutral argument bindings (`Literal | Token | HostProp`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        bindings: BTreeMap<String, BindingSource>,
        /// Authoritative pinned variant states (`On | State`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pins: BTreeMap<String, VariantPin>,
        /// Backwards-compatible boolean variant flag snapshot.
        #[serde(default)]
        variants: BTreeMap<String, bool>,
        /// Optional wrapped semantic HTML children when this mount acts as a mixed-media wrapper.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<HtmlNode>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoweredComponent {
    pub name: String,
    pub is_public: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(Option<String>, PropDecl, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<paperclip::SignalDecl>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub signal_forwards: BTreeMap<String, Vec<paperclip::SignalForward>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<VariantDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<LoweredScript>,
    /// `(prop_path, css_var_name)` pairs for dynamic prop/member style bindings (`--pc-<prop>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dynamic_css_vars: Vec<(String, String)>,
    /// CSS formatter helper kind per dynamic prop path (`"len"`, `"angle"`, `"insets"`, `"raw"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dynamic_var_formats: BTreeMap<String, String>,
    /// Narrowing guard triggers for member-path dynamic vars declared inside prop-triggered variants.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dynamic_var_guards: BTreeMap<String, Vec<Vec<TriggerAtom>>>,
    /// Prop-derived boolean variants (`variant isFlex trigger { layout.display == "flex" }`)
    /// computed from props rather than exposed as independent manual flags on `Base*Props`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub derived_variants: BTreeMap<String, Vec<Vec<TriggerAtom>>>,
    /// Animation-pose boolean variants referenced only by `blend` or `transition` stops
    /// (compiled directly into CSS `@keyframes`, never exposed as public React props).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub blend_driven_variants: BTreeSet<String>,
    /// Resolved default expressions for component props (used when emitting runtime defaults for
    /// derived triggers and member-path bindings).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_prop_defaults: BTreeMap<String, Expr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameBounds>,
    pub root: HtmlNode,
    pub root_class: String,
}

/// A compiled font declaration ready for `<head>` `<link>` injection or `@font-face` CSS emission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledFont {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stylesheet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unicode_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_rule: Option<String>,
}

/// Options for [`lower_html_css_with_options`]: pluggable asset resolution + project-level fonts/styles.
pub struct HtmlLowerOptions<'a> {
    pub asset_resolver: &'a dyn AssetResolver,
    /// Project-level font declarations (from `dotwork.toml` or `.dotproj/project.json`).
    pub extra_fonts: &'a [FontConfig],
    /// Project-level global stylesheet URLs or inline CSS paths.
    pub global_styles: &'a [String],
    /// Optional readable CSS custom property prefix (e.g. `Some("dw")` -> `--dw-surface`).
    pub token_prefix: Option<&'a str>,
    /// When `true` (default, for self-contained Shadow DOM / live previews), emit `:root` and
    /// `token variant` rules for all transitively imported tokens. When `false` (multi-file
    /// React/CSS builds), only emit `:root` rules for tokens defined by the entry file and let
    /// React codegen emit `import "./tokens.pc.css";` for imported token files.
    pub emit_imported_tokens: bool,
    /// When `true` (default, for self-contained Shadow DOM / live previews), emit base CSS rules
    /// for imported components inline. When `false` (multi-file React/CSS builds), only emit base
    /// CSS for components declared in `graph.entry` (wrapped in `@layer pc.base`), while keeping
    /// instance `override` rules unlayered so overrides beat kit variants regardless of CSS order.
    pub emit_imported_component_css: bool,
    /// CSS emission mode (`Standard` scoped rules vs `Atomic` deduplicated classes).
    pub css_mode: paperclip::CssMode,
    /// Optional target fallback chain (from `dotwork.toml` `[target.name, ...target.fallback]`)
    /// used to resolve target-keyed `select(...)` expressions in priority order.
    pub target_chain: &'a [String],
    /// When `true` (Studio live preview / `HtmlTargetEngine`), emit only live DOM + CSS rules and
    /// omit React TSX/DTS codegen metadata (`react_instance.slots`, `attr_props`, `props`, `types`,
    /// `public_styles`, `resolved_prop_defaults`, and redundant formatted `css` string).
    /// Eliminates $O(2^D)$ slotted VDOM duplication and ~3–5× JSON payload bloat.
    pub preview_mode: bool,
}

static NOOP_ASSET_RESOLVER: NoopAssetResolver = NoopAssetResolver;

impl Default for HtmlLowerOptions<'static> {
    fn default() -> Self {
        Self {
            asset_resolver: &NOOP_ASSET_RESOLVER,
            extra_fonts: &[],
            global_styles: &[],
            token_prefix: None,
            emit_imported_tokens: true,
            emit_imported_component_css: true,
            css_mode: paperclip::CssMode::Standard,
            target_chain: &[],
            preview_mode: false,
        }
    }
}

/// Format a canonical token CSS custom property name (without leading `--`), applying an
/// optional readable prefix (e.g. `format_token_css_var(Some("dw"), "surface")` -> `"dw-surface"`).
/// Idempotent with respect to any accidental leading dashes so it never produces `----`.
pub fn format_token_css_var(prefix: Option<&str>, canonical_var: &str) -> String {
    let base = sanitize_css_var_stem(canonical_var);
    match prefix
        .map(str::trim)
        .map(|p| p.trim_start_matches('-'))
        .filter(|p| !p.is_empty())
    {
        Some(p) => format!("{}-{base}", sanitize_css_var(p)),
        None => base,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledHtmlTimelineStop {
    pub id: String,
    pub label: String,
    pub percent: f64,
    pub time_seconds: f64,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledHtmlTimelineKeyframe {
    pub id: String,
    pub node_id: String,
    pub time_seconds: f64,
    pub properties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledHtmlTimeline {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub component_name: String,
    pub root_class: String,
    pub driver: String,
    pub duration_seconds: f64,
    pub loop_mode: String,
    pub easing: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_variant: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframe_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<CompiledHtmlTimelineStop>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframes: Vec<CompiledHtmlTimelineKeyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlCssOutput {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<PcModuleImport>,
    /// Top-level `type` declarations in the entry file (emitted as `export type` / `type` in TS).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<TypeDecl>,
    /// Namespaced `type` declarations in the entry file (`(namespace_path, types)`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_namespaces: Vec<(String, Vec<TypeDecl>)>,
    /// Public tokens declared directly in the entry file: `(name, css_var_name)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_tokens: Vec<(String, String)>,
    /// Public styles declared directly in the entry file, exported as composable `PcStyle` handles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_styles: Vec<ExportedStyle>,
    /// CSS `@property` registrations emitted for explicitly typed animatable design tokens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_rules: Vec<String>,
    /// Compiled fonts from imported/local `.pc` `font` declarations and project config.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<CompiledFont>,
    /// Resolved project-level global stylesheet URLs or raw CSS text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_styles: Vec<String>,
    pub components: Vec<LoweredComponent>,
    pub frames: Vec<(Option<FrameBounds>, HtmlNode)>,
    pub rules: Vec<CssRule>,
    pub keyframes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timelines: Vec<CompiledHtmlTimeline>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub css: String,
    /// Non-inlined assets to emit to disk when compiling with a file-emitting [`AssetResolver`].
    #[serde(skip)]
    pub emitted_assets: Vec<(String, Vec<u8>)>,
    /// True when `:root` rules for imported token files were omitted so TSX emits CSS imports.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external_token_imports: bool,
    /// Configured readable CSS token prefix (e.g. `Some("dw")`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
}

pub fn lower_html_css(graph: &PcGraph) -> Result<HtmlCssOutput, String> {
    lower_html_css_with_options(graph, &HtmlLowerOptions::default())
}

pub fn lower_html_css_with_options(
    graph: &PcGraph,
    options: &HtmlLowerOptions<'_>,
) -> Result<HtmlCssOutput, String> {
    let doc = graph.entry_doc()?;
    let target = doc.effective_target();
    if target != "html" && target != "any" {
        return Err(format!(
            "cannot lower `.pc` file with `target {target}` through HTML/CSS lowerer"
        ));
    }

    let graph_has_container_queries = graph.documents.values().any(|d| {
        d.components
            .iter()
            .any(component_decl_uses_container_query)
    });

    let mut ctx = CssLowerCtx {
        graph,
        asset_resolver: options.asset_resolver,
        token_prefix: options.token_prefix,
        emit_imported_tokens: options.emit_imported_tokens,
        emit_imported_component_css: options.emit_imported_component_css,
        target_chain: options.target_chain,
        preview_mode: options.preview_mode,
        graph_has_container_queries,
        emitted_assets: Vec::new(),
        emitted_asset_paths: BTreeSet::new(),
        rules: Vec::new(),
        keyframes: Vec::new(),
        property_rules: Vec::new(),
        emitted_atomic_classes: BTreeSet::new(),
        timelines: Vec::new(),
        current_dynamic_vars: BTreeMap::new(),
        current_dynamic_var_formats: BTreeMap::new(),
        current_dynamic_var_guards: BTreeMap::new(),
        active_components: BTreeSet::new(),
        emitted_component_css: BTreeSet::new(),
        component_dynamic_vars: BTreeMap::new(),
        instance_stack: Vec::new(),
    };

    // Collect deduplicated fonts from project config + reachable `.pc` `font` declarations.
    let mut fonts = Vec::new();
    let mut seen_fonts = BTreeSet::new();
    for fcfg in options.extra_fonts {
        if let Some(cf) = ctx.compile_font_config("", fcfg) {
            let key = font_dedup_key(&cf);
            if seen_fonts.insert(key) {
                fonts.push(cf);
            }
        }
    }
    for (owner_file, fdecl) in graph.collect_fonts() {
        if let Some(cf) = ctx.compile_font_decl(&owner_file, fdecl) {
            let key = font_dedup_key(&cf);
            if seen_fonts.insert(key) {
                fonts.push(cf);
            }
        }
    }
    let global_styles: Vec<String> = options
        .global_styles
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // Emit `:root` CSS custom properties using canonical file-owned token names so global
    // `token variant` overrides switch every consumer regardless of local import aliases.
    // Cross-file CSS custom property collisions are a hard build error.
    let canonical_tokens = graph.collect_canonical_tokens();
    if !canonical_tokens.is_empty() {
        let mut decls = Vec::new();
        let mut seen_owners: BTreeMap<String, String> = BTreeMap::new();
        for (owner_file, var_key_raw, v) in canonical_tokens {
            let eff_prefix = graph.effective_token_prefix(&owner_file, options.token_prefix);
            let var_key = format!("--{}", format_token_css_var(eff_prefix, &var_key_raw));
            if let Some(prev_owner) = seen_owners.get(&var_key) {
                if prev_owner != &owner_file {
                    return Err(format!(
                        "CSS token variable collision `{var_key}` defined in both `{prev_owner}` and `{owner_file}` (import one shared token file directly or set `tokenPrefix` on one package)"
                    ));
                }
                continue;
            }
            seen_owners.insert(var_key.clone(), owner_file.clone());
            if options.emit_imported_tokens || owner_file == graph.entry {
                let chain = ctx.effective_target_chain();
                let picked = paperclip::resolve_select_expr(&v, &chain);
                let resolved = ctx.resolve_token_expr_for_css(&owner_file, &picked, 0);
                decls.push((var_key, format_css_value(&resolved)));
            }
        }
        if !decls.is_empty() {
            ctx.rules.push(CssRule {
                selector: ":root".to_string(),
                layer: None,
                media: None,
                container: None,
                supports: None,
                starting_style: false,
                position_try: None,
                declarations: decls,
            });
        }
    }

    // Emit CSS `@property` registrations for explicitly typed animatable design tokens
    // (`color`, `length`, `angle`, `percent`, `number`) so custom properties transition smoothly.
    ctx.emit_typed_token_property_rules();

    // Emit global `token variant <combo> { ... }` CSS override rules (manual `data-pc-variant`
    // toggles + any CSS `@media`/`@container`/`@supports` triggers declared on document variants).
    ctx.emit_token_variant_rules();

    let mut components = Vec::new();
    for comp in &doc.components {
        let Some(ref render) = comp.render else {
            if is_host_widget_component(graph, &graph.entry, comp) {
                let root_class = scoped_class(&comp.name, "host", &comp.id);
                let mut params = Map::new();
                let mut bindings = BTreeMap::new();
                let mut resolved_prop_defaults = BTreeMap::new();
                for (_, p) in comp.all_props() {
                    let fallback = if let Some(ref def) = p.default {
                        let resolved_eval = graph.resolve_expr(&graph.entry, def);
                        if !options.preview_mode {
                            let resolved_ts = resolve_expr_preserving_token_vars(
                                graph,
                                &graph.entry,
                                def,
                                options.token_prefix,
                            );
                            resolved_prop_defaults.insert(p.name.clone(), resolved_ts);
                        }
                        expr_to_json_value(&resolved_eval)
                    } else {
                        Value::Null
                    };
                    params.insert(p.name.clone(), fallback.clone());
                    bindings.insert(
                        p.name.clone(),
                        BindingSource::HostProp {
                            prop: p.name.clone(),
                            fallback,
                        },
                    );
                }
                let typed_props: Vec<(Option<String>, PropDecl, String)> = if options.preview_mode {
                    Vec::new()
                } else {
                    comp.all_props()
                        .into_iter()
                        .map(|(ns, p)| {
                            let inferred = graph.infer_prop_type(&graph.entry, p);
                            (ns.map(str::to_string), p.clone(), inferred)
                        })
                        .collect()
                };
                components.push(LoweredComponent {
                    name: comp.name.clone(),
                    is_public: comp.is_public,
                    props: typed_props,
                    signals: comp.signals.clone(),
                    signal_forwards: BTreeMap::new(),
                    variants: comp.variants.clone(),
                    scripts: Vec::new(),
                    dynamic_css_vars: Vec::new(),
                    dynamic_var_formats: BTreeMap::new(),
                    dynamic_var_guards: BTreeMap::new(),
                    derived_variants: BTreeMap::new(),
                    blend_driven_variants: BTreeSet::new(),
                    resolved_prop_defaults: if options.preview_mode {
                        BTreeMap::new()
                    } else {
                        resolved_prop_defaults
                    },
                    frame: extract_frame_bounds(comp.doc.as_ref()),
                    root: HtmlNode::MountedTarget {
                        virt_id: comp.id.clone(),
                        source_id: comp.id.clone(),
                        target: "host".to_string(),
                        component_name: comp.name.clone(),
                        source_file: graph.entry.clone(),
                        class_name: root_class.clone(),
                        params,
                        bindings,
                        pins: BTreeMap::new(),
                        variants: BTreeMap::new(),
                        children: Vec::new(),
                    },
                    root_class,
                });
            }
            continue;
        };
        ctx.current_dynamic_vars.clear();
        ctx.current_dynamic_var_formats.clear();
        ctx.current_dynamic_var_guards.clear();
        let frame = extract_frame_bounds(comp.doc.as_ref().or(render.doc.as_ref()));
        let root_class = scoped_class(&comp.name, &render.tag, &render.id);
        let mut default_props = BTreeMap::new();
        let mut resolved_prop_defaults = BTreeMap::new();
        let mut resolved_prop_eval_defaults = BTreeMap::new();
        for (ns, p) in comp.all_props() {
            if let Some(ref def) = p.default {
                let resolved_eval = graph.resolve_expr(&graph.entry, def);
                resolved_prop_eval_defaults.insert(p.name.clone(), resolved_eval.clone());
                if !options.preview_mode {
                    let resolved_ts = resolve_expr_preserving_token_vars(
                        graph,
                        &graph.entry,
                        def,
                        options.token_prefix,
                    );
                    resolved_prop_defaults.insert(p.name.clone(), resolved_ts);
                }
                let val_str = format_prop_css_value(&resolved_eval);
                default_props.insert(p.name.clone(), val_str.clone());
                flatten_map_prop_strings(&p.name, &resolved_eval, &mut default_props);
                if let Some(ns_name) = ns {
                    default_props.insert(format!("{ns_name}.{}", p.name), val_str);
                }
            }
        }
        let emit_base = ctx
            .emitted_component_css
            .insert((graph.entry.clone(), comp.name.clone()));
        let mut root = ctx.lower_element(
            &graph.entry,
            comp,
            render,
            &root_class,
            emit_base,
            &default_props,
            &BTreeMap::new(),
            &[],
        );
        // Activate prop-triggered derived variants on the live preview root element
        let mut derived_variants = BTreeMap::new();
        let mut blend_driven_variants = BTreeSet::new();
        let mut active_derived_classes = Vec::new();
        for v in &comp.variants {
            if paperclip::is_blend_driven_variant(comp, v) {
                if let VariantKind::Boolean { name, .. } = &v.kind {
                    blend_driven_variants.insert(name.clone());
                }
            }
            if let VariantKind::Boolean { name, .. } = &v.kind {
                if paperclip::is_lifecycle_variant_name(name) {
                    blend_driven_variants.insert(name.clone());
                }
            }
            if paperclip::is_prop_derived_variant(comp, v) {
                if let VariantKind::Boolean { name, triggers } = &v.kind {
                    derived_variants.insert(name.clone(), triggers.clone());
                    if paperclip::eval_prop_triggers(
                        graph,
                        &graph.entry,
                        triggers,
                        &resolved_prop_eval_defaults,
                    ) {
                        active_derived_classes.push(format!("v-{}", sanitize_ident(name)));
                    }
                }
            }
        }
        if !active_derived_classes.is_empty() {
            if let HtmlNode::Element {
                ref mut class_name, ..
            } = root
            {
                class_name.push(' ');
                class_name.push_str(&active_derived_classes.join(" "));
            }
        }
        if emit_base {
            ctx.emit_component_transitions(&graph.entry, comp, &root_class);
            ctx.emit_component_blends(&graph.entry, comp, &root_class);
        }

        let typed_props: Vec<(Option<String>, PropDecl, String)> = if options.preview_mode {
            Vec::new()
        } else {
            comp.all_props()
                .into_iter()
                .map(|(ns, p)| {
                    let inferred = graph.infer_prop_type(&graph.entry, p);
                    (ns.map(str::to_string), p.clone(), inferred)
                })
                .collect()
        };

        let scripts: Vec<LoweredScript> = comp
            .scripts
            .iter()
            .filter_map(|s| extract_lowered_script(graph, &graph.entry, s))
            .collect();

        let dynamic_css_vars: Vec<(String, String)> =
            std::mem::take(&mut ctx.current_dynamic_vars)
                .into_iter()
                .collect();
        let dynamic_var_formats = std::mem::take(&mut ctx.current_dynamic_var_formats);
        let dynamic_var_guards: BTreeMap<String, Vec<Vec<TriggerAtom>>> =
            std::mem::take(&mut ctx.current_dynamic_var_guards)
                .into_iter()
                .filter_map(|(k, v)| v.map(|g| (k, g)))
                .collect();
        let (ctx_dynamic_vars, comp_dynamic_vars) = if options.preview_mode {
            (dynamic_css_vars, Vec::new())
        } else {
            (dynamic_css_vars.clone(), dynamic_css_vars)
        };
        ctx.component_dynamic_vars
            .insert((graph.entry.clone(), comp.name.clone()), ctx_dynamic_vars);

        let mut signal_forwards: BTreeMap<String, Vec<paperclip::SignalForward>> = BTreeMap::new();
        if let Some(ref render_el) = comp.render {
            fn collect_forwards(
                el: &ElementNode,
                out: &mut BTreeMap<String, Vec<paperclip::SignalForward>>,
            ) {
                if !el.signals.is_empty() {
                    out.insert(el.id.clone(), el.signals.clone());
                }
                for ch in &el.children {
                    match ch {
                        ChildNode::Element(sub) => collect_forwards(sub, out),
                        ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                            for sub in children {
                                if let ChildNode::Element(e) = sub {
                                    collect_forwards(e, out);
                                }
                            }
                        }
                        ChildNode::Text { .. } => {}
                    }
                }
            }
            collect_forwards(render_el, &mut signal_forwards);
        }

        components.push(LoweredComponent {
            name: comp.name.clone(),
            is_public: comp.is_public,
            props: typed_props,
            signals: comp.signals.clone(),
            signal_forwards,
            variants: comp.variants.clone(),
            scripts,
            dynamic_css_vars: comp_dynamic_vars,
            dynamic_var_formats: if options.preview_mode {
                BTreeMap::new()
            } else {
                dynamic_var_formats
            },
            dynamic_var_guards: if options.preview_mode {
                BTreeMap::new()
            } else {
                dynamic_var_guards
            },
            derived_variants: if options.preview_mode {
                BTreeMap::new()
            } else {
                derived_variants
            },
            blend_driven_variants,
            resolved_prop_defaults: if options.preview_mode {
                BTreeMap::new()
            } else {
                resolved_prop_defaults
            },
            frame,
            root,
            root_class,
        });
    }

    let mut frames = Vec::new();
    let dummy_comp = ComponentDecl {
        id: "frame".to_string(),
        is_public: false,
        name: "Frame".to_string(),
        implements: None,
        doc: None,
        scripts: Vec::new(),
        props: Vec::new(),
        signals: Vec::new(),
        namespaces: Vec::new(),
        variants: Vec::new(),
        transitions: Vec::new(),
        blends: Vec::new(),
        render: None,
        span: Span::default(),
    };
    for frame_el in &doc.frames {
        let bounds = extract_frame_bounds(frame_el.doc.as_ref());
        let cls = scoped_class("Frame", &frame_el.tag, &frame_el.id);
        let node = ctx.lower_element(
            &graph.entry,
            &dummy_comp,
            frame_el,
            &cls,
            true,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
        );
        frames.push((bounds, node));
    }

    let mut imports = Vec::new();
    if !options.preview_mode {
        for imp in &doc.imports {
            let resolved_imp = graph.resolve_import_path(&graph.entry, imp);
            let target_info = graph
                .resolved_import_targets
                .get(&(graph.entry.clone(), imp.namespace.clone()));
            let (has_html_components, has_tokens, has_public_types) = graph
                .documents
                .get(&resolved_imp)
                .map(|target_doc| {
                    let t = target_doc.effective_target();
                    let is_html = t == "html" || t == "any";
                    let has_comps = is_html
                        && target_doc.components.iter().any(|c| {
                            c.is_public
                                && (c.render.is_some()
                                    || is_host_widget_component(graph, &resolved_imp, c))
                        });
                    let has_toks = !target_doc.tokens.is_empty()
                        || target_doc
                            .namespaces
                            .iter()
                            .any(|ns| !ns.tokens.is_empty());
                    let has_types = target_doc.types.iter().any(|td| td.is_public)
                        || target_doc
                            .namespaces
                            .iter()
                            .any(|ns| ns.is_public && ns_has_public_types(ns));
                    (has_comps, has_toks, has_types)
                })
                .unwrap_or((false, false, false));
            imports.push(PcModuleImport {
                namespace: imp.namespace.clone(),
                path: imp.path.clone(),
                has_html_components,
                has_tokens,
                has_public_types,
                react_import: target_info.and_then(|t| t.react_import.clone()),
                css_import: target_info.and_then(|t| t.css_import.clone()),
                exports_warning: target_info.and_then(|t| t.exports_warning.clone()),
            });
        }
    }

    let entry_token_prefix = graph.effective_token_prefix(&graph.entry, options.token_prefix);
    let mut public_tokens = Vec::new();
    if !options.preview_mode {
        for tok in &doc.tokens {
            if tok.is_public {
                public_tokens.push((
                    tok.name.clone(),
                    format!("--{}", format_token_css_var(entry_token_prefix, &tok.name)),
                ));
            }
        }
        for ns in &doc.namespaces {
            for tok in &ns.tokens {
                if tok.is_public {
                    let full = format!("{}_{}", sanitize_ident(&ns.name), sanitize_ident(&tok.name));
                    let var = format!(
                        "--{}",
                        format_token_css_var(entry_token_prefix, &format!("{}-{}", ns.name, tok.name))
                    );
                    public_tokens.push((full, var));
                }
            }
        }
    }

    if components.is_empty() && frames.is_empty() && (!doc.tokens.is_empty() || doc.namespaces.iter().any(|ns| !ns.tokens.is_empty())) {
        let mut swatch_nodes: Vec<HtmlNode> = Vec::new();
        let mut collect_tok_card = |display_name: String, var_name: String, val: &Expr, tok_id: &str| {
            let formatted = format_css_value(val);
            let is_color = matches!(val, Expr::HexColor(_))
                || formatted.starts_with('#')
                || formatted.starts_with("rgb")
                || formatted.starts_with("hsl")
                || formatted.starts_with("oklch");
            let mut preview_attrs = BTreeMap::new();
            if is_color {
                preview_attrs.insert(
                    "style".to_string(),
                    format!(
                        "width:36px;height:36px;border-radius:8px;flex-shrink:0;background:var(--{var_name});border:1px solid rgba(148,163,184,0.28);"
                    ),
                );
            } else {
                preview_attrs.insert(
                    "style".to_string(),
                    "min-width:36px;height:36px;padding:0 8px;border-radius:8px;flex-shrink:0;display:flex;align-items:center;justify-content:center;background:rgba(148,163,184,0.12);border:1px solid rgba(148,163,184,0.22);font-family:ui-monospace,SFMono-Regular,monospace;font-size:11px;color:#cbd5e1;".to_string(),
                );
            }
            let preview_el = HtmlNode::Element {
                source_id: format!("{tok_id}:swatch"),
                virt_id: format!("{tok_id}:swatch"),
                source_file: Some(graph.entry.clone()),
                instance_path: Vec::new(),
                component_ref: None,
                tag: "div".to_string(),
                class_name: String::new(),
                name: None,
                attrs: preview_attrs,
                attr_props: BTreeMap::new(),
                react_instance: None,
                children: if is_color {
                    Vec::new()
                } else {
                    vec![HtmlNode::Text {
                        source_id: format!("{tok_id}:preview-text"),
                        virt_id: format!("{tok_id}:preview-text"),
                        source_file: Some(graph.entry.clone()),
                        instance_path: Vec::new(),
                        value: formatted.clone(),
                        prop_name: None,
                        class_name: None,
                    }]
                },
            };
            let mut label_attrs = BTreeMap::new();
            label_attrs.insert(
                "style".to_string(),
                "display:flex;flex-direction:column;gap:2px;min-width:0;".to_string(),
            );
            let mut name_attrs = BTreeMap::new();
            name_attrs.insert(
                "style".to_string(),
                "font-size:12px;font-weight:600;color:var(--ink, #e5e7eb);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;".to_string(),
            );
            let mut val_attrs = BTreeMap::new();
            val_attrs.insert(
                "style".to_string(),
                "font-size:11px;font-family:ui-monospace,SFMono-Regular,monospace;color:var(--muted, #94a3b8);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;".to_string(),
            );
            let meta_el = HtmlNode::Element {
                source_id: format!("{tok_id}:meta"),
                virt_id: format!("{tok_id}:meta"),
                source_file: Some(graph.entry.clone()),
                instance_path: Vec::new(),
                component_ref: None,
                tag: "div".to_string(),
                class_name: String::new(),
                name: None,
                attrs: label_attrs,
                attr_props: BTreeMap::new(),
                react_instance: None,
                children: vec![
                    HtmlNode::Element {
                        source_id: format!("{tok_id}:name"),
                        virt_id: format!("{tok_id}:name"),
                        source_file: Some(graph.entry.clone()),
                        instance_path: Vec::new(),
                        component_ref: None,
                        tag: "div".to_string(),
                        class_name: String::new(),
                        name: None,
                        attrs: name_attrs,
                        attr_props: BTreeMap::new(),
                        react_instance: None,
                        children: vec![HtmlNode::Text {
                            source_id: format!("{tok_id}:name-txt"),
                            virt_id: format!("{tok_id}:name-txt"),
                            source_file: Some(graph.entry.clone()),
                            instance_path: Vec::new(),
                            value: display_name,
                            prop_name: None,
                            class_name: None,
                        }],
                    },
                    HtmlNode::Element {
                        source_id: format!("{tok_id}:val"),
                        virt_id: format!("{tok_id}:val"),
                        source_file: Some(graph.entry.clone()),
                        instance_path: Vec::new(),
                        component_ref: None,
                        tag: "div".to_string(),
                        class_name: String::new(),
                        name: None,
                        attrs: val_attrs,
                        attr_props: BTreeMap::new(),
                        react_instance: None,
                        children: vec![HtmlNode::Text {
                            source_id: format!("{tok_id}:val-txt"),
                            virt_id: format!("{tok_id}:val-txt"),
                            source_file: Some(graph.entry.clone()),
                            instance_path: Vec::new(),
                            value: formatted,
                            prop_name: None,
                            class_name: None,
                        }],
                    },
                ],
            };
            let mut card_attrs = BTreeMap::new();
            card_attrs.insert(
                "style".to_string(),
                "display:flex;align-items:center;gap:12px;padding:10px 12px;border-radius:10px;background:var(--surface, rgba(24,24,27,0.86));border:1px solid var(--border, rgba(255,255,255,0.1));min-width:0;".to_string(),
            );
            swatch_nodes.push(HtmlNode::Element {
                source_id: tok_id.to_string(),
                virt_id: tok_id.to_string(),
                source_file: Some(graph.entry.clone()),
                instance_path: Vec::new(),
                component_ref: None,
                tag: "div".to_string(),
                class_name: String::new(),
                name: None,
                attrs: card_attrs,
                attr_props: BTreeMap::new(),
                react_instance: None,
                children: vec![preview_el, meta_el],
            });
        };

        for tok in &doc.tokens {
            collect_tok_card(
                tok.name.clone(),
                format_token_css_var(entry_token_prefix, &tok.name),
                &tok.value,
                &tok.id,
            );
        }
        for ns in &doc.namespaces {
            for tok in &ns.tokens {
                collect_tok_card(
                    format!("{}.{}", ns.name, tok.name),
                    format_token_css_var(entry_token_prefix, &format!("{}-{}", ns.name, tok.name)),
                    &tok.value,
                    &tok.id,
                );
            }
        }

        let mut header_attrs = BTreeMap::new();
        header_attrs.insert(
            "style".to_string(),
            "font-size:15px;font-weight:600;letter-spacing:-0.01em;color:var(--ink, #f8fafc);margin-bottom:14px;".to_string(),
        );
        let mut grid_attrs = BTreeMap::new();
        grid_attrs.insert(
            "style".to_string(),
            "display:grid;grid-template-columns:repeat(3, minmax(0, 1fr));gap:10px;".to_string(),
        );
        let mut board_attrs = BTreeMap::new();
        board_attrs.insert(
            "style".to_string(),
            "padding:24px;border-radius:14px;background:var(--bg, #0b0c10);border:1px solid var(--border, rgba(255,255,255,0.1));font-family:Inter,-apple-system,sans-serif;box-sizing:border-box;width:100%;".to_string(),
        );
        let board_node = HtmlNode::Element {
            source_id: format!("tokens-board:{}", graph.entry),
            virt_id: format!("tokens-board:{}", graph.entry),
            source_file: Some(graph.entry.clone()),
            instance_path: Vec::new(),
            component_ref: None,
            tag: "div".to_string(),
            class_name: String::new(),
            name: Some("TokensBoard".to_string()),
            attrs: board_attrs,
            attr_props: BTreeMap::new(),
            react_instance: None,
            children: vec![
                HtmlNode::Element {
                    source_id: format!("tokens-board-title:{}", graph.entry),
                    virt_id: format!("tokens-board-title:{}", graph.entry),
                    source_file: Some(graph.entry.clone()),
                    instance_path: Vec::new(),
                    component_ref: None,
                    tag: "div".to_string(),
                    class_name: String::new(),
                    name: None,
                    attrs: header_attrs,
                    attr_props: BTreeMap::new(),
                    react_instance: None,
                    children: vec![HtmlNode::Text {
                        source_id: format!("tokens-board-title-txt:{}", graph.entry),
                        virt_id: format!("tokens-board-title-txt:{}", graph.entry),
                        source_file: Some(graph.entry.clone()),
                        instance_path: Vec::new(),
                        value: format!("Design Tokens · {}", graph.entry),
                        prop_name: None,
                        class_name: None,
                    }],
                },
                HtmlNode::Element {
                    source_id: format!("tokens-board-grid:{}", graph.entry),
                    virt_id: format!("tokens-board-grid:{}", graph.entry),
                    source_file: Some(graph.entry.clone()),
                    instance_path: Vec::new(),
                    component_ref: None,
                    tag: "div".to_string(),
                    class_name: String::new(),
                    name: None,
                    attrs: grid_attrs,
                    attr_props: BTreeMap::new(),
                    react_instance: None,
                    children: swatch_nodes,
                },
            ],
        };
        frames.push((
            Some(FrameBounds {
                x: 32.0,
                y: 32.0,
                width: 820.0,
                height: 480.0,
            }),
            board_node,
        ));
    }

    // Emit exported `public style` blocks AFTER component rules so caller-passed `pcStyle={...}`
    // overrides deterministically win specificity ties against component rules.
    let public_styles = if options.preview_mode {
        Vec::new()
    } else {
        ctx.emit_exported_public_styles(&graph.entry, doc)
    };

    // Optional atomic CSS deduplication pass (`css_mode = "atomic"`) preserving readable
    // element marker classes on DOM nodes for DevTools/Studio while deduplicating declarations.
    if options.css_mode == paperclip::CssMode::Atomic {
        apply_atomic_css_pass(&mut ctx.rules, &mut components, &mut frames);
    }

    let css = if options.preview_mode {
        String::new()
    } else {
        // Emit `@font-face` / `@import` in this file's `.pc.css` ONLY for fonts owned directly by this
        // entry `.pc` file (so `tokens.pc.css` emits them once rather than duplicating in every screen).
        let entry_fonts: Vec<CompiledFont> = doc
            .fonts
            .iter()
            .filter_map(|fdecl| ctx.compile_font_decl(&graph.entry, fdecl))
            .collect();
        let entry_font_css = render_fonts_css(&entry_fonts);
        let body_css = render_css(&ctx.property_rules, &ctx.rules, &ctx.keyframes);
        if entry_font_css.is_empty() {
            body_css
        } else if body_css.trim().is_empty() {
            entry_font_css
        } else {
            format!("{entry_font_css}\n{body_css}")
        }
    };

    // Mechanical post-emit CSS `var(...)` invariant: never silently ship unlowered
    // `var(alias.token)` / `var(foo)` or double-prefixed `var(----token)` declarations.
    if options.preview_mode {
        for pr in &ctx.property_rules {
            validate_emitted_css_vars(pr)?;
        }
        for rule in &ctx.rules {
            for (prop, val) in &rule.declarations {
                if let Err(err) = validate_emitted_css_vars(val) {
                    return Err(format!("{} ({}: {}): {err}", rule.selector, prop, val));
                }
            }
        }
        for kf in &ctx.keyframes {
            validate_emitted_css_vars(kf)?;
        }
    } else {
        validate_emitted_css_vars(&css)?;
    }

    let mut type_namespaces = Vec::new();
    let types = if options.preview_mode {
        Vec::new()
    } else {
        collect_doc_type_namespaces(&doc.namespaces, "", &mut type_namespaces);
        doc.types.clone()
    };

    Ok(HtmlCssOutput {
        imports,
        types,
        type_namespaces,
        public_tokens,
        public_styles,
        property_rules: ctx.property_rules,
        fonts,
        global_styles,
        components,
        frames,
        rules: ctx.rules,
        keyframes: ctx.keyframes,
        timelines: ctx.timelines,
        css,
        emitted_assets: ctx.emitted_assets,
        external_token_imports: !options.emit_imported_tokens,
        token_prefix: options.token_prefix.map(str::to_string),
    })
}

/// Render the full CSS stylesheet text for an [`HtmlCssOutput`] on demand (reusing `output.css`
/// when already materialized in codegen mode, or rendering from `property_rules`/`rules`/`keyframes`
/// in preview mode).
pub fn render_output_css(output: &HtmlCssOutput) -> String {
    if !output.css.is_empty() {
        return output.css.clone();
    }
    render_css(&output.property_rules, &output.rules, &output.keyframes)
}

fn font_dedup_key(f: &CompiledFont) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        f.stylesheet.as_deref().unwrap_or(""),
        f.family.as_deref().unwrap_or(""),
        f.src.as_deref().unwrap_or(""),
        f.weight.as_deref().unwrap_or(""),
        f.style.as_deref().unwrap_or(""),
    )
}

/// Render CSS (`@import url(...);` + `@font-face { ... }`) for a slice of [`CompiledFont`]s.
pub fn render_fonts_css(fonts: &[CompiledFont]) -> String {
    let mut out = String::new();
    for f in fonts {
        if let Some(ref url) = f.stylesheet {
            out.push_str(&format!("@import url(\"{}\");\n", url.replace('"', "\\\"")));
        }
    }
    for f in fonts {
        if let Some(ref rule) = f.css_rule {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(rule);
            out.push('\n');
        }
    }
    out
}

#[derive(Clone)]
struct IncomingOverride {
    path: Vec<String>,
    styles: Vec<StyleBlock>,
    attrs: Vec<(String, Expr)>,
    variants: Vec<String>,
    text: Option<Expr>,
    scope_class: String,
    source_file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CssTriggerBranch {
    classes: Vec<String>,
    pseudos: Vec<String>,
    /// Element-local pseudo-elements (`::placeholder`, `::before`, `::after`, etc.) that attach to
    /// the styled element rather than the component root.
    pseudo_elements: Vec<String>,
    ancestors: Vec<String>,
    media: Vec<String>,
    container: Vec<String>,
    supports: Vec<String>,
    starting_style: bool,
    position_try: Option<String>,
    always_on: bool,
}

impl CssTriggerBranch {
    fn merge(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for c in &other.classes {
            if !out.classes.contains(c) {
                out.classes.push(c.clone());
            }
        }
        for p in &other.pseudos {
            if !out.pseudos.contains(p) {
                out.pseudos.push(p.clone());
            }
        }
        for pe in &other.pseudo_elements {
            if !out.pseudo_elements.contains(pe) {
                out.pseudo_elements.push(pe.clone());
            }
        }
        for a in &other.ancestors {
            if !out.ancestors.contains(a) {
                out.ancestors.push(a.clone());
            }
        }
        for m in &other.media {
            if !out.media.contains(m) {
                out.media.push(m.clone());
            }
        }
        for c in &other.container {
            if !out.container.contains(c) {
                out.container.push(c.clone());
            }
        }
        for s in &other.supports {
            if !out.supports.contains(s) {
                out.supports.push(s.clone());
            }
        }
        out.starting_style = out.starting_style || other.starting_style;
        if out.position_try.is_none() {
            out.position_try = other.position_try.clone();
        }
        out.always_on = out.always_on && other.always_on;
        out
    }
}

struct CssLowerCtx<'a> {
    graph: &'a PcGraph,
    asset_resolver: &'a dyn AssetResolver,
    token_prefix: Option<&'a str>,
    emit_imported_tokens: bool,
    emit_imported_component_css: bool,
    target_chain: &'a [String],
    preview_mode: bool,
    graph_has_container_queries: bool,
    emitted_assets: Vec<(String, Vec<u8>)>,
    emitted_asset_paths: BTreeSet<String>,
    rules: Vec<CssRule>,
    keyframes: Vec<String>,
    property_rules: Vec<String>,
    emitted_atomic_classes: BTreeSet<String>,
    timelines: Vec<CompiledHtmlTimeline>,
    current_dynamic_vars: BTreeMap<String, String>,
    current_dynamic_var_formats: BTreeMap<String, String>,
    current_dynamic_var_guards: BTreeMap<String, Option<Vec<Vec<TriggerAtom>>>>,
    active_components: BTreeSet<(String, String)>,
    emitted_component_css: BTreeSet<(String, String)>,
    component_dynamic_vars: BTreeMap<(String, String), Vec<(String, String)>>,
    instance_stack: Vec<String>,
}

fn component_decl_uses_container_query(comp: &ComponentDecl) -> bool {
    comp.variants.iter().any(|v| {
        let triggers = match &v.kind {
            VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                triggers
            }
        };
        triggers.iter().any(|g| {
            g.iter().any(|a| {
                matches!(
                    paperclip::parse_universal_query_atom(a),
                    Some(
                        paperclip::UniversalQuery::ContainerWidth { .. }
                            | paperclip::UniversalQuery::ContainerHeight { .. }
                    )
                )
            })
        })
    })
}

impl<'a> CssLowerCtx<'a> {
    fn component_uses_container_query(&self, comp: &ComponentDecl) -> bool {
        component_decl_uses_container_query(comp)
    }

    fn element_children_need_container_type(
        &self,
        file: &str,
        owner_comp: &ComponentDecl,
        el: &ElementNode,
    ) -> bool {
        if !self.graph_has_container_queries {
            return false;
        }
        let owner_container_variants: BTreeSet<&str> = owner_comp
            .variants
            .iter()
            .filter_map(|v| match &v.kind {
                VariantKind::Boolean { name, triggers }
                    if triggers.iter().any(|g| {
                        g.iter().any(|a| {
                            matches!(
                                paperclip::parse_universal_query_atom(a),
                                Some(
                                    paperclip::UniversalQuery::ContainerWidth { .. }
                                        | paperclip::UniversalQuery::ContainerHeight { .. }
                                )
                            )
                        })
                    }) =>
                {
                    Some(name.as_str())
                }
                _ => None,
            })
            .collect();

        fn scan_children(
            ctx: &CssLowerCtx<'_>,
            file: &str,
            children: &[ChildNode],
            owner_c_vars: &BTreeSet<&str>,
        ) -> bool {
            for ch in children {
                match ch {
                    ChildNode::Element(cel) => {
                        if !owner_c_vars.is_empty()
                            && cel.styles.iter().any(|s| {
                                s.variant_combos.iter().any(|c| {
                                    c.iter().any(|vn| owner_c_vars.contains(vn.as_str()))
                                })
                            })
                        {
                            return true;
                        }
                        if let Some((_, child_comp)) = ctx
                            .graph
                            .resolve_component(file, cel.namespace.as_deref(), &cel.tag)
                        {
                            if ctx.component_uses_container_query(child_comp) {
                                return true;
                            }
                        }
                        if scan_children(ctx, file, &cel.children, owner_c_vars) {
                            return true;
                        }
                    }
                    ChildNode::Slot { children: sc, .. } | ChildNode::Insert { children: sc, .. } => {
                        if scan_children(ctx, file, sc, owner_c_vars) {
                            return true;
                        }
                    }
                    ChildNode::Text { .. } => {}
                }
            }
            false
        }

        scan_children(self, file, &el.children, &owner_container_variants)
    }

    fn effective_target_chain(&self) -> Vec<&str> {
        let mut chain: Vec<&str> = self.target_chain.iter().map(String::as_str).collect();
        for def in ["html", "web"] {
            if !chain.iter().any(|t| t.eq_ignore_ascii_case(def)) {
                chain.push(def);
            }
        }
        chain
    }
    fn token_css_var(&self, owner_file: &str, canonical_var: &str) -> String {
        let eff_prefix = self
            .graph
            .effective_token_prefix(owner_file, self.token_prefix);
        format_token_css_var(eff_prefix, canonical_var)
    }

    fn base_rule_layer(&self) -> Option<String> {
        // Keep base/variant rules unlayered so they never lose to unlayered host CSS resets
        // (`button { ... }` in `base.css` / `primitives.css`). Instance `override` rules instead
        // repeat their instance scope class (`.{scope}.{scope}.{scope}`) to guarantee higher
        // specificity than kit base + variant + pseudo rules regardless of bundler CSS chunk order.
        None
    }
    fn resolve_asset_href(&mut self, from_file: &str, raw_ref: &str) -> Option<String> {
        let resolved = self.asset_resolver.resolve_asset(from_file, raw_ref)?;
        if let Some((out_path, bytes)) = resolved.emitted {
            if self.emitted_asset_paths.insert(out_path.clone()) {
                self.emitted_assets.push((out_path, bytes));
            }
        }
        Some(resolved.href)
    }

    fn resolve_expr_assets(&mut self, from_file: &str, expr: &Expr) -> Expr {
        match expr {
            Expr::FunctionCall { name, args } if name == "asset" => {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    let href = self
                        .resolve_asset_href(from_file, raw)
                        .unwrap_or_else(|| raw.to_string());
                    return Expr::FunctionCall {
                        name: "url".to_string(),
                        args: vec![CallArg {
                            name: None,
                            value: Expr::Str(href),
                        }],
                    };
                }
                expr.clone()
            }
            Expr::FunctionCall { name, args } if name.eq_ignore_ascii_case("url") => {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    if let Some(href) = self.resolve_asset_href(from_file, raw) {
                        return Expr::FunctionCall {
                            name: "url".to_string(),
                            args: vec![CallArg {
                                name: None,
                                value: Expr::Str(href),
                            }],
                        };
                    }
                }
                expr.clone()
            }
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_expr_assets(from_file, i))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_expr_assets(from_file, i))
                    .collect(),
            ),
            Expr::Raw(s) => Expr::Raw(self.rewrite_raw_css_urls(from_file, s)),
            other => other.clone(),
        }
    }

    fn rewrite_raw_css_urls(&mut self, from_file: &str, raw: &str) -> String {
        if !raw.contains("url(") && !raw.contains("URL(") {
            return raw.to_string();
        }
        let bytes = raw.as_bytes();
        let mut out = String::with_capacity(raw.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes
                .get(i..i + 4)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"url("))
            {
                let mut j = i + 4;
                let mut quote: Option<u8> = None;
                while j < bytes.len() {
                    let b = bytes[j];
                    if let Some(q) = quote {
                        if b == b'\\' && j + 1 < bytes.len() {
                            j += 2;
                            continue;
                        }
                        if b == q {
                            quote = None;
                        }
                    } else if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b')' {
                        break;
                    }
                    j += 1;
                }
                if j < bytes.len() {
                    let inner = raw[i + 4..j]
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'')
                        .trim();
                    if let Some(href) = self.resolve_asset_href(from_file, inner) {
                        out.push_str(&format!("url(\"{}\")", href.replace('"', "\\\"")));
                    } else {
                        out.push_str(&raw[i..=j]);
                    }
                    i = j + 1;
                    continue;
                }
            }
            let ch = raw[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }

    fn compile_font_decl(&mut self, owner_file: &str, fdecl: &FontDecl) -> Option<CompiledFont> {
        let mut cfg = FontConfig {
            family: Some(fdecl.family_name()),
            ..FontConfig::default()
        };
        if let Some(url_expr) = fdecl.prop("url").or_else(|| fdecl.prop("stylesheet")) {
            let resolved = self.graph.resolve_expr(owner_file, url_expr);
            if let Some(s) = resolved.as_str_like() {
                cfg.stylesheet = Some(s.to_string());
            }
        }
        if let Some(src_expr) = fdecl.prop("src") {
            let resolved = self.graph.resolve_expr(owner_file, src_expr);
            let raw_src = match &resolved {
                Expr::FunctionCall { name, args } if name == "asset" => args
                    .first()
                    .and_then(|a| a.value.as_str_like())
                    .map(str::to_string),
                other => other.as_str_like().map(str::to_string),
            };
            cfg.src = raw_src;
        }
        if let Some(w) = fdecl.prop("weight") {
            cfg.weight = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, w)));
        }
        if let Some(st) = fdecl.prop("style") {
            cfg.style = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, st)));
        }
        if let Some(d) = fdecl.prop("display") {
            cfg.display = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, d)));
        }
        if let Some(ur) = fdecl
            .prop("unicodeRange")
            .or_else(|| fdecl.prop("unicode_range"))
        {
            cfg.unicode_range = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, ur)));
        }
        self.compile_font_config(owner_file, &cfg)
    }

    fn compile_font_config(&mut self, from_file: &str, cfg: &FontConfig) -> Option<CompiledFont> {
        if let Some(ref sheet) = cfg.stylesheet {
            let trimmed = sheet.trim();
            if !trimmed.is_empty() && cfg.src.is_none() {
                return Some(CompiledFont {
                    stylesheet: Some(trimmed.to_string()),
                    family: cfg.family.clone(),
                    src: None,
                    format: None,
                    weight: cfg.weight.clone(),
                    style: cfg.style.clone(),
                    display: cfg.display.clone(),
                    unicode_range: cfg.unicode_range.clone(),
                    css_rule: None,
                });
            }
        }
        let raw_src = cfg.src.as_deref()?.trim();
        if raw_src.is_empty() {
            return None;
        }
        let family = cfg
            .family
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                std::path::Path::new(raw_src)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("CustomFont")
                    .to_string()
            });
        let format_hint = css_font_format(raw_src).map(str::to_string);
        let href = self
            .resolve_asset_href(from_file, raw_src)
            .unwrap_or_else(|| raw_src.to_string());
        let display = cfg
            .display
            .clone()
            .unwrap_or_else(|| "swap".to_string());

        let mut rule = String::new();
        rule.push_str("@font-face {\n");
        rule.push_str(&format!(
            "  font-family: \"{}\";\n",
            family.replace('"', "\\\"")
        ));
        if let Some(ref fmt) = format_hint {
            rule.push_str(&format!(
                "  src: url(\"{}\") format(\"{fmt}\");\n",
                href.replace('"', "\\\"")
            ));
        } else {
            rule.push_str(&format!("  src: url(\"{}\");\n", href.replace('"', "\\\"")));
        }
        if let Some(ref w) = cfg.weight {
            rule.push_str(&format!("  font-weight: {w};\n"));
        }
        if let Some(ref st) = cfg.style {
            rule.push_str(&format!("  font-style: {st};\n"));
        }
        rule.push_str(&format!("  font-display: {display};\n"));
        if let Some(ref ur) = cfg.unicode_range {
            rule.push_str(&format!("  unicode-range: {ur};\n"));
        }
        rule.push('}');

        Some(CompiledFont {
            stylesheet: cfg.stylesheet.clone(),
            family: Some(family),
            src: Some(href),
            format: format_hint,
            weight: cfg.weight.clone(),
            style: cfg.style.clone(),
            display: Some(display),
            unicode_range: cfg.unicode_range.clone(),
            css_rule: Some(rule),
        })
    }
}

fn extract_lowered_script(graph: &PcGraph, file: &str, decl: &ScriptDecl) -> Option<LoweredScript> {
    let mut src = None;
    let mut target = None;
    let mut name = None;
    for (k, v) in &decl.args {
        let resolved = graph.resolve_expr(file, v);
        let text = expr_to_plain_text(&resolved);
        match k.as_str() {
            "src" => src = Some(text),
            "target" => target = Some(text),
            "name" => name = Some(text),
            _ => {}
        }
    }
    Some(LoweredScript {
        src: src?,
        target: target.unwrap_or_else(|| "react".to_string()),
        name,
    })
}

/// Extract a direct React external component binding from a bodyless (`render: None`) component's
fn extract_reveal_rule_from_doc(
    doc: &paperclip::DocComment,
    comp_name: &str,
) -> Option<(String, String)> {
    let ann = doc.annotation("reveal")?;
    let mut ancestor: Option<String> = None;
    let mut prop: Option<String> = None;
    let mut val_json: Option<String> = None;
    for arg in &ann.args {
        match arg.name.as_deref() {
            Some("ancestor") => ancestor = arg.value.as_str_like().map(str::to_string),
            Some("prop") => prop = arg.value.as_str_like().map(str::to_string),
            Some("value") => {
                val_json = Some(match &arg.value {
                    Expr::Bool(b) => b.to_string(),
                    Expr::Number(n) => n.to_string(),
                    Expr::Str(s) | Expr::Keyword(s) => {
                        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
                    }
                    other => serde_json::to_string(&expr_to_plain_text(other))
                        .unwrap_or_else(|_| "true".to_string()),
                });
            }
            Some(shorthand_prop) if prop.is_none() => {
                prop = Some(shorthand_prop.to_string());
                val_json = Some(match &arg.value {
                    Expr::Bool(b) => b.to_string(),
                    Expr::Number(n) => n.to_string(),
                    Expr::Str(s) | Expr::Keyword(s) => {
                        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
                    }
                    other => serde_json::to_string(&expr_to_plain_text(other))
                        .unwrap_or_else(|_| "true".to_string()),
                });
            }
            _ => {}
        }
    }
    if let Some(ref anc) = ancestor {
        if anc != comp_name {
            return None;
        }
    }
    Some((prop?, val_json.unwrap_or_else(|| "true".to_string())))
}

/// Bodyless `.pc` component with typed `prop`s or `signal`s and no `script(src: ...)` React shim:
/// lowers cleanly to a cross-target black-box host widget (`HtmlNode::MountedTarget { target: "host" }`).
fn is_host_widget_component(graph: &PcGraph, file: &str, comp: &ComponentDecl) -> bool {
    comp.render.is_none()
        && extract_external_react_binding(graph, file, comp).is_none()
        && (!comp.all_props().is_empty() || !comp.signals.is_empty())
}

/// `script(target: "react" | "tsx" | "", src: "...", name: "...", ...)` declaration.
fn extract_external_react_binding(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
) -> Option<ExternalReactBinding> {
    let traps_focus = comp
        .doc
        .as_ref()
        .and_then(|d| d.bool_annotation("trapsFocus"))
        .unwrap_or(false);
    let mut reveal_rule = comp
        .doc
        .as_ref()
        .and_then(|d| extract_reveal_rule_from_doc(d, &comp.name));
    if reveal_rule.is_none() {
        for (_, p) in comp.all_props() {
            if let Some(rule) = p
                .doc
                .as_ref()
                .and_then(|d| extract_reveal_rule_from_doc(d, &comp.name))
            {
                reveal_rule = Some(rule);
                break;
            }
        }
    }
    for decl in &comp.scripts {
        let mut src: Option<String> = None;
        let mut target: Option<String> = None;
        let mut name: Option<String> = None;
        let mut is_default = false;
        let mut style_mode: Option<String> = None;
        let mut provenance_mode: Option<String> = None;
        let mut slot_render_params: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, v) in &decl.args {
            let resolved = graph.resolve_expr(file, v);
            match k.as_str() {
                "src" => src = Some(expr_to_plain_text(&resolved)),
                "target" => target = Some(expr_to_plain_text(&resolved)),
                "name" => name = Some(expr_to_plain_text(&resolved)),
                "default" | "isDefaultExport" => {
                    is_default = matches!(resolved, Expr::Bool(true));
                }
                "styleMode" => style_mode = Some(expr_to_plain_text(&resolved)),
                "provenanceMode" => provenance_mode = Some(expr_to_plain_text(&resolved)),
                "slotRenderParams" => {
                    if let Expr::Map(entries) = resolved {
                        for (slot_k, params_expr) in entries {
                            let params: Vec<String> = match params_expr {
                                Expr::List(items) => items
                                    .iter()
                                    .map(expr_to_plain_text)
                                    .filter(|s| !s.is_empty())
                                    .collect(),
                                other => {
                                    let s = expr_to_plain_text(&other);
                                    if s.is_empty() {
                                        Vec::new()
                                    } else {
                                        vec![s]
                                    }
                                }
                            };
                            if !params.is_empty() {
                                slot_render_params.insert(slot_k, params);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let target_str = target.as_deref().unwrap_or("react");
        let is_react = target_str.is_empty()
            || target_str.eq_ignore_ascii_case("react")
            || target_str.eq_ignore_ascii_case("tsx");
        if !is_react {
            continue;
        }
        let Some(src) = src.filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let export_name = name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| comp.name.clone());
        let disabled_prop = if comp.all_props().iter().any(|(_, p)| p.name == "isDisabled") {
            Some("isDisabled".to_string())
        } else if comp.all_props().iter().any(|(_, p)| p.name == "disabled") {
            Some("disabled".to_string())
        } else {
            None
        };
        return Some(ExternalReactBinding {
            src: strip_ts_ext(&src).to_string(),
            export_name,
            is_default,
            style_mode,
            provenance_mode,
            has_outer_styles: false,
            traps_focus,
            reveal_rule,
            slot_render_params,
            disabled_prop,
        });
    }
    None
}

/// Extract `(package_specifier, export_symbol)` from `icon(react: "@pkg#AddIcon", ...)`.
fn extract_react_icon_symbol(expr: &Expr) -> Option<(String, String)> {
    let Expr::FunctionCall { name, args } = expr else {
        return None;
    };
    if !name.eq_ignore_ascii_case("icon") {
        return None;
    }
    let react_arg = args.iter().find(|a| {
        matches!(
            a.name.as_deref(),
            Some("react" | "tsx" | "component")
        )
    })?;
    let raw = expr_to_plain_text(&react_arg.value);
    let (pkg, sym) = raw.split_once('#')?;
    let pkg = pkg.trim();
    let sym = sym.trim();
    if pkg.is_empty() || !is_safe_js_ident(sym) {
        return None;
    }
    Some((pkg.to_string(), sym.to_string()))
}

fn match_component_prop_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) => path.display(),
        Expr::Keyword(k) => k.clone(),
        _ => return None,
    };
    for (ns, p) in owner_comp.all_props() {
        if p.name == key {
            return Some(p.name.clone());
        }
        if let Some(ns_name) = ns {
            if format!("{ns_name}.{}", p.name) == key {
                return Some(p.name.clone());
            }
        }
    }
    None
}

fn match_component_bool_variant_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) if path.segments.len() == 1 => &path.segments[0],
        Expr::Keyword(k) => k,
        _ => return None,
    };
    owner_comp.variants.iter().find_map(|v| match &v.kind {
        VariantKind::Boolean { name, .. } if name == key => Some(name.clone()),
        _ => None,
    })
}

fn match_component_exclusive_variant_name(
    owner_comp: &ComponentDecl,
    expr: &Expr,
) -> Option<(String, String)> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) if path.segments.len() == 1 => &path.segments[0],
        Expr::Keyword(k) => k,
        _ => return None,
    };
    owner_comp.variants.iter().find_map(|v| match &v.kind {
        VariantKind::Exclusive { group, initial, .. } if group == key => {
            Some((group.clone(), initial.clone()))
        }
        _ => None,
    })
}

fn lookup_component_prop_default<'a>(
    owner_comp: &'a ComponentDecl,
    prop_name: &str,
) -> Option<&'a Expr> {
    owner_comp
        .all_props()
        .into_iter()
        .find(|(_, p)| p.name == prop_name)
        .and_then(|(_, p)| p.default.as_ref())
}

/// Match either a bare component prop (`padding` -> `("padding", [])`) OR a member-path into a
/// structured component prop (`layout.direction` -> `("layout", ["direction"])`).
fn match_component_prop_path(
    owner_comp: &ComponentDecl,
    expr: &Expr,
) -> Option<(String, Vec<String>)> {
    if let Some(name) = match_component_prop_name(owner_comp, expr) {
        return Some((name, Vec::new()));
    }
    if let Expr::Var(path) | Expr::Reference(path) = expr {
        if path.segments.len() >= 2 {
            let head = &path.segments[0];
            if owner_comp
                .all_props()
                .into_iter()
                .any(|(ns, p)| ns.is_none() && p.name == *head)
            {
                return Some((head.clone(), path.segments[1..].to_vec()));
            }
        }
    }
    None
}

fn ns_has_public_types(ns: &NamespaceDecl) -> bool {
    ns.types.iter().any(|t| t.is_public)
        || ns
            .namespaces
            .iter()
            .any(|c| c.is_public && ns_has_public_types(c))
}

fn collect_doc_type_namespaces(
    namespaces: &[NamespaceDecl],
    prefix: &str,
    out: &mut Vec<(String, Vec<TypeDecl>)>,
) {
    for ns in namespaces {
        let next = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        if !ns.types.is_empty() {
            out.push((next.clone(), ns.types.clone()));
        }
        collect_doc_type_namespaces(&ns.namespaces, &next, out);
    }
}

fn format_prop_css_value(expr: &Expr) -> String {
    match expr {
        Expr::Map(_) => format_css_value(expr),
        other => expr_to_plain_text(other),
    }
}

fn flatten_map_prop_strings(prefix: &str, expr: &Expr, out: &mut BTreeMap<String, String>) {
    if let Expr::Map(entries) = expr {
        for (k, v) in entries {
            let key = format!("{prefix}.{k}");
            out.insert(key.clone(), format_prop_css_value(v));
            flatten_map_prop_strings(&key, v, out);
        }
    }
}

/// Resolve an expression for TypeScript prop emission while preserving token references as
/// reactive CSS custom properties (`"var(--theme-accent)"`) so Dark/Light `token variant`
/// switching stays live even inside nested typed record props!
fn resolve_expr_preserving_token_vars(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    token_prefix: Option<&str>,
) -> Expr {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((owner_file, canonical_var, _)) = graph.resolve_token_canonical(file, path) {
                let eff_prefix = graph.effective_token_prefix(&owner_file, token_prefix);
                return Expr::Str(format!(
                    "var(--{})",
                    format_token_css_var(eff_prefix, &canonical_var)
                ));
            }
            if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                return Expr::Str(format_unresolved_css_var(path));
            }
            graph.resolve_expr(file, expr)
        }
        Expr::Raw(raw) if raw.contains("var(") => Expr::Raw(rewrite_raw_css_vars_static(
            graph,
            file,
            raw,
            token_prefix,
            0,
        )),
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: resolve_expr_preserving_token_vars(graph, file, &a.value, token_prefix),
                })
                .collect(),
        },
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        resolve_expr_preserving_token_vars(graph, file, v, token_prefix),
                    )
                })
                .collect(),
        ),
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        other => graph.resolve_expr(file, other),
    }
}

fn css_format_kind_for_prop_path(
    graph: &PcGraph,
    from_file: &str,
    owner_comp: &ComponentDecl,
    prop_name: &str,
    sub_path: &[String],
) -> &'static str {
    let Some((_, pdecl)) = owner_comp
        .all_props()
        .into_iter()
        .find(|(_, p)| p.name == prop_name)
    else {
        return "raw";
    };
    let Some(ref ty) = pdecl.type_expr else {
        return "raw";
    };
    css_format_kind_for_type_path(graph, from_file, ty, sub_path)
}

fn css_format_kind_for_type_path(
    graph: &PcGraph,
    from_file: &str,
    ty: &TypeExpr,
    sub_path: &[String],
) -> &'static str {
    let Some((owner, resolved)) = graph.resolve_type_expr(from_file, ty) else {
        return "raw";
    };
    match resolved {
        TypeExpr::Optional { inner } => {
            css_format_kind_for_type_path(graph, &owner, &inner, sub_path)
        }
        TypeExpr::Primitive { primitive } if sub_path.is_empty() => match primitive {
            PrimitiveType::Length => "len",
            PrimitiveType::Angle => "angle",
            PrimitiveType::Insets => "insets",
            _ => "raw",
        },
        TypeExpr::Record { fields } if !sub_path.is_empty() => {
            if let Some(field) = fields.iter().find(|f| f.name == sub_path[0]) {
                css_format_kind_for_type_path(graph, &owner, &field.ty, &sub_path[1..])
            } else {
                "raw"
            }
        }
        TypeExpr::Union { variants } if !sub_path.is_empty() => {
            if let Some(du) = paperclip::extract_discriminated_union(graph, &owner, &variants) {
                for (_, branch_owner, fields) in du.branches {
                    if let Some(field) = fields.iter().find(|f| f.name == sub_path[0]) {
                        let k =
                            css_format_kind_for_type_path(graph, &branch_owner, &field.ty, &sub_path[1..]);
                        if k != "raw" {
                            return k;
                        }
                    }
                }
            }
            "raw"
        }
        _ => "raw",
    }
}

fn style_block_prop_trigger_guard(
    owner_comp: &ComponentDecl,
    style: &StyleBlock,
) -> Option<Vec<Vec<TriggerAtom>>> {
    if style.variant_combos.len() != 1 || style.variant_combos[0].len() != 1 {
        return None;
    }
    let vname = &style.variant_combos[0][0];
    let v = owner_comp.variants.iter().find(|v| match &v.kind {
        VariantKind::Boolean { name, .. } => name == vname,
        _ => false,
    })?;
    if !paperclip::is_prop_derived_variant(owner_comp, v) {
        return None;
    }
    match &v.kind {
        VariantKind::Boolean { triggers, .. } if !triggers.is_empty() => Some(triggers.clone()),
        _ => None,
    }
}

impl<'a> CssLowerCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    fn lower_element(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        el: &ElementNode,
        root_class: &str,
        emit_base_css: bool,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, (Option<String>, Vec<HtmlNode>)>,
        incoming_overrides: &[IncomingOverride],
    ) -> HtmlNode {
        // Check if `el` instantiates another component in the graph (HTML OR cross-target!)
        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            let target_kind = self
                .graph
                .documents
                .get(&target_file)
                .map(|d| d.effective_target())
                .unwrap_or("html");

            // Cross-target mount (any non-html target component mounted inside `html`)
            if target_kind != "html" && target_kind != "any" {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let mount_class = scoped_class(&owner_comp.name, &target_comp.name, &el.id);
                for st in &el.styles {
                    self.emit_style_rule(file, owner_comp, root_class, &mount_class, None, st);
                }
                let mut bool_variants: BTreeSet<String> = BTreeSet::new();
                let mut exclusive_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
                let mut exclusive_states: BTreeSet<String> = BTreeSet::new();
                for v in &target_comp.variants {
                    match &v.kind {
                        VariantKind::Boolean { name, .. } => {
                            bool_variants.insert(name.clone());
                        }
                        VariantKind::Exclusive { group, states, .. } => {
                            exclusive_groups.insert(group.clone(), states.clone());
                            for st in states {
                                exclusive_states.insert(st.clone());
                            }
                        }
                    }
                }

                // Enclosing HTML component props (so `flow: flow` lowers as `BindingSource::HostProp`
                // instead of being stringified into the literal `"flow"`).
                let mut owner_prop_defaults: BTreeMap<String, Value> = BTreeMap::new();
                for (ns, p) in owner_comp.all_props() {
                    let fallback = p
                        .default
                        .as_ref()
                        .map(|d| expr_to_json_value(&self.graph.resolve_expr(file, d)))
                        .unwrap_or(Value::Null);
                    owner_prop_defaults.insert(p.name.clone(), fallback.clone());
                    if let Some(ns_name) = ns {
                        owner_prop_defaults.insert(format!("{ns_name}.{}", p.name), fallback);
                    }
                }

                let mut params = Map::new();
                let mut bindings = BTreeMap::new();
                let mut pins = BTreeMap::new();
                let mut variants = BTreeMap::new();
                for (k, v) in &el.args {
                    let resolved = self.graph.resolve_expr(file, v);
                    if bool_variants.contains(k) || exclusive_states.contains(k) {
                        // Strict boolean literal pin only — never coerce a non-bool expr to `true`!
                        if let Expr::Bool(b) = resolved {
                            pins.insert(k.clone(), VariantPin::On { active: b });
                            variants.insert(k.clone(), b);
                        }
                    } else if let Some(allowed_states) = exclusive_groups.get(k) {
                        if let Some(state_str) = resolved.as_str_like() {
                            if allowed_states.iter().any(|s| s == state_str) {
                                pins.insert(
                                    k.clone(),
                                    VariantPin::State {
                                        state: state_str.to_string(),
                                    },
                                );
                                variants.insert(state_str.to_string(), true);
                            }
                        }
                    } else {
                        // 1. Host component prop binding? (Bare single ident parses as Keyword or Reference)
                        let host_prop_ref = match v {
                            Expr::Keyword(name) => {
                                let rp = RefPath {
                                    segments: vec![name.clone()],
                                };
                                if owner_prop_defaults.contains_key(name)
                                    && self.graph.resolve_token_canonical(file, &rp).is_none()
                                {
                                    Some(name.clone())
                                } else {
                                    None
                                }
                            }
                            Expr::Reference(rp) if rp.segments.len() == 1 => {
                                let name = &rp.segments[0];
                                if owner_prop_defaults.contains_key(name)
                                    && self.graph.resolve_token_canonical(file, rp).is_none()
                                {
                                    Some(name.clone())
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        };
                        if let Some(prop_name) = host_prop_ref {
                            let fallback = if let Some(override_str) = prop_bindings.get(&prop_name) {
                                if let Some(typed_def) = owner_prop_defaults.get(&prop_name) {
                                    // Preserve typed JSON value when prop_bindings just carries the default string
                                    let def_str = match typed_def {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    };
                                    if override_str == &def_str {
                                        typed_def.clone()
                                    } else {
                                        serde_json::from_str::<Value>(override_str)
                                            .unwrap_or_else(|_| Value::String(override_str.clone()))
                                    }
                                } else {
                                    serde_json::from_str::<Value>(override_str)
                                        .unwrap_or_else(|_| Value::String(override_str.clone()))
                                }
                            } else {
                                owner_prop_defaults
                                    .get(&prop_name)
                                    .cloned()
                                    .unwrap_or(Value::Null)
                            };
                            params.insert(k.clone(), fallback.clone());
                            // Only emit `HostProp` when lowering the root component itself. Inside
                            // an expanded child instance (`!instance_stack.is_empty()`), the child's
                            // prop is already bound to a concrete value — emitting `HostProp` would
                            // reference a non-existent `props.<childProp>` on the enclosing parent!
                            if self.instance_stack.is_empty() {
                                bindings.insert(
                                    k.clone(),
                                    BindingSource::HostProp {
                                        prop: prop_name,
                                        fallback,
                                    },
                                );
                            } else {
                                bindings.insert(
                                    k.clone(),
                                    BindingSource::Literal { value: fallback },
                                );
                            }
                            continue;
                        }

                        // 2. Shared canonical token reference (`var(theme.ink)` or `theme.ink`)?
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved_val = expr_to_json_value(&resolved);
                        params.insert(k.clone(), resolved_val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: resolved_val,
                                },
                            );
                        } else {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Literal {
                                    value: resolved_val,
                                },
                            );
                        }
                    }
                }

                if !el.overrides.is_empty() {
                    let resolved_ov = paperclip::resolve_instance_overrides(
                        self.graph,
                        &target_file,
                        target_comp,
                        &el.overrides,
                    );
                    if !resolved_ov.root_variants.is_empty() {
                        let acts = paperclip::resolve_variant_activations(
                            target_comp,
                            &resolved_ov.root_variants,
                        );
                        for (vn, is_on) in acts.bool_variants {
                            variants.insert(vn, is_on);
                        }
                        for (grp, st) in acts.exclusive_variants {
                            let val = Value::String(st.clone());
                            params.insert(grp.clone(), val.clone());
                            bindings.insert(grp, BindingSource::Literal { value: val });
                            variants.insert(st, true);
                        }
                    }
                    let root_field = target_comp
                        .render
                        .as_ref()
                        .and_then(|r| r.name.as_deref());
                    let mut apply_mount_override = |k: &str, v: &Expr| {
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved = self.graph.resolve_expr(file, v);
                        let resolved_val = expr_to_json_value(&resolved);
                        params.insert(k.to_string(), resolved_val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.to_string(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: resolved_val,
                                },
                            );
                        } else {
                            bindings.insert(
                                k.to_string(),
                                BindingSource::Literal {
                                    value: resolved_val,
                                },
                            );
                        }
                    };
                    if let Some(rf) = root_field {
                        if let Some(rov) = resolved_ov.elements.get(rf) {
                            for (k, v) in &rov.attrs {
                                apply_mount_override(k, v);
                            }
                            for sb in &rov.styles {
                                if sb.variant_combos.is_empty() {
                                    for (k, v) in self.graph.flatten_style_block(file, sb) {
                                        apply_mount_override(&k, &v);
                                    }
                                }
                            }
                        }
                    }
                }

                let mut children = Vec::new();
                for ch in &el.children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        ch,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut children,
                    );
                }

                return HtmlNode::MountedTarget {
                    virt_id,
                    source_id: el.id.clone(),
                    target: target_kind.to_string(),
                    component_name: target_comp.name.clone(),
                    source_file: target_file,
                    class_name: mount_class,
                    params,
                    bindings,
                    pins,
                    variants,
                    children,
                };
            }

            if let Some(ref target_render) = target_comp.render {
                let comp_key = (target_file.clone(), target_comp.name.clone());
                if self.active_components.len() >= MAX_EXPANSION_DEPTH
                    || !self.active_components.insert(comp_key.clone())
                {
                    return HtmlNode::Element {
                        source_id: el.id.clone(),
                        virt_id: make_virt_id(&el.id, &self.instance_stack),
                        source_file: Some(file.to_string()),
                        instance_path: self.instance_stack.clone(),
                        component_ref: Some(ComponentRefMeta {
                            file: target_file,
                            name: target_comp.name.clone(),
                        }),
                        tag: "div".to_string(),
                        class_name: scoped_class(&owner_comp.name, &target_comp.name, &el.id),
                        name: None,
                        attrs: BTreeMap::from([(
                            "data-pc-cycle".to_string(),
                            target_comp.name.clone(),
                        )]),
                        attr_props: BTreeMap::new(),
                        react_instance: None,
                        children: Vec::new(),
                    };
                }
                let mut child_props = BTreeMap::new();
                let mut child_expr_props = BTreeMap::new();
                for (ns, p) in target_comp.all_props() {
                    if let Some(ref def) = p.default {
                        let resolved = self.graph.resolve_expr(&target_file, def);
                        child_expr_props.insert(p.name.clone(), resolved.clone());
                        let val_str = format_prop_css_value(&resolved);
                        child_props.insert(p.name.clone(), val_str.clone());
                        flatten_map_prop_strings(&p.name, &resolved, &mut child_props);
                        if let Some(ns_name) = ns {
                            child_props.insert(format!("{ns_name}.{}", p.name), val_str);
                        }
                    }
                }
                for (k, v) in &el.args {
                    if let Some(pname) = match_component_prop_name(owner_comp, v) {
                        if let Some(bound_val) = prop_bindings.get(&pname) {
                            let typed_expr = lookup_component_prop_default(owner_comp, &pname)
                                .map(|d| self.graph.resolve_expr(file, d))
                                .filter(|resolved| format_prop_css_value(resolved) == *bound_val)
                                .unwrap_or_else(|| Expr::Str(bound_val.clone()));
                            child_expr_props.insert(k.clone(), typed_expr);
                            child_props.insert(k.clone(), bound_val.clone());
                        }
                        // If the parent prop has no binding/default, leave target's default intact.
                        continue;
                    }
                    if match_component_bool_variant_name(owner_comp, v).is_some() {
                        continue;
                    }
                    if let Some((_, initial)) = match_component_exclusive_variant_name(owner_comp, v)
                    {
                        child_expr_props.insert(k.clone(), Expr::Str(initial.clone()));
                        child_props.insert(k.clone(), initial);
                        continue;
                    }
                    let resolved = self.graph.resolve_expr(file, v);
                    child_expr_props.insert(k.clone(), resolved.clone());
                    child_props.insert(k.clone(), format_prop_css_value(&resolved));
                    flatten_map_prop_strings(k, &resolved, &mut child_props);
                }

                let mut child_slots: BTreeMap<String, (Option<String>, Vec<HtmlNode>)> =
                    BTreeMap::new();
                let mut explicit_empty_slots: BTreeSet<String> = BTreeSet::new();
                let mut default_children = Vec::new();
                for ch in &el.children {
                    match ch {
                        ChildNode::Insert {
                            id, name, children, ..
                        } => {
                            let mut lowered = Vec::new();
                            for c in children {
                                self.lower_child_into(
                                    file,
                                    owner_comp,
                                    c,
                                    root_class,
                                    emit_base_css,
                                    prop_bindings,
                                    slot_inserts,
                                    &[],
                                    &mut lowered,
                                );
                            }
                            if lowered.is_empty() && name != "children" {
                                explicit_empty_slots.insert(name.clone());
                            }
                            child_slots.insert(name.clone(), (Some(id.clone()), lowered));
                        }
                        other => {
                            self.lower_child_into(
                                file,
                                owner_comp,
                                other,
                                root_class,
                                emit_base_css,
                                prop_bindings,
                                slot_inserts,
                                &[],
                                &mut default_children,
                            );
                        }
                    }
                }
                if !default_children.is_empty() && !child_slots.contains_key("children") {
                    child_slots.insert("children".to_string(), (None, default_children));
                }

                // Instance-specific scope class guarantees `override` NEVER leaks across sibling instances!
                let base_target_root =
                    scoped_class(&target_comp.name, &target_render.tag, &target_render.id);
                let inst_scope = format!("_pc_inst_{}", sanitize_ident(&el.id));

                let mut child_overrides: Vec<IncomingOverride> = el
                    .overrides
                    .iter()
                    .map(|ov| IncomingOverride {
                        path: ov.path.clone(),
                        styles: ov.styles.clone(),
                        attrs: ov.attrs.clone(),
                        variants: ov.variants.clone(),
                        text: ov.text.clone(),
                        scope_class: inst_scope.clone(),
                        source_file: file.to_string(),
                    })
                    .collect();
                // Forward matching caller `incoming_overrides` targeting this nested component instance
                // (e.g. `override badge { variant active; style { ... } }` or `override badge.label { ... }`).
                let mut instance_override_variants: Vec<String> = Vec::new();
                for ov in incoming_overrides {
                    if ov.path.is_empty() {
                        for vname in &ov.variants {
                            if !instance_override_variants.contains(vname) {
                                instance_override_variants.push(vname.clone());
                            }
                        }
                        let mut forwarded = ov.clone();
                        forwarded.variants.clear();
                        child_overrides.push(forwarded);
                    } else if el.name.as_deref() == Some(ov.path[0].as_str()) {
                        if ov.path.len() == 1 {
                            for vname in &ov.variants {
                                if !instance_override_variants.contains(vname) {
                                    instance_override_variants.push(vname.clone());
                                }
                            }
                            let mut targeted = ov.clone();
                            targeted.path = Vec::new();
                            targeted.variants.clear();
                            child_overrides.push(targeted);
                        } else {
                            let mut next = ov.clone();
                            next.path = ov.path[1..].to_vec();
                            child_overrides.push(next);
                        }
                    } else {
                        child_overrides.push(ov.clone());
                    }
                }
                if !el.styles.is_empty() {
                    child_overrides.push(IncomingOverride {
                        path: Vec::new(),
                        styles: el.styles.clone(),
                        attrs: Vec::new(),
                        variants: Vec::new(),
                        text: None,
                        scope_class: inst_scope.clone(),
                        source_file: file.to_string(),
                    });
                }

                // Emit the target component's base CSS rules at most once per compiled graph.
                // In multi-file React/CSS builds (`emit_imported_component_css == false`),
                // imported components own their own `.pc.css` so consumers only emit overrides!
                let emit_this_target =
                    self.emit_imported_component_css || target_file == self.graph.entry;
                let need_target_base_css =
                    emit_this_target && self.emitted_component_css.insert(comp_key.clone());
                let saved_dynamic_vars = std::mem::take(&mut self.current_dynamic_vars);
                let saved_dynamic_formats = std::mem::take(&mut self.current_dynamic_var_formats);
                let saved_dynamic_guards = std::mem::take(&mut self.current_dynamic_var_guards);
                // Legacy Paperclip provenance invariant:
                // Slotted `insert` children above were lowered with `caller_stack` (preserving caller provenance),
                // and NOW we push `el.id` before lowering `target_render` so every expanded shadow descendant
                // receives a globally unique `virt_id = "<inst1>.<inst2>.<leafId>"` and `instance_path`.
                let caller_stack = self.instance_stack.clone();
                self.instance_stack.push(el.id.clone());
                let mut node = self.lower_element(
                    &target_file,
                    target_comp,
                    target_render,
                    &base_target_root,
                    need_target_base_css,
                    &child_props,
                    &child_slots,
                    &child_overrides,
                );
                self.instance_stack.pop();
                if need_target_base_css {
                    self.emit_component_transitions(&target_file, target_comp, &base_target_root);
                    self.emit_component_blends(&target_file, target_comp, &base_target_root);
                    let child_dyn: Vec<(String, String)> =
                        std::mem::take(&mut self.current_dynamic_vars)
                            .into_iter()
                            .collect();
                    self.component_dynamic_vars
                        .insert(comp_key.clone(), child_dyn);
                }
                self.current_dynamic_vars = saved_dynamic_vars;
                self.current_dynamic_var_formats = saved_dynamic_formats;
                self.current_dynamic_var_guards = saved_dynamic_guards;
                self.active_components.remove(&comp_key);
                // Attach instance provenance (caller `source_id`, `virt_id`, `source_file`, `instance_path`,
                // `component_ref`), scope class, explicit boolean & exclusive variant classes, dynamic CSS vars,
                // and React component call metadata for TSX codegen.
                if let HtmlNode::Element {
                    ref mut source_id,
                    ref mut virt_id,
                    ref mut source_file,
                    ref mut instance_path,
                    ref mut component_ref,
                    ref mut class_name,
                    ref mut attrs,
                    ref mut react_instance,
                    ..
                } = node
                {
                    *source_id = el.id.clone();
                    *virt_id = make_virt_id(&el.id, &caller_stack);
                    *source_file = Some(file.to_string());
                    *instance_path = caller_stack;
                    *component_ref = Some(ComponentRefMeta {
                        file: target_file.clone(),
                        name: target_comp.name.clone(),
                    });
                    let mut extra = vec![inst_scope.clone()];
                    for vname in &instance_override_variants {
                        let cls = format!("v-{}", sanitize_ident(vname));
                        if !extra.contains(&cls) {
                            extra.push(cls);
                        }
                    }
                    let mut bool_variants = BTreeMap::new();
                    for v in &target_comp.variants {
                        match &v.kind {
                            VariantKind::Boolean { name, triggers } => {
                                if paperclip::is_prop_derived_variant(target_comp, v) {
                                    if paperclip::eval_prop_triggers(
                                        self.graph,
                                        &target_file,
                                        triggers,
                                        &child_expr_props,
                                    ) {
                                        extra.push(format!("v-{}", sanitize_ident(name)));
                                    }
                                } else if let Some((_, val)) = el.args.iter().find(|(k, _)| k == name) {
                                    if let Some(pname) = match_component_prop_name(owner_comp, val) {
                                        let is_on = prop_bindings
                                            .get(&pname)
                                            .map(|s| s == "true")
                                            .unwrap_or(false);
                                        if is_on {
                                            extra.push(format!("v-{}", sanitize_ident(name)));
                                        }
                                        // Leave out of `bool_variants` so `prop_args` forwards it dynamically in React!
                                    } else if match_component_bool_variant_name(owner_comp, val).is_some() {
                                        // Forward parent boolean variant dynamically via `prop_args`.
                                    } else {
                                        let is_on = matches!(
                                            self.graph.resolve_expr(file, val),
                                            Expr::Bool(true)
                                        );
                                        bool_variants.insert(name.clone(), is_on);
                                        if is_on {
                                            extra.push(format!("v-{}", sanitize_ident(name)));
                                        }
                                    }
                                }
                            }
                            VariantKind::Exclusive { group, states, .. } => {
                                if let Some((_, val)) = el.args.iter().find(|(k, _)| k == group) {
                                    let resolved = self.graph.resolve_expr(file, val);
                                    let chosen = expr_to_plain_text(&resolved);
                                    if states.iter().any(|s| s == &chosen) {
                                        extra.push(format!("v-{}", sanitize_ident(&chosen)));
                                    }
                                }
                                for st in states {
                                    if let Some((_, val)) = el.args.iter().find(|(k, _)| k == st) {
                                        if matches!(
                                            self.graph.resolve_expr(file, val),
                                            Expr::Bool(true)
                                        ) {
                                            extra.push(format!("v-{}", sanitize_ident(st)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    class_name.push(' ');
                    class_name.push_str(&extra.join(" "));

                    // Propagate dynamic `--pc-*` CSS vars from instance props onto the live canvas element
                    if let Some(dyn_vars) = self.component_dynamic_vars.get(&comp_key) {
                        let mut style_parts = Vec::new();
                        if let Some(existing) = attrs.get("style") {
                            if !existing.trim().is_empty() {
                                style_parts.push(existing.trim().trim_end_matches(';').to_string());
                            }
                        }
                        for (prop_name, css_var) in dyn_vars {
                            if let Some(val) = child_props.get(prop_name) {
                                style_parts.push(format!("{css_var}: {val}"));
                            }
                        }
                        if !style_parts.is_empty() {
                            attrs.insert("style".to_string(), style_parts.join("; "));
                        }
                    }

                    if !self.preview_mode {
                    let import_namespace = if target_file == self.graph.entry {
                        None
                    } else {
                        self.graph.documents.get(&self.graph.entry).and_then(|entry_doc| {
                            entry_doc.imports.iter().find_map(|imp| {
                                let resolved_imp =
                                    self.graph.resolve_import_path(&self.graph.entry, imp);
                                (resolved_imp == target_file).then(|| imp.namespace.clone())
                            })
                        })
                    };

                    if target_file == self.graph.entry || import_namespace.is_some() {
                        let mut static_args = BTreeMap::new();
                        let mut static_expr_args = BTreeMap::new();
                        let mut prop_args = BTreeMap::new();
                        for (k, v) in &el.args {
                            if bool_variants.contains_key(k) {
                                continue;
                            }
                            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                                prop_args.insert(k.clone(), pname.clone());
                                if let Some(def) = lookup_component_prop_default(owner_comp, &pname)
                                {
                                    let resolved = self.graph.resolve_expr(file, def);
                                    static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                                    let resolved_ts = resolve_expr_preserving_token_vars(
                                        self.graph,
                                        file,
                                        def,
                                        self.token_prefix,
                                    );
                                    static_expr_args.insert(k.clone(), resolved_ts);
                                }
                                continue;
                            }
                            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                                prop_args.insert(k.clone(), vname);
                                continue;
                            }
                            if let Some((group, initial)) =
                                match_component_exclusive_variant_name(owner_comp, v)
                            {
                                prop_args.insert(k.clone(), group);
                                static_args.insert(k.clone(), initial.clone());
                                static_expr_args.insert(k.clone(), Expr::Str(initial));
                                continue;
                            }
                            let resolved = self.graph.resolve_expr(file, v);
                            static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                            let resolved_ts = resolve_expr_preserving_token_vars(
                                self.graph,
                                file,
                                v,
                                self.token_prefix,
                            );
                            static_expr_args.insert(k.clone(), resolved_ts);
                        }
                        let resolved_ov = paperclip::resolve_instance_overrides(
                            self.graph,
                            &target_file,
                            target_comp,
                            &el.overrides,
                        );
                        // Root-level `override root { variant ... }` activates variants on the call itself.
                        if !resolved_ov.root_variants.is_empty() {
                            let root_acts = paperclip::resolve_variant_activations(
                                target_comp,
                                &resolved_ov.root_variants,
                            );
                            for (vn, on) in root_acts.bool_variants {
                                bool_variants.insert(vn, on);
                            }
                            for (grp, st) in root_acts.exclusive_variants {
                                static_args.insert(grp.clone(), st.clone());
                                static_expr_args.insert(grp, Expr::Str(st));
                            }
                        }
                        let part_overrides = build_react_part_overrides(
                            self.graph,
                            file,
                            self.token_prefix,
                            &resolved_ov,
                        );
                        *react_instance = Some(ReactComponentCall {
                            component_name: target_comp.name.clone(),
                            import_namespace,
                            scope_class: inst_scope,
                            instance_name: el.name.clone(),
                            static_args,
                            static_expr_args,
                            prop_args,
                            bool_variants,
                            slots: child_slots
                                .into_iter()
                                .map(|(k, (_, nodes))| (k, nodes))
                                .collect(),
                            explicit_empty_slots,
                            part_overrides,
                            external_script: None,
                            external_symbol_args: BTreeMap::new(),
                            signal_forwards: el.signals.clone(),
                        });
                    }
                    }
                }
                return node;
            } else if let Some(mut ext_binding) =
                extract_external_react_binding(self.graph, &target_file, target_comp)
            {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let inst_scope = format!("_pc_inst_{}", sanitize_ident(&el.id));
                let has_outer_styles = !el.styles.is_empty();
                ext_binding.has_outer_styles = has_outer_styles;
                if emit_base_css {
                    for st in &el.styles {
                        self.emit_style_rule(file, owner_comp, root_class, &inst_scope, None, st);
                    }
                }

                let mut static_args = BTreeMap::new();
                let mut static_expr_args = BTreeMap::new();
                let mut prop_args = BTreeMap::new();
                let mut bool_variants = BTreeMap::new();
                let mut external_symbol_args = BTreeMap::new();

                if !self.preview_mode {
                    let target_bool_variants: BTreeSet<String> = target_comp
                        .variants
                        .iter()
                        .filter_map(|v| match &v.kind {
                            VariantKind::Boolean { name, .. } => Some(name.clone()),
                            _ => None,
                        })
                        .collect();

                    for (k, v) in &el.args {
                        if target_bool_variants.contains(k) {
                            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                                prop_args.insert(k.clone(), pname);
                                continue;
                            }
                            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                                prop_args.insert(k.clone(), vname);
                                continue;
                            }
                            let is_on = matches!(self.graph.resolve_expr(file, v), Expr::Bool(true));
                            bool_variants.insert(k.clone(), is_on);
                            continue;
                        }
                        if let Some(pname) = match_component_prop_name(owner_comp, v) {
                            prop_args.insert(k.clone(), pname.clone());
                            if let Some(def) = lookup_component_prop_default(owner_comp, &pname) {
                                let resolved = self.graph.resolve_expr(file, def);
                                static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                                let resolved_ts = resolve_expr_preserving_token_vars(
                                    self.graph,
                                    file,
                                    def,
                                    self.token_prefix,
                                );
                                static_expr_args.insert(k.clone(), resolved_ts);
                            }
                            continue;
                        }
                        if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                            prop_args.insert(k.clone(), vname);
                            continue;
                        }
                        if let Some((group, initial)) =
                            match_component_exclusive_variant_name(owner_comp, v)
                        {
                            prop_args.insert(k.clone(), group);
                            static_args.insert(k.clone(), initial.clone());
                            static_expr_args.insert(k.clone(), Expr::Str(initial));
                            continue;
                        }
                        let resolved = self.graph.resolve_expr(file, v);
                        if let Some((sym_pkg, sym_name)) = extract_react_icon_symbol(&resolved) {
                            external_symbol_args.insert(k.clone(), (sym_pkg, sym_name));
                            continue;
                        }
                        static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                        let resolved_ts = resolve_expr_preserving_token_vars(
                            self.graph,
                            file,
                            v,
                            self.token_prefix,
                        );
                        static_expr_args.insert(k.clone(), resolved_ts);
                    }
                }

                let mut child_slots: BTreeMap<String, Vec<HtmlNode>> = BTreeMap::new();
                let mut explicit_empty_slots: BTreeSet<String> = BTreeSet::new();
                let mut default_children = Vec::new();
                let mut placeholder_children = Vec::new();
                for ch in &el.children {
                    match ch {
                        ChildNode::Insert { name, children, .. } => {
                            let mut lowered = Vec::new();
                            for c in children {
                                self.lower_child_into(
                                    file,
                                    owner_comp,
                                    c,
                                    root_class,
                                    emit_base_css,
                                    prop_bindings,
                                    slot_inserts,
                                    &[],
                                    &mut lowered,
                                );
                            }
                            if self.preview_mode {
                                placeholder_children.extend(lowered);
                            } else {
                                if lowered.is_empty() && name != "children" {
                                    explicit_empty_slots.insert(name.clone());
                                }
                                placeholder_children.extend(lowered.clone());
                                child_slots.insert(name.clone(), lowered);
                            }
                        }
                        other => {
                            self.lower_child_into(
                                file,
                                owner_comp,
                                other,
                                root_class,
                                emit_base_css,
                                prop_bindings,
                                slot_inserts,
                                &[],
                                &mut default_children,
                            );
                        }
                    }
                }
                if !default_children.is_empty() && !child_slots.contains_key("children") {
                    if self.preview_mode {
                        placeholder_children.extend(default_children);
                    } else {
                        placeholder_children.extend(default_children.clone());
                        child_slots.insert("children".to_string(), default_children);
                    }
                }

                let mut placeholder_attrs = BTreeMap::new();
                placeholder_attrs.insert("data-pc-external".to_string(), target_comp.name.clone());
                placeholder_attrs.insert("data-pc-external-src".to_string(), ext_binding.src.clone());

                return HtmlNode::Element {
                    source_id: el.id.clone(),
                    virt_id,
                    source_file: Some(file.to_string()),
                    instance_path: self.instance_stack.clone(),
                    component_ref: Some(ComponentRefMeta {
                        file: target_file,
                        name: target_comp.name.clone(),
                    }),
                    tag: "div".to_string(),
                    class_name: inst_scope.clone(),
                    name: el.name.clone(),
                    attrs: placeholder_attrs,
                    attr_props: BTreeMap::new(),
                    react_instance: if self.preview_mode {
                        None
                    } else {
                        Some(ReactComponentCall {
                            component_name: target_comp.name.clone(),
                            import_namespace: None,
                            scope_class: inst_scope,
                            instance_name: el.name.clone(),
                            static_args,
                            static_expr_args,
                            prop_args,
                            bool_variants,
                            slots: child_slots,
                            explicit_empty_slots,
                            part_overrides: BTreeMap::new(),
                            external_script: Some(ext_binding),
                            external_symbol_args,
                            signal_forwards: el.signals.clone(),
                        })
                    },
                    children: placeholder_children,
                };
            } else if is_host_widget_component(self.graph, &target_file, target_comp) {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let mount_class = scoped_class(&owner_comp.name, &target_comp.name, &el.id);
                if emit_base_css {
                    for st in &el.styles {
                        self.emit_style_rule(file, owner_comp, root_class, &mount_class, None, st);
                    }
                }
                let mut params = Map::new();
                let mut bindings = BTreeMap::new();
                for (_, p) in target_comp.all_props() {
                    if let Some(ref def) = p.default {
                        let resolved = self.graph.resolve_expr(&target_file, def);
                        let val = expr_to_json_value(&resolved);
                        params.insert(p.name.clone(), val.clone());
                        bindings.insert(p.name.clone(), BindingSource::Literal { value: val });
                    }
                }
                for (k, v) in &el.args {
                    if let Some(pname) = match_component_prop_name(owner_comp, v) {
                        let fallback = lookup_component_prop_default(owner_comp, &pname)
                            .map(|d| expr_to_json_value(&self.graph.resolve_expr(file, d)))
                            .unwrap_or(Value::Null);
                        params.insert(k.clone(), fallback.clone());
                        bindings.insert(
                            k.clone(),
                            BindingSource::HostProp {
                                prop: pname,
                                fallback,
                            },
                        );
                    } else {
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved = self.graph.resolve_expr(file, v);
                        let val = expr_to_json_value(&resolved);
                        params.insert(k.clone(), val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: val,
                                },
                            );
                        } else {
                            bindings.insert(k.clone(), BindingSource::Literal { value: val });
                        }
                    }
                }
                let mut children = Vec::new();
                for ch in &el.children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        ch,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut children,
                    );
                }
                return HtmlNode::MountedTarget {
                    virt_id,
                    source_id: el.id.clone(),
                    target: "host".to_string(),
                    component_name: target_comp.name.clone(),
                    source_file: target_file,
                    class_name: mount_class,
                    params,
                    bindings,
                    pins: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    children,
                };
            }
        }

        let class_name = if el.id == owner_comp.render.as_ref().map(|r| r.id.as_str()).unwrap_or("")
        {
            root_class.to_string()
        } else {
            scoped_class(&owner_comp.name, &el.tag, &el.id)
        };

        // Emit explicit styles on this element (skip duplicating base rules when rendering a secondary instance)
        if emit_base_css {
            for style in &el.styles {
                self.emit_style_rule(file, owner_comp, root_class, &class_name, None, style);
            }
            // Auto-emit `container-type: inline-size` on any container whose descendants (or invoked
            // child components) use universal `container.*` queries, unless already declared!
            if self.element_children_need_container_type(file, owner_comp, el)
                && !el.styles.iter().any(|s| {
                    s.declarations.iter().any(|d| {
                        matches!(
                            canonical_css_prop(&d.name).as_str(),
                            "container-type" | "container"
                        )
                    })
                })
            {
                self.rules.push(CssRule {
                    selector: format!(".{class_name}"),
                    layer: if self.emit_imported_component_css {
                        None
                    } else {
                        Some("pc.base".to_string())
                    },
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: vec![("container-type".to_string(), "inline-size".to_string())],
                });
            }
            // Emit ambient & `style global` blocks authored directly inside direct `slot` children
            for child in &el.children {
                if let ChildNode::Slot { styles, .. } = child {
                    for slot_style in styles {
                        self.emit_style_rule(
                            file,
                            owner_comp,
                            root_class,
                            &class_name,
                            None,
                            slot_style,
                        );
                    }
                }
            }
        }

        // Apply any incoming instance-scoped overrides targeting this element
        let mut child_overrides = Vec::new();
        let mut override_attrs = Vec::new();
        let mut override_variants: Vec<String> = Vec::new();
        let mut override_text = None;
        for ov in incoming_overrides {
            if ov.path.is_empty() {
                for style in &ov.styles {
                    self.emit_style_rule(
                        &ov.source_file,
                        owner_comp,
                        root_class,
                        &class_name,
                        Some(&ov.scope_class),
                        style,
                    );
                }
                override_attrs.extend(ov.attrs.clone());
                for vname in &ov.variants {
                    if !override_variants.contains(vname) {
                        override_variants.push(vname.clone());
                    }
                }
                if ov.text.is_some() {
                    override_text = ov.text.clone();
                }
            } else if el.name.as_deref() == Some(ov.path[0].as_str()) {
                if ov.path.len() == 1 {
                    for style in &ov.styles {
                        self.emit_style_rule(
                            &ov.source_file,
                            owner_comp,
                            root_class,
                            &class_name,
                            Some(&ov.scope_class),
                            style,
                        );
                    }
                    override_attrs.extend(ov.attrs.clone());
                    for vname in &ov.variants {
                        if !override_variants.contains(vname) {
                            override_variants.push(vname.clone());
                        }
                    }
                    if ov.text.is_some() {
                        override_text = ov.text.clone();
                    }
                } else {
                    let mut next = ov.clone();
                    next.path = ov.path[1..].to_vec();
                    child_overrides.push(next);
                }
            } else {
                child_overrides.push(ov.clone());
            }
        }
        let mut final_class_name = class_name;
        for vname in override_variants {
            let cls = format!("v-{}", sanitize_ident(&vname));
            if !final_class_name.split_whitespace().any(|c| c == cls) {
                final_class_name.push(' ');
                final_class_name.push_str(&cls);
            }
        }
        let class_name = final_class_name;

        let mut attrs: BTreeMap<String, String> = BTreeMap::new();
        let mut attr_props = BTreeMap::new();
        for (k, v) in &el.args {
            if k == "mode" {
                for res in self.graph.resolve_mode_arg(file, v) {
                    if let Ok((canonical, _)) = res {
                        let clean = sanitize_ident(&canonical);
                        if !clean.is_empty() {
                            attrs
                                .entry("data-pc-variant".to_string())
                                .and_modify(|existing| {
                                    if !existing.split_whitespace().any(|t| t == clean) {
                                        existing.push(' ');
                                        existing.push_str(&clean);
                                    }
                                })
                                .or_insert(clean);
                        }
                    }
                }
                continue;
            }
            if k == "surface" {
                let resolved = self.graph.resolve_expr(file, v);
                let surf = expr_to_plain_text(&resolved).trim().to_string();
                if !surf.is_empty() {
                    let clean = sanitize_ident(&surf);
                    attrs
                        .entry("data-pc-variant".to_string())
                        .and_modify(|existing| {
                            if !existing.split_whitespace().any(|t| t == clean) {
                                existing.push(' ');
                                existing.push_str(&clean);
                            }
                        })
                        .or_insert(clean);
                }
                continue;
            }
            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                attr_props.insert(k.clone(), pname.clone());
                if let Some(bound) = prop_bindings.get(&pname) {
                    attrs.insert(k.clone(), bound.clone());
                }
                continue;
            }
            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                attr_props.insert(k.clone(), vname);
                attrs.insert(k.clone(), "false".to_string());
                continue;
            }
            let resolved = self.graph.resolve_expr(file, v);
            let attr_val = self.resolve_html_attr_value(file, &el.tag, k, &resolved);
            attrs.insert(k.clone(), attr_val);
        }
        for (k, v) in override_attrs {
            if let Some(pname) = match_component_prop_name(owner_comp, &v) {
                attr_props.insert(k.clone(), pname.clone());
                if let Some(bound) = prop_bindings.get(&pname) {
                    attrs.insert(k, bound.clone());
                }
                continue;
            }
            if let Some(vname) = match_component_bool_variant_name(owner_comp, &v) {
                attr_props.insert(k.clone(), vname);
                attrs.insert(k, "false".to_string());
                continue;
            }
            let resolved = self.graph.resolve_expr(file, &v);
            let attr_val = self.resolve_html_attr_value(file, &el.tag, &k, &resolved);
            attrs.insert(k, attr_val);
        }

        let mut children = Vec::new();
        if let Some(ref txt_expr) = override_text {
            let resolved = self.graph.resolve_expr(file, txt_expr);
            let txt_sid = format!("{}:ovtext", el.id);
            children.push(HtmlNode::Text {
                virt_id: make_virt_id(&txt_sid, &self.instance_stack),
                source_id: txt_sid,
                source_file: Some(file.to_string()),
                instance_path: self.instance_stack.clone(),
                value: expr_to_plain_text(&resolved),
                prop_name: None,
                class_name: None,
            });
        } else {
            for ch in &el.children {
                self.lower_child_into(
                    file,
                    owner_comp,
                    ch,
                    root_class,
                    emit_base_css,
                    prop_bindings,
                    slot_inserts,
                    &child_overrides,
                    &mut children,
                );
            }
        }

        HtmlNode::Element {
            source_id: el.id.clone(),
            virt_id: make_virt_id(&el.id, &self.instance_stack),
            source_file: Some(file.to_string()),
            instance_path: self.instance_stack.clone(),
            component_ref: None,
            tag: el.tag.clone(),
            class_name,
            name: el.name.clone(),
            attrs,
            attr_props: if self.preview_mode {
                BTreeMap::new()
            } else {
                attr_props
            },
            react_instance: None,
            children,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_child_into(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        child: &ChildNode,
        root_class: &str,
        emit_base_css: bool,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, (Option<String>, Vec<HtmlNode>)>,
        incoming_overrides: &[IncomingOverride],
        out: &mut Vec<HtmlNode>,
    ) {
        match child {
            ChildNode::Element(el) => out.push(self.lower_element(
                file,
                owner_comp,
                el,
                root_class,
                emit_base_css,
                prop_bindings,
                slot_inserts,
                incoming_overrides,
            )),
            ChildNode::Text {
                id,
                value,
                styles,
                ..
            } => {
                let resolved = self.graph.resolve_expr(file, value);
                let (text_val, prop_name) = match &resolved {
                    Expr::Keyword(k) if prop_bindings.contains_key(k) => (
                        prop_bindings.get(k).cloned().unwrap_or_default(),
                        Some(k.clone()),
                    ),
                    Expr::Reference(r) if prop_bindings.contains_key(&r.display()) => (
                        prop_bindings.get(&r.display()).cloned().unwrap_or_default(),
                        Some(r.display()),
                    ),
                    _ => {
                        if let Some(pname) = match_component_prop_name(owner_comp, &resolved) {
                            (String::new(), Some(pname))
                        } else {
                            (expr_to_plain_text(&resolved), None)
                        }
                    }
                };
                let class_name = if styles.is_empty() {
                    None
                } else {
                    let cls = scoped_class(&owner_comp.name, "text", id);
                    if emit_base_css {
                        for s in styles {
                            self.emit_style_rule(file, owner_comp, root_class, &cls, None, s);
                        }
                    }
                    Some(cls)
                };
                out.push(HtmlNode::Text {
                    source_id: id.clone(),
                    virt_id: make_virt_id(id, &self.instance_stack),
                    source_file: Some(file.to_string()),
                    instance_path: self.instance_stack.clone(),
                    value: text_val,
                    prop_name,
                    class_name,
                });
            }
            ChildNode::Slot {
                id, name, children, ..
            } => {
                let slot_virt_id = make_virt_id(id, &self.instance_stack);
                let owner_virt_id = if self.instance_stack.is_empty() {
                    None
                } else {
                    Some(self.instance_stack.join("."))
                };
                if let Some((explicit_insert_id, inserted)) = slot_inserts.get(name) {
                    out.push(HtmlNode::SlotStart {
                        virt_id: slot_virt_id.clone(),
                        source_id: explicit_insert_id.clone(),
                        name: name.clone(),
                        owner_virt_id,
                        state: SlotState::Filled,
                    });
                    out.extend(inserted.iter().cloned());
                    out.push(HtmlNode::SlotEnd {
                        virt_id: slot_virt_id,
                        name: name.clone(),
                    });
                    return;
                }
                let mut fallback = Vec::new();
                for c in children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        c,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut fallback,
                    );
                }
                let state = if fallback.is_empty() {
                    SlotState::Empty
                } else {
                    SlotState::Fallback
                };
                let source_id = if self.instance_stack.is_empty() {
                    Some(id.clone())
                } else {
                    None
                };
                out.push(HtmlNode::SlotStart {
                    virt_id: slot_virt_id.clone(),
                    source_id,
                    name: name.clone(),
                    owner_virt_id,
                    state,
                });
                out.extend(fallback);
                out.push(HtmlNode::SlotEnd {
                    virt_id: slot_virt_id,
                    name: name.clone(),
                });
            }
            ChildNode::Insert {
                id, name, children, ..
            } => {
                let ins_virt_id = make_virt_id(id, &self.instance_stack);
                out.push(HtmlNode::SlotStart {
                    virt_id: ins_virt_id.clone(),
                    source_id: Some(id.clone()),
                    name: name.clone(),
                    owner_virt_id: None,
                    state: SlotState::Filled,
                });
                for c in children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        c,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        out,
                    );
                }
                out.push(HtmlNode::SlotEnd {
                    virt_id: ins_virt_id,
                    name: name.clone(),
                });
            }
        }
    }

    fn resolve_html_attr_value(
        &mut self,
        file: &str,
        tag: &str,
        attr_name: &str,
        resolved: &Expr,
    ) -> String {
        if let Expr::FunctionCall { name, args } = resolved {
            if name == "asset" {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    return self
                        .resolve_asset_href(file, raw)
                        .unwrap_or_else(|| raw.to_string());
                }
            }
        }
        let plain = expr_to_plain_text(resolved);
        let is_asset_attr = match attr_name {
            "src" | "poster" => matches!(tag, "img" | "source" | "video" | "audio" | "image"),
            "href" => tag == "image",
            _ => false,
        };
        if is_asset_attr && !plain.is_empty() && !is_external_or_data_url(&plain) {
            if let Some(href) = self.resolve_asset_href(file, &plain) {
                return href;
            }
        }
        plain
    }

    fn emit_style_rule(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        root_class: &str,
        elem_class: &str,
        instance_scope: Option<&str>,
        style: &StyleBlock,
    ) {
        let flat = self.flatten_style_for_css(file, owner_comp, style);
        if flat.is_empty() {
            return;
        }
        let mut declarations: Vec<(String, String)> = Vec::new();
        let mut reduced_transparency_decls: Vec<(String, String)> = Vec::new();
        let mut more_contrast_decls: Vec<(String, String)> = Vec::new();
        for (k, (raw_var, resolved)) in flat {
            let chain = self.effective_target_chain();
            let resolved = paperclip::resolve_select_expr(&resolved, &chain);
            let resolved = self.resolve_expr_assets(file, &resolved);
            let css_prop = canonical_css_prop(&k);
            // CSS Borders Level 4 `cornerShape: squircle` -> `corner-shape: superellipse(1.3);`
            if css_prop == "corner-shape" {
                let raw = format_css_prop_value(&k, &resolved);
                let lowered = match raw.trim().to_ascii_lowercase().as_str() {
                    "squircle" | "continuous" => "superellipse(1.3)".to_string(),
                    other => other.to_string(),
                };
                declarations.push(("corner-shape".to_string(), lowered));
                continue;
            }
            // Layer 1 progressive capability fallbacks (glass, continuous/concentric, contrastEdge)
            if css_prop == "contrast-edge" {
                let edge_val = if let Some(ref var_name) = raw_var {
                    format_css_var_with_fallback(var_name, &format_css_prop_value(&k, &resolved))
                } else {
                    format_css_prop_value(&k, &resolved)
                };
                more_contrast_decls.push(("outline".to_string(), format!("1px solid {edge_val}")));
                more_contrast_decls.push(("outline-offset".to_string(), "-1px".to_string()));
                continue;
            }
            if matches!(css_prop.as_str(), "background" | "background-color") {
                if let Expr::FunctionCall { name, args } = &resolved {
                    if name == "glass" {
                        // Look up the unresolved raw declaration if present so token references like
                        // `glass(fallback: t.overlay)` emit reactive `var(--overlay, ...)` instead of
                        // freezing a static Light-mode literal!
                        let raw_glass_args = style
                            .declarations
                            .iter()
                            .rev()
                            .find(|d| canonical_css_prop(&d.name) == css_prop)
                            .and_then(|d| match &d.value {
                                Expr::FunctionCall { name: n, args: a } if n == "glass" => Some(a.as_slice()),
                                _ => None,
                            });
                        let resolved_fb = extract_glass_arg_css(args, "fallback");
                        let fallback_val = if resolved_fb
                            .as_deref()
                            .is_some_and(|s| s.trim_start().starts_with("var(--"))
                        {
                            resolved_fb
                        } else {
                            raw_glass_args
                                .and_then(|ra| {
                                    let raw_fb = ra
                                        .iter()
                                        .find(|a| a.name.as_deref() == Some("fallback"))
                                        .or_else(|| ra.iter().find(|a| a.name.is_none()))?;
                                    match &raw_fb.value {
                                        Expr::Var(path) | Expr::Reference(path) => self
                                            .graph
                                            .resolve_token_canonical(file, path)
                                            .map(|(tok_owner, canonical, _)| {
                                                let var_name =
                                                    self.token_css_var(&tok_owner, &canonical);
                                                let fb_lit = resolved_fb.clone().unwrap_or_else(
                                                    || "rgba(255, 255, 255, 0.88)".to_string(),
                                                );
                                                format!(
                                                    "var(--{}, {fb_lit})",
                                                    sanitize_css_var_stem(&var_name)
                                                )
                                            }),
                                        _ => None,
                                    }
                                })
                                .or(resolved_fb)
                        }
                        .unwrap_or_else(|| "rgba(255, 255, 255, 0.88)".to_string());
                        let blur_val = extract_glass_arg_css(args, "blur")
                            .unwrap_or_else(|| "20px".to_string());
                        declarations.push((
                            "background".to_string(),
                            format!("color-mix(in oklch, {fallback_val} 74%, transparent)"),
                        ));
                        let filter = format!("blur({blur_val}) saturate(1.4)");
                        declarations.push(("-webkit-backdrop-filter".to_string(), filter.clone()));
                        declarations.push(("backdrop-filter".to_string(), filter));
                        reduced_transparency_decls.push(("background".to_string(), fallback_val));
                        reduced_transparency_decls
                            .push(("-webkit-backdrop-filter".to_string(), "none".to_string()));
                        reduced_transparency_decls
                            .push(("backdrop-filter".to_string(), "none".to_string()));
                        continue;
                    }
                }
            }
            if css_prop == "border-radius" {
                if let Expr::FunctionCall { name, args } = &resolved {
                    if name == "continuous" {
                        let r_val = args
                            .first()
                            .map(|a| format_css_value(&a.value))
                            .unwrap_or_else(|| "12px".to_string());
                        if let Some(ref var_name) = raw_var {
                            declarations.push((
                                css_prop,
                                format!("var(--{}, {r_val})", sanitize_css_var_stem(var_name)),
                            ));
                        } else {
                            declarations.push((css_prop, r_val));
                        }
                        declarations.push(("corner-shape".to_string(), "superellipse(1.3)".to_string()));
                        continue;
                    }
                    if name == "concentric" && args.len() >= 2 {
                        let outer = format_css_value(&args[0].value);
                        let inset = format_css_value(&args[1].value);
                        declarations.push((
                            css_prop,
                            format!("max(4px, calc({outer} - {inset}))"),
                        ));
                        declarations.push(("corner-shape".to_string(), "superellipse(1.3)".to_string()));
                        continue;
                    }
                }
            }
            if let Expr::FunctionCall { name, args } = &resolved {
                if name == "prefer" && !args.is_empty() {
                    // `prefer(100dvh, fallback: 100vh)` — preferred value first (matching T53's
                    // `glass(fallback: ...)` convention); emit fallback first in CSS so modern
                    // browsers override it with the preferred value if supported.
                    for arg in order_prefer_args_for_css(args) {
                        let resolved_arg = self.resolve_expr_assets(file, &arg.value);
                        let token_var = match &arg.value {
                            Expr::Var(path) | Expr::Reference(path) => self
                                .graph
                                .resolve_token_canonical(file, path)
                                .map(|(tok_owner, canonical, _)| {
                                    self.token_css_var(&tok_owner, &canonical)
                                }),
                            _ => None,
                        };
                        if let Some(tv) = token_var {
                            declarations.push((
                                css_prop.clone(),
                                format!(
                                    "var(--{}, {})",
                                    sanitize_css_var_stem(&tv),
                                    format_css_prop_value(&k, &resolved_arg)
                                ),
                            ));
                        } else {
                            declarations.push((
                                css_prop.clone(),
                                format_css_prop_value(&k, &resolved_arg),
                            ));
                        }
                    }
                    continue;
                }
            }
            if let Some(var_name) = raw_var {
                declarations.push((
                    css_prop,
                    format_css_var_with_fallback(&var_name, &format_css_prop_value(&k, &resolved)),
                ));
            } else {
                expand_structured_css_decl(&k, &resolved, &mut declarations);
            }
        }

        let style_pseudo = style.pseudo.as_deref().map(str::trim).unwrap_or("");
        let global_target = match style.global_target.as_deref() {
            Some(raw) => match paperclip::validate_global_style_target(raw) {
                Ok(safe) => Some(safe),
                Err(_) => return,
            },
            None => None,
        };

        let rule_layer = if global_target.is_some() {
            Some("pc.inner".to_string())
        } else if instance_scope.is_none() {
            self.base_rule_layer()
        } else {
            None
        };

        let attach_global = |sel: String| -> String {
            match global_target {
                Some(gt) => format_global_selector(&sel, gt),
                None => sel,
            }
        };

        if style.variant_combos.is_empty() {
            let selector = attach_global(match instance_scope {
                Some(scope) if elem_class == root_class => {
                    format!(".{root_class}.{scope}.{scope}.{scope}{style_pseudo}")
                }
                Some(scope) => format!(".{scope}.{scope}.{scope} .{elem_class}{style_pseudo}"),
                None => format!(".{elem_class}{style_pseudo}"),
            });
            if !declarations.is_empty() {
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: rule_layer.clone(),
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations,
                });
            }
            if !reduced_transparency_decls.is_empty() {
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: rule_layer.clone(),
                    media: Some("(prefers-reduced-transparency: reduce)".to_string()),
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: reduced_transparency_decls,
                });
            }
            if !more_contrast_decls.is_empty() {
                self.rules.push(CssRule {
                    selector,
                    layer: rule_layer,
                    media: Some("(prefers-contrast: more)".to_string()),
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: more_contrast_decls,
                });
            }
            // Also emit any nested state/pseudo/global styles inherited from extended `public style`s
            self.emit_inherited_nested_styles(
                file,
                owner_comp,
                root_class,
                elem_class,
                instance_scope,
                style,
            );
            return;
        }

        // True DNF expansion across all OR-separated `and_group`s in `style variant a + b, c + d, e, f`!
        let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
        for and_group in &style.variant_combos {
            let mut acc = vec![CssTriggerBranch {
                always_on: true,
                ..CssTriggerBranch::default()
            }];
            for vname in and_group {
                let v_branches = self.expand_variant_to_css_branches(file, owner_comp, vname);
                let mut next = Vec::new();
                for left in &acc {
                    for right in &v_branches {
                        next.push(left.merge(right));
                    }
                }
                acc = next;
            }
            all_branches.extend(acc);
        }

        // Group selectors that share identical (media, container, supports, starting_style, position_try)
        type AtRuleKey = (
            Option<String>,
            Option<String>,
            Option<String>,
            bool,
            Option<String>,
        );
        let mut grouped: BTreeMap<AtRuleKey, Vec<String>> = BTreeMap::new();
        for branch in all_branches {
            let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
            let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
            let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));
            let starting_style = branch.starting_style;
            let position_try = branch.position_try.clone();

            let mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
            let elem_pseudos = format!("{}{}", branch.pseudo_elements.join(""), style_pseudo);
            let root_with_scope = match instance_scope {
                Some(scope) => format!(".{root_class}.{scope}.{scope}.{scope}{mods}"),
                None => format!(".{root_class}{mods}"),
            };
            let base_sel = if elem_class == root_class {
                format!("{root_with_scope}{elem_pseudos}")
            } else {
                format!("{root_with_scope} .{elem_class}{elem_pseudos}")
            };
            let full_sel = attach_global(if branch.ancestors.is_empty() {
                base_sel
            } else {
                // Substitute `&` in ancestor context selectors like `".dark &"`
                let mut sel = base_sel;
                for anc in &branch.ancestors {
                    if anc.contains('&') {
                        sel = anc.replace('&', &sel);
                    } else {
                        sel = format!("{anc} {sel}");
                    }
                }
                sel
            });

            let list = grouped
                .entry((media, container, supports, starting_style, position_try))
                .or_default();
            if !list.contains(&full_sel) {
                list.push(full_sel);
            }
        }

        for ((media, container, supports, starting_style, position_try), selectors) in grouped {
            let joined = selectors.join(", ");
            if !declarations.is_empty() {
                self.rules.push(CssRule {
                    selector: joined.clone(),
                    layer: rule_layer.clone(),
                    media: media.clone(),
                    container: container.clone(),
                    supports: supports.clone(),
                    starting_style,
                    position_try: position_try.clone(),
                    declarations: declarations.clone(),
                });
            }
            if !reduced_transparency_decls.is_empty() {
                let rt_media = match &media {
                    Some(m) => format!("{m} and (prefers-reduced-transparency: reduce)"),
                    None => "(prefers-reduced-transparency: reduce)".to_string(),
                };
                self.rules.push(CssRule {
                    selector: joined.clone(),
                    layer: rule_layer.clone(),
                    media: Some(rt_media),
                    container: container.clone(),
                    supports: supports.clone(),
                    starting_style,
                    position_try: position_try.clone(),
                    declarations: reduced_transparency_decls.clone(),
                });
            }
            if !more_contrast_decls.is_empty() {
                let mc_media = match &media {
                    Some(m) => format!("{m} and (prefers-contrast: more)"),
                    None => "(prefers-contrast: more)".to_string(),
                };
                self.rules.push(CssRule {
                    selector: joined,
                    layer: rule_layer.clone(),
                    media: Some(mc_media),
                    container,
                    supports,
                    starting_style,
                    position_try,
                    declarations: more_contrast_decls.clone(),
                });
            }
        }

        self.emit_inherited_nested_styles(
            file,
            owner_comp,
            root_class,
            elem_class,
            instance_scope,
            style,
        );
    }

    fn emit_inherited_nested_styles(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        root_class: &str,
        elem_class: &str,
        instance_scope: Option<&str>,
        style: &StyleBlock,
    ) {
        let mut collected: Vec<(String, StyleBlock)> = Vec::new();
        let mut visited = BTreeSet::new();
        self.collect_extended_nested_styles(file, style, &mut collected, &mut visited);
        for (src_file, mut nested) in collected {
            // Merge outer variant_combos if the element's `style extends` was itself variant-guarded
            if !style.variant_combos.is_empty() {
                if nested.variant_combos.is_empty() {
                    nested.variant_combos = style.variant_combos.clone();
                } else {
                    let mut combined = Vec::new();
                    for outer in &style.variant_combos {
                        for inner in &nested.variant_combos {
                            let mut merged = outer.clone();
                            merged.extend(inner.iter().cloned());
                            combined.push(merged);
                        }
                    }
                    nested.variant_combos = combined;
                }
            }
            self.emit_style_rule(
                &src_file,
                owner_comp,
                root_class,
                elem_class,
                instance_scope,
                &nested,
            );
        }
    }

    fn collect_extended_nested_styles(
        &self,
        from_file: &str,
        style: &StyleBlock,
        out: &mut Vec<(String, StyleBlock)>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &style.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.graph.resolve_style_mixin(from_file, ext) {
                self.collect_extended_nested_styles(&target_file, mixin, out, visited);
                for nested in &mixin.nested_styles {
                    out.push((target_file.clone(), nested.clone()));
                }
            }
        }
    }

    /// Flatten a style block while remembering direct `var(token)` and `var(prop)` references so CSS
    /// emits `var(--token, fallback)` or `var(--pc-prop, fallback)` custom properties!
    fn flatten_style_for_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        style: &StyleBlock,
    ) -> BTreeMap<String, (Option<String>, Expr)> {
        let mut out = BTreeMap::new();
        let mut visited = BTreeSet::new();
        self.flatten_style_css_inner(from_file, owner_comp, style, &mut out, &mut visited);
        out
    }

    fn flatten_style_css_inner(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        style: &StyleBlock,
        out: &mut BTreeMap<String, (Option<String>, Expr)>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &style.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.graph.resolve_style_mixin(from_file, ext) {
                self.flatten_style_css_inner(&target_file, owner_comp, mixin, out, visited);
            }
        }
        let guard_triggers = style_block_prop_trigger_guard(owner_comp, style);
        for decl in &style.declarations {
            let mut resolved_override: Option<Expr> = None;
            let token_ref_path: Option<RefPath> = match &decl.value {
                Expr::Var(path) | Expr::Reference(path) => Some(path.clone()),
                Expr::Keyword(word) => {
                    let single = RefPath::single(word.as_str());
                    if self.graph.resolve_token(from_file, &single).is_some() {
                        Some(single)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let mut token_owner_for_fallback: Option<String> = None;
            let var_name = if let Some(ref path) = token_ref_path {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let css_var = self.token_css_var(&tok_owner, &canonical_var);
                    token_owner_for_fallback = Some(tok_owner);
                    Some(css_var)
                } else if let Some((prop_name, sub_path)) =
                    match_component_prop_path(owner_comp, &decl.value)
                {
                    let css_var = self.register_dynamic_prop_path(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers.as_deref(),
                    );
                    if let Some((_, pdecl)) = owner_comp
                        .all_props()
                        .into_iter()
                        .find(|(_, p)| p.name == prop_name)
                    {
                        if let Some(ref def) = pdecl.default {
                            let resolved_def = self.graph.resolve_expr(from_file, def);
                            if sub_path.is_empty() {
                                resolved_override = Some(
                                    self.resolve_token_expr_for_css(from_file, &resolved_def, 0),
                                );
                            } else if let Some(sub_val) =
                                paperclip::resolve_expr_member_path(&resolved_def, &sub_path)
                            {
                                let sub_resolved = self.graph.resolve_expr(from_file, &sub_val);
                                resolved_override = Some(
                                    self.resolve_token_expr_for_css(from_file, &sub_resolved, 0),
                                );
                            }
                        }
                    }
                    if resolved_override.is_none() {
                        resolved_override = Some(Expr::Raw(String::new()));
                    }
                    Some(css_var)
                } else {
                    None
                }
            } else {
                None
            };
            let resolved = resolved_override.unwrap_or_else(|| {
                if var_name.is_some() {
                    let fb_owner = token_owner_for_fallback.as_deref().unwrap_or(from_file);
                    let raw_resolved = self.graph.resolve_expr(from_file, &decl.value);
                    self.resolve_token_expr_for_css(fb_owner, &raw_resolved, 0)
                } else {
                    self.resolve_expr_for_css(from_file, owner_comp, &decl.value, guard_triggers.as_deref())
                }
            });
            out.insert(decl.name.clone(), (var_name, resolved));
        }
    }

    /// Recursively resolve expressions for CSS output, turning nested token references
    /// inside maps/lists/functions (e.g. `border: { color: theme.hot2 }`,
    /// `linearGradient(135deg, theme.gap, theme.ink)`) AND bare component prop / member references
    /// (e.g. `padding: { left: calc(4px + depth * 12px) }`, `repeat(layout.columns, 1fr)`) into CSS `var(--..., fallback)`.
    fn resolve_expr_for_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        expr: &Expr,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> Expr {
        match expr {
            Expr::Var(path) | Expr::Reference(path) => {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let resolved_fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, 0);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&resolved_fb)
                    ));
                }
                if let Some((prop_name, sub_path)) = match_component_prop_path(owner_comp, expr) {
                    return self.prop_path_css_var_expr(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers,
                    );
                }
                if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                    return Expr::Raw(format_unresolved_css_var(path));
                }
                self.graph.resolve_expr(from_file, expr)
            }
            Expr::Keyword(word) => {
                let single = RefPath::single(word.as_str());
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, &single)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let resolved_fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, 0);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&resolved_fb)
                    ));
                }
                if let Some((prop_name, sub_path)) = match_component_prop_path(owner_comp, expr) {
                    return self.prop_path_css_var_expr(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers,
                    );
                }
                expr.clone()
            }
            Expr::Map(entries) => Expr::Map(
                entries
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            self.resolve_expr_for_css(from_file, owner_comp, v, guard_triggers),
                        )
                    })
                    .collect(),
            ),
            Expr::List(items) => Expr::List(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::FunctionCall { name, args } => Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| CallArg {
                        name: a.name.clone(),
                        value: self.resolve_expr_for_css(
                            from_file,
                            owner_comp,
                            &a.value,
                            guard_triggers,
                        ),
                    })
                    .collect(),
            },
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::Raw(raw) => {
                let rewritten = self.rewrite_raw_css_vars(
                    from_file,
                    Some(owner_comp),
                    raw,
                    guard_triggers,
                    0,
                );
                if rewritten.contains("calc(")
                    || rewritten.contains("clamp(")
                    || rewritten.contains("min(")
                    || rewritten.contains("max(")
                {
                    Expr::Raw(self.resolve_props_in_raw_css(
                        from_file,
                        owner_comp,
                        &rewritten,
                        guard_triggers,
                    ))
                } else {
                    Expr::Raw(rewritten)
                }
            }
            other => self.graph.resolve_expr(from_file, other),
        }
    }

    /// Resolve token references and embedded raw `var(...)` expressions in file scope
    /// (for `:root` tokens, `token variant` overrides, `@property`, and token fallbacks).
    fn resolve_token_expr_for_css(&mut self, from_file: &str, expr: &Expr, depth: usize) -> Expr {
        if depth > 12 {
            return expr.clone();
        }
        match expr {
            Expr::Var(path) | Expr::Reference(path) => {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&fb)
                    ));
                }
                if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                    return Expr::Raw(format_unresolved_css_var(path));
                }
                expr.clone()
            }
            Expr::Keyword(word) => {
                let single = RefPath::single(word.as_str());
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, &single)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&fb)
                    ));
                }
                expr.clone()
            }
            Expr::Raw(raw) => Expr::Raw(self.rewrite_raw_css_vars(from_file, None, raw, None, depth)),
            Expr::Map(entries) => Expr::Map(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), self.resolve_token_expr_for_css(from_file, v, depth + 1)))
                    .collect(),
            ),
            Expr::List(items) => Expr::List(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            Expr::FunctionCall { name, args } => Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| CallArg {
                        name: a.name.clone(),
                        value: self.resolve_token_expr_for_css(from_file, &a.value, depth + 1),
                    })
                    .collect(),
            },
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Recursively rewrite every `var(...)` call inside a raw CSS expression (e.g. `calc(...)`,
    /// `clamp(...)`, `min(...)`, `max(...)`, custom properties, or shorthand values), resolving
    /// Paperclip token paths (`var(t.spacing04)`) and component props into valid CSS custom
    /// properties (`var(--spacing04, 12px)`) while preserving genuine CSS custom properties
    /// (`var(--titlebarInset)`) without double-prefixing `--`.
    fn rewrite_raw_css_vars(
        &mut self,
        from_file: &str,
        owner_comp: Option<&ComponentDecl>,
        raw: &str,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
        depth: usize,
    ) -> String {
        if depth > 12 || !raw.contains("var(") && !raw.contains("VAR(") && !raw.contains("Var(") {
            return raw.to_string();
        }
        let mut out = String::with_capacity(raw.len() + 32);
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            // Skip CSS comments `/* ... */`
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                let start = i;
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                out.push_str(&raw[start..i]);
                continue;
            }
            // Skip string literals `"..."` and `'...'`
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                out.push_str(&raw[start..i]);
                continue;
            }
            // Match `var(` at word boundary (case-insensitive)
            let prev_is_ident = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'-');
            if !prev_is_ident
                && i + 4 <= bytes.len()
                && raw[i..i + 4].eq_ignore_ascii_case("var(")
            {
                if let Some(close_idx) = find_matching_paren(raw, i + 3) {
                    let inner = &raw[i + 4..close_idx];
                    let (target_raw, explicit_fb) = split_top_level_comma(inner);
                    let target = target_raw.trim();
                    let rewritten_fb = explicit_fb.map(|fb| {
                        self.rewrite_raw_css_vars(
                            from_file,
                            owner_comp,
                            fb.trim(),
                            guard_triggers,
                            depth + 1,
                        )
                    });
                    if target.starts_with("--") {
                        let normalized = normalize_raw_css_custom_prop(target);
                        if let Some(fb) = rewritten_fb {
                            out.push_str(&format!("var({normalized}, {fb})"));
                        } else {
                            out.push_str(&format!("var({normalized})"));
                        }
                        i = close_idx + 1;
                        continue;
                    }
                    if let Some(path) = parse_raw_ref_path(target) {
                        if let Some((tok_owner, canonical_var, _)) =
                            self.graph.resolve_token_canonical(from_file, &path)
                        {
                            let css_var = self.token_css_var(&tok_owner, &canonical_var);
                            let fb = if let Some(explicit) = rewritten_fb {
                                explicit
                            } else {
                                let resolved =
                                    self.graph.resolve_expr(from_file, &Expr::Var(path.clone()));
                                let resolved_css =
                                    self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                                format_css_value(&resolved_css)
                            };
                            if fb.trim().is_empty() {
                                out.push_str(&format!("var(--{css_var})"));
                            } else {
                                out.push_str(&format!("var(--{css_var}, {fb})"));
                            }
                            i = close_idx + 1;
                            continue;
                        }
                        if let Some(comp) = owner_comp {
                            if let Some((prop_name, sub_path)) =
                                match_component_prop_path(comp, &Expr::Var(path.clone()))
                            {
                                if let Some(explicit) = rewritten_fb {
                                    let css_var = self.register_dynamic_prop_path(
                                        from_file,
                                        comp,
                                        &prop_name,
                                        &sub_path,
                                        guard_triggers,
                                    );
                                    out.push_str(&format!("var(--{css_var}, {explicit})"));
                                    i = close_idx + 1;
                                    continue;
                                } else if let Expr::Raw(v) = self.prop_path_css_var_expr(
                                    from_file,
                                    comp,
                                    &prop_name,
                                    &sub_path,
                                    guard_triggers,
                                ) {
                                    out.push_str(&v);
                                    i = close_idx + 1;
                                    continue;
                                }
                            }
                        }
                    }
                    // Unresolved non-`--` var(): keep intact (with any fallback rewritten) so
                    // post-emit `validate_emitted_css_vars` flags it cleanly instead of silently
                    // dropping declarations in browsers.
                    if let Some(fb) = rewritten_fb {
                        out.push_str(&format!("var({target}, {fb})"));
                    } else {
                        out.push_str(&format!("var({target})"));
                    }
                    i = close_idx + 1;
                    continue;
                }
            }
            let ch = raw[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }

    /// Replace bare component prop identifiers (e.g. `depth`) inside raw CSS math
    /// expressions with `var(--pc-<prop>, <default>)` while registering dynamic CSS vars.
    fn resolve_props_in_raw_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        raw: &str,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> String {
        let prop_names: BTreeSet<String> = owner_comp
            .all_props()
            .into_iter()
            .map(|(_, p)| p.name.clone())
            .collect();
        if prop_names.is_empty() {
            return raw.to_string();
        }
        let mut out = String::with_capacity(raw.len() + 16);
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                out.push_str(&raw[start..i]);
                continue;
            }
            let b = bytes[i];
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
                {
                    i += 1;
                }
                let word = &raw[start..i];
                let prev_is_dash_dot_or_digit = start > 0
                    && (matches!(bytes[start - 1], b'-' | b'.')
                        || bytes[start - 1].is_ascii_digit());
                let next_is_paren = i < bytes.len() && bytes[i] == b'(';
                if !prev_is_dash_dot_or_digit && !next_is_paren && prop_names.contains(word) {
                    if let Expr::Raw(v) =
                        self.prop_path_css_var_expr(from_file, owner_comp, word, &[], guard_triggers)
                    {
                        out.push_str(&v);
                        continue;
                    }
                }
                out.push_str(word);
            } else {
                let ch = raw[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }

    fn register_dynamic_prop_path(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        prop_name: &str,
        sub_path: &[String],
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> String {
        let full_key = if sub_path.is_empty() {
            prop_name.to_string()
        } else {
            format!("{prop_name}.{}", sub_path.join("."))
        };
        let css_var = format!("pc-{}", sanitize_css_var(&full_key.replace('.', "-")));
        self.current_dynamic_vars
            .insert(full_key.clone(), format!("--{css_var}"));
        let fmt_kind = css_format_kind_for_prop_path(
            self.graph,
            from_file,
            owner_comp,
            prop_name,
            sub_path,
        );
        if fmt_kind != "raw" {
            self.current_dynamic_var_formats
                .insert(full_key.clone(), fmt_kind.to_string());
        }
        match guard_triggers {
            None => {
                // Any unguarded (base style) usage supersedes guarded usages on the same path.
                self.current_dynamic_var_guards.insert(full_key, None);
            }
            Some(g) => match self.current_dynamic_var_guards.entry(full_key) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(Some(g.to_vec()));
                }
                std::collections::btree_map::Entry::Occupied(mut e) => {
                    if let Some(existing) = e.get_mut() {
                        for combo in g {
                            if !existing.contains(combo) {
                                existing.push(combo.clone());
                            }
                        }
                    }
                }
            },
        }
        css_var
    }

    fn prop_path_css_var_expr(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        prop_name: &str,
        sub_path: &[String],
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> Expr {
        let css_var = self.register_dynamic_prop_path(
            from_file,
            owner_comp,
            prop_name,
            sub_path,
            guard_triggers,
        );
        let fallback = owner_comp
            .all_props()
            .into_iter()
            .find(|(_, p)| p.name == prop_name)
            .and_then(|(_, p)| p.default.as_ref())
            .and_then(|def| {
                let resolved = self.graph.resolve_expr(from_file, def);
                if sub_path.is_empty() {
                    Some(format_css_value(&resolved))
                } else {
                    paperclip::resolve_expr_member_path(&resolved, sub_path)
                        .map(|sub| format_css_value(&self.graph.resolve_expr(from_file, &sub)))
                }
            })
            .unwrap_or_else(|| "0".to_string());
        Expr::Raw(format!("var(--{css_var}, {fallback})"))
    }

    /// Emit CSS custom-property override rules for every `token variant <combo> { ... }` block
    /// across the loaded graph (both manual `[data-pc-variant~="..."]` global modes AND
    /// trigger-backed `@media` / `@container` / `@supports` global variants).
    fn emit_token_variant_rules(&mut self) {
        let blocks = self.graph.collect_all_token_variants();
        for (owner_file, block) in blocks {
            if !self.emit_imported_tokens && owner_file != self.graph.entry {
                continue;
            }
            let mut declarations: Vec<(String, String)> = Vec::new();
            for ov in &block.overrides {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(&owner_file, &ov.target)
                {
                    let val_expr = self.resolve_token_expr_for_css(&owner_file, &ov.value, 0);
                    let val_css = format_css_value(&val_expr);
                    declarations.push((
                        format!("--{}", self.token_css_var(&tok_owner, &canonical_var)),
                        val_css,
                    ));
                }
            }
            if declarations.is_empty() {
                continue;
            }

            // Expand DNF combos across all document variants in `block.variant_combos`
            let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
            for and_group in &block.variant_combos {
                let mut acc = vec![CssTriggerBranch {
                    always_on: true,
                    ..CssTriggerBranch::default()
                }];
                for vpath in and_group {
                    let v_branches = self.expand_doc_variant_for_tokens(&owner_file, vpath);
                    let mut next = Vec::new();
                    for left in &acc {
                        for right in &v_branches {
                            next.push(left.merge(right));
                        }
                    }
                    acc = next;
                }
                all_branches.extend(acc);
            }

            type AtRuleKey = (Option<String>, Option<String>, Option<String>);
            let mut grouped: BTreeMap<AtRuleKey, Vec<String>> = BTreeMap::new();
            for branch in all_branches {
                let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
                let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
                let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));

                let attr_mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
                let selectors: Vec<String> = if attr_mods.is_empty() && branch.ancestors.is_empty() {
                    vec![":root".to_string(), ":host".to_string()]
                } else if !attr_mods.is_empty() {
                    vec![
                        format!(":root{attr_mods}"),
                        format!(":host({attr_mods})"),
                        attr_mods,
                    ]
                } else {
                    branch
                        .ancestors
                        .iter()
                        .map(|a| a.replace('&', ":root"))
                        .collect()
                };
                let entry = grouped.entry((media, container, supports)).or_default();
                for sel in selectors {
                    if !entry.contains(&sel) {
                        entry.push(sel);
                    }
                }
            }

            for ((media, container, supports), selectors) in grouped {
                self.rules.push(CssRule {
                    selector: selectors.join(", "),
                    layer: None,
                    media,
                    container,
                    supports,
                    starting_style: false,
                    position_try: None,
                    declarations: declarations.clone(),
                });
            }
        }
    }

    /// Emit CSS `@property` registrations for explicitly typed scalar design tokens
    /// (`color`, `length`, `angle`, `percent`, `number`) so browsers can smoothly animate them.
    fn emit_typed_token_property_rules(&mut self) {
        let mut seen = BTreeSet::new();
        for (owner_file, doc) in &self.graph.documents {
            if !self.emit_imported_tokens && owner_file != &self.graph.entry {
                continue;
            }
            for (ns, tok) in paperclip::lower::collect_doc_tokens(doc) {
                let Some(ref te) = tok.type_expr else {
                    continue;
                };
                let syntax = match te {
                    TypeExpr::Primitive { primitive } => match primitive {
                        PrimitiveType::Color => "<color>",
                        PrimitiveType::Length => "<length>",
                        PrimitiveType::Angle => "<angle>",
                        PrimitiveType::Percent => "<percentage>",
                        PrimitiveType::Number => "<number>",
                        _ => continue,
                    },
                    _ => continue,
                };
                let canonical = match ns {
                    Some(n) => format!("{n}.{}", tok.name),
                    None => tok.name.clone(),
                };
                let css_var = format!("--{}", self.token_css_var(owner_file, &canonical));
                if !seen.insert(css_var.clone()) {
                    continue;
                }
                let resolved = self.graph.resolve_expr(owner_file, &tok.value);
                let resolved = self.resolve_token_expr_for_css(owner_file, &resolved, 0);
                let initial = format_css_value(&resolved);
                if initial.trim().is_empty() || initial.contains("var(") {
                    continue;
                }
                self.property_rules.push(format!(
                    "@property {css_var} {{\n  syntax: \"{syntax}\";\n  inherits: true;\n  initial-value: {initial};\n}}"
                ));
            }
        }
    }

    /// Lower every top-level `public style` in `entry_doc` into deterministic atomic CSS classes
    /// so app code (`.tsx`) can `import { cardBase, pcStyle }` with guaranteed last-wins merging.
    fn emit_exported_public_styles(
        &mut self,
        entry_file: &str,
        entry_doc: &Document,
    ) -> Vec<ExportedStyle> {
        let mut exported = Vec::new();
        let dummy_comp = ComponentDecl {
            id: String::new(),
            is_public: false,
            name: String::new(),
            implements: None,
            scripts: Vec::new(),
            props: Vec::new(),
            signals: Vec::new(),
            namespaces: Vec::new(),
            variants: Vec::new(),
            transitions: Vec::new(),
            blends: Vec::new(),
            render: None,
            doc: None,
            span: Span::default(),
        };

        for st in &entry_doc.styles {
            if !st.is_public {
                continue;
            }
            let Some(ref name) = st.name else {
                continue;
            };
            let mut entries: BTreeMap<String, String> = BTreeMap::new();
            self.emit_exported_style_block(entry_file, &dummy_comp, st, &mut entries);
            exported.push(ExportedStyle {
                name: name.clone(),
                entries,
            });
        }
        exported
    }

    fn emit_exported_style_block(
        &mut self,
        file: &str,
        dummy_comp: &ComponentDecl,
        style: &StyleBlock,
        entries: &mut BTreeMap<String, String>,
    ) {
        // 1. Base declarations (flattened with transitive `extends`)
        let flat = self.flatten_style_for_css(file, dummy_comp, style);
        let mut raw_decls: Vec<(String, String)> = Vec::new();
        for (k, (raw_var, resolved)) in flat {
            let chain = self.effective_target_chain();
            let resolved = paperclip::resolve_select_expr(&resolved, &chain);
            let resolved = self.resolve_expr_assets(file, &resolved);
            let css_prop = canonical_css_prop(&k);
            // CSS Borders Level 4 `cornerShape: squircle` -> `corner-shape: superellipse(1.3);`
            if css_prop == "corner-shape" {
                let raw = format_css_prop_value(&k, &resolved);
                let lowered = match raw.trim().to_ascii_lowercase().as_str() {
                    "squircle" | "continuous" => "superellipse(1.3)".to_string(),
                    other => other.to_string(),
                };
                raw_decls.push(("corner-shape".to_string(), lowered));
                continue;
            }
            if let Expr::FunctionCall { name, args } = &resolved {
                if name == "prefer" && !args.is_empty() {
                    let vals: Vec<String> = order_prefer_args_for_css(args)
                        .into_iter()
                        .map(|a| format_css_prop_value(&k, &self.resolve_expr_assets(file, &a.value)))
                        .collect();
                    raw_decls.push((css_prop, vals.join("\x1f")));
                    continue;
                }
            }
            if let Some(var_name) = raw_var {
                raw_decls.push((
                    css_prop,
                    format_css_var_with_fallback(&var_name, &format_css_prop_value(&k, &resolved)),
                ));
            } else {
                expand_structured_css_decl(&k, &resolved, &mut raw_decls);
            }
        }
        // Expand 4-side shorthands into canonical longhands so `padding: 16px` + `paddingTop: 4px`
        // merges deterministically in BOTH directions inside `pcStyle(...)`!
        let mut expanded_decls = Vec::new();
        for (prop, val) in raw_decls {
            expand_atomic_shorthand_for_pc_style(&prop, &val, &mut expanded_decls);
        }

        let style_pseudo = style.pseudo.as_deref().map(str::trim).unwrap_or("");
        let global_target = match style.global_target.as_deref() {
            Some(raw) => match paperclip::validate_global_style_target(raw) {
                Ok(safe) => Some(safe),
                Err(_) => return,
            },
            None => None,
        };

        if style.variant_combos.is_empty() {
            for (prop, val) in expanded_decls {
                let decls = split_fallback_decls(&prop, &val);
                let cond_key = match (style_pseudo, global_target) {
                    ("", None) => String::new(),
                    (p, None) => format!("{p}|"),
                    (p, Some(gt)) => format!("{p}|global({gt})|"),
                };
                let slot_key = format!("{cond_key}{prop}");
                let hash = fnv1a_hash8(&format!("base|{slot_key}|{val}"));
                let cls = format!("pc-s-{hash}");
                if self.emitted_atomic_classes.insert(cls.clone()) {
                    let (selector, layer) = match global_target {
                        Some(gt) => (
                            format_global_selector(&format!(".{cls}.{cls}{style_pseudo}"), gt),
                            Some("pc.inner".to_string()),
                        ),
                        None => (format!(".{cls}.{cls}{style_pseudo}"), None),
                    };
                    self.rules.push(CssRule {
                        selector,
                        layer,
                        media: None,
                        container: None,
                        supports: None,
                        starting_style: false,
                        position_try: None,
                        declarations: decls,
                    });
                }
                entries.insert(slot_key, cls);
            }
        } else {
            let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
            for and_group in &style.variant_combos {
                let mut acc = vec![CssTriggerBranch {
                    always_on: true,
                    ..CssTriggerBranch::default()
                }];
                for vname in and_group {
                    let v_branches = self.expand_variant_to_css_branches(file, dummy_comp, vname);
                    let mut next = Vec::new();
                    for left in &acc {
                        for right in &v_branches {
                            next.push(left.merge(right));
                        }
                    }
                    acc = next;
                }
                all_branches.extend(acc);
            }
            for (prop, val) in expanded_decls {
                let decls = split_fallback_decls(&prop, &val);
                let combo_label = style
                    .variant_combos
                    .iter()
                    .map(|g| g.join("+"))
                    .collect::<Vec<_>>()
                    .join(",");
                let cond_key = match (style_pseudo, global_target) {
                    ("", None) => format!("v({combo_label})|"),
                    (p, None) => format!("v({combo_label}){p}|"),
                    (p, Some(gt)) => format!("v({combo_label}){p}|global({gt})|"),
                };
                let slot_key = format!("{cond_key}{prop}");
                let hash = fnv1a_hash8(&format!("var|{slot_key}|{val}"));
                let cls = format!("pc-s-{hash}");
                if self.emitted_atomic_classes.insert(cls.clone()) {
                    for branch in &all_branches {
                        let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
                        let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
                        let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));
                        let mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
                        let elem_pseudos = format!("{}{}", branch.pseudo_elements.join(""), style_pseudo);
                        let base_sel = format!(".{cls}.{cls}{mods}{elem_pseudos}");
                        let full_sel = if branch.ancestors.is_empty() {
                            base_sel
                        } else {
                            let mut sel = base_sel;
                            for anc in &branch.ancestors {
                                if anc.contains('&') {
                                    sel = anc.replace('&', &sel);
                                } else {
                                    sel = format!("{anc} {sel}");
                                }
                            }
                            sel
                        };
                        let (selector, layer) = match global_target {
                            Some(gt) => (
                                format_global_selector(&full_sel, gt),
                                Some("pc.inner".to_string()),
                            ),
                            None => (full_sel, None),
                        };
                        self.rules.push(CssRule {
                            selector,
                            layer,
                            media,
                            container,
                            supports,
                            starting_style: branch.starting_style,
                            position_try: branch.position_try.clone(),
                            declarations: decls.clone(),
                        });
                    }
                }
                entries.insert(slot_key, cls);
            }
        }

        // 2. Transitive nested styles from `extends` + own `nested_styles`
        let mut inherited_nested = Vec::new();
        let mut visited = BTreeSet::new();
        self.collect_extended_nested_styles(file, style, &mut inherited_nested, &mut visited);
        for (src_file, nested) in inherited_nested {
            self.emit_exported_style_block(&src_file, dummy_comp, &nested, entries);
        }
        for nested in &style.nested_styles {
            self.emit_exported_style_block(file, dummy_comp, nested, entries);
        }
    }

    fn expand_doc_variant_for_tokens(&self, file: &str, vpath: &RefPath) -> Vec<CssTriggerBranch> {
        let resolved = self.graph.resolve_doc_variant_canonical(file, vpath);
        let canonical_name = resolved
            .as_ref()
            .map(|(_, cid, _)| cid.as_str())
            .unwrap_or_else(|| vpath.segments.last().map(String::as_str).unwrap_or("mode"));
        let attr = format!("[data-pc-variant~=\"{}\"]", sanitize_ident(canonical_name));
        let mut out = vec![CssTriggerBranch {
            pseudos: vec![attr],
            always_on: false,
            ..CssTriggerBranch::default()
        }];
        if let Some((owner_file, _, dv)) = resolved {
            let mut visited = BTreeSet::new();
            for combo in &dv.triggers {
                out.extend(self.expand_trigger_combo(&owner_file, combo, &mut visited));
            }
        }
        out
    }

    /// Expand one variant name into all its CSS DNF activation branches:
    /// - For component-local variants: `.v-<name>` + its local `trigger { ... }` branches.
    /// - For document-level / imported global variants (e.g. `theme.light`, `web.mobile`):
    ///   `:host([data-pc-variant~="<canonical_id>"]) &` + `[data-pc-variant~="<canonical_id>"] &` + any triggers!
    fn expand_variant_to_css_branches(
        &self,
        file: &str,
        owner_comp: &ComponentDecl,
        vname: &str,
    ) -> Vec<CssTriggerBranch> {
        let is_local = owner_comp.variants.iter().any(|vdecl| match &vdecl.kind {
            VariantKind::Boolean { name, .. } => name == vname,
            VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == vname),
        });

        if !is_local {
            // Built-in lifecycle `enter` pose: when paired with `transition enter -> <to>`,
            // emit `@starting-style` on `<to>`'s trigger branches PLUS `.v-enter` for Studio preview!
            if vname == "enter" {
                let mut out = vec![CssTriggerBranch {
                    classes: vec![".v-enter".to_string()],
                    always_on: false,
                    ..CssTriggerBranch::default()
                }];
                let enter_targets: Vec<String> = owner_comp
                    .transitions
                    .iter()
                    .filter(|tr| tr.from == "enter")
                    .map(|tr| tr.to.clone())
                    .collect();
                if enter_targets.is_empty() {
                    out.push(CssTriggerBranch {
                        starting_style: true,
                        always_on: false,
                        ..CssTriggerBranch::default()
                    });
                } else {
                    for target_state in enter_targets {
                        for mut b in self.expand_variant_to_css_branches(file, owner_comp, &target_state) {
                            b.starting_style = true;
                            out.push(b);
                        }
                    }
                }
                return out;
            }
            let vpath = RefPath {
                segments: vname.split('.').map(str::to_string).collect(),
            };
            if let Some((owner_file, canonical_id, dv)) =
                self.graph.resolve_doc_variant_canonical(file, &vpath)
            {
                let clean = sanitize_ident(&canonical_id);
                let mut out = vec![
                    CssTriggerBranch {
                        ancestors: vec![format!(":host([data-pc-variant~=\"{clean}\"]) &")],
                        always_on: false,
                        ..CssTriggerBranch::default()
                    },
                    CssTriggerBranch {
                        ancestors: vec![format!("[data-pc-variant~=\"{clean}\"] &")],
                        always_on: false,
                        ..CssTriggerBranch::default()
                    },
                ];
                let mut visited = BTreeSet::new();
                for combo in &dv.triggers {
                    out.extend(self.expand_trigger_combo(&owner_file, combo, &mut visited));
                }
                return out;
            }
            // Named `public trigger` or built-in portable trigger (e.g. `style variant hover` inside `public style`)
            if self.graph.resolve_trigger(file, &vpath).is_some()
                || paperclip::is_portable_trigger_name(vname)
            {
                let mut visited = BTreeSet::new();
                let branches = self.expand_trigger_atom(
                    file,
                    &TriggerAtom::Reference(vpath),
                    &mut visited,
                );
                if !branches.is_empty() {
                    return branches;
                }
            }
        }

        let mut trigger_branches = Vec::new();
        for vdecl in &owner_comp.variants {
            let triggers = match &vdecl.kind {
                VariantKind::Boolean { name, triggers } if name == vname => triggers,
                VariantKind::Exclusive {
                    states, triggers, ..
                } if states.contains(&vname.to_string()) => triggers,
                _ => continue,
            };
            let mut visited = BTreeSet::new();
            for combo in triggers {
                let branches = self.expand_trigger_combo(file, combo, &mut visited);
                trigger_branches.extend(branches);
            }
        }
        let pure_pseudo_element = !trigger_branches.is_empty()
            && trigger_branches.iter().all(|b| {
                !b.pseudo_elements.is_empty()
                    && b.classes.is_empty()
                    && b.pseudos.is_empty()
                    && b.ancestors.is_empty()
            });
        let mut out = Vec::new();
        if !pure_pseudo_element {
            out.push(CssTriggerBranch {
                classes: vec![format!(".v-{}", sanitize_ident(vname))],
                always_on: false,
                ..CssTriggerBranch::default()
            });
        }
        out.extend(trigger_branches);
        out
    }

    fn expand_trigger_combo(
        &self,
        file: &str,
        combo: &[TriggerAtom],
        visited: &mut BTreeSet<String>,
    ) -> Vec<CssTriggerBranch> {
        const MAX_TRIGGER_BRANCHES: usize = 256;
        let mut acc = vec![CssTriggerBranch {
            always_on: true,
            ..CssTriggerBranch::default()
        }];
        for atom in combo {
            let atom_branches = self.expand_trigger_atom(file, atom, visited);
            if atom_branches.is_empty() {
                return Vec::new();
            }
            let mut next = Vec::with_capacity(
                acc.len()
                    .saturating_mul(atom_branches.len())
                    .min(MAX_TRIGGER_BRANCHES),
            );
            'outer: for left in &acc {
                for right in &atom_branches {
                    if next.len() >= MAX_TRIGGER_BRANCHES {
                        break 'outer;
                    }
                    next.push(left.merge(right));
                }
            }
            acc = next;
        }
        acc
    }

    fn expand_trigger_atom(
        &self,
        file: &str,
        atom: &TriggerAtom,
        visited: &mut BTreeSet<String>,
    ) -> Vec<CssTriggerBranch> {
        if let Some(uq) = paperclip::parse_universal_query_atom(atom) {
            return vec![universal_query_to_css_branch(&uq)];
        }
        match atom {
            TriggerAtom::Bool(true) => vec![CssTriggerBranch {
                always_on: true,
                ..CssTriggerBranch::default()
            }],
            TriggerAtom::Bool(false) => Vec::new(),
            TriggerAtom::Str(s) => {
                let trimmed = s.trim();
                let mut b = CssTriggerBranch::default();
                if let Some(mq) = trimmed.strip_prefix("@media") {
                    b.media.push(mq.trim().to_string());
                } else if let Some(cq) = trimmed.strip_prefix("@container") {
                    b.container.push(cq.trim().to_string());
                } else if let Some(sq) = trimmed.strip_prefix("@supports") {
                    b.supports.push(sq.trim().to_string());
                } else if trimmed == "@starting-style" {
                    b.starting_style = true;
                } else if let Some(pt) = trimmed.strip_prefix("@position-try") {
                    let pt_name = pt.trim();
                    if !pt_name.is_empty() {
                        b.position_try = Some(pt_name.to_string());
                    }
                } else if trimmed.contains('&') {
                    b.ancestors.push(trimmed.to_string());
                } else if trimmed.starts_with("::") {
                    b.pseudo_elements.push(trimmed.to_string());
                } else if trimmed.starts_with(':') || trimmed.starts_with('[') {
                    b.pseudos.push(trimmed.to_string());
                } else if trimmed.starts_with('.') {
                    b.classes.push(trimmed.to_string());
                } else {
                    return Vec::new();
                }
                vec![b]
            }
            TriggerAtom::Reference(path) => {
                let key = format!("{file}::{}", path.display());
                if !visited.insert(key.clone()) {
                    return Vec::new();
                }
                let mut out = Vec::new();
                if let Some((target_file, trig)) = self.graph.resolve_trigger(file, path) {
                    for combo in &trig.combos {
                        out.extend(self.expand_trigger_combo(&target_file, combo, visited));
                    }
                } else if path.segments.len() == 1 {
                    // Portable semantic triggers -> pure zero-JS CSS rules
                    let mut b = CssTriggerBranch::default();
                    match path.segments[0].as_str() {
                        "hover" => {
                            b.pseudos.push(":hover".to_string());
                            out.push(b);
                        }
                        "press" | "active" => {
                            b.pseudos.push(":active".to_string());
                            out.push(b);
                        }
                        "focus" => {
                            b.pseudos.push(":focus-visible".to_string());
                            out.push(b);
                        }
                        "focusWithin" => {
                            let mut b1 = CssTriggerBranch::default();
                            b1.pseudos.push(":focus-within".to_string());
                            out.push(b1);
                            let mut b2 = CssTriggerBranch::default();
                            b2.pseudos.push(":has(:focus-visible)".to_string());
                            out.push(b2);
                        }
                        "open" => {
                            for p in [":open", ":popover-open", "[open]"] {
                                let mut ob = CssTriggerBranch::default();
                                ob.pseudos.push(p.to_string());
                                out.push(ob);
                            }
                        }
                        "disabled" => {
                            for p in [":disabled", "[aria-disabled=\"true\"]"] {
                                let mut db = CssTriggerBranch::default();
                                db.pseudos.push(p.to_string());
                                out.push(db);
                            }
                        }
                        "checked" => {
                            for p in [":checked", "[aria-checked=\"true\"]"] {
                                let mut cb = CssTriggerBranch::default();
                                cb.pseudos.push(p.to_string());
                                out.push(cb);
                            }
                        }
                        "dark" => {
                            b.media.push("(prefers-color-scheme: dark)".to_string());
                            out.push(b);
                        }
                        "light" => {
                            b.media.push("(prefers-color-scheme: light)".to_string());
                            out.push(b);
                        }
                        "highContrast" => {
                            b.media.push("(prefers-contrast: more)".to_string());
                            out.push(b);
                        }
                        "reducedMotion" | "reduced_motion" => {
                            b.media.push("(prefers-reduced-motion: reduce)".to_string());
                            out.push(b);
                        }
                        "reducedTransparency" => {
                            b.media.push("(prefers-reduced-transparency: reduce)".to_string());
                            out.push(b);
                        }
                        "rtl" => {
                            b.pseudos.push(":dir(rtl)".to_string());
                            out.push(b);
                        }
                        "compact" => {
                            b.media.push("(width < 640px)".to_string());
                            out.push(b);
                        }
                        "expanded" => {
                            b.media.push("(width >= 1024px)".to_string());
                            out.push(b);
                        }
                        _ => {}
                    }
                }
                visited.remove(&key);
                out
            }
            TriggerAtom::Call { .. } | TriggerAtom::Compare { .. } => Vec::new(),
        }
    }

    fn collect_owned_elements_recursive<'b>(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &'b ElementNode,
        out: &mut Vec<(&'b ElementNode, String)>,
    ) {
        let el_class = scoped_class(&comp.name, &el.tag, &el.id);
        out.push((el, el_class));
        for child in &el.children {
            match child {
                ChildNode::Element(child_el) => {
                    // Only descend into host DOM elements owned by this component (not nested component invocations).
                    let is_component_call = self
                        .graph
                        .resolve_component(file, child_el.namespace.as_deref(), &child_el.tag)
                        .is_some();
                    if !is_component_call {
                        self.collect_owned_elements_recursive(file, comp, child_el, out);
                    }
                }
                ChildNode::Slot { children, .. } => {
                    for fb in children {
                        if let ChildNode::Element(fb_el) = fb {
                            let is_component_call = self
                                .graph
                                .resolve_component(file, fb_el.namespace.as_deref(), &fb_el.tag)
                                .is_some();
                            if !is_component_call {
                                self.collect_owned_elements_recursive(file, comp, fb_el, out);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn collect_stop_css_decls(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        state: &str,
    ) -> BTreeMap<String, String> {
        let mut decls = BTreeMap::new();
        for s in &el.styles {
            let matches_stop = if state == "*" || state == "base" {
                s.variant_combos.is_empty()
            } else {
                s.variant_combos
                    .iter()
                    .any(|c| c.len() == 1 && c[0] == state)
            };
            if !matches_stop {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            let mut expanded: Vec<(String, String)> = Vec::new();
            for (k, (raw_var, resolved)) in flat {
                let resolved = self.resolve_expr_assets(file, &resolved);
                if let Some(var_name) = raw_var {
                    let css_prop = canonical_css_prop(&k);
                    expanded.push((
                        css_prop,
                        format_css_var_with_fallback(
                            &var_name,
                            &format_css_prop_value(&k, &resolved),
                        ),
                    ));
                } else {
                    expand_structured_css_decl(&k, &resolved, &mut expanded);
                }
            }
            for (css_k, css_v) in expanded {
                decls.insert(css_k, css_v);
            }
        }
        decls
    }

    fn extract_element_animation_delay(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
    ) -> Option<f64> {
        let mut delay = None;
        for s in &el.styles {
            if !s.variant_combos.is_empty() {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            for (k, (_raw_var, resolved)) in flat {
                let prop = canonical_css_prop(&k);
                if prop == "animation-delay" || prop == "delay" {
                    if let Some(secs) = expr_to_seconds(&resolved) {
                        delay = Some(secs.max(0.0));
                    }
                }
            }
        }
        delay
    }

    fn expand_variant_target_selectors(
        &self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
        el_class: &str,
        variant_name: &str,
    ) -> Vec<String> {
        let branches = self.expand_variant_to_css_branches(file, comp, variant_name);
        if branches.is_empty() {
            let s = if el_class == root_class {
                format!(".{root_class}.v-{}", sanitize_ident(variant_name))
            } else {
                format!(".{root_class}.v-{} .{el_class}", sanitize_ident(variant_name))
            };
            vec![s]
        } else {
            branches
                .into_iter()
                .map(|b| {
                    let mods = format!("{}{}", b.classes.join(""), b.pseudos.join(""));
                    if el_class == root_class {
                        format!(".{root_class}{mods}")
                    } else {
                        format!(".{root_class}{mods} .{el_class}")
                    }
                })
                .collect()
        }
    }

    fn push_or_merge_animation_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        media: Option<String>,
        animation_val: String,
        animation_timeline: Option<String>,
    ) {
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
                && r.declarations.iter().any(|(k, _)| k == "animation")
        }) {
            if let Some((_, cur)) = existing.declarations.iter_mut().find(|(k, _)| k == "animation")
            {
                cur.push_str(", ");
                cur.push_str(&animation_val);
            }
            if let Some(tl) = animation_timeline {
                if let Some((_, cur_tl)) = existing
                    .declarations
                    .iter_mut()
                    .find(|(k, _)| k == "animation-timeline")
                {
                    cur_tl.push_str(", ");
                    cur_tl.push_str(&tl);
                } else {
                    existing
                        .declarations
                        .push(("animation-timeline".to_string(), tl));
                }
            }
            return;
        }
        let mut decls = vec![("animation".to_string(), animation_val)];
        if let Some(tl) = animation_timeline {
            decls.push(("animation-timeline".to_string(), tl));
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: decls,
        });
    }

    fn push_reduced_motion_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        prop: &str,
        value: &str,
    ) {
        let media = Some("(prefers-reduced-motion: reduce)".to_string());
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
        }) {
            if !existing.declarations.iter().any(|(k, _)| k == prop) {
                existing
                    .declarations
                    .push((prop.to_string(), value.to_string()));
            }
            return;
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: vec![(prop.to_string(), value.to_string())],
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_element_keyframes(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        el_idx: usize,
        kf_prefix: &str,
        track_idx: usize,
        stops: &[(f64, String, Option<String>)],
        duration_secs: f64,
        allow_empty_legacy_root: bool,
    ) -> Option<(String, Vec<CompiledHtmlTimelineKeyframe>)> {
        // 1. Collect all non-base stop declarations first so `*` base stops emit ONLY animated properties!
        let mut non_base_decls: Vec<Option<BTreeMap<String, String>>> =
            Vec::with_capacity(stops.len());
        let mut animated_props = BTreeSet::new();
        for (_, st, _) in stops {
            if st == "*" || st == "base" {
                non_base_decls.push(None);
            } else {
                let d = self.collect_stop_css_decls(file, comp, el, st);
                for k in d.keys() {
                    animated_props.insert(k.clone());
                }
                non_base_decls.push(Some(d));
            }
        }
        let has_any_stop = !animated_props.is_empty();
        if !has_any_stop && !allow_empty_legacy_root {
            return None;
        }

        let base_filtered = if has_any_stop {
            let raw_base = self.collect_stop_css_decls(file, comp, el, "*");
            raw_base
                .into_iter()
                .filter(|(k, _)| css_prop_family_matches(k, &animated_props))
                .collect::<BTreeMap<_, _>>()
        } else {
            self.collect_stop_css_decls(file, comp, el, "*")
        };

        let kf_name = if el_idx == 0 {
            format!("{kf_prefix}_{}_{track_idx}", sanitize_ident(&comp.name))
        } else {
            format!(
                "{kf_prefix}_{}_{}_{el_idx}_{track_idx}",
                sanitize_ident(&comp.name),
                sanitize_ident(el.name.as_deref().unwrap_or(&el.tag))
            )
        };

        let mut kf = format!("@keyframes {kf_name} {{\n");
        let mut timeline_keyframes = Vec::new();
        for (s_idx, (pct, st, _inline_in)) in stops.iter().enumerate() {
            let decls = match non_base_decls[s_idx].as_ref() {
                Some(d) => d.clone(),
                None => base_filtered.clone(),
            };
            if decls.is_empty() && !allow_empty_legacy_root {
                continue;
            }
            // Inline `with <curve>` on stop `s_idx + 1` governs arrival at `s_idx + 1` (segment `s_idx -> s_idx + 1`),
            // falling back to a matching `transition st -> next_st` block.
            let seg_timing = stops.get(s_idx + 1).and_then(|(_, next_st, next_inline)| {
                next_inline
                    .clone()
                    .or_else(|| self.resolve_segment_timing_fn(file, comp, st, next_st))
            });
            kf.push_str(&format!("  {}% {{\n", format_number(*pct)));
            let prop_names: Vec<String> = decls.keys().cloned().collect();
            for (k, v) in decls {
                kf.push_str(&format!("    {k}: {v};\n"));
            }
            if let Some(ref tf) = seg_timing {
                kf.push_str(&format!("    animation-timing-function: {tf};\n"));
            }
            kf.push_str("  }\n");
            if !prop_names.is_empty() {
                timeline_keyframes.push(CompiledHtmlTimelineKeyframe {
                    id: format!(
                        "kf-{kf_prefix}-{track_idx}-{}-{s_idx}",
                        sanitize_ident(&el.id)
                    ),
                    node_id: el.id.clone(),
                    time_seconds: (pct / 100.0) * duration_secs,
                    properties: prop_names,
                    easing: seg_timing,
                });
            }
        }
        kf.push('}');
        self.keyframes.push(kf);
        Some((kf_name, timeline_keyframes))
    }

    fn collect_resolved_transition_props(
        &self,
        file: &str,
        tr: &TransitionDecl,
    ) -> Vec<(String, Expr)> {
        let mut out = Vec::new();
        if let Some(ref ext) = tr.extends {
            if let Some((preset_file, preset)) = self.graph.resolve_transition(file, ext) {
                for p in &preset.props {
                    out.push((
                        p.name.clone(),
                        self.graph.resolve_expr(&preset_file, &p.value),
                    ));
                }
            }
        }
        for p in &tr.props {
            out.push((p.name.clone(), self.graph.resolve_expr(file, &p.value)));
        }
        out
    }

    fn resolve_segment_timing_fn(
        &self,
        file: &str,
        comp: &ComponentDecl,
        from_state: &str,
        to_state: &str,
    ) -> Option<String> {
        for tr in &comp.transitions {
            let matches = (tr.from == from_state && tr.to == to_state)
                || (tr.bidirectional && tr.from == to_state && tr.to == from_state);
            if !matches {
                continue;
            }
            let mut found = None;
            for (name, resolved) in self.collect_resolved_transition_props(file, tr) {
                if name == "motion" || name == "easing" {
                    found = Some(motion_expr_to_css_timing_fn(&resolved));
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn emit_component_transitions(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
    ) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (t_idx, tr) in comp.transitions.iter().enumerate() {
            let mut css_transition = None;
            let mut duration_secs = 0.6_f64;
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut has_duration = false;
            for (name, val) in self.collect_resolved_transition_props(file, tr) {
                match name.as_str() {
                    "motion" => {
                        css_transition = Some(motion_expr_to_css_transition(&val));
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                            has_duration = true;
                        }
                    }
                    "easing" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    _ => {}
                }
            }
            if css_transition.is_none() && (has_duration || tr.from == "enter") {
                css_transition = Some(format!(
                    "all {}s {easing}",
                    format_number(duration_secs)
                ));
            }

            // Directional multi-stage transition waypoints (`transition * -> done { duration: 1.4s; 25% -> ignite with spring(...); 70% -> blastoff }`)
            if !tr.stops.is_empty() && tr.to != "*" {
                let mut full_stops: Vec<(f64, String, Option<String>)> = Vec::new();
                full_stops.push((0.0, tr.from.clone(), None));
                for stop in &tr.stops {
                    let inline_tf = stop.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    full_stops.push((blend_stop_percent(&stop.at), stop.state.clone(), inline_tf));
                }
                if full_stops
                    .last()
                    .is_none_or(|(p, _, _)| (*p - 100.0).abs() > 0.01)
                {
                    full_stops.push((100.0, tr.to.clone(), None));
                }
                full_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

                let mut keyframe_names = Vec::new();
                let mut timeline_keyframes = Vec::new();
                let mut animated_child_ordinal = 0_usize;
                for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                    let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                        file,
                        comp,
                        el,
                        el_idx,
                        "pc_tr",
                        t_idx,
                        &full_stops,
                        duration_secs,
                        false,
                    ) else {
                        continue;
                    };
                    let explicit_delay = self
                        .extract_element_animation_delay(file, comp, el)
                        .unwrap_or(0.0);
                    let total_delay =
                        explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                    animated_child_ordinal += 1;
                    keyframe_names.push(kf_name.clone());
                    timeline_keyframes.extend(el_kfs);

                    let selector = self
                        .expand_variant_target_selectors(file, comp, root_class, el_class, &tr.to)
                        .join(", ");
                    let layer = self.base_rule_layer();
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        "1",
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    self.push_reduced_motion_rule(selector, layer, "animation-duration", "0.01ms");
                }
                if !keyframe_names.is_empty() {
                    self.timelines.push(CompiledHtmlTimeline {
                        id: format!("tr-{}-{}", sanitize_ident(&comp.name), t_idx),
                        name: Some(tr.to.clone()),
                        component_name: comp.name.clone(),
                        root_class: root_class.to_string(),
                        driver: "transition".to_string(),
                        duration_seconds: duration_secs,
                        loop_mode: "once".to_string(),
                        easing,
                        when_variant: Some(tr.to.clone()),
                        keyframe_names,
                        stops: build_timeline_stops(&format!("tr-{t_idx}"), &full_stops, duration_secs),
                        keyframes: timeline_keyframes,
                    });
                }
                continue;
            }

            if let Some(t_val) = css_transition {
                let layer = self.base_rule_layer();
                let mut decls = vec![("transition".to_string(), t_val)];
                if tr.from == "enter" {
                    decls.push(("transition-behavior".to_string(), "allow-discrete".to_string()));
                }
                let selector = format!(".{root_class}");
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: layer.clone(),
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: decls,
                });
                self.push_reduced_motion_rule(selector, layer, "transition-duration", "0.01ms");
            }
        }
    }

    fn emit_component_blends(&mut self, file: &str, comp: &ComponentDecl, root_class: &str) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (idx, blend) in comp.blends.iter().enumerate() {
            if blend.stops.is_empty() {
                continue;
            }
            let mut duration_secs = 2.0_f64;
            let mut loop_mode = "loop".to_string();
            let mut css_iter = "infinite".to_string();
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut when_variant: Option<String> = None;

            for prop in &blend.props {
                let val = self.graph.resolve_expr(file, &prop.value);
                match prop.name.as_str() {
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                        }
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    "loop" => match &val {
                        Expr::Bool(false) => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Bool(true) => {
                            loop_mode = "loop".to_string();
                            css_iter = "infinite".to_string();
                        }
                        Expr::Number(n) if *n <= 1.0 => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Number(n) => {
                            loop_mode = "loop".to_string();
                            css_iter = format_number(*n);
                        }
                        other => {
                            let s = other.as_str_like().unwrap_or("infinite").to_lowercase();
                            match s.as_str() {
                                "once" | "none" | "1" => {
                                    loop_mode = "once".to_string();
                                    css_iter = "1".to_string();
                                }
                                "pingpong" | "alternate" | "bounce" => {
                                    loop_mode = "pingpong".to_string();
                                    css_iter = "infinite alternate".to_string();
                                }
                                _ => {
                                    loop_mode = "loop".to_string();
                                    css_iter = "infinite".to_string();
                                }
                            }
                        }
                    },
                    "easing" | "motion" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "when" => {
                        if let Some(v) = val.as_str_like() {
                            when_variant = Some(v.to_string());
                        }
                    }
                    _ => {}
                }
            }

            let is_scroll_or_view =
                blend.driver.contains("scroll") || blend.driver.contains("view");
            let matched_prop = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| p.name == blend.driver);
            let is_prop_driver = !is_scroll_or_view && blend.driver != "time" && matched_prop.is_some();
            let is_time = blend.driver == "time" || (!is_scroll_or_view && !is_prop_driver);

            let prop_css_var = if let Some(prop_decl) = matched_prop {
                if is_prop_driver {
                    let var_name = format!("--pc-{}", sanitize_css_var(&blend.driver));
                    self.current_dynamic_vars
                        .insert(blend.driver.clone(), var_name.clone());
                    let default_num = prop_decl
                        .default
                        .as_ref()
                        .map(|e| self.graph.resolve_expr(file, e))
                        .and_then(|e| e.as_f64())
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0);
                    Some((var_name, default_num))
                } else {
                    None
                }
            } else {
                None
            };

            let mut parsed_stops: Vec<(f64, String, Option<String>)> = blend
                .stops
                .iter()
                .map(|s| {
                    let inline_tf = s.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    (blend_stop_percent(&s.at), s.state.clone(), inline_tf)
                })
                .collect();
            parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut keyframe_names = Vec::new();
            let mut timeline_keyframes = Vec::new();
            let mut animated_child_ordinal = 0_usize;

            for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                    file,
                    comp,
                    el,
                    el_idx,
                    "pc_blend",
                    idx,
                    &parsed_stops,
                    duration_secs,
                    el_idx == 0 && is_scroll_or_view,
                ) else {
                    continue;
                };
                let explicit_delay = self
                    .extract_element_animation_delay(file, comp, el)
                    .unwrap_or(0.0);
                let total_delay =
                    explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                animated_child_ordinal += 1;
                keyframe_names.push(kf_name.clone());
                timeline_keyframes.extend(el_kfs);

                let layer = self.base_rule_layer();
                let selector = if let Some(ref wv) = when_variant {
                    self.expand_variant_target_selectors(file, comp, root_class, el_class, wv)
                        .join(", ")
                } else {
                    format!(".{el_class}")
                };

                if is_scroll_or_view {
                    let timeline = if blend.driver.contains("scroll") {
                        "scroll()"
                    } else {
                        "view()"
                    };
                    self.push_or_merge_animation_rule(
                        selector,
                        layer,
                        None,
                        format!("{kf_name} linear both"),
                        Some(timeline.to_string()),
                    );
                } else if let Some((ref var_name, default_num)) = prop_css_var {
                    // Classic zero-JS continuous prop scrub: paused 1s linear animation scrubbed via negative delay!
                    let anim_val = format!(
                        "{kf_name} 1s linear calc(clamp(0, var({var_name}, {}), 0.9999) * -1s) 1 both paused",
                        format_number(default_num)
                    );
                    self.push_or_merge_animation_rule(selector, layer, None, anim_val, None);
                } else if is_time {
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        &css_iter,
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    if loop_mode != "once" {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-play-state",
                            "paused",
                        );
                    } else {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-duration",
                            "0.01ms",
                        );
                    }
                }
            }

            if !keyframe_names.is_empty() {
                self.timelines.push(CompiledHtmlTimeline {
                    id: format!("blend-{}-{idx}", sanitize_ident(&comp.name)),
                    name: blend.name.clone(),
                    component_name: comp.name.clone(),
                    root_class: root_class.to_string(),
                    driver: blend.driver.clone(),
                    duration_seconds: if is_prop_driver { 1.0 } else { duration_secs },
                    loop_mode,
                    easing,
                    when_variant,
                    keyframe_names,
                    stops: build_timeline_stops(
                        &format!("stop-{idx}"),
                        &parsed_stops,
                        if is_prop_driver { 1.0 } else { duration_secs },
                    ),
                    keyframes: timeline_keyframes,
                });
            }
        }
    }
}

fn css_prop_family_matches(base_prop: &str, animated_props: &BTreeSet<String>) -> bool {
    if animated_props.contains(base_prop) {
        return true;
    }
    animated_props.iter().any(|ap| {
        (ap.starts_with(base_prop) && ap.as_bytes().get(base_prop.len()) == Some(&b'-'))
            || (base_prop.starts_with(ap.as_str())
                && base_prop.as_bytes().get(ap.len()) == Some(&b'-'))
    })
}

fn format_css_animation_shorthand(
    kf_name: &str,
    duration_secs: f64,
    easing: &str,
    delay_secs: f64,
    iter: &str,
) -> String {
    if delay_secs > 1e-6 {
        format!(
            "{kf_name} {}s {easing} {}s {iter} both",
            format_number(duration_secs),
            format_number(delay_secs)
        )
    } else {
        format!("{kf_name} {}s {easing} {iter} both", format_number(duration_secs))
    }
}

fn build_timeline_stops(
    prefix: &str,
    stops: &[(f64, String, Option<String>)],
    duration_secs: f64,
) -> Vec<CompiledHtmlTimelineStop> {
    stops
        .iter()
        .enumerate()
        .map(|(i, (pct, st, _))| {
            let label = if st == "*" {
                "base".to_string()
            } else {
                st.clone()
            };
            CompiledHtmlTimelineStop {
                id: format!("{prefix}-{i}-{}", sanitize_ident(&label)),
                label,
                percent: *pct,
                time_seconds: (pct / 100.0) * duration_secs,
                state: st.clone(),
            }
        })
        .collect()
}

fn blend_stop_percent(expr: &Expr) -> f64 {
    match expr {
        Expr::Number(n) => (*n * 100.0).clamp(0.0, 100.0),
        Expr::Measurement { value, unit } if unit == "%" => value.clamp(0.0, 100.0),
        _ => 0.0,
    }
}

fn motion_expr_to_css_timing_fn(expr: &Expr) -> String {
    match expr {
        Expr::FunctionCall { name, args } if name == "spring" => {
            let mut duration = 0.45_f64;
            let mut bounce = 0.0_f64;
            for arg in args {
                match arg.name.as_deref() {
                    Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
                    Some("bounce") => bounce = arg.value.as_f64().unwrap_or(bounce),
                    None => {
                        if duration == 0.45 {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                    }
                    _ => {}
                }
            }
            sample_spring_css_linear(duration, bounce, 20)
        }
        Expr::FunctionCall { name, args } if name == "curve" => {
            for arg in args {
                if arg.name.as_deref() == Some("curve") || arg.name.is_none() {
                    if let Some(s) = arg.value.as_str_like() {
                        return css_curve_name(s).to_string();
                    }
                }
            }
            "ease-out".to_string()
        }
        other => {
            if let Some(s) = other.as_str_like() {
                css_curve_name(s).to_string()
            } else {
                format_css_value(other)
            }
        }
    }
}

/// Convert `spring(duration: 0.4s, bounce: 0.12)` into CSS `all 0.4s linear(...)` using the
/// closed-form perceptual `(duration, bounce)` damped harmonic oscillator.
pub fn motion_expr_to_css_transition(expr: &Expr) -> String {
    match expr {
        Expr::FunctionCall { name, args } if name == "spring" => {
            let mut duration = 0.45_f64;
            let mut bounce = 0.0_f64;
            for arg in args {
                match arg.name.as_deref() {
                    Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
                    Some("bounce") => bounce = arg.value.as_f64().unwrap_or(bounce),
                    None => {
                        if duration == 0.45 {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                    }
                    _ => {}
                }
            }
            let linear = sample_spring_css_linear(duration, bounce, 20);
            format!("all {}s {linear}", format_number(duration))
        }
        Expr::FunctionCall { name, args } if name == "curve" => {
            let mut duration = 0.3_f64;
            let mut curve = "ease-out".to_string();
            for arg in args {
                match arg.name.as_deref() {
                    Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
                    Some("curve") => {
                        if let Some(s) = arg.value.as_str_like() {
                            curve = css_curve_name(s).to_string();
                        }
                    }
                    _ => {}
                }
            }
            format!("all {}s {curve}", format_number(duration))
        }
        other => format!("all {}", format_css_value(other)),
    }
}

fn sample_spring_css_linear(duration: f64, bounce: f64, steps: usize) -> String {
    let dur = duration.max(0.05);
    let b = bounce.clamp(-0.95, 0.95);
    let omega0 = 2.0 * PI / dur;
    let zeta = if b >= 0.0 { 1.0 - b } else { 1.0 / (1.0 + b) };
    let n = steps.max(4);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = (i as f64 / n as f64) * dur;
        let value = eval_unit_spring(omega0, zeta, t);
        pts.push(format!("{value:.4}"));
    }
    format!("linear({})", pts.join(", "))
}

/// Evaluate a unit step spring (`0 -> 1`, initial displacement `d0 = -1`, `v0 = 0`) at time `t`.
fn eval_unit_spring(omega0: f64, zeta: f64, t: f64) -> f64 {
    if t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    let decay = (-zeta * omega0 * t).exp();
    if decay < 1e-5 {
        return 1.0;
    }
    let d0 = -1.0_f64;
    let d = if (zeta - 1.0).abs() < 1e-12 {
        // Critically damped
        let a = d0;
        let b = omega0 * d0;
        (a + b * t) * (-omega0 * t).exp()
    } else if zeta < 1.0 {
        // Underdamped
        let wd = omega0 * (1.0 - zeta * zeta).sqrt();
        let a = d0;
        let b = (zeta * omega0 * d0) / wd;
        let (sin, cos) = (wd * t).sin_cos();
        decay * (a * cos + b * sin)
    } else {
        // Overdamped
        let gamma = omega0 * (zeta * zeta - 1.0).sqrt();
        let r1 = -zeta * omega0 + gamma;
        let r2 = -zeta * omega0 - gamma;
        let c1 = (-r2 * d0) / (r1 - r2);
        let c2 = d0 - c1;
        c1 * (r1 * t).exp() + c2 * (r2 * t).exp()
    };
    1.0 + d
}

fn css_curve_name(name: &str) -> &str {
    match name {
        "easeOut" | "ease_out" => "ease-out",
        "easeIn" | "ease_in" => "ease-in",
        "easeInOut" | "ease_in_out" => "ease-in-out",
        other => other,
    }
}

pub fn extract_frame_bounds(doc: Option<&DocComment>) -> Option<FrameBounds> {
    let ann = doc?.annotation("frame")?;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut width = 320.0;
    let mut height = 240.0;
    for arg in &ann.args {
        if let Some(v) = arg.value.as_f64() {
            match arg.name.as_deref() {
                Some("x") => x = v,
                Some("y") => y = v,
                Some("width") => width = v,
                Some("height") => height = v,
                _ => {}
            }
        }
    }
    Some(FrameBounds {
        x,
        y,
        width,
        height,
    })
}

fn canonical_css_prop(name: &str) -> String {
    match name {
        "shadow" => return "box-shadow".to_string(),
        "radius" => return "border-radius".to_string(),
        _ => {}
    }
    if name.starts_with("--") || !name.chars().any(|c| c.is_ascii_uppercase()) {
        return name.to_string();
    }
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn css_function_name(name: &str) -> String {
    match name {
        "linearGradient" => "linear-gradient".to_string(),
        "radialGradient" => "radial-gradient".to_string(),
        "conicGradient" => "conic-gradient".to_string(),
        "repeatingLinearGradient" => "repeating-linear-gradient".to_string(),
        "repeatingRadialGradient" => "repeating-radial-gradient".to_string(),
        other => other.to_string(),
    }
}

fn css_atom_unquoted(expr: &Expr) -> String {
    match expr {
        Expr::Raw(s) | Expr::Str(s) | Expr::Keyword(s) | Expr::HexColor(s) => s.clone(),
        Expr::Var(path) | Expr::Reference(path) => format_unresolved_css_var(path),
        Expr::FunctionCall { name, args } => format!(
            "{}({})",
            css_function_name(name),
            args.iter()
                .map(|a| css_atom_unquoted(&a.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Spaced(items) => items
            .iter()
            .map(css_atom_unquoted)
            .collect::<Vec<_>>()
            .join(" "),
        Expr::Comma(items) => items
            .iter()
            .map(css_atom_unquoted)
            .collect::<Vec<_>>()
            .join(", "),
        other => format_expr(other),
    }
}

fn format_font_family(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) if s.contains(',') => s.clone(),
        other => format_css_value(other),
    }
}

fn format_css_prop_value(prop: &str, expr: &Expr) -> String {
    let css_prop = canonical_css_prop(prop);
    if css_prop == "font-family" {
        return format_font_family(expr);
    }
    if css_prop == "content" {
        return format_css_value(expr);
    }
    match expr {
        Expr::Str(s) => s.clone(),
        Expr::List(items) => items
            .iter()
            .map(|i| format_css_prop_value(prop, i))
            .collect::<Vec<_>>()
            .join(" "),
        Expr::FunctionCall { name, args } => format!(
            "{}({})",
            css_function_name(name),
            args.iter()
                .map(|a| format_css_prop_value(prop, &a.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => format_css_value(expr),
    }
}

fn map_lookup<'a>(entries: &'a [(String, Expr)], key: &str) -> Option<&'a Expr> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn format_shadow_map(entries: &[(String, Expr)]) -> String {
    let mut parts = Vec::new();
    if matches!(map_lookup(entries, "inset"), Some(Expr::Bool(true))) {
        parts.push("inset".to_string());
    }
    parts.push(
        map_lookup(entries, "x")
            .map(css_atom_unquoted)
            .unwrap_or_else(|| "0".to_string()),
    );
    parts.push(
        map_lookup(entries, "y")
            .map(css_atom_unquoted)
            .unwrap_or_else(|| "0".to_string()),
    );
    if let Some(blur) = map_lookup(entries, "blur") {
        parts.push(css_atom_unquoted(blur));
    }
    if let Some(spread) = map_lookup(entries, "spread") {
        if map_lookup(entries, "blur").is_none() {
            parts.push("0".to_string());
        }
        parts.push(css_atom_unquoted(spread));
    }
    if let Some(color) = map_lookup(entries, "color") {
        parts.push(css_atom_unquoted(color));
    }
    parts.join(" ")
}

fn format_border_map(entries: &[(String, Expr)]) -> String {
    let width = map_lookup(entries, "width")
        .map(css_atom_unquoted)
        .unwrap_or_else(|| "1px".to_string());
    let style = map_lookup(entries, "style")
        .map(css_atom_unquoted)
        .unwrap_or_else(|| "solid".to_string());
    if let Some(color) = map_lookup(entries, "color") {
        format!("{width} {style} {}", css_atom_unquoted(color))
    } else {
        format!("{width} {style}")
    }
}

/// Expand structured JS-object declarations (`border`, `padding`, `margin`, `shadow`, `font`,
/// `transform`) into idiomatic CSS declarations while preserving flat CSS declarations verbatim.
fn expand_structured_css_decl(prop: &str, expr: &Expr, out: &mut Vec<(String, String)>) {
    let css_prop = canonical_css_prop(prop);
    match (css_prop.as_str(), expr) {
        ("border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "outline", Expr::Map(entries)) => {
            out.push((css_prop, format_border_map(entries)));
        }
        ("padding" | "margin", Expr::Map(entries)) => {
            let x = map_lookup(entries, "x");
            let y = map_lookup(entries, "y");
            let top = map_lookup(entries, "top");
            let right = map_lookup(entries, "right");
            let bottom = map_lookup(entries, "bottom");
            let left = map_lookup(entries, "left");
            if let (Some(xv), Some(yv)) = (x, y) {
                if top.is_none() && right.is_none() && bottom.is_none() && left.is_none() {
                    out.push((
                        css_prop,
                        format!("{} {}", css_atom_unquoted(yv), css_atom_unquoted(xv)),
                    ));
                    return;
                }
            }
            if let (Some(t), Some(r), Some(b), Some(l)) = (top, right, bottom, left) {
                out.push((
                    css_prop,
                    format!(
                        "{} {} {} {}",
                        css_atom_unquoted(t),
                        css_atom_unquoted(r),
                        css_atom_unquoted(b),
                        css_atom_unquoted(l)
                    ),
                ));
                return;
            }
            if let Some(v) = y {
                out.push((format!("{css_prop}-block"), css_atom_unquoted(v)));
            }
            if let Some(v) = x {
                out.push((format!("{css_prop}-inline"), css_atom_unquoted(v)));
            }
            if let Some(v) = top {
                out.push((format!("{css_prop}-top"), css_atom_unquoted(v)));
            }
            if let Some(v) = right {
                out.push((format!("{css_prop}-right"), css_atom_unquoted(v)));
            }
            if let Some(v) = bottom {
                out.push((format!("{css_prop}-bottom"), css_atom_unquoted(v)));
            }
            if let Some(v) = left {
                out.push((format!("{css_prop}-left"), css_atom_unquoted(v)));
            }
        }
        ("box-shadow", Expr::Map(entries)) => {
            out.push((css_prop, format_shadow_map(entries)));
        }
        ("box-shadow", Expr::List(items)) => {
            let shadows: Vec<String> = items
                .iter()
                .map(|item| match item {
                    Expr::Map(entries) => format_shadow_map(entries),
                    other => css_atom_unquoted(other),
                })
                .collect();
            out.push((css_prop, shadows.join(", ")));
        }
        ("font", Expr::Map(entries)) => {
            if let Some(v) = map_lookup(entries, "family") {
                out.push(("font-family".to_string(), format_font_family(v)));
            }
            if let Some(v) = map_lookup(entries, "size") {
                out.push(("font-size".to_string(), css_atom_unquoted(v)));
            }
            if let Some(v) = map_lookup(entries, "weight") {
                out.push(("font-weight".to_string(), css_atom_unquoted(v)));
            }
            if let Some(v) = map_lookup(entries, "lineHeight") {
                out.push(("line-height".to_string(), css_atom_unquoted(v)));
            }
            if let Some(v) = map_lookup(entries, "letterSpacing") {
                out.push(("letter-spacing".to_string(), css_atom_unquoted(v)));
            }
        }
        ("line-clamp" | "-webkit-line-clamp", expr) => {
            if expr
                .as_str_like()
                .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "none" | "unset"))
                || expr.as_f64().is_some_and(|n| n <= 0.0)
            {
                out.push(("-webkit-line-clamp".to_string(), "unset".to_string()));
                out.push(("line-clamp".to_string(), "none".to_string()));
                out.push(("overflow".to_string(), "visible".to_string()));
            } else if let Some(n) = expr.as_f64() {
                if n >= 1.0 {
                    let lines = n.round() as u32;
                    if !out.iter().any(|(k, _)| k == "display") {
                        out.push(("display".to_string(), "-webkit-box".to_string()));
                    }
                    out.push(("-webkit-box-orient".to_string(), "vertical".to_string()));
                    out.push(("-webkit-line-clamp".to_string(), lines.to_string()));
                    out.push(("line-clamp".to_string(), lines.to_string()));
                    out.push(("overflow".to_string(), "hidden".to_string()));
                }
            }
        }
        ("transform", Expr::Map(entries)) => {
            let mut parts = Vec::new();
            let tx = map_lookup(entries, "x");
            let ty = map_lookup(entries, "y");
            if tx.is_some() || ty.is_some() {
                parts.push(format!(
                    "translate({}, {})",
                    tx.map(css_atom_unquoted).unwrap_or_else(|| "0".to_string()),
                    ty.map(css_atom_unquoted).unwrap_or_else(|| "0".to_string()),
                ));
            }
            if let Some(s) = map_lookup(entries, "scale") {
                parts.push(format!("scale({})", css_atom_unquoted(s)));
            }
            if let Some(r) = map_lookup(entries, "rotate") {
                parts.push(format!("rotate({})", css_atom_unquoted(r)));
            }
            if !parts.is_empty() {
                out.push((css_prop, parts.join(" ")));
            }
        }
        ("backdrop-filter", _) => {
            let val = format_css_prop_value(prop, expr);
            out.push(("-webkit-backdrop-filter".to_string(), val.clone()));
            out.push((css_prop, val));
        }
        ("border-width", expr) if expr.as_str_like() == Some("hairline") => {
            out.push(("border-width".to_string(), "1px".to_string()));
        }
        ("text-style", expr) => {
            if let Some(role) = expr.as_str_like() {
                let (sz, lh, wt) = match role.trim().to_ascii_lowercase().as_str() {
                    "largetitle" | "large-title" => ("30px", "36px", Some("700")),
                    "title" | "title1" => ("24px", "30px", Some("700")),
                    "title2" => ("20px", "26px", Some("600")),
                    "title3" => ("17px", "22px", Some("600")),
                    "headline" => ("15px", "20px", Some("600")),
                    "callout" => ("15px", "20px", None),
                    "subheadline" => ("13px", "18px", None),
                    "footnote" => ("13px", "18px", None),
                    "caption" | "caption2" => ("12px", "16px", None),
                    _ => ("14px", "20px", None),
                };
                out.push(("font-size".to_string(), sz.to_string()));
                out.push(("line-height".to_string(), lh.to_string()));
                if let Some(w) = wt {
                    out.push(("font-weight".to_string(), w.to_string()));
                }
            }
        }
        _ => {
            out.push((css_prop, format_css_prop_value(prop, expr)));
        }
    }
}

fn extract_glass_arg_css(args: &[CallArg], key: &str) -> Option<String> {
    if let Some(found) = args.iter().find(|a| a.name.as_deref() == Some(key)) {
        return Some(format_css_value(&found.value));
    }
    if key == "fallback" {
        return args
            .iter()
            .find(|a| a.name.is_none())
            .map(|a| format_css_value(&a.value));
    }
    None
}

fn format_css_value(expr: &Expr) -> String {
    match expr {
        Expr::Raw(s) => s.clone(),
        Expr::Str(s) => format!("\"{s}\""),
        Expr::Var(path) | Expr::Reference(path) => format_unresolved_css_var(path),
        Expr::Spaced(items) => items
            .iter()
            .map(format_css_value)
            .collect::<Vec<_>>()
            .join(" "),
        Expr::Comma(items) => items
            .iter()
            .map(format_css_value)
            .collect::<Vec<_>>()
            .join(", "),
        Expr::Map(entries) => {
            // Format `insets` map `{ top, right, bottom, left }` cleanly as CSS 4-side shorthand
            let get = |k: &str| {
                entries
                    .iter()
                    .find(|(ek, _)| ek == k)
                    .map(|(_, v)| format_css_value(v))
            };
            if entries
                .iter()
                .all(|(k, _)| matches!(k.as_str(), "top" | "right" | "bottom" | "left"))
                && !entries.is_empty()
            {
                let t = get("top").unwrap_or_else(|| "0".to_string());
                let r = get("right").unwrap_or_else(|| "0".to_string());
                let b = get("bottom").unwrap_or_else(|| "0".to_string());
                let l = get("left").unwrap_or_else(|| "0".to_string());
                return format!("{t} {r} {b} {l}");
            }
            format_expr(expr)
        }
        Expr::FunctionCall { name, args } if name == "continuous" => args
            .first()
            .map(|a| format_css_value(&a.value))
            .unwrap_or_else(|| "12px".to_string()),
        Expr::FunctionCall { name, args } if name == "concentric" && args.len() >= 2 => {
            format!(
                "max(4px, calc({} - {}))",
                format_css_value(&args[0].value),
                format_css_value(&args[1].value)
            )
        }
        Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("select") => {
            let picked = paperclip::resolve_select_expr(expr, &["html", "web"]);
            format_css_value(&picked)
        }
        Expr::FunctionCall { name, args } if name == "icon" => {
            let val = args
                .iter()
                .find(|a| matches!(a.name.as_deref(), Some("material" | "web")))
                .or_else(|| args.first())
                .map(|a| expr_to_plain_text(&a.value))
                .unwrap_or_default();
            format!("\"{val}\"")
        }
        Expr::FunctionCall { name, args } => format!(
            "{}({})",
            css_function_name(name),
            args.iter()
                .map(|a| format_css_value(&a.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => format_expr(other),
    }
}

fn expr_to_plain_text(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) | Expr::Keyword(s) | Expr::HexColor(s) | Expr::Raw(s) => s.clone(),
        Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("select") => {
            let picked = paperclip::resolve_select_expr(expr, &["html", "web"]);
            expr_to_plain_text(&picked)
        }
        Expr::FunctionCall { name, args } if name == "icon" => args
            .iter()
            .find(|a| matches!(a.name.as_deref(), Some("material" | "web")))
            .or_else(|| args.first())
            .map(|a| expr_to_plain_text(&a.value))
            .unwrap_or_default(),
        other => format_expr(other),
    }
}

fn format_query_px(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}px", v.round() as i64)
    } else {
        format!("{v}px")
    }
}

fn css_cmp_op(op: &str) -> &str {
    match op {
        "==" => "=",
        other => other,
    }
}

fn universal_query_to_css_branch(uq: &paperclip::UniversalQuery) -> CssTriggerBranch {
    let mut b = CssTriggerBranch::default();
    match uq {
        paperclip::UniversalQuery::ViewportWidth { op, value_px } => {
            b.media.push(format!("(width {} {})", css_cmp_op(op), format_query_px(*value_px)));
        }
        paperclip::UniversalQuery::ViewportHeight { op, value_px } => {
            b.media.push(format!("(height {} {})", css_cmp_op(op), format_query_px(*value_px)));
        }
        paperclip::UniversalQuery::ViewportOrientation(o) => {
            b.media.push(format!("(orientation: {o})"));
        }
        paperclip::UniversalQuery::ContainerWidth { op, value_px } => {
            b.container.push(format!("(width {} {})", css_cmp_op(op), format_query_px(*value_px)));
        }
        paperclip::UniversalQuery::ContainerHeight { op, value_px } => {
            b.container.push(format!("(height {} {})", css_cmp_op(op), format_query_px(*value_px)));
        }
        paperclip::UniversalQuery::SystemColorScheme(s) => {
            b.media.push(format!("(prefers-color-scheme: {s})"));
        }
        paperclip::UniversalQuery::SystemContrast(c) => {
            b.media.push(format!("(prefers-contrast: {c})"));
        }
        paperclip::UniversalQuery::SystemReducedMotion(reduced) => {
            let v = if *reduced { "reduce" } else { "no-preference" };
            b.media.push(format!("(prefers-reduced-motion: {v})"));
        }
        paperclip::UniversalQuery::SystemReducedTransparency(reduced) => {
            let v = if *reduced { "reduce" } else { "no-preference" };
            b.media.push(format!("(prefers-reduced-transparency: {v})"));
        }
        paperclip::UniversalQuery::SystemDirection(d) => {
            b.pseudos.push(format!(":dir({d})"));
        }
        paperclip::UniversalQuery::InputPointer(p) => {
            b.media.push(format!("(pointer: {p})"));
        }
        paperclip::UniversalQuery::InputHover(can) => {
            let v = if *can { "hover" } else { "none" };
            b.media.push(format!("(hover: {v})"));
        }
    }
    b
}

fn scoped_class(comp: &str, tag: &str, id: &str) -> String {
    format!(
        "_pc_{}_{}_{}",
        sanitize_ident(comp),
        sanitize_ident(tag),
        sanitize_ident(id)
    )
}

fn sanitize_ident(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn sanitize_css_var(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

fn sanitize_css_var_stem(s: &str) -> String {
    sanitize_css_var(s.trim().trim_start_matches('-'))
}

fn format_css_var_with_fallback(var_name: &str, fallback: &str) -> String {
    let stem = sanitize_css_var_stem(var_name);
    let fb = fallback.trim();
    if fb.is_empty() {
        format!("var(--{stem})")
    } else {
        format!("var(--{stem}, {fb})")
    }
}

fn format_unresolved_css_var(path: &RefPath) -> String {
    if path.segments.len() == 1 && path.segments[0].starts_with("--") {
        return format!("var({})", normalize_raw_css_custom_prop(&path.segments[0]));
    }
    if path.segments.len() >= 2 {
        // Unresolved dotted token path (e.g. `var(t.missing)`): never leak import alias as
        // `var(--t-missing)` — preserve raw `var(t.missing)` so post-emit `validate_emitted_css_vars`
        // fails hard instead of silently emitting an invalid/misnamed custom property.
        return format!("var({})", path.display());
    }
    let joined = path.segments.join("-");
    format!("var(--{})", sanitize_css_var_stem(&joined))
}

fn normalize_raw_css_custom_prop(raw: &str) -> String {
    let stem = raw.trim().trim_start_matches('-');
    format!("--{stem}")
}

fn parse_raw_ref_path(target: &str) -> Option<RefPath> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.starts_with("--") {
        return None;
    }
    let mut segments = Vec::new();
    for seg in trimmed.split('.') {
        let s = seg.trim();
        if s.is_empty()
            || !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return None;
        }
        segments.push(s.to_string());
    }
    if segments.is_empty() {
        None
    } else {
        Some(RefPath { segments })
    }
}

fn find_matching_paren(s: &str, open_paren_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(open_paren_idx) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_paren_idx;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn split_top_level_comma(s: &str) -> (&str, Option<&str>) {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth = depth.saturating_sub(1);
        } else if b == b',' && depth == 0 {
            return (&s[..i], Some(&s[i + 1..]));
        }
        i += 1;
    }
    (s, None)
}

fn rewrite_raw_css_vars_static(
    graph: &PcGraph,
    from_file: &str,
    raw: &str,
    token_prefix: Option<&str>,
    depth: usize,
) -> String {
    if depth > 12 || !raw.contains("var(") && !raw.contains("VAR(") && !raw.contains("Var(") {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len() + 32);
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str(&raw[start..i]);
            continue;
        }
        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'-');
        if !prev_is_ident && i + 4 <= bytes.len() && raw[i..i + 4].eq_ignore_ascii_case("var(") {
            if let Some(close_idx) = find_matching_paren(raw, i + 3) {
                let inner = &raw[i + 4..close_idx];
                let (target_raw, explicit_fb) = split_top_level_comma(inner);
                let target = target_raw.trim();
                let rewritten_fb = explicit_fb.map(|fb| {
                    rewrite_raw_css_vars_static(graph, from_file, fb.trim(), token_prefix, depth + 1)
                });
                if target.starts_with("--") {
                    let normalized = normalize_raw_css_custom_prop(target);
                    if let Some(fb) = rewritten_fb {
                        out.push_str(&format!("var({normalized}, {fb})"));
                    } else {
                        out.push_str(&format!("var({normalized})"));
                    }
                    i = close_idx + 1;
                    continue;
                }
                if let Some(path) = parse_raw_ref_path(target) {
                    if let Some((tok_owner, canonical_var, _)) =
                        graph.resolve_token_canonical(from_file, &path)
                    {
                        let eff_prefix = graph.effective_token_prefix(&tok_owner, token_prefix);
                        let css_var = format_token_css_var(eff_prefix, &canonical_var);
                        if let Some(fb) = rewritten_fb {
                            out.push_str(&format!("var(--{css_var}, {fb})"));
                        } else {
                            out.push_str(&format!("var(--{css_var})"));
                        }
                        i = close_idx + 1;
                        continue;
                    }
                }
                if let Some(fb) = rewritten_fb {
                    out.push_str(&format!("var({target}, {fb})"));
                } else {
                    out.push_str(&format!("var({target})"));
                }
                i = close_idx + 1;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Mechanical post-emit CSS `var(...)` invariant: rejects any `var(` whose first argument does
/// not start with `--` (e.g. unlowered `var(t.spacing04)` or `var(foo)`) or starts with `----`
/// (quad-dash double prefix). Respects CSS comments, string literals, and `url(...)`.
pub fn validate_emitted_css_vars(css: &str) -> Result<(), String> {
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Skip CSS comments `/* ... */`
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Skip string literals `"..."` and `'...'`
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'-');
        // Skip `url(...)` payloads (e.g. data URIs)
        if !prev_is_ident && i + 4 <= bytes.len() && css[i..i + 4].eq_ignore_ascii_case("url(") {
            if let Some(close_idx) = find_matching_paren(css, i + 3) {
                i = close_idx + 1;
                continue;
            }
        }
        // Check `var(`
        if !prev_is_ident && i + 4 <= bytes.len() && css[i..i + 4].eq_ignore_ascii_case("var(") {
            let arg_start = i + 4;
            let end_idx = find_matching_paren(css, i + 3).unwrap_or(bytes.len());
            let inner = &css[arg_start..end_idx];
            let (first_arg_raw, _) = split_top_level_comma(inner);
            let first_arg = first_arg_raw.trim();
            if !first_arg.starts_with("--") || first_arg.len() <= 2 {
                return Err(format!(
                    "emitted CSS contains invalid `var({first_arg})` — custom property name must start with `--` (unlowered token reference)"
                ));
            }
            if first_arg.starts_with("----") {
                return Err(format!(
                    "emitted CSS contains double-prefixed `var({first_arg})` — custom property name must not start with `----`"
                ));
            }
            // Advance past `var(` so nested `var(...)` inside fallbacks are ALSO validated!
            i = arg_start;
            continue;
        }
        i += 1;
    }
    Ok(())
}

fn fnv1a_hash8(input: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in input.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// Order `prefer(preferred, ..., fallback: fb)` arguments for CSS progressive enhancement:
/// named `fallback:` values emit FIRST, followed by positional preferences in reverse order
/// so the most preferred value appears LAST in CSS (winning when supported).
fn order_prefer_args_for_css(args: &[paperclip::CallArg]) -> Vec<&paperclip::CallArg> {
    let mut fallbacks: Vec<&paperclip::CallArg> = Vec::new();
    let mut preferred: Vec<&paperclip::CallArg> = Vec::new();
    for a in args {
        if a.name.as_deref() == Some("fallback") {
            fallbacks.push(a);
        } else {
            preferred.push(a);
        }
    }
    preferred.reverse();
    fallbacks.extend(preferred);
    fallbacks
}

fn split_fallback_decls(prop: &str, val: &str) -> Vec<(String, String)> {
    if val.contains('\x1f') {
        val.split('\x1f')
            .map(|v| (prop.to_string(), v.to_string()))
            .collect()
    } else {
        vec![(prop.to_string(), val.to_string())]
    }
}

/// Expand 4-side shorthands (`padding`, `margin`, `inset`, `border-radius`) into canonical longhands
/// Expand CSS shorthands into their canonical longhand declarations so shorthand↔longhand
/// merging is 100% deterministic in either direction (both in `pcStyle(...)` and `css_mode = "atomic"`).
fn expand_atomic_shorthand_for_pc_style(
    prop: &str,
    val: &str,
    out: &mut Vec<(String, String)>,
) {
    // Preserve multi-value `fallback(...)` declarations intact.
    if val.contains('\x1f') {
        out.push((prop.to_string(), val.to_string()));
        return;
    }
    let trimmed = val.trim();
    match prop {
        "padding" | "margin" | "inset" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([t, r, b, l]) = expand_4side_parts(&parts) {
                let join = |side: &str| {
                    if prop == "inset" {
                        side.to_string()
                    } else {
                        format!("{prop}-{side}")
                    }
                };
                out.push((join("top"), t));
                out.push((join("right"), r));
                out.push((join("bottom"), b));
                out.push((join("left"), l));
                return;
            }
        }
        "padding-inline" | "margin-inline" => {
            let prefix = prop.trim_end_matches("-inline");
            let parts = split_css_top_level_ws(trimmed);
            if let Some([start, end]) = expand_2side_parts(&parts) {
                out.push((format!("{prefix}-left"), start));
                out.push((format!("{prefix}-right"), end));
                return;
            }
        }
        "padding-block" | "margin-block" => {
            let prefix = prop.trim_end_matches("-block");
            let parts = split_css_top_level_ws(trimmed);
            if let Some([start, end]) = expand_2side_parts(&parts) {
                out.push((format!("{prefix}-top"), start));
                out.push((format!("{prefix}-bottom"), end));
                return;
            }
        }
        "border-radius" if !trimmed.contains('/') => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([tl, tr, br, bl]) = expand_4side_parts(&parts) {
                out.push(("border-top-left-radius".to_string(), tl));
                out.push(("border-top-right-radius".to_string(), tr));
                out.push(("border-bottom-right-radius".to_string(), br));
                out.push(("border-bottom-left-radius".to_string(), bl));
                return;
            }
        }
        "gap" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([row, col]) = expand_2side_parts(&parts) {
                out.push(("row-gap".to_string(), row));
                out.push(("column-gap".to_string(), col));
                return;
            }
        }
        "overflow" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([x, y]) = expand_2side_parts(&parts) {
                out.push(("overflow-x".to_string(), x));
                out.push(("overflow-y".to_string(), y));
                return;
            }
        }
        "place-items" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([a, j]) = expand_2side_parts(&parts) {
                out.push(("align-items".to_string(), a));
                out.push(("justify-items".to_string(), j));
                return;
            }
        }
        "place-content" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([a, j]) = expand_2side_parts(&parts) {
                out.push(("align-content".to_string(), a));
                out.push(("justify-content".to_string(), j));
                return;
            }
        }
        "place-self" => {
            let parts = split_css_top_level_ws(trimmed);
            if let Some([a, j]) = expand_2side_parts(&parts) {
                out.push(("align-self".to_string(), a));
                out.push(("justify-self".to_string(), j));
                return;
            }
        }
        _ => {}
    }
    out.push((prop.to_string(), val.to_string()));
}

fn expand_2side_parts(parts: &[String]) -> Option<[String; 2]> {
    match parts.len() {
        1 => Some([parts[0].clone(), parts[0].clone()]),
        2 => Some([parts[0].clone(), parts[1].clone()]),
        _ => None,
    }
}

/// Cascade priority tier for atomic CSS emission:
/// - `0`: broad multi-property shorthands (`border`, `background`, `font`, `flex`, `grid`, ...)
/// - `1`: partial/directional shorthands (`border-top`, `border-width`, `text-decoration`, ...)
/// - `2`: canonical longhands (`padding-top`, `background-color`, `border-top-width`, ...)
/// Sorting atomic rules stably by tier guarantees shorthands never clobber longhands regardless
/// of which component encountered which property first.
fn css_atomic_cascade_tier(prop: &str) -> u8 {
    match prop {
        "all" | "animation" | "background" | "border" | "columns" | "container" | "flex"
        | "font" | "grid" | "list-style" | "mask" | "offset" | "outline" | "overflow"
        | "padding" | "margin" | "inset" | "gap" | "place-content" | "place-items"
        | "place-self" | "scroll-margin" | "scroll-padding" | "transition" => 0,
        "border-top" | "border-right" | "border-bottom" | "border-left" | "border-inline"
        | "border-block" | "border-width" | "border-style" | "border-color" | "border-radius"
        | "border-image" | "flex-flow" | "grid-area" | "grid-column" | "grid-row"
        | "grid-template" | "text-decoration" | "text-emphasis" | "column-rule"
        | "padding-inline" | "padding-block" | "margin-inline" | "margin-block" => 1,
        _ => 2,
    }
}

fn split_css_top_level_ws(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

fn expand_4side_parts(parts: &[String]) -> Option<[String; 4]> {
    match parts.len() {
        1 => Some([
            parts[0].clone(),
            parts[0].clone(),
            parts[0].clone(),
            parts[0].clone(),
        ]),
        2 => Some([
            parts[0].clone(),
            parts[1].clone(),
            parts[0].clone(),
            parts[1].clone(),
        ]),
        3 => Some([
            parts[0].clone(),
            parts[1].clone(),
            parts[2].clone(),
            parts[1].clone(),
        ]),
        4 => Some([
            parts[0].clone(),
            parts[1].clone(),
            parts[2].clone(),
            parts[3].clone(),
        ]),
        _ => None,
    }
}

/// Attach a validated `style global "<target>"` selector onto `host_sel` using zero-specificity
/// `:where(...)` wrapping. Leading direct-child combinators (`> li`, `> div > p`) lower to
/// `<host_sel> > :where(li)` because `:where(> li)` is invalid in CSS and silently matches nothing.
fn format_global_selector(host_sel: &str, target: &str) -> String {
    let mut branches: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut p_depth: i32 = 0;
    let mut b_depth: i32 = 0;
    for (idx, ch) in target.char_indices() {
        match ch {
            '(' => p_depth += 1,
            ')' => p_depth -= 1,
            '[' => b_depth += 1,
            ']' => b_depth -= 1,
            ',' if p_depth == 0 && b_depth == 0 => {
                branches.push(target[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    branches.push(target[start..].trim());

    let has_leading_child = branches.iter().any(|b| b.starts_with('>'));
    if !has_leading_child {
        return format!("{host_sel} :where({target})");
    }

    branches
        .into_iter()
        .filter(|b| !b.is_empty())
        .map(|b| {
            if let Some(rest) = b.strip_prefix('>') {
                format!("{host_sel} > :where({})", rest.trim())
            } else {
                format!("{host_sel} :where({b})")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Optional atomic CSS deduplication pass (`css_mode = "atomic"`):
/// Deduplicates plain single-element rules (`.Comp-tag-id { ... }`) into shared `.p-<hash8>`
/// atomic rules while preserving each element's readable marker class on DOM nodes.
fn apply_atomic_css_pass(
    rules: &mut Vec<CssRule>,
    components: &mut [LoweredComponent],
    frames: &mut [(Option<FrameBounds>, HtmlNode)],
) {
    // Track per-element winning class per (at-rule-scope, property) so shorthand expansion
    // followed by a later longhand on the same element emits only the winning class.
    let mut elem_prop_class: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut emitted_atomic: BTreeSet<String> = BTreeSet::new();
    let mut atomic_rules: Vec<(u8, usize, CssRule)> = Vec::new();
    let mut preserved_rules: Vec<CssRule> = Vec::with_capacity(rules.len());

    for rule in rules.drain(..) {
        let is_plain_single_class = rule.selector.starts_with('.')
            && !rule.selector.starts_with(".pc-s-")
            && !rule.selector[1..].contains(|c: char| {
                c.is_whitespace() || matches!(c, '.' | ':' | '[' | '>' | '+' | '~' | ',')
            })
            && rule.layer.is_none()
            && !rule.starting_style
            && rule.position_try.is_none();

        if !is_plain_single_class {
            preserved_rules.push(rule);
            continue;
        }

        let elem_class = rule.selector[1..].to_string();
        // Keep consecutive duplicate keys (e.g. `fallback(100vh, 100dvh)`) grouped together,
        // while expanding single-value shorthands into canonical longhands so shorthands and
        // longhands merge deterministically across components.
        let mut grouped_decls: Vec<(String, Vec<String>)> = Vec::new();
        for (k, v) in &rule.declarations {
            if let Some((_, vals)) = grouped_decls.iter_mut().find(|(ek, _)| ek == k) {
                vals.push(v.clone());
            } else {
                grouped_decls.push((k.clone(), vec![v.clone()]));
            }
        }

        let mut expanded_groups: Vec<(String, Vec<String>)> = Vec::new();
        for (k, vals) in grouped_decls {
            if vals.len() == 1 {
                let mut exp = Vec::new();
                expand_atomic_shorthand_for_pc_style(&k, &vals[0], &mut exp);
                for (ek, ev) in exp {
                    if let Some(pos) = expanded_groups.iter().position(|(pk, _)| pk == &ek) {
                        expanded_groups[pos].1 = vec![ev];
                    } else {
                        expanded_groups.push((ek, vec![ev]));
                    }
                }
            } else if let Some(pos) = expanded_groups.iter().position(|(pk, _)| pk == &k) {
                expanded_groups[pos].1 = vals;
            } else {
                expanded_groups.push((k, vals));
            }
        }

        let scope_prefix = format!(
            "{}|{}|{}",
            rule.media.as_deref().unwrap_or(""),
            rule.container.as_deref().unwrap_or(""),
            rule.supports.as_deref().unwrap_or(""),
        );

        for (k, vals) in expanded_groups {
            let key_str = format!("{scope_prefix}|{k}|{}", vals.join("\x1f"));
            let cls = format!("p-{}", fnv1a_hash8(&key_str));
            if emitted_atomic.insert(cls.clone()) {
                let tier = css_atomic_cascade_tier(&k);
                let seq = atomic_rules.len();
                atomic_rules.push((
                    tier,
                    seq,
                    CssRule {
                        selector: format!(".{cls}"),
                        layer: rule.layer.clone(),
                        media: rule.media.clone(),
                        container: rule.container.clone(),
                        supports: rule.supports.clone(),
                        starting_style: false,
                        position_try: None,
                        declarations: vals.into_iter().map(|v| (k.clone(), v)).collect(),
                    },
                ));
            }
            let slot_key = format!("{scope_prefix}|{k}");
            let slots = elem_prop_class.entry(elem_class.clone()).or_default();
            if let Some((_, existing_cls)) = slots.iter_mut().find(|(sk, _)| sk == &slot_key) {
                *existing_cls = cls;
            } else {
                slots.push((slot_key, cls));
            }
        }
    }

    // Sort atomic rules by cascade tier (broad shorthands → partial shorthands → longhands)
    // and emit them BEFORE variant/pseudo/public-style rules.
    atomic_rules.sort_by_key(|(tier, seq, _)| (*tier, *seq));
    let mut next_rules: Vec<CssRule> =
        Vec::with_capacity(atomic_rules.len() + preserved_rules.len());
    for (_, _, r) in atomic_rules {
        next_rules.push(r);
    }
    next_rules.extend(preserved_rules);
    *rules = next_rules;

    let atomic_by_elem: BTreeMap<String, Vec<String>> = elem_prop_class
        .into_iter()
        .map(|(elem, slots)| {
            let mut classes = Vec::new();
            for (_, cls) in slots {
                if !classes.contains(&cls) {
                    classes.push(cls);
                }
            }
            (elem, classes)
        })
        .collect();

    fn attach_atomic_classes(node: &mut HtmlNode, map: &BTreeMap<String, Vec<String>>) {
        match node {
            HtmlNode::Element {
                class_name,
                children,
                ..
            } => {
                let existing: Vec<String> =
                    class_name.split_whitespace().map(str::to_string).collect();
                let mut extra = Vec::new();
                for cls in &existing {
                    if let Some(atomics) = map.get(cls) {
                        for a in atomics {
                            if !existing.contains(a) && !extra.contains(a) {
                                extra.push(a.clone());
                            }
                        }
                    }
                }
                if !extra.is_empty() {
                    if !class_name.is_empty() {
                        class_name.push(' ');
                    }
                    class_name.push_str(&extra.join(" "));
                }
                for ch in children {
                    attach_atomic_classes(ch, map);
                }
            }
            HtmlNode::Text {
                class_name: Some(cls_str),
                ..
            } => {
                let existing: Vec<String> =
                    cls_str.split_whitespace().map(str::to_string).collect();
                let mut extra = Vec::new();
                for cls in &existing {
                    if let Some(atomics) = map.get(cls) {
                        for a in atomics {
                            if !existing.contains(a) && !extra.contains(a) {
                                extra.push(a.clone());
                            }
                        }
                    }
                }
                if !extra.is_empty() {
                    cls_str.push(' ');
                    cls_str.push_str(&extra.join(" "));
                }
            }
            _ => {}
        }
    }

    for comp in components {
        attach_atomic_classes(&mut comp.root, &atomic_by_elem);
        if let Some(atomics) = atomic_by_elem.get(&comp.root_class) {
            if !atomics.is_empty() {
                comp.root_class = format!("{} {}", comp.root_class, atomics.join(" "));
            }
        }
    }
    for (_, frame_node) in frames {
        attach_atomic_classes(frame_node, &atomic_by_elem);
    }
}

fn render_single_css_rule(out: &mut String, rule: &CssRule) {
    if let Some(ref pt) = rule.position_try {
        out.push_str(&format!("@position-try {pt} {{\n"));
        for (k, v) in &rule.declarations {
            out.push_str(&format!("  {k}: {v};\n"));
        }
        out.push_str("}\n\n");
        return;
    }
    let mut wrappers = Vec::new();
    if let Some(ref l) = rule.layer {
        wrappers.push(format!("@layer {l}"));
    }
    if let Some(ref m) = rule.media {
        wrappers.push(format!("@media {m}"));
    }
    if let Some(ref c) = rule.container {
        wrappers.push(format!("@container {c}"));
    }
    if let Some(ref s) = rule.supports {
        wrappers.push(format!("@supports {s}"));
    }
    if rule.starting_style {
        wrappers.push("@starting-style".to_string());
    }
    for (i, w) in wrappers.iter().enumerate() {
        out.push_str(&"  ".repeat(i));
        out.push_str(w);
        out.push_str(" {\n");
    }
    let pad = "  ".repeat(wrappers.len());
    out.push_str(&format!("{pad}{} {{\n", rule.selector));
    for (k, v) in &rule.declarations {
        out.push_str(&format!("{pad}  {k}: {v};\n"));
    }
    out.push_str(&format!("{pad}}}\n"));
    for i in (0..wrappers.len()).rev() {
        out.push_str(&"  ".repeat(i));
        out.push_str("}\n");
    }
    out.push('\n');
}

fn render_css(property_rules: &[String], rules: &[CssRule], keyframes: &[String]) -> String {
    let mut out = String::new();
    for pr in property_rules {
        out.push_str(pr);
        out.push_str("\n\n");
    }
    // Emit regular rules first, then `@starting-style` rules strictly after so entry transitions work!
    for rule in rules.iter().filter(|r| !r.starting_style) {
        render_single_css_rule(&mut out, rule);
    }
    for rule in rules.iter().filter(|r| r.starting_style) {
        render_single_css_rule(&mut out, rule);
    }
    for kf in keyframes {
        out.push_str(kf);
        out.push_str("\n\n");
    }
    out.trim_end().to_string() + "\n"
}

/// Configurable mount element codegen for cross-target components embedded inside HTML/React.
///
/// Defaults to renderer-neutral `<PaperclipMount />` (`@paperclip/mount`) and `<paperclip-mount>`
/// so `paperclip-html` has zero host-framework coupling. Host adapters supply their own runtime
/// component/tag, optional bundle asset extension, per-target overrides, and child-owned
/// [`MountInterface`] metadata via [`emit_react_tsx_with`] / [`emit_html_preview_with`].
#[derive(Debug, Clone, PartialEq)]
pub struct MountCodegen {
    pub react_import: String,
    pub react_component: String,
    pub html_tag: String,
    /// Optional compiled asset extension (e.g. `".bundle"`) — when set, emits `src={new URL(...)}`
    /// in React and `src="./<stem><ext>"` in HTML preview.
    pub bundle_extension: Option<String>,
    /// Optional direct ESM engine module import path (e.g. `"../engines/liquid-glass/engine"`) —
    /// when set, React codegen imports the engine module directly and passes `engine={<ident>}`
    /// so Vite/Next/Webpack bundle and HMR the custom renderer with zero export-copy drift.
    pub esm_module_import: Option<String>,
    /// Optional `PropDecl.constraints` key whose presence routes a binding into a `roles` map
    /// (resolved as CSS `var(--<canonical>)` for `BindingSource::Token`).
    pub role_constraint_key: Option<String>,
    /// Optional per-target overrides so one HTML file can mix multiple foreign runtimes/widgets.
    pub per_target: BTreeMap<String, MountCodegen>,
    /// Child-owned [`MountInterface`] table keyed by `"<source_file>::<component_name>"`
    /// (provides `bind` key remapping, role tags, and scene names without leaking into HTML).
    pub mount_interfaces: BTreeMap<String, MountInterface>,
}

impl Default for MountCodegen {
    fn default() -> Self {
        Self {
            react_import: "@paperclip/mount".to_string(),
            react_component: "PaperclipMount".to_string(),
            html_tag: "paperclip-mount".to_string(),
            bundle_extension: None,
            esm_module_import: None,
            role_constraint_key: None,
            per_target: BTreeMap::new(),
            mount_interfaces: BTreeMap::new(),
        }
    }
}

impl MountCodegen {
    pub fn resolve_for_target(&self, target: &str) -> &MountCodegen {
        self.per_target.get(target).unwrap_or(self)
    }

    pub fn interface_for(&self, source_file: &str, component_name: &str) -> Option<&MountInterface> {
        let key = format!("{source_file}::{component_name}");
        self.mount_interfaces.get(&key)
    }
}

/// Codegen options for React/TSX output.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReactCodegenOptions {
    pub mount: MountCodegen,
    /// When `false` (default, matching original Paperclip), children inside `slot name { ... }`
    /// are design-time canvas previews only and omitted in production JSX (`{props.name}`).
    /// When `true`, compiled JSX falls back to them at runtime (`{props.name ?? (<>...</>)}`).
    pub slot_fallbacks_at_runtime: bool,
    /// Extension appended to relative `.pc` module imports (defaults to `".tsx"` when `None`).
    /// Published npm package builds (`dotwork build --package`) set this to `Some(".js")`.
    pub relative_pc_import_ext: Option<String>,
    /// When `Some(rel_file)` (dev-only), emits a single compact `data-pc-id="<file>#<source_id>"`
    /// attribute (plus `data-pc-inst="<file>#<inst_id>"` on component calls) that indexes directly
    /// into [`paperclip::source_map::PcSourceMap`] for exact line/column spans, semantic layer
    /// names, and AST expression traversal. Strictly `None` by default (0 bytes in production).
    pub dev_provenance_file: Option<String>,
}

#[derive(Debug, Clone)]
enum NamedTargetKind {
    HtmlTag(String),
    ComponentRef(String),
}

#[derive(Default)]
struct ComponentReactMeta {
    slots: BTreeSet<String>,
    named_nodes: BTreeMap<String, NamedTargetKind>,
    source_id_to_prop: BTreeMap<String, String>,
    signal_forwards: BTreeMap<String, Vec<paperclip::SignalForward>>,
    signal_names: Vec<String>,
    signal_params: BTreeMap<String, Vec<String>>,
    signal_param_names: BTreeMap<String, Vec<String>>,
}

/// Deduplicated table mapping `(module_src, export_name, is_default)` to collision-free local JS
/// identifiers for caller-site external component & icon-symbol imports.
#[derive(Debug, Default)]
struct ExternalImportTable {
    reserved: BTreeSet<String>,
    /// `(src, export_name, is_default) -> local_ident`
    locals: BTreeMap<(String, String, bool), String>,
}

impl ExternalImportTable {
    fn from_output(output: &HtmlCssOutput, include_slot_fallbacks: bool) -> Self {
        let mut tbl = Self::default();
        tbl.reserved.insert("React".to_string());
        for c in &output.components {
            tbl.reserved.insert(c.name.clone());
        }
        for imp in &output.imports {
            tbl.reserved.insert(imp.namespace.clone());
        }
        for (tok, _) in &output.public_tokens {
            tbl.reserved.insert(tok.clone());
        }
        for st in &output.public_styles {
            tbl.reserved.insert(st.name.clone());
        }
        for comp in &output.components {
            tbl.collect_node(&comp.root, include_slot_fallbacks);
        }
        tbl
    }

    fn alloc(&mut self, src: &str, export_name: &str, is_default: bool) -> String {
        let key = (src.to_string(), export_name.to_string(), is_default);
        if let Some(existing) = self.locals.get(&key) {
            return existing.clone();
        }
        let candidate = if is_safe_js_ident(export_name) && !self.reserved.contains(export_name) {
            export_name.to_string()
        } else {
            let base = format!("_ext_{}", sanitize_ident(export_name));
            let mut name = base.clone();
            let mut n = 2usize;
            while self.reserved.contains(&name) {
                name = format!("{base}_{n}");
                n += 1;
            }
            name
        };
        self.reserved.insert(candidate.clone());
        self.locals.insert(key, candidate.clone());
        candidate
    }

    fn local_ident(&self, src: &str, export_name: &str, is_default: bool) -> String {
        self.locals
            .get(&(src.to_string(), export_name.to_string(), is_default))
            .cloned()
            .unwrap_or_else(|| export_name.to_string())
    }

    fn collect_children(&mut self, children: &[HtmlNode], include_slot_fallbacks: bool) {
        let mut slot_depth = 0usize;
        for ch in children {
            match ch {
                HtmlNode::SlotStart { .. } => slot_depth += 1,
                HtmlNode::SlotEnd { .. } => slot_depth = slot_depth.saturating_sub(1),
                other => {
                    if slot_depth == 0 || include_slot_fallbacks {
                        self.collect_node(other, include_slot_fallbacks);
                    }
                }
            }
        }
    }

    fn collect_node(&mut self, node: &HtmlNode, include_slot_fallbacks: bool) {
        match node {
            HtmlNode::Element {
                react_instance,
                children,
                ..
            } => {
                if let Some(call) = react_instance {
                    if let Some(ref ext) = call.external_script {
                        self.alloc(&ext.src, &ext.export_name, ext.is_default);
                    }
                    for (sym_pkg, sym_name) in call.external_symbol_args.values() {
                        self.alloc(sym_pkg, sym_name, false);
                    }
                    for slot_nodes in call.slots.values() {
                        self.collect_children(slot_nodes, include_slot_fallbacks);
                    }
                    return;
                }
                self.collect_children(children, include_slot_fallbacks);
            }
            HtmlNode::MountedTarget { children, .. } => {
                self.collect_children(children, include_slot_fallbacks);
            }
            HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
        }
    }

    fn emit_imports(&self, out: &mut String, type_only: bool, filter_locals: Option<&BTreeSet<String>>) {
        let mut defaults_by_src: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut named_by_src: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for ((src, export_name, is_default), local) in &self.locals {
            if let Some(allowed) = filter_locals {
                if !allowed.contains(local) {
                    continue;
                }
            }
            if *is_default {
                defaults_by_src.entry(src.as_str()).or_default().push(local.as_str());
            } else {
                named_by_src
                    .entry(src.as_str())
                    .or_default()
                    .push((export_name.as_str(), local.as_str()));
            }
        }
        let kw = if type_only { "import type" } else { "import" };
        let mut all_srcs: BTreeSet<&str> = BTreeSet::new();
        all_srcs.extend(defaults_by_src.keys().copied());
        all_srcs.extend(named_by_src.keys().copied());
        for src in all_srcs {
            let safe_src = serde_json::to_string(src).unwrap_or_else(|_| "\"\"".to_string());
            if let Some(defs) = defaults_by_src.get(src) {
                for local in defs {
                    out.push_str(&format!("{kw} {local} from {safe_src};\n"));
                }
            }
            if let Some(named) = named_by_src.get(src) {
                let specifiers: Vec<String> = named
                    .iter()
                    .map(|(exp, loc)| {
                        if exp == loc {
                            (*exp).to_string()
                        } else {
                            format!("{exp} as {loc}")
                        }
                    })
                    .collect();
                out.push_str(&format!("{kw} {{ {} }} from {safe_src};\n", specifiers.join(", ")));
            }
        }
    }
}

fn collect_component_react_meta(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    meta: &mut ComponentReactMeta,
) {
    let mut raw: Vec<(Vec<String>, String, NamedTargetKind)> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    collect_component_react_meta_raw(
        node,
        include_slot_fallbacks,
        ext_imports,
        &mut path,
        &mut meta.slots,
        &mut raw,
    );

    let mut leaf_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (p, _, _) in &raw {
        if let Some(leaf) = p.last() {
            *leaf_counts.entry(leaf.clone()).or_insert(0) += 1;
        }
    }

    let mut used_fields: BTreeSet<String> = BTreeSet::new();
    for (name_path, source_id, kind) in raw {
        let leaf = name_path.last().cloned().unwrap_or_default();
        let candidate = if leaf_counts.get(&leaf).copied().unwrap_or(0) <= 1 {
            leaf.clone()
        } else {
            let trimmed: &[String] =
                if name_path.len() > 2 && name_path.first().map(String::as_str) == Some("root") {
                    &name_path[1..]
                } else {
                    &name_path
                };
            trimmed.join("_")
        };
        let mut field_name = candidate;
        let mut suffix = 2usize;
        while !used_fields.insert(field_name.clone()) {
            field_name = format!("{leaf}_{suffix}");
            suffix += 1;
        }
        meta.named_nodes.insert(field_name.clone(), kind);
        meta.source_id_to_prop.insert(source_id, field_name);
    }
}

fn collect_children_react_meta(
    children: &[HtmlNode],
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    path: &mut Vec<String>,
    slots: &mut BTreeSet<String>,
    out: &mut Vec<(Vec<String>, String, NamedTargetKind)>,
) {
    let mut slot_depth = 0usize;
    for ch in children {
        match ch {
            HtmlNode::SlotStart { name, .. } => {
                if slot_depth == 0 || include_slot_fallbacks {
                    slots.insert(name.clone());
                }
                slot_depth += 1;
            }
            HtmlNode::SlotEnd { .. } => {
                slot_depth = slot_depth.saturating_sub(1);
            }
            other => {
                if slot_depth == 0 || include_slot_fallbacks {
                    collect_component_react_meta_raw(
                        other,
                        include_slot_fallbacks,
                        ext_imports,
                        path,
                        slots,
                        out,
                    );
                }
            }
        }
    }
}

fn collect_component_react_meta_raw(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    path: &mut Vec<String>,
    slots: &mut BTreeSet<String>,
    out: &mut Vec<(Vec<String>, String, NamedTargetKind)>,
) {
    match node {
        HtmlNode::Element {
            source_id,
            tag,
            name,
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                let pushed = if let Some(ref inst_name) = call.instance_name {
                    path.push(inst_name.clone());
                    let qualified = if let Some(ref ext) = call.external_script {
                        ext_imports.local_ident(&ext.src, &ext.export_name, ext.is_default)
                    } else {
                        match &call.import_namespace {
                            Some(ns) => format!("{ns}.{}", call.component_name),
                            None => call.component_name.clone(),
                        }
                    };
                    out.push((
                        path.clone(),
                        source_id.clone(),
                        NamedTargetKind::ComponentRef(qualified),
                    ));
                    true
                } else {
                    false
                };
                for slot_children in call.slots.values() {
                    collect_children_react_meta(
                        slot_children,
                        include_slot_fallbacks,
                        ext_imports,
                        path,
                        slots,
                        out,
                    );
                }
                if pushed {
                    path.pop();
                }
                // Stop descent into inlined child component internals
                return;
            }
            let pushed = if let Some(ref el_name) = name {
                path.push(el_name.clone());
                out.push((
                    path.clone(),
                    source_id.clone(),
                    NamedTargetKind::HtmlTag(tag.clone()),
                ));
                true
            } else {
                false
            };
            collect_children_react_meta(
                children,
                include_slot_fallbacks,
                ext_imports,
                path,
                slots,
                out,
            );
            if pushed {
                path.pop();
            }
        }
        HtmlNode::SlotStart { name, .. } => {
            slots.insert(name.clone());
        }
        HtmlNode::MountedTarget { children, .. } => {
            collect_children_react_meta(
                children,
                include_slot_fallbacks,
                ext_imports,
                path,
                slots,
                out,
            );
        }
        HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

fn html_attr_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "React.AnchorHTMLAttributes<HTMLAnchorElement>",
        "button" => "React.ButtonHTMLAttributes<HTMLButtonElement>",
        "dialog" => "React.DialogHTMLAttributes<HTMLDialogElement>",
        "form" => "React.FormHTMLAttributes<HTMLFormElement>",
        "img" => "React.ImgHTMLAttributes<HTMLImageElement>",
        "input" => "React.InputHTMLAttributes<HTMLInputElement>",
        "label" => "React.LabelHTMLAttributes<HTMLLabelElement>",
        "select" => "React.SelectHTMLAttributes<HTMLSelectElement>",
        "textarea" => "React.TextareaHTMLAttributes<HTMLTextAreaElement>",
        "video" => "React.VideoHTMLAttributes<HTMLVideoElement>",
        "canvas" => "React.CanvasHTMLAttributes<HTMLCanvasElement>",
        "svg" => "React.SVGAttributes<SVGSVGElement>",
        _ => "React.HTMLAttributes<HTMLElement>",
    }
}

fn html_ref_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "React.RefAttributes<HTMLAnchorElement>",
        "button" => "React.RefAttributes<HTMLButtonElement>",
        "dialog" => "React.RefAttributes<HTMLDialogElement>",
        "form" => "React.RefAttributes<HTMLFormElement>",
        "img" => "React.RefAttributes<HTMLImageElement>",
        "input" => "React.RefAttributes<HTMLInputElement>",
        "label" => "React.RefAttributes<HTMLLabelElement>",
        "select" => "React.RefAttributes<HTMLSelectElement>",
        "textarea" => "React.RefAttributes<HTMLTextAreaElement>",
        "video" => "React.RefAttributes<HTMLVideoElement>",
        "canvas" => "React.RefAttributes<HTMLCanvasElement>",
        "svg" => "React.RefAttributes<SVGSVGElement>",
        _ => "React.RefAttributes<HTMLElement>",
    }
}

fn html_element_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "HTMLAnchorElement",
        "button" => "HTMLButtonElement",
        "dialog" => "HTMLDialogElement",
        "form" => "HTMLFormElement",
        "img" => "HTMLImageElement",
        "input" => "HTMLInputElement",
        "label" => "HTMLLabelElement",
        "select" => "HTMLSelectElement",
        "textarea" => "HTMLTextAreaElement",
        "video" => "HTMLVideoElement",
        "canvas" => "HTMLCanvasElement",
        "svg" => "SVGSVGElement",
        _ => "HTMLElement",
    }
}

fn component_root_tag(comp: &LoweredComponent) -> Option<&str> {
    match &comp.root {
        HtmlNode::Element {
            tag,
            react_instance: None,
            ..
        } => Some(tag.as_str()),
        _ => None,
    }
}

fn strip_ts_ext(src: &str) -> &str {
    src.strip_suffix(".tsx")
        .or_else(|| src.strip_suffix(".ts"))
        .unwrap_or(src)
}

fn react_script_for_component(comp: &LoweredComponent) -> Option<&LoweredScript> {
    comp.scripts
        .iter()
        .find(|s| s.target == "react" || s.target == "tsx")
}

#[derive(Default)]
struct TsTypeUsage {
    used_namespaces: BTreeSet<String>,
    uses_len: bool,
    uses_angle: bool,
    uses_insets: bool,
}

fn collect_ts_type_usage(ty: &TypeExpr, import_aliases: &BTreeSet<String>, out: &mut TsTypeUsage) {
    match ty {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::Length => out.uses_len = true,
            PrimitiveType::Angle => out.uses_angle = true,
            PrimitiveType::Insets => {
                out.uses_insets = true;
                out.uses_len = true;
            }
            _ => {}
        },
        TypeExpr::Named { path } => {
            if path.segments.len() >= 2 && import_aliases.contains(&path.segments[0]) {
                out.used_namespaces.insert(path.segments[0].clone());
            }
        }
        TypeExpr::Record { fields } => {
            for f in fields {
                collect_ts_type_usage(&f.ty, import_aliases, out);
            }
        }
        TypeExpr::Array { element } => collect_ts_type_usage(element, import_aliases, out),
        TypeExpr::Tuple { elements } => {
            for e in elements {
                collect_ts_type_usage(e, import_aliases, out);
            }
        }
        TypeExpr::Union { variants } => {
            for v in variants {
                collect_ts_type_usage(v, import_aliases, out);
            }
        }
        TypeExpr::Optional { inner } => collect_ts_type_usage(inner, import_aliases, out),
        TypeExpr::Literal { .. } => {}
    }
}

fn collect_output_ts_type_usage(output: &HtmlCssOutput) -> TsTypeUsage {
    let import_aliases: BTreeSet<String> =
        output.imports.iter().map(|i| i.namespace.clone()).collect();
    let mut usage = TsTypeUsage::default();
    for td in &output.types {
        collect_ts_type_usage(&td.ty, &import_aliases, &mut usage);
    }
    for (_, tds) in &output.type_namespaces {
        for td in tds {
            collect_ts_type_usage(&td.ty, &import_aliases, &mut usage);
        }
    }
    for comp in &output.components {
        for (_, prop, _) in &comp.props {
            if let Some(ref te) = prop.type_expr {
                collect_ts_type_usage(te, &import_aliases, &mut usage);
            }
        }
        for fmt in comp.dynamic_var_formats.values() {
            match fmt.as_str() {
                "len" => usage.uses_len = true,
                "angle" => usage.uses_angle = true,
                "insets" => {
                    usage.uses_insets = true;
                    usage.uses_len = true;
                }
                _ => {}
            }
        }
    }
    usage
}

/// Convert a Paperclip [`TypeExpr`] to strongly typed TypeScript for `pc-react` `.pc.tsx` / `.d.ts`.
fn type_expr_to_react_ts(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Color | PrimitiveType::Asset => {
                "string".to_string()
            }
            PrimitiveType::Seed => "string | number".to_string(),
            PrimitiveType::Int | PrimitiveType::Number => "number".to_string(),
            PrimitiveType::Bool => "boolean".to_string(),
            PrimitiveType::Length => "PcLength".to_string(),
            PrimitiveType::Percent => "number | string".to_string(),
            PrimitiveType::Angle => "PcAngle".to_string(),
            PrimitiveType::Insets => "PcInsets".to_string(),
            PrimitiveType::Vec2 => "[number, number]".to_string(),
            PrimitiveType::Vec3 => "[number, number, number]".to_string(),
            PrimitiveType::Slot => "React.ReactNode".to_string(),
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
                        format!("{}{}: {}", f.name, opt, type_expr_to_react_ts(&f.ty))
                    })
                    .collect();
                format!("{{ {} }}", parts.join("; "))
            }
        }
        TypeExpr::Array { element } => match element.as_ref() {
            TypeExpr::Union { .. } | TypeExpr::Optional { .. } => {
                format!("({})[]", type_expr_to_react_ts(element))
            }
            _ => format!("{}[]", type_expr_to_react_ts(element)),
        },
        TypeExpr::Tuple { elements } => format!(
            "[{}]",
            elements
                .iter()
                .map(type_expr_to_react_ts)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeExpr::Union { variants } => variants
            .iter()
            .map(type_expr_to_react_ts)
            .collect::<Vec<_>>()
            .join(" | "),
        TypeExpr::Optional { inner } => format!("{} | undefined", type_expr_to_react_ts(inner)),
    }
}

fn write_ts_type_decls(out: &mut String, output: &HtmlCssOutput, usage: &TsTypeUsage) {
    let mut wrote_any = false;
    if usage.uses_len {
        out.push_str("export type PcLength = number | string;\n");
        wrote_any = true;
    }
    if usage.uses_angle {
        out.push_str("export type PcAngle = number | string;\n");
        wrote_any = true;
    }
    if usage.uses_insets {
        out.push_str("export type PcInsets = PcLength | { top: PcLength; right: PcLength; bottom: PcLength; left: PcLength };\n");
        wrote_any = true;
    }
    if wrote_any {
        out.push('\n');
    }
    for td in &output.types {
        let exp = if td.is_public { "export " } else { "" };
        out.push_str(&format!(
            "{exp}type {} = {};\n",
            td.name,
            type_expr_to_react_ts(&td.ty)
        ));
    }
    if !output.types.is_empty() {
        out.push('\n');
    }
    for (ns_path, tds) in &output.type_namespaces {
        let segs: Vec<&str> = ns_path.split('.').collect();
        for (depth, seg) in segs.iter().enumerate() {
            out.push_str(&"  ".repeat(depth));
            out.push_str(&format!("export namespace {seg} {{\n"));
        }
        let body_pad = "  ".repeat(segs.len());
        for td in tds {
            let exp = if td.is_public { "export " } else { "" };
            out.push_str(&format!(
                "{body_pad}{exp}type {} = {};\n",
                td.name,
                type_expr_to_react_ts(&td.ty)
            ));
        }
        for depth in (0..segs.len()).rev() {
            out.push_str(&"  ".repeat(depth));
            out.push_str("}\n");
        }
        out.push('\n');
    }
}

fn expr_to_ts_literal(expr: &Expr) -> String {
    match expr {
        Expr::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e12 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Expr::Bool(b) => b.to_string(),
        Expr::Str(s) | Expr::HexColor(s) | Expr::Keyword(s) | Expr::Raw(s) => {
            serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
        }
        Expr::Measurement { value, unit } => {
            let s = format!("{}{unit}", format_number(*value));
            serde_json::to_string(&s).unwrap_or_else(|_| "\"0\"".to_string())
        }
        Expr::List(items) => format!(
            "[{}]",
            items
                .iter()
                .map(expr_to_ts_literal)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Map(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{k}: {}", expr_to_ts_literal(v)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        Expr::Spaced(items) => {
            let s = items
                .iter()
                .map(format_css_value)
                .collect::<Vec<_>>()
                .join(" ");
            serde_json::to_string(&s).unwrap_or_else(|_| "\"\"".to_string())
        }
        other => serde_json::to_string(&format_css_value(other)).unwrap_or_else(|_| "\"\"".to_string()),
    }
}

fn collect_trigger_referenced_props(triggers: &[Vec<TriggerAtom>], out: &mut BTreeSet<String>) {
    for combo in triggers {
        for atom in combo {
            match atom {
                TriggerAtom::Compare { left, .. } | TriggerAtom::Reference(left) => {
                    if let Some(head) = left.segments.first() {
                        out.insert(head.clone());
                    }
                }
                _ => {}
            }
        }
    }
}

fn trigger_combos_to_ts_expr(
    triggers: &[Vec<TriggerAtom>],
    non_null_props: &BTreeSet<String>,
) -> String {
    let branches: Vec<String> = triggers
        .iter()
        .filter(|c| !c.is_empty())
        .map(|combo| {
            let parts: Vec<String> = combo
                .iter()
                .filter_map(|atom| match atom {
                    TriggerAtom::Compare { left, op, right } => {
                        let head = left.segments.first()?;
                        let ts_op = match op.as_str() {
                            "==" => "===",
                            "!=" => "!==",
                            other => other,
                        };
                        let rhs = expr_to_ts_literal(right);
                        if left.segments.len() == 1 {
                            Some(format!("_p_{head} {ts_op} {rhs}"))
                        } else {
                            let tail = left.segments[1..].join(".");
                            if non_null_props.contains(head) {
                                Some(format!("_p_{head}.{tail} {ts_op} {rhs}"))
                            } else {
                                Some(format!(
                                    "_p_{head} !== undefined && _p_{head}.{tail} {ts_op} {rhs}"
                                ))
                            }
                        }
                    }
                    TriggerAtom::Reference(path) => {
                        let head = path.segments.first()?;
                        if path.segments.len() == 1 {
                            Some(format!("_p_{head} !== undefined"))
                        } else {
                            let tail = path.segments[1..].join(".");
                            Some(format!(
                                "_p_{head} !== undefined && _p_{head}.{tail} !== undefined"
                            ))
                        }
                    }
                    _ => None,
                })
                .collect();
            if parts.is_empty() {
                "false".to_string()
            } else if parts.len() == 1 {
                parts.into_iter().next().unwrap()
            } else {
                format!("({})", parts.join(" && "))
            }
        })
        .collect();
    if branches.is_empty() {
        "false".to_string()
    } else if branches.len() == 1 {
        branches.into_iter().next().unwrap()
    } else {
        format!("({})", branches.join(" || "))
    }
}

fn wrap_css_var_fmt(expr_ts: &str, fmt: Option<&str>) -> String {
    match fmt {
        Some("len") => format!("_pcLen({expr_ts})"),
        Some("angle") => format!("_pcAngle({expr_ts})"),
        Some("insets") => format!("_pcInsets({expr_ts})"),
        _ => expr_ts.to_string(),
    }
}

fn write_pc_style_ts_types(out: &mut String) {
    out.push_str(
        "export type PcStyle = Readonly<Record<string, string>>;\n\
         export type PcStyleInput = PcStyle | string | false | null | undefined | readonly PcStyleInput[];\n\n",
    );
}

fn write_pc_style_runtime_helper(out: &mut String) {
    out.push_str(
        "export function pcStyle(...inputs: PcStyleInput[]): string {\n\
           const slots: Record<string, string> = {};\n\
           const extra: string[] = [];\n\
           const visit = (item: PcStyleInput): void => {\n\
             if (!item) return;\n\
             if (typeof item === \"string\") {\n\
               if (item.trim()) extra.push(item.trim());\n\
               return;\n\
             }\n\
             if (Array.isArray(item)) {\n\
               for (const sub of item) visit(sub);\n\
               return;\n\
             }\n\
             for (const k of Object.keys(item)) {\n\
               const v = (item as PcStyle)[k];\n\
               if (v) slots[k] = v;\n\
             }\n\
           };\n\
           for (const inp of inputs) visit(inp);\n\
           return [...Object.values(slots), ...extra].join(\" \");\n\
         }\n\n",
    );
}

fn write_base_props_type(
    out: &mut String,
    comp: &LoweredComponent,
    meta: &ComponentReactMeta,
) -> Vec<String> {
    let root_tag = component_root_tag(comp);
    out.push_str(&format!("export type Base{}Props = {{\n", comp.name));
    let mut emitted_keys = BTreeSet::new();
    for (_ns, prop, inferred_ty) in &comp.props {
        if let Some(ref te) = prop.type_expr {
            let ts_ty = type_expr_to_react_ts(te);
            let is_required = !prop.optional && prop.default.is_none();
            let opt = if is_required { "" } else { "?" };
            if emitted_keys.insert(prop.name.clone()) {
                out.push_str(&format!("  {}{opt}: {ts_ty};\n", prop.name));
            }
        } else {
            let is_dynamic_css = comp
                .dynamic_css_vars
                .iter()
                .any(|(pname, _)| pname == &prop.name);
            let ts_ty = if is_dynamic_css {
                "string | number"
            } else {
                match inferred_ty.as_str() {
                    "number" | "angle" => "number",
                    "bool" | "boolean" => "boolean",
                    _ => "string",
                }
            };
            if emitted_keys.insert(prop.name.clone()) {
                out.push_str(&format!("  {}?: {ts_ty};\n", prop.name));
            }
        }
    }
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                // Derived prop-trigger variants and blend-only animation poses are never manual props!
                if comp.derived_variants.contains_key(name)
                    || comp.blend_driven_variants.contains(name)
                {
                    continue;
                }
                if emitted_keys.insert(name.clone()) {
                    out.push_str(&format!("  {name}?: boolean;\n"));
                }
            }
            VariantKind::Exclusive { group, states, .. } => {
                if emitted_keys.insert(group.clone()) {
                    let union = states
                        .iter()
                        .map(|s| format!("\"{s}\""))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    out.push_str(&format!("  {group}?: {union};\n"));
                }
            }
        }
    }
    for slot_name in &meta.slots {
        if slot_name != "children" && emitted_keys.insert(slot_name.clone()) {
            out.push_str(&format!("  {slot_name}?: React.ReactNode;\n"));
        }
    }
    for sig in &comp.signals {
        let mut chars = sig.name.chars();
        let pascal = match chars.next() {
            None => String::new(),
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        };
        let cb_name = format!("on{pascal}");
        if emitted_keys.insert(cb_name.clone()) {
            let params_s: Vec<String> = sig
                .params
                .iter()
                .map(|p| {
                    let ts_ty = p
                        .type_expr
                        .as_ref()
                        .map(type_expr_to_react_ts)
                        .unwrap_or_else(|| match p.param_type.as_str() {
                            "number" | "i64" | "f64" | "u64" => "number".to_string(),
                            "bool" | "boolean" => "boolean".to_string(),
                            _ => "string".to_string(),
                        });
                    format!("{}: {ts_ty}", p.name)
                })
                .collect();
            out.push_str(&format!("  {cb_name}?: ({}) => void;\n", params_s.join(", ")));
        }
        let dis_name = format!("{}Disabled", sig.name);
        if emitted_keys.insert(dis_name.clone()) {
            out.push_str(&format!("  {dis_name}?: boolean;\n"));
        }
    }
    for (node_name, kind) in &meta.named_nodes {
        if emitted_keys.insert(node_name.clone()) {
            match kind {
                NamedTargetKind::HtmlTag(tag) => {
                    let attr_ty = html_attr_type_for_tag(tag);
                    let ref_ty = html_ref_type_for_tag(tag);
                    out.push_str(&format!(
                        "  {node_name}?: {{ as?: React.ElementType; className?: string; [dataAttr: `data-${{string}}`]: string | number | boolean | undefined }} & {attr_ty} & {ref_ty};\n"
                    ));
                }
                NamedTargetKind::ComponentRef(comp_name) => {
                    out.push_str(&format!(
                        "  {node_name}?: {{ as?: React.ElementType; className?: string }} & Partial<React.ComponentProps<typeof {comp_name}>>;\n"
                    ));
                }
            }
        }
    }
    out.push_str("  className?: string;\n");
    out.push_str("  style?: React.CSSProperties;\n");
    out.push_str("  pcStyle?: PcStyleInput;\n");
    out.push_str("  $$scopeClassName?: string;\n");
    out.push_str("  children?: React.ReactNode;\n");
    if matches!(comp.root, HtmlNode::MountedTarget { .. }) {
        out.push_str("  onSurfaceEvent?: (event: string, detail?: unknown) => void;\n");
        emitted_keys.insert("onSurfaceEvent".to_string());
    }
    for k in ["className", "style", "pcStyle", "$$scopeClassName", "children"] {
        emitted_keys.insert(k.to_string());
    }
    if let Some(tag) = root_tag {
        let attr_ty = html_attr_type_for_tag(tag);
        let omit_union = emitted_keys
            .iter()
            .map(|k| serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")))
            .collect::<Vec<_>>()
            .join(" | ");
        out.push_str(&format!(
            "}} & Omit<{attr_ty}, {omit_union}> & {{ [dataAttr: `data-${{string}}`]: string | number | boolean | undefined }};\n\n"
        ));
    } else {
        out.push_str("};\n\n");
    }
    emitted_keys.into_iter().collect()
}

/// One-way React/TSX codegen from a lowered [`HtmlCssOutput`] using default [`MountCodegen`].
pub fn emit_react_tsx(output: &HtmlCssOutput, css_import_path: &str) -> String {
    emit_react_tsx_with_options(output, css_import_path, &ReactCodegenOptions::default())
}

/// One-way React/TSX codegen with custom cross-target [`MountCodegen`].
pub fn emit_react_tsx_with(
    output: &HtmlCssOutput,
    css_import_path: &str,
    mount: &MountCodegen,
) -> String {
    emit_react_tsx_with_options(
        output,
        css_import_path,
        &ReactCodegenOptions {
            mount: mount.clone(),
            ..ReactCodegenOptions::default()
        },
    )
}

fn collect_children_import_namespaces(
    children: &[HtmlNode],
    include_slot_fallbacks: bool,
    out: &mut BTreeSet<String>,
) {
    let mut slot_depth = 0usize;
    for ch in children {
        match ch {
            HtmlNode::SlotStart { .. } => slot_depth += 1,
            HtmlNode::SlotEnd { .. } => slot_depth = slot_depth.saturating_sub(1),
            other => {
                if slot_depth == 0 || include_slot_fallbacks {
                    collect_used_import_namespaces(other, include_slot_fallbacks, out);
                }
            }
        }
    }
}

fn collect_used_import_namespaces(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    out: &mut BTreeSet<String>,
) {
    match node {
        HtmlNode::Element {
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                if let Some(ns) = &call.import_namespace {
                    out.insert(ns.clone());
                }
                for nodes in call.slots.values() {
                    collect_children_import_namespaces(nodes, include_slot_fallbacks, out);
                }
                return;
            }
            collect_children_import_namespaces(children, include_slot_fallbacks, out);
        }
        HtmlNode::MountedTarget { children, .. } => {
            collect_children_import_namespaces(children, include_slot_fallbacks, out);
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

fn prune_shadowed_named_nodes(comp: &LoweredComponent, meta: &mut ComponentReactMeta) {
    let mut reserved: BTreeSet<String> = [
        "className".to_string(),
        "style".to_string(),
        "children".to_string(),
        "pcStyle".to_string(),
        "$$scopeClassName".to_string(),
    ]
    .into_iter()
    .collect();
    for (_ns, prop, _ty) in &comp.props {
        reserved.insert(prop.name.clone());
    }
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                reserved.insert(name.clone());
            }
            VariantKind::Exclusive { group, .. } => {
                reserved.insert(group.clone());
            }
        }
    }
    for slot_name in &meta.slots {
        reserved.insert(slot_name.clone());
    }
    meta.named_nodes.retain(|name, _| !reserved.contains(name));
}

fn collect_mounted_targets_rec(node: &HtmlNode, out: &mut Vec<(String, String, String)>) {
    match node {
        HtmlNode::MountedTarget {
            target,
            source_file,
            component_name,
            children,
            ..
        } => {
            out.push((target.clone(), source_file.clone(), component_name.clone()));
            for ch in children {
                collect_mounted_targets_rec(ch, out);
            }
        }
        HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_mounted_targets_rec(ch, out);
            }
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

fn mount_bundle_stem(source_file: &str, component_name: &str) -> String {
    let raw = std::path::Path::new(source_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(component_name);
    let stem: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = stem.trim_matches(|c| c == '.' || c == '-');
    if trimmed.is_empty() {
        "mount".to_string()
    } else {
        trimmed.to_string()
    }
}

fn mount_src_ident(source_file: &str, component_name: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in format!("{source_file}::{component_name}").as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("_mount_src_{h:08x}")
}

fn format_binding_jsx_value(binding: &BindingSource, as_css_var: bool) -> String {
    match binding {
        BindingSource::Literal { value } => {
            serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
        }
        BindingSource::Token { id, fallback } => {
            if as_css_var {
                let css_var = format!("--{}", sanitize_css_var(id));
                let expr = format!("var({css_var})");
                serde_json::to_string(&expr).unwrap_or_else(|_| "\"\"".to_string())
            } else {
                serde_json::to_string(fallback).unwrap_or_else(|_| "null".to_string())
            }
        }
        BindingSource::HostProp { prop, fallback } => {
            let fb = serde_json::to_string(fallback).unwrap_or_else(|_| "undefined".to_string());
            format!("props.{prop} ?? {fb}")
        }
    }
}

fn format_jsx_obj(entries: &[(String, String)]) -> String {
    let inner = entries
        .iter()
        .map(|(k, v)| {
            let key = serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\""));
            format!("{key}: {v}")
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{{ {inner} }}")
}

/// Full self-hosting React/TSX codegen supporting `Base<Comp>Props`, named-element & composed-component
/// prop threading, polymorphic `as`, `$$scopeClassName`, named slots, prop-bound dynamic attributes,
/// dynamic `--pc-*` CSS vars, and inversion-of-control `script(target: "react")` controller HOCs.
pub fn emit_react_tsx_with_options(
    output: &HtmlCssOutput,
    css_import_path: &str,
    opts: &ReactCodegenOptions,
) -> String {
    let mut out = String::new();
    if !output.components.is_empty() {
        out.push_str("import React from \"react\";\n");
    }
    let mut mounted_refs = Vec::new();
    for comp in &output.components {
        collect_mounted_targets_rec(&comp.root, &mut mounted_refs);
    }
    let mut emitted_mount_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (target, _, _) in &mounted_refs {
        let mc = opts.mount.resolve_for_target(target);
        emitted_mount_imports
            .entry(mc.react_import.clone())
            .or_default()
            .insert(mc.react_component.clone());
    }
    for (imp_path, names) in &emitted_mount_imports {
        let joined = names.iter().cloned().collect::<Vec<_>>().join(", ");
        out.push_str(&format!("import {{ {joined} }} from \"{imp_path}\";\n"));
    }
    let mut emitted_bundle_srcs = BTreeSet::new();
    let mut emitted_esm_engines = BTreeSet::new();
    for (target, source_file, component_name) in &mounted_refs {
        let mc = opts.mount.resolve_for_target(target);
        if let Some(ref ext) = mc.bundle_extension {
            let ident = mount_src_ident(source_file, component_name);
            if emitted_bundle_srcs.insert(ident.clone()) {
                let stem = mount_bundle_stem(source_file, component_name);
                out.push_str(&format!(
                    "const {ident} = new URL(\"./{stem}{ext}\", import.meta.url).href;\n"
                ));
            }
        } else if let Some(ref esm_path) = mc.esm_module_import {
            let ident = mount_src_ident(source_file, component_name);
            if emitted_esm_engines.insert(ident.clone()) {
                let safe_path =
                    serde_json::to_string(esm_path).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!("import {ident} from {safe_path};\n"));
            }
        }
    }

    // Deduplicated React controller script imports
    let mut script_aliases: BTreeMap<String, String> = BTreeMap::new();
    for comp in &output.components {
        if let Some(script) = react_script_for_component(comp) {
            let import_path = strip_ts_ext(&script.src).to_string();
            let next_idx = script_aliases.len();
            let alias = script_aliases
                .entry(import_path.clone())
                .or_insert_with(|| format!("_script_{next_idx}"))
                .clone();
            if next_idx == script_aliases.len() - 1 {
                let safe_path =
                    serde_json::to_string(&import_path).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!("import * as {alias} from {safe_path};\n"));
            }
        }
    }

    if output.external_token_imports {
        let mut emitted_token_css = BTreeSet::new();
        for imp in &output.imports {
            if imp.has_tokens {
                let tok_css = imp
                    .css_import
                    .clone()
                    .or_else(|| imp.path.ends_with(".pc").then(|| format!("{}.css", imp.path)));
                if let Some(tok_css) = tok_css {
                    if emitted_token_css.insert(tok_css.clone()) {
                        out.push_str(&format!("import \"{tok_css}\";\n"));
                    }
                }
            }
        }
    }

    if !css_import_path.is_empty()
        && (!output.components.is_empty()
            || !output.public_tokens.is_empty()
            || !output.public_styles.is_empty())
    {
        out.push_str(&format!("import \"{css_import_path}\";\n"));
    }

    // Emit cross-file `.pc` component module imports only when referenced by JSX calls,
    // and `import type * as ns` for type-only `.pc` imports!
    let ext_imports = ExternalImportTable::from_output(output, opts.slot_fallbacks_at_runtime);
    ext_imports.emit_imports(&mut out, false, None);

    let mut used_namespaces = BTreeSet::new();
    for comp in &output.components {
        collect_used_import_namespaces(&comp.root, opts.slot_fallbacks_at_runtime, &mut used_namespaces);
    }
    let ts_usage = collect_output_ts_type_usage(output);
    let mut emitted_pc_imports = BTreeSet::new();
    let rel_pc_ext = opts.relative_pc_import_ext.as_deref().unwrap_or(".tsx");
    for imp in &output.imports {
        let tsx_imp = if let Some(ref pkg_imp) = imp.react_import {
            pkg_imp.clone()
        } else if imp.path.ends_with(".pc") {
            format!("{}{rel_pc_ext}", imp.path)
        } else {
            imp.path.clone()
        };
        if imp.has_html_components && used_namespaces.contains(&imp.namespace) {
            if emitted_pc_imports.insert(imp.namespace.clone()) {
                out.push_str(&format!("import * as {} from \"{tsx_imp}\";\n", imp.namespace));
            }
        } else if imp.has_public_types && ts_usage.used_namespaces.contains(&imp.namespace) {
            if emitted_pc_imports.insert(imp.namespace.clone()) {
                out.push_str(&format!(
                    "import type * as {} from \"{tsx_imp}\";\n",
                    imp.namespace
                ));
            }
        }
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }

    // Emit TypeScript-lite `export type` aliases & shared `PcLength`/`PcAngle`/`PcInsets` aliases
    write_ts_type_decls(&mut out, output, &ts_usage);

    // Emit tiny on-demand runtime CSS formatting helpers ONLY when referenced by dynamic CSS vars
    let need_len_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "len" || f == "insets"));
    let need_angle_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "angle"));
    let need_insets_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "insets"));
    let mut wrote_helpers = false;
    if need_len_helper {
        out.push_str("const _pcLen = (v: PcLength): string => (typeof v === \"number\" ? `${v}px` : v);\n");
        wrote_helpers = true;
    }
    if need_angle_helper {
        out.push_str("const _pcAngle = (v: PcAngle): string => (typeof v === \"number\" ? `${v}deg` : v);\n");
        wrote_helpers = true;
    }
    if need_insets_helper {
        out.push_str(
            "const _pcInsets = (v: PcInsets): string => (typeof v === \"object\" && v !== null ? `${_pcLen(v.top)} ${_pcLen(v.right)} ${_pcLen(v.bottom)} ${_pcLen(v.left)}` : _pcLen(v));\n",
        );
        wrote_helpers = true;
    }
    if wrote_helpers {
        out.push('\n');
    }

    // Emit `PcStyle` / `pcStyle(...)` helper when exporting `public style`s or React components
    if !output.public_styles.is_empty() || !output.components.is_empty() {
        write_pc_style_ts_types(&mut out);
        write_pc_style_runtime_helper(&mut out);
    }

    // Export public design tokens as CSS variable references (matching original Paperclip)
    if !output.public_tokens.is_empty() {
        for (name, css_var) in &output.public_tokens {
            out.push_str(&format!("export const {name} = \"var({css_var})\";\n"));
        }
        out.push('\n');
    }

    // Export public styles as deterministic atomic `PcStyle` handles (composable via `pcStyle(...)`)
    if !output.public_styles.is_empty() {
        for es in &output.public_styles {
            let entries: Vec<String> = es
                .entries
                .iter()
                .map(|(k, cls)| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")),
                        serde_json::to_string(cls).unwrap_or_else(|_| format!("\"{cls}\""))
                    )
                })
                .collect();
            out.push_str(&format!(
                "export const {}: PcStyle = {{ {} }};\n",
                es.name,
                entries.join(", ")
            ));
        }
        out.push('\n');
    }

    let metas: Vec<ComponentReactMeta> = output
        .components
        .iter()
        .map(|comp| {
            let mut m = ComponentReactMeta::default();
            collect_component_react_meta(
                &comp.root,
                opts.slot_fallbacks_at_runtime,
                &ext_imports,
                &mut m,
            );
            prune_shadowed_named_nodes(comp, &mut m);
            m.signal_forwards = comp.signal_forwards.clone();
            m.signal_names = comp.signals.iter().map(|s| s.name.clone()).collect();
            for sig in &comp.signals {
                let param_tys: Vec<String> = sig
                    .params
                    .iter()
                    .map(|p| {
                        p.type_expr
                            .as_ref()
                            .map(type_expr_to_react_ts)
                            .unwrap_or_else(|| match p.param_type.as_str() {
                                "number" | "i64" | "f64" | "u64" => "number".to_string(),
                                "bool" | "boolean" => "boolean".to_string(),
                                _ => "string".to_string(),
                            })
                    })
                    .collect();
                m.signal_params.insert(sig.name.clone(), param_tys);
                m.signal_param_names.insert(
                    sig.name.clone(),
                    sig.params.iter().map(|p| p.name.clone()).collect(),
                );
            }
            m
        })
        .collect();

    let mut comps_out = String::new();
    for (comp, meta) in output.components.iter().zip(metas.iter()) {
        let own_prop_keys = write_base_props_type(&mut comps_out, comp, meta);
        let root_el_ty = component_root_tag(comp)
            .map(html_element_type_for_tag)
            .unwrap_or("HTMLElement");

        let react_script = react_script_for_component(comp);
        let export_kw = if comp.is_public { "export " } else { "" };

        let root_uses_ref_and_classes = !matches!(
            &comp.root,
            HtmlNode::Element {
                react_instance: Some(_),
                ..
            }
        );
        let ref_param = if root_uses_ref_and_classes { "ref" } else { "_ref" };
        let mut comp_body = String::new();
        let out_prev = &mut comp_body;

        // Polymorphic tag locals for named elements
        let mut emitted_tag_locals = BTreeSet::new();
        for (node_name, kind) in &meta.named_nodes {
            if let NamedTargetKind::HtmlTag(tag) = kind {
                if emitted_tag_locals.insert(node_name.clone()) {
                    let var_ident = format!("_{}Tag", sanitize_ident(node_name));
                    out_prev.push_str(&format!(
                        "  const {var_ident} = (props.{node_name}?.as ?? \"{tag}\") as React.ElementType;\n"
                    ));
                }
            }
        }

        let root_named = match &comp.root {
            HtmlNode::Element { name, .. } => name
                .as_deref()
                .filter(|n| meta.named_nodes.contains_key(*n)),
            _ => None,
        };

        // Local resolved bindings for props referenced by derived triggers or member-path CSS vars
        let mut needed_local_props = BTreeSet::new();
        for triggers in comp.derived_variants.values() {
            collect_trigger_referenced_props(triggers, &mut needed_local_props);
        }
        for triggers in comp.dynamic_var_guards.values() {
            collect_trigger_referenced_props(triggers, &mut needed_local_props);
        }
        for (prop_path, _) in &comp.dynamic_css_vars {
            if let Some((head, _)) = prop_path.split_once('.') {
                needed_local_props.insert(head.to_string());
            }
        }
        let mut non_null_local_props = BTreeSet::new();
        for pname in &needed_local_props {
            let pdecl = comp
                .props
                .iter()
                .find(|(_, p, _)| p.name == *pname)
                .map(|(_, p, _)| p);
            let ts_ann = pdecl
                .and_then(|p| p.type_expr.as_ref())
                .map(type_expr_to_react_ts);
            if let Some(def_expr) = comp.resolved_prop_defaults.get(pname) {
                non_null_local_props.insert(pname.clone());
                let def_lit = expr_to_ts_literal(def_expr);
                if let Some(ty_str) = ts_ann {
                    out_prev.push_str(&format!(
                        "  const _p_{pname}: {ty_str} = props.{pname} ?? {def_lit};\n"
                    ));
                } else {
                    out_prev.push_str(&format!("  const _p_{pname} = props.{pname} ?? {def_lit};\n"));
                }
            } else {
                if pdecl.is_some_and(|p| !p.optional && p.type_expr.is_some()) {
                    non_null_local_props.insert(pname.clone());
                }
                out_prev.push_str(&format!("  const _p_{pname} = props.{pname};\n"));
            }
        }
        for (vname, triggers) in &comp.derived_variants {
            let cond = trigger_combos_to_ts_expr(triggers, &non_null_local_props);
            out_prev.push_str(&format!("  const _v_{} = {cond};\n", sanitize_ident(vname)));
        }

        if root_uses_ref_and_classes {
            out_prev.push_str(&format!("  const rootClasses = [\"{}\"", comp.root_class));
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        if comp.blend_driven_variants.contains(name) {
                            continue;
                        }
                        if comp.derived_variants.contains_key(name) {
                            let s = sanitize_ident(name);
                            out_prev.push_str(&format!(", _v_{s} ? \"v-{s}\" : \"\""));
                        } else {
                            out_prev.push_str(&format!(
                                ", props.{name} ? \"v-{}\" : \"\"",
                                sanitize_ident(name)
                            ));
                        }
                    }
                    VariantKind::Exclusive { group, initial, .. } => {
                        out_prev.push_str(&format!(", `v-${{props.{group} ?? \"{initial}\"}}`"));
                    }
                }
            }
            out_prev.push_str(", props.$$scopeClassName, props.pcStyle ? pcStyle(props.pcStyle) : \"\"");
            if let Some(rn) = root_named {
                out_prev.push_str(&format!(", props.{rn}?.className"));
            }
            out_prev.push_str(", props.className].filter(Boolean).join(\" \");\n");
        }

        if !comp.dynamic_css_vars.is_empty() {
            out_prev.push_str("  const rootStyle = {\n");
            for (prop_path, css_var) in &comp.dynamic_css_vars {
                let fmt = comp.dynamic_var_formats.get(prop_path).map(String::as_str);
                if let Some((head, tail)) = prop_path.split_once('.') {
                    let access = format!("_p_{head}.{tail}");
                    let val_expr = wrap_css_var_fmt(&access, fmt);
                    if let Some(guard_triggers) = comp.dynamic_var_guards.get(prop_path) {
                        let guard_ts =
                            trigger_combos_to_ts_expr(guard_triggers, &non_null_local_props);
                        let wrapped_guard =
                            if guard_triggers.len() > 1 && !guard_ts.starts_with('(') {
                                format!("({guard_ts})")
                            } else {
                                guard_ts
                            };
                        out_prev.push_str(&format!(
                            "    ...({wrapped_guard} && {access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    } else if non_null_local_props.contains(head) {
                        out_prev.push_str(&format!(
                            "    ...({access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    } else {
                        out_prev.push_str(&format!(
                            "    ...(_p_{head} !== undefined && {access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    }
                } else {
                    let access = format!("props.{prop_path}");
                    let val_expr = wrap_css_var_fmt(&access, fmt);
                    out_prev.push_str(&format!(
                        "    ...({access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                    ));
                }
            }
            if let Some(rn) = root_named {
                out_prev.push_str(&format!("    ...props.{rn}?.style,\n"));
            }
            out_prev.push_str("    ...props.style,\n  } as React.CSSProperties;\n");
        }

        let required_props: BTreeSet<String> = comp
            .props
            .iter()
            .filter(|(_, p, _)| p.type_expr.is_some() && !p.optional && p.default.is_none())
            .map(|(_, p, _)| p.name.clone())
            .collect();

        out_prev.push_str("  return (\n");
        write_jsx_node(
            out_prev,
            &comp.root,
            2,
            true,
            !comp.dynamic_css_vars.is_empty(),
            &own_prop_keys,
            &meta,
            &required_props,
            &comp.name,
            opts,
            &ext_imports,
        );
        let props_param = if comp_body.contains("props.") || comp_body.contains("props ") || comp_body.contains("(props)") {
            "props"
        } else {
            "_props"
        };
        comps_out.push_str(&format!(
            "const _{} = React.forwardRef<{root_el_ty}, Base{}Props>(function _{}({props_param}, {ref_param}) {{\n",
            comp.name, comp.name, comp.name
        ));
        comps_out.push_str(&comp_body);
        comps_out.push_str("  );\n});\n\n");

        if let Some(script) = react_script {
            let import_path = strip_ts_ext(&script.src);
            let alias = script_aliases
                .get(import_path)
                .map(String::as_str)
                .unwrap_or("_script_0");
            let fn_name = script.name.as_deref().unwrap_or(&comp.name);
            let member_access = if is_safe_js_ident(fn_name) {
                format!("{alias}.{fn_name}")
            } else {
                let key = serde_json::to_string(fn_name).unwrap_or_else(|_| "\"default\"".to_string());
                format!("{alias}[{key}]")
            };
            comps_out.push_str(&format!(
                "{export_kw}const {} = React.memo({member_access}(_{}));\n",
                comp.name, comp.name
            ));
            comps_out.push_str(&format!(
                "export type {}Props = React.ComponentProps<typeof {}>;\n\n",
                comp.name, comp.name
            ));
        } else {
            comps_out.push_str(&format!(
                "export type {}Props = Base{}Props;\n",
                comp.name, comp.name
            ));
            comps_out.push_str(&format!(
                "{export_kw}const {} = React.memo(_{});\n",
                comp.name, comp.name
            ));
        }
        if opts.dev_provenance_file.is_some() && !comp.variants.is_empty() {
            let mut flags: Vec<String> = Vec::new();
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        if !comp.blend_driven_variants.contains(name)
                            && !comp.derived_variants.contains_key(name)
                        {
                            flags.push(name.clone());
                        }
                    }
                    VariantKind::Exclusive { group, states, .. } => {
                        groups.push((group.clone(), states.clone()));
                    }
                }
            }
            if !flags.is_empty() || !groups.is_empty() {
                let flags_json = serde_json::to_string(&flags).unwrap_or_else(|_| "[]".to_string());
                let groups_map: std::collections::BTreeMap<String, Vec<String>> =
                    groups.into_iter().collect();
                let groups_json =
                    serde_json::to_string(&groups_map).unwrap_or_else(|_| "{}".to_string());
                comps_out.push_str(&format!(
                    "Object.assign({}, {{ __dwVariants: {{ flags: {flags_json}, groups: {groups_json} }} }});\n",
                    comp.name
                ));
            }
        }
        comps_out.push('\n');
    }

    if comps_out.contains("_omit(") {
        out.push_str(
            "function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {\n\
               if (!obj) return {};\n\
               const next: Record<string, unknown> = {};\n\
               for (const key of Object.keys(obj)) {\n\
                 if (!keys.includes(key)) next[key] = obj[key];\n\
               }\n\
               return next;\n\
             }\n\n",
        );
    }
    out.push_str(&comps_out);

    out
}

/// Emit standalone `.d.ts` TypeScript declarations for a lowered [`HtmlCssOutput`].
pub fn emit_react_dts(output: &HtmlCssOutput) -> String {
    emit_react_dts_with_import_ext(output, None)
}

/// Emit standalone `.d.ts` TypeScript declarations with an optional extension suffix for relative
/// `.pc` type imports (e.g. `Some(".js")` for published ESM packages).
pub fn emit_react_dts_with_import_ext(
    output: &HtmlCssOutput,
    relative_pc_import_ext: Option<&str>,
) -> String {
    let mut out = String::new();
    if !output.components.is_empty() {
        out.push_str("import type React from \"react\";\n");
    }
    let ts_usage = collect_output_ts_type_usage(output);
    let ext_imports = ExternalImportTable::from_output(output, false);
    let mut comp_metas: Vec<(&LoweredComponent, ComponentReactMeta)> =
        Vec::with_capacity(output.components.len());
    let mut referenced_comp_namespaces: BTreeSet<String> = BTreeSet::new();
    let mut referenced_ext_locals: BTreeSet<String> = BTreeSet::new();
    for comp in &output.components {
        let mut meta = ComponentReactMeta::default();
        collect_component_react_meta(&comp.root, false, &ext_imports, &mut meta);
        prune_shadowed_named_nodes(comp, &mut meta);
        for kind in meta.named_nodes.values() {
            if let NamedTargetKind::ComponentRef(cref) = kind {
                if let Some((ns, _)) = cref.split_once('.') {
                    referenced_comp_namespaces.insert(ns.to_string());
                } else {
                    referenced_ext_locals.insert(cref.clone());
                }
            }
        }
        comp_metas.push((comp, meta));
    }
    ext_imports.emit_imports(&mut out, true, Some(&referenced_ext_locals));
    for imp in &output.imports {
        let needs_types = imp.has_public_types && ts_usage.used_namespaces.contains(&imp.namespace);
        let needs_comps =
            imp.has_html_components && referenced_comp_namespaces.contains(&imp.namespace);
        if needs_types || needs_comps {
            let dts_imp = if let Some(ref pkg_imp) = imp.react_import {
                pkg_imp.clone()
            } else if let Some(ext) = relative_pc_import_ext {
                if imp.path.ends_with(".pc") {
                    format!("{}{ext}", imp.path)
                } else {
                    imp.path.clone()
                }
            } else {
                imp.path.clone()
            };
            out.push_str(&format!(
                "import type * as {} from \"{dts_imp}\";\n",
                imp.namespace
            ));
        }
    }
    let mut script_aliases: BTreeMap<String, String> = BTreeMap::new();
    for comp in &output.components {
        for script in &comp.scripts {
            let is_react = script.target.is_empty()
                || script.target.eq_ignore_ascii_case("react")
                || script.target.eq_ignore_ascii_case("tsx");
            if is_react && !script.src.is_empty() {
                let import_path = strip_ts_ext(&script.src).to_string();
                let next_idx = script_aliases.len();
                script_aliases
                    .entry(import_path)
                    .or_insert_with(|| format!("_script_{next_idx}"));
            }
        }
    }
    for (import_path, alias) in &script_aliases {
        let escaped = serde_json::to_string(import_path).unwrap_or_else(|_| "\"\"".to_string());
        out.push_str(&format!("import type * as {alias} from {escaped};\n"));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    write_ts_type_decls(&mut out, output, &ts_usage);
    if !output.public_styles.is_empty() || !output.components.is_empty() {
        write_pc_style_ts_types(&mut out);
        out.push_str("export declare function pcStyle(...inputs: PcStyleInput[]): string;\n\n");
    }
    if !output.public_tokens.is_empty() {
        for (name, _) in &output.public_tokens {
            out.push_str(&format!("export declare const {name}: string;\n"));
        }
        out.push('\n');
    }
    if !output.public_styles.is_empty() {
        for es in &output.public_styles {
            out.push_str(&format!("export declare const {}: PcStyle;\n", es.name));
        }
        out.push('\n');
    }
    for (comp, meta) in &comp_metas {
        write_base_props_type(&mut out, comp, meta);
        let root_el_ty = component_root_tag(comp)
            .map(html_element_type_for_tag)
            .unwrap_or("HTMLElement");
        let react_script = comp.scripts.iter().find(|s| {
            !s.src.is_empty()
                && (s.target.is_empty()
                    || s.target.eq_ignore_ascii_case("react")
                    || s.target.eq_ignore_ascii_case("tsx"))
        });
        if comp.is_public {
            if let Some(script) = react_script {
                let import_path = strip_ts_ext(&script.src);
                let alias = script_aliases
                    .get(import_path)
                    .map(String::as_str)
                    .unwrap_or("_script_0");
                let fn_name = script.name.as_deref().unwrap_or(&comp.name);
                let member_access = if is_safe_js_ident(fn_name) {
                    format!("{alias}.{fn_name}")
                } else {
                    let key =
                        serde_json::to_string(fn_name).unwrap_or_else(|_| "\"default\"".to_string());
                    format!("{alias}[{key}]")
                };
                out.push_str(&format!(
                    "export declare const {}: ReturnType<typeof {member_access}>;\n",
                    comp.name
                ));
                out.push_str(&format!(
                    "export type {}Props = React.ComponentProps<typeof {}>;\n\n",
                    comp.name, comp.name
                ));
            } else {
                out.push_str(&format!(
                    "export type {}Props = Base{}Props;\n",
                    comp.name, comp.name
                ));
                out.push_str(&format!(
                    "export declare const {}: React.ComponentType<Base{}Props & React.RefAttributes<{root_el_ty}>>;\n\n",
                    comp.name, comp.name
                ));
            }
        }
    }
    out
}

fn build_react_part_overrides(
    graph: &PcGraph,
    caller_file: &str,
    token_prefix: Option<&str>,
    resolved: &paperclip::ResolvedInstanceOverrides,
) -> BTreeMap<String, ReactPartOverride> {
    let mut out = BTreeMap::new();
    for (field_name, node_ov) in &resolved.elements {
        let mut part = ReactPartOverride::default();
        for (k, v) in &node_ov.attrs {
            part.attrs.insert(
                k.clone(),
                resolve_expr_preserving_token_vars(graph, caller_file, v, token_prefix),
            );
        }
        if let Some(ref txt) = node_ov.text {
            part.text = Some(resolve_expr_preserving_token_vars(
                graph,
                caller_file,
                txt,
                token_prefix,
            ));
        }
        for vname in &node_ov.variants {
            let cls = format!("v-{}", sanitize_ident(vname));
            if !part.class_names.contains(&cls) {
                part.class_names.push(cls);
            }
        }
        if !part.is_empty() {
            out.insert(field_name.clone(), part);
        }
    }
    for (field_name, child_ov) in &resolved.children {
        let mut part = ReactPartOverride::default();
        for (k, v) in &child_ov.direct.attrs {
            part.attrs.insert(
                k.clone(),
                resolve_expr_preserving_token_vars(graph, caller_file, v, token_prefix),
            );
        }
        if let Some(ref txt) = child_ov.direct.text {
            part.text = Some(resolve_expr_preserving_token_vars(
                graph,
                caller_file,
                txt,
                token_prefix,
            ));
        }
        if !child_ov.direct.variants.is_empty() {
            if let Some((_, child_comp)) = graph.resolve_component(
                &child_ov.target_file,
                None,
                &child_ov.target_component,
            ) {
                let acts =
                    paperclip::resolve_variant_activations(child_comp, &child_ov.direct.variants);
                part.bool_variants = acts.bool_variants;
                part.exclusive_variants = acts.exclusive_variants;
                for raw in acts.raw_variants {
                    let cls = format!("v-{}", sanitize_ident(&raw));
                    if !part.class_names.contains(&cls) {
                        part.class_names.push(cls);
                    }
                }
            } else {
                for raw in &child_ov.direct.variants {
                    let cls = format!("v-{}", sanitize_ident(raw));
                    if !part.class_names.contains(&cls) {
                        part.class_names.push(cls);
                    }
                }
            }
        }
        part.nested =
            build_react_part_overrides(graph, caller_file, token_prefix, &child_ov.nested);
        if !part.is_empty() {
            out.insert(field_name.clone(), part);
        }
    }
    out
}

fn ts_object_key(key: &str) -> String {
    let valid_ident = !key.is_empty()
        && key
            .chars()
            .enumerate()
            .all(|(i, c)| c == '_' || c == '$' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit()));
    if valid_ident {
        key.to_string()
    } else {
        serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
    }
}

fn react_part_override_to_ts(part: &ReactPartOverride) -> String {
    let mut entries = Vec::new();
    for (k, v) in &part.attrs {
        entries.push(format!("{}: {}", ts_object_key(k), expr_to_ts_literal(v)));
    }
    for (vn, on) in &part.bool_variants {
        entries.push(format!("{}: {on}", ts_object_key(vn)));
    }
    for (grp, st) in &part.exclusive_variants {
        let lit = serde_json::to_string(st).unwrap_or_else(|_| format!("\"{st}\""));
        entries.push(format!("{}: {lit}", ts_object_key(grp)));
    }
    if !part.class_names.is_empty() {
        let cls = serde_json::to_string(&part.class_names.join(" "))
            .unwrap_or_else(|_| "\"\"".to_string());
        entries.push(format!("className: {cls}"));
    }
    if let Some(ref txt) = part.text {
        entries.push(format!("children: {}", expr_to_ts_literal(txt)));
    }
    for (sub_name, sub_ov) in &part.nested {
        if !sub_ov.is_empty() {
            entries.push(format!(
                "{}: {}",
                ts_object_key(sub_name),
                react_part_override_to_ts(sub_ov)
            ));
        }
    }
    format!("{{ {} }}", entries.join(", "))
}

fn collect_descendant_source_ids(nodes: &[HtmlNode], out: &mut BTreeSet<String>) {
    for node in nodes {
        match node {
            HtmlNode::Element {
                source_id,
                react_instance,
                children,
                ..
            } => {
                if !source_id.is_empty() {
                    out.insert(source_id.clone());
                }
                if let Some(call) = react_instance {
                    for slot_nodes in call.slots.values() {
                        collect_descendant_source_ids(slot_nodes, out);
                    }
                }
                collect_descendant_source_ids(children, out);
            }
            HtmlNode::Text { source_id, .. } => {
                if !source_id.is_empty() {
                    out.insert(source_id.clone());
                }
            }
            HtmlNode::SlotStart { source_id, .. } => {
                if let Some(id) = source_id {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

fn pascal_signal_ident(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// Returns a direct JS expression (without JSX Fragment wrapping `<>...</>`) when a named slot's
/// body is a single unstyled text node or a single forwarded slot. Preserves `typeof value === "string"`
/// for external components like Prism `Item.label` / `Item.description` that detect plain strings
/// for single-line ellipsis truncation.
fn direct_slot_prop_expr(
    slot_nodes: &[HtmlNode],
    required_props: &BTreeSet<String>,
    opts: &ReactCodegenOptions,
) -> Option<String> {
    match slot_nodes {
        [HtmlNode::Text {
            value,
            prop_name,
            class_name: None,
            ..
        }] => {
            if let Some(pname) = prop_name {
                if required_props.contains(pname) {
                    Some(format!("props.{pname}"))
                } else {
                    let def_json =
                        serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
                    Some(format!("props.{pname} ?? {def_json}"))
                }
            } else {
                Some(serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string()))
            }
        }
        [HtmlNode::SlotStart { name, .. }, HtmlNode::SlotEnd { .. }] => {
            Some(format!("props.{name}"))
        }
        _ => {
            if let (Some(HtmlNode::SlotStart { name, .. }), Some(HtmlNode::SlotEnd { .. })) =
                (slot_nodes.first(), slot_nodes.last())
            {
                let mut depth = 0usize;
                let mut balanced_to_end = true;
                for (idx, n) in slot_nodes.iter().enumerate() {
                    match n {
                        HtmlNode::SlotStart { .. } => depth += 1,
                        HtmlNode::SlotEnd { .. } => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 && idx + 1 < slot_nodes.len() {
                                balanced_to_end = false;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if balanced_to_end && depth == 0 {
                    let inner = &slot_nodes[1..slot_nodes.len() - 1];
                    if !opts.slot_fallbacks_at_runtime || inner.is_empty() {
                        return Some(format!("props.{name}"));
                    }
                    if let Some(fallback_expr) =
                        direct_slot_prop_expr(inner, required_props, opts)
                    {
                        return Some(format!("props.{name} ?? {fallback_expr}"));
                    }
                }
            }
            None
        }
    }
}

/// Computes the combined De Morgan signal-disabled expression (`props.aDisabled && props.bDisabled`)
/// across all signal forwards on a component call.
fn combined_signal_disabled_expr(fwds: &[paperclip::SignalForward]) -> Option<String> {
    let mut all_dis_props: Vec<String> = Vec::new();
    for f in fwds {
        let dis = format!("props.{}Disabled", f.target);
        if !all_dis_props.contains(&dis) {
            all_dis_props.push(dis);
        }
    }
    if all_dis_props.is_empty() {
        None
    } else {
        Some(all_dis_props.join(" && "))
    }
}

/// Computes per-event `<event>Disabled` gate expressions for internal Paperclip child components.
fn child_event_disabled_gates(fwds: &[paperclip::SignalForward]) -> BTreeMap<String, String> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in fwds {
        let entry = grouped.entry(f.event.clone()).or_default();
        let dis = format!("props.{}Disabled", f.target);
        if !entry.contains(&dis) {
            entry.push(dis);
        }
    }
    grouped
        .into_iter()
        .map(|(ev, dis)| (format!("{ev}Disabled"), dis.join(" && ")))
        .collect()
}

/// Emit `on<Event>={...}` callbacks and auto-disabled props for signal forwards (`on press -> save`)
/// declared on external `script(target: "react")` components (e.g. Prism UI) and internal Paperclip
/// child components.
fn emit_component_signal_forward_props(
    out: &mut String,
    fwds: &[paperclip::SignalForward],
    meta: &ComponentReactMeta,
    explicit_arg_keys: &BTreeSet<&str>,
    external_disabled_prop: Option<&str>,
    forward_child_disabled: bool,
) {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    let mut all_dis_props: Vec<String> = Vec::new();
    for f in fwds {
        let dis = format!("props.{}Disabled", f.target);
        if !all_dis_props.contains(&dis) {
            all_dis_props.push(dis);
        }
        if let Some((_, targets)) = grouped.iter_mut().find(|(ev, _)| ev == &f.event) {
            if !targets.contains(&f.target) {
                targets.push(f.target.clone());
            }
        } else {
            grouped.push((f.event.clone(), vec![f.target.clone()]));
        }
    }

    // Guard every forwarded target independently with `!props.<target>Disabled` so partially
    // disabled multi-signal controls (e.g. `TextField` with `change` enabled and `commit` disabled)
    // and external controls without `isDisabled` (e.g. `Banner.onAction`) never fire disabled signals.
    let guard_callbacks_with_disabled = true;

    for (event, targets) in &grouped {
        let ev_pascal = pascal_signal_ident(event);
        let cb_prop = format!("on{ev_pascal}");
        if !explicit_arg_keys.contains(cb_prop.as_str()) {
            let max_arity = targets
                .iter()
                .map(|t| meta.signal_params.get(t).map_or(0, Vec::len))
                .max()
                .unwrap_or(0);
            if max_arity == 0 {
                let calls: Vec<String> = targets
                    .iter()
                    .map(|t| {
                        let call = format!("props.on{}?.()", pascal_signal_ident(t));
                        if guard_callbacks_with_disabled {
                            format!("if (!props.{t}Disabled) {call}")
                        } else {
                            call
                        }
                    })
                    .collect();
                out.push_str(&format!(" {cb_prop}={{() => {{ {}; }}}}", calls.join("; ")));
            } else {
                let param_names: Vec<String> = (0..max_arity).map(|i| format!("_a{i}")).collect();
                let mut stmts: Vec<String> = Vec::new();
                for t in targets {
                    let t_pascal = pascal_signal_ident(t);
                    let tys = meta.signal_params.get(t).map(Vec::as_slice).unwrap_or(&[]);
                    if tys.is_empty() {
                        let call = format!("props.on{t_pascal}?.()");
                        if guard_callbacks_with_disabled {
                            stmts.push(format!("if (!props.{t}Disabled) {call}"));
                        } else {
                            stmts.push(call);
                        }
                    } else {
                        let mut args: Vec<String> = Vec::new();
                        let mut guards: Vec<String> = Vec::new();
                        if guard_callbacks_with_disabled {
                            guards.push(format!("!props.{t}Disabled"));
                        }
                        for (idx, ty) in tys.iter().enumerate() {
                            let arg_name = format!("_a{idx}");
                            match ty.as_str() {
                                "string" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("String({arg_name})"));
                                }
                                "number" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Number({arg_name})"));
                                }
                                "boolean" => {
                                    args.push(format!("Boolean({arg_name})"));
                                }
                                "string[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, String)"));
                                }
                                "number[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, Number)"));
                                }
                                "boolean[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, Boolean)"));
                                }
                                _ => {
                                    args.push(arg_name);
                                }
                            }
                        }
                        let call_expr = format!("props.on{t_pascal}?.({})", args.join(", "));
                        if guards.is_empty() {
                            stmts.push(call_expr);
                        } else {
                            stmts.push(format!("if ({}) {call_expr}", guards.join(" && ")));
                        }
                    }
                }
                out.push_str(&format!(
                    " {cb_prop}={{({}) => {{ {}; }}}}",
                    param_names.join(", "),
                    stmts.join("; ")
                ));
            }
        }
        if forward_child_disabled {
            let dis_prop_name = format!("{event}Disabled");
            if !explicit_arg_keys.contains(dis_prop_name.as_str()) {
                let ev_dis: Vec<String> = targets
                    .iter()
                    .map(|t| format!("props.{t}Disabled"))
                    .collect();
                out.push_str(&format!(
                    " {dis_prop_name}={{Boolean({})}}",
                    ev_dis.join(" && ")
                ));
            }
        }
    }

    if !forward_child_disabled {
        if let Some(dis_attr) = external_disabled_prop {
            if !explicit_arg_keys.contains(dis_attr) && !all_dis_props.is_empty() {
                out.push_str(&format!(
                    " {dis_attr}={{Boolean({})}}",
                    all_dis_props.join(" && ")
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_jsx_node(
    out: &mut String,
    node: &HtmlNode,
    indent_lvl: usize,
    is_root: bool,
    has_dynamic_vars: bool,
    root_own_keys: &[String],
    meta: &ComponentReactMeta,
    required_props: &BTreeSet<String>,
    comp_name: &str,
    opts: &ReactCodegenOptions,
    ext_imports: &ExternalImportTable,
) {
    let named_nodes = &meta.named_nodes;
    let pad = "  ".repeat(indent_lvl);
    match node {
        HtmlNode::Element {
            source_id,
            tag,
            class_name,
            name,
            attrs,
            attr_props,
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                if let Some(ref ext) = call.external_script {
                    let tag_ref =
                        ext_imports.local_ident(&ext.src, &ext.export_name, ext.is_default);
                    let use_style_wrapper =
                        ext.has_outer_styles && ext.style_mode.as_deref() == Some("wrapper");
                    let prov_mode = ext.provenance_mode.as_deref().unwrap_or("wrapper");
                    let dev_inst_id = opts.dev_provenance_file.as_deref().and_then(|dev_file| {
                        (!dev_file.is_empty() && !source_id.is_empty())
                            .then(|| format!("{}#{}", escape_html(dev_file), escape_html(source_id)))
                    });
                    let use_prov_wrapper = dev_inst_id.is_some() && prov_mode == "wrapper";

                    let mut inner_indent = indent_lvl;
                    let traps_focus_attr = if ext.traps_focus {
                        " data-pc-traps-focus=\"true\""
                    } else {
                        ""
                    };
                    let reveal_attr = ext
                        .reveal_rule
                        .as_ref()
                        .map(|(p, v)| {
                            let mut attr = format!(
                                " data-pc-reveal=\"{}={}\"",
                                escape_html(p),
                                escape_html(v)
                            );
                            if dev_inst_id.is_some() {
                                let mut desc_ids = BTreeSet::new();
                                for slot_nodes in call.slots.values() {
                                    collect_descendant_source_ids(slot_nodes, &mut desc_ids);
                                }
                                collect_descendant_source_ids(children, &mut desc_ids);
                                if !desc_ids.is_empty() {
                                    let joined: Vec<String> =
                                        desc_ids.into_iter().map(|id| escape_html(&id)).collect();
                                    attr.push_str(&format!(
                                        " data-pc-reveal-descendants=\"{}\"",
                                        joined.join(",")
                                    ));
                                }
                            }
                            attr
                        })
                        .unwrap_or_default();
                    if use_prov_wrapper {
                        let inst_attr = dev_inst_id.as_deref().unwrap_or("");
                        out.push_str(&format!(
                            "{pad}<span data-pc-inst=\"{inst_attr}\" data-pc-external=\"{}\"{traps_focus_attr}{reveal_attr} style={{{{ display: \"contents\" }}}}>\n",
                            escape_html(&call.component_name)
                        ));
                        inner_indent += 1;
                    }
                    if use_style_wrapper {
                        let wpad = "  ".repeat(inner_indent);
                        out.push_str(&format!("{wpad}<div className=\"{}\">\n", call.scope_class));
                        inner_indent += 1;
                    }
                    let cpad = "  ".repeat(inner_indent);
                    out.push_str(&format!("{cpad}<{tag_ref}"));
                    if let Some(ref inst_attr) = dev_inst_id {
                        if prov_mode == "attr" {
                            out.push_str(&format!(
                                " data-pc-inst=\"{inst_attr}\"{traps_focus_attr}{reveal_attr}"
                            ));
                        }
                    }
                    let mut all_arg_keys: BTreeSet<&str> = BTreeSet::new();
                    for k in call.static_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    for k in call.prop_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    for k in call.external_symbol_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    let ext_auto_dis = if ext.disabled_prop.is_some() {
                        combined_signal_disabled_expr(&call.signal_forwards)
                    } else {
                        None
                    };
                    for &k in &all_arg_keys {
                        let merge_dis_gate = if ext.disabled_prop.as_deref() == Some(k) {
                            ext_auto_dis.as_deref()
                        } else {
                            None
                        };
                        if let Some((sym_pkg, sym_name)) = call.external_symbol_args.get(k) {
                            let local_sym = ext_imports.local_ident(sym_pkg, sym_name, false);
                            out.push_str(&format!(" {k}={{{local_sym}}}"));
                        } else if let Some(pname) = call.prop_args.get(k) {
                            let val_expr = if let Some(expr) = call.static_expr_args.get(k) {
                                let def_ts = expr_to_ts_literal(expr);
                                format!("props.{pname} ?? {def_ts}")
                            } else {
                                format!("props.{pname}")
                            };
                            if let Some(gate) = merge_dis_gate {
                                if val_expr == gate {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                                } else {
                                    out.push_str(&format!(
                                        " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                                    ));
                                }
                            } else {
                                out.push_str(&format!(" {k}={{{val_expr}}}"));
                            }
                        } else if let Some(expr) = call.static_expr_args.get(k) {
                            let v = call.static_args.get(k).map(String::as_str).unwrap_or("");
                            if let Some(gate) = merge_dis_gate {
                                match expr {
                                    Expr::Bool(true) => out.push_str(&format!(" {k}={{true}}")),
                                    Expr::Bool(false) => {
                                        out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                    }
                                    _ => out.push_str(&format!(
                                        " {k}={{Boolean({}) || Boolean({gate})}}",
                                        expr_to_ts_literal(expr)
                                    )),
                                }
                            } else {
                                match expr {
                                    Expr::Map(_) | Expr::List(_) | Expr::Number(_) | Expr::Bool(_) => {
                                        out.push_str(&format!(" {k}={{{}}}", expr_to_ts_literal(expr)));
                                    }
                                    _ => {
                                        out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                                    }
                                }
                            }
                        } else if let Some(v) = call.static_args.get(k) {
                            if let Some(gate) = merge_dis_gate {
                                match v.as_str() {
                                    "true" => out.push_str(&format!(" {k}={{true}}")),
                                    "false" | "" => {
                                        out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                    }
                                    _ => out.push_str(&format!(
                                        " {k}={{Boolean({}) || Boolean({gate})}}",
                                        serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                                    )),
                                }
                            } else {
                                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                            }
                        }
                    }
                    for (vname, is_on) in &call.bool_variants {
                        out.push_str(&format!(" {vname}={{{is_on}}}"));
                    }
                    if !call.signal_forwards.is_empty() {
                        emit_component_signal_forward_props(
                            out,
                            &call.signal_forwards,
                            meta,
                            &all_arg_keys,
                            ext.disabled_prop.as_deref(),
                            false,
                        );
                    }
                    let exposed_inst_name = meta
                        .source_id_to_prop
                        .get(source_id)
                        .map(String::as_str)
                        .or(call.instance_name.as_deref())
                        .filter(|n| named_nodes.contains_key(*n));
                    for (slot_name, slot_nodes) in &call.slots {
                        if slot_name == "children" {
                            continue;
                        }
                        if slot_nodes.is_empty() {
                            if call.explicit_empty_slots.contains(slot_name) {
                                out.push_str(&format!(" {slot_name}={{null}}"));
                            }
                            continue;
                        }
                        if let Some(render_params) = ext.slot_render_params.get(slot_name) {
                            let param_list = render_params.join(", ");
                            out.push_str(&format!(" {slot_name}={{({{ {param_list} }}: any) => (<>"));
                            write_jsx_children(
                                out,
                                slot_nodes,
                                0,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str("</>)}}");
                        } else if let Some(direct_expr) =
                            direct_slot_prop_expr(slot_nodes, required_props, opts)
                        {
                            out.push_str(&format!(" {slot_name}={{{direct_expr}}}"));
                        } else {
                            out.push_str(&format!(" {slot_name}={{<>"));
                            write_jsx_children(
                                out,
                                slot_nodes,
                                0,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str("</>}");
                        }
                    }
                    if ext.has_outer_styles && !use_style_wrapper {
                        if let Some(inst_name) = exposed_inst_name {
                            out.push_str(&format!(
                                " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [\"as\", \"className\"])}} className={{[\"{}\", props.{inst_name}?.className].filter(Boolean).join(\" \")}}",
                                call.scope_class
                            ));
                        } else {
                            out.push_str(&format!(" className=\"{}\"", call.scope_class));
                        }
                    } else if let Some(inst_name) = exposed_inst_name {
                        out.push_str(&format!(
                            " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [\"as\"])}}"
                        ));
                    }
                    if let Some(ref inst_attr) = dev_inst_id {
                        out.push_str(&format!(
                            " {{...((globalThis as Record<string, any>).__dwStageOverrides?.[{}])}}",
                            serde_json::to_string(inst_attr).unwrap_or_else(|_| format!("\"{inst_attr}\""))
                        ));
                    }
                    if let Some(default_children) = call.slots.get("children") {
                        if !default_children.is_empty() {
                            out.push_str(">\n");
                            write_jsx_children(
                                out,
                                default_children,
                                inner_indent + 1,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str(&format!("{cpad}</{tag_ref}>\n"));
                        } else {
                            out.push_str(" />\n");
                        }
                    } else {
                        out.push_str(" />\n");
                    }
                    if use_style_wrapper {
                        let wpad = "  ".repeat(if use_prov_wrapper {
                            indent_lvl + 1
                        } else {
                            indent_lvl
                        });
                        out.push_str(&format!("{wpad}</div>\n"));
                    }
                    if use_prov_wrapper {
                        out.push_str(&format!("{pad}</span>\n"));
                    }
                    return;
                }

                let tag_ref = match &call.import_namespace {
                    Some(ns) => format!("{ns}.{}", call.component_name),
                    None => call.component_name.clone(),
                };
                out.push_str(&format!("{pad}<{tag_ref}"));
                out.push_str(&format!(" $$scopeClassName=\"{}\"", call.scope_class));
                if let Some(ref dev_file) = opts.dev_provenance_file {
                    if !dev_file.is_empty() && !source_id.is_empty() {
                        out.push_str(&format!(
                            " data-pc-inst=\"{}#{}\"",
                            escape_html(dev_file),
                            escape_html(source_id)
                        ));
                    }
                }
                let mut all_arg_keys: BTreeSet<&str> = BTreeSet::new();
                for k in call.static_args.keys() {
                    all_arg_keys.insert(k.as_str());
                }
                for k in call.prop_args.keys() {
                    all_arg_keys.insert(k.as_str());
                }
                let child_dis_gates = child_event_disabled_gates(&call.signal_forwards);
                for &k in &all_arg_keys {
                    let merge_dis_gate = child_dis_gates.get(k).map(String::as_str);
                    if let Some(pname) = call.prop_args.get(k) {
                        let val_expr = if let Some(expr) = call.static_expr_args.get(k) {
                            let def_ts = expr_to_ts_literal(expr);
                            format!("props.{pname} ?? {def_ts}")
                        } else {
                            format!("props.{pname}")
                        };
                        if let Some(gate) = merge_dis_gate {
                            if val_expr == gate {
                                out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                            } else {
                                out.push_str(&format!(
                                    " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                                ));
                            }
                        } else {
                            out.push_str(&format!(" {k}={{{val_expr}}}"));
                        }
                    } else if let Some(expr) = call.static_expr_args.get(k) {
                        let v = call.static_args.get(k).map(String::as_str).unwrap_or("");
                        if let Some(gate) = merge_dis_gate {
                            match expr {
                                Expr::Bool(true) => out.push_str(&format!(" {k}={{true}}")),
                                Expr::Bool(false) => {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                }
                                _ => out.push_str(&format!(
                                    " {k}={{Boolean({}) || Boolean({gate})}}",
                                    expr_to_ts_literal(expr)
                                )),
                            }
                        } else {
                            match expr {
                                Expr::Map(_) | Expr::List(_) | Expr::Number(_) | Expr::Bool(_) => {
                                    out.push_str(&format!(" {k}={{{}}}", expr_to_ts_literal(expr)));
                                }
                                _ => {
                                    out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                                }
                            }
                        }
                    } else if let Some(v) = call.static_args.get(k) {
                        if let Some(gate) = merge_dis_gate {
                            match v.as_str() {
                                "true" => out.push_str(&format!(" {k}={{true}}")),
                                "false" | "" => {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                }
                                _ => out.push_str(&format!(
                                    " {k}={{Boolean({}) || Boolean({gate})}}",
                                    serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                                )),
                            }
                        } else {
                            out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                        }
                    }
                }
                for (vname, is_on) in &call.bool_variants {
                    out.push_str(&format!(" {vname}={{{is_on}}}"));
                }
                if !call.signal_forwards.is_empty() {
                    emit_component_signal_forward_props(
                        out,
                        &call.signal_forwards,
                        meta,
                        &all_arg_keys,
                        None,
                        true,
                    );
                }
                let exposed_inst_name = meta
                    .source_id_to_prop
                    .get(source_id)
                    .map(String::as_str)
                    .or(call.instance_name.as_deref())
                    .filter(|n| named_nodes.contains_key(*n));
                for (part_name, part_ov) in &call.part_overrides {
                    if part_ov.is_empty() {
                        continue;
                    }
                    let ts_obj = react_part_override_to_ts(part_ov);
                    if let Some(inst_name) = exposed_inst_name {
                        out.push_str(&format!(
                            " {part_name}={{{{ ...{ts_obj}, ...(props.{inst_name} as Record<string, Record<string, unknown>> | undefined)?.{part_name} }}}}"
                        ));
                    } else {
                        out.push_str(&format!(" {part_name}={{{ts_obj}}}"));
                    }
                }
                for (slot_name, slot_nodes) in &call.slots {
                    if slot_name == "children" {
                        continue;
                    }
                    if slot_nodes.is_empty() {
                        if call.explicit_empty_slots.contains(slot_name) {
                            out.push_str(&format!(" {slot_name}={{null}}"));
                        }
                        continue;
                    }
                    if let Some(direct_expr) =
                        direct_slot_prop_expr(slot_nodes, required_props, opts)
                    {
                        out.push_str(&format!(" {slot_name}={{{direct_expr}}}"));
                    } else {
                        out.push_str(&format!(" {slot_name}={{<>"));
                        write_jsx_children(
                            out,
                            slot_nodes,
                            0,
                            meta,
                            required_props,
                            comp_name,
                            opts,
                            ext_imports,
                        );
                        out.push_str("</>}");
                    }
                }
                if let Some(inst_name) = exposed_inst_name {
                    let mut omit_list = vec!["\"as\"".to_string(), "\"className\"".to_string()];
                    for part_name in call.part_overrides.keys() {
                        omit_list.push(format!("\"{part_name}\""));
                    }
                    out.push_str(&format!(
                        " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [{}])}} className={{props.{inst_name}?.className}}",
                        omit_list.join(", ")
                    ));
                }
                if let Some(default_children) = call.slots.get("children") {
                    if !default_children.is_empty() {
                        out.push_str(">\n");
                        write_jsx_children(
                            out,
                            default_children,
                            indent_lvl + 1,
                            meta,
                            required_props,
                            comp_name,
                            opts,
                            ext_imports,
                        );
                        out.push_str(&format!("{pad}</{tag_ref}>\n"));
                        return;
                    }
                }
                out.push_str(" />\n");
                return;
            }

            let exposed_name = meta
                .source_id_to_prop
                .get(source_id)
                .map(String::as_str)
                .or(name.as_deref())
                .filter(|n| named_nodes.contains_key(*n));

            let jsx_tag = if let Some(el_name) = exposed_name {
                format!("_{}Tag", sanitize_ident(el_name))
            } else {
                tag.clone()
            };

            out.push_str(&format!("{pad}<{jsx_tag}"));
            if is_root {
                if exposed_name.is_some() {
                    out.push_str(" ref={ref as React.Ref<never>}");
                } else if html_element_type_for_tag(tag) != "HTMLElement" {
                    out.push_str(" ref={ref}");
                } else {
                    let jsx_el = match tag.as_str() {
                        "div" => "HTMLDivElement",
                        "span" => "HTMLSpanElement",
                        "p" => "HTMLParagraphElement",
                        "ul" => "HTMLUListElement",
                        "ol" => "HTMLOListElement",
                        "li" => "HTMLLIElement",
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "HTMLHeadingElement",
                        "table" => "HTMLTableElement",
                        "tr" => "HTMLTableRowElement",
                        "td" | "th" => "HTMLTableCellElement",
                        "hr" => "HTMLHRElement",
                        "pre" => "HTMLPreElement",
                        _ => "HTMLElement",
                    };
                    if jsx_el == "HTMLElement" {
                        out.push_str(" ref={ref}");
                    } else {
                        out.push_str(&format!(" ref={{ref as React.Ref<{jsx_el}>}}"));
                    }
                }
            }
            let is_form_input = matches!(tag.as_str(), "input" | "textarea" | "select");
            let mut all_attr_keys: BTreeSet<&str> = BTreeSet::new();
            for k in attrs.keys() {
                all_attr_keys.insert(k.as_str());
            }
            for k in attr_props.keys() {
                all_attr_keys.insert(k.as_str());
            }
            let is_interactive_control =
                matches!(tag.as_str(), "button" | "input" | "select" | "textarea");
            let native_dis_gate: Option<String> = if is_interactive_control {
                meta.signal_forwards.get(source_id).and_then(|fwds| {
                    let mut dis_props: Vec<String> = Vec::new();
                    for f in fwds {
                        let dis = format!("props.{}Disabled", f.target);
                        if !dis_props.contains(&dis) {
                            dis_props.push(dis);
                        }
                    }
                    if dis_props.is_empty() {
                        None
                    } else {
                        Some(dis_props.join(" && "))
                    }
                })
            } else {
                None
            };
            for &k in &all_attr_keys {
                let merge_native_dis = if k == "disabled" {
                    native_dis_gate.as_deref()
                } else {
                    None
                };
                if let Some(pname) = attr_props.get(k) {
                    if let Some(gate) = merge_native_dis {
                        let val_expr = match attrs.get(k).map(String::as_str) {
                            Some("true") => format!("props.{pname} ?? true"),
                            Some("false") => format!("props.{pname} ?? false"),
                            Some(v) => {
                                let def_json =
                                    serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string());
                                format!("props.{pname} ?? {def_json}")
                            }
                            None => format!("props.{pname}"),
                        };
                        if val_expr == gate {
                            out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                        } else {
                            out.push_str(&format!(
                                " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                            ));
                        }
                    } else if let Some(v) = attrs.get(k) {
                        let def_json =
                            serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string());
                        if k.starts_with("aria-") && v == "false" {
                            out.push_str(&format!(" {k}={{props.{pname} ? \"true\" : \"false\"}}"));
                        } else {
                            out.push_str(&format!(" {k}={{props.{pname} ?? {def_json}}}"));
                        }
                    } else {
                        out.push_str(&format!(" {k}={{props.{pname}}}"));
                    }
                } else if let Some(v) = attrs.get(k) {
                    if let Some(gate) = merge_native_dis {
                        match v.as_str() {
                            "true" => out.push_str(" disabled={true}"),
                            "false" => out.push_str(&format!(" disabled={{Boolean({gate})}}")),
                            _ => out.push_str(&format!(
                                " disabled={{Boolean({}) || Boolean({gate})}}",
                                serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                            )),
                        }
                    } else {
                        let jsx_k = if is_form_input && k == "value" {
                            "defaultValue"
                        } else {
                            k
                        };
                        out.push_str(&format!(" {jsx_k}=\"{}\"", escape_html(v)));
                    }
                }
            }
            if let Some(fwds) = meta.signal_forwards.get(source_id) {
                let mut click_sigs: Vec<(String, String)> = Vec::new();
                let mut dblclick_sigs: Vec<(String, String)> = Vec::new();
                let mut change_sigs: Vec<(String, String)> = Vec::new();
                let mut submit_sigs: Vec<(String, String)> = Vec::new();
                let mut commit_sigs: Vec<(String, String)> = Vec::new();
                let mut cancel_sigs: Vec<(String, String)> = Vec::new();
                let mut dis_props: Vec<String> = Vec::new();
                for f in fwds {
                    let mut chars = f.target.chars();
                    let pascal = match chars.next() {
                        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                        None => f.target.clone(),
                    };
                    let dis = format!("props.{}Disabled", f.target);
                    if !dis_props.contains(&dis) {
                        dis_props.push(dis);
                    }
                    let pair = (f.target.clone(), pascal);
                    match f.event.as_str() {
                        "press" | "click" => click_sigs.push(pair),
                        "dblclick" | "doublePress" => dblclick_sigs.push(pair),
                        "input" | "change" => change_sigs.push(pair),
                        "submit" => submit_sigs.push(pair),
                        "commit" => commit_sigs.push(pair),
                        "cancel" => cancel_sigs.push(pair),
                        _ => {}
                    }
                }
                if !click_sigs.is_empty() {
                    let mut needs_ev = false;
                    let calls: Vec<String> = click_sigs
                        .iter()
                        .map(|(t, p)| {
                            let args: Vec<&str> = meta
                                .signal_param_names
                                .get(t)
                                .map(|names| {
                                    names
                                        .iter()
                                        .map(|name| match name.as_str() {
                                            "stack" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey || e.metaKey || e.ctrlKey)"
                                            }
                                            "shiftKey" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey)"
                                            }
                                            "metaKey" => {
                                                needs_ev = true;
                                                "Boolean(e.metaKey)"
                                            }
                                            "ctrlKey" => {
                                                needs_ev = true;
                                                "Boolean(e.ctrlKey)"
                                            }
                                            "altKey" => {
                                                needs_ev = true;
                                                "Boolean(e.altKey)"
                                            }
                                            _ => "undefined as never",
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            format!("if (!props.{t}Disabled) props.on{p}?.({})", args.join(", "))
                        })
                        .collect();
                    let ev_param = if needs_ev { "e: React.MouseEvent" } else { "" };
                    out.push_str(&format!(" onClick={{({ev_param}) => {{ {}; }}}}", calls.join("; ")));
                }
                if !dblclick_sigs.is_empty() {
                    let mut needs_ev = false;
                    let calls: Vec<String> = dblclick_sigs
                        .iter()
                        .map(|(t, p)| {
                            let args: Vec<&str> = meta
                                .signal_param_names
                                .get(t)
                                .map(|names| {
                                    names
                                        .iter()
                                        .map(|name| match name.as_str() {
                                            "stack" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey || e.metaKey || e.ctrlKey)"
                                            }
                                            "shiftKey" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey)"
                                            }
                                            "metaKey" => {
                                                needs_ev = true;
                                                "Boolean(e.metaKey)"
                                            }
                                            "ctrlKey" => {
                                                needs_ev = true;
                                                "Boolean(e.ctrlKey)"
                                            }
                                            "altKey" => {
                                                needs_ev = true;
                                                "Boolean(e.altKey)"
                                            }
                                            _ => "undefined as never",
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            format!("if (!props.{t}Disabled) props.on{p}?.({})", args.join(", "))
                        })
                        .collect();
                    let ev_param = if needs_ev { "e: React.MouseEvent" } else { "" };
                    out.push_str(&format!(" onDoubleClick={{({ev_param}) => {{ {}; }}}}", calls.join("; ")));
                }
                if !change_sigs.is_empty() {
                    let calls: Vec<String> = change_sigs
                        .iter()
                        .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                        .collect();
                    out.push_str(&format!(" onChange={{(e: React.ChangeEvent<HTMLInputElement>) => {{ {}; }}}}", calls.join("; ")));
                }
                if !submit_sigs.is_empty() {
                    let calls: Vec<String> = submit_sigs
                        .iter()
                        .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.()"))
                        .collect();
                    out.push_str(&format!(" onSubmit={{(e: React.FormEvent<HTMLFormElement>) => {{ e.preventDefault(); {}; }}}}", calls.join("; ")));
                }
                if !commit_sigs.is_empty() || !cancel_sigs.is_empty() {
                    let mut branches = Vec::new();
                    if !commit_sigs.is_empty() {
                        let calls: Vec<String> = commit_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                            .collect();
                        branches.push(format!("if (e.key === \"Enter\") {{ {}; }}", calls.join("; ")));
                    }
                    if !cancel_sigs.is_empty() {
                        let calls: Vec<String> = cancel_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.()"))
                            .collect();
                        branches.push(format!("if (e.key === \"Escape\") {{ {}; }}", calls.join("; ")));
                    }
                    out.push_str(&format!(" onKeyDown={{(e: React.KeyboardEvent<HTMLInputElement>) => {{ {} }}}}", branches.join(" ")));
                    if !commit_sigs.is_empty() {
                        let calls: Vec<String> = commit_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                            .collect();
                        out.push_str(&format!(" onBlur={{(e: React.FocusEvent<HTMLInputElement>) => {{ {}; }}}}", calls.join("; ")));
                    }
                }
                if !dis_props.is_empty()
                    && !all_attr_keys.contains("disabled")
                    && matches!(tag.as_str(), "button" | "input" | "select" | "textarea")
                {
                    out.push_str(&format!(" disabled={{Boolean({})}}", dis_props.join(" && ")));
                }
            }
            if is_root {
                let own_list = root_own_keys
                    .iter()
                    .map(|k| serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!(
                    " {{..._omit(props as Record<string, unknown>, [{own_list}])}}"
                ));
            }
            if let Some(el_name) = exposed_name {
                let omit_keys = match (is_root, !children.is_empty()) {
                    (true, true) => "[\"as\", \"className\", \"style\", \"children\"]",
                    (true, false) => "[\"as\", \"className\", \"style\"]",
                    (false, true) => "[\"as\", \"className\", \"children\"]",
                    (false, false) => "[\"as\", \"className\"]",
                };
                out.push_str(&format!(
                    " {{..._omit(props.{el_name} as Record<string, unknown> | undefined, {omit_keys})}}"
                ));
            }
            if is_root {
                out.push_str(" className={rootClasses}");
                if has_dynamic_vars {
                    out.push_str(" style={rootStyle}");
                } else if let Some(el_name) = exposed_name {
                    out.push_str(&format!(" style={{{{ ...props.{el_name}?.style, ...props.style }}}}"));
                } else {
                    out.push_str(" style={props.style}");
                }
            } else if let Some(el_name) = exposed_name {
                out.push_str(&format!(
                    " className={{[\"{class_name}\", props.{el_name}?.className].filter(Boolean).join(\" \")}}"
                ));
            } else {
                out.push_str(&format!(" className=\"{class_name}\""));
            }
            if let Some(ref dev_file) = opts.dev_provenance_file {
                if !dev_file.is_empty() && !source_id.is_empty() {
                    out.push_str(&format!(
                        " data-pc-id=\"{}#{}\"",
                        escape_html(dev_file),
                        escape_html(source_id)
                    ));
                }
            }
            if children.is_empty() {
                out.push_str(" />\n");
            } else if let Some(el_name) = exposed_name {
                out.push_str(">\n");
                out.push_str(&format!(
                    "{pad}  {{props.{el_name}?.children !== undefined ? props.{el_name}.children : (<>\n"
                ));
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 2,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}  </>)}}\n"));
                out.push_str(&format!("{pad}</{jsx_tag}>\n"));
            } else {
                out.push_str(">\n");
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 1,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}</{jsx_tag}>\n"));
            }
        }
        HtmlNode::Text {
            value,
            prop_name,
            class_name,
            ..
        } => {
            let content = if let Some(pname) = prop_name {
                if required_props.contains(pname) {
                    format!("{{props.{pname}}}")
                } else {
                    format!(
                        "{{props.{pname} ?? {}}}",
                        serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
                    )
                }
            } else {
                escape_jsx_text(value)
            };
            if let Some(cls) = class_name {
                out.push_str(&format!("{pad}<span className=\"{cls}\">{content}</span>\n"));
            } else {
                out.push_str(&format!("{pad}{content}\n"));
            }
        }
        HtmlNode::SlotStart { name, .. } => {
            out.push_str(&format!("{pad}{{props.{name}}}\n"));
        }
        HtmlNode::SlotEnd { .. } => {}
        HtmlNode::MountedTarget {
            source_id,
            target,
            component_name,
            source_file,
            class_name,
            params,
            bindings,
            pins,
            variants,
            children,
            ..
        } => {
            let mc = opts.mount.resolve_for_target(target);
            let iface = opts
                .mount
                .interface_for(source_file, component_name)
                .or_else(|| mc.interface_for(source_file, component_name));
            let role_key = mc
                .role_constraint_key
                .as_deref()
                .or(opts.mount.role_constraint_key.as_deref());

            let mut param_entries: Vec<(String, String)> = Vec::new();
            let mut role_entries: Vec<(String, String)> = Vec::new();
            let mut token_entries: Vec<(String, String)> = Vec::new();
            if !bindings.is_empty() {
                for (raw_key, binding) in bindings {
                    let spec = iface.and_then(|mi| {
                        mi.params.iter().find(|p| {
                            p.name == *raw_key
                                || p.name.rsplit('.').next() == Some(raw_key.as_str())
                        })
                    });
                    let maybe_role = role_key.and_then(|rk| {
                        spec.and_then(|s| s.constraints.get(rk))
                            .and_then(Value::as_str)
                    });
                    if let Some(role_name) = maybe_role {
                        role_entries.push((
                            role_name.to_string(),
                            format_binding_jsx_value(binding, true),
                        ));
                    } else if mc.esm_module_import.is_some()
                        && matches!(binding, BindingSource::Token { .. })
                    {
                        let bound_key = spec
                            .and_then(|s| s.bind.clone())
                            .unwrap_or_else(|| raw_key.clone());
                        token_entries.push((bound_key, format_binding_jsx_value(binding, true)));
                    } else {
                        let bound_key = spec
                            .and_then(|s| s.bind.clone())
                            .unwrap_or_else(|| raw_key.clone());
                        param_entries.push((bound_key, format_binding_jsx_value(binding, false)));
                    }
                }
            } else {
                for (k, v) in params {
                    param_entries.push((
                        k.clone(),
                        serde_json::to_string(v).unwrap_or_else(|_| "null".to_string()),
                    ));
                }
            }

            let class_attr = if is_root {
                "className={rootClasses}".to_string()
            } else {
                format!("className=\"{class_name}\"")
            };
            let style_attr = if is_root {
                Some(if has_dynamic_vars {
                    "style={rootStyle}".to_string()
                } else {
                    "style={props.style}".to_string()
                })
            } else {
                None
            };

            let open_tag = if mc.bundle_extension.is_some() {
                let src_ident = mount_src_ident(source_file, component_name);
                let mut attrs = vec![class_attr, format!("src={{{src_ident}}}")];
                if let Some(sa) = style_attr {
                    attrs.push(sa);
                }
                if !param_entries.is_empty() {
                    attrs.push(format!("params={{{}}}", format_jsx_obj(&param_entries)));
                }
                if !role_entries.is_empty() {
                    attrs.push(format!("roles={{{}}}", format_jsx_obj(&role_entries)));
                }
                // If an active pinned variant matches a declared scene in MountInterface, emit `scene`
                let pinned_scene = iface.and_then(|mi| {
                    pins.iter().find_map(|(k, pin)| match pin {
                        VariantPin::On { active: true } if mi.scenes.iter().any(|s| s == k) => {
                            Some(k.as_str())
                        }
                        VariantPin::State { state } if mi.scenes.iter().any(|s| s == state) => {
                            Some(state.as_str())
                        }
                        _ => None,
                    })
                });
                if let Some(scene_id) = pinned_scene {
                    attrs.push(format!("scene=\"{scene_id}\""));
                }
                format!("{} {}", mc.react_component, attrs.join(" "))
            } else if mc.esm_module_import.is_some() {
                let engine_ident = mount_src_ident(source_file, component_name);
                let mut attrs = Vec::new();
                if is_root {
                    attrs.push("ref={ref as React.Ref<HTMLDivElement>}".to_string());
                }
                attrs.push(class_attr);
                if let Some(sa) = style_attr {
                    attrs.push(sa);
                }
                attrs.push(format!("engine={{{engine_ident}}}"));
                if !param_entries.is_empty() {
                    attrs.push(format!("params={{{}}}", format_jsx_obj(&param_entries)));
                }
                if !token_entries.is_empty() {
                    attrs.push(format!("tokens={{{}}}", format_jsx_obj(&token_entries)));
                }
                if !variants.is_empty() {
                    let variants_json =
                        serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string());
                    attrs.push(format!("variants={{{variants_json}}}"));
                }
                if is_root {
                    attrs.push("onSurfaceEvent={props.onSurfaceEvent}".to_string());
                }
                format!("{} {}", mc.react_component, attrs.join(" "))
            } else {
                let params_expr = if param_entries.is_empty() {
                    "{}".to_string()
                } else {
                    format_jsx_obj(&param_entries)
                };
                let variants_json =
                    serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string());
                let style_part = style_attr.map(|s| format!(" {s}")).unwrap_or_default();
                let mut sig_entries: Vec<(String, String)> = Vec::new();
                if let Some(fwds) = meta.signal_forwards.get(source_id) {
                    for f in fwds {
                        let mut ch = f.target.chars();
                        let pascal = match ch.next() {
                            Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                            None => String::new(),
                        };
                        sig_entries.push((f.event.clone(), format!("props.on{pascal}")));
                    }
                }
                if is_root {
                    for sname in &meta.signal_names {
                        if !sig_entries.iter().any(|(k, _)| k == sname) {
                            let mut ch = sname.chars();
                            let pascal = match ch.next() {
                                Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                                None => String::new(),
                            };
                            sig_entries.push((sname.clone(), format!("props.on{pascal}")));
                        }
                    }
                }
                let signals_part = if sig_entries.is_empty() {
                    String::new()
                } else {
                    format!(" signals={{{}}}", format_jsx_obj(&sig_entries))
                };
                format!(
                    "{} {class_attr}{style_part} target=\"{target}\" design=\"{component_name}\" params={{{params_expr}}} variants={{{variants_json}}}{signals_part}",
                    mc.react_component
                )
            };

            if children.is_empty() {
                out.push_str(&format!("{pad}<{open_tag} />\n"));
            } else {
                out.push_str(&format!("{pad}<{open_tag}>\n"));
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 1,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}</{}>\n", mc.react_component));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_jsx_children(
    out: &mut String,
    children: &[HtmlNode],
    indent_lvl: usize,
    meta: &ComponentReactMeta,
    required_props: &BTreeSet<String>,
    comp_name: &str,
    opts: &ReactCodegenOptions,
    ext_imports: &ExternalImportTable,
) {
    let pad = "  ".repeat(indent_lvl);
    let mut i = 0;
    while i < children.len() {
        match &children[i] {
            HtmlNode::SlotStart { name, .. } => {
                let mut depth = 1usize;
                let mut j = i + 1;
                while j < children.len() && depth > 0 {
                    match &children[j] {
                        HtmlNode::SlotStart { .. } => depth += 1,
                        HtmlNode::SlotEnd { .. } => depth -= 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                let inner = &children[i + 1..j.min(children.len())];
                if !opts.slot_fallbacks_at_runtime || inner.is_empty() {
                    out.push_str(&format!("{pad}{{props.{name}}}\n"));
                } else {
                    out.push_str(&format!("{pad}{{props.{name} ?? (\n"));
                    out.push_str(&format!("{pad}  <>\n"));
                    write_jsx_children(
                        out,
                        inner,
                        indent_lvl + 2,
                        meta,
                        required_props,
                        comp_name,
                        opts,
                        ext_imports,
                    );
                    out.push_str(&format!("{pad}  </>\n"));
                    out.push_str(&format!("{pad})}}\n"));
                }
                i = if j < children.len() { j + 1 } else { children.len() };
            }
            HtmlNode::SlotEnd { .. } => {
                i += 1;
            }
            other => {
                write_jsx_node(
                    out,
                    other,
                    indent_lvl,
                    false,
                    false,
                    &[],
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                i += 1;
            }
        }
    }
}

/// Emit a self-contained HTML preview document with default [`MountCodegen`].
pub fn emit_html_preview(output: &HtmlCssOutput, title: &str) -> String {
    emit_html_preview_with(output, title, &MountCodegen::default())
}

/// Emit a self-contained HTML preview document with custom cross-target [`MountCodegen`].
pub fn emit_html_preview_with(
    output: &HtmlCssOutput,
    title: &str,
    mount: &MountCodegen,
) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(title)));
    let mut needs_google_preconnect = false;
    for font in &output.fonts {
        if let Some(ref href) = font.stylesheet {
            if href.contains("fonts.googleapis.com") {
                needs_google_preconnect = true;
            }
        }
    }
    if needs_google_preconnect {
        out.push_str("  <link rel=\"preconnect\" href=\"https://fonts.googleapis.com\" />\n");
        out.push_str("  <link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin />\n");
    }
    for font in &output.fonts {
        if let Some(ref href) = font.stylesheet {
            out.push_str(&format!(
                "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                escape_html(href)
            ));
        }
    }
    for gs in &output.global_styles {
        if is_external_or_data_url(gs) {
            out.push_str(&format!(
                "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                escape_html(gs)
            ));
        }
    }
    out.push_str("  <style>\n");
    for font in &output.fonts {
        if let Some(ref rule) = font.css_rule {
            if !output.css.contains(rule.as_str()) {
                out.push_str(&escape_style_text(rule));
                out.push('\n');
            }
        }
    }
    for gs in &output.global_styles {
        if !is_external_or_data_url(gs) {
            out.push_str(&escape_style_text(gs));
            out.push('\n');
        }
    }
    out.push_str("    body { margin: 0; background: #0a0a0c; color: #f5f5f7; font-family: system-ui, sans-serif; padding: 32px; display: flex; flex-wrap: wrap; gap: 24px; }\n");
    out.push_str(&escape_style_text(&output.css));
    out.push_str("  </style>\n</head>\n<body>\n");
    if output.frames.is_empty() {
        for comp in &output.components {
            write_html_node(&mut out, &comp.root, 1, mount);
        }
    } else {
        for (_, node) in &output.frames {
            write_html_node(&mut out, node, 1, mount);
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

/// Render a self-contained, zero-network HTML variant-matrix contact sheet for headless Chrome
/// visual verification (`T61`): every [`paperclip::MatrixCase`] renders inside an exact-width
/// `<iframe srcdoc="...">` so real `@media` / `@container` queries, `[data-pc-variant~="..."]`
/// themes, component variant classes (`v-<state>`), and `dir="rtl"` evaluate faithfully.
///
/// An inline measurement script audits every tile's real browser layout (`horizontalOverflow`,
/// `clippedNodes`, `smallTouchTargets`, `zeroSize`, `contentHeight`) and writes structured JSON
/// into `<script id="dw-matrix-report" type="application/json">`.
pub fn emit_html_matrix_sheet(
    output: &HtmlCssOutput,
    cases: &[paperclip::MatrixCase],
    title: &str,
) -> (String, u32, u32) {
    let mount = MountCodegen::default();
    let max_tile_w = cases
        .iter()
        .map(|c| c.viewport_width)
        .max()
        .unwrap_or(720)
        .clamp(390, 1400);
    let cols: u32 = if cases.len() <= 1 || max_tile_w >= 1100 { 1 } else { 2 };
    let sheet_w = (cols * (max_tile_w + 24) + 32).min(2200);
    let max_tile_h = cases
        .iter()
        .map(|c| c.viewport_height)
        .max()
        .unwrap_or(420)
        .clamp(320, 1000);
    let rows = (cases.len() as u32).div_ceil(cols).max(1);
    let sheet_h = (rows * (max_tile_h + 64) + 96).clamp(480, 4200);

    let mut out = String::with_capacity(16_384);
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(title)));
    out.push_str(
        r#"  <style>
    * { box-sizing: border-box; }
    body { margin: 0; padding: 16px; background: #090b10; color: #e2e8f0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
    .dw-header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 14px; padding-bottom: 10px; border-bottom: 1px solid #1e293b; }
    .dw-title { font-size: 14px; font-weight: 600; letter-spacing: 0.01em; color: #f8fafc; }
    .dw-meta { font-size: 12px; color: #94a3b8; }
    .dw-grid { display: flex; flex-wrap: wrap; gap: 16px; align-items: flex-start; }
    .dw-tile { background: #111520; border: 1px solid #1e293b; border-radius: 10px; overflow: hidden; display: inline-flex; flex-direction: column; }
    .dw-tile-bar { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 7px 10px; background: #161b28; border-bottom: 1px solid #1e293b; font-size: 11px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; color: #cbd5e1; }
    .dw-badge { padding: 2px 6px; border-radius: 999px; font-size: 10px; font-weight: 700; letter-spacing: 0.03em; }
    .dw-badge-ok { background: #064e3b; color: #6ee7b7; }
    .dw-badge-warn { background: #7f1d1d; color: #fecaca; }
    .dw-frame { border: 0; display: block; background: transparent; }
  </style>
</head>
<body>
"#,
    );
    out.push_str(&format!(
        "  <header class=\"dw-header\"><span class=\"dw-title\">{}</span><span class=\"dw-meta\">{} state(s)</span></header>\n  <main class=\"dw-grid\">\n",
        escape_html(title),
        cases.len()
    ));

    for case in cases {
        let Some(comp) = output
            .components
            .iter()
            .find(|c| c.name == case.component)
            .or_else(|| output.components.first())
        else {
            continue;
        };
        let is_light = case.theme_variants.iter().any(|v| v == "light");
        let tile_bg = if is_light { "#eef2f6" } else { "#0b0f17" };
        let tile_fg = if is_light { "#0f172a" } else { "#f8fafc" };
        let variant_attr = if case.theme_variants.is_empty() {
            String::new()
        } else {
            format!(
                " data-pc-variant=\"{}\"",
                escape_html(&case.theme_variants.join(" "))
            )
        };
        let dir_attr = if case.rtl { " dir=\"rtl\"" } else { "" };

        let mut extra_classes: Vec<String> = case
            .component_variants
            .iter()
            .map(|v| format!("v-{v}"))
            .collect();
        if case.high_contrast {
            extra_classes.push("v-highContrast".to_string());
        }
        let force_dialog_open = case.component_variants.iter().any(|v| v == "open");

        let zoom_css = if case.font_scale_percent != 100 && case.font_scale_percent > 0 {
            format!("zoom:{:.2};", case.font_scale_percent as f64 / 100.0)
        } else {
            String::new()
        };
        let fuzz_attr = match case.text_fuzz_mode.as_deref() {
            Some(mode) => format!(" data-fuzz=\"{}\"", escape_html(mode)),
            None => String::new(),
        };

        let body_pad = if case.has_explicit_frame { "0" } else { "16px" };
        let mut inner = String::with_capacity(4_096);
        inner.push_str(&format!(
            "<!doctype html><html lang=\"en\"{variant_attr}{dir_attr}><head><meta charset=\"utf-8\" /><style>*{{box-sizing:border-box;}}html,body{{margin:0;padding:{body_pad};background:{tile_bg};color:{tile_fg};font-family:-apple-system,BlinkMacSystemFont,sans-serif;overflow-x:visible;{zoom_css}}}dialog[open]{{position:static;margin:0;}}</style><style>"
        ));
        for font in &output.fonts {
            if let Some(ref rule) = font.css_rule {
                if !output.css.contains(rule.as_str()) {
                    inner.push_str(&escape_style_text(rule));
                }
            }
        }
        for gs in &output.global_styles {
            if !is_external_or_data_url(gs) {
                inner.push_str(&escape_style_text(gs));
            }
        }
        inner.push_str(&escape_style_text(&output.css));
        inner.push_str("</style></head><body><div id=\"dw-root\">");
        write_html_node_with_root_overrides(
            &mut inner,
            &comp.root,
            0,
            &mount,
            &extra_classes,
            force_dialog_open,
        );
        inner.push_str("</div></body></html>");

        out.push_str(&format!(
            "    <section class=\"dw-tile\" data-case-id=\"{}\" data-component=\"{}\" data-label=\"{}\" data-width=\"{}\" data-height=\"{}\"{fuzz_attr}>\n",
            escape_html(&case.id),
            escape_html(&case.component),
            escape_html(&case.label),
            case.viewport_width,
            case.viewport_height
        ));
        out.push_str(&format!(
            "      <div class=\"dw-tile-bar\"><span>{}</span><span class=\"dw-badge dw-badge-ok\" data-badge>OK</span></div>\n",
            escape_html(&case.label)
        ));
        out.push_str(&format!(
            "      <iframe class=\"dw-frame\" width=\"{}\" height=\"{}\" srcdoc=\"{}\"></iframe>\n    </section>\n",
            case.viewport_width,
            case.viewport_height.clamp(240, 1000),
            escape_html(&inner)
        ));
    }

    out.push_str(
        r#"  </main>
  <script>
  (function() {
    function auditAll() {
      var tiles = Array.prototype.slice.call(document.querySelectorAll('.dw-tile'));
      var results = [];
      for (var i = 0; i < tiles.length; i++) {
        var tile = tiles[i];
        var iframe = tile.querySelector('iframe');
        var badge = tile.querySelector('[data-badge]');
        var id = tile.getAttribute('data-case-id') || '';
        var comp = tile.getAttribute('data-component') || '';
        var label = tile.getAttribute('data-label') || '';
        var vw = parseInt(tile.getAttribute('data-width') || '720', 10);
        var vh = parseInt(tile.getAttribute('data-height') || '420', 10);
        var item = {
          id: id,
          component: comp,
          label: label,
          viewportWidth: vw,
          contentHeight: 0,
          horizontalOverflow: false,
          overflowPx: 0,
          verticalClipped: false,
          zeroSize: false,
          clippedNodes: [],
          smallTouchTargets: [],
          overflowNodeIds: [],
          smallTouchNodeIds: [],
          lowContrastNodes: [],
          missingAccessibleNames: [],
          complexBgTextNodes: [],
          passed: true
        };
        try {
          var doc = iframe && iframe.contentDocument;
          if (doc && doc.body) {
            var fuzzMode = tile.getAttribute('data-fuzz') || '';
            var root = doc.getElementById('dw-root') || doc.body;
            if (fuzzMode) {
              var walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
              var tn;
              var tIdx = 0;
              var deWords = [
                'Geschwindigkeitsbegrenzungsüberschreitung',
                'Echtzeit-Sprachstudio-Telemetrieüberwachung',
                'Systemkonfigurationsaktualisierung erforderlich',
                'Verbindungswiederherstellungsmechanismus aktiv',
                'Sitzungsprotokoll-Exportbestätigung'
              ];
              var arWords = [
                'وحدة التحكم الصوتية الفورية',
                'مراقبة زمن الاستجابة المباشر',
                'تحديث إعدادات النظام النشط',
                'تصدير السجل الكامل للجلسة',
                'إيقاف الجلسة مؤقتاً'
              ];
              while ((tn = walker.nextNode())) {
                var cur = (tn.nodeValue || '').trim();
                if (!cur) continue;
                if (fuzzMode === 'german_2x') {
                  tn.nodeValue = cur.length > 14 ? deWords[tIdx % deWords.length] + ' · ' + cur : deWords[tIdx % deWords.length];
                } else if (fuzzMode === 'arabic_rtl') {
                  tn.nodeValue = arWords[tIdx % arWords.length];
                }
                tIdx++;
              }
            }
            var first = root.firstElementChild;
            var rootRect = root.getBoundingClientRect();
            var h = Math.ceil(Math.max(rootRect.height + (vh >= 500 ? 0 : 32), 96));
            iframe.style.height = Math.min(Math.max(h, vh, 96), 1100) + 'px';
            item.contentHeight = h;

            var sw = doc.documentElement.scrollWidth;
            if (sw > vw + 2) {
              item.horizontalOverflow = true;
              item.overflowPx = sw - vw;
            }
            if (first) {
              var fr = first.getBoundingClientRect();
              if (fr.width < 1 || fr.height < 1) {
                item.zeroSize = true;
              }
              var fcs = doc.defaultView.getComputedStyle(first);
              if ((fcs.overflowY === 'hidden' || fcs.overflowY === 'clip') && first.scrollHeight > first.clientHeight + 4 && first.clientHeight > 0) {
                item.verticalClipped = true;
              }
            } else {
              item.zeroSize = true;
            }

            var minHit = vw >= 960 ? 24 : 43.5;
            var all = root.querySelectorAll('*');
            for (var j = 0; j < all.length; j++) {
              var el = all[j];
              var cs = doc.defaultView.getComputedStyle(el);
              if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity || '1') === 0) continue;
              var r = el.getBoundingClientRect();
              var pcId = el.getAttribute('data-pc-id') || '';
              if (r.right > vw + 2 && r.width > 0) {
                item.horizontalOverflow = true;
                item.overflowPx = Math.max(item.overflowPx, Math.ceil(r.right - vw));
                if (pcId && item.overflowNodeIds.indexOf(pcId) === -1 && item.overflowNodeIds.length < 32) {
                  item.overflowNodeIds.push(pcId);
                }
              }
              if ((cs.overflowX === 'hidden' || cs.overflowX === 'clip') && el.scrollWidth > el.clientWidth + 3 && el.clientWidth > 0) {
                if (item.clippedNodes.length < 5) {
                  item.clippedNodes.push(el.tagName.toLowerCase() + ': "' + (el.textContent || '').trim().slice(0, 32) + '"');
                }
                if (pcId && item.overflowNodeIds.indexOf(pcId) === -1 && item.overflowNodeIds.length < 32) {
                  item.overflowNodeIds.push(pcId);
                }
              }
              var tag = el.tagName.toLowerCase();
              var role = el.getAttribute('role') || '';
              var interactive = tag === 'button' || tag === 'input' || tag === 'select' || tag === 'textarea' || (tag === 'a' && el.hasAttribute('href')) || role === 'button' || role === 'tab' || role === 'menuitem';
              if (interactive && r.width > 0 && r.height > 0 && (r.width < minHit || r.height < minHit)) {
                if (item.smallTouchTargets.length < 5) {
                  item.smallTouchTargets.push({
                    tag: tag,
                    text: (el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 28),
                    width: Math.round(r.width),
                    height: Math.round(r.height)
                  });
                }
                if (pcId && item.smallTouchNodeIds.indexOf(pcId) === -1 && item.smallTouchNodeIds.length < 32) {
                  item.smallTouchNodeIds.push(pcId);
                }
              }
              if (interactive && !el.disabled && el.getAttribute('aria-disabled') !== 'true' && el.getAttribute('aria-hidden') !== 'true' && r.width > 0 && r.height > 0) {
                var aName = (el.getAttribute('aria-label') || el.getAttribute('title') || el.textContent || '').trim();
                if (!aName && (tag === 'input' || tag === 'textarea')) {
                  aName = (el.getAttribute('placeholder') || '').trim();
                }
                if (!aName && item.missingAccessibleNames.length < 5) {
                  item.missingAccessibleNames.push({ tag: tag, pcId: pcId });
                }
              }
              // Rendered text readability audit (cross-component slots, translucent layers & complex media surfaces)
              if (r.width > 2 && r.height > 2 && !el.disabled && el.getAttribute('aria-disabled') !== 'true' && el.getAttribute('aria-hidden') !== 'true') {
                var directText = '';
                for (var cn = 0; cn < el.childNodes.length; cn++) {
                  if (el.childNodes[cn].nodeType === 3) directText += el.childNodes[cn].nodeValue || '';
                }
                directText = directText.trim();
                if (directText.length > 0 && (item.lowContrastNodes.length < 8 || item.complexBgTextNodes.length < 16)) {
                  var parseRgba = function(str) {
                    var m = (str || '').match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/);
                    if (!m) return null;
                    return [parseFloat(m[1]) / 255, parseFloat(m[2]) / 255, parseFloat(m[3]) / 255, m[4] !== undefined ? parseFloat(m[4]) : 1];
                  };
                  var over = function(f, b) {
                    var oa = f[3] + b[3] * (1 - f[3]);
                    if (oa <= 1e-6) return [0, 0, 0, 0];
                    return [(f[0]*f[3] + b[0]*b[3]*(1-f[3]))/oa, (f[1]*f[3] + b[1]*b[3]*(1-f[3]))/oa, (f[2]*f[3] + b[2]*b[3]*(1-f[3]))/oa, oa];
                  };
                  var fg = parseRgba(cs.color);
                  if (fg && fg[3] > 0.01) {
                    var effOpacity = 1;
                    var layers = [];
                    var complexBg = false;
                    var cur = el;
                    while (cur && cur.nodeType === 1) {
                      var ccs = doc.defaultView.getComputedStyle(cur);
                      effOpacity *= parseFloat(ccs.opacity || '1');
                      if (ccs.backgroundImage && ccs.backgroundImage !== 'none') complexBg = true;
                      if ((ccs.backdropFilter && ccs.backdropFilter !== 'none') || (ccs.mixBlendMode && ccs.mixBlendMode !== 'normal')) complexBg = true;
                      var bgc = parseRgba(ccs.backgroundColor);
                      if (bgc && bgc[3] > 0.005) layers.push(bgc);
                      if (bgc && bgc[3] >= 0.995) break;
                      cur = cur.parentElement;
                    }
                    if (effOpacity > 0.05) {
                      var effFg = [fg[0], fg[1], fg[2], fg[3] * effOpacity];
                      var fpx = parseFloat(cs.fontSize || '14') || 14;
                      var fw = parseInt(cs.fontWeight || '400', 10) || 400;
                      if (complexBg) {
                        if (item.complexBgTextNodes.length < 16) {
                          var ifr = iframe.getBoundingClientRect();
                          item.complexBgTextNodes.push({
                            pcId: pcId,
                            text: directText.slice(0, 32),
                            fg: [Math.round(effFg[0]*255), Math.round(effFg[1]*255), Math.round(effFg[2]*255), Math.round(effFg[3]*1000)/1000],
                            fontSize: Math.round(fpx * 10) / 10,
                            fontWeight: fw,
                            rect: {
                              x: Math.round(ifr.left + r.left),
                              y: Math.round(ifr.top + r.top),
                              w: Math.round(r.width),
                              h: Math.round(r.height)
                            }
                          });
                        }
                      } else if (layers.length > 0) {
                        var bgAcc = [1, 1, 1, 1];
                        for (var li = layers.length - 1; li >= 0; li--) bgAcc = over(layers[li], bgAcc);
                        var cf = over(effFg, bgAcc);
                        var lin = function(c) { return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
                        var l1 = 0.2126*lin(cf[0]) + 0.7152*lin(cf[1]) + 0.0722*lin(cf[2]);
                        var l2 = 0.2126*lin(bgAcc[0]) + 0.7152*lin(bgAcc[1]) + 0.0722*lin(bgAcc[2]);
                        var ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
                        var isLarge = fpx >= 18.66 || (fpx >= 14 && fw >= 700);
                        var minRatio = isLarge ? 3.0 : 4.5;
                        if (ratio < minRatio && item.lowContrastNodes.length < 8) {
                          item.lowContrastNodes.push({
                            pcId: pcId,
                            text: directText.slice(0, 32),
                            contrastRatio: Math.round(ratio * 100) / 100,
                            requiredRatio: minRatio,
                            fontSize: Math.round(fpx * 10) / 10,
                            fontWeight: fw
                          });
                        }
                      }
                    }
                  }
                }
              }
            }
          }
        } catch (e) {
          item.passed = false;
        }
        if (item.horizontalOverflow || item.verticalClipped || item.zeroSize || item.clippedNodes.length > 0 || item.smallTouchTargets.length > 0) {
          item.passed = false;
          if (badge) {
            badge.className = 'dw-badge dw-badge-warn';
            var tags = [];
            if (item.horizontalOverflow) tags.push('OVERFLOW +' + item.overflowPx + 'px');
            if (item.verticalClipped) tags.push('V-CLIP');
            if (item.zeroSize) tags.push('0x0');
            if (item.clippedNodes.length) tags.push('CLIPPED');
            if (item.smallTouchTargets.length) tags.push((vw >= 960 ? '<24px HIT' : '<44px HIT'));
            badge.textContent = tags.join(' · ');
          }
        }
        results.push(item);
      }
      var existing = document.getElementById('dw-matrix-report');
      if (existing) existing.remove();
      var script = document.createElement('script');
      script.id = 'dw-matrix-report';
      script.type = 'application/json';
      script.textContent = JSON.stringify({
        tileCount: results.length,
        passedCount: results.filter(function(r) { return r.passed; }).length,
        failedCount: results.filter(function(r) { return !r.passed; }).length,
        tiles: results
      });
      document.body.appendChild(script);
      document.documentElement.dataset.dwMatrixReady = 'true';
    }
    window.addEventListener('load', function() { setTimeout(auditAll, 60); });
  })();
  </script>
</body>
</html>
"#,
    );

    (out, sheet_w, sheet_h)
}

fn write_html_node_with_root_overrides(
    out: &mut String,
    node: &HtmlNode,
    indent_lvl: usize,
    mount: &MountCodegen,
    extra_root_classes: &[String],
    force_dialog_open: bool,
) {
    if extra_root_classes.is_empty() && !force_dialog_open {
        write_html_node(out, node, indent_lvl, mount);
        return;
    }
    if let HtmlNode::Element {
        tag,
        class_name,
        attrs,
        children,
        source_id,
        ..
    } = node
    {
        if is_dangerous_html_tag(tag) || !is_safe_html_tag_name(tag) {
            return;
        }
        let mut merged_class = class_name.clone();
        for cls in extra_root_classes {
            if !merged_class.is_empty() {
                merged_class.push(' ');
            }
            merged_class.push_str(cls);
        }
        out.push_str(&format!("<{tag} class=\"{}\"", escape_html(&merged_class)));
        if !source_id.is_empty() {
            out.push_str(&format!(" data-pc-id=\"{}\"", escape_html(source_id)));
        }
        let mut has_open = false;
        for (k, v) in attrs {
            if !is_safe_html_attr_name(k) || is_dangerous_html_attr(k, v) {
                continue;
            }
            if k == "open" {
                has_open = true;
            }
            out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
        }
        if force_dialog_open && tag == "dialog" && !has_open {
            out.push_str(" open=\"\"");
        }
        out.push('>');
        for ch in children {
            write_html_node(out, ch, indent_lvl + 1, mount);
        }
        if !(children.is_empty() && is_void_html_tag(tag)) {
            out.push_str(&format!("</{tag}>"));
        }
    } else {
        write_html_node(out, node, indent_lvl, mount);
    }
}

fn write_html_node(out: &mut String, node: &HtmlNode, indent_lvl: usize, mount: &MountCodegen) {
    // Whitespace between and inside elements is content in HTML (inline runs, `white-space: pre`,
    // textarea values), so nodes are written back to back: only top-level frames get a line each.
    let nl = if indent_lvl <= 1 { "\n" } else { "" };
    match node {
        HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            source_id,
            ..
        } => {
            if is_dangerous_html_tag(tag) || !is_safe_html_tag_name(tag) {
                return;
            }
            out.push_str(&format!("<{tag} class=\"{}\"", escape_html(class_name)));
            if !source_id.is_empty() {
                out.push_str(&format!(" data-pc-id=\"{}\"", escape_html(source_id)));
            }
            for (k, v) in attrs {
                if !is_safe_html_attr_name(k) || is_dangerous_html_attr(k, v) {
                    continue;
                }
                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
            }
            out.push('>');
            for ch in children {
                write_html_node(out, ch, indent_lvl + 1, mount);
            }
            // Void elements take no end tag: `</br>` is read as a second `<br>`.
            if !(children.is_empty() && is_void_html_tag(tag)) {
                out.push_str(&format!("</{tag}>"));
            }
            out.push_str(nl);
        }
        HtmlNode::Text {
            value, class_name, ..
        } => {
            if let Some(cls) = class_name {
                out.push_str(&format!(
                    "<span class=\"{cls}\">{}</span>{nl}",
                    escape_html(value)
                ));
            } else {
                out.push_str(&format!("{}{nl}", escape_html(value)));
            }
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } => {}
        HtmlNode::MountedTarget {
            target,
            component_name,
            source_file,
            class_name,
            params,
            bindings,
            variants,
            children,
            ..
        } => {
            let mc = mount.resolve_for_target(target);
            let iface = mount
                .interface_for(source_file, component_name)
                .or_else(|| mc.interface_for(source_file, component_name));
            let role_key = mc
                .role_constraint_key
                .as_deref()
                .or(mount.role_constraint_key.as_deref());

            if let Some(ref ext) = mc.bundle_extension {
                let stem = mount_bundle_stem(source_file, component_name);
                let mut role_pairs = Vec::new();
                for (raw_key, binding) in bindings {
                    let spec = iface.and_then(|mi| {
                        mi.params.iter().find(|p| {
                            p.name == *raw_key
                                || p.name.rsplit('.').next() == Some(raw_key.as_str())
                        })
                    });
                    if let Some(role_name) = role_key.and_then(|rk| {
                        spec.and_then(|s| s.constraints.get(rk))
                            .and_then(Value::as_str)
                    }) {
                        let val_str = match binding {
                            BindingSource::Token { id, .. } => {
                                format!("var(--{})", sanitize_css_var(id))
                            }
                            BindingSource::Literal { value }
                            | BindingSource::HostProp { fallback: value, .. } => {
                                value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())
                            }
                        };
                        role_pairs.push(format!("{role_name}:{val_str}"));
                    }
                }
                let roles_attr = if role_pairs.is_empty() {
                    String::new()
                } else {
                    format!(" roles=\"{}\"", escape_html(&role_pairs.join(";")))
                };
                if children.is_empty() {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" src=\"./{stem}{ext}\"{roles_attr}></{}>{nl}",
                        mc.html_tag, mc.html_tag
                    ));
                } else {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-dw-wrapper=\"true\" src=\"./{stem}{ext}\"{roles_attr}><div data-dw-layer=\"content\" style=\"position:relative;z-index:1\">",
                        mc.html_tag
                    ));
                    for ch in children {
                        write_html_node(out, ch, indent_lvl + 1, mount);
                    }
                    out.push_str(&format!("</div></{}>{nl}", mc.html_tag));
                }
            } else {
                let params_attr =
                    escape_html(&serde_json::to_string(params).unwrap_or_else(|_| "{}".to_string()));
                let variants_attr = escape_html(
                    &serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string()),
                );
                if children.is_empty() {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-target=\"{target}\" data-design=\"{component_name}\" data-params=\"{params_attr}\" data-variants=\"{variants_attr}\"></{}>{nl}",
                        mc.html_tag, mc.html_tag
                    ));
                } else {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-dw-wrapper=\"true\" data-target=\"{target}\" data-design=\"{component_name}\" data-params=\"{params_attr}\" data-variants=\"{variants_attr}\"><div data-dw-layer=\"content\" style=\"position:relative;z-index:1\">",
                        mc.html_tag
                    ));
                    for ch in children {
                        write_html_node(out, ch, indent_lvl + 1, mount);
                    }
                    out.push_str(&format!("</div></{}>{nl}", mc.html_tag));
                }
            }
        }
    }
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr"
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_jsx_text(s: &str) -> String {
    escape_html(s)
        .replace('{', "&#123;")
        .replace('}', "&#125;")
}

fn is_safe_js_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn is_dangerous_html_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "script" | "iframe" | "object" | "embed" | "base" | "meta" | "link" | "style"
    )
}

fn is_safe_html_tag_name(tag: &str) -> bool {
    let mut chars = tag.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ':')
}

fn is_safe_html_attr_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
}

fn is_dangerous_html_attr(name: &str, value: &str) -> bool {
    let lower_name = name.to_ascii_lowercase();
    if lower_name.starts_with("on") {
        return true;
    }
    if matches!(
        lower_name.as_str(),
        "href" | "src" | "action" | "formaction" | "xlink:href" | "poster" | "srcdoc"
    ) {
        if lower_name == "srcdoc" {
            return true;
        }
        let cleaned: String = value
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
            .collect::<String>()
            .to_ascii_lowercase();
        if cleaned.starts_with("javascript:")
            || cleaned.starts_with("vbscript:")
            || cleaned.starts_with("data:text/html")
        {
            return true;
        }
    }
    false
}

fn escape_style_text(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes
            .get(i..i + 7)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"</style"))
        {
            out.push_str("<\\/style");
            i += 7;
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod portable_variant_tests {
    use super::lower_html_css;
    use paperclip::semantic::{MemoryFileLoader, PcGraph};

    #[test]
    fn portable_semantic_triggers_compile_to_pure_css_and_combos() {
        let src = r#"
target html

public component Card {
  variant hovered trigger { hover }
  variant dark trigger { dark }
  variant compact trigger { compact }

  render article root {
    style {
      background: #ffffff
    }
    style variant dark {
      background: #0f1218
    }
    style variant hovered {
      transform: scale(1.02)
    }
    style variant dark + hovered {
      background: #1a2130
    }
    style variant compact {
      padding: 8px
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("card.pc", src);
        let graph = PcGraph::load("card.pc", &loader).expect("parse card.pc");
        let out = lower_html_css(&graph).expect("lower html");
        assert!(
            out.css.contains(":hover"),
            "semantic `hover` should emit :hover:\n{}",
            out.css
        );
        assert!(
            out.css.contains("(prefers-color-scheme: dark)"),
            "semantic `dark` should emit prefers-color-scheme media query:\n{}",
            out.css
        );
        assert!(
            out.css.contains("(width < 640px)"),
            "semantic `compact` should emit compact breakpoint:\n{}",
            out.css
        );
        assert!(
            out.css.contains(".v-dark.v-hovered") || out.css.contains(".v-hovered.v-dark"),
            "combo `dark + hovered` should emit combined forced-preview class:\n{}",
            out.css
        );
    }

    #[test]
    fn bidirectional_provenance_tracks_cross_file_instances_and_preserves_slot_caller_origin() {
        use super::{ComponentRefMeta, HtmlNode};

        let ui_src = r#"
target html

public component Card {
  render section cardRoot {
    div innerBox {
      slot body
    }
  }
}
"#;
        let page_src = r#"
target html
import "./ui.pc" as ui

public component Page {
  render main pageRoot {
    ui.Card firstCard {
      insert body {
        span callerBadge {
          text "Hello"
        }
      }
    }
    ui.Card secondCard {
      insert body {
        span secondBadge {
          text "World"
        }
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("ui.pc", ui_src)
            .with_file("page.pc", page_src);
        let graph = PcGraph::load("page.pc", &loader).expect("load graph");
        let out = lower_html_css(&graph).expect("lower html");
        assert_eq!(out.components.len(), 1);
        let page_root = &out.components[0].root;
        let HtmlNode::Element {
            source_file,
            instance_path,
            children,
            ..
        } = page_root
        else {
            panic!("expected page root element");
        };
        assert_eq!(source_file.as_deref(), Some("page.pc"));
        assert!(instance_path.is_empty());
        assert_eq!(children.len(), 2);

        // First instance root must carry caller provenance + component_ref pointing to ui.pc::Card
        let HtmlNode::Element {
            source_id: first_sid,
            virt_id: first_vid,
            source_file: first_file,
            instance_path: first_inst_path,
            component_ref: first_cref,
            children: first_children,
            ..
        } = &children[0]
        else {
            panic!("expected firstCard element");
        };
        assert_eq!(first_file.as_deref(), Some("page.pc"));
        assert_eq!(first_vid, first_sid);
        assert!(first_inst_path.is_empty());
        assert_eq!(
            first_cref.as_ref(),
            Some(&ComponentRefMeta {
                file: "ui.pc".to_string(),
                name: "Card".to_string(),
            })
        );

        // Second instance root has a distinct source_id & virt_id
        let HtmlNode::Element {
            source_id: second_sid,
            virt_id: second_vid,
            children: second_children,
            ..
        } = &children[1]
        else {
            panic!("expected secondCard element");
        };
        assert_ne!(first_sid, second_sid);
        assert_ne!(first_vid, second_vid);

        // Inner shadow `innerBox` nodes from ui.pc share AST source_id, but get unique virt_ids & instance_paths!
        let HtmlNode::Element {
            source_id: inner1_sid,
            virt_id: inner1_vid,
            source_file: inner1_file,
            instance_path: inner1_path,
            children: inner1_children,
            ..
        } = &first_children[0]
        else {
            panic!("expected first innerBox");
        };
        let HtmlNode::Element {
            source_id: inner2_sid,
            virt_id: inner2_vid,
            source_file: inner2_file,
            instance_path: inner2_path,
            ..
        } = &second_children[0]
        else {
            panic!("expected second innerBox");
        };
        assert_eq!(inner1_sid, inner2_sid, "same AST node in ui.pc");
        assert_ne!(inner1_vid, inner2_vid, "unique virt_ids per instance");
        assert_eq!(inner1_vid, &format!("{first_sid}.{inner1_sid}"));
        assert_eq!(inner2_vid, &format!("{second_sid}.{inner2_sid}"));
        assert_eq!(inner1_file.as_deref(), Some("ui.pc"));
        assert_eq!(inner2_file.as_deref(), Some("ui.pc"));
        assert_eq!(inner1_path, &vec![first_sid.clone()]);
        assert_eq!(inner2_path, &vec![second_sid.clone()]);

        // Slotted `callerBadge` inside `innerBox` is framed by SlotStart/SlotEnd comment anchors
        // and MUST preserve caller provenance (`page.pc`, empty instance_path)!
        assert_eq!(inner1_children.len(), 3, "SlotStart + callerBadge + SlotEnd");
        match &inner1_children[0] {
            HtmlNode::SlotStart {
                virt_id,
                name,
                owner_virt_id,
                state,
                ..
            } => {
                assert_eq!(name, "body");
                assert_eq!(*state, super::SlotState::Filled);
                assert_eq!(owner_virt_id.as_deref(), Some(first_vid.as_str()));
                assert!(virt_id.starts_with(&format!("{first_vid}.")));
            }
            other => panic!("expected SlotStart anchor, got {other:?}"),
        }
        let HtmlNode::Element {
            source_id: badge_sid,
            virt_id: badge_vid,
            source_file: badge_file,
            instance_path: badge_path,
            ..
        } = &inner1_children[1]
        else {
            panic!("expected callerBadge inside slot");
        };
        assert_eq!(badge_file.as_deref(), Some("page.pc"));
        assert!(badge_path.is_empty(), "slotted caller node keeps caller instance_path");
        assert_eq!(badge_vid, badge_sid);
        assert!(matches!(inner1_children[2], HtmlNode::SlotEnd { .. }));
    }

    #[test]
    fn blend_time_and_multistop_transitions_lower_to_multichild_css_keyframes_and_timelines() {
        let src = r#"
target html

public component LaunchCard {
  variant lift
  variant peak
  variant launched

  transition lift -> peak {
    motion: spring(duration: 0.45s, bounce: 0.22)
  }

  transition * -> launched {
    duration: 1.2s
    30% -> lift
    70% -> peak
  }

  blend time {
    duration: 2s
    loop: infinite
    easing: easeInOut
    0% -> *
    35% -> lift
    70% -> peak
    100% -> *
  }

  render article card {
    style {
      transform: translateY(0px) scale(1)
      opacity: 1
    }
    style variant lift {
      transform: translateY(-6px) scale(1.01)
    }
    style variant peak {
      transform: translateY(-12px) scale(1.03)
    }
    style variant launched {
      opacity: 0.92
    }

    div badge {
      style {
        opacity: 0.6
        transform: translateX(0px)
      }
      style variant lift {
        opacity: 0.9
        transform: translateX(4px)
      }
      style variant peak {
        opacity: 1
        transform: translateX(8px)
      }
      text "READY"
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("launch.pc", src);
        let graph = PcGraph::load("launch.pc", &loader).expect("parse launch.pc");
        let out = lower_html_css(&graph).expect("lower launch.pc");

        // 1. Multi-child @keyframes emitted for BOTH root (`card`) and child (`badge`)!
        let time_kfs: Vec<&String> = out
            .keyframes
            .iter()
            .filter(|k| k.contains("pc_blend_LaunchCard"))
            .collect();
        assert_eq!(
            time_kfs.len(),
            2,
            "expected root + child blend time keyframes, got: {time_kfs:#?}"
        );
        // 2. Per-segment spring easing (`transition lift -> peak`) lowers to CSS `linear(...)`!
        assert!(
            time_kfs[0].contains("animation-timing-function: linear("),
            "expected spring linear() timing function inside @keyframes: {}",
            time_kfs[0]
        );
        // 3. Multi-stop transition (`transition * -> launched`) emits transition @keyframes!
        assert!(
            out.keyframes.iter().any(|k| k.contains("pc_tr_LaunchCard")),
            "expected multi-stop transition keyframes, got: {:#?}",
            out.keyframes
        );
        // 4. CSS includes `animation:` declaration and `prefers-reduced-motion: reduce` guard!
        assert!(out.css.contains("animation: "), "expected CSS animation rule:\n{}", out.css);
        assert!(
            out.css.contains("prefers-reduced-motion: reduce"),
            "expected reduced-motion guard:\n{}",
            out.css
        );
        // 5. Compiled timeline metadata populates stops, keyframes, and keyframeNames for Studio scrubbing!
        assert_eq!(out.timelines.len(), 2, "expected 1 transition + 1 time timeline");
        let tl = out
            .timelines
            .iter()
            .find(|t| t.driver == "time")
            .expect("expected driver == time timeline");
        assert_eq!(tl.component_name, "LaunchCard");
        assert_eq!(tl.driver, "time");
        assert!((tl.duration_seconds - 2.0).abs() < 1e-6);
        assert_eq!(tl.loop_mode, "loop");
        assert_eq!(tl.stops.len(), 4);
        assert_eq!(tl.stops[1].state, "lift");
        assert!((tl.stops[1].time_seconds - 0.7).abs() < 1e-6);
        assert_eq!(tl.stops[2].state, "peak");
        assert!((tl.stops[2].time_seconds - 1.4).abs() < 1e-6);
        assert_eq!(tl.keyframe_names.len(), 2);
        assert!(
            tl.keyframes.len() >= 6,
            "expected root + child keyframes, got {}",
            tl.keyframes.len()
        );
        // 6. Zero prop leakage: `lift` & `peak` are blend-driven, NOT public React props, while `launched` IS!
        let tsx = super::emit_react_tsx(&out, "./launch.pc.css");
        assert!(!tsx.contains("lift?: boolean"), "blend-only variant leaked into React props:\n{tsx}");
        assert!(!tsx.contains("peak?: boolean"), "blend-only variant leaked into React props:\n{tsx}");
        assert!(tsx.contains("launched?: boolean"), "real public variant missing from React props:\n{tsx}");
    }

    #[test]
    fn motion_compiler_11_of_10_minimal_keyframes_parallel_blends_stagger_hover_and_prop_scrub() {
        let src = r#"
target html

public component OrbitalDeck {
  prop progress = 0.25

  variant floatUp
  variant glowPulse
  variant hovered trigger { ":hover" }
  variant pop
  variant full

  transition * -> hovered {
    duration: 0.4s
    40% -> pop
  }

  blend time {
    duration: 3s
    loop: infinite
    stagger: 80ms
    0% -> *
    50% -> floatUp
    100% -> *
  }

  blend time {
    duration: 0.9s
    loop: pingpong
    0% -> *
    100% -> glowPulse
  }

  blend progress {
    0 -> *
    1 -> full
  }

  render section deck {
    style {
      display: flex
      overflow: hidden
      font-family: Inter
      transform: translateY(0px)
      opacity: 0.8
    }
    style variant floatUp {
      transform: translateY(-8px)
    }
    style variant glowPulse {
      opacity: 1
    }
    style variant pop {
      transform: scale(1.04)
    }
    style variant hovered {
      transform: scale(1.02)
    }

    // Two unnamed `div` siblings animating the same pose must NEVER collide in @keyframes!
    div {
      style {
        display: block
        transform: translateX(0px)
      }
      style variant floatUp {
        transform: translateX(6px)
      }
    }
    div {
      style {
        animation-delay: 120ms
        transform: translateX(0px)
      }
      style variant floatUp {
        transform: translateX(-6px)
      }
    }

    div gauge {
      style {
        width: 0%
      }
      style variant full {
        width: 100%
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("deck.pc", src);
        let graph = PcGraph::load("deck.pc", &loader).expect("parse deck.pc");

        // Validate against html_target_schema() -> zero warnings/errors for built-in & prop drivers!
        let mut reg = paperclip::TargetSchemaRegistry::new();
        reg.register(crate::html_target_schema());
        let diags = paperclip::validate_graph(&graph, &reg);
        assert!(
            diags.is_empty(),
            "expected clean validation for time + prop blend drivers, got: {diags:#?}"
        );

        let out = lower_html_css(&graph).expect("lower deck.pc");

        // 1. Minimal `*` base stop: static `display`, `overflow`, `font-family` must NOT bloat @keyframes!
        let root_kf = out
            .keyframes
            .iter()
            .find(|k| k.contains("@keyframes pc_blend_OrbitalDeck_0"))
            .expect("expected root blend 0 keyframes");
        assert!(root_kf.contains("transform: translateY(0px);"), "animated base prop kept:\n{root_kf}");
        assert!(!root_kf.contains("display:"), "static display bloated @keyframes:\n{root_kf}");
        assert!(!root_kf.contains("overflow:"), "static overflow bloated @keyframes:\n{root_kf}");
        assert!(!root_kf.contains("font-family:"), "static font-family bloated @keyframes:\n{root_kf}");

        // 2. Two unnamed `div` siblings get distinct collision-free keyframe names!
        let div_kfs: Vec<&String> = out
            .keyframes
            .iter()
            .filter(|k| k.contains("@keyframes pc_blend_OrbitalDeck_div_"))
            .collect();
        assert_eq!(div_kfs.len(), 2, "expected 2 distinct sibling keyframes, got: {div_kfs:#?}");
        assert_ne!(
            div_kfs[0].lines().next(),
            div_kfs[1].lines().next(),
            "unnamed siblings must not share @keyframes name"
        );

        // 3. Parallel `blend time` rules on the root element merge into ONE comma-separated `animation:`!
        let root_sel = format!(".{}", out.components[0].root_class);
        let root_anim_rule = out
            .rules
            .iter()
            .find(|r| {
                r.selector == root_sel
                    && r.media.is_none()
                    && r.declarations.iter().any(|(k, _)| k == "animation")
            })
            .expect("expected root animation rule");
        let root_anim_val = &root_anim_rule
            .declarations
            .iter()
            .find(|(k, _)| k == "animation")
            .unwrap()
            .1;
        assert!(
            root_anim_val.contains("pc_blend_OrbitalDeck_0")
                && root_anim_val.contains("pc_blend_OrbitalDeck_1")
                && root_anim_val.contains(", "),
            "expected merged comma-separated parallel animations, got: {root_anim_val}"
        );

        // 4. Child explicit delay (120ms) + stagger (80ms * ordinal 2 = 160ms -> 0.28s) reflected in animation shorthand!
        assert!(
            out.css.contains("0.28s infinite both"),
            "expected combined child delay + stagger (0.28s) in CSS:\n{}",
            out.css
        );

        // 5. Multi-stop transition `* -> hovered` expands `:hover` pseudo-selector + reduced-motion guard!
        assert!(
            out.css.contains(&format!("{root_sel}:hover")),
            "expected `:hover` trigger expansion on multi-stop transition:\n{}",
            out.css
        );
        assert!(
            out.css.contains("animation-duration: 0.01ms"),
            "expected reduced-motion snap for multi-stop transition:\n{}",
            out.css
        );

        // 6. Zero-JS `blend progress` lowers to paused negative calc() delay + React `--pc-progress` style binding!
        assert!(
            out.css.contains("calc(clamp(0, var(--pc-progress, 0.25), 0.9999) * -1s) 1 both paused"),
            "expected zero-JS prop scrub CSS:\n{}",
            out.css
        );
        let tsx = super::emit_react_tsx(&out, "./deck.pc.css");
        assert!(
            tsx.contains("\"--pc-progress\""),
            "expected React TSX to bind `--pc-progress` dynamic CSS var:\n{tsx}"
        );
    }

    #[test]
    fn inline_stop_with_easing_and_cross_file_transition_extends_compile_and_roundtrip() {
        let motion_src = r#"
public token bouncy = spring(duration: 0.48s, bounce: 0.24)

public transition hoverLift {
  motion: spring(duration: 0.35s, bounce: 0.18)
}
"#;
        let card_src = r#"
target html
import "./motion.pc" as motion

public component Card {
  variant hovered trigger { ":hover" }
  variant lift
  variant peak

  transition * <-> hovered extends motion.hoverLift

  blend time {
    duration: 2s
    loop: infinite
    0% -> *
    35% -> lift with easeOut
    70% -> peak with motion.bouncy
    100% -> * with easeIn
  }

  render article root {
    style { transform: translateY(0px) }
    style variant hovered { transform: translateY(-2px) }
    style variant lift { transform: translateY(-6px) }
    style variant peak { transform: translateY(-14px) }
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("motion.pc", motion_src)
            .with_file("card.pc", card_src);
        let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");

        let mut reg = paperclip::TargetSchemaRegistry::new();
        reg.register(crate::html_target_schema());
        let diags = paperclip::validate_graph(&graph, &reg);
        assert!(diags.is_empty(), "expected 0 diagnostics, got: {diags:#?}");

        // Formatter roundtrip is strictly idempotent!
        let formatted1 = paperclip::format_source(card_src, "card.pc").expect("format 1");
        let formatted2 = paperclip::format_source(&formatted1, "card.pc").expect("format 2");
        assert_eq!(formatted1, formatted2, "format_source must be idempotent");
        assert!(formatted1.contains("extends motion.hoverLift"));
        assert!(formatted1.contains("70% -> peak with motion.bouncy"));

        let out = lower_html_css(&graph).expect("lower card.pc");
        // `transition * <-> hovered extends motion.hoverLift` emitted CSS spring transition!
        assert!(
            out.css.contains("transition: all 0.35s linear("),
            "expected inherited spring transition from motion.hoverLift:\n{}",
            out.css
        );
        // Inline `with <curve>` placed on arrival stop maps onto the preceding keyframe segment:
        // - 0% governs 0% -> 35% (easeOut -> ease-out)
        // - 35% governs 35% -> 70% (motion.bouncy -> linear(...))
        // - 70% governs 70% -> 100% (easeIn -> ease-in)
        let kf = out
            .keyframes
            .iter()
            .find(|k| k.contains("@keyframes pc_blend_Card_0"))
            .expect("expected blend keyframes");
        assert!(kf.contains("animation-timing-function: ease-out;"), "missing 0%->35% ease-out:\n{kf}");
        assert!(kf.contains("animation-timing-function: linear("), "missing 35%->70% spring:\n{kf}");
        assert!(kf.contains("animation-timing-function: ease-in;"), "missing 70%->100% ease-in:\n{kf}");
    }

    #[test]
    fn expanded_child_component_prop_defaults_do_not_leak_host_props_into_parent_react_tsx() {
        let src = r#"
target html

public component MetricTile {
  prop label: string = "Latency"
  prop tint: color = #38bdf8
  render div tile {
    span badge {
      style { color: tint }
      text label
    }
  }
}

public component DashboardApp {
  render main shell {
    MetricTile tileA(label: "Uptime", tint: #22c55e)
    MetricTile tileB
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("app.pc", src);
        let graph = PcGraph::load("app.pc", &loader).expect("load app.pc");
        let out = lower_html_css(&graph).expect("lower app.pc");
        let tsx = super::emit_react_tsx(&out, "./app.css");
        // Find DashboardApp's function body and verify it NEVER references `props.tint` or `props.label`
        let app_start = tsx
            .find("export const DashboardApp")
            .expect("DashboardApp export");
        let app_slice = &tsx[app_start..];
        assert!(
            !app_slice.contains("props.tint") && !app_slice.contains("props.label"),
            "expanded child prop defaults leaked onto enclosing DashboardApp props:\n{app_slice}"
        );
    }
}

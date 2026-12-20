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


mod lower;
mod preview_emit;
mod react_emit;
mod style_values;
#[cfg(test)]
mod tests;

use lower::*;
use preview_emit::*;
use react_emit::*;
use style_values::*;
pub use preview_emit::{emit_html_matrix_sheet, emit_html_preview, emit_html_preview_with};
pub use react_emit::{
    emit_react_dts, emit_react_dts_with_import_ext, emit_react_tsx, emit_react_tsx_with,
    emit_react_tsx_with_options, MountCodegen, ReactCodegenOptions,
};
pub use style_values::{
    extract_frame_bounds, motion_expr_to_css_transition, validate_emitted_css_vars,
};

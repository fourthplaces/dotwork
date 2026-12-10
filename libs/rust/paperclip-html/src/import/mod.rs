//! Deterministic HTML / JSX + Tailwind CSS + CSS -> Canonical Paperclip (`.pc`) translator.
//!
//! Pure and zero-I/O (Dotwork-agnostic, lives in `paperclip-html`):
//! - Parses constrained HTML/JSX fragments, `<style>` blocks, inline `style="..."`, and
//!   Tailwind utility classes (`class` / `className`).
//! - Snaps colors (semantic names + perceptual RGB/OKLab distance), spacing, radii, font sizes,
//!   and opacities onto the workspace's canonical `tokens.pc` token catalog.
//! - Lifts `hover:`, `active:`, `focus:`, `focus-within:`, `disabled:`, `checked:`, `open:`,
//!   `dark:`, `light:`, `rtl:`, and declared custom variants (`data-variant-<group>="a | b"`)
//!   into native Paperclip `style variant <name>` blocks.
//! - Supports emitting `target html`, `target swiftui`, and `target compose` `.pc` files from
//!   the exact same familiar HTML+Tailwind input.
//! - Also converts CSS `:root` / `@theme` custom properties into canonical `tokens.pc`.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::{parse_document, Expr};
use serde::{Deserialize, Serialize};

mod emit;
mod html_css;
mod keyframes;
mod mixins;
mod tailwind;
#[cfg(test)]
mod tests;

pub(crate) use html_css::{
    LensHtmlElement, LensHtmlNode, decode_element_styles_for_lens, default_for_prop_for_lens,
    parse_html_nodes_for_lens, parse_prop_interpolation_for_lens, to_camel_case_for_lens,
};
use emit::{emit_ir_html, emit_ir_native};
use html_css::{
    CssRuleBlock, HtmlAstNode, HtmlElement, extract_style_blocks, find_effective_root_element,
    match_css_rule, parse_css_declarations, parse_css_rules, parse_html_nodes, unwrap_jsx_return,
};
use keyframes::{emit_blend_time_blocks, parse_css_keyframes, synthesize_portable_blends};
use mixins::{apply_external_style_mixins, css_initial_reset, extract_local_dry_mixins};
use tailwind::{apply_tailwind_class, snap_css_value};

/// Output Paperclip target for translated `.pc` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportTarget {
    #[default]
    Html,
    SwiftUi,
    Compose,
}

impl ImportTarget {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "html" | "web" | "react" => Ok(Self::Html),
            "swiftui" | "ios" | "apple" => Ok(Self::SwiftUi),
            "compose" | "android" | "kotlin" => Ok(Self::Compose),
            other => Err(format!(
                "Unknown import target \"{other}\". Expected html, swiftui, or compose."
            )),
        }
    }

    pub fn directive(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::SwiftUi => "swiftui",
            Self::Compose => "compose",
        }
    }
}

/// Semantic category of a token in `tokens.pc` used for accurate snapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    Color,
    Spacing,
    Radius,
    FontSize,
    Opacity,
    Width,
    Other,
}

/// Single token entry extracted from an existing `tokens.pc`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenEntry {
    pub name: String,
    pub raw_value: String,
    pub kind: TokenKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgb: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub px: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
}

/// Token catalog parsed from a workspace's single `tokens.pc`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCatalog {
    pub entries: Vec<TokenEntry>,
}

impl TokenCatalog {
    /// Parse a `tokens.pc` file's public tokens into a snapping catalog.
    pub fn from_tokens_pc(source: &str) -> Self {
        let mut entries = Vec::new();
        let Ok(doc) = parse_document(source, "tokens.pc") else {
            return Self::default();
        };
        // First pass: capture raw name -> expr for resolving alias tokens (e.g. dangerInk = accentInk).
        let mut expr_map: BTreeMap<String, Expr> = BTreeMap::new();
        for tok in &doc.tokens {
            expr_map.insert(tok.name.clone(), tok.value.clone());
        }
        for tok in &doc.tokens {
            let resolved = resolve_token_expr(&tok.value, &expr_map, 0);
            let raw_value = format_expr_compact(&resolved);
            let rgb = parse_color_rgb(&raw_value);
            let (px, number) = match &resolved {
                Expr::Measurement { value, unit } => {
                    if unit == "px" {
                        (Some(*value), Some(*value))
                    } else if unit == "rem" {
                        (Some(*value * 16.0), Some(*value))
                    } else {
                        (None, Some(*value))
                    }
                }
                Expr::Number(n) => (None, Some(*n)),
                _ => (None, None),
            };
            let kind = classify_token_kind(&tok.name, rgb.is_some(), px, number);
            entries.push(TokenEntry {
                name: tok.name.clone(),
                raw_value,
                kind,
                rgb,
                px,
                number,
            });
        }
        Self { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look up a token by exact, camelCase, or kebab-case alias.
    pub fn find_by_name(&self, query: &str) -> Option<&TokenEntry> {
        let norm = normalize_ident_key(query);
        self.entries
            .iter()
            .find(|e| normalize_ident_key(&e.name) == norm)
            .or_else(|| {
                // Common semantic & shadcn/ui aliases (e.g. `muted-foreground` -> `inkMuted`, `primary-foreground` -> `accentInk`)
                let aliases: &[&str] = match norm.as_str() {
                    "muted" | "mutedforeground" | "textmuted" | "secondaryink" | "textsecondary" => {
                        &["inkmuted", "textsecondary", "muted"]
                    }
                    "primary" | "brand" => &["accent", "accentprimary", "primary"],
                    "onaccent" | "primaryink" | "primaryforeground" | "accentforeground" => {
                        &["accentink", "onaccent"]
                    }
                    "destructive" | "error" => &["danger", "error", "destructive"],
                    "ondanger" | "destructiveink" | "destructiveforeground" => {
                        &["dangerink", "ondanger", "accentink"]
                    }
                    "card" | "background" | "bg" => &["surface", "bgcard", "ground"],
                    "surface2" | "subtle" | "secondary" | "cardalt" => {
                        &["surfacealt", "bgcardalt", "fill", "well"]
                    }
                    "foreground" | "fg" | "text" | "cardforeground" | "secondaryforeground" => {
                        &["ink", "textprimary", "foreground"]
                    }
                    "ring" | "focus" => &["accent", "focus"],
                    _ => &[],
                };
                for alias in aliases {
                    if let Some(found) = self
                        .entries
                        .iter()
                        .find(|e| normalize_ident_key(&e.name) == *alias)
                    {
                        return Some(found);
                    }
                }
                None
            })
    }

    /// Snap an RGB color to the closest color token in the catalog.
    /// Returns `(entry, perceptual_distance)` where distance is in ~[0, 100].
    pub fn snap_color(&self, rgb: [u8; 3], role_hint: ColorRoleHint) -> Option<(&TokenEntry, f64)> {
        let mut best: Option<(&TokenEntry, f64)> = None;
        for entry in &self.entries {
            let Some(er) = entry.rgb else {
                continue;
            };
            let mut dist = perceptual_color_distance(rgb, er);
            // Never cross-wire physical backgrounds onto adaptive foreground `ink`/`text` tokens
            // (which would flip a pitch-black OLED or dark panel to white in dark theme!),
            // and never snap text onto `canvas`/`surface` background tokens.
            let lower = entry.name.to_ascii_lowercase();
            if role_hint == ColorRoleHint::Background
                && (lower == "ink" || lower.starts_with("ink") || lower.starts_with("text"))
            {
                continue;
            }
            if role_hint == ColorRoleHint::Text
                && (lower == "bg" || lower == "canvas" || lower == "surface" || lower == "surfacealt")
            {
                continue;
            }
            // Tiny role bias so e.g. text-white prefers `ink` over `surface` if close in shade.
            let role_bonus = match role_hint {
                ColorRoleHint::Text => {
                    if lower.contains("ink") || lower.contains("text") {
                        -2.5
                    } else if lower.contains("surface") || lower.contains("bg") {
                        3.5
                    } else {
                        0.0
                    }
                }
                ColorRoleHint::Background => {
                    if lower.contains("surface")
                        || lower.contains("bg")
                        || lower.contains("accent")
                        || lower.contains("danger")
                    {
                        -2.0
                    } else {
                        0.0
                    }
                }
                ColorRoleHint::Border => {
                    if lower.contains("border") || lower.contains("accent") || lower.contains("danger") {
                        -3.0
                    } else {
                        0.0
                    }
                }
            };
            let score = (dist + role_bonus).max(0.0);
            if best.map(|(_, b)| score < b).unwrap_or(true) {
                dist = perceptual_color_distance(rgb, er);
                best = Some((entry, dist));
            }
        }
        best
    }

    /// Snap a pixel measurement to the nearest token of the requested kind.
    pub fn snap_px(&self, px: f64, kind: TokenKind) -> Option<(&TokenEntry, f64)> {
        let mut best: Option<(&TokenEntry, f64)> = None;
        for entry in &self.entries {
            if entry.kind != kind {
                continue;
            }
            let Some(epx) = entry.px else {
                continue;
            };
            let diff = (epx - px).abs();
            if best.map(|(_, b)| diff < b).unwrap_or(true) {
                best = Some((entry, diff));
            }
        }
        best
    }

    /// Snap an opacity value `[0.0..=1.0]` to an opacity token.
    pub fn snap_opacity(&self, opacity: f64) -> Option<(&TokenEntry, f64)> {
        let mut best: Option<(&TokenEntry, f64)> = None;
        for entry in &self.entries {
            if entry.kind != TokenKind::Opacity {
                continue;
            }
            let Some(n) = entry.number else {
                continue;
            };
            let diff = (n - opacity).abs();
            if best.map(|(_, b)| diff < b).unwrap_or(true) {
                best = Some((entry, diff));
            }
        }
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRoleHint {
    Background,
    Text,
    Border,
}

/// Workspace component available for PascalCase `<ComponentName prop="val" />` composition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentImportEntry {
    pub component_name: String,
    pub namespace: String,
    pub import_path: String,
}

/// Reusable `public style` mixin parsed from a workspace `styles.pc` for automatic `style extends`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleMixinEntry {
    pub name: String,
    pub namespace: String,
    pub import_path: String,
    pub declarations: BTreeMap<String, String>,
}

/// Catalog of workspace `public style` mixins used to eliminate `prefer-mixin` duplication automatically.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleMixinCatalog {
    pub entries: Vec<StyleMixinEntry>,
}

impl StyleMixinCatalog {
    /// Parse all top-level `public style` blocks from a `.pc` stylesheet into a mixin catalog.
    pub fn from_styles_pc(source: &str, namespace: &str, import_path: &str) -> Self {
        let mut entries = Vec::new();
        let Ok(doc) = parse_document(source, "styles.pc") else {
            return Self::default();
        };
        for st in &doc.styles {
            if !st.is_public || !st.is_base() {
                continue;
            }
            let Some(ref name) = st.name else {
                continue;
            };
            let mut decls = BTreeMap::new();
            for d in &st.declarations {
                let val = format_expr_compact(&d.value);
                if !val.is_empty() {
                    decls.insert(d.name.clone(), val);
                }
            }
            if decls.len() >= 3 {
                entries.push(StyleMixinEntry {
                    name: name.clone(),
                    namespace: namespace.to_string(),
                    import_path: import_path.to_string(),
                    declarations: decls,
                });
            }
        }
        Self { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Contract binding parsed from `contracts.pc` / `manifest.json` so `flash_lite` workers
/// hit 100% Attempt-1 `implements api.<Contract>` accuracy with zero regex post-patching.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractBinding {
    pub import_path: String,
    pub namespace: String,
    pub contract_name: String,
    /// Required string props (`name -> default_value`) guaranteed to exist on the component.
    #[serde(default)]
    pub required_props: BTreeMap<String, String>,
    /// Canonical exclusive/boolean variants (`group -> arms`) overriding partial worker attrs.
    #[serde(default)]
    pub variants: BTreeMap<String, Vec<String>>,
}

/// Options controlling HTML/JSX + Tailwind + CSS -> `.pc` translation.
#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub target: ImportTarget,
    pub component_name: Option<String>,
    pub token_import: Option<String>,
    pub token_alias: String,
    pub tokens: TokenCatalog,
    /// Workspace public components available for `<MetricTile ... />` composition.
    pub components: BTreeMap<String, ComponentImportEntry>,
    /// Workspace `public style` mixins (`styles.pc`) for automatic `style extends s.<mixin>`.
    pub style_mixins: StyleMixinCatalog,
    /// Optional shared `contracts.pc` binding (`implements api.<Slice>Props` + canonical variants/props).
    pub contract: Option<ContractBinding>,
    /// Optional Studio canvas frame (`(x, y, width, height)`) stamped as `@frame(...)`.
    pub frame: Option<(i32, i32, u32, u32)>,
    /// When true, raw literals that cannot be snapped emit strict warnings/errors.
    pub strict_tokens: bool,
    /// Ensure interactive buttons satisfy 44px touch-target & focus ring defaults when missing.
    pub auto_a11y: bool,
    /// Automatically extract local DRY `style <name>Base` mixins when 2+ nodes share >= 4 decls.
    pub auto_dedupe: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            target: ImportTarget::Html,
            component_name: None,
            token_import: None,
            token_alias: "t".to_string(),
            tokens: TokenCatalog::default(),
            components: BTreeMap::new(),
            style_mixins: StyleMixinCatalog::default(),
            contract: None,
            frame: None,
            strict_tokens: false,
            auto_a11y: true,
            auto_dedupe: true,
        }
    }
}

/// Record of a literal or Tailwind utility snapped to a workspace token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnappedToken {
    pub source: String,
    pub property: String,
    pub token: String,
    pub strategy: String,
}

/// Translation diagnostic (unsupported syntax, rejected imperative logic, unmapped class, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDiagnostic {
    pub severity: String,
    pub code: String,
    pub message: String,
}

/// Suggested new semantic token when an incoming raw color has no close match in `tokens.pc`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedToken {
    pub suggested_name: String,
    pub value: String,
    pub source_class: String,
    pub nearest_existing: String,
}

/// Result of translating HTML / JSX + Tailwind / CSS into canonical `.pc`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub component_name: String,
    pub target: String,
    pub pc_source: String,
    pub props: Vec<String>,
    pub variants: Vec<String>,
    pub slots: Vec<String>,
    pub snapped_tokens: Vec<SnappedToken>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposed_tokens: Vec<ProposedToken>,
    pub unmapped_classes: Vec<String>,
    pub diagnostics: Vec<ImportDiagnostic>,
    pub has_errors: bool,
}

// ---------------------------------------------------------------------------
// Public entrypoints
// ---------------------------------------------------------------------------

/// Translate constrained HTML/JSX + Tailwind + `<style>` CSS into canonical `.pc` source.
pub fn import_html_to_pc(source: &str, options: &ImportOptions) -> ImportResult {
    let mut diagnostics = Vec::new();

    // Reject imperative JS / React hooks early with actionable guidance.
    if source.contains("<script") || source.contains("</script>") {
        diagnostics.push(ImportDiagnostic {
            severity: "error".into(),
            code: "imperative-script-disallowed".into(),
            message: "Paperclip components are pure declarative UI: remove `<script>` tags and keep behavior in a host controller.".into(),
        });
    }
    for hook in ["useState(", "useEffect(", "useRef(", "useMemo(", "useCallback("] {
        if source.contains(hook) {
            diagnostics.push(ImportDiagnostic {
                severity: "error".into(),
                code: "imperative-hook-disallowed".into(),
                message: format!(
                    "Found React hook `{hook}`: keep interactive state in a host controller and pass only declarative props/variants into Paperclip."
                ),
            });
        }
    }

    // Extract any `<style>...</style>` blocks and parse simple CSS rules.
    let (cleaned_html, css_blocks) = extract_style_blocks(source);
    let css_rules = parse_css_rules(&css_blocks);
    let css_keyframes = parse_css_keyframes(&css_blocks);

    // Strip wrapping React component shell if user pasted `export function Foo({ title }) { return ( ... ); }`.
    let (inferred_fn_name, markup) = unwrap_jsx_return(&cleaned_html);

    let mut nodes = parse_html_nodes(&markup, &mut diagnostics);
    // Drop pure whitespace text nodes and `<!doctype ...>` declarations at root.
    nodes.retain(|n| !matches!(n, HtmlAstNode::Text(t) if t.trim().is_empty()));

    let root_elem = match find_effective_root_element(nodes) {
        Some(el) => el,
        None => {
            diagnostics.push(ImportDiagnostic {
                severity: "error".into(),
                code: "empty-markup".into(),
                message: "No root HTML/JSX element found to translate into a Paperclip component.".into(),
            });
            return ImportResult {
                component_name: options
                    .component_name
                    .clone()
                    .or(inferred_fn_name)
                    .unwrap_or_else(|| "ImportedComponent".into()),
                target: options.target.directive().into(),
                pc_source: String::new(),
                props: Vec::new(),
                variants: Vec::new(),
                slots: Vec::new(),
                snapped_tokens: Vec::new(),
                proposed_tokens: Vec::new(),
                unmapped_classes: Vec::new(),
                diagnostics,
                has_errors: true,
            };
        }
    };

    // Determine component name from `data-component`, CLI override, JSX function name, or default.
    let component_name = options
        .component_name
        .clone()
        .or_else(|| root_elem.attr("data-component").map(str::to_string))
        .or(inferred_fn_name)
        .map(|s| to_pascal_case(&s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ImportedComponent".into());

    // Discover declared variants from ContractBinding (highest authority) + root `data-variant-*`.
    let mut variant_decls: Vec<VariantDecl> = Vec::new();
    let mut variant_arm_lookup: BTreeMap<String, String> = BTreeMap::new(); // prefix -> arm name
    let mut seen_variant_groups: BTreeSet<String> = BTreeSet::new();

    if let Some(ref cb) = options.contract {
        for (raw_group, raw_arms) in &cb.variants {
            let group = to_camel_case(raw_group);
            if group.is_empty() {
                continue;
            }
            seen_variant_groups.insert(group.clone());
            let arms: Vec<String> = raw_arms
                .iter()
                .map(|s| to_camel_case(s.trim()))
                .filter(|s| !s.is_empty())
                .collect();
            if arms.len() >= 2 {
                let initial_arm = &arms[0];
                let default_key = format!("__default__{group}");
                variant_arm_lookup.insert(format!("{group}-{initial_arm}"), default_key.clone());
                variant_arm_lookup.insert(format!("{raw_group}-{initial_arm}"), default_key.clone());
                variant_arm_lookup.insert(initial_arm.clone(), default_key);
                for arm in &arms[1..] {
                    variant_arm_lookup.insert(format!("{group}-{arm}"), arm.clone());
                    variant_arm_lookup.insert(format!("{raw_group}-{arm}"), arm.clone());
                    variant_arm_lookup.insert(arm.clone(), arm.clone());
                }
                variant_decls.push(VariantDecl::Exclusive { group, arms });
            } else {
                variant_arm_lookup.insert(group.clone(), group.clone());
                variant_arm_lookup.insert(raw_group.clone(), group.clone());
                variant_decls.push(VariantDecl::Boolean(group));
            }
        }
    }

    for (k, v) in &root_elem.attrs {
        if let Some(rest) = k.strip_prefix("data-variant-") {
            let group = to_camel_case(rest);
            if group.is_empty() || seen_variant_groups.contains(&group) {
                continue;
            }
            seen_variant_groups.insert(group.clone());
            let arms: Vec<String> = v
                .split('|')
                .map(|s| to_camel_case(s.trim()))
                .filter(|s| !s.is_empty() && s != "bool" && s != "boolean" && s != "true")
                .collect();
            if arms.len() >= 2 {
                // First arm is the initial/default state: tagged `__default__<group>` so it wins over
                // base utility defaults AND cleanly resets in non-default exclusive arms!
                let initial_arm = &arms[0];
                let default_key = format!("__default__{group}");
                variant_arm_lookup.insert(format!("{group}-{initial_arm}"), default_key.clone());
                variant_arm_lookup.insert(format!("{rest}-{initial_arm}"), default_key.clone());
                variant_arm_lookup.insert(initial_arm.clone(), default_key);
                for arm in &arms[1..] {
                    variant_arm_lookup.insert(format!("{group}-{arm}"), arm.clone());
                    variant_arm_lookup.insert(format!("{rest}-{arm}"), arm.clone());
                    variant_arm_lookup.insert(arm.clone(), arm.clone());
                }
                variant_decls.push(VariantDecl::Exclusive { group, arms });
            } else {
                variant_arm_lookup.insert(group.clone(), group.clone());
                variant_arm_lookup.insert(rest.to_string(), group.clone());
                variant_decls.push(VariantDecl::Boolean(group));
            }
        }
    }

    // Collect props (`{propName}` or `data-prop-<name>="default"`), slots, and style lowering.
    let mut props: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in &root_elem.attrs {
        if let Some(rest) = k.strip_prefix("data-prop-") {
            let prop_name = to_camel_case(rest);
            if !prop_name.is_empty() {
                props.insert(prop_name, v.clone());
            }
        }
    }

    let mut ctx = LowerCtx {
        options,
        css_rules: &css_rules,
        variant_decls: &variant_decls,
        variant_arm_lookup: &variant_arm_lookup,
        props: &mut props,
        slots: BTreeSet::new(),
        used_tokens: false,
        used_component_imports: BTreeMap::new(),
        used_triggers: BTreeSet::new(),
        snapped_tokens: Vec::new(),
        proposed_tokens: Vec::new(),
        unmapped_classes: BTreeSet::new(),
        diagnostics: &mut diagnostics,
        node_counter: 0,
    };

    let mut ir_root = lower_element(&root_elem, true, &mut ctx);
    let mut blend_blocks = Vec::new();
    let mut blend_variants = Vec::new();
    synthesize_portable_blends(
        &mut ir_root,
        &css_keyframes,
        &mut blend_variants,
        &mut blend_blocks,
        &mut ctx,
    );
    let mut used_tokens = ctx.used_tokens;
    let used_component_imports = ctx.used_component_imports;
    let used_triggers = ctx.used_triggers;
    let slots: Vec<String> = ctx.slots.into_iter().collect();
    let snapped_tokens = ctx.snapped_tokens;
    let proposed_tokens = ctx.proposed_tokens;
    let unmapped_classes: Vec<String> = ctx.unmapped_classes.into_iter().collect();
    variant_decls.extend(blend_variants);

    // Ensure every contract-required prop exists (so `implements api.<Contract>` passes Turn 1!).
    if let Some(ref cb) = options.contract {
        for (req_prop, req_default) in &cb.required_props {
            props
                .entry(req_prop.clone())
                .or_insert_with(|| req_default.clone());
        }
    }

    // Pass 1: Match workspace `styles.pc` mixins (`style extends s.<mixin>`) on HTML target.
    let mut used_style_imports: BTreeMap<String, String> = BTreeMap::new();
    let mut local_mixins: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    if options.target == ImportTarget::Html {
        if !options.style_mixins.is_empty() {
            apply_external_style_mixins(&mut ir_root, &options.style_mixins, &mut used_style_imports);
        }
        // Pass 2: Intra-file auto-DRY mixin extraction (eliminates `pc.lint.extract-mixin` warnings!).
        if options.auto_dedupe {
            extract_local_dry_mixins(&mut ir_root, &mut local_mixins);
            if !local_mixins.is_empty()
                && local_mixins.iter().any(|(_, m)| {
                    m.values()
                        .any(|v| v.starts_with(&format!("{}.", options.token_alias)))
                })
            {
                used_tokens = true;
            }
        }
    }

    // Emit Paperclip source.
    let mut out = String::new();
    out.push_str(&format!("target {}\n\n", options.target.directive()));
    let mut emitted_imports = false;
    if used_tokens {
        if let Some(tok_path) = options.token_import.as_deref() {
            out.push_str(&format!("import \"{tok_path}\" as {}\n", options.token_alias));
            emitted_imports = true;
        }
    }
    if let Some(ref cb) = options.contract {
        if !cb.import_path.is_empty() && !cb.contract_name.is_empty() {
            out.push_str(&format!("import \"{}\" as {}\n", cb.import_path, cb.namespace));
            emitted_imports = true;
        }
    }
    for (ns, path) in &used_style_imports {
        out.push_str(&format!("import \"{path}\" as {ns}\n"));
        emitted_imports = true;
    }
    for (ns, path) in &used_component_imports {
        out.push_str(&format!("import \"{path}\" as {ns}\n"));
        emitted_imports = true;
    }
    if emitted_imports {
        out.push('\n');
    }
    for trig in &used_triggers {
        match trig.as_str() {
            "sm" => out.push_str("trigger sm { \"@media (min-width: 640px)\" }\n"),
            "md" => out.push_str("trigger md { \"@media (min-width: 768px)\" }\n"),
            "lg" => out.push_str("trigger lg { \"@media (min-width: 1024px)\" }\n"),
            _ => {}
        }
    }
    if !used_triggers.is_empty() {
        out.push('\n');
    }

    for (mixin_name, decls) in &local_mixins {
        out.push_str(&format!("style {mixin_name} {{\n"));
        for (k, v) in decls {
            out.push_str(&format!("  {k}: {v}\n"));
        }
        out.push_str("}\n\n");
    }

    if let Some((fx, fy, fw, fh)) = options.frame {
        out.push_str(&format!(
            "/**\n * @frame(x: {fx}, y: {fy}, width: {fw}, height: {fh})\n */\n"
        ));
    }

    let implements_clause = options
        .contract
        .as_ref()
        .filter(|cb| !cb.contract_name.is_empty())
        .map(|cb| format!(" implements {}.{}", cb.namespace, cb.contract_name))
        .unwrap_or_default();
    out.push_str(&format!("public component {component_name}{implements_clause} {{\n"));

    // SwiftUI reserved prop guard (mirroring Paperclip SwiftUI rules).
    let mut prop_list = Vec::new();
    let mut prop_renames: BTreeMap<String, String> = BTreeMap::new();
    for (name, default_val) in &props {
        let emitted = if options.target == ImportTarget::SwiftUi
            && matches!(name.as_str(), "body" | "id" | "self" | "Self" | "Type" | "Protocol")
        {
            let renamed = format!("{name}Text");
            prop_renames.insert(name.clone(), renamed.clone());
            renamed
        } else {
            name.clone()
        };
        prop_list.push(emitted.clone());
        out.push_str(&format!(
            "  prop {emitted}: string = \"{}\"\n",
            escape_pc_string(default_val)
        ));
    }

    let mut variant_names = Vec::new();
    for vd in &variant_decls {
        match vd {
            VariantDecl::Exclusive { group, arms } => {
                variant_names.push(format!("{group} = {}", arms.join(" | ")));
                out.push_str(&format!("  variant {group} = {}\n", arms.join(" | ")));
            }
            VariantDecl::Boolean(name) => {
                variant_names.push(name.clone());
                out.push_str(&format!("  variant {name}\n"));
            }
        }
    }

    if !prop_list.is_empty() || !variant_names.is_empty() {
        out.push('\n');
    }
    if !blend_blocks.is_empty() {
        emit_blend_time_blocks(&blend_blocks, &mut out);
    }

    match options.target {
        ImportTarget::Html => emit_ir_html(&ir_root, true, 1, &prop_renames, &mut out),
        ImportTarget::SwiftUi => emit_ir_native(&ir_root, true, 1, ImportTarget::SwiftUi, &prop_renames, &mut out),
        ImportTarget::Compose => emit_ir_native(&ir_root, true, 1, ImportTarget::Compose, &prop_renames, &mut out),
    }

    out.push_str("}\n");

    let has_errors = diagnostics.iter().any(|d| d.severity == "error");

    ImportResult {
        component_name,
        target: options.target.directive().into(),
        pc_source: out,
        props: prop_list,
        variants: variant_names,
        slots,
        snapped_tokens,
        proposed_tokens,
        unmapped_classes,
        diagnostics,
        has_errors,
    }
}

/// Convert CSS custom properties (`:root { --foo: ... }`, `@theme { --color-accent: ... }`,
/// and `[data-theme="light"]` / `.light` / `.dark` overrides) into canonical `tokens.pc`.
pub fn import_css_tokens_to_pc(css: &str) -> String {
    let mut base_tokens: BTreeMap<String, String> = BTreeMap::new();
    let mut variants: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();

    for rule in parse_css_rules(css) {
        let sel = rule.selector.trim();
        let target_variant = if let Some(media) = rule.media_variant.as_deref() {
            Some(media.to_string())
        } else if sel == ":root" || sel == "@theme" || sel == "html" || sel == ":host" {
            None
        } else if sel.contains("light") {
            Some("light".to_string())
        } else if sel.contains("dark") {
            Some("dark".to_string())
        } else {
            continue;
        };

        for (k, v) in rule.decls {
            let Some(stripped) = k.strip_prefix("--") else {
                continue;
            };
            let cleaned_name = stripped
                .strip_prefix("dw-")
                .or_else(|| stripped.strip_prefix("color-"))
                .unwrap_or(stripped);
            let name = to_camel_case(cleaned_name);
            if name.is_empty() {
                continue;
            }
            let val = v.trim().to_string();
            if val.is_empty() {
                continue;
            }
            if let Some(ref var_name) = target_variant {
                variants
                    .entry(var_name.clone())
                    .or_default()
                    .insert(name, val);
            } else {
                base_tokens.insert(name, val);
            }
        }
    }

    let mut out = String::from("// Imported canonical Paperclip tokens from CSS custom properties.\n\n");
    for (name, val) in &base_tokens {
        out.push_str(&format!("public token {name} = {val}\n"));
    }
    for (var_name, overrides) in &variants {
        if overrides.is_empty() {
            continue;
        }
        out.push_str(&format!("\npublic variant {var_name}\ntoken variant {var_name} {{\n"));
        for (name, val) in overrides {
            if base_tokens.contains_key(name) {
                out.push_str(&format!("  {name}: {val}\n"));
            }
        }
        out.push_str("}\n");
    }
    out
}

// ---------------------------------------------------------------------------
// Internal IR + Lowering
// ---------------------------------------------------------------------------

pub(super) enum VariantDecl {
    Exclusive { group: String, arms: Vec<String> },
    Boolean(String),
}

pub(super) struct IrNode {
    pub(super) tag: String,
    /// When `Some((namespace, ComponentName))`, renders a composed Paperclip child component instance.
    pub(super) component_ref: Option<(String, String)>,
    pub(super) name: String,
    pub(super) attrs: BTreeMap<String, String>,
    /// Optional `style extends <ref>` bound from `styles.pc` or intra-file auto-DRY extraction.
    pub(super) extends_styles: Vec<String>,
    pub(super) base_styles: BTreeMap<String, String>,
    pub(super) variant_styles: BTreeMap<String, BTreeMap<String, String>>,
    pub(super) children: Vec<IrChild>,
}

pub(super) enum IrChild {
    Element(IrNode),
    TextLiteral(String),
    TextProp(String),
    Slot { name: String, fallback: Vec<IrChild> },
}

pub(in crate::import) struct LowerCtx<'a> {
    pub(super) options: &'a ImportOptions,
    pub(super) css_rules: &'a [CssRuleBlock],
    pub(super) variant_decls: &'a [VariantDecl],
    pub(super) variant_arm_lookup: &'a BTreeMap<String, String>,
    pub(super) props: &'a mut BTreeMap<String, String>,
    pub(super) slots: BTreeSet<String>,
    pub(super) used_tokens: bool,
    pub(super) used_component_imports: BTreeMap<String, String>,
    pub(super) used_triggers: BTreeSet<String>,
    pub(super) snapped_tokens: Vec<SnappedToken>,
    pub(super) proposed_tokens: Vec<ProposedToken>,
    pub(super) unmapped_classes: BTreeSet<String>,
    pub(super) diagnostics: &'a mut Vec<ImportDiagnostic>,
    pub(super) node_counter: usize,
}

fn infer_semantic_node_name(el: &HtmlElement, tag_lower: &str, counter: usize) -> String {
    if let Some(id) = el.attr("data-name").or_else(|| el.attr("id")) {
        let c = to_camel_case(id);
        if !c.is_empty() {
            return c;
        }
    }
    // Infer from first `{propName}` text interpolation inside this element.
    for ch in &el.children {
        if let HtmlAstNode::Text(t) = ch {
            if let Some(open) = t.find('{') {
                if let Some(close_rel) = t[open + 1..].find('}') {
                    if let Some((prop, _)) =
                        parse_prop_interpolation(t[open + 1..open + 1 + close_rel].trim())
                    {
                        let suffix = match tag_lower {
                            "button" => "Btn",
                            "h1" | "h2" | "h3" | "h4" => "Heading",
                            "p" | "span" | "label" => "Text",
                            _ => "Node",
                        };
                        return format!("{prop}{suffix}");
                    }
                }
            }
        }
    }
    let cls = el
        .attr("class")
        .or_else(|| el.attr("className"))
        .unwrap_or("");
    if tag_lower == "span" && cls.contains("rounded-full") {
        return format!("badgePill{counter}");
    }
    if tag_lower == "header" {
        return format!("headerRow{counter}");
    }
    if tag_lower == "footer" {
        return format!("footerRow{counter}");
    }
    format!("{tag_lower}{counter}")
}

fn lower_element(el: &HtmlElement, is_root: bool, ctx: &mut LowerCtx<'_>) -> IrNode {
    ctx.node_counter += 1;
    let raw_tag = el.tag.strip_prefix("pc:").unwrap_or(&el.tag);
    let raw_tag_lower = raw_tag.to_ascii_lowercase();

    // Declarative cross-target mount tag (`<pc-mount src="./currents.pc" component="Currents" ... />`
    // or `<dotwork-canvas src="./groove-bot.pc" ... />`) -> canonical Paperclip `ns.Component(...)` mount!
    if !is_root && matches!(raw_tag_lower.as_str(), "pc-mount" | "dotwork-canvas") {
        if let Some(src_path) = el.attr("src").map(str::trim).filter(|s| !s.is_empty()) {
            let stem = std::path::Path::new(src_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("mount");
            let ns = {
                let c = to_camel_case(stem);
                if c.is_empty() { "mount".to_string() } else { c }
            };
            let comp_name = el
                .attr("component")
                .or_else(|| el.attr("data-component"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| to_pascal_case(stem));
            let inst_name = el
                .attr("data-name")
                .or_else(|| el.attr("name"))
                .map(to_camel_case)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{}{}", to_camel_case(&comp_name), ctx.node_counter));

            ctx.used_component_imports
                .insert(ns.clone(), src_path.to_string());

            let mut attrs = BTreeMap::new();
            for (k, v) in &el.attrs {
                if matches!(
                    k.as_str(),
                    "src" | "component" | "data-component" | "data-name" | "name" | "class" | "className" | "style" | "data-pc-id"
                ) || (k.starts_with("on") && k.len() > 2)
                {
                    continue;
                }
                attrs.insert(k.clone(), v.clone());
            }

            let mut base_styles = BTreeMap::new();
            let mut variant_styles = BTreeMap::new();
            let class_list: Vec<String> = el
                .attr("class")
                .or_else(|| el.attr("className"))
                .unwrap_or("")
                .split_whitespace()
                .map(str::to_string)
                .collect();
            for raw_cls in &class_list {
                apply_tailwind_class(raw_cls, &mut base_styles, &mut variant_styles, ctx);
            }
            if let Some(inline_style) = el.attr("style") {
                for (prop, val) in parse_css_declarations(inline_style) {
                    if prop.starts_with("--") || prop.starts_with("-webkit-") || prop.starts_with("-moz-") {
                        continue;
                    }
                    let pc_prop = to_camel_case(&prop);
                    let snapped = snap_css_value(&pc_prop, &val, &prop, ctx);
                    base_styles.insert(pc_prop, snapped);
                }
            }
            if base_styles.is_empty() {
                base_styles.insert("width".into(), "100%".into());
                base_styles.insert("height".into(), "100%".into());
            }

            return IrNode {
                tag: comp_name.clone(),
                component_ref: Some((ns, comp_name)),
                name: inst_name,
                attrs,
                extends_styles: Vec::new(),
                base_styles,
                variant_styles,
                children: Vec::new(),
            };
        }
    }

    let component_entry = if !is_root
        && raw_tag
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
    {
        ctx.options.components.get(raw_tag).cloned()
    } else {
        None
    };

    if let Some(entry) = component_entry {
        ctx.used_component_imports
            .insert(entry.namespace.clone(), entry.import_path.clone());
        let inst_name = el
            .attr("data-name")
            .map(to_camel_case)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}{}", to_camel_case(&entry.component_name), ctx.node_counter));

        let mut attrs = BTreeMap::new();
        for (k, v) in &el.attrs {
            if matches!(k.as_str(), "class" | "className" | "style" | "data-name" | "data-pc-id")
                || (k.starts_with("on") && k.len() > 2)
            {
                continue;
            }
            attrs.insert(k.clone(), v.clone());
        }

        let mut base_styles = BTreeMap::new();
        let mut variant_styles = BTreeMap::new();
        let class_list: Vec<String> = el
            .attr("class")
            .or_else(|| el.attr("className"))
            .unwrap_or("")
            .split_whitespace()
            .map(str::to_string)
            .collect();
        for raw_cls in &class_list {
            apply_tailwind_class(raw_cls, &mut base_styles, &mut variant_styles, ctx);
        }
        if let Some(inline_style) = el.attr("style") {
            for (prop, val) in parse_css_declarations(inline_style) {
                if prop.starts_with("--") || prop.starts_with("-webkit-") || prop.starts_with("-moz-") {
                    continue;
                }
                let pc_prop = to_camel_case(&prop);
                let snapped = snap_css_value(&pc_prop, &val, &prop, ctx);
                base_styles.insert(pc_prop, snapped);
            }
        }

        let mut children = Vec::new();
        for child in &el.children {
            match child {
                HtmlAstNode::Element(ce) => {
                    children.push(IrChild::Element(lower_element(ce, false, ctx)));
                }
                HtmlAstNode::Text(t) if !t.trim().is_empty() => {
                    lower_text_segments(t.trim(), &mut children, ctx);
                }
                _ => {}
            }
        }

        return IrNode {
            tag: entry.component_name.clone(),
            component_ref: Some((entry.namespace, entry.component_name)),
            name: inst_name,
            attrs,
            extends_styles: Vec::new(),
            base_styles,
            variant_styles,
            children,
        };
    }

    let tag_lower = el.tag.to_ascii_lowercase();
    let node_name = if is_root {
        "root".to_string()
    } else {
        infer_semantic_node_name(el, &tag_lower, ctx.node_counter)
    };

    let mut base_styles: BTreeMap<String, String> = BTreeMap::new();
    let mut variant_styles: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut attrs: BTreeMap<String, String> = BTreeMap::new();

    // Copy safe HTML attributes, stripping React handlers & translator meta-attrs.
    for (k, v) in &el.attrs {
        if matches!(k.as_str(), "class" | "className" | "style" | "data-component" | "data-name")
            || k.starts_with("data-variant-")
            || k.starts_with("data-prop-")
        {
            continue;
        }
        if k.starts_with("on") && k.len() > 2 {
            ctx.diagnostics.push(ImportDiagnostic {
                severity: "warning".into(),
                code: "event-handler-stripped".into(),
                message: format!(
                    "Stripped event handler `{k}` on `<{tag_lower}>`: wire event handlers from the host controller."
                ),
            });
            continue;
        }
        let pc_attr = match k.as_str() {
            "htmlFor" => "for",
            "readOnly" => "readonly",
            "tabIndex" => "tabindex",
            other => other,
        };
        attrs.insert(pc_attr.to_string(), v.clone());
    }

    // Apply matching `<style>` rules first (lowest precedence).
    let class_list: Vec<String> = el
        .attr("class")
        .or_else(|| el.attr("className"))
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let id_attr = el.attr("id");

    for rule in ctx.css_rules {
        if let Some(matched_variant) = match_css_rule(rule, &tag_lower, id_attr, &class_list, ctx.variant_arm_lookup) {
            for (prop, val) in &rule.decls {
                if prop.starts_with("--") || prop.starts_with("-webkit-") || prop.starts_with("-moz-") {
                    continue;
                }
                let pc_prop = to_camel_case(prop);
                let snapped = snap_css_value(&pc_prop, val, prop, ctx);
                if let Some(ref var_name) = matched_variant {
                    variant_styles
                        .entry(var_name.clone())
                        .or_default()
                        .insert(pc_prop, snapped);
                } else {
                    base_styles.insert(pc_prop, snapped);
                }
            }
        }
    }

    // Apply Tailwind utility classes.
    for raw_cls in &class_list {
        apply_tailwind_class(raw_cls, &mut base_styles, &mut variant_styles, ctx);
    }

    // Apply inline `style="..."` (highest precedence).
    if let Some(inline_style) = el.attr("style") {
        for (prop, val) in parse_css_declarations(inline_style) {
            if prop.starts_with("--") || prop.starts_with("-webkit-") || prop.starts_with("-moz-") {
                continue;
            }
            let pc_prop = to_camel_case(&prop);
            let snapped = snap_css_value(&pc_prop, &val, &prop, ctx);
            base_styles.insert(pc_prop, snapped);
        }
    }

    // Resolve default exclusive variant arm overrides (`__default__<group>`):
    // Apply them on top of `base_styles` (so e.g. `mode-synth:text-orange` wins over base `text-gray`)
    // AND restore the non-default base value in every sibling arm (`drum`, `tape`) so the default arm
    // cleanly deactivates when switching variants!
    let default_keys: Vec<String> = variant_styles
        .keys()
        .filter(|k| k.starts_with("__default__"))
        .cloned()
        .collect();
    for dk in default_keys {
        if let Some(decls) = variant_styles.remove(&dk) {
            let group_name = dk.strip_prefix("__default__").unwrap_or("");
            let sibling_arms: Vec<String> = ctx
                .variant_decls
                .iter()
                .find_map(|vd| match vd {
                    VariantDecl::Exclusive { group, arms } if group == group_name => {
                        Some(arms.iter().skip(1).cloned().collect())
                    }
                    _ => None,
                })
                .unwrap_or_default();
            for (k, v) in decls {
                let prev_base = base_styles.insert(k.clone(), v);
                for sib in &sibling_arms {
                    let sib_map = variant_styles.entry(sib.clone()).or_default();
                    if !sib_map.contains_key(&k) {
                        let fallback = prev_base
                            .clone()
                            .or_else(|| css_initial_reset(&k).map(str::to_string))
                            .unwrap_or_else(|| "transparent".into());
                        sib_map.insert(k.clone(), fallback);
                    }
                }
            }
        }
    }

    // Normalize fast/lite model CSS slips deterministically:
    // 1. Sized inline tags (`span`/`a`/`label` with `width`/`height` and no explicit `display`) get `inline-block`.
    if matches!(tag_lower.as_str(), "span" | "a" | "label")
        && !base_styles.contains_key("display")
        && (base_styles.contains_key("width") || base_styles.contains_key("height"))
    {
        base_styles.insert("display".into(), "inline-block".into());
    }
    // 2. Hoist flex/grid container props off `display: none` base into variant arms that activate `flex`/`grid`.
    if base_styles.get("display").map(String::as_str) == Some("none") {
        let mut hoisted: Vec<(String, String)> = Vec::new();
        for prop in [
            "flexDirection",
            "alignItems",
            "justifyContent",
            "gap",
            "rowGap",
            "columnGap",
            "flexWrap",
            "gridTemplateColumns",
            "gridTemplateRows",
        ] {
            if let Some(val) = base_styles.remove(prop) {
                hoisted.push((prop.to_string(), val));
            }
        }
        if !hoisted.is_empty() {
            for v_decls in variant_styles.values_mut() {
                let activates_layout = matches!(
                    v_decls.get("display").map(String::as_str),
                    Some("flex" | "inline-flex" | "grid" | "inline-grid")
                );
                if activates_layout {
                    for (k, v) in &hoisted {
                        v_decls.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
    }

    // Tailwind Preflight-equivalent `box-sizing: border-box` whenever width/height + padding/border coexist
    // so `w-[390px] p-4` never silently overflows by +32px!
    if (base_styles.contains_key("width") || base_styles.contains_key("height") || is_root)
        && (base_styles.contains_key("padding")
            || base_styles.contains_key("paddingInline")
            || base_styles.contains_key("paddingBlock")
            || base_styles.contains_key("paddingLeft")
            || base_styles.contains_key("paddingRight")
            || base_styles.contains_key("borderWidth"))
        && !base_styles.contains_key("boxSizing")
    {
        base_styles.insert("boxSizing".into(), "border-box".into());
    }

    // Tailwind Preflight-equivalent `<button>` UA reset so unstyled dark-mode buttons
    // never render with Chrome's white `#efefef` UA ButtonFace background!
    if tag_lower == "button" {
        if !base_styles.contains_key("background") && !base_styles.contains_key("backgroundColor") {
            base_styles.insert("background".into(), "transparent".into());
        }
        if !base_styles.contains_key("borderWidth") && !base_styles.contains_key("border") {
            base_styles.insert("borderWidth".into(), "0px".into());
        }
        if !base_styles.contains_key("color") {
            base_styles.insert("color".into(), "inherit".into());
        }
    }

    // Strict-lint ergonomics & a11y defaults for HTML target.
    if ctx.options.auto_a11y {
        if tag_lower == "button" {
            attrs.entry("type".into()).or_insert_with(|| "button".into());
            // Respect explicit compact desktop controls (`h-6`, `h-7`, `py-1`, `p-1`) rather than
            // blowing up dense IDE toolbars & hardware switches to 44px!
            let is_compact_button = base_styles.contains_key("height")
                || base_styles.contains_key("minHeight")
                || class_list.iter().any(|c| {
                    matches!(
                        c.as_str(),
                        "py-0" | "py-0.5" | "py-1" | "py-1.5" | "p-0" | "p-0.5" | "p-1" | "p-1.5"
                    )
                });
            if !is_compact_button {
                base_styles.insert("minHeight".into(), "44px".into());
                if !base_styles.contains_key("minWidth") && !base_styles.contains_key("width") {
                    base_styles.insert("minWidth".into(), "44px".into());
                }
            }
            if !variant_styles.contains_key("focus") {
                let focus_w = ctx
                    .options
                    .tokens
                    .find_by_name("focusWidth")
                    .map(|e| format!("{}.{}", ctx.options.token_alias, e.name));
                let focus_c = ctx
                    .options
                    .tokens
                    .find_by_name("accent")
                    .map(|e| format!("{}.{}", ctx.options.token_alias, e.name));
                if let (Some(fw), Some(fc)) = (focus_w, focus_c) {
                    ctx.used_tokens = true;
                    let f = variant_styles.entry("focus".into()).or_default();
                    f.insert("outlineWidth".into(), fw.clone());
                    f.insert("outlineStyle".into(), "solid".into());
                    f.insert("outlineColor".into(), fc);
                    f.insert("outlineOffset".into(), fw);
                }
            }
        }
        if matches!(tag_lower.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p")
            && !base_styles.contains_key("margin")
            && !base_styles.contains_key("marginTop")
            && !base_styles.contains_key("marginBottom")
        {
            base_styles.insert("margin".into(), "0px".into());
        }
    }

    // Prune redundant variant overrides whose resolved value matches base_styles (avoids redundant-variant-decl).
    for decls in variant_styles.values_mut() {
        decls.retain(|k, v| {
            let Some(base_v) = base_styles.get(k) else {
                return true;
            };
            if base_v == v {
                return false;
            }
            let prefix = format!("{}.", ctx.options.token_alias);
            let resolve = |s: &str| -> Option<&str> {
                let name = s.strip_prefix(&prefix)?;
                ctx.options
                    .tokens
                    .entries
                    .iter()
                    .find(|e| e.name == name)
                    .map(|e| e.raw_value.as_str())
            };
            match (resolve(base_v), resolve(v)) {
                (Some(a), Some(b)) if a == b => false,
                _ => true,
            }
        });
    }
    variant_styles.retain(|_, decls| !decls.is_empty());

    // Lower children.
    let mut children = Vec::new();
    for child in &el.children {
        match child {
            HtmlAstNode::Text(raw_text) => {
                let trimmed = raw_text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                lower_text_segments(trimmed, &mut children, ctx);
            }
            HtmlAstNode::Element(child_el) => {
                let ctag = child_el.tag.to_ascii_lowercase();
                if ctag == "slot" {
                    let slot_name = child_el
                        .attr("name")
                        .map(to_camel_case)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "children".into());
                    ctx.slots.insert(slot_name.clone());
                    let mut fallback = Vec::new();
                    for fc in &child_el.children {
                        match fc {
                            HtmlAstNode::Element(fe) => {
                                fallback.push(IrChild::Element(lower_element(fe, false, ctx)));
                            }
                            HtmlAstNode::Text(ft) if !ft.trim().is_empty() => {
                                lower_text_segments(ft.trim(), &mut fallback, ctx);
                            }
                            _ => {}
                        }
                    }
                    children.push(IrChild::Slot {
                        name: slot_name,
                        fallback,
                    });
                } else {
                    children.push(IrChild::Element(lower_element(child_el, false, ctx)));
                }
            }
        }
    }

    IrNode {
        tag: tag_lower,
        component_ref: None,
        name: node_name,
        attrs,
        extends_styles: Vec::new(),
        base_styles,
        variant_styles,
        children,
    }
}

pub(super) fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", "\u{00a0}")
        .replace("&middot;", "·")
        .replace("&times;", "×")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&deg;", "°")
}

fn lower_text_segments(text: &str, out: &mut Vec<IrChild>, ctx: &mut LowerCtx<'_>) {
    // Handle `{children}` as a slot, `{propName}` or `{propName ?? "Default"}` as a prop.
    // Decode HTML entities (`&amp;` -> `&`) and preserve single boundary spaces around `{prop}`!
    let decoded = decode_html_entities(text);
    let mut rest = decoded.as_str();
    let mut is_first = true;
    while !rest.is_empty() {
        if let Some(open) = rest.find('{') {
            let raw_before = &rest[..open];
            let before = if is_first {
                raw_before.trim_start()
            } else {
                raw_before
            };
            // Collapse internal runs of whitespace while keeping a trailing space before `{prop}`!
            if !before.trim().is_empty() {
                let trailing_ws = before.ends_with(char::is_whitespace);
                let leading_ws = !is_first && before.starts_with(char::is_whitespace);
                let mut lit = before.trim().to_string();
                if leading_ws {
                    lit.insert(0, ' ');
                }
                if trailing_ws {
                    lit.push(' ');
                }
                out.push(IrChild::TextLiteral(lit));
            } else if !is_first && !before.is_empty() {
                out.push(IrChild::TextLiteral(" ".into()));
            }
            if let Some(close_rel) = rest[open + 1..].find('}') {
                let expr = rest[open + 1..open + 1 + close_rel].trim();
                rest = &rest[open + 1 + close_rel + 1..];
                is_first = false;
                if expr == "children" {
                    ctx.slots.insert("children".into());
                    out.push(IrChild::Slot {
                        name: "children".into(),
                        fallback: Vec::new(),
                    });
                } else if let Some((prop_name, default_val)) = parse_prop_interpolation(expr) {
                    ctx.props
                        .entry(prop_name.clone())
                        .or_insert_with(|| default_val.unwrap_or_else(|| default_for_prop(&prop_name)));
                    out.push(IrChild::TextProp(prop_name));
                } else if !expr.is_empty() {
                    out.push(IrChild::TextLiteral(format!("{{{expr}}}")));
                }
                continue;
            }
        }
        let tail = if is_first {
            rest.trim()
        } else {
            rest.trim_end()
        };
        if !tail.trim().is_empty() {
            let leading_ws = !is_first && tail.starts_with(char::is_whitespace);
            let mut lit = tail.trim().to_string();
            if leading_ws {
                lit.insert(0, ' ');
            }
            out.push(IrChild::TextLiteral(lit));
        }
        break;
    }
}

pub(super) fn parse_prop_interpolation(expr: &str) -> Option<(String, Option<String>)> {
    let (lhs, rhs) = if let Some((a, b)) = expr.split_once("??") {
        (a.trim(), Some(b.trim()))
    } else if let Some((a, b)) = expr.split_once("||") {
        (a.trim(), Some(b.trim()))
    } else {
        (expr.trim(), None)
    };
    let clean = lhs.strip_prefix("props.").unwrap_or(lhs).trim();
    if clean.is_empty()
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || clean.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)
    {
        return None;
    }
    let default = rhs.and_then(|s| {
        let s = s.trim();
        if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
            Some(s[1..s.len() - 1].to_string())
        } else {
            None
        }
    });
    Some((clean.to_string(), default))
}

pub(super) fn default_for_prop(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("title") || lower.contains("heading") {
        "Overview".into()
    } else if lower.contains("subtitle") || lower.contains("desc") || lower.contains("summary") {
        "Supporting details for this component.".into()
    } else if lower.contains("price") || lower.contains("amount") {
        "$29".into()
    } else if lower.contains("badge") || lower.contains("status") || lower.contains("tag") {
        "Popular".into()
    } else if lower.contains("cta") || lower.contains("action") || lower.contains("label") {
        "Continue".into()
    } else if lower.contains("time") || lower.contains("date") {
        "2m ago".into()
    } else {
        to_title_case(name)
    }
}


// ---------------------------------------------------------------------------
// Color, Measurement & Naming Utilities
// ---------------------------------------------------------------------------

fn resolve_token_expr(expr: &Expr, map: &BTreeMap<String, Expr>, depth: usize) -> Expr {
    if depth >= 6 {
        return expr.clone();
    }
    match expr {
        Expr::Reference(rp) | Expr::Var(rp) => {
            if let Some(first) = rp.segments.last() {
                if let Some(target) = map.get(first) {
                    return resolve_token_expr(target, map, depth + 1);
                }
            }
            expr.clone()
        }
        Expr::Keyword(k) => {
            if let Some(target) = map.get(k) {
                return resolve_token_expr(target, map, depth + 1);
            }
            expr.clone()
        }
        _ => expr.clone(),
    }
}

pub(crate) fn format_expr_compact(expr: &Expr) -> String {
    match expr {
        Expr::HexColor(h) => h.clone(),
        Expr::Measurement { value, unit } => format!("{}{unit}", format_num(*value)),
        Expr::Number(n) => format_num(*n),
        Expr::Keyword(k) | Expr::Str(k) | Expr::Raw(k) => k.clone(),
        Expr::Reference(rp) | Expr::Var(rp) => rp.display(),
        Expr::FunctionCall { name, args } => {
            let a: Vec<String> = args.iter().map(|arg| format_expr_compact(&arg.value)).collect();
            format!("{name}({})", a.join(", "))
        }
        Expr::Spaced(items) => items
            .iter()
            .map(format_expr_compact)
            .collect::<Vec<_>>()
            .join(" "),
        Expr::Comma(items) => items
            .iter()
            .map(format_expr_compact)
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn classify_token_kind(name: &str, is_color: bool, px: Option<f64>, number: Option<f64>) -> TokenKind {
    if is_color {
        return TokenKind::Color;
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains("opacity") || lower.contains("alpha") {
        return TokenKind::Opacity;
    }
    if lower.contains("radius") || lower.contains("corner") {
        return TokenKind::Radius;
    }
    if lower.contains("font") || lower.contains("text") || lower.contains("size") {
        if !lower.contains("space") && !lower.contains("width") {
            return TokenKind::FontSize;
        }
    }
    if lower.contains("space") || lower.contains("gap") || lower.contains("pad") || lower.starts_with("s1") || lower.starts_with("s2") || lower.starts_with("s4") || lower.starts_with("s6") {
        return TokenKind::Spacing;
    }
    if lower.contains("width") || lower.contains("ring") || lower.contains("focus") {
        return TokenKind::Width;
    }
    if px.is_some() {
        return TokenKind::Spacing;
    }
    if number.map(|n| (0.0..=1.0).contains(&n)).unwrap_or(false) {
        return TokenKind::Opacity;
    }
    TokenKind::Other
}

pub(super) fn parse_color_rgb(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some([r, g, b]);
        }
        if hex.len() == 6 || hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some([r, g, b]);
        }
    }
    if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let nums: Vec<u8> = inner
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|p| !p.is_empty())
            .take(3)
            .filter_map(|p| p.parse::<f64>().ok().map(|n| n.clamp(0.0, 255.0) as u8))
            .collect();
        if nums.len() == 3 {
            return Some([nums[0], nums[1], nums[2]]);
        }
    }
    match s.to_ascii_lowercase().as_str() {
        "white" => Some([255, 255, 255]),
        "black" => Some([0, 0, 0]),
        _ => None,
    }
}

/// Redmean perceptual RGB distance scaled to ~0..100.
pub(super) fn perceptual_color_distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let rmean = (a[0] as f64 + b[0] as f64) * 0.5;
    let dr = a[0] as f64 - b[0] as f64;
    let dg = a[1] as f64 - b[1] as f64;
    let db = a[2] as f64 - b[2] as f64;
    let raw = ((2.0 + rmean / 256.0) * dr * dr
        + 4.0 * dg * dg
        + (2.0 + (255.0 - rmean) / 256.0) * db * db)
        .sqrt();
    raw / 7.65
}


pub(super) fn parse_px_or_rem(val: &str) -> Option<f64> {
    let s = val.trim();
    if s == "0" {
        return Some(0.0);
    }
    if let Some(n) = s.strip_suffix("px") {
        return n.trim().parse::<f64>().ok();
    }
    if let Some(n) = s.strip_suffix("rem") {
        return n.trim().parse::<f64>().ok().map(|v| v * 16.0);
    }
    None
}

pub(super) fn format_px(px: f64) -> String {
    format!("{}px", format_num(px))
}

pub(super) fn format_num(n: f64) -> String {
    if (n - n.round()).abs() < 1e-6 {
        format!("{}", n.round() as i64)
    } else {
        let s = format!("{n:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn normalize_ident_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub(super) fn to_camel_case(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = false;
    for ch in s.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !out.is_empty() {
                cap_next = true;
            }
            continue;
        }
        if out.is_empty() {
            out.push(ch.to_ascii_lowercase());
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

pub(super) fn to_pascal_case(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in s.chars() {
        if !ch.is_ascii_alphanumeric() {
            cap_next = true;
            continue;
        }
        if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_title_case(s: &str) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx == 0 {
            out.push(ch.to_ascii_uppercase());
        } else if ch.is_ascii_uppercase() {
            out.push(' ');
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() { "Text".into() } else { out }
}

pub(super) fn escape_pc_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}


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
    let mut used_tokens = ctx.used_tokens;
    let used_component_imports = ctx.used_component_imports;
    let used_triggers = ctx.used_triggers;
    let slots: Vec<String> = ctx.slots.into_iter().collect();
    let snapped_tokens = ctx.snapped_tokens;
    let proposed_tokens = ctx.proposed_tokens;
    let unmapped_classes: Vec<String> = ctx.unmapped_classes.into_iter().collect();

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
        out.push_str(&format!("import \"{}\" as {}\n", cb.import_path, cb.namespace));
        emitted_imports = true;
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

enum VariantDecl {
    Exclusive { group: String, arms: Vec<String> },
    Boolean(String),
}

struct IrNode {
    tag: String,
    /// When `Some((namespace, ComponentName))`, renders a composed Paperclip child component instance.
    component_ref: Option<(String, String)>,
    name: String,
    attrs: BTreeMap<String, String>,
    /// Optional `style extends <ref>` bound from `styles.pc` or intra-file auto-DRY extraction.
    extends_styles: Vec<String>,
    base_styles: BTreeMap<String, String>,
    variant_styles: BTreeMap<String, BTreeMap<String, String>>,
    children: Vec<IrChild>,
}

enum IrChild {
    Element(IrNode),
    TextLiteral(String),
    TextProp(String),
    Slot { name: String, fallback: Vec<IrChild> },
}

struct LowerCtx<'a> {
    options: &'a ImportOptions,
    css_rules: &'a [CssRuleBlock],
    variant_decls: &'a [VariantDecl],
    variant_arm_lookup: &'a BTreeMap<String, String>,
    props: &'a mut BTreeMap<String, String>,
    slots: BTreeSet<String>,
    used_tokens: bool,
    used_component_imports: BTreeMap<String, String>,
    used_triggers: BTreeSet<String>,
    snapped_tokens: Vec<SnappedToken>,
    proposed_tokens: Vec<ProposedToken>,
    unmapped_classes: BTreeSet<String>,
    diagnostics: &'a mut Vec<ImportDiagnostic>,
    node_counter: usize,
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
            base_styles: BTreeMap::new(),
            variant_styles: BTreeMap::new(),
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

fn decode_html_entities(s: &str) -> String {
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

fn parse_prop_interpolation(expr: &str) -> Option<(String, Option<String>)> {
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

fn default_for_prop(name: &str) -> String {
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
// Paperclip Emitters (HTML + Native SwiftUI / Compose)
// ---------------------------------------------------------------------------

fn emit_ir_html(
    node: &IrNode,
    is_root: bool,
    indent: usize,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    let prefix = if is_root { "render " } else { "" };
    let is_component = node.component_ref.is_some();
    let attrs_str = if node.attrs.is_empty() {
        String::new()
    } else {
        let joined: Vec<String> = node
            .attrs
            .iter()
            .map(|(k, v)| {
                if is_component && (v == "true" || v == "false") {
                    format!("{k}: {v}")
                } else {
                    format!("{k}: \"{}\"", escape_pc_string(&decode_html_entities(v)))
                }
            })
            .collect();
        format!("({})", joined.join(", "))
    };
    if let Some((ref ns, ref comp_name)) = node.component_ref {
        if node.extends_styles.is_empty()
            && node.base_styles.is_empty()
            && node.variant_styles.is_empty()
            && node.children.is_empty()
        {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str}\n", node.name));
            return;
        }
        out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str} {{\n", node.name));
        emit_style_blocks(
            &node.extends_styles,
            &node.base_styles,
            &node.variant_styles,
            indent + 1,
            out,
        );
        for child in &node.children {
            emit_ir_child_html(child, indent + 1, prop_renames, out);
        }
        out.push_str(&format!("{pad}}}\n"));
        return;
    }
    // SVG `<text>` must omit `node.name` so Paperclip's `peek_is_text_element()` sees `text(` or `text {`
    // rather than mistaking the node name for a Paperclip `ChildNode::Text` identifier!
    if node.tag == "text" {
        out.push_str(&format!("{pad}{prefix}text{attrs_str} {{\n"));
    } else {
        out.push_str(&format!("{pad}{prefix}{} {}{attrs_str} {{\n", node.tag, node.name));
    }
    emit_style_blocks(
        &node.extends_styles,
        &node.base_styles,
        &node.variant_styles,
        indent + 1,
        out,
    );

    for child in &node.children {
        emit_ir_child_html(child, indent + 1, prop_renames, out);
    }

    out.push_str(&format!("{pad}}}\n"));
}

fn emit_ir_child_html(
    child: &IrChild,
    indent: usize,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    match child {
        IrChild::Element(el) => emit_ir_html(el, false, indent, prop_renames, out),
        IrChild::TextLiteral(s) => {
            out.push_str(&format!("{pad}text \"{}\"\n", escape_pc_string(s)));
        }
        IrChild::TextProp(p) => {
            let name = prop_renames.get(p).unwrap_or(p);
            out.push_str(&format!("{pad}text {name}\n"));
        }
        IrChild::Slot { name, fallback } => {
            if fallback.is_empty() {
                out.push_str(&format!("{pad}slot {name}\n"));
            } else {
                out.push_str(&format!("{pad}slot {name} {{\n"));
                for fc in fallback {
                    emit_ir_child_html(fc, indent + 1, prop_renames, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

fn emit_ir_native(
    node: &IrNode,
    is_root: bool,
    indent: usize,
    target: ImportTarget,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    let prefix = if is_root { "render " } else { "" };
    if let Some((ref ns, ref comp_name)) = node.component_ref {
        let attrs_str = if node.attrs.is_empty() {
            String::new()
        } else {
            let joined: Vec<String> = node
                .attrs
                .iter()
                .map(|(k, v)| format!("{k}: \"{}\"", escape_pc_string(v)))
                .collect();
            format!("({})", joined.join(", "))
        };
        if node.children.is_empty() {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str}\n", node.name));
        } else {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str} {{\n", node.name));
            for child in &node.children {
                emit_ir_child_native(child, indent + 1, target, prop_renames, out);
            }
            out.push_str(&format!("{pad}}}\n"));
        }
        return;
    }

    // Collapse raw `<svg>` subtrees into a clean SF Symbol `Image` in SwiftUI rather than 50 `EmptyView()` VStacks!
    if target == ImportTarget::SwiftUi && node.tag == "svg" {
        let sf_icon = infer_sf_symbol_for_svg(node);
        let (_, text_s) = split_native_styles(&node.base_styles, "Image", target);
        let (mut img_s, _) = split_native_styles(&node.base_styles, "Image", target);
        for (k, v) in text_s {
            img_s.entry(k).or_insert(v);
        }
        out.push_str(&format!("{pad}{prefix}Image(systemName: \"{sf_icon}\") {{\n"));
        emit_style_blocks(&[], &img_s, &BTreeMap::new(), indent + 1, out);
        out.push_str(&format!("{pad}}}\n"));
        return;
    }

    let is_text_only = !node.children.is_empty()
        && node
            .children
            .iter()
            .all(|c| matches!(c, IrChild::TextLiteral(_) | IrChild::TextProp(_)));
    let is_grid = matches!(
        node.base_styles.get("display").map(String::as_str),
        Some("grid" | "inline-grid")
    );
    let is_horizontal = (matches!(
        node.base_styles.get("display").map(String::as_str),
        Some("flex" | "inline-flex")
    ) && node.base_styles.get("flexDirection").map(String::as_str) != Some("column"))
        || is_grid;

    let native_tag = match (target, node.tag.as_str()) {
        (ImportTarget::SwiftUi, "button") => "Button",
        (ImportTarget::Compose, "button") => "Button",
        (_, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "label") if is_text_only => {
            "Text"
        }
        (ImportTarget::SwiftUi, _) if is_horizontal => "HStack",
        (ImportTarget::SwiftUi, _) => "VStack",
        (ImportTarget::Compose, _) if is_horizontal => "Row",
        (ImportTarget::Compose, _) => "Column",
        (ImportTarget::Html, _) => "div",
    };

    let is_button = native_tag == "Button";
    let (mut container_base, text_base) = split_native_styles(&node.base_styles, native_tag, target);
    // Lower CSS `backdropFilter: blur(...)` to Paperclip's native SwiftUI Liquid Glass (`glass(fallback: ...)`)!
    if target == ImportTarget::SwiftUi && node.base_styles.contains_key("backdropFilter") {
        let fb = container_base
            .get("background")
            .filter(|bg| !bg.contains("gradient(") && !bg.contains("glass("))
            .cloned()
            .unwrap_or_else(|| "rgba(255, 255, 255, 0.08)".into());
        container_base.insert("background".into(), format!("glass(fallback: {fb})"));
    }
    let mut container_variants: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut text_variants: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (v, map) in &node.variant_styles {
        // Skip web-only pseudo states like `hover`/`focus` on native if empty after filtering.
        if matches!(v.as_str(), "hover" | "focus" | "focusWithin") {
            continue;
        }
        let (cb, tb) = split_native_styles(map, native_tag, target);
        if !cb.is_empty() {
            container_variants.insert(v.clone(), cb);
        }
        if !tb.is_empty() {
            text_variants.insert(v.clone(), tb);
        }
    }

    out.push_str(&format!("{pad}{prefix}{native_tag} {} {{\n", node.name));
    emit_style_blocks(&[], &container_base, &container_variants, indent + 1, out);

    if is_button && is_text_only {
        // Native `Button` wraps text in an explicit `Text` child so typography styles apply cleanly.
        let inner_pad = "  ".repeat(indent + 1);
        out.push_str(&format!("{inner_pad}Text {}Label {{\n", node.name));
        emit_style_blocks(&[], &text_base, &text_variants, indent + 2, out);
        for child in &node.children {
            emit_ir_child_native(child, indent + 2, target, prop_renames, out);
        }
        out.push_str(&format!("{inner_pad}}}\n"));
    } else if native_tag == "Text" {
        for child in &node.children {
            emit_ir_child_native(child, indent + 1, target, prop_renames, out);
        }
    } else {
        for child in &node.children {
            match child {
                IrChild::TextLiteral(_) | IrChild::TextProp(_) => {
                    let inner_pad = "  ".repeat(indent + 1);
                    out.push_str(&format!("{inner_pad}Text textNode {{\n"));
                    if !text_base.is_empty() || !text_variants.is_empty() {
                        emit_style_blocks(&[], &text_base, &text_variants, indent + 2, out);
                    }
                    emit_ir_child_native(child, indent + 2, target, prop_renames, out);
                    out.push_str(&format!("{inner_pad}}}\n"));
                }
                _ => emit_ir_child_native(child, indent + 1, target, prop_renames, out),
            }
        }
    }

    out.push_str(&format!("{pad}}}\n"));
}

fn emit_ir_child_native(
    child: &IrChild,
    indent: usize,
    target: ImportTarget,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    match child {
        IrChild::Element(el) => emit_ir_native(el, false, indent, target, prop_renames, out),
        IrChild::TextLiteral(s) => {
            out.push_str(&format!("{pad}text \"{}\"\n", escape_pc_string(s)));
        }
        IrChild::TextProp(p) => {
            let name = prop_renames.get(p).unwrap_or(p);
            out.push_str(&format!("{pad}text {name}\n"));
        }
        IrChild::Slot { name, fallback } => {
            if fallback.is_empty() {
                out.push_str(&format!("{pad}slot {name}\n"));
            } else {
                out.push_str(&format!("{pad}slot {name} {{\n"));
                for fc in fallback {
                    emit_ir_child_native(fc, indent + 1, target, prop_renames, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

fn infer_sf_symbol_for_svg(node: &IrNode) -> &'static str {
    let hint = node
        .attrs
        .get("aria-label")
        .or_else(|| node.attrs.get("id"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| node.name.to_ascii_lowercase());
    if hint.contains("sun") || hint.contains("solar") || hint.contains("uv") {
        "sun.max.fill"
    } else if hint.contains("moon") || hint.contains("night") || hint.contains("twilight") {
        "moon.stars.fill"
    } else if hint.contains("wind") {
        "wind"
    } else if hint.contains("rain") || hint.contains("cloud") {
        "cloud.rain.fill"
    } else if hint.contains("wave") || hint.contains("audio") || hint.contains("sound") {
        "waveform"
    } else if hint.contains("radar") || hint.contains("map") || hint.contains("compass") {
        "location.north.circle.fill"
    } else if hint.contains("search") {
        "magnifyingglass"
    } else if hint.contains("play") {
        "play.fill"
    } else {
        "sparkles"
    }
}

fn split_native_styles(
    styles: &BTreeMap<String, String>,
    native_tag: &str,
    target: ImportTarget,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut container = BTreeMap::new();
    let mut text = BTreeMap::new();

    for (k, v) in styles {
        let is_text_prop = matches!(
            k.as_str(),
            "color" | "fontSize" | "fontWeight" | "lineHeight" | "letterSpacing"
        );
        let is_container_prop = matches!(
            k.as_str(),
            "background"
                | "padding"
                | "paddingTop"
                | "paddingRight"
                | "paddingBottom"
                | "paddingLeft"
                | "paddingBlock"
                | "paddingInline"
                | "gap"
                | "borderRadius"
                | "borderWidth"
                | "borderColor"
                | "width"
                | "height"
                | "minWidth"
                | "minHeight"
                | "maxWidth"
                | "opacity"
                | "alignItems"
                | "justifyContent"
        );
        if native_tag == "Text" {
            if is_text_prop || is_container_prop {
                container.insert(k.clone(), v.clone());
            }
        } else if is_text_prop {
            text.insert(k.clone(), v.clone());
        } else if is_container_prop {
            // Compose 48dp touch target hygiene on Button.
            if target == ImportTarget::Compose
                && native_tag == "Button"
                && (k == "minHeight" || k == "minWidth")
                && v == "44px"
            {
                container.insert(k.clone(), "48px".into());
            } else {
                container.insert(k.clone(), v.clone());
            }
        }
    }
    if target == ImportTarget::SwiftUi
        && container.contains_key("borderRadius")
        && matches!(native_tag, "VStack" | "HStack" | "Button")
    {
        container.insert("cornerShape".into(), "squircle".into());
    }
    (container, text)
}

fn emit_style_blocks(
    extends_styles: &[String],
    base: &BTreeMap<String, String>,
    variants: &BTreeMap<String, BTreeMap<String, String>>,
    indent: usize,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    if !extends_styles.is_empty() || !base.is_empty() {
        if !extends_styles.is_empty() {
            let ext = extends_styles.join(", ");
            if base.is_empty() {
                out.push_str(&format!("{pad}style extends {ext}\n"));
            } else {
                out.push_str(&format!("{pad}style extends {ext} {{\n"));
                for (k, v) in base {
                    out.push_str(&format!("{pad}  {k}: {v}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        } else {
            out.push_str(&format!("{pad}style {{\n"));
            for (k, v) in base {
                out.push_str(&format!("{pad}  {k}: {v}\n"));
            }
            out.push_str(&format!("{pad}}}\n"));
        }
    }
    for (var_name, decls) in variants {
        if decls.is_empty() {
            continue;
        }
        out.push_str(&format!("{pad}style variant {var_name} {{\n"));
        for (k, v) in decls {
            out.push_str(&format!("{pad}  {k}: {v}\n"));
        }
        out.push_str(&format!("{pad}}}\n"));
    }
}

// ---------------------------------------------------------------------------
// External `styles.pc` Mixin Matching + Intra-File Auto-DRY Extraction
// ---------------------------------------------------------------------------

fn css_initial_reset(prop: &str) -> Option<&'static str> {
    match prop {
        "width" | "height" | "cursor" => Some("auto"),
        "justifyContent" => Some("flex-start"),
        "alignItems" => Some("stretch"),
        "flexDirection" => Some("row"),
        "flexWrap" => Some("nowrap"),
        "gap" | "padding" | "paddingInline" | "paddingBlock" | "margin" | "borderRadius"
        | "borderWidth" | "minHeight" | "minWidth" => Some("0px"),
        "borderStyle" => Some("none"),
        "background" | "backgroundColor" | "borderColor" => Some("transparent"),
        "overflow" => Some("visible"),
        "flex" => Some("0 1 auto"),
        _ => None,
    }
}

fn apply_external_style_mixins(
    node: &mut IrNode,
    catalog: &StyleMixinCatalog,
    used_imports: &mut BTreeMap<String, String>,
) {
    if node.component_ref.is_none() && node.base_styles.len() >= 3 {
        // Greedily compose up to 3 orthogonal mixins (e.g. `style extends s.borderedCard, s.rowBar`)
        // so elements never trip `pc.lint.prefer-mixin` on their remaining declarations!
        let mut inherited_keys: BTreeSet<String> = BTreeSet::new();
        for _ in 0..3 {
            if node.base_styles.len() < 3 {
                break;
            }
            let mut best: Option<(&StyleMixinEntry, usize, f64)> = None;
            for entry in &catalog.entries {
                if entry.declarations.len() < 3 {
                    continue;
                }
                let ext_ref = format!("{}.{}", entry.namespace, entry.name);
                if node.extends_styles.contains(&ext_ref) {
                    continue;
                }
                // Don't apply a second mixin that would clobber keys already inherited from an earlier mixin.
                if entry
                    .declarations
                    .keys()
                    .any(|k| inherited_keys.contains(k) && !node.base_styles.contains_key(k))
                {
                    continue;
                }
                let exact_matches = entry
                    .declarations
                    .iter()
                    .filter(|(k, v)| node.base_styles.get(*k) == Some(*v))
                    .count();
                let ratio = exact_matches as f64 / entry.declarations.len() as f64;
                let missing_resettable = entry
                    .declarations
                    .keys()
                    .filter(|k| !node.base_styles.contains_key(*k))
                    .all(|k| css_initial_reset(k).is_some());
                if exact_matches >= 3 && ratio >= 0.75 && missing_resettable {
                    let better = match best {
                        None => true,
                        Some((_, b_cnt, b_ratio)) => {
                            exact_matches > b_cnt || (exact_matches == b_cnt && ratio > b_ratio)
                        }
                    };
                    if better {
                        best = Some((entry, exact_matches, ratio));
                    }
                }
            }
            if let Some((entry, _, _)) = best {
                node.extends_styles
                    .push(format!("{}.{}", entry.namespace, entry.name));
                used_imports.insert(entry.namespace.clone(), entry.import_path.clone());
                for (k, v) in &entry.declarations {
                    inherited_keys.insert(k.clone());
                    if node.base_styles.get(k) == Some(v) {
                        node.base_styles.remove(k);
                    } else if !node.base_styles.contains_key(k) {
                        if let Some(reset) = css_initial_reset(k) {
                            if reset != v.as_str() {
                                node.base_styles.insert(k.clone(), reset.to_string());
                            }
                        }
                    }
                }
            } else {
                break;
            }
        }
    }
    for child in &mut node.children {
        match child {
            IrChild::Element(el) => apply_external_style_mixins(el, catalog, used_imports),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        apply_external_style_mixins(el, catalog, used_imports);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_node_styles_snapshot(
    node: &IrNode,
    out: &mut Vec<(String, BTreeMap<String, String>)>,
) {
    if node.component_ref.is_none() && node.extends_styles.is_empty() && node.base_styles.len() >= 4 {
        out.push((node.tag.clone(), node.base_styles.clone()));
    }
    for child in &node.children {
        match child {
            IrChild::Element(el) => collect_node_styles_snapshot(el, out),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        collect_node_styles_snapshot(el, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn apply_local_mixin_to_tree(
    node: &mut IrNode,
    mixin_name: &str,
    shared: &BTreeMap<String, String>,
) {
    if node.component_ref.is_none()
        && !node.extends_styles.iter().any(|s| s == mixin_name)
        && shared.len() >= 3
    {
        let exact_matches = shared
            .iter()
            .filter(|(k, v)| node.base_styles.get(*k) == Some(*v))
            .count();
        let ratio = exact_matches as f64 / shared.len() as f64;
        let missing_resettable = shared
            .keys()
            .filter(|k| !node.base_styles.contains_key(*k))
            .all(|k| css_initial_reset(k).is_some());
        if exact_matches >= 3 && ratio >= 0.75 && missing_resettable {
            node.extends_styles.push(mixin_name.to_string());
            for (k, v) in shared {
                if node.base_styles.get(k) == Some(v) {
                    node.base_styles.remove(k);
                } else if !node.base_styles.contains_key(k) {
                    if let Some(reset) = css_initial_reset(k) {
                        if reset != v.as_str() {
                            node.base_styles.insert(k.clone(), reset.to_string());
                        }
                    }
                }
            }
        }
    }
    for child in &mut node.children {
        match child {
            IrChild::Element(el) => apply_local_mixin_to_tree(el, mixin_name, shared),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        apply_local_mixin_to_tree(el, mixin_name, shared);
                    }
                }
            }
            _ => {}
        }
    }
}

fn extract_local_dry_mixins(
    root: &mut IrNode,
    out_mixins: &mut Vec<(String, BTreeMap<String, String>)>,
) {
    for round in 1..=5 {
        let mut nodes = Vec::new();
        collect_node_styles_snapshot(root, &mut nodes);
        if nodes.len() < 2 {
            break;
        }
        let mut best_shared: Option<(String, BTreeMap<String, String>, usize)> = None;
        for i in 0..nodes.len() {
            for j in (i + 1)..nodes.len() {
                let mut inter = BTreeMap::new();
                for (k, v) in &nodes[i].1 {
                    if nodes[j].1.get(k) == Some(v) {
                        inter.insert(k.clone(), v.clone());
                    }
                }
                if inter.len() < 4 {
                    continue;
                }
                let match_count = nodes
                    .iter()
                    .filter(|(_, m)| inter.iter().all(|(k, v)| m.get(k) == Some(v)))
                    .count();
                let score = match_count * inter.len();
                if best_shared.as_ref().map(|(_, _, s)| score > *s).unwrap_or(true) {
                    let hint = if nodes[i].0 == nodes[j].0 {
                        nodes[i].0.clone()
                    } else {
                        "shared".to_string()
                    };
                    best_shared = Some((hint, inter, score));
                }
            }
        }
        let Some((hint, shared, _)) = best_shared else {
            break;
        };
        let suffix = if round == 1 {
            "Base".to_string()
        } else {
            format!("Base{round}")
        };
        let mixin_name = format!("{hint}{suffix}");
        apply_local_mixin_to_tree(root, &mixin_name, &shared);
        out_mixins.push((mixin_name, shared));
    }
}

// ---------------------------------------------------------------------------
// Tailwind Utility Decoder
// ---------------------------------------------------------------------------

fn apply_tailwind_class(
    raw: &str,
    base: &mut BTreeMap<String, String>,
    variants: &mut BTreeMap<String, BTreeMap<String, String>>,
    ctx: &mut LowerCtx<'_>,
) {
    let mut parts: Vec<&str> = raw.split(':').collect();
    let utility = parts.pop().unwrap_or("");
    if utility.is_empty() {
        return;
    }

    let mut variant_key: Option<String> = None;
    for prefix in parts {
        match prefix {
            "hover" => variant_key = Some("hover".into()),
            "active" => {
                if let Some(arm) = ctx.variant_arm_lookup.get("active") {
                    if !arm.is_empty() {
                        variant_key = Some(arm.clone());
                    }
                } else {
                    variant_key = Some("press".into());
                }
            }
            "focus" | "focus-visible" => variant_key = Some("focus".into()),
            "focus-within" => variant_key = Some("focusWithin".into()),
            "disabled" => variant_key = Some("disabled".into()),
            "checked" => variant_key = Some("checked".into()),
            "open" | "data-[state=open]" => variant_key = Some("open".into()),
            "dark" => variant_key = Some("dark".into()),
            "light" => variant_key = Some("light".into()),
            "rtl" => variant_key = Some("rtl".into()),
            "motion-reduce" => variant_key = Some("reducedMotion".into()),
            "sm" | "md" | "lg" => {
                ctx.used_triggers.insert(prefix.to_string());
                variant_key = Some(prefix.to_string());
            }
            other => {
                if let Some(arm) = ctx.variant_arm_lookup.get(other) {
                    if !arm.is_empty() {
                        variant_key = Some(arm.clone());
                    }
                } else {
                    ctx.unmapped_classes.insert(raw.to_string());
                    return;
                }
            }
        }
    }

    let mut decls = decode_tailwind_utility(utility, raw, ctx);
    // Support custom `<style>` class selectors (both plain `.op-oled` and variant-prefixed `mode-drum:op-led-glow-cobalt`)!
    if decls.is_empty() {
        let dot_sel = format!(".{utility}");
        let mut matched_custom_css = false;
        for rule in ctx.css_rules {
            let sel = rule.selector.trim();
            if sel == dot_sel || sel.split(',').any(|s| s.trim() == dot_sel) {
                matched_custom_css = true;
                if variant_key.is_some() {
                    for (prop, val) in &rule.decls {
                        if prop.starts_with("--") || prop.starts_with("-webkit-") || prop.starts_with("-moz-") {
                            continue;
                        }
                        let pc_prop = to_camel_case(prop);
                        let snapped = snap_css_value(&pc_prop, val, prop, ctx);
                        decls.push((pc_prop, snapped));
                    }
                }
            }
        }
        if matched_custom_css && decls.is_empty() {
            // Plain `.op-*` already applied during `<style>` pass — don't falsely report as unmapped!
            return;
        }
    }
    if decls.is_empty() {
        ctx.unmapped_classes.insert(raw.to_string());
        return;
    }

    let target_map = if let Some(vk) = variant_key {
        variants.entry(vk).or_default()
    } else {
        base
    };
    for (k, v) in decls {
        // Compose multiple Tailwind transform utilities (`-translate-x-1/2 rotate-45`) instead of clobbering!
        if k == "transform" {
            if let Some(existing) = target_map.get_mut("transform") {
                if !existing.contains(&v) {
                    existing.push(' ');
                    existing.push_str(&v);
                }
                continue;
            }
        }
        target_map.insert(k, v);
    }
}

fn decode_tailwind_utility(
    util: &str,
    full_class: &str,
    ctx: &mut LowerCtx<'_>,
) -> Vec<(String, String)> {
    // Simple exact-match layout & typography utilities.
    match util {
        "block" => return vec![("display".into(), "block".into())],
        "inline-block" => return vec![("display".into(), "inline-block".into())],
        "inline" => return vec![("display".into(), "inline".into())],
        "flex" => return vec![("display".into(), "flex".into())],
        "inline-flex" => return vec![("display".into(), "inline-flex".into())],
        "grid" => return vec![("display".into(), "grid".into())],
        "inline-grid" => return vec![("display".into(), "inline-grid".into())],
        "hidden" => return vec![("display".into(), "none".into())],
        "flex-row" => return vec![("flexDirection".into(), "row".into())],
        "flex-col" => return vec![("flexDirection".into(), "column".into())],
        "flex-wrap" => return vec![("flexWrap".into(), "wrap".into())],
        "flex-nowrap" => return vec![("flexWrap".into(), "nowrap".into())],
        "flex-1" => return vec![("flex".into(), "1".into())],
        "shrink" => return vec![("flexShrink".into(), "1".into())],
        "shrink-0" => return vec![("flexShrink".into(), "0".into())],
        "grow" => return vec![("flexGrow".into(), "1".into())],
        "grow-0" => return vec![("flexGrow".into(), "0".into())],
        "min-w-0" => return vec![("minWidth".into(), "0px".into())],
        "aspect-square" => return vec![("aspectRatio".into(), "1 / 1".into())],
        "aspect-video" => return vec![("aspectRatio".into(), "16 / 9".into())],
        "object-cover" => return vec![("objectFit".into(), "cover".into())],
        "object-contain" => return vec![("objectFit".into(), "contain".into())],
        "text-balance" => return vec![("textWrap".into(), "balance".into())],
        "w-1/2" => return vec![("width".into(), "50%".into())],
        "w-1/3" => return vec![("width".into(), "33.333%".into())],
        "w-2/3" => return vec![("width".into(), "66.667%".into())],
        "inset-x-0" => return vec![("left".into(), "0px".into()), ("right".into(), "0px".into())],
        "inset-y-0" => return vec![("top".into(), "0px".into()), ("bottom".into(), "0px".into())],
        "z-0" => return vec![("zIndex".into(), "0".into())],
        "z-10" => return vec![("zIndex".into(), "10".into())],
        "z-20" => return vec![("zIndex".into(), "20".into())],
        "z-30" => return vec![("zIndex".into(), "30".into())],
        "z-40" => return vec![("zIndex".into(), "40".into())],
        "z-50" => return vec![("zIndex".into(), "50".into())],
        "ring-offset-2" => return vec![("outlineOffset".into(), "2px".into())],
        "line-clamp-1" => {
            return vec![
                ("overflow".into(), "hidden".into()),
                ("textOverflow".into(), "ellipsis".into()),
                ("whiteSpace".into(), "nowrap".into()),
            ];
        }
        "line-clamp-2" | "line-clamp-3" => {
            return vec![("overflow".into(), "hidden".into())];
        }
        "items-start" => return vec![("alignItems".into(), "flex-start".into())],
        "items-center" => return vec![("alignItems".into(), "center".into())],
        "items-end" => return vec![("alignItems".into(), "flex-end".into())],
        "items-stretch" => return vec![("alignItems".into(), "stretch".into())],
        "items-baseline" => return vec![("alignItems".into(), "baseline".into())],
        "justify-start" => return vec![("justifyContent".into(), "flex-start".into())],
        "justify-center" => return vec![("justifyContent".into(), "center".into())],
        "justify-end" => return vec![("justifyContent".into(), "flex-end".into())],
        "justify-between" => return vec![("justifyContent".into(), "space-between".into())],
        "justify-around" => return vec![("justifyContent".into(), "space-around".into())],
        "justify-evenly" => return vec![("justifyContent".into(), "space-evenly".into())],
        "self-start" => return vec![("alignSelf".into(), "flex-start".into())],
        "self-center" => return vec![("alignSelf".into(), "center".into())],
        "self-end" => return vec![("alignSelf".into(), "flex-end".into())],
        "relative" => return vec![("position".into(), "relative".into())],
        "absolute" => return vec![("position".into(), "absolute".into())],
        "fixed" => return vec![("position".into(), "fixed".into())],
        "sticky" => return vec![("position".into(), "sticky".into())],
        "inset-0" => return vec![("inset".into(), "0px".into())],
        "overflow-hidden" => return vec![("overflow".into(), "hidden".into())],
        "overflow-auto" => return vec![("overflow".into(), "auto".into())],
        "overflow-visible" => return vec![("overflow".into(), "visible".into())],
        "w-full" => return vec![("width".into(), "100%".into())],
        "w-auto" => return vec![("width".into(), "auto".into())],
        "w-fit" => return vec![("width".into(), "fit-content".into())],
        "h-full" => return vec![("height".into(), "100%".into())],
        "h-auto" => return vec![("height".into(), "auto".into())],
        "h-fit" => return vec![("height".into(), "fit-content".into())],
        "mx-auto" => return vec![("marginInline".into(), "auto".into())],
        "font-normal" => return vec![("fontWeight".into(), "400".into())],
        "font-medium" => return vec![("fontWeight".into(), "500".into())],
        "font-semibold" => return vec![("fontWeight".into(), "600".into())],
        "font-bold" => return vec![("fontWeight".into(), "700".into())],
        "font-extrabold" => return vec![("fontWeight".into(), "800".into())],
        "leading-none" => return vec![("lineHeight".into(), "1".into())],
        "leading-tight" => return vec![("lineHeight".into(), "1.25".into())],
        "leading-snug" => return vec![("lineHeight".into(), "1.375".into())],
        "leading-normal" => return vec![("lineHeight".into(), "1.5".into())],
        "leading-relaxed" => return vec![("lineHeight".into(), "1.625".into())],
        "tracking-tight" => return vec![("letterSpacing".into(), "-0.025em".into())],
        "tracking-normal" => return vec![("letterSpacing".into(), "0em".into())],
        "tracking-wide" => return vec![("letterSpacing".into(), "0.025em".into())],
        "tracking-wider" => return vec![("letterSpacing".into(), "0.05em".into())],
        "text-left" => return vec![("textAlign".into(), "left".into())],
        "text-center" => return vec![("textAlign".into(), "center".into())],
        "text-right" => return vec![("textAlign".into(), "right".into())],
        "uppercase" => return vec![("textTransform".into(), "uppercase".into())],
        "lowercase" => return vec![("textTransform".into(), "lowercase".into())],
        "capitalize" => return vec![("textTransform".into(), "capitalize".into())],
        "whitespace-nowrap" => return vec![("whiteSpace".into(), "nowrap".into())],
        "whitespace-normal" => return vec![("whiteSpace".into(), "normal".into())],
        "break-words" => return vec![("overflowWrap".into(), "anywhere".into())],
        "break-all" => return vec![("wordBreak".into(), "break-all".into())],
        "truncate" => {
            return vec![
                ("overflow".into(), "hidden".into()),
                ("textOverflow".into(), "ellipsis".into()),
                ("whiteSpace".into(), "nowrap".into()),
            ];
        }
        "cursor-pointer" => return vec![("cursor".into(), "pointer".into())],
        "cursor-not-allowed" => return vec![("cursor".into(), "not-allowed".into())],
        "cursor-default" => return vec![("cursor".into(), "default".into())],
        "pointer-events-none" => return vec![("pointerEvents".into(), "none".into())],
        "pointer-events-auto" => return vec![("pointerEvents".into(), "auto".into())],
        "tabular-nums" => return vec![("fontVariantNumeric".into(), "tabular-nums".into())],
        "select-none" => return vec![("userSelect".into(), "none".into())],
        "border-t" => {
            let mut out = vec![
                ("borderTopWidth".into(), "1px".into()),
                ("borderTopStyle".into(), "solid".into()),
            ];
            if let Some(tok) = ctx.options.tokens.find_by_name("border") {
                ctx.used_tokens = true;
                out.push(("borderTopColor".into(), format!("{}.{}", ctx.options.token_alias, tok.name)));
            }
            return out;
        }
        "border-l" => {
            let mut out = vec![
                ("borderLeftWidth".into(), "1px".into()),
                ("borderLeftStyle".into(), "solid".into()),
            ];
            if let Some(tok) = ctx.options.tokens.find_by_name("border") {
                ctx.used_tokens = true;
                out.push(("borderLeftColor".into(), format!("{}.{}", ctx.options.token_alias, tok.name)));
            }
            return out;
        }
        "border-r" => {
            let mut out = vec![
                ("borderRightWidth".into(), "1px".into()),
                ("borderRightStyle".into(), "solid".into()),
            ];
            if let Some(tok) = ctx.options.tokens.find_by_name("border") {
                ctx.used_tokens = true;
                out.push(("borderRightColor".into(), format!("{}.{}", ctx.options.token_alias, tok.name)));
            }
            return out;
        }
        "font-mono" => {
            if let Some(tok) = ctx.options.tokens.find_by_name("fontMono") {
                ctx.used_tokens = true;
                return vec![("fontFamily".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
            }
            if ctx.options.strict_tokens {
                return vec![("fontVariantNumeric".into(), "tabular-nums".into())];
            }
            return vec![("fontFamily".into(), "monospace".into())];
        }
        "font-sans" => {
            if let Some(tok) = ctx.options.tokens.find_by_name("fontSans") {
                ctx.used_tokens = true;
                return vec![("fontFamily".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
            }
            if ctx.options.strict_tokens {
                return Vec::new();
            }
            return vec![("fontFamily".into(), "sans-serif".into())];
        }
        "font-serif" => {
            if let Some(tok) = ctx.options.tokens.find_by_name("fontSerif") {
                ctx.used_tokens = true;
                return vec![("fontFamily".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
            }
            if ctx.options.strict_tokens {
                return Vec::new();
            }
            return vec![("fontFamily".into(), "serif".into())];
        }
        "border-b" => {
            let mut out = vec![
                ("borderBottomWidth".into(), "1px".into()),
                ("borderBottomStyle".into(), "solid".into()),
            ];
            if let Some(tok) = ctx.options.tokens.find_by_name("border") {
                ctx.used_tokens = true;
                out.push(("borderBottomColor".into(), format!("{}.{}", ctx.options.token_alias, tok.name)));
            }
            return out;
        }
        "border" => {
            let mut out = vec![
                ("borderWidth".into(), "1px".into()),
                ("borderStyle".into(), "solid".into()),
            ];
            if let Some(tok) = ctx.options.tokens.find_by_name("border") {
                ctx.used_tokens = true;
                out.push(("borderColor".into(), format!("{}.{}", ctx.options.token_alias, tok.name)));
            }
            return out;
        }
        "border-0" => return vec![("borderWidth".into(), "0px".into())],
        "border-2" => {
            return vec![
                ("borderWidth".into(), "2px".into()),
                ("borderStyle".into(), "solid".into()),
            ];
        }
        "border-dashed" => return vec![("borderStyle".into(), "dashed".into())],
        "border-solid" => return vec![("borderStyle".into(), "solid".into())],
        "border-none" => return vec![("borderStyle".into(), "none".into())],
        "outline-none" => return vec![("outline".into(), "none".into())],
        "transition" | "transition-colors" | "transition-opacity" | "transition-all" => {
            return vec![("transitionDuration".into(), "150ms".into())];
        }
        "shadow-none" => return vec![("boxShadow".into(), "none".into())],
        "shadow-inner" => {
            return vec![("boxShadow".into(), "inset 0px 2px 4px rgba(0, 0, 0, 0.24)".into())];
        }
        "shadow-sm" => return vec![("boxShadow".into(), "0px 1px 2px rgba(0, 0, 0, 0.12)".into())],
        "shadow" | "shadow-md" => {
            return vec![("boxShadow".into(), "0px 4px 12px rgba(0, 0, 0, 0.18)".into())];
        }
        "shadow-lg" | "shadow-xl" => {
            return vec![("boxShadow".into(), "0px 10px 24px rgba(0, 0, 0, 0.24)".into())];
        }
        "shadow-2xl" => {
            return vec![("boxShadow".into(), "0px 24px 48px rgba(0, 0, 0, 0.42)".into())];
        }
        "backdrop-blur-none" => return vec![("backdropFilter".into(), "none".into())],
        "backdrop-blur-sm" => return vec![("backdropFilter".into(), "blur(4px)".into())],
        "backdrop-blur" => return vec![("backdropFilter".into(), "blur(8px)".into())],
        "backdrop-blur-md" => return vec![("backdropFilter".into(), "blur(12px)".into())],
        "backdrop-blur-lg" => return vec![("backdropFilter".into(), "blur(16px)".into())],
        "backdrop-blur-xl" => return vec![("backdropFilter".into(), "blur(24px)".into())],
        "backdrop-blur-2xl" => return vec![("backdropFilter".into(), "blur(40px)".into())],
        "backdrop-blur-3xl" => return vec![("backdropFilter".into(), "blur(64px)".into())],
        "my-auto" => return vec![("marginBlock".into(), "auto".into())],
        "ml-auto" => return vec![("marginLeft".into(), "auto".into())],
        "mr-auto" => return vec![("marginRight".into(), "auto".into())],
        "mt-auto" => return vec![("marginTop".into(), "auto".into())],
        "mb-auto" => return vec![("marginBottom".into(), "auto".into())],
        _ => {}
    }

    // Arbitrary shadow (`shadow-[0_0_8px_rgba(255,59,31,0.7)]`) and backdrop-blur (`backdrop-blur-[20px]`)
    if let Some(arg) = util.strip_prefix("shadow-") {
        if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("boxShadow".into(), inner.replace('_', " "))];
        }
    }
    if let Some(arg) = util.strip_prefix("backdrop-blur-") {
        if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("backdropFilter".into(), format!("blur({inner})"))];
        }
    }

    // Arbitrary tracking & leading (`tracking-[0.18em]`, `leading-[1.05]`)
    if let Some(arg) = util.strip_prefix("tracking-") {
        if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("letterSpacing".into(), inner.replace('_', " "))];
        }
    }
    if let Some(arg) = util.strip_prefix("leading-") {
        if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("lineHeight".into(), inner.replace('_', " "))];
        }
    }

    // Transforms (`rotate-*`, `-rotate-*`, `translate-x-*`, `-translate-x-*`, `translate-y-*`, `-translate-y-*`, `scale-*`)
    let (neg_util, unsigned_util) = match util.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, util),
    };
    if let Some(arg) = unsigned_util.strip_prefix("rotate-") {
        let deg_val = if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            Some(if neg_util && !inner.starts_with('-') { format!("-{inner}") } else { inner.to_string() })
        } else if let Ok(n) = arg.parse::<f64>() {
            let signed = if neg_util { -n } else { n };
            Some(format!("{}deg", format_num(signed)))
        } else {
            None
        };
        if let Some(v) = deg_val {
            return vec![("transform".into(), format!("rotate({v})"))];
        }
    }
    if let Some(arg) = unsigned_util.strip_prefix("translate-x-") {
        if let Some(v) = parse_tailwind_length(arg, neg_util) {
            return vec![("transform".into(), format!("translateX({v})"))];
        }
    }
    if let Some(arg) = unsigned_util.strip_prefix("translate-y-") {
        if let Some(v) = parse_tailwind_length(arg, neg_util) {
            return vec![("transform".into(), format!("translateY({v})"))];
        }
    }
    if let Some(arg) = unsigned_util.strip_prefix("scale-") {
        if let Ok(n) = arg.parse::<f64>() {
            return vec![("transform".into(), format!("scale({})", format_num(n / 100.0)))];
        }
    }
    if let Some(arg) = util.strip_prefix("brightness-") {
        if let Ok(n) = arg.parse::<f64>() {
            return vec![("filter".into(), format!("brightness({})", format_num(n / 100.0)))];
        }
    }

    // SVG fill & stroke utilities (`fill-[#1c1917]`, `stroke-white/40`)
    if let Some(arg) = util.strip_prefix("fill-") {
        if let Some(col) = resolve_tailwind_color(arg, "fill", full_class, ColorRoleHint::Text, ctx) {
            return vec![("fill".into(), col)];
        }
    }
    if let Some(arg) = util.strip_prefix("stroke-") {
        if let Some(col) = resolve_tailwind_color(arg, "stroke", full_class, ColorRoleHint::Border, ctx) {
            return vec![("stroke".into(), col)];
        }
    }

    // Grid columns/rows & spans: `grid-cols-1..12`, `grid-cols-[240px_1fr_280px]`, `grid-rows-*`, `col-span-*`, `row-span-*`
    if let Some(cols) = util.strip_prefix("grid-cols-") {
        if let Some(inner) = cols.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("gridTemplateColumns".into(), inner.replace('_', " "))];
        }
        if let Ok(n) = cols.parse::<u32>() {
            if (1..=12).contains(&n) {
                return vec![("gridTemplateColumns".into(), format!("repeat({n}, minmax(0, 1fr))"))];
            }
        }
    }
    if let Some(rows) = util.strip_prefix("grid-rows-") {
        if let Some(inner) = rows.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("gridTemplateRows".into(), inner.replace('_', " "))];
        }
        if let Ok(n) = rows.parse::<u32>() {
            if (1..=12).contains(&n) {
                return vec![("gridTemplateRows".into(), format!("repeat({n}, minmax(0, 1fr))"))];
            }
        }
    }
    if let Some(span) = util.strip_prefix("col-span-") {
        if span == "full" {
            return vec![("gridColumn".into(), "1 / -1".into())];
        }
        if let Ok(n) = span.parse::<u32>() {
            if (1..=12).contains(&n) {
                return vec![("gridColumn".into(), format!("span {n} / span {n}"))];
            }
        }
    }
    if let Some(span) = util.strip_prefix("row-span-") {
        if span == "full" {
            return vec![("gridRow".into(), "1 / -1".into())];
        }
        if let Ok(n) = span.parse::<u32>() {
            if (1..=12).contains(&n) {
                return vec![("gridRow".into(), format!("span {n} / span {n}"))];
            }
        }
    }
    if let Some(arg) = util.strip_prefix("z-") {
        if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return vec![("zIndex".into(), inner.to_string())];
        }
        if let Ok(n) = arg.parse::<i32>() {
            return vec![("zIndex".into(), n.to_string())];
        }
    }
    for (pref, prop) in [
        ("inset-", "inset"),
        ("top-", "top"),
        ("right-", "right"),
        ("bottom-", "bottom"),
        ("left-", "left"),
    ] {
        if let Some(arg) = unsigned_util.strip_prefix(pref) {
            if let Some(v) = parse_tailwind_length(arg, neg_util) {
                return vec![(prop.to_string(), v)];
            }
        }
    }

    // Negative margin & spacing (`-mt-2`, `-mx-4`, `-space-x-1.5`)
    if neg_util {
        for (pref, prop) in [
            ("m-", "margin"),
            ("mx-", "marginInline"),
            ("my-", "marginBlock"),
            ("mt-", "marginTop"),
            ("mr-", "marginRight"),
            ("mb-", "marginBottom"),
            ("ml-", "marginLeft"),
        ] {
            if let Some(arg) = unsigned_util.strip_prefix(pref) {
                if let Some(v) = parse_tailwind_length(arg, true) {
                    return vec![(prop.to_string(), v)];
                }
            }
        }
        if let Some(arg) = unsigned_util.strip_prefix("space-x-") {
            if parse_tailwind_length(arg, false).is_some() {
                return vec![("gap".into(), "0px".into())];
            }
        }
    }

    // Spacing utilities (`p-*`, `px-*`, `py-*`, `m-*`, `gap-*`, `space-y-*`)
    let spacing_prefixes: &[(&str, &str)] = &[
        ("p-", "padding"),
        ("px-", "paddingInline"),
        ("py-", "paddingBlock"),
        ("pt-", "paddingTop"),
        ("pr-", "paddingRight"),
        ("pb-", "paddingBottom"),
        ("pl-", "paddingLeft"),
        ("m-", "margin"),
        ("mx-", "marginInline"),
        ("my-", "marginBlock"),
        ("mt-", "marginTop"),
        ("mr-", "marginRight"),
        ("mb-", "marginBottom"),
        ("ml-", "marginLeft"),
        ("gap-", "gap"),
        ("gap-x-", "columnGap"),
        ("gap-y-", "rowGap"),
        ("space-y-", "gap"),
        ("space-x-", "gap"),
    ];
    for (pref, prop) in spacing_prefixes {
        if let Some(arg) = util.strip_prefix(pref) {
            if let Some(val) = resolve_tailwind_spacing(arg, prop, full_class, ctx) {
                return vec![((*prop).to_string(), val)];
            }
        }
    }

    // Sizing (`w-*`, `h-*`, `min-w-*`, `min-h-*`, `max-w-*`, `max-h-*`, `size-*`)
    if let Some(arg) = util.strip_prefix("max-w-") {
        let px = match arg {
            "xs" => Some("320px".to_string()),
            "sm" => Some("384px".to_string()),
            "md" => Some("448px".to_string()),
            "lg" => Some("512px".to_string()),
            "xl" => Some("576px".to_string()),
            "2xl" => Some("672px".to_string()),
            "3xl" => Some("768px".to_string()),
            "full" => Some("100%".to_string()),
            "none" => Some("none".to_string()),
            _ => parse_tailwind_length(arg, false),
        };
        if let Some(v) = px {
            return vec![("maxWidth".into(), v)];
        }
    }
    for (pref, prop) in [
        ("min-w-", "minWidth"),
        ("min-h-", "minHeight"),
        ("max-h-", "maxHeight"),
        ("w-", "width"),
        ("h-", "height"),
    ] {
        if let Some(arg) = util.strip_prefix(pref) {
            if let Some(v) = parse_tailwind_length(arg, false) {
                return vec![(prop.to_string(), v)];
            }
        }
    }
    if let Some(arg) = util.strip_prefix("size-") {
        if let Some(v) = parse_tailwind_length(arg, false) {
            return vec![("width".into(), v.clone()), ("height".into(), v)];
        }
    }

    // Border radius (`rounded`, `rounded-*`)
    if util == "rounded" {
        return vec![("borderRadius".into(), snap_radius_px(4.0, full_class, ctx))];
    }
    if let Some(arg) = util.strip_prefix("rounded-") {
        if let Some(tok) = ctx
            .options
            .tokens
            .find_by_name(arg)
            .filter(|e| e.kind == TokenKind::Radius)
            .or_else(|| ctx.options.tokens.find_by_name(&format!("radius-{arg}")))
        {
            ctx.used_tokens = true;
            record_snap(ctx, full_class, "borderRadius", &tok.name, "semantic-name");
            return vec![("borderRadius".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
        }
        let px = match arg {
            "none" => Some(0.0),
            "sm" => Some(4.0),
            "md" => Some(8.0),
            "lg" => Some(10.0),
            "xl" => Some(12.0),
            "2xl" => Some(16.0),
            "3xl" => Some(24.0),
            "full" | "pill" => Some(999.0),
            _ => parse_arbitrary_px(arg),
        };
        if let Some(n) = px {
            return vec![("borderRadius".into(), snap_radius_px(n, full_class, ctx))];
        }
    }

    // Font size (`text-xs`, `text-sm`, `text-base`, `text-lg`, `text-font-lg`, `text-[15px]`)
    if let Some(arg) = util.strip_prefix("text-") {
        if let Some(tok) = ctx
            .options
            .tokens
            .find_by_name(arg)
            .filter(|e| e.kind == TokenKind::FontSize)
        {
            ctx.used_tokens = true;
            record_snap(ctx, full_class, "fontSize", &tok.name, "semantic-name");
            return vec![("fontSize".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
        }
        if let Some(px) = match arg {
            "xs" => Some(12.0),
            "sm" => Some(14.0),
            "base" | "md" => Some(16.0),
            "lg" => Some(18.0),
            "xl" => Some(20.0),
            "2xl" => Some(24.0),
            "3xl" => Some(30.0),
            "4xl" => Some(36.0),
            _ => parse_arbitrary_px(arg),
        } {
            return vec![("fontSize".into(), snap_font_size_px(px, full_class, ctx))];
        }
        // Otherwise `text-*` is a text color!
        if let Some(col) = resolve_tailwind_color(arg, "color", full_class, ColorRoleHint::Text, ctx) {
            return vec![("color".into(), col)];
        }
    }

    // Background color (`bg-*`)
    if let Some(arg) = util.strip_prefix("bg-") {
        if let Some(col) = resolve_tailwind_color(arg, "background", full_class, ColorRoleHint::Background, ctx) {
            return vec![("background".into(), col)];
        }
    }

    // Border color (`border-*`)
    if let Some(arg) = util.strip_prefix("border-") {
        if let Some(col) = resolve_tailwind_color(arg, "borderColor", full_class, ColorRoleHint::Border, ctx) {
            return vec![("borderColor".into(), col)];
        }
    }

    // Focus ring & outline (`ring`, `ring-2`, `ring-accent`, `outline-2`, `outline-offset-2`)
    if util == "ring" || util == "ring-2" || util == "outline-2" || util == "outline" {
        let fw = ctx
            .options
            .tokens
            .find_by_name("focusWidth")
            .map(|e| {
                ctx.used_tokens = true;
                format!("{}.{}", ctx.options.token_alias, e.name)
            })
            .unwrap_or_else(|| "2px".into());
        return vec![
            ("outlineWidth".into(), fw.clone()),
            ("outlineStyle".into(), "solid".into()),
            ("outlineOffset".into(), fw),
        ];
    }
    if let Some(arg) = util.strip_prefix("outline-offset-") {
        if let Ok(n) = arg.parse::<f64>() {
            return vec![("outlineOffset".into(), format_px(n))];
        }
    }
    if let Some(arg) = util.strip_prefix("ring-").or_else(|| util.strip_prefix("outline-")) {
        if let Some(col) = resolve_tailwind_color(arg, "outlineColor", full_class, ColorRoleHint::Border, ctx) {
            return vec![("outlineColor".into(), col)];
        }
    }

    // Opacity (`opacity-50`, `opacity-90`, `opacity-opacity-hover`)
    if let Some(arg) = util.strip_prefix("opacity-") {
        if let Some(tok) = ctx
            .options
            .tokens
            .find_by_name(arg)
            .filter(|e| e.kind == TokenKind::Opacity)
            .or_else(|| {
                ctx.options
                    .tokens
                    .find_by_name(&format!("opacity-{arg}"))
                    .filter(|e| e.kind == TokenKind::Opacity)
            })
        {
            ctx.used_tokens = true;
            record_snap(ctx, full_class, "opacity", &tok.name, "semantic-name");
            return vec![("opacity".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
        }
        if let Ok(pct) = arg.parse::<f64>() {
            let op = (pct / 100.0).clamp(0.0, 1.0);
            if let Some((tok, diff)) = ctx.options.tokens.snap_opacity(op) {
                if diff <= 0.15 {
                    ctx.used_tokens = true;
                    record_snap(ctx, full_class, "opacity", &tok.name, "opacity-snap");
                    return vec![("opacity".into(), format!("{}.{}", ctx.options.token_alias, tok.name))];
                }
            }
            return vec![("opacity".into(), format_num(op))];
        }
    }

    Vec::new()
}

// ---------------------------------------------------------------------------
// Token Snapping Helpers
// ---------------------------------------------------------------------------

fn resolve_tailwind_spacing(
    arg: &str,
    prop: &str,
    full_class: &str,
    ctx: &mut LowerCtx<'_>,
) -> Option<String> {
    if arg == "0" {
        return Some("0px".into());
    }
    // Check semantic token name first (e.g. `p-space-md`, `gap-sm`)
    if let Some(tok) = ctx
        .options
        .tokens
        .find_by_name(arg)
        .or_else(|| ctx.options.tokens.find_by_name(&format!("space-{arg}")))
    {
        ctx.used_tokens = true;
        record_snap(ctx, full_class, prop, &tok.name, "semantic-name");
        return Some(format!("{}.{}", ctx.options.token_alias, tok.name));
    }
    let px = parse_arbitrary_or_scale_px(arg)?;
    Some(snap_spacing_px(px, prop, full_class, ctx))
}

fn snap_spacing_px(px: f64, prop: &str, source: &str, ctx: &mut LowerCtx<'_>) -> String {
    if px == 0.0 {
        return "0px".into();
    }
    if let Some((tok, diff)) = ctx.options.tokens.snap_px(px, TokenKind::Spacing) {
        if diff <= 6.0 {
            ctx.used_tokens = true;
            record_snap(ctx, source, prop, &tok.name, "scale-snap");
            return format!("{}.{}", ctx.options.token_alias, tok.name);
        }
    }
    if ctx.options.strict_tokens && !ctx.options.tokens.is_empty() {
        ctx.diagnostics.push(ImportDiagnostic {
            severity: "warning".into(),
            code: "unmapped-spacing".into(),
            message: format!("Spacing literal `{source}` ({px}px) did not closely match a spacing token in tokens.pc."),
        });
    }
    format_px(px)
}

fn snap_radius_px(px: f64, source: &str, ctx: &mut LowerCtx<'_>) -> String {
    if px == 0.0 {
        return "0px".into();
    }
    if let Some((tok, diff)) = ctx.options.tokens.snap_px(px, TokenKind::Radius) {
        if diff <= 8.0 || (px >= 500.0 && tok.px.unwrap_or(0.0) >= 500.0) {
            ctx.used_tokens = true;
            record_snap(ctx, source, "borderRadius", &tok.name, "radius-snap");
            return format!("{}.{}", ctx.options.token_alias, tok.name);
        }
    }
    format_px(px)
}

fn snap_font_size_px(px: f64, source: &str, ctx: &mut LowerCtx<'_>) -> String {
    if let Some((tok, diff)) = ctx.options.tokens.snap_px(px, TokenKind::FontSize) {
        if diff <= 2.0 {
            ctx.used_tokens = true;
            record_snap(ctx, source, "fontSize", &tok.name, "font-size-snap");
            return format!("{}.{}", ctx.options.token_alias, tok.name);
        }
    }
    format_px(px)
}

fn parse_tailwind_alpha(alpha_str: &str) -> Option<f64> {
    let s = alpha_str.trim();
    if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        let inner = inner.trim();
        if let Some(pct) = inner.strip_suffix('%') {
            return pct.trim().parse::<f64>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0));
        }
        return inner.parse::<f64>().ok().map(|v| v.clamp(0.0, 1.0));
    }
    s.parse::<f64>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0))
}

fn format_rgba(rgb: [u8; 3], alpha: f64) -> String {
    format!("rgba({}, {}, {}, {})", rgb[0], rgb[1], rgb[2], format_num(alpha))
}

fn resolve_tailwind_color(
    arg: &str,
    prop: &str,
    full_class: &str,
    role: ColorRoleHint,
    ctx: &mut LowerCtx<'_>,
) -> Option<String> {
    let (base_arg, alpha_opt) = match arg.split_once('/') {
        Some((b, a)) => (b, parse_tailwind_alpha(a)),
        None => (arg, None),
    };
    if base_arg == "transparent" {
        return Some("transparent".into());
    }
    if base_arg == "current" {
        return Some("currentColor".into());
    }
    // Translucent alpha modifier (e.g. `bg-white/15`, `text-white/60`, `bg-[#121520]/90`):
    // NEVER strip alpha and snap to an opaque token (which turns Liquid Glass into solid blobs!).
    if let Some(alpha) = alpha_opt {
        if alpha < 0.999 {
            let rgb = if let Some(tok) = ctx.options.tokens.find_by_name(base_arg) {
                tok.rgb
            } else if let Some(inner) = base_arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                parse_color_rgb(inner)
            } else {
                tailwind_palette_rgb(base_arg)
            };
            if let Some(rgb) = rgb {
                return Some(format_rgba(rgb, alpha));
            }
        }
    }
    // 1. Direct semantic token name in `tokens.pc` (`bg-surface`, `text-ink-muted`, `bg-accent`).
    if let Some(tok) = ctx.options.tokens.find_by_name(base_arg) {
        ctx.used_tokens = true;
        record_snap(ctx, full_class, prop, &tok.name, "semantic-name");
        return Some(format!("{}.{}", ctx.options.token_alias, tok.name));
    }
    // 2. Arbitrary hex `[#4f46e5]` or CSS var `[var(--accent)]`.
    if let Some(inner) = base_arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return Some(snap_css_color(inner, prop, full_class, role, ctx));
    }
    // 3. Standard Tailwind color palette -> RGB -> snap ONLY when perceptually close (ΔE <= 22.0)
    //    so distinct hues (cobalt, emerald, amber, OLED black) are NEVER silently corrupted!
    if let Some(rgb) = tailwind_palette_rgb(base_arg) {
        let hex = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        if let Some((tok, dist)) = ctx.options.tokens.snap_color(rgb, role) {
            if dist <= 22.0 {
                ctx.used_tokens = true;
                let strat = if dist <= 18.0 { "exact-color-snap" } else { "perceptual-color-snap" };
                record_snap(ctx, full_class, prop, &tok.name, strat);
                return Some(format!("{}.{}", ctx.options.token_alias, tok.name));
            }
            if ctx.options.strict_tokens {
                let suggested = suggest_semantic_token_name(base_arg);
                ctx.proposed_tokens.push(ProposedToken {
                    suggested_name: suggested.clone(),
                    value: hex.clone(),
                    source_class: full_class.to_string(),
                    nearest_existing: format!("{}.{}", ctx.options.token_alias, tok.name),
                });
                ctx.diagnostics.push(ImportDiagnostic {
                    severity: "warning".into(),
                    code: "no-close-color-token".into(),
                    message: format!(
                        "Class `{full_class}` ({hex}) has no close semantic token in tokens.pc (nearest: `{}.{}`, ΔE={dist:.1}). Add `public token {suggested} = {hex}` to tokens.pc or use a semantic class like `bg-surface` / `bg-accent` / `bg-danger`.",
                        ctx.options.token_alias, tok.name
                    ),
                });
            }
        }
        return Some(hex);
    }
    None
}

fn suggest_semantic_token_name(tw_color: &str) -> String {
    if tw_color.starts_with("amber") || tw_color.starts_with("yellow") {
        "warning".into()
    } else if tw_color.starts_with("emerald") || tw_color.starts_with("green") {
        "success".into()
    } else if tw_color.starts_with("sky") || tw_color.starts_with("blue") || tw_color.starts_with("indigo") {
        "accent".into()
    } else if tw_color.starts_with("red") || tw_color.starts_with("rose") {
        "danger".into()
    } else {
        to_camel_case(tw_color)
    }
}

fn snap_css_value(pc_prop: &str, raw_val: &str, css_prop: &str, ctx: &mut LowerCtx<'_>) -> String {
    let val = raw_val.trim();
    // Handle `var(--foo)` directly against `tokens.pc`.
    if let Some(var_inner) = val.strip_prefix("var(").and_then(|s| s.strip_suffix(')')) {
        let var_name = var_inner.split(',').next().unwrap_or("").trim();
        let cleaned = var_name
            .strip_prefix("--dw-")
            .or_else(|| var_name.strip_prefix("--"))
            .unwrap_or(var_name);
        if let Some(tok) = ctx.options.tokens.find_by_name(cleaned) {
            ctx.used_tokens = true;
            record_snap(ctx, val, pc_prop, &tok.name, "css-var");
            return format!("{}.{}", ctx.options.token_alias, tok.name);
        }
    }

    if matches!(
        pc_prop,
        "color" | "background" | "backgroundColor" | "borderColor" | "outlineColor"
    ) {
        let role = match pc_prop {
            "color" => ColorRoleHint::Text,
            "borderColor" | "outlineColor" => ColorRoleHint::Border,
            _ => ColorRoleHint::Background,
        };
        return snap_css_color(val, pc_prop, css_prop, role, ctx);
    }
    if matches!(
        pc_prop,
        "padding"
            | "paddingTop"
            | "paddingRight"
            | "paddingBottom"
            | "paddingLeft"
            | "paddingBlock"
            | "paddingInline"
            | "gap"
            | "rowGap"
            | "columnGap"
    ) {
        if let Some(px) = parse_px_or_rem(val) {
            return snap_spacing_px(px, pc_prop, val, ctx);
        }
    }
    if pc_prop == "borderRadius" {
        if let Some(px) = parse_px_or_rem(val) {
            return snap_radius_px(px, val, ctx);
        }
    }
    if pc_prop == "fontSize" {
        if let Some(px) = parse_px_or_rem(val) {
            return snap_font_size_px(px, val, ctx);
        }
    }
    val.to_string()
}

fn snap_css_color(
    val: &str,
    prop: &str,
    source: &str,
    role: ColorRoleHint,
    ctx: &mut LowerCtx<'_>,
) -> String {
    if val == "transparent" || val == "currentColor" || val == "inherit" {
        return val.to_string();
    }
    // Preserve translucent `rgba(...)` / 8-digit hex with alpha < 1.0 intact (never flatten glass to opaque tokens!).
    if is_translucent_color(val) {
        return val.to_string();
    }
    if let Some(rgb) = parse_color_rgb(val) {
        if let Some((tok, dist)) = ctx.options.tokens.snap_color(rgb, role) {
            if dist <= 22.0 {
                ctx.used_tokens = true;
                let strat = if dist <= 18.0 { "exact-color-snap" } else { "perceptual-color-snap" };
                record_snap(ctx, source, prop, &tok.name, strat);
                return format!("{}.{}", ctx.options.token_alias, tok.name);
            }
        }
    }
    val.to_string()
}

fn is_translucent_color(raw: &str) -> bool {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 8 {
            if let Ok(a) = u8::from_str_radix(&hex[6..8], 16) {
                return a < 255;
            }
        }
        if hex.len() == 4 {
            if let Ok(a) = u8::from_str_radix(&hex[3..4], 16) {
                return a < 15;
            }
        }
    }
    if let Some(inner) = s.strip_prefix("rgba(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<&str> = inner
            .split(|c: char| c == ',' || c == '/')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if let Some(last) = parts.get(3) {
            if let Ok(a) = last.parse::<f64>() {
                return a < 0.999;
            }
        }
    }
    false
}

fn record_snap(ctx: &mut LowerCtx<'_>, source: &str, prop: &str, token: &str, strategy: &str) {
    let tok_ref = format!("{}.{token}", ctx.options.token_alias);
    if !ctx
        .snapped_tokens
        .iter()
        .any(|s| s.source == source && s.property == prop && s.token == tok_ref)
    {
        ctx.snapped_tokens.push(SnappedToken {
            source: source.to_string(),
            property: prop.to_string(),
            token: tok_ref,
            strategy: strategy.to_string(),
        });
    }
}

// ---------------------------------------------------------------------------
// Minimal HTML/JSX & CSS Parsers (zero external deps)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum HtmlAstNode {
    Element(HtmlElement),
    Text(String),
}

#[derive(Debug, Clone)]
struct HtmlElement {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<HtmlAstNode>,
}

impl HtmlElement {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) fn parse_html_nodes_for_lens(
    input: &str,
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> Vec<LensHtmlNode> {
    parse_html_nodes(input, diagnostics)
        .into_iter()
        .map(convert_ast_node)
        .collect()
}

pub(crate) enum LensHtmlNode {
    Element(LensHtmlElement),
    Text(String),
}

pub(crate) struct LensHtmlElement {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<LensHtmlNode>,
}

impl LensHtmlElement {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn convert_ast_node(n: HtmlAstNode) -> LensHtmlNode {
    match n {
        HtmlAstNode::Text(t) => LensHtmlNode::Text(t),
        HtmlAstNode::Element(el) => LensHtmlNode::Element(LensHtmlElement {
            tag: el.tag,
            attrs: el.attrs,
            children: el.children.into_iter().map(convert_ast_node).collect(),
        }),
    }
}

pub(crate) struct DecodedElementStyles {
    pub base: BTreeMap<String, String>,
    pub variants: BTreeMap<String, BTreeMap<String, String>>,
    pub used_tokens: bool,
    pub snapped_tokens: Vec<SnappedToken>,
    pub unmapped_classes: BTreeSet<String>,
}

pub(crate) fn decode_element_styles_for_lens(
    tag: &str,
    class_attr: &str,
    inline_style_attr: Option<&str>,
    variant_arm_lookup: &BTreeMap<String, String>,
    options: &ImportOptions,
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> DecodedElementStyles {
    let mut base = BTreeMap::new();
    let mut variants = BTreeMap::new();
    let mut dummy_props = BTreeMap::new();
    let empty_rules = Vec::new();
    let mut ctx = LowerCtx {
        options,
        css_rules: &empty_rules,
        variant_decls: &[],
        variant_arm_lookup,
        props: &mut dummy_props,
        slots: BTreeSet::new(),
        used_tokens: false,
        used_component_imports: BTreeMap::new(),
        used_triggers: BTreeSet::new(),
        snapped_tokens: Vec::new(),
        proposed_tokens: Vec::new(),
        unmapped_classes: BTreeSet::new(),
        diagnostics,
        node_counter: 0,
    };

    for raw_cls in class_attr.split_whitespace() {
        apply_tailwind_class(raw_cls, &mut base, &mut variants, &mut ctx);
    }
    if let Some(inline_style) = inline_style_attr {
        for (prop, val) in parse_css_declarations(inline_style) {
            let pc_prop = to_camel_case(&prop);
            let snapped = snap_css_value(&pc_prop, &val, &prop, &mut ctx);
            base.insert(pc_prop, snapped);
        }
    }
    // Auto-a11y for newly created or button nodes when requested.
    if options.auto_a11y {
        if tag == "button" {
            if !base.contains_key("borderWidth") && !base.contains_key("border") {
                base.insert("borderWidth".into(), "0px".into());
            }
            if !base.contains_key("minHeight") && !base.contains_key("height") {
                base.insert("minHeight".into(), "44px".into());
            }
            if !base.contains_key("minWidth") && !base.contains_key("width") {
                base.insert("minWidth".into(), "44px".into());
            }
            if !variants.contains_key("focus") {
                let focus_w = options
                    .tokens
                    .find_by_name("focusWidth")
                    .map(|e| format!("{}.{}", options.token_alias, e.name));
                let focus_c = options
                    .tokens
                    .find_by_name("accent")
                    .map(|e| format!("{}.{}", options.token_alias, e.name));
                if let (Some(fw), Some(fc)) = (focus_w, focus_c) {
                    ctx.used_tokens = true;
                    let f = variants.entry("focus".into()).or_default();
                    f.insert("outlineWidth".into(), fw.clone());
                    f.insert("outlineStyle".into(), "solid".into());
                    f.insert("outlineColor".into(), fc);
                    f.insert("outlineOffset".into(), fw);
                }
            }
        }
        if matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p")
            && !base.contains_key("margin")
            && !base.contains_key("marginTop")
            && !base.contains_key("marginBottom")
        {
            base.insert("margin".into(), "0px".into());
        }
    }

    // Prune redundant variant overrides whose resolved value matches base.
    for decls in variants.values_mut() {
        decls.retain(|k, v| {
            let Some(base_v) = base.get(k) else {
                return true;
            };
            if base_v == v {
                return false;
            }
            let prefix = format!("{}.", options.token_alias);
            let resolve = |s: &str| -> Option<&str> {
                let name = s.strip_prefix(&prefix)?;
                options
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
    variants.retain(|_, decls| !decls.is_empty());

    DecodedElementStyles {
        base,
        variants,
        used_tokens: ctx.used_tokens,
        snapped_tokens: ctx.snapped_tokens,
        unmapped_classes: ctx.unmapped_classes,
    }
}

pub(crate) fn parse_prop_interpolation_for_lens(expr: &str) -> Option<(String, Option<String>)> {
    parse_prop_interpolation(expr)
}

pub(crate) fn default_for_prop_for_lens(name: &str) -> String {
    default_for_prop(name)
}

pub(crate) fn to_camel_case_for_lens(s: &str) -> String {
    to_camel_case(s)
}

fn find_effective_root_element(nodes: Vec<HtmlAstNode>) -> Option<HtmlElement> {
    let el = nodes.into_iter().find_map(|n| match n {
        HtmlAstNode::Element(el) if !el.tag.starts_with('!') => Some(el),
        _ => None,
    })?;
    let tag_lower = el.tag.to_ascii_lowercase();
    if tag_lower == "html" {
        if let Some(body) = el.children.into_iter().find_map(|c| match c {
            HtmlAstNode::Element(ce) if ce.tag.eq_ignore_ascii_case("body") => Some(ce),
            _ => None,
        }) {
            return find_effective_root_element(body.children);
        }
        return None;
    }
    if tag_lower == "body" {
        return find_effective_root_element(el.children);
    }
    Some(el)
}

fn unwrap_jsx_return(source: &str) -> (Option<String>, String) {
    let trimmed = source.trim();
    // Detect `export function Foo(...) { return ( <...> ); }`
    let fn_name = trimmed
        .find("function ")
        .and_then(|idx| {
            let after = &trimmed[idx + 9..];
            let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')?;
            let name = after[..end].trim();
            if !name.is_empty() {
                Some(name.to_string())
            } else {
                None
            }
        });

    if let Some(ret_idx) = trimmed.find("return") {
        let after_ret = &trimmed[ret_idx + 6..];
        if let Some(lt) = after_ret.find('<') {
            if let Some(gt) = after_ret.rfind('>') {
                if gt > lt {
                    return (fn_name, after_ret[lt..=gt].to_string());
                }
            }
        }
    }
    (fn_name, trimmed.to_string())
}

fn extract_style_blocks(source: &str) -> (String, String) {
    let mut html_out = String::new();
    let mut css_out = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("<style") {
        html_out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(open_end) = after.find('>') else {
            html_out.push_str(after);
            return (html_out, css_out);
        };
        let body = &after[open_end + 1..];
        if let Some(close) = body.find("</style>") {
            css_out.push_str(&body[..close]);
            css_out.push('\n');
            rest = &body[close + 8..];
        } else {
            css_out.push_str(body);
            return (html_out, css_out);
        }
    }
    html_out.push_str(rest);
    (html_out, css_out)
}

fn parse_html_nodes(input: &str, diagnostics: &mut Vec<ImportDiagnostic>) -> Vec<HtmlAstNode> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<HtmlElement> = Vec::new();
    let mut roots: Vec<HtmlAstNode> = Vec::new();

    while pos < bytes.len() {
        if input[pos..].starts_with("<!--") {
            if let Some(end) = input[pos + 4..].find("-->") {
                pos += 4 + end + 3;
                continue;
            }
            break;
        }
        if input[pos..].starts_with("{/*") {
            if let Some(end) = input[pos + 3..].find("*/}") {
                pos += 3 + end + 3;
                continue;
            }
            break;
        }
        if bytes[pos] == b'<' {
            // Closing tag
            if input[pos..].starts_with("</") {
                if let Some(gt) = input[pos + 2..].find('>') {
                    let close_tag = input[pos + 2..pos + 2 + gt].trim().to_ascii_lowercase();
                    pos += 2 + gt + 1;
                    while let Some(top) = stack.pop() {
                        let matched = top.tag.to_ascii_lowercase() == close_tag;
                        push_node(&mut stack, &mut roots, HtmlAstNode::Element(top));
                        if matched {
                            break;
                        }
                    }
                    continue;
                }
            }
            // Opening tag
            if let Some((el, self_closing, next_pos)) = parse_open_tag(input, pos) {
                pos = next_pos;
                let is_void = self_closing
                    || matches!(
                        el.tag.to_ascii_lowercase().as_str(),
                        "input" | "img" | "br" | "hr" | "meta" | "link" | "area" | "base" | "col"
                    );
                if is_void {
                    push_node(&mut stack, &mut roots, HtmlAstNode::Element(el));
                } else {
                    stack.push(el);
                }
                continue;
            } else {
                diagnostics.push(ImportDiagnostic {
                    severity: "warning".into(),
                    code: "malformed-tag".into(),
                    message: format!("Skipped malformed `<` near byte offset {pos}."),
                });
                pos += 1;
                continue;
            }
        }
        // Text node until next `<`
        let next_lt = input[pos..].find('<').map(|i| pos + i).unwrap_or(bytes.len());
        let text = &input[pos..next_lt];
        pos = next_lt;
        if !text.is_empty() {
            push_node(&mut stack, &mut roots, HtmlAstNode::Text(text.to_string()));
        }
    }

    while let Some(top) = stack.pop() {
        push_node(&mut stack, &mut roots, HtmlAstNode::Element(top));
    }
    roots
}

fn push_node(stack: &mut [HtmlElement], roots: &mut Vec<HtmlAstNode>, node: HtmlAstNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

fn parse_open_tag(input: &str, start: usize) -> Option<(HtmlElement, bool, usize)> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let tag_start = i;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_' || bytes[i] == b'.')
    {
        i += 1;
    }
    if i == tag_start {
        return None;
    }
    let tag = input[tag_start..i].to_string();
    let mut attrs = Vec::new();
    let mut self_closing = false;

    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        if input[i..].starts_with("/>") {
            self_closing = true;
            i += 2;
            break;
        }
        if bytes[i] == b'>' {
            i += 1;
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let attr_name = input[name_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let attr_val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let v = input[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
                v
            } else if i < bytes.len() && bytes[i] == b'{' {
                // JSX `{...}` attribute value
                let mut depth = 0usize;
                let v_start = i + 1;
                while i < bytes.len() {
                    if bytes[i] == b'{' {
                        depth += 1;
                    } else if bytes[i] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            let inner = input[v_start..i].trim();
                            i += 1;
                            let stripped = inner
                                .strip_prefix('"')
                                .and_then(|s| s.strip_suffix('"'))
                                .or_else(|| inner.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                                .unwrap_or(inner);
                            attrs.push((attr_name, stripped.to_string()));
                            break;
                        }
                    }
                    i += 1;
                }
                continue;
            } else {
                let v_start = i;
                while i < bytes.len()
                    && !bytes[i].is_ascii_whitespace()
                    && bytes[i] != b'>'
                    && bytes[i] != b'/'
                {
                    i += 1;
                }
                input[v_start..i].to_string()
            }
        } else {
            "true".to_string()
        };
        attrs.push((attr_name, attr_val));
    }

    Some((
        HtmlElement {
            tag,
            attrs,
            children: Vec::new(),
        },
        self_closing,
        i,
    ))
}

#[derive(Debug, Clone)]
struct CssRuleBlock {
    selector: String,
    media_variant: Option<String>,
    decls: Vec<(String, String)>,
}

fn parse_css_rules(css: &str) -> Vec<CssRuleBlock> {
    let mut rules = Vec::new();
    let cleaned = strip_css_comments(css);
    parse_css_block(&cleaned, None, &mut rules);
    rules
}

fn parse_css_block(css: &str, media_variant: Option<&str>, out: &mut Vec<CssRuleBlock>) {
    let bytes = css.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let Some(open_rel) = css[i..].find('{') else {
            break;
        };
        let header = css[i..i + open_rel].trim();
        let body_start = i + open_rel + 1;
        let mut depth = 1usize;
        let mut j = body_start;
        while j < bytes.len() && depth > 0 {
            if bytes[j] == b'{' {
                depth += 1;
            } else if bytes[j] == b'}' {
                depth -= 1;
            }
            j += 1;
        }
        let body = &css[body_start..j.saturating_sub(1)];
        i = j;

        if header.starts_with("@media") {
            let mv = if header.contains("prefers-color-scheme: dark") {
                Some("dark")
            } else if header.contains("prefers-color-scheme: light") {
                Some("light")
            } else {
                None
            };
            parse_css_block(body, mv.or(media_variant), out);
        } else if header.starts_with("@theme") {
            out.push(CssRuleBlock {
                selector: "@theme".into(),
                media_variant: None,
                decls: parse_css_declarations(body),
            });
        } else {
            let decls = parse_css_declarations(body);
            for sel in header.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                out.push(CssRuleBlock {
                    selector: sel.to_string(),
                    media_variant: media_variant.map(str::to_string),
                    decls: decls.clone(),
                });
            }
        }
    }
}

fn parse_css_declarations(body: &str) -> Vec<(String, String)> {
    let mut decls = Vec::new();
    for part in body.split(';') {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_end_matches("!important").trim();
        if !key.is_empty() && !val.is_empty() {
            decls.push((key.to_string(), val.to_string()));
        }
    }
    decls
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn match_css_rule(
    rule: &CssRuleBlock,
    tag: &str,
    id: Option<&str>,
    classes: &[String],
    variant_lookup: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let sel = rule.selector.trim();
    // Split off pseudo-class (`:hover`, `:focus`, `:disabled`) or `[data-tone="secondary"]`.
    let mut variant = rule.media_variant.clone();
    let mut base_sel = sel;
    for (pseudo, pv) in [
        (":hover", "hover"),
        (":active", "press"),
        (":focus-visible", "focus"),
        (":focus-within", "focusWithin"),
        (":focus", "focus"),
        (":disabled", "disabled"),
    ] {
        if let Some(stripped) = base_sel.strip_suffix(pseudo) {
            base_sel = stripped.trim();
            variant = Some(pv.to_string());
            break;
        }
    }
    if let Some(br_idx) = base_sel.find("[data-") {
        if let Some(end_idx) = base_sel[br_idx..].find(']') {
            let attr_expr = &base_sel[br_idx + 1..br_idx + end_idx];
            if let Some((_, rhs)) = attr_expr.split_once('=') {
                let arm = rhs.trim().trim_matches('"').trim_matches('\'');
                if let Some(mapped) = variant_lookup.get(arm) {
                    variant = Some(mapped.clone());
                } else {
                    variant = Some(to_camel_case(arm));
                }
            }
            base_sel = base_sel[..br_idx].trim();
        }
    }
    if base_sel.is_empty() {
        return None;
    }
    let matches_elem = if let Some(cls) = base_sel.strip_prefix('.') {
        classes.iter().any(|c| c == cls)
    } else if let Some(id_sel) = base_sel.strip_prefix('#') {
        id == Some(id_sel)
    } else {
        base_sel.eq_ignore_ascii_case(tag)
    };
    if matches_elem {
        Some(variant)
    } else {
        None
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

fn parse_color_rgb(raw: &str) -> Option<[u8; 3]> {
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
fn perceptual_color_distance(a: [u8; 3], b: [u8; 3]) -> f64 {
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

fn tailwind_palette_rgb(name: &str) -> Option<[u8; 3]> {
    match name {
        "white" => Some([255, 255, 255]),
        "black" => Some([0, 0, 0]),
        // Slate / Gray / Zinc / Neutral
        "slate-50" | "gray-50" | "zinc-50" | "neutral-50" => Some([248, 250, 252]),
        "slate-100" | "gray-100" | "zinc-100" | "neutral-100" => Some([241, 245, 249]),
        "slate-200" | "gray-200" | "zinc-200" | "neutral-200" => Some([226, 232, 240]),
        "slate-300" | "gray-300" | "zinc-300" | "neutral-300" => Some([203, 213, 225]),
        "slate-400" | "gray-400" | "zinc-400" | "neutral-400" => Some([148, 163, 184]),
        "slate-500" | "gray-500" | "zinc-500" | "neutral-500" => Some([100, 116, 139]),
        "slate-600" | "gray-600" | "zinc-600" | "neutral-600" => Some([71, 85, 105]),
        "slate-700" | "gray-700" | "zinc-700" | "neutral-700" => Some([51, 65, 85]),
        "slate-800" | "gray-800" | "zinc-800" | "neutral-800" => Some([30, 41, 59]),
        "slate-900" | "gray-900" | "zinc-900" | "neutral-900" => Some([15, 23, 42]),
        "slate-950" | "gray-950" | "zinc-950" | "neutral-950" => Some([2, 6, 23]),
        // Blue / Sky / Cyan / Teal / Indigo / Violet / Purple / Pink
        "sky-200" => Some([186, 230, 253]),
        "sky-300" => Some([125, 211, 252]),
        "sky-400" => Some([56, 189, 248]),
        "sky-500" => Some([14, 165, 233]),
        "sky-600" => Some([2, 132, 199]),
        "cyan-300" => Some([103, 232, 249]),
        "cyan-400" => Some([34, 211, 238]),
        "cyan-500" => Some([6, 182, 212]),
        "teal-300" => Some([94, 234, 212]),
        "teal-400" => Some([45, 212, 191]),
        "teal-500" => Some([20, 184, 166]),
        "blue-200" => Some([191, 219, 254]),
        "blue-300" => Some([147, 197, 253]),
        "blue-400" => Some([96, 165, 250]),
        "blue-500" => Some([59, 130, 246]),
        "blue-600" => Some([37, 99, 235]),
        "indigo-200" => Some([199, 210, 254]),
        "indigo-300" => Some([165, 180, 252]),
        "indigo-400" => Some([129, 140, 248]),
        "indigo-500" => Some([99, 102, 241]),
        "indigo-600" => Some([79, 70, 229]),
        "indigo-700" => Some([67, 56, 202]),
        "violet-300" => Some([196, 181, 253]),
        "violet-400" => Some([167, 139, 250]),
        "violet-500" => Some([139, 92, 246]),
        "violet-600" => Some([124, 58, 237]),
        "purple-300" => Some([216, 180, 254]),
        "purple-400" => Some([192, 132, 252]),
        "purple-500" => Some([168, 85, 247]),
        "fuchsia-400" => Some([232, 121, 249]),
        "pink-300" => Some([249, 168, 212]),
        "pink-400" => Some([244, 114, 182]),
        "pink-500" => Some([236, 72, 153]),
        // Red / Rose / Orange
        "red-300" | "rose-300" => Some([252, 165, 165]),
        "red-400" | "rose-400" => Some([248, 113, 113]),
        "red-500" | "rose-500" => Some([239, 68, 68]),
        "red-600" | "rose-600" => Some([220, 38, 38]),
        "red-700" | "rose-700" => Some([185, 28, 28]),
        "orange-300" => Some([253, 186, 116]),
        "orange-400" => Some([251, 146, 60]),
        "orange-500" => Some([249, 115, 22]),
        "orange-600" => Some([234, 88, 12]),
        // Emerald / Green / Amber / Yellow
        "emerald-200" | "green-200" => Some([167, 243, 208]),
        "emerald-300" | "green-300" => Some([110, 231, 183]),
        "emerald-400" | "green-400" => Some([52, 211, 153]),
        "emerald-500" | "green-500" => Some([16, 185, 129]),
        "emerald-600" | "green-600" => Some([5, 150, 105]),
        "amber-100" | "yellow-100" => Some([254, 243, 199]),
        "amber-200" | "yellow-200" => Some([253, 230, 138]),
        "amber-300" | "yellow-300" => Some([252, 211, 77]),
        "amber-400" => Some([251, 191, 36]),
        "amber-500" => Some([245, 158, 11]),
        "yellow-400" => Some([250, 204, 21]),
        "yellow-500" => Some([234, 179, 8]),
        _ => None,
    }
}

fn parse_tailwind_length(arg: &str, neg: bool) -> Option<String> {
    if let Some(inner) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let clean = inner.trim().replace('_', " ");
        if clean.is_empty() {
            return None;
        }
        if neg && !clean.starts_with('-') {
            return Some(format!("-{clean}"));
        }
        return Some(clean);
    }
    let sign = if neg { "-" } else { "" };
    match arg {
        "auto" => return Some("auto".into()),
        "full" => return Some(format!("{sign}100%")),
        "fit" => return Some("fit-content".into()),
        "min" => return Some("min-content".into()),
        "max" => return Some("max-content".into()),
        "1/2" => return Some(format!("{sign}50%")),
        "1/3" => return Some(format!("{sign}33.333%")),
        "2/3" => return Some(format!("{sign}66.667%")),
        "1/4" => return Some(format!("{sign}25%")),
        "3/4" => return Some(format!("{sign}75%")),
        _ => {}
    }
    let px = parse_arbitrary_or_scale_px(arg)?;
    let signed = if neg { -px } else { px };
    Some(format_px(signed))
}

fn parse_arbitrary_or_scale_px(arg: &str) -> Option<f64> {
    if let Some(px) = parse_arbitrary_px(arg) {
        return Some(px);
    }
    if arg == "px" {
        return Some(1.0);
    }
    arg.parse::<f64>().ok().map(|n| n * 4.0)
}

fn parse_arbitrary_px(arg: &str) -> Option<f64> {
    let inner = arg.strip_prefix('[')?.strip_suffix(']')?;
    parse_px_or_rem(inner)
}

fn parse_px_or_rem(val: &str) -> Option<f64> {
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

fn format_px(px: f64) -> String {
    format!("{}px", format_num(px))
}

fn format_num(n: f64) -> String {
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

fn to_camel_case(s: &str) -> String {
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

fn to_pascal_case(s: &str) -> String {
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

fn escape_pc_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TOKENS: &str = r#"
public token surface = #141820
public token surfaceAlt = #1e2433
public token ink = #f8fafc
public token inkMuted = #cbd5e1
public token border = #334155
public token accent = #38bdf8
public token accentInk = #0b1120
public token danger = #f87171
public token dangerInk = #0b1120
public token spaceXs = 4px
public token spaceSm = 8px
public token spaceMd = 16px
public token spaceLg = 24px
public token radiusSm = 6px
public token radiusMd = 10px
public token radiusPill = 999px
public token fontSm = 13px
public token fontMd = 15px
public token fontLg = 18px
public token focusWidth = 2px
public token opacityHover = 0.92
public token opacityDisabled = 0.5
"#;

    #[test]
    fn translates_constrained_tailwind_button_to_valid_tokenized_pc() {
        let html = r#"
        <button
          data-component="ActionButton"
          data-variant-tone="primary | secondary | danger"
          class="inline-flex items-center gap-2 px-4 py-2 rounded-lg bg-accent text-accent-ink font-semibold hover:opacity-90 disabled:opacity-50 tone-secondary:bg-surface-alt tone-secondary:text-ink tone-secondary:border tone-danger:bg-danger tone-danger:text-danger-ink">
          <slot name="icon" />
          <span>{label ?? "Deploy"}</span>
        </button>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert_eq!(res.component_name, "ActionButton");
        assert!(res.pc_source.contains("variant tone = primary | secondary | danger"), "{}", res.pc_source);
        assert!(res.pc_source.contains("prop label: string = \"Deploy\""), "{}", res.pc_source);
        assert!(res.pc_source.contains("background: t.accent"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant secondary"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant danger"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant hover"), "{}", res.pc_source);
        assert!(res.pc_source.contains("slot icon"), "{}", res.pc_source);
        // Must parse cleanly as Paperclip!
        let parsed = parse_document(&res.pc_source, "action-button.pc");
        assert!(parsed.is_ok(), "generated .pc failed to parse: {:?}\n{}", parsed.err(), res.pc_source);
    }

    #[test]
    fn translates_same_tailwind_card_to_valid_swiftui_and_compose_pc() {
        let html = r#"
        <article
          data-component="PricingCard"
          data-variant-featured
          class="flex flex-col gap-3 p-4 rounded-lg border bg-slate-900 text-white featured:border-sky-400">
          <h3 class="text-lg font-bold text-white">{title ?? "Pro Plan"}</h3>
          <p class="text-sm text-slate-300">{subtitle ?? "Everything for agentic teams."}</p>
          <button class="inline-flex items-center justify-center px-4 py-2 rounded-md bg-sky-400 text-slate-950 font-semibold">
            {ctaLabel ?? "Upgrade"}
          </button>
        </article>
        "#;
        let tokens = TokenCatalog::from_tokens_pc(SAMPLE_TOKENS);
        for target in [ImportTarget::Html, ImportTarget::SwiftUi, ImportTarget::Compose] {
            let opts = ImportOptions {
                target,
                token_import: Some("../tokens.pc".into()),
                tokens: tokens.clone(),
                ..Default::default()
            };
            let res = import_html_to_pc(html, &opts);
            assert!(!res.has_errors, "target {:?} diagnostics: {:?}", target, res.diagnostics);
            let parsed = parse_document(&res.pc_source, "pricing-card.pc");
            assert!(parsed.is_ok(), "target {:?} failed parse: {:?}\n{}", target, parsed.err(), res.pc_source);
            assert!(!res.snapped_tokens.is_empty(), "expected token snapping on {:?}", target);
        }
    }

    #[test]
    fn imports_css_root_vars_into_tokens_pc() {
        let css = r#"
        :root {
          --surface: #0f172a;
          --accent: #38bdf8;
          --space-md: 16px;
        }
        [data-theme="light"] {
          --surface: #ffffff;
          --accent: #0369a1;
        }
        "#;
        let pc = import_css_tokens_to_pc(css);
        assert!(pc.contains("public token surface = #0f172a"), "{pc}");
        assert!(pc.contains("public token spaceMd = 16px"), "{pc}");
        assert!(pc.contains("token variant light"), "{pc}");
        assert!(parse_document(&pc, "tokens.pc").is_ok(), "{pc}");
    }

    #[test]
    fn auto_extends_external_mixins_contracts_and_dedupes_local_styles() {
        let styles_pc = r#"
target html
import "./tokens.pc" as t

public style rowBar {
  display: flex
  alignItems: center
  justifyContent: space-between
  gap: t.spaceSm
}

public style borderedCard {
  background: t.surfaceAlt
  borderWidth: 1px
  borderStyle: solid
  borderColor: t.border
  borderRadius: t.radiusMd
  padding: t.spaceMd
}
"#;
        let html = r#"
        <section data-component="InvoicePanel" class="flex flex-col gap-4 p-4 bg-surface text-ink">
          <div class="flex items-center justify-between gap-2 bg-surface-alt border rounded-md p-4">
            <span>{title ?? "Invoices"}</span>
            <span class="px-2 py-1 rounded-full border text-sm text-ink-muted">Paid</span>
          </div>
          <div class="flex items-center justify-between gap-2">
            <span>Total</span>
            <span class="px-2 py-1 rounded-full border text-sm text-ink-muted">$4,200</span>
          </div>
        </section>
        "#;
        let catalog = StyleMixinCatalog::from_styles_pc(styles_pc, "s", "../styles.pc");
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            style_mixins: catalog,
            contract: Some(ContractBinding {
                import_path: "../contracts.pc".into(),
                namespace: "api".into(),
                contract_name: "InvoicePanelProps".into(),
                ..Default::default()
            }),
            auto_dedupe: true,
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(
            res.pc_source.contains("public component InvoicePanel implements api.InvoicePanelProps"),
            "{}",
            res.pc_source
        );
        assert!(res.pc_source.contains("import \"../contracts.pc\" as api"), "{}", res.pc_source);
        assert!(res.pc_source.contains("import \"../styles.pc\" as s"), "{}", res.pc_source);
        assert!(res.pc_source.contains("s.borderedCard"), "{}", res.pc_source);
        assert!(res.pc_source.contains("s.rowBar"), "{}", res.pc_source);
        assert!(
            parse_document(&res.pc_source, "invoice-panel.pc").is_ok(),
            "generated .pc failed to parse:\n{}",
            res.pc_source
        );
    }

    #[test]
    fn preserves_art_grade_glass_arbitrary_grid_svg_text_entities_and_variants() {
        let html = r#"
        <section
          data-component="StudioDeck"
          data-variant-mode="synth | drum"
          class="grid grid-cols-[240px_1fr_280px] bg-black text-ink p-4">
          <div class="bg-white/15 backdrop-blur-xl shadow-2xl relative">
            <span class="tracking-[0.18em] text-[10px]">{bpm ?? "124.0"} BPM &amp; Sync</span>
            <button class="py-1 px-2 text-ink mode-synth:bg-[#090a0d] mode-synth:text-[#ff5500] mode-drum:bg-[#2563eb]">SYNTH</button>
            <span class="absolute -bottom-6 left-1/2 -translate-x-1/2 w-[92%] rotate-45">Badge</span>
            <svg viewBox="0 0 100 40">
              <text x="10" y="20">SUNRISE</text>
            </svg>
          </div>
        </section>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("./tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(res.unmapped_classes.is_empty(), "unmapped: {:?}", res.unmapped_classes);
        assert!(res.pc_source.contains("gridTemplateColumns: 240px 1fr 280px"), "{}", res.pc_source);
        assert!(res.pc_source.contains("background: rgba(255, 255, 255, 0.15)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("backdropFilter: blur(24px)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("letterSpacing: 0.18em"), "{}", res.pc_source);
        assert!(res.pc_source.contains("fontSize: 10px"), "{}", res.pc_source);
        assert!(res.pc_source.contains("text \" BPM & Sync\""), "{}", res.pc_source);
        assert!(res.pc_source.contains("transform: translateX(-50%) rotate(45deg)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("width: 92%"), "{}", res.pc_source);
        assert!(res.pc_source.contains("text(x: \"10\", y: \"20\")"), "{}", res.pc_source);
        assert!(
            parse_document(&res.pc_source, "studio-deck.pc").is_ok(),
            "generated .pc failed to parse:\n{}",
            res.pc_source
        );
    }
}

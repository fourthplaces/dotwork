//! Workspace-wide Token & Theme Matrix Index + ResolvedStyleView for Paperclip static analysis.
//!
//! Auto-infers token homes, spacing/radius scales, declared theme variants, and public mixins
//! with zero boilerplate config, while supporting explicit `[paperclip.lint]` overrides.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::lint::color::{parse_color_expr, Rgba};
use crate::lint::config::{matches_any_glob, LintConfig};
use crate::semantic::PcGraph;
use crate::serialize::{format_expr, format_number};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DesignTokenKind {
    Color,
    Spacing,
    Radius,
    FontSize,
    FontFamily,
    FontWeight,
    Shadow,
    ZIndex,
    Motion,
    Opacity,
    Other,
}

impl DesignTokenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Spacing => "spacing",
            Self::Radius => "radius",
            Self::FontSize => "font-size",
            Self::FontFamily => "font-family",
            Self::FontWeight => "font-weight",
            Self::Shadow => "shadow",
            Self::ZIndex => "z-index",
            Self::Motion => "motion",
            Self::Opacity => "opacity",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct IndexedDesignToken {
    pub file: String,
    pub name: String,
    pub is_public: bool,
    pub is_alias: bool,
    pub kind: DesignTokenKind,
    pub priority: u8,
    pub raw_expr: Expr,
    pub canonical_value: String,
    pub rgba: Option<Rgba>,
    pub px_value: Option<f64>,
    pub span: Span,
    /// Resolved overrides per declared theme/density variant (e.g. `"light" -> Rgba`).
    pub variant_rgba: BTreeMap<String, Rgba>,
    pub variant_values: BTreeMap<String, String>,
}

/// Complete workspace token & theme matrix indexed once per `lint_graph` run.
#[derive(Debug, Default)]
pub struct TokenMatrixIndex {
    pub tokens: Vec<IndexedDesignToken>,
    /// Lookup `(file, name) -> index in self.tokens`.
    pub by_key: BTreeMap<(String, String), usize>,
    /// Auto-inferred or configured canonical token home files (e.g. `["tokens.pc"]`).
    pub token_homes: Vec<String>,
    /// Declared theme variant names found in token files (e.g. `["light"]`).
    pub theme_variants: Vec<String>,
    /// Inferred or configured spacing scale in px (sorted, unique).
    pub spacing_scale_px: Vec<f64>,
    /// Inferred radius scale in px (sorted, unique).
    pub radius_scale_px: Vec<f64>,
}

impl TokenMatrixIndex {
    pub fn build(graph: &PcGraph, config: &LintConfig) -> Self {
        let mut idx = Self::default();

        // 1. Discover token homes & declared theme variants.
        let mut inferred_homes: Vec<String> = Vec::new();
        let mut theme_variant_set: BTreeSet<String> = BTreeSet::new();

        for (file, doc) in &graph.documents {
            if matches!(doc.classify_kind(), PcFileKind::TokenFile) && !doc.tokens.is_empty() {
                inferred_homes.push(file.clone());
            }
            for tv in &doc.token_variants {
                for combo in &tv.variant_combos {
                    if combo.len() == 1 {
                        let vname = combo[0].display();
                        if !vname.is_empty() {
                            theme_variant_set.insert(vname);
                        }
                    }
                }
            }
        }
        idx.token_homes = if !config.tokens_only_in.is_empty() {
            config.tokens_only_in.clone()
        } else {
            inferred_homes
        };
        idx.theme_variants = theme_variant_set.into_iter().collect();

        // 2. Index every token (top-level + 1-level namespaces).
        for (file, doc) in &graph.documents {
            for tok in &doc.tokens {
                idx.insert_token(graph, file, &tok.name, tok);
            }
            for ns in &doc.namespaces {
                for tok in &ns.tokens {
                    let qualified = format!("{}.{}", ns.name, tok.name);
                    idx.insert_token(graph, file, &qualified, tok);
                }
            }
        }

        // 3. Populate variant overrides (`token variant light { ... }`).
        for (file, doc) in &graph.documents {
            for tv in &doc.token_variants {
                let variant_key = tv
                    .variant_combos
                    .first()
                    .and_then(|c| if c.len() == 1 { Some(c[0].display()) } else { None });
                let Some(vname) = variant_key else {
                    continue;
                };
                for ov in &tv.overrides {
                    let target_name = ov.target.display();
                    let resolved = graph.resolve_expr(file, &ov.value);
                    let canon = canonical_expr_str(&resolved);
                    let rgba = parse_color_expr(&resolved);
                    if let Some(&ti) = idx.by_key.get(&(file.clone(), target_name.clone())) {
                        if let Some(c) = rgba {
                            idx.tokens[ti].variant_rgba.insert(vname.clone(), c);
                        }
                        idx.tokens[ti].variant_values.insert(vname.clone(), canon);
                    }
                }
            }
        }

        // 4. Infer spacing & radius scales (unless explicitly configured).
        if !config.spacing_scale.is_empty() {
            idx.spacing_scale_px = config.spacing_scale.iter().map(|&v| v as f64).collect();
        } else {
            let mut set: BTreeSet<i64> = BTreeSet::new();
            for t in &idx.tokens {
                if t.kind == DesignTokenKind::Spacing {
                    if let Some(px) = t.px_value {
                        if px > 0.0 {
                            set.insert((px * 10.0).round() as i64);
                        }
                    }
                }
            }
            idx.spacing_scale_px = set.into_iter().map(|v| v as f64 / 10.0).collect();
        }
        {
            let mut set: BTreeSet<i64> = BTreeSet::new();
            for t in &idx.tokens {
                if t.kind == DesignTokenKind::Radius {
                    if let Some(px) = t.px_value {
                        if px >= 0.0 {
                            set.insert((px * 10.0).round() as i64);
                        }
                    }
                }
            }
            idx.radius_scale_px = set.into_iter().map(|v| v as f64 / 10.0).collect();
        }

        idx
    }

    fn insert_token(&mut self, graph: &PcGraph, file: &str, name: &str, tok: &TokenDecl) {
        let is_alias = matches!(tok.value, Expr::Reference(_) | Expr::Var(_))
            || matches!(
                &tok.value,
                Expr::Keyword(k) if graph.resolve_token(file, &RefPath::single(k)).is_some()
            );
        let resolved = graph.resolve_expr(file, &tok.value);
        let rgba = parse_color_expr(&resolved);
        let px_value = extract_px(&resolved);
        let (kind, priority) = classify_design_token(name, tok.type_expr.as_ref(), &resolved, rgba.is_some());
        let canonical_value = if let Some(c) = rgba {
            c.canonical_key()
        } else {
            canonical_expr_str(&resolved)
        };
        let pos = self.tokens.len();
        self.tokens.push(IndexedDesignToken {
            file: file.to_string(),
            name: name.to_string(),
            is_public: tok.is_public,
            is_alias,
            kind,
            priority,
            raw_expr: tok.value.clone(),
            canonical_value,
            rgba,
            px_value,
            span: tok.span,
            variant_rgba: BTreeMap::new(),
            variant_values: BTreeMap::new(),
        });
        self.by_key.insert((file.to_string(), name.to_string()), pos);
    }

    /// Return all tokens visible to `file` (local + imported `public` tokens) as `(ref_expr, &IndexedDesignToken)`.
    pub fn visible_tokens<'a>(
        &'a self,
        graph: &PcGraph,
        file: &str,
    ) -> Vec<(String, &'a IndexedDesignToken)> {
        let mut out = Vec::new();
        let Some(doc) = graph.documents.get(file) else {
            return out;
        };
        for t in &self.tokens {
            if t.file == file {
                out.push((t.name.clone(), t));
            }
        }
        for imp in &doc.imports {
            if let Some((target_file, _)) = graph.resolve_import_doc(file, &imp.namespace) {
                for t in &self.tokens {
                    if t.file == target_file && t.is_public {
                        out.push((format!("{}.{}", imp.namespace, t.name), t));
                    }
                }
            }
        }
        out
    }

    /// Find the import alias (if any) in `file` pointing to a token home file.
    pub fn token_home_import_alias(&self, graph: &PcGraph, file: &str) -> (Option<String>, Option<String>) {
        let Some(doc) = graph.documents.get(file) else {
            return (self.token_homes.first().cloned(), None);
        };
        for imp in &doc.imports {
            if let Some((target_file, _)) = graph.resolve_import_doc(file, &imp.namespace) {
                if self.token_homes.iter().any(|h| h == &target_file)
                    || matches_any_glob(&self.token_homes, &target_file)
                {
                    return (Some(target_file), Some(imp.namespace.clone()));
                }
            }
        }
        (self.token_homes.first().cloned(), None)
    }

    /// Find an exact token match visible to `file` for a given `(DesignTokenKind, canonical_key)`.
    pub fn find_exact_visible(
        &self,
        graph: &PcGraph,
        file: &str,
        kind: DesignTokenKind,
        canonical_key: &str,
    ) -> Option<String> {
        let mut best: Option<(u8, String)> = None;
        for (ref_name, tok) in self.visible_tokens(graph, file) {
            if tok.kind == kind && tok.canonical_value == canonical_key {
                let replace = match &best {
                    None => true,
                    Some((prio, existing)) => {
                        tok.priority < *prio || (tok.priority == *prio && ref_name < *existing)
                    }
                };
                if replace {
                    best = Some((tok.priority, ref_name));
                }
            }
        }
        best.map(|(_, r)| r)
    }

    /// Find nearest visible color tokens sorted by CIE Lab ΔE (up to `limit`).
    pub fn find_nearest_colors(
        &self,
        graph: &PcGraph,
        file: &str,
        target: Rgba,
        max_delta_e: f64,
        limit: usize,
    ) -> Vec<(String, String, f64)> {
        let mut cands: Vec<(String, String, f64)> = Vec::new();
        for (ref_name, tok) in self.visible_tokens(graph, file) {
            if tok.kind != DesignTokenKind::Color {
                continue;
            }
            if let Some(rgba) = tok.rgba {
                let de = target.delta_e(rgba);
                if de <= max_delta_e {
                    cands.push((ref_name, tok.canonical_value.clone(), de));
                }
            }
        }
        cands.sort_by(|a, b| {
            a.2.partial_cmp(&b.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        cands.truncate(limit);
        cands
    }

    /// Find nearest visible numeric px tokens (e.g. spacing or radius) up to `limit`.
    pub fn find_nearest_px(
        &self,
        graph: &PcGraph,
        file: &str,
        kind: DesignTokenKind,
        target_px: f64,
        limit: usize,
    ) -> Vec<(String, f64, f64)> {
        let mut cands: Vec<(String, f64, f64, u8)> = Vec::new();
        for (ref_name, tok) in self.visible_tokens(graph, file) {
            if tok.kind != kind {
                continue;
            }
            if let Some(px) = tok.px_value {
                let diff = (px - target_px).abs();
                cands.push((ref_name, px, diff, tok.priority));
            }
        }
        cands.sort_by(|a, b| {
            a.2.partial_cmp(&b.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.0.cmp(&b.0))
        });
        cands.truncate(limit);
        cands.into_iter().map(|(r, px, d, _)| (r, px, d)).collect()
    }

    /// Resolve a color expression in `file` for a given optional theme variant (`None` = base).
    pub fn resolve_color_in_variant(
        &self,
        graph: &PcGraph,
        file: &str,
        expr: &Expr,
        variant: Option<&str>,
    ) -> Option<Rgba> {
        match expr {
            Expr::Reference(path) | Expr::Var(path) => {
                if let Some(v) = variant {
                    let mut active = BTreeSet::new();
                    active.insert(v.to_string());
                    if v.contains('.') {
                        active.insert(v.replace('.', "--"));
                    }
                    if let Some((_, val)) = graph.resolve_token_value_for_variants(file, path, &active)
                    {
                        if let Some(rgba) = parse_color_expr(&val) {
                            return Some(rgba);
                        }
                    }
                }
                if let Some((owner_file, tok)) = graph.resolve_token(file, path) {
                    if let Some(&ti) = self.by_key.get(&(owner_file, tok.name.clone())) {
                        let entry = &self.tokens[ti];
                        if let Some(v) = variant {
                            if let Some(&v_rgba) = entry.variant_rgba.get(v) {
                                return Some(v_rgba);
                            }
                        }
                        return entry.rgba;
                    }
                }
                let resolved = graph.resolve_expr(file, expr);
                parse_color_expr(&resolved)
            }
            _ => {
                let resolved = graph.resolve_expr(file, expr);
                parse_color_expr(&resolved)
            }
        }
    }
}

pub fn extract_px(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Measurement { value, unit } if unit.eq_ignore_ascii_case("px") => Some(*value),
        Expr::Measurement { value, unit } if unit.eq_ignore_ascii_case("rem") => Some(*value * 16.0),
        _ => None,
    }
}

pub fn canonical_expr_str(expr: &Expr) -> String {
    match expr {
        Expr::HexColor(h) => h.to_ascii_lowercase(),
        Expr::Measurement { value, unit } => {
            format!("{}{}", format_number(*value), unit.to_ascii_lowercase())
        }
        Expr::Number(n) => format_number(*n),
        _ => format_expr(expr),
    }
}

pub fn classify_design_token(
    name: &str,
    type_expr: Option<&TypeExpr>,
    resolved: &Expr,
    is_color: bool,
) -> (DesignTokenKind, u8) {
    let lower = name.to_ascii_lowercase();
    if is_color {
        return (DesignTokenKind::Color, 0);
    }
    if let Some(TypeExpr::Primitive {
        primitive: PrimitiveType::Color,
    }) = type_expr
    {
        return (DesignTokenKind::Color, 0);
    }
    if lower.starts_with("space0") {
        return (DesignTokenKind::Spacing, 0);
    }
    if lower.starts_with("space")
        || lower.starts_with("gap")
        || lower.starts_with("pad")
        || lower.starts_with("inset")
        || lower.ends_with("spacing")
    {
        return (DesignTokenKind::Spacing, 1);
    }
    if lower.starts_with("radius") || lower.ends_with("radius") {
        return (DesignTokenKind::Radius, 0);
    }
    if lower.starts_with("text")
        || lower.starts_with("fontsize")
        || lower.starts_with("font_size")
        || lower.ends_with("fontsize")
    {
        if extract_px(resolved).is_some() {
            return (DesignTokenKind::FontSize, 0);
        }
    }
    if lower.starts_with("font") && (lower.contains("weight") || matches!(resolved, Expr::Number(_))) {
        return (DesignTokenKind::FontWeight, 0);
    }
    if lower.starts_with("font") {
        return (DesignTokenKind::FontFamily, 0);
    }
    if lower.starts_with("shadow") || lower.starts_with("elevation") {
        return (DesignTokenKind::Shadow, 0);
    }
    if lower == "z"
        || lower.starts_with("zindex")
        || lower.starts_with("z_")
        || (lower.starts_with('z')
            && name.chars().nth(1).is_some_and(|c| c.is_ascii_uppercase()))
    {
        return (DesignTokenKind::ZIndex, 0);
    }
    if lower.starts_with("dur") || lower.starts_with("ease") || lower.starts_with("motion") {
        return (DesignTokenKind::Motion, 0);
    }
    if lower.starts_with("opacity") || lower.starts_with("alpha") {
        return (DesignTokenKind::Opacity, 0);
    }
    (DesignTokenKind::Other, 2)
}

/// Normalize camelCase or kebab-case CSS/Paperclip property names into canonical kebab-case
/// for semantic comparison (e.g. `alignItems` -> `align-items`, `borderRadius` -> `border-radius`).
pub fn canonical_prop_key(prop: &str) -> String {
    if prop.starts_with("--") {
        return prop.to_string();
    }
    match prop {
        "radius" => return "border-radius".to_string(),
        "shadow" => return "box-shadow".to_string(),
        _ => {}
    }
    let mut out = String::with_capacity(prop.len() + 4);
    for ch in prop.chars() {
        if ch.is_ascii_uppercase() {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Merged declaration map for an element's base style (including all `style extends ...` mixins).
#[derive(Debug, Clone, Default)]
pub struct ResolvedStyleView {
    /// Canonical kebab-case prop -> `(origin_file, raw_prop_name, value_expr, span, from_mixin)`.
    pub decls: BTreeMap<String, (String, String, Expr, Span, bool)>,
}

impl ResolvedStyleView {
    /// Collect all base declarations on `el` (merging `style extends` mixins first, then local decls).
    pub fn from_element_base(graph: &PcGraph, file: &str, el: &ElementNode) -> Self {
        let mut view = Self::default();
        for st in &el.styles {
            if st.is_base() {
                view.apply_style_block(graph, file, st, false, 0);
            }
        }
        view
    }

    pub fn from_style_block(graph: &PcGraph, file: &str, style: &StyleBlock) -> Self {
        let mut view = Self::default();
        view.apply_style_block(graph, file, style, false, 0);
        view
    }

    fn apply_style_block(
        &mut self,
        graph: &PcGraph,
        file: &str,
        style: &StyleBlock,
        from_mixin: bool,
        depth: usize,
    ) {
        if depth > 12 {
            return;
        }
        for ext in &style.extends {
            if let Some((owner_file, mixin)) = graph.resolve_style_mixin(file, ext) {
                self.apply_style_block(graph, &owner_file, mixin, true, depth + 1);
            }
        }
        for d in &style.declarations {
            let key = canonical_prop_key(&d.name);
            self.decls.insert(
                key,
                (file.to_string(), d.name.clone(), d.value.clone(), d.span, from_mixin),
            );
        }
    }

    pub fn get(&self, canonical_kebab: &str) -> Option<&(String, String, Expr, Span, bool)> {
        self.decls.get(canonical_kebab)
    }

    pub fn keyword_value(&self, graph: &PcGraph, canonical_kebab: &str) -> Option<String> {
        let (owner, _, expr, _, _) = self.decls.get(canonical_kebab)?;
        let resolved = graph.resolve_expr(owner, expr);
        resolved.as_str_like().map(|s| s.trim().to_ascii_lowercase())
    }

    pub fn is_flex_or_grid(&self, graph: &PcGraph) -> bool {
        matches!(
            self.keyword_value(graph, "display").as_deref(),
            Some("flex" | "inline-flex" | "grid" | "inline-grid")
        )
    }

    pub fn is_grid(&self, graph: &PcGraph) -> bool {
        matches!(
            self.keyword_value(graph, "display").as_deref(),
            Some("grid" | "inline-grid")
        )
    }

    pub fn is_flex_row(&self, graph: &PcGraph) -> bool {
        if !matches!(
            self.keyword_value(graph, "display").as_deref(),
            Some("flex" | "inline-flex")
        ) {
            return false;
        }
        !matches!(
            self.keyword_value(graph, "flex-direction").as_deref(),
            Some("column" | "column-reverse")
        )
    }

    pub fn is_positioned(&self, graph: &PcGraph) -> bool {
        matches!(
            self.keyword_value(graph, "position").as_deref(),
            Some("relative" | "absolute" | "fixed" | "sticky")
        )
    }
}

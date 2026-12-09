//! Shared cross-platform typography extraction for SwiftUI and Jetpack Compose.
//!
//! Flattens base `style` blocks (including `style extends <mixin>` chains with cycle protection),
//! supporting both flat CSS properties (`font-family`/`fontFamily`, `font-size`/`fontSize`,
//! `font-weight`/`fontWeight`, `line-height`/`lineHeight`, `letter-spacing`/`letterSpacing`,
//! `color`, `text-align`/`textAlign`, `font-style`/`fontStyle`, `text-decoration`/`textDecoration`,
//! `text-transform`/`textTransform`, `line-clamp`/`lineClamp`/`-webkit-line-clamp`) and
//! Paperclip's structured `font: { family, size, weight, lineHeight, letterSpacing }` shorthand.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::ast::{Expr, StyleBlock};
use paperclip::semantic::PcGraph;

#[derive(Debug, Clone)]
pub(crate) struct ResolvedDecl<'a> {
    pub file: String,
    pub expr: &'a Expr,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ResolvedTypography<'a> {
    /// Semantic Dynamic Type text style (`largeTitle`, `title`, `title2`, `title3`, `headline`,
    /// `subheadline`, `body`, `callout`, `footnote`, `caption`, `caption2`).
    pub text_style: Option<String>,
    /// Optional SwiftUI font design (`default`, `serif`, `monospaced`, `rounded`).
    pub font_design: Option<String>,
    /// True when `fontVariantNumeric: tabular-nums` (emits `.monospacedDigit()` on SwiftUI).
    pub tabular_nums: bool,
    pub font_family: Option<String>,
    pub font_size_pt: Option<f64>,
    pub font_weight: Option<u16>,
    /// Line height as `(value, is_multiplier)`: unitless `< 6.0` is treated as multiplier, else px/pt.
    pub line_height: Option<(f64, bool)>,
    /// Letter spacing as `(value, is_em)`: `em` values defer resolution until final inherited `font_size_pt`.
    pub letter_spacing: Option<(f64, bool)>,
    pub color: Option<ResolvedDecl<'a>>,
    pub text_align: Option<String>,
    /// Explicit italic state: `Some(true)` = italic, `Some(false)` = explicit normal reset, `None` = inherit.
    pub italic: Option<bool>,
    /// Explicit text decoration: `"underline"`, `"line-through"`, or `"none"` (reset inherited decoration).
    pub text_decoration: Option<String>,
    pub text_transform: Option<String>,
    pub line_clamp: Option<u32>,
}

impl<'a> ResolvedTypography<'a> {
    pub fn is_empty(&self) -> bool {
        self.text_style.is_none()
            && self.font_design.is_none()
            && !self.tabular_nums
            && self.font_family.is_none()
            && self.font_size_pt.is_none()
            && self.font_weight.is_none()
            && self.line_height.is_none()
            && self.letter_spacing.is_none()
            && self.color.is_none()
            && self.text_align.is_none()
            && self.italic.is_none()
            && self.text_decoration.is_none()
            && self.text_transform.is_none()
            && self.line_clamp.is_none()
    }

    /// Overlay `child` on top of `self` (child properties override parent properties).
    /// Note: `line_clamp` is NOT inherited (matching CSS `line-clamp` / `-webkit-line-clamp`).
    pub fn merged_with(&self, child: &Self) -> Self {
        Self {
            text_style: child.text_style.clone().or_else(|| self.text_style.clone()),
            font_design: child.font_design.clone().or_else(|| self.font_design.clone()),
            tabular_nums: child.tabular_nums || self.tabular_nums,
            font_family: child.font_family.clone().or_else(|| self.font_family.clone()),
            font_size_pt: child.font_size_pt.or(self.font_size_pt),
            font_weight: child.font_weight.or(self.font_weight),
            line_height: child.line_height.or(self.line_height),
            letter_spacing: child.letter_spacing.or(self.letter_spacing),
            color: child.color.clone().or_else(|| self.color.clone()),
            text_align: child.text_align.clone().or_else(|| self.text_align.clone()),
            italic: child.italic.or(self.italic),
            text_decoration: child
                .text_decoration
                .clone()
                .or_else(|| self.text_decoration.clone()),
            text_transform: child
                .text_transform
                .clone()
                .or_else(|| self.text_transform.clone()),
            line_clamp: child.line_clamp,
        }
    }

    /// Compute resolved letter spacing in pt/sp (resolving `em` against inherited `font_size_pt`).
    pub fn resolved_letter_spacing_pt(&self) -> Option<f64> {
        let (val, is_em) = self.letter_spacing?;
        if is_em {
            let base = self.font_size_pt.unwrap_or(14.0);
            Some((val * base * 100.0).round() / 100.0)
        } else {
            Some(val)
        }
    }

    /// Compute resolved line height in pt/sp (converting unitless multipliers against `font_size_pt`).
    pub fn resolved_line_height_pt(&self) -> Option<f64> {
        let (val, is_mult) = self.line_height?;
        if val <= 0.0 {
            return None;
        }
        if is_mult {
            let base = self.font_size_pt.unwrap_or(14.0);
            Some((val * base * 100.0).round() / 100.0)
        } else {
            Some(val)
        }
    }
}

pub(crate) fn extract_typography<'a>(
    graph: &'a PcGraph,
    file: &str,
    styles: &'a [StyleBlock],
) -> ResolvedTypography<'a> {
    let mut flat: BTreeMap<String, ResolvedDecl<'a>> = BTreeMap::new();

    for sb in styles {
        if !sb.variant_combos.is_empty() || sb.pseudo.is_some() {
            continue;
        }
        // Fresh per-block visited set so a mixin extended in a later style block still re-overrides
        // intervening declarations while preventing cyclic `extends` chains.
        let mut visited = BTreeSet::new();
        collect_block_decls(graph, file, sb, &mut flat, &mut visited);
    }

    let mut out = ResolvedTypography::default();

    // First unpack structured `font: { family, size, weight, lineHeight, letterSpacing }` map if present.
    if let Some(font_decl) = flat.get("font") {
        let resolved = graph.resolve_expr(&font_decl.file, font_decl.expr);
        if let Expr::Map(entries) = resolved {
            for (k, v) in &entries {
                let norm = normalize_key(k);
                match norm.as_str() {
                    "family" => {
                        if let Some(fam) = extract_primary_font_family(v) {
                            out.font_family = Some(fam);
                        }
                    }
                    "size" => {
                        if let Some(sz) = parse_font_size_pt(v) {
                            out.font_size_pt = Some(sz);
                        }
                    }
                    "weight" => {
                        if let Some(w) = parse_font_weight(v) {
                            out.font_weight = Some(w);
                        }
                    }
                    "line-height" => {
                        if let Some(lh) = parse_line_height(v) {
                            out.line_height = Some(lh);
                        }
                    }
                    "letter-spacing" => {
                        if let Some(ls) = parse_letter_spacing(v) {
                            out.letter_spacing = Some(ls);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // Explicit Dynamic Type `textStyle` / `fontDesign` / `fontVariantNumeric`
    if let Some(d) = flat.get("text-style") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            out.text_style = Some(s.trim().to_string());
        }
    }
    if let Some(d) = flat.get("font-design") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            out.font_design = Some(s.trim().to_ascii_lowercase());
        }
    }
    if let Some(d) = flat.get("font-variant-numeric") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            if s.to_ascii_lowercase().contains("tabular") {
                out.tabular_nums = true;
            }
        }
    }

    // Explicit flat properties override structured `font` shorthand.
    if let Some(d) = flat.get("font-family") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(fam) = extract_primary_font_family(&r) {
            out.font_family = Some(fam);
        }
    }
    if let Some(d) = flat.get("font-size") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(sz) = parse_font_size_pt(&r) {
            out.font_size_pt = Some(sz);
        }
    }
    if let Some(d) = flat.get("font-weight") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(w) = parse_font_weight(&r) {
            out.font_weight = Some(w);
        }
    }
    if let Some(d) = flat.get("line-height") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(lh) = parse_line_height(&r) {
            out.line_height = Some(lh);
        }
    }
    if let Some(d) = flat.get("letter-spacing") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(ls) = parse_letter_spacing(&r) {
            out.letter_spacing = Some(ls);
        }
    }
    if let Some(d) = flat.get("color") {
        out.color = Some(d.clone());
    }
    if let Some(d) = flat.get("text-align") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            let lower = s.trim().to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "left" | "start" | "center" | "right" | "end" | "justify"
            ) {
                out.text_align = Some(lower);
            }
        }
    }
    if let Some(d) = flat.get("font-style") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            let lower = s.trim().to_ascii_lowercase();
            if lower == "italic" || lower == "oblique" {
                out.italic = Some(true);
            } else if lower == "normal" {
                out.italic = Some(false);
            }
        }
    }
    if let Some(d) = flat.get("text-decoration") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            let lower = s.trim().to_ascii_lowercase();
            if lower.contains("underline") {
                out.text_decoration = Some("underline".to_string());
            } else if lower.contains("line-through") {
                out.text_decoration = Some("line-through".to_string());
            } else if lower == "none" {
                out.text_decoration = Some("none".to_string());
            }
        }
    }
    if let Some(d) = flat.get("text-transform") {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(s) = r.as_str_like() {
            let lower = s.trim().to_ascii_lowercase();
            if matches!(lower.as_str(), "uppercase" | "lowercase" | "capitalize") {
                out.text_transform = Some(lower);
            }
        }
    }
    if let Some(d) = flat
        .get("line-clamp")
        .or_else(|| flat.get("-webkit-line-clamp"))
    {
        let r = graph.resolve_expr(&d.file, d.expr);
        if let Some(n) = r.as_f64() {
            if n >= 1.0 {
                out.line_clamp = Some(n.round() as u32);
            }
        }
    }

    out
}

fn collect_block_decls<'a>(
    graph: &'a PcGraph,
    file: &str,
    sb: &'a StyleBlock,
    out: &mut BTreeMap<String, ResolvedDecl<'a>>,
    visited: &mut BTreeSet<(String, String)>,
) {
    for ext in &sb.extends {
        if let Some((target_file, mixin_block)) = graph.resolve_style_mixin(file, ext) {
            let key = (target_file.clone(), mixin_block.id.clone());
            if visited.insert(key) {
                collect_block_decls(graph, &target_file, mixin_block, out, visited);
            }
        }
    }
    for decl in &sb.declarations {
        out.insert(
            normalize_key(&decl.name),
            ResolvedDecl {
                file: file.to_string(),
                expr: &decl.value,
            },
        );
    }
}

fn normalize_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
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

fn extract_primary_font_family(expr: &Expr) -> Option<String> {
    let raw = match expr {
        Expr::Str(s) | Expr::Keyword(s) | Expr::Raw(s) => s.clone(),
        Expr::Comma(items) => {
            // First-class comma-separated font stack (`"Geist", -apple-system, sans-serif`).
            for item in items {
                if let Some(fam) = extract_primary_font_family(item) {
                    return Some(fam);
                }
            }
            return None;
        }
        Expr::Spaced(items) => items
            .iter()
            .filter_map(|e| e.as_str_like())
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    let first = raw
        .split(',')
        .next()?
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

fn parse_font_size_pt(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Measurement { value, unit } => match unit.to_ascii_lowercase().as_str() {
            "rem" | "em" => Some((*value * 16.0 * 100.0).round() / 100.0),
            _ => Some(*value),
        },
        Expr::Number(n) if *n > 0.0 => Some(*n),
        _ => None,
    }
}

fn parse_font_weight(expr: &Expr) -> Option<u16> {
    match expr {
        Expr::Number(n) => {
            let w = n.round() as i32;
            if (100..=900).contains(&w) {
                Some(w as u16)
            } else {
                None
            }
        }
        Expr::Str(s) | Expr::Keyword(s) => match s.trim().to_ascii_lowercase().as_str() {
            "thin" | "ultralight" | "100" => Some(100),
            "extralight" | "200" => Some(200),
            "light" | "300" => Some(300),
            "normal" | "regular" | "400" => Some(400),
            "medium" | "500" => Some(500),
            "semibold" | "demibold" | "600" => Some(600),
            "bold" | "700" => Some(700),
            "extrabold" | "heavy" | "800" => Some(800),
            "black" | "900" => Some(900),
            _ => None,
        },
        _ => None,
    }
}

fn parse_line_height(expr: &Expr) -> Option<(f64, bool)> {
    match expr {
        Expr::Measurement { value, unit } => match unit.to_ascii_lowercase().as_str() {
            "rem" | "em" => Some((*value, true)),
            "%" => Some((*value / 100.0, true)),
            _ => Some((*value, false)),
        },
        Expr::Number(n) if *n > 0.0 => Some((*n, *n < 6.0)),
        _ => None,
    }
}

fn parse_letter_spacing(expr: &Expr) -> Option<(f64, bool)> {
    match expr {
        Expr::Measurement { value, unit } => match unit.to_ascii_lowercase().as_str() {
            "em" => Some((*value, true)),
            "rem" => Some(((*value * 16.0 * 100.0).round() / 100.0, false)),
            _ => Some((*value, false)),
        },
        Expr::Number(n) => Some((*n, false)),
        _ => None,
    }
}

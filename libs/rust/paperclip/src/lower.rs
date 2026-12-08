//! Target-agnostic Portable Core lowering helpers shared across all codegen backends
//! (`paperclip-html`, `paperclip-native` SwiftUI & Jetpack Compose, and future renderers).
//!
//! Centralizes AST extraction for documents, design tokens, named types, discriminated union
//! arm membership + shared fields, literal-union enums, base style layers, slots, and numeric/color
//! parsing so target emitters stay thin, independent, and never import from each other.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{
    ChildNode, ComponentDecl, Document, ElementNode, Expr, TokenDecl, TypeDecl, TypeExpr,
    TypeLiteral,
};
use crate::semantic::PcGraph;
use crate::typecheck::{extract_discriminated_union, is_literal_union, DiscriminatedUnionInfo};

/// Membership metadata for a named record type that acts as an arm of a discriminated union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredUnionArm {
    /// Raw Paperclip name of the parent discriminated union type (e.g. `"Layout"`).
    pub union_name: String,
    /// Discriminator field name (e.g. `"display"`).
    pub discriminator: String,
    /// String literal discriminator tag value for this arm (e.g. `"flex"`, `"grid"`).
    pub tag: String,
    /// Non-discriminator field names shared across every arm of the union.
    pub shared_fields: BTreeSet<String>,
}

/// Slot declaration discovered inside a component's render tree.
#[derive(Debug, Clone)]
pub struct LoweredSlot<'a> {
    pub name: &'a str,
    pub fallback: &'a [ChildNode],
}

/// Collect top-level and namespaced `type` declarations in source order.
pub fn collect_doc_types(doc: &Document) -> Vec<(Option<&str>, &TypeDecl)> {
    let mut out: Vec<(Option<&str>, &TypeDecl)> = doc.types.iter().map(|t| (None, t)).collect();
    for ns in &doc.namespaces {
        for t in &ns.types {
            out.push((Some(ns.name.as_str()), t));
        }
    }
    out
}

/// Collect top-level and namespaced `token` declarations in source order.
pub fn collect_doc_tokens(doc: &Document) -> Vec<(Option<&str>, &TokenDecl)> {
    let mut out: Vec<(Option<&str>, &TokenDecl)> = doc.tokens.iter().map(|t| (None, t)).collect();
    for ns in &doc.namespaces {
        for t in &ns.tokens {
            out.push((Some(ns.name.as_str()), t));
        }
    }
    out
}

/// One variant-guarded style override for a single property on an element.
#[derive(Debug, Clone)]
pub struct LoweredStyleOverride<'a> {
    /// DNF variant combos (`OR` of `AND` groups) under which this value applies.
    pub variant_combos: &'a [Vec<String>],
    /// Raw Paperclip expression for the style property.
    pub value: &'a Expr,
}

/// Collect the base (unconditional, non-pseudo) expression and ordered variant-guarded
/// overrides for the first matching property name in `aliases` (e.g. `&["borderRadius", "border-radius"]`).
pub fn collect_style_property_layers<'a>(
    el: &'a ElementNode,
    aliases: &[&str],
) -> (Option<&'a Expr>, Vec<LoweredStyleOverride<'a>>) {
    let mut base: Option<&'a Expr> = None;
    let mut overrides: Vec<LoweredStyleOverride<'a>> = Vec::new();
    for sb in &el.styles {
        if sb.pseudo.is_some() {
            continue;
        }
        let matched = sb
            .declarations
            .iter()
            .rev()
            .find(|d| aliases.iter().any(|a| d.name == *a));
        let Some(decl) = matched else {
            continue;
        };
        if sb.variant_combos.is_empty() {
            base = Some(&decl.value);
        } else {
            overrides.push(LoweredStyleOverride {
                variant_combos: sb.variant_combos.as_slice(),
                value: &decl.value,
            });
        }
    }
    (base, overrides)
}

/// Returns `true` if `expr` reads a member path off an optional component prop (e.g. `border.width`
/// when `prop border?: Border`), which native backends lower inside explicit optional narrowing blocks.
pub fn expr_references_optional_prop(comp: &ComponentDecl, expr: &Expr) -> bool {
    let root_name = match expr {
        Expr::Reference(r) => r.segments.first().map(String::as_str),
        Expr::Keyword(k) => Some(k.as_str()),
        _ => None,
    };
    let Some(root) = root_name else {
        return false;
    };
    comp.all_props().into_iter().any(|(_, p)| {
        p.name == root
            && (p.optional || matches!(p.type_expr.as_ref(), Some(TypeExpr::Optional { .. })))
    })
}

/// Collect base (unconditional, non-pseudo) style declarations on an element node.
pub fn collect_base_style_decls(el: &ElementNode) -> BTreeMap<String, Expr> {
    let mut map = BTreeMap::new();
    for sb in &el.styles {
        if sb.variant_combos.is_empty() && sb.pseudo.is_none() {
            for d in &sb.declarations {
                map.insert(d.name.clone(), d.value.clone());
            }
        }
    }
    map
}

/// Recursively collect every `slot` node declared inside a component's render tree.
pub fn collect_element_slots(el: &ElementNode) -> Vec<LoweredSlot<'_>> {
    let mut out = Vec::new();
    for c in &el.children {
        match c {
            ChildNode::Slot { name, children, .. } => {
                out.push(LoweredSlot {
                    name: name.as_str(),
                    fallback: children.as_slice(),
                });
            }
            ChildNode::Element(sub) => out.extend(collect_element_slots(sub)),
            _ => {}
        }
    }
    out
}

/// Compute non-discriminator field names shared across every branch of a discriminated union.
pub fn shared_discriminated_union_fields(du: &DiscriminatedUnionInfo) -> BTreeSet<String> {
    let mut shared = BTreeSet::new();
    let Some((_, _, first)) = du.branches.first() else {
        return shared;
    };
    for f in first {
        if f.name == du.discriminator {
            continue;
        }
        let in_all = du.branches.iter().all(|(_, _, fields)| {
            fields
                .iter()
                .any(|c| c.name == f.name && c.optional == f.optional && c.ty == f.ty)
        });
        if in_all {
            shared.insert(f.name.clone());
        }
    }
    shared
}

/// Index every named record arm of every discriminated union across a loaded [`PcGraph`].
///
/// Maps `(arm_file, arm_type_name)` → [`LoweredUnionArm`] so any backend (Swift `enum`,
/// Kotlin `sealed interface`, Dart `sealed class`, Rust `enum`, TypeScript union) can emit
/// shared-field accessors and skip redundant stored discriminator tags without re-scanning ASTs.
pub fn index_discriminated_union_arms(graph: &PcGraph) -> BTreeMap<(String, String), LoweredUnionArm> {
    let mut map = BTreeMap::new();
    for (file, doc) in &graph.documents {
        for (_, td) in collect_doc_types(doc) {
            if let TypeExpr::Union { variants } = &td.ty {
                if let Some(du) = extract_discriminated_union(graph, file, variants) {
                    let shared_fields = shared_discriminated_union_fields(&du);
                    for (idx, arm) in variants.iter().enumerate() {
                        if let TypeExpr::Named { path } = arm {
                            if let Some((arm_file, arm_td)) = graph.resolve_type(file, path) {
                                if let Some((tag, _, _)) = du.branches.get(idx) {
                                    map.insert(
                                        (arm_file, arm_td.name.clone()),
                                        LoweredUnionArm {
                                            union_name: td.name.clone(),
                                            discriminator: du.discriminator.clone(),
                                            tag: tag.clone(),
                                            shared_fields: shared_fields.clone(),
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

/// Extract ordered string-literal variants if `ty` (or `T?`) is a pure string-literal union.
pub fn literal_union_strings(ty: &TypeExpr) -> Option<Vec<String>> {
    match ty {
        TypeExpr::Optional { inner } => literal_union_strings(inner),
        TypeExpr::Union { variants } if is_literal_union(variants) => {
            let opts: Vec<String> = variants
                .iter()
                .filter_map(|v| match v {
                    TypeExpr::Literal {
                        value: TypeLiteral::Str(s),
                    } => Some(s.clone()),
                    _ => None,
                })
                .collect();
            if opts.is_empty() {
                None
            } else {
                Some(opts)
            }
        }
        _ => None,
    }
}

/// Parse `#rgb`, `#rrggbb`, or `#rrggbbaa` into normalized `[0.0, 1.0]` RGBA channels.
pub fn parse_hex_rgba(hex: &str) -> (f64, f64, f64, f64) {
    let h = hex.trim().trim_start_matches('#');
    if !h.is_ascii() {
        return (0.0, 0.0, 0.0, 1.0);
    }
    let parse_byte = |s: &str| f64::from(u8::from_str_radix(s, 16).unwrap_or(0)) / 255.0;
    match h.len() {
        3 => {
            let expand = |i: usize| {
                let c = &h[i..i + 1];
                parse_byte(&format!("{c}{c}"))
            };
            (expand(0), expand(1), expand(2), 1.0)
        }
        6 => (
            parse_byte(&h[0..2]),
            parse_byte(&h[2..4]),
            parse_byte(&h[4..6]),
            1.0,
        ),
        8 => (
            parse_byte(&h[0..2]),
            parse_byte(&h[2..4]),
            parse_byte(&h[4..6]),
            parse_byte(&h[6..8]),
        ),
        _ => (0.0, 0.0, 0.0, 1.0),
    }
}

/// Format a floating-point number without trailing `.0` when it is an exact integer.
pub fn format_clean_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e12 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Convert any identifier or filename stem into `PascalCase`.
pub fn to_pascal_case(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect()
}

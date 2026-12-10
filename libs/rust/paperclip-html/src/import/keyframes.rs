//! CSS `@keyframes` + `animation:` + Tailwind `animate-*` -> portable Paperclip `blend time`.
//!
//! Zero `.pc` DSL changes: emits canonical Paperclip `variant` stops and `blend time` blocks
//! that compile to zero-JS CSS `@keyframes` on Web and SwiftUI `KeyframeAnimator` on iOS!

use std::collections::{BTreeMap, BTreeSet};

use super::html_css::{parse_css_declarations, strip_css_comments};
use super::{IrChild, IrNode, LowerCtx, VariantDecl, to_camel_case, to_pascal_case};
use super::tailwind::snap_css_value;

#[derive(Debug, Clone)]
pub(super) struct CssKeyframesRule {
    pub name: String,
    /// Ordered `(percent, raw_decls)` stops (e.g. `(0, [...])`, `(50, [...])`, `(100, [...])`).
    pub stops: Vec<(u8, Vec<(String, String)>)>,
}

#[derive(Debug, Clone)]
pub(super) struct BlendTimeBlock {
    pub name: String,
    pub duration: String,
    pub loop_mode: String, // "infinite" | "pingpong" | "once"
    pub easing: String,    // "linear" | "ease" | "easeIn" | "easeOut" | "easeInOut"
    /// `(percent, target_variant_or_star)`
    pub stops: Vec<(u8, String)>,
}

/// Extract all `@keyframes <name> { ... }` blocks from `<style>` CSS.
pub(super) fn parse_css_keyframes(css: &str) -> BTreeMap<String, CssKeyframesRule> {
    let cleaned = strip_css_comments(css);
    let bytes = cleaned.as_bytes();
    let mut out = BTreeMap::new();
    let mut i = 0;

    while i < bytes.len() {
        let rest = &cleaned[i..];
        let Some(pos) = rest.find("@keyframes") else {
            break;
        };
        let mut cursor = i + pos + "@keyframes".len();
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let name_start = cursor;
        while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() && bytes[cursor] != b'{' {
            cursor += 1;
        }
        let name = cleaned[name_start..cursor].trim().to_string();
        while cursor < bytes.len() && bytes[cursor] != b'{' {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let body_start = cursor + 1;
        let mut depth = 1usize;
        cursor += 1;
        while cursor < bytes.len() && depth > 0 {
            if bytes[cursor] == b'{' {
                depth += 1;
            } else if bytes[cursor] == b'}' {
                depth -= 1;
            }
            cursor += 1;
        }
        let body_end = cursor.saturating_sub(1);
        if !name.is_empty() && body_end >= body_start {
            let stops = parse_keyframe_stops(&cleaned[body_start..body_end]);
            if !stops.is_empty() {
                out.insert(name.clone(), CssKeyframesRule { name, stops });
            }
        }
        i = cursor;
    }

    // Seed canonical Tailwind built-in keyframes (`spin`, `pulse`, `bounce`, `ping`) if not overridden.
    out.entry("spin".into()).or_insert_with(|| CssKeyframesRule {
        name: "spin".into(),
        stops: vec![
            (0, vec![("transform".into(), "rotate(0deg)".into())]),
            (50, vec![("transform".into(), "rotate(180deg)".into())]),
            (100, vec![("transform".into(), "rotate(360deg)".into())]),
        ],
    });
    out.entry("pulse".into()).or_insert_with(|| CssKeyframesRule {
        name: "pulse".into(),
        stops: vec![
            (0, vec![("opacity".into(), "1".into())]),
            (50, vec![("opacity".into(), "0.45".into())]),
            (100, vec![("opacity".into(), "1".into())]),
        ],
    });
    out.entry("bounce".into()).or_insert_with(|| CssKeyframesRule {
        name: "bounce".into(),
        stops: vec![
            (0, vec![("transform".into(), "translateY(0px)".into())]),
            (50, vec![("transform".into(), "translateY(-8px)".into())]),
            (100, vec![("transform".into(), "translateY(0px)".into())]),
        ],
    });
    out.entry("ping".into()).or_insert_with(|| CssKeyframesRule {
        name: "ping".into(),
        stops: vec![
            (0, vec![("transform".into(), "scale(1)".into()), ("opacity".into(), "1".into())]),
            (100, vec![("transform".into(), "scale(1.8)".into()), ("opacity".into(), "0".into())]),
        ],
    });

    out
}

fn parse_keyframe_stops(body: &str) -> Vec<(u8, Vec<(String, String)>)> {
    let mut stops_map: BTreeMap<u8, Vec<(String, String)>> = BTreeMap::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let sel_start = i;
        while i < bytes.len() && bytes[i] != b'{' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let sel_str = body[sel_start..i].trim();
        let block_start = i + 1;
        let mut depth = 1usize;
        i += 1;
        while i < bytes.len() && depth > 0 {
            if bytes[i] == b'{' {
                depth += 1;
            } else if bytes[i] == b'}' {
                depth -= 1;
            }
            i += 1;
        }
        let block_end = i.saturating_sub(1);
        let decls = parse_css_declarations(&body[block_start..block_end]);
        if decls.is_empty() {
            continue;
        }
        for part in sel_str.split(',') {
            let p = part.trim().to_ascii_lowercase();
            let pct = if p == "from" {
                Some(0u8)
            } else if p == "to" {
                Some(100u8)
            } else {
                p.strip_suffix('%')
                    .and_then(|n| n.trim().parse::<f64>().ok())
                    .map(|n| n.round().clamp(0.0, 100.0) as u8)
            };
            if let Some(pct) = pct {
                stops_map.entry(pct).or_default().extend(decls.clone());
            }
        }
    }
    stops_map.into_iter().collect()
}

struct ParsedAnimationShorthand {
    kf_name: String,
    duration: String,
    easing: String,
    loop_mode: String,
}

fn parse_animation_shorthand(raw: &str, keyframes: &BTreeMap<String, CssKeyframesRule>) -> Option<ParsedAnimationShorthand> {
    let mut kf_name: Option<String> = None;
    let mut duration = "1.2s".to_string();
    let mut easing = "easeInOut".to_string();
    let mut is_infinite = false;
    let mut is_alternate = false;

    for tok in raw.split_whitespace() {
        let lower = tok.to_ascii_lowercase();
        if lower == "infinite" {
            is_infinite = true;
            continue;
        }
        if lower == "alternate" || lower == "alternate-reverse" {
            is_alternate = true;
            continue;
        }
        if lower == "linear" {
            easing = "linear".into();
            continue;
        }
        if lower == "ease" {
            easing = "ease".into();
            continue;
        }
        if lower == "ease-in" {
            easing = "easeIn".into();
            continue;
        }
        if lower == "ease-out" {
            easing = "easeOut".into();
            continue;
        }
        if lower == "ease-in-out" {
            easing = "easeInOut".into();
            continue;
        }
        if (lower.ends_with("ms") || lower.ends_with('s'))
            && lower
                .trim_end_matches("ms")
                .trim_end_matches('s')
                .parse::<f64>()
                .is_ok()
        {
            duration = lower;
            continue;
        }
        if keyframes.contains_key(tok) {
            kf_name = Some(tok.to_string());
        } else if keyframes.contains_key(&lower) {
            kf_name = Some(lower);
        }
    }

    let kf_name = kf_name?;
    let loop_mode = if is_alternate {
        "pingpong".to_string()
    } else if is_infinite {
        "infinite".to_string()
    } else {
        "once".to_string()
    };
    Some(ParsedAnimationShorthand {
        kf_name,
        duration,
        easing,
        loop_mode,
    })
}

/// Walk the lowered IR tree, convert CSS `animation: ...` declarations backed by `@keyframes`
/// (or Tailwind `animate-spin`/`animate-pulse`/`animate-bounce`/`animate-ping`) into portable
/// Paperclip `variant` stops + `blend time` blocks!
pub(super) fn synthesize_portable_blends(
    root: &mut IrNode,
    keyframes: &BTreeMap<String, CssKeyframesRule>,
    variant_decls: &mut Vec<VariantDecl>,
    blends: &mut Vec<BlendTimeBlock>,
    ctx: &mut LowerCtx<'_>,
) {
    let mut existing_variants: BTreeSet<String> = variant_decls
        .iter()
        .filter_map(|vd| match vd {
            VariantDecl::Boolean(n) => Some(n.clone()),
            _ => None,
        })
        .collect();
    let mut blend_names: BTreeSet<String> = BTreeSet::new();
    visit_node_for_animations(
        root,
        keyframes,
        variant_decls,
        &mut existing_variants,
        blends,
        &mut blend_names,
        ctx,
    );
}

fn visit_node_for_animations(
    node: &mut IrNode,
    keyframes: &BTreeMap<String, CssKeyframesRule>,
    variant_decls: &mut Vec<VariantDecl>,
    existing_variants: &mut BTreeSet<String>,
    blends: &mut Vec<BlendTimeBlock>,
    blend_names: &mut BTreeSet<String>,
    ctx: &mut LowerCtx<'_>,
) {
    if let Some(raw_anim) = node.base_styles.get("animation").cloned() {
        if let Some(parsed) = parse_animation_shorthand(&raw_anim, keyframes) {
            if let Some(kf) = keyframes.get(&parsed.kf_name) {
                // Remove raw `animation` CSS property; Paperclip `blend time` compiles to native CSS `@keyframes` + SwiftUI `KeyframeAnimator`!
                node.base_styles.remove("animation");
                let base_ident = to_camel_case(&kf.name);
                let mut blend_name = if base_ident.is_empty() {
                    "motion".to_string()
                } else {
                    base_ident.clone()
                };
                if !blend_names.insert(blend_name.clone()) {
                    let mut n = 2usize;
                    while !blend_names.insert(format!("{blend_name}{n}")) {
                        n += 1;
                    }
                    blend_name = format!("{blend_name}{n}");
                }

                let mut blend_stops: Vec<(u8, String)> = Vec::new();
                for (pct, raw_decls) in &kf.stops {
                    if *pct == 0 {
                        for (prop, val) in raw_decls {
                            let pc_prop = to_camel_case(prop);
                            let snapped = snap_css_value(&pc_prop, val, prop, ctx);
                            node.base_styles.entry(pc_prop).or_insert(snapped);
                        }
                        blend_stops.push((0, "*".to_string()));
                    } else {
                        let var_name = format!("kf{}{}", to_pascal_case(&blend_name), pct);
                        if existing_variants.insert(var_name.clone()) {
                            variant_decls.push(VariantDecl::Boolean(var_name.clone()));
                        }
                        let vmap = node.variant_styles.entry(var_name.clone()).or_default();
                        for (prop, val) in raw_decls {
                            let pc_prop = to_camel_case(prop);
                            let snapped = snap_css_value(&pc_prop, val, prop, ctx);
                            vmap.insert(pc_prop, snapped);
                        }
                        blend_stops.push((*pct, var_name));
                    }
                }
                if !blend_stops.iter().any(|(p, _)| *p == 0) {
                    blend_stops.insert(0, (0, "*".to_string()));
                }
                if blend_stops.len() >= 2 {
                    blends.push(BlendTimeBlock {
                        name: blend_name,
                        duration: parsed.duration,
                        loop_mode: parsed.loop_mode,
                        easing: parsed.easing,
                        stops: blend_stops,
                    });
                }
            }
        }
    }

    for child in &mut node.children {
        match child {
            IrChild::Element(el) => visit_node_for_animations(
                el,
                keyframes,
                variant_decls,
                existing_variants,
                blends,
                blend_names,
                ctx,
            ),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        visit_node_for_animations(
                            el,
                            keyframes,
                            variant_decls,
                            existing_variants,
                            blends,
                            blend_names,
                            ctx,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn emit_blend_time_blocks(blends: &[BlendTimeBlock], out: &mut String) {
    for b in blends {
        out.push_str(&format!("  blend time {} {{\n", b.name));
        out.push_str(&format!("    duration: {}\n", b.duration));
        if b.loop_mode != "once" {
            out.push_str(&format!("    loop: {}\n", b.loop_mode));
        }
        out.push_str(&format!("    easing: {}\n", b.easing));
        for (pct, target) in &b.stops {
            if *pct == 0 && target == "*" {
                out.push_str("    0% -> *\n");
            } else {
                out.push_str(&format!("    {pct}% -> {target} with {}\n", b.easing));
            }
        }
        out.push_str("  }\n\n");
    }
}

//! Tailwind utility decoder, arbitrary `[...]` brackets, transforms, and token snapping.

use std::collections::BTreeMap;

use super::{
    ColorRoleHint, ImportDiagnostic, LowerCtx, ProposedToken, SnappedToken, TokenKind,
    format_num, format_px, parse_color_rgb, parse_px_or_rem, to_camel_case,
};

// ---------------------------------------------------------------------------
// Tailwind Utility Decoder
// ---------------------------------------------------------------------------

pub(super) fn apply_tailwind_class(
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

pub(super) fn decode_tailwind_utility(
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
        "animate-spin" => return vec![("animation".into(), "spin 1s linear infinite".into())],
        "animate-pulse" => return vec![("animation".into(), "pulse 2s ease-in-out infinite".into())],
        "animate-bounce" => return vec![("animation".into(), "bounce 1s ease-in-out infinite".into())],
        "animate-ping" => return vec![("animation".into(), "ping 1s ease-out infinite".into())],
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

pub(super) fn resolve_tailwind_color(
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

pub(super) fn snap_css_value(pc_prop: &str, raw_val: &str, css_prop: &str, ctx: &mut LowerCtx<'_>) -> String {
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

pub(super) fn snap_css_color(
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


pub(super) fn tailwind_palette_rgb(name: &str) -> Option<[u8; 3]> {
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

pub(super) fn parse_tailwind_length(arg: &str, neg: bool) -> Option<String> {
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

pub(super) fn parse_arbitrary_or_scale_px(arg: &str) -> Option<f64> {
    if let Some(px) = parse_arbitrary_px(arg) {
        return Some(px);
    }
    if arg == "px" {
        return Some(1.0);
    }
    arg.parse::<f64>().ok().map(|n| n * 4.0)
}

pub(super) fn parse_arbitrary_px(arg: &str) -> Option<f64> {
    let inner = arg.strip_prefix('[')?.strip_suffix(']')?;
    parse_px_or_rem(inner)
}

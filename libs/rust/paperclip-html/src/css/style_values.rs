use super::*;

pub(super) fn css_prop_family_matches(base_prop: &str, animated_props: &BTreeSet<String>) -> bool {
    if animated_props.contains(base_prop) {
        return true;
    }
    animated_props.iter().any(|ap| {
        (ap.starts_with(base_prop) && ap.as_bytes().get(base_prop.len()) == Some(&b'-'))
            || (base_prop.starts_with(ap.as_str())
                && base_prop.as_bytes().get(ap.len()) == Some(&b'-'))
    })
}

pub(super) fn format_css_animation_shorthand(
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

pub(super) fn build_timeline_stops(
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

pub(super) fn blend_stop_percent(expr: &Expr) -> f64 {
    match expr {
        Expr::Number(n) => (*n * 100.0).clamp(0.0, 100.0),
        Expr::Measurement { value, unit } if unit == "%" => value.clamp(0.0, 100.0),
        _ => 0.0,
    }
}

pub(super) fn motion_expr_to_css_timing_fn(expr: &Expr) -> String {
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

pub(super) fn sample_spring_css_linear(duration: f64, bounce: f64, steps: usize) -> String {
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
pub(super) fn eval_unit_spring(omega0: f64, zeta: f64, t: f64) -> f64 {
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

pub(super) fn css_curve_name(name: &str) -> &str {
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

pub(super) fn canonical_css_prop(name: &str) -> String {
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

pub(super) fn css_function_name(name: &str) -> String {
    match name {
        "linearGradient" => "linear-gradient".to_string(),
        "radialGradient" => "radial-gradient".to_string(),
        "conicGradient" => "conic-gradient".to_string(),
        "repeatingLinearGradient" => "repeating-linear-gradient".to_string(),
        "repeatingRadialGradient" => "repeating-radial-gradient".to_string(),
        other => other.to_string(),
    }
}

pub(super) fn css_atom_unquoted(expr: &Expr) -> String {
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

pub(super) fn format_font_family(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) if s.contains(',') => s.clone(),
        other => format_css_value(other),
    }
}

pub(super) fn format_css_prop_value(prop: &str, expr: &Expr) -> String {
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

pub(super) fn map_lookup<'a>(entries: &'a [(String, Expr)], key: &str) -> Option<&'a Expr> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn format_shadow_map(entries: &[(String, Expr)]) -> String {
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

pub(super) fn format_border_map(entries: &[(String, Expr)]) -> String {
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
pub(super) fn expand_structured_css_decl(prop: &str, expr: &Expr, out: &mut Vec<(String, String)>) {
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

pub(super) fn extract_glass_arg_css(args: &[CallArg], key: &str) -> Option<String> {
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

pub(super) fn format_css_value(expr: &Expr) -> String {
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

pub(super) fn expr_to_plain_text(expr: &Expr) -> String {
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

pub(super) fn format_query_px(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}px", v.round() as i64)
    } else {
        format!("{v}px")
    }
}

pub(super) fn css_cmp_op(op: &str) -> &str {
    match op {
        "==" => "=",
        other => other,
    }
}

pub(super) fn universal_query_to_css_branch(uq: &paperclip::UniversalQuery) -> CssTriggerBranch {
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

pub(super) fn scoped_class(comp: &str, tag: &str, id: &str) -> String {
    format!(
        "_pc_{}_{}_{}",
        sanitize_ident(comp),
        sanitize_ident(tag),
        sanitize_ident(id)
    )
}

pub(super) fn sanitize_ident(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

pub(super) fn sanitize_css_var(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

pub(super) fn sanitize_css_var_stem(s: &str) -> String {
    sanitize_css_var(s.trim().trim_start_matches('-'))
}

pub(super) fn format_css_var_with_fallback(var_name: &str, fallback: &str) -> String {
    let stem = sanitize_css_var_stem(var_name);
    let fb = fallback.trim();
    if fb.is_empty() {
        format!("var(--{stem})")
    } else {
        format!("var(--{stem}, {fb})")
    }
}

pub(super) fn format_unresolved_css_var(path: &RefPath) -> String {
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

pub(super) fn normalize_raw_css_custom_prop(raw: &str) -> String {
    let stem = raw.trim().trim_start_matches('-');
    format!("--{stem}")
}

pub(super) fn rewrite_raw_css_vars_static(
    graph: &PcGraph,
    from_file: &str,
    raw: &str,
    token_prefix: Option<&str>,
    depth: usize,
) -> String {
    paperclip::rewrite_raw_var_refs(raw, depth, &mut |target, rewritten_fb| {
        if target.starts_with("--") {
            let normalized = normalize_raw_css_custom_prop(target);
            return Some(match rewritten_fb {
                Some(fb) => format!("var({normalized}, {fb})"),
                None => format!("var({normalized})"),
            });
        }
        let path = paperclip::parse_raw_ref_path(target)?;
        let (tok_owner, canonical_var, _) = graph.resolve_token_canonical(from_file, &path)?;
        let eff_prefix = graph.effective_token_prefix(&tok_owner, token_prefix);
        let css_var = format_token_css_var(eff_prefix, &canonical_var);
        Some(match rewritten_fb {
            Some(fb) => format_css_var_with_fallback(&css_var, &fb),
            None => format!("var(--{css_var})"),
        })
    })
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
            if let Some(close_idx) = paperclip::find_matching_paren(css, i + 3) {
                i = close_idx + 1;
                continue;
            }
        }
        // Check `var(`
        if !prev_is_ident && i + 4 <= bytes.len() && css[i..i + 4].eq_ignore_ascii_case("var(") {
            let arg_start = i + 4;
            let end_idx = paperclip::find_matching_paren(css, i + 3).unwrap_or(bytes.len());
            let inner = &css[arg_start..end_idx];
            let (first_arg_raw, _) = paperclip::split_top_level_comma(inner);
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

pub(super) fn fnv1a_hash8(input: &str) -> String {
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
pub(super) fn order_prefer_args_for_css(args: &[paperclip::CallArg]) -> Vec<&paperclip::CallArg> {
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

pub(super) fn split_fallback_decls(prop: &str, val: &str) -> Vec<(String, String)> {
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
pub(super) fn expand_atomic_shorthand_for_pc_style(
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

pub(super) fn expand_2side_parts(parts: &[String]) -> Option<[String; 2]> {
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
pub(super) fn css_atomic_cascade_tier(prop: &str) -> u8 {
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

pub(super) fn split_css_top_level_ws(s: &str) -> Vec<String> {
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

pub(super) fn expand_4side_parts(parts: &[String]) -> Option<[String; 4]> {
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
pub(super) fn format_global_selector(host_sel: &str, target: &str) -> String {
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
pub(super) fn apply_atomic_css_pass(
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

pub(super) fn render_single_css_rule(out: &mut String, rule: &CssRule) {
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

pub(super) fn render_css(property_rules: &[String], rules: &[CssRule], keyframes: &[String]) -> String {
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


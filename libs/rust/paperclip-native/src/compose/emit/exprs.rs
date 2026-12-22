use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    pub(in crate::compose) fn kotlin_type(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Primitive { primitive } => match primitive {
                PrimitiveType::String | PrimitiveType::Asset | PrimitiveType::Slot => "String",
                PrimitiveType::Int => "Int",
                PrimitiveType::Seed => "Long",
                PrimitiveType::Number | PrimitiveType::Percent | PrimitiveType::Angle => "Float",
                PrimitiveType::Bool => "Boolean",
                PrimitiveType::Color => "Color",
                PrimitiveType::Length => "Dp",
                PrimitiveType::Insets => "PaddingValues",
                PrimitiveType::Vec2 => "Offset",
                PrimitiveType::Vec3 => "Triple<Float, Float, Float>",
            }
            .to_string(),
            TypeExpr::Named { path } => {
                pascal_case(path.segments.last().map(String::as_str).unwrap_or("Any"))
            }
            TypeExpr::Optional { inner } => {
                let s = self.kotlin_type(inner);
                if s.ends_with('?') { s } else { format!("{s}?") }
            }
            TypeExpr::Array { element } => format!("List<{}>", self.kotlin_type(element)),
            _ => "String".to_string(),
        }
    }

    pub(in crate::compose) fn kotlin_prop_or_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        expr: &Expr,
        ty: Option<&TypeExpr>,
    ) -> String {
        match expr {
            Expr::Keyword(k) if comp.all_props().iter().any(|(_, p)| p.name == *k) => k.clone(),
            Expr::Reference(r)
                if r.segments.len() == 1
                    && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
            {
                r.segments[0].clone()
            }
            _ => self.kotlin_expr(file, expr, ty),
        }
    }

    pub(in crate::compose) fn kotlin_expr(&self, file: &str, expr: &Expr, ty: Option<&TypeExpr>) -> String {
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                let key = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tok.name.clone());
                if self.in_composable_body.get() {
                    if let Some(env_info) = self.env_themes.get(&tok_file) {
                        if let Some(field) = env_info
                            .fields
                            .get(&key)
                            .or_else(|| env_info.fields.get(&tok.name))
                        {
                            return format!("{}.current.{field}", env_info.local_name);
                        }
                    }
                }
                if let Some(kt_ref) = self
                    .token_refs
                    .get(&(tok_file.clone(), key))
                    .or_else(|| self.token_refs.get(&(tok_file, tok.name.clone())))
                {
                    return kt_ref.clone();
                }
            }
        }
        if let Expr::FunctionCall { name, args } = expr {
            if name.eq_ignore_ascii_case("select") {
                let chain = self.effective_target_chain();
                let picked = paperclip::resolve_select_expr(expr, &chain);
                return self.kotlin_expr(file, &picked, ty);
            }
            if name == "continuous" {
                if let Some(first) = args.first() {
                    return self.kotlin_expr(
                        file,
                        &first.value,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                }
                return "12.dp".to_string();
            }
            if name == "concentric" && args.len() >= 2 {
                let outer = self.kotlin_expr(
                    file,
                    &args[0].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                let inset = self.kotlin_expr(
                    file,
                    &args[1].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                return format!("maxOf(4.dp, ({outer}) - ({inset}))");
            }
            if name == "icon" {
                let mat = args
                    .iter()
                    .find(|a| matches!(a.name.as_deref(), Some("material" | "android")))
                    .or_else(|| args.first())
                    .and_then(|a| a.value.as_str_like())
                    .unwrap_or("star");
                return format!("\"{}\"", escape_kotlin_str(mat));
            }
        }
        if let Expr::FunctionCall { name, args } = expr {
            if name == "prefer" && !args.is_empty() {
                let fallback_arg = args.iter().find(|a| a.name.as_deref() == Some("fallback"));
                let primary_arg = args
                    .iter()
                    .find(|a| a.name.as_deref() != Some("fallback"))
                    .or(fallback_arg);
                let chosen = match (primary_arg, fallback_arg) {
                    (Some(p), Some(fb)) if is_web_only_viewport_unit(&p.value) => fb,
                    (Some(p), _) => p,
                    (None, Some(fb)) => fb,
                    (None, None) => unreachable!(),
                };
                return self.kotlin_expr(file, &chosen.value, ty);
            }
        }
        if let Some(TypeExpr::Optional { inner }) = ty {
            return self.kotlin_expr(file, expr, Some(inner));
        }
        if let Some(TypeExpr::Named { path }) = ty {
            if let Some((owner_file, td)) = self.graph.resolve_type(file, path) {
                match &td.ty {
                    TypeExpr::Union { variants } => {
                        if let Some(du) =
                            extract_discriminated_union(self.graph, &owner_file, variants)
                        {
                            if let Expr::Map(entries) = expr {
                                let emap: BTreeMap<&str, &Expr> =
                                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                                if let Some(tag) = emap
                                    .get(du.discriminator.as_str())
                                    .and_then(|e| e.as_str_like())
                                {
                                    if let Some((idx, (_, _, arm_fields))) =
                                        du.branches.iter().enumerate().find(|(_, (t, _, _))| t == tag)
                                    {
                                        let arm_name = match variants.get(idx) {
                                            Some(TypeExpr::Named { path: p }) => pascal_case(
                                                p.segments.last().map(String::as_str).unwrap_or(tag),
                                            ),
                                            _ => pascal_case(tag),
                                        };
                                        let args = self.kotlin_record_args(
                                            file,
                                            &arm_name,
                                            arm_fields,
                                            &emap,
                                            Some(&du.discriminator),
                                        );
                                        return format!("{arm_name}({args})");
                                    }
                                }
                            }
                        }
                    }
                    TypeExpr::Record { fields } => {
                        if let Expr::Map(entries) = expr {
                            let emap: BTreeMap<&str, &Expr> =
                                entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                            let rec_name = pascal_case(&td.name);
                            let args = self.kotlin_record_args(file, &rec_name, fields, &emap, None);
                            return format!("{rec_name}({args})");
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(TypeExpr::Primitive { primitive }) = ty {
            match primitive {
                PrimitiveType::Length => {
                    return format!("{}.dp", format_num(expr.as_f64().unwrap_or(0.0)));
                }
                PrimitiveType::Number | PrimitiveType::Percent | PrimitiveType::Angle => {
                    return format!("{}f", format_num(expr.as_f64().unwrap_or(0.0)));
                }
                PrimitiveType::Int => return format!("{}", expr.as_f64().unwrap_or(0.0) as i64),
                PrimitiveType::Seed => return format!("{}L", expr.as_f64().unwrap_or(0.0) as i64),
                PrimitiveType::Color => {
                    return kotlin_color_literal(&self.graph.resolve_expr(file, expr));
                }
                PrimitiveType::Insets => return self.kotlin_insets_expr(file, expr),
                PrimitiveType::Vec2 => {
                    if let Expr::List(items) = expr {
                        let x = items.first().and_then(Expr::as_f64).unwrap_or(0.0);
                        let y = items.get(1).and_then(Expr::as_f64).unwrap_or(0.0);
                        return format!("Offset({}f, {}f)", format_num(x), format_num(y));
                    }
                    return "Offset.Zero".to_string();
                }
                _ => {}
            }
        }
        match expr {
            Expr::Bool(b) => b.to_string(),
            Expr::Number(n) => format!("{}f", format_num(*n)),
            Expr::Measurement { value, .. } => format!("{}.dp", format_num(*value)),
            Expr::HexColor(_) => kotlin_color_literal(expr),
            Expr::Str(s) | Expr::Keyword(s) => format!("\"{}\"", escape_kotlin_str(s)),
            other => format!("\"{}\"", escape_kotlin_str(&format_expr(other))),
        }
    }

    pub(in crate::compose) fn kotlin_record_args(
        &self,
        file: &str,
        owner_record: &str,
        fields: &[TypeField],
        emap: &BTreeMap<&str, &Expr>,
        skip_disc: Option<&str>,
    ) -> String {
        let mut parts = Vec::new();
        for f in fields {
            if skip_disc == Some(f.name.as_str()) {
                continue;
            }
            if let Some(v) = emap.get(f.name.as_str()) {
                let val_s = if kt_literal_union_strings(&f.ty).is_some() {
                    if let Some(s) = v.as_str_like() {
                        format!(
                            "{owner_record}{}.{}",
                            pascal_case(&f.name),
                            s.to_ascii_uppercase().replace('-', "_")
                        )
                    } else {
                        self.kotlin_expr(file, v, Some(&f.ty))
                    }
                } else {
                    self.kotlin_expr(file, v, Some(&f.ty))
                };
                parts.push(format!("{} = {val_s}", f.name));
            }
        }
        parts.join(", ")
    }

    pub(in crate::compose) fn kotlin_insets_expr(&self, file: &str, expr: &Expr) -> String {
        let len_ty = Some(TypeExpr::Primitive {
            primitive: PrimitiveType::Length,
        });
        let parse_shorthand_dp = |tok: &str| -> Option<String> {
            let t = tok.trim();
            if t == "0" {
                return Some("0.dp".to_string());
            }
            if let Some(num_s) = t.strip_suffix("px").or_else(|| t.strip_suffix("dp")).or_else(|| t.strip_suffix("pt")) {
                if let Ok(v) = num_s.parse::<f64>() {
                    return Some(format!("{}.dp", format_num(v)));
                }
            }
            if let Ok(v) = t.parse::<f64>() {
                return Some(format!("{}.dp", format_num(v)));
            }
            None
        };
        match expr {
            Expr::Map(entries) => {
                let map: BTreeMap<&str, &Expr> =
                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                let side = |k: &str| {
                    map.get(k)
                        .map(|e| self.kotlin_expr(file, e, len_ty.as_ref()))
                        .unwrap_or_else(|| "0.dp".to_string())
                };
                format!(
                    "PaddingValues(start = {}, top = {}, end = {}, bottom = {})",
                    side("left"),
                    side("top"),
                    side("right"),
                    side("bottom")
                )
            }
            Expr::List(items) | Expr::Spaced(items) if !items.is_empty() => {
                let vals: Vec<String> = items
                    .iter()
                    .map(|e| self.kotlin_expr(file, e, len_ty.as_ref()))
                    .collect();
                match vals.as_slice() {
                    [a] => format!("PaddingValues({a})"),
                    [v, h] => format!("PaddingValues(horizontal = {h}, vertical = {v})"),
                    [t, h, b] => format!("PaddingValues(start = {h}, top = {t}, end = {h}, bottom = {b})"),
                    [t, r, b, l, ..] => format!("PaddingValues(start = {l}, top = {t}, end = {r}, bottom = {b})"),
                    _ => "PaddingValues(0.dp)".to_string(),
                }
            }
            Expr::Raw(s) | Expr::Str(s) if s.split_whitespace().count() >= 2 => {
                let parts: Vec<String> = s
                    .split_whitespace()
                    .filter_map(parse_shorthand_dp)
                    .collect();
                match parts.as_slice() {
                    [v, h] => format!("PaddingValues(horizontal = {h}, vertical = {v})"),
                    [t, h, b] => format!("PaddingValues(start = {h}, top = {t}, end = {h}, bottom = {b})"),
                    [t, r, b, l, ..] => format!("PaddingValues(start = {l}, top = {t}, end = {r}, bottom = {b})"),
                    _ => format!("PaddingValues({})", self.kotlin_expr(file, expr, len_ty.as_ref())),
                }
            }
            other => format!(
                "PaddingValues({})",
                self.kotlin_expr(file, other, len_ty.as_ref())
            ),
        }
    }
}

pub(in crate::compose) fn kotlin_token_type_and_literal(expr: &Expr, ty: Option<&TypeExpr>) -> (&'static str, String) {
    if let Some(TypeExpr::Primitive {
        primitive: PrimitiveType::Color,
    }) = ty
    {
        return ("Color", kotlin_color_literal(expr));
    }
    if crate::color::parse_oklch(expr).is_some() {
        return ("Color", kotlin_color_literal(expr));
    }
    match expr {
        Expr::HexColor(_) => ("Color", kotlin_color_literal(expr)),
        Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" || name == "glass" => {
            ("Color", kotlin_color_literal(expr))
        }
        Expr::FunctionCall { name, args } if name == "continuous" => {
            let n = args.first().and_then(|a| a.value.as_f64()).unwrap_or(12.0);
            ("Dp", format!("{}.dp", format_num(n)))
        }
        Expr::FunctionCall { name, args } if name == "concentric" && args.len() >= 2 => {
            let outer = args[0].value.as_f64().unwrap_or(24.0);
            let inset = args[1].value.as_f64().unwrap_or(12.0);
            ("Dp", format!("{}.dp", format_num((outer - inset).max(4.0))))
        }
        Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("select") => {
            let picked = paperclip::resolve_select_expr(expr, &["compose", "android"]);
            kotlin_token_type_and_literal(&picked, ty)
        }
        Expr::FunctionCall { name, args } if name == "icon" => {
            let mat = args
                .iter()
                .find(|a| matches!(a.name.as_deref(), Some("material" | "android" | "web")))
                .or_else(|| args.first())
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("auto_awesome");
            ("String", format!("\"{}\"", escape_kotlin_str(mat)))
        }
        Expr::Measurement { value, unit } if matches!(unit.as_str(), "deg" | "rad" | "turn") => {
            ("Float", format!("{}f", format_num(*value)))
        }
        Expr::Measurement { value, unit } if unit == "ms" => {
            ("Int", format!("{}", value.round() as i64))
        }
        Expr::Measurement { value, unit } if unit == "s" => {
            ("Int", format!("{}", (value * 1000.0).round() as i64))
        }
        Expr::Measurement { value, unit } if unit == "sp" => {
            ("TextUnit", format!("{}.sp", format_num(*value)))
        }
        Expr::Measurement { value, .. } => ("Dp", format!("{}.dp", format_num(*value))),
        Expr::Number(n) => ("Float", format!("{}f", format_num(*n))),
        Expr::Bool(b) => ("Boolean", b.to_string()),
        Expr::Str(s) | Expr::Keyword(s) => ("String", format!("\"{}\"", escape_kotlin_str(s))),
        other => (
            "String",
            format!("\"{}\"", escape_kotlin_str(&format_expr(other))),
        ),
    }
}

pub(in crate::compose) fn is_web_only_viewport_unit(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Measurement { unit, .. }
            if matches!(
                unit.as_str(),
                "vh" | "vw" | "dvh" | "dvw" | "svh" | "svw" | "lvh" | "lvw" | "vmin" | "vmax" | "cqw" | "cqh"
            )
    )
}

pub(in crate::compose) fn escape_kotlin_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\u0000"),
            other => out.push(other),
        }
    }
    out
}

pub(in crate::compose) fn is_valid_kotlin_package(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.split('.').all(|seg| {
            let mut chars = seg.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            (first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

pub(in crate::compose) fn kotlin_color_literal(expr: &Expr) -> String {
    if let Expr::FunctionCall { name, args } = expr {
        if name == "glass" {
            let fb = args
                .iter()
                .find(|a| a.name.as_deref() == Some("fallback"))
                .or_else(|| args.iter().find(|a| a.name.is_none()))
                .map(|a| &a.value);
            if let Some(fb_expr) = fb {
                return kotlin_color_literal(fb_expr);
            }
        }
    }
    let (r, g, b, a) = if let Some(ok) = crate::color::parse_oklch(expr) {
        let (sr, sg, sb) = crate::color::oklch_to_srgb(ok);
        (sr, sg, sb, ok.alpha)
    } else {
        match expr {
            Expr::HexColor(h) => parse_hex_rgba(h),
            Expr::FunctionCall { name, args } if name == "rgba" || name == "rgb" => (
                args.first().and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(1).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(2).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(3).and_then(|a| a.value.as_f64()).unwrap_or(1.0),
            ),
            _ => return "Color.Transparent".to_string(),
        }
    };
    let to_u8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "Color(0x{:02X}{:02X}{:02X}{:02X})",
        to_u8(a),
        to_u8(r),
        to_u8(g),
        to_u8(b)
    )
}

pub(in crate::compose) fn kotlin_trigger_expr(comp: &ComponentDecl, triggers: &[Vec<TriggerAtom>]) -> String {
    let or_parts: Vec<String> = triggers
        .iter()
        .filter_map(|g| {
            let and_parts: Vec<String> = g
                .iter()
                .filter_map(|a| {
                    if let Some(uq) = paperclip::parse_universal_query_atom(a) {
                        return Some(universal_query_to_kotlin_expr(&uq));
                    }
                    match a {
                    TriggerAtom::Reference(r) => {
                        let head = r.segments.first()?;
                        let prop = comp
                            .all_props()
                            .into_iter()
                            .find(|(_, p)| p.name == *head);
                        let is_opt = prop.is_some_and(|(_, p)| p.optional);
                        let is_bool = r.segments.len() == 1
                            && prop.is_some_and(|(_, p)| {
                                matches!(
                                    p.type_expr.as_ref(),
                                    Some(TypeExpr::Primitive { primitive: PrimitiveType::Bool })
                                ) || matches!(
                                    p.type_expr.as_ref(),
                                    Some(TypeExpr::Optional { inner })
                                        if matches!(
                                            inner.as_ref(),
                                            TypeExpr::Primitive { primitive: PrimitiveType::Bool }
                                        )
                                ) || matches!(p.default.as_ref(), Some(Expr::Bool(_)))
                            });
                        let p = r.segments.join(".");
                        Some(if is_opt {
                            if is_bool {
                                format!("{p} == true")
                            } else {
                                format!("{p} != null")
                            }
                        } else {
                            p
                        })
                    }
                    TriggerAtom::Compare { left, op, right } => {
                        let op_s = op.as_str();
                        let rhs = match right {
                            Expr::Str(s) | Expr::Keyword(s) => format!("\"{}\"", escape_kotlin_str(s)),
                            Expr::Number(n) => format_num(*n),
                            other => format_expr(other),
                        };
                        Some(format!("{} {op_s} {rhs}", left.segments.join(".")))
                    }
                    _ => None,
                    }
                })
                .collect();
            if and_parts.is_empty() {
                None
            } else {
                Some(and_parts.join(" && "))
            }
        })
        .collect();
    if or_parts.is_empty() {
        "false".to_string()
    } else {
        or_parts.join(" || ")
    }
}

pub(in crate::compose) fn is_compose_derived_variant(comp: &ComponentDecl, v: &VariantDecl) -> bool {
    if is_prop_derived_variant(comp, v) {
        return true;
    }
    if let VariantKind::Boolean { triggers, .. } = &v.kind {
        return !triggers.is_empty()
            && triggers.iter().all(|combo| {
                !combo.is_empty()
                    && combo
                        .iter()
                        .all(|a| paperclip::parse_universal_query_atom(a).is_some())
            });
    }
    false
}

pub(in crate::compose) fn collect_compose_token_variants(doc: &Document) -> Vec<(Option<String>, &TokenVariantBlock)> {
    let mut out = Vec::new();
    for tv in &doc.token_variants {
        out.push((None, tv));
    }
    fn walk_ns<'a>(
        prefix: Option<String>,
        namespaces: &'a [NamespaceDecl],
        out: &mut Vec<(Option<String>, &'a TokenVariantBlock)>,
    ) {
        for ns in namespaces {
            let next = match &prefix {
                Some(p) => format!("{p}.{}", ns.name),
                None => ns.name.clone(),
            };
            for tv in &ns.token_variants {
                out.push((Some(next.clone()), tv));
            }
            walk_ns(Some(next), &ns.namespaces, out);
        }
    }
    walk_ns(None, &doc.namespaces, &mut out);
    out
}


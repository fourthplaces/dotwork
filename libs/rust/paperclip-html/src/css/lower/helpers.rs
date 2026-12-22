use super::super::*;
use super::*;

pub(in crate::css) fn extract_lowered_script(graph: &PcGraph, file: &str, decl: &ScriptDecl) -> Option<LoweredScript> {
    let mut src = None;
    let mut target = None;
    let mut name = None;
    for (k, v) in &decl.args {
        let resolved = graph.resolve_expr(file, v);
        let text = expr_to_plain_text(&resolved);
        match k.as_str() {
            "src" => src = Some(text),
            "target" => target = Some(text),
            "name" => name = Some(text),
            _ => {}
        }
    }
    Some(LoweredScript {
        src: src?,
        target: target.unwrap_or_else(|| "react".to_string()),
        name,
    })
}

/// Extract a direct React external component binding from a bodyless (`render: None`) component's
pub(in crate::css) fn extract_reveal_rule_from_doc(
    doc: &paperclip::DocComment,
    comp_name: &str,
) -> Option<(String, String)> {
    let ann = doc.annotation("reveal")?;
    let mut ancestor: Option<String> = None;
    let mut prop: Option<String> = None;
    let mut val_json: Option<String> = None;
    for arg in &ann.args {
        match arg.name.as_deref() {
            Some("ancestor") => ancestor = arg.value.as_str_like().map(str::to_string),
            Some("prop") => prop = arg.value.as_str_like().map(str::to_string),
            Some("value") => {
                val_json = Some(match &arg.value {
                    Expr::Bool(b) => b.to_string(),
                    Expr::Number(n) => n.to_string(),
                    Expr::Str(s) | Expr::Keyword(s) => {
                        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
                    }
                    other => serde_json::to_string(&expr_to_plain_text(other))
                        .unwrap_or_else(|_| "true".to_string()),
                });
            }
            Some(shorthand_prop) if prop.is_none() => {
                prop = Some(shorthand_prop.to_string());
                val_json = Some(match &arg.value {
                    Expr::Bool(b) => b.to_string(),
                    Expr::Number(n) => n.to_string(),
                    Expr::Str(s) | Expr::Keyword(s) => {
                        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
                    }
                    other => serde_json::to_string(&expr_to_plain_text(other))
                        .unwrap_or_else(|_| "true".to_string()),
                });
            }
            _ => {}
        }
    }
    if let Some(ref anc) = ancestor {
        if anc != comp_name {
            return None;
        }
    }
    Some((prop?, val_json.unwrap_or_else(|| "true".to_string())))
}

/// Bodyless `.pc` component with typed `prop`s or `signal`s and no `script(src: ...)` React shim:
/// lowers cleanly to a cross-target black-box host widget (`HtmlNode::MountedTarget { target: "host" }`).
pub(in crate::css) fn is_host_widget_component(graph: &PcGraph, file: &str, comp: &ComponentDecl) -> bool {
    comp.render.is_none()
        && extract_external_react_binding(graph, file, comp).is_none()
        && (!comp.all_props().is_empty() || !comp.signals.is_empty())
}

/// `script(target: "react" | "tsx" | "", src: "...", name: "...", ...)` declaration.
pub(in crate::css) fn extract_external_react_binding(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
) -> Option<ExternalReactBinding> {
    let traps_focus = comp
        .doc
        .as_ref()
        .and_then(|d| d.bool_annotation("trapsFocus"))
        .unwrap_or(false);
    let mut reveal_rule = comp
        .doc
        .as_ref()
        .and_then(|d| extract_reveal_rule_from_doc(d, &comp.name));
    if reveal_rule.is_none() {
        for (_, p) in comp.all_props() {
            if let Some(rule) = p
                .doc
                .as_ref()
                .and_then(|d| extract_reveal_rule_from_doc(d, &comp.name))
            {
                reveal_rule = Some(rule);
                break;
            }
        }
    }
    for decl in &comp.scripts {
        let mut src: Option<String> = None;
        let mut target: Option<String> = None;
        let mut name: Option<String> = None;
        let mut is_default = false;
        let mut style_mode: Option<String> = None;
        let mut provenance_mode: Option<String> = None;
        let mut slot_render_params: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, v) in &decl.args {
            let resolved = graph.resolve_expr(file, v);
            match k.as_str() {
                "src" => src = Some(expr_to_plain_text(&resolved)),
                "target" => target = Some(expr_to_plain_text(&resolved)),
                "name" => name = Some(expr_to_plain_text(&resolved)),
                "default" | "isDefaultExport" => {
                    is_default = matches!(resolved, Expr::Bool(true));
                }
                "styleMode" => style_mode = Some(expr_to_plain_text(&resolved)),
                "provenanceMode" => provenance_mode = Some(expr_to_plain_text(&resolved)),
                "slotRenderParams" => {
                    if let Expr::Map(entries) = resolved {
                        for (slot_k, params_expr) in entries {
                            let params: Vec<String> = match params_expr {
                                Expr::List(items) => items
                                    .iter()
                                    .map(expr_to_plain_text)
                                    .filter(|s| !s.is_empty())
                                    .collect(),
                                other => {
                                    let s = expr_to_plain_text(&other);
                                    if s.is_empty() {
                                        Vec::new()
                                    } else {
                                        vec![s]
                                    }
                                }
                            };
                            if !params.is_empty() {
                                slot_render_params.insert(slot_k, params);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let target_str = target.as_deref().unwrap_or("react");
        let is_react = target_str.is_empty()
            || target_str.eq_ignore_ascii_case("react")
            || target_str.eq_ignore_ascii_case("tsx");
        if !is_react {
            continue;
        }
        let Some(src) = src.filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let export_name = name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| comp.name.clone());
        let disabled_prop = if comp.all_props().iter().any(|(_, p)| p.name == "isDisabled") {
            Some("isDisabled".to_string())
        } else if comp.all_props().iter().any(|(_, p)| p.name == "disabled") {
            Some("disabled".to_string())
        } else {
            None
        };
        return Some(ExternalReactBinding {
            src: strip_ts_ext(&src).to_string(),
            export_name,
            is_default,
            style_mode,
            provenance_mode,
            has_outer_styles: false,
            traps_focus,
            reveal_rule,
            slot_render_params,
            disabled_prop,
        });
    }
    None
}

/// Extract `(package_specifier, export_symbol)` from `icon(react: "@pkg#AddIcon", ...)`.
pub(in crate::css) fn extract_react_icon_symbol(expr: &Expr) -> Option<(String, String)> {
    let Expr::FunctionCall { name, args } = expr else {
        return None;
    };
    if !name.eq_ignore_ascii_case("icon") {
        return None;
    }
    let react_arg = args.iter().find(|a| {
        matches!(
            a.name.as_deref(),
            Some("react" | "tsx" | "component")
        )
    })?;
    let raw = expr_to_plain_text(&react_arg.value);
    let (pkg, sym) = raw.split_once('#')?;
    let pkg = pkg.trim();
    let sym = sym.trim();
    if pkg.is_empty() || !is_safe_js_ident(sym) {
        return None;
    }
    Some((pkg.to_string(), sym.to_string()))
}

pub(in crate::css) fn match_component_prop_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) => path.display(),
        Expr::Keyword(k) => k.clone(),
        _ => return None,
    };
    for (ns, p) in owner_comp.all_props() {
        if p.name == key {
            return Some(p.name.clone());
        }
        if let Some(ns_name) = ns {
            if format!("{ns_name}.{}", p.name) == key {
                return Some(p.name.clone());
            }
        }
    }
    None
}

pub(in crate::css) fn match_component_bool_variant_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) if path.segments.len() == 1 => &path.segments[0],
        Expr::Keyword(k) => k,
        _ => return None,
    };
    owner_comp.variants.iter().find_map(|v| match &v.kind {
        VariantKind::Boolean { name, .. } if name == key => Some(name.clone()),
        _ => None,
    })
}

pub(in crate::css) fn match_component_exclusive_variant_name(
    owner_comp: &ComponentDecl,
    expr: &Expr,
) -> Option<(String, String)> {
    let key = match expr {
        Expr::Var(path) | Expr::Reference(path) if path.segments.len() == 1 => &path.segments[0],
        Expr::Keyword(k) => k,
        _ => return None,
    };
    owner_comp.variants.iter().find_map(|v| match &v.kind {
        VariantKind::Exclusive { group, initial, .. } if group == key => {
            Some((group.clone(), initial.clone()))
        }
        _ => None,
    })
}

pub(in crate::css) fn lookup_component_prop_default<'a>(
    owner_comp: &'a ComponentDecl,
    prop_name: &str,
) -> Option<&'a Expr> {
    owner_comp
        .all_props()
        .into_iter()
        .find(|(_, p)| p.name == prop_name)
        .and_then(|(_, p)| p.default.as_ref())
}

/// Match either a bare component prop (`padding` -> `("padding", [])`) OR a member-path into a
/// structured component prop (`layout.direction` -> `("layout", ["direction"])`).
pub(in crate::css) fn match_component_prop_path(
    owner_comp: &ComponentDecl,
    expr: &Expr,
) -> Option<(String, Vec<String>)> {
    if let Some(name) = match_component_prop_name(owner_comp, expr) {
        return Some((name, Vec::new()));
    }
    if let Expr::Var(path) | Expr::Reference(path) = expr {
        if path.segments.len() >= 2 {
            let head = &path.segments[0];
            if owner_comp
                .all_props()
                .into_iter()
                .any(|(ns, p)| ns.is_none() && p.name == *head)
            {
                return Some((head.clone(), path.segments[1..].to_vec()));
            }
        }
    }
    None
}

pub(in crate::css) fn ns_has_public_types(ns: &NamespaceDecl) -> bool {
    ns.types.iter().any(|t| t.is_public)
        || ns
            .namespaces
            .iter()
            .any(|c| c.is_public && ns_has_public_types(c))
}

pub(in crate::css) fn collect_doc_type_namespaces(
    namespaces: &[NamespaceDecl],
    prefix: &str,
    out: &mut Vec<(String, Vec<TypeDecl>)>,
) {
    for ns in namespaces {
        let next = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        if !ns.types.is_empty() {
            out.push((next.clone(), ns.types.clone()));
        }
        collect_doc_type_namespaces(&ns.namespaces, &next, out);
    }
}

pub(in crate::css) fn format_prop_css_value(expr: &Expr) -> String {
    match expr {
        Expr::Map(_) => format_css_value(expr),
        other => expr_to_plain_text(other),
    }
}

pub(in crate::css) fn flatten_map_prop_strings(prefix: &str, expr: &Expr, out: &mut BTreeMap<String, String>) {
    if let Expr::Map(entries) = expr {
        for (k, v) in entries {
            let key = format!("{prefix}.{k}");
            out.insert(key.clone(), format_prop_css_value(v));
            flatten_map_prop_strings(&key, v, out);
        }
    }
}

/// Resolve an expression for TypeScript prop emission while preserving token references as
/// reactive CSS custom properties (`"var(--theme-accent)"`) so Dark/Light `token variant`
/// switching stays live even inside nested typed record props!
pub(in crate::css) fn resolve_expr_preserving_token_vars(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    token_prefix: Option<&str>,
) -> Expr {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((owner_file, canonical_var, _)) = graph.resolve_token_canonical(file, path) {
                let eff_prefix = graph.effective_token_prefix(&owner_file, token_prefix);
                return Expr::Str(format!(
                    "var(--{})",
                    format_token_css_var(eff_prefix, &canonical_var)
                ));
            }
            if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                return Expr::Str(format_unresolved_css_var(path));
            }
            graph.resolve_expr(file, expr)
        }
        Expr::Raw(raw) if raw.contains("var(") => Expr::Raw(rewrite_raw_css_vars_static(
            graph,
            file,
            raw,
            token_prefix,
            0,
        )),
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: resolve_expr_preserving_token_vars(graph, file, &a.value, token_prefix),
                })
                .collect(),
        },
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        resolve_expr_preserving_token_vars(graph, file, v, token_prefix),
                    )
                })
                .collect(),
        ),
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| resolve_expr_preserving_token_vars(graph, file, i, token_prefix))
                .collect(),
        ),
        other => graph.resolve_expr(file, other),
    }
}

pub(in crate::css) fn css_format_kind_for_prop_path(
    graph: &PcGraph,
    from_file: &str,
    owner_comp: &ComponentDecl,
    prop_name: &str,
    sub_path: &[String],
) -> &'static str {
    let Some((_, pdecl)) = owner_comp
        .all_props()
        .into_iter()
        .find(|(_, p)| p.name == prop_name)
    else {
        return "raw";
    };
    let Some(ref ty) = pdecl.type_expr else {
        return "raw";
    };
    css_format_kind_for_type_path(graph, from_file, ty, sub_path)
}

pub(in crate::css) fn css_format_kind_for_type_path(
    graph: &PcGraph,
    from_file: &str,
    ty: &TypeExpr,
    sub_path: &[String],
) -> &'static str {
    let Some((owner, resolved)) = graph.resolve_type_expr(from_file, ty) else {
        return "raw";
    };
    match resolved {
        TypeExpr::Optional { inner } => {
            css_format_kind_for_type_path(graph, &owner, &inner, sub_path)
        }
        TypeExpr::Primitive { primitive } if sub_path.is_empty() => match primitive {
            PrimitiveType::Length => "len",
            PrimitiveType::Angle => "angle",
            PrimitiveType::Insets => "insets",
            _ => "raw",
        },
        TypeExpr::Record { fields } if !sub_path.is_empty() => {
            if let Some(field) = fields.iter().find(|f| f.name == sub_path[0]) {
                css_format_kind_for_type_path(graph, &owner, &field.ty, &sub_path[1..])
            } else {
                "raw"
            }
        }
        TypeExpr::Union { variants } if !sub_path.is_empty() => {
            if let Some(du) = paperclip::extract_discriminated_union(graph, &owner, &variants) {
                for (_, branch_owner, fields) in du.branches {
                    if let Some(field) = fields.iter().find(|f| f.name == sub_path[0]) {
                        let k =
                            css_format_kind_for_type_path(graph, &branch_owner, &field.ty, &sub_path[1..]);
                        if k != "raw" {
                            return k;
                        }
                    }
                }
            }
            "raw"
        }
        _ => "raw",
    }
}

pub(in crate::css) fn style_block_prop_trigger_guard(
    owner_comp: &ComponentDecl,
    style: &StyleBlock,
) -> Option<Vec<Vec<TriggerAtom>>> {
    if style.variant_combos.len() != 1 || style.variant_combos[0].len() != 1 {
        return None;
    }
    let vname = &style.variant_combos[0][0];
    let v = owner_comp.variants.iter().find(|v| match &v.kind {
        VariantKind::Boolean { name, .. } => name == vname,
        _ => false,
    })?;
    if !paperclip::is_prop_derived_variant(owner_comp, v) {
        return None;
    }
    match &v.kind {
        VariantKind::Boolean { triggers, .. } if !triggers.is_empty() => Some(triggers.clone()),
        _ => None,
    }
}

use super::*;

#[derive(Clone)]
pub(super) struct IncomingOverride {
    pub(super) path: Vec<String>,
    pub(super) styles: Vec<StyleBlock>,
    pub(super) attrs: Vec<(String, Expr)>,
    pub(super) variants: Vec<String>,
    pub(super) text: Option<Expr>,
    pub(super) scope_class: String,
    pub(super) source_file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct CssTriggerBranch {
    pub(super) classes: Vec<String>,
    pub(super) pseudos: Vec<String>,
    /// Element-local pseudo-elements (`::placeholder`, `::before`, `::after`, etc.) that attach to
    /// the styled element rather than the component root.
    pub(super) pseudo_elements: Vec<String>,
    pub(super) ancestors: Vec<String>,
    pub(super) media: Vec<String>,
    pub(super) container: Vec<String>,
    pub(super) supports: Vec<String>,
    pub(super) starting_style: bool,
    pub(super) position_try: Option<String>,
    pub(super) always_on: bool,
}

impl CssTriggerBranch {
    pub(super) fn merge(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for c in &other.classes {
            if !out.classes.contains(c) {
                out.classes.push(c.clone());
            }
        }
        for p in &other.pseudos {
            if !out.pseudos.contains(p) {
                out.pseudos.push(p.clone());
            }
        }
        for pe in &other.pseudo_elements {
            if !out.pseudo_elements.contains(pe) {
                out.pseudo_elements.push(pe.clone());
            }
        }
        for a in &other.ancestors {
            if !out.ancestors.contains(a) {
                out.ancestors.push(a.clone());
            }
        }
        for m in &other.media {
            if !out.media.contains(m) {
                out.media.push(m.clone());
            }
        }
        for c in &other.container {
            if !out.container.contains(c) {
                out.container.push(c.clone());
            }
        }
        for s in &other.supports {
            if !out.supports.contains(s) {
                out.supports.push(s.clone());
            }
        }
        out.starting_style = out.starting_style || other.starting_style;
        if out.position_try.is_none() {
            out.position_try = other.position_try.clone();
        }
        out.always_on = out.always_on && other.always_on;
        out
    }
}

pub(super) struct CssLowerCtx<'a> {
    pub(super) graph: &'a PcGraph,
    pub(super) asset_resolver: &'a dyn AssetResolver,
    pub(super) token_prefix: Option<&'a str>,
    pub(super) emit_imported_tokens: bool,
    pub(super) emit_imported_component_css: bool,
    pub(super) target_chain: &'a [String],
    pub(super) preview_mode: bool,
    pub(super) graph_has_container_queries: bool,
    pub(super) emitted_assets: Vec<(String, Vec<u8>)>,
    pub(super) emitted_asset_paths: BTreeSet<String>,
    pub(super) rules: Vec<CssRule>,
    pub(super) keyframes: Vec<String>,
    pub(super) property_rules: Vec<String>,
    pub(super) emitted_atomic_classes: BTreeSet<String>,
    pub(super) timelines: Vec<CompiledHtmlTimeline>,
    pub(super) current_dynamic_vars: BTreeMap<String, String>,
    pub(super) current_dynamic_var_formats: BTreeMap<String, String>,
    pub(super) current_dynamic_var_guards: BTreeMap<String, Option<Vec<Vec<TriggerAtom>>>>,
    pub(super) active_components: BTreeSet<(String, String)>,
    pub(super) emitted_component_css: BTreeSet<(String, String)>,
    pub(super) component_dynamic_vars: BTreeMap<(String, String), Vec<(String, String)>>,
    pub(super) instance_stack: Vec<String>,
}

pub(super) fn component_decl_uses_container_query(comp: &ComponentDecl) -> bool {
    comp.variants.iter().any(|v| {
        let triggers = match &v.kind {
            VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                triggers
            }
        };
        triggers.iter().any(|g| {
            g.iter().any(|a| {
                matches!(
                    paperclip::parse_universal_query_atom(a),
                    Some(
                        paperclip::UniversalQuery::ContainerWidth { .. }
                            | paperclip::UniversalQuery::ContainerHeight { .. }
                    )
                )
            })
        })
    })
}

impl<'a> CssLowerCtx<'a> {
    pub(super) fn component_uses_container_query(&self, comp: &ComponentDecl) -> bool {
        component_decl_uses_container_query(comp)
    }

    pub(super) fn element_children_need_container_type(
        &self,
        file: &str,
        owner_comp: &ComponentDecl,
        el: &ElementNode,
    ) -> bool {
        if !self.graph_has_container_queries {
            return false;
        }
        let owner_container_variants: BTreeSet<&str> = owner_comp
            .variants
            .iter()
            .filter_map(|v| match &v.kind {
                VariantKind::Boolean { name, triggers }
                    if triggers.iter().any(|g| {
                        g.iter().any(|a| {
                            matches!(
                                paperclip::parse_universal_query_atom(a),
                                Some(
                                    paperclip::UniversalQuery::ContainerWidth { .. }
                                        | paperclip::UniversalQuery::ContainerHeight { .. }
                                )
                            )
                        })
                    }) =>
                {
                    Some(name.as_str())
                }
                _ => None,
            })
            .collect();

        fn scan_children(
            ctx: &CssLowerCtx<'_>,
            file: &str,
            children: &[ChildNode],
            owner_c_vars: &BTreeSet<&str>,
        ) -> bool {
            for ch in children {
                match ch {
                    ChildNode::Element(cel) => {
                        if !owner_c_vars.is_empty()
                            && cel.styles.iter().any(|s| {
                                s.variant_combos.iter().any(|c| {
                                    c.iter().any(|vn| owner_c_vars.contains(vn.as_str()))
                                })
                            })
                        {
                            return true;
                        }
                        if let Some((_, child_comp)) = ctx
                            .graph
                            .resolve_component(file, cel.namespace.as_deref(), &cel.tag)
                        {
                            if ctx.component_uses_container_query(child_comp) {
                                return true;
                            }
                        }
                        if scan_children(ctx, file, &cel.children, owner_c_vars) {
                            return true;
                        }
                    }
                    ChildNode::Slot { children: sc, .. } | ChildNode::Insert { children: sc, .. } => {
                        if scan_children(ctx, file, sc, owner_c_vars) {
                            return true;
                        }
                    }
                    ChildNode::Text { .. } => {}
                }
            }
            false
        }

        scan_children(self, file, &el.children, &owner_container_variants)
    }

    pub(super) fn effective_target_chain(&self) -> Vec<&str> {
        let mut chain: Vec<&str> = self.target_chain.iter().map(String::as_str).collect();
        for def in ["html", "web"] {
            if !chain.iter().any(|t| t.eq_ignore_ascii_case(def)) {
                chain.push(def);
            }
        }
        chain
    }
    pub(super) fn token_css_var(&self, owner_file: &str, canonical_var: &str) -> String {
        let eff_prefix = self
            .graph
            .effective_token_prefix(owner_file, self.token_prefix);
        format_token_css_var(eff_prefix, canonical_var)
    }

    pub(super) fn base_rule_layer(&self) -> Option<String> {
        // Keep base/variant rules unlayered so they never lose to unlayered host CSS resets
        // (`button { ... }` in `base.css` / `primitives.css`). Instance `override` rules instead
        // repeat their instance scope class (`.{scope}.{scope}.{scope}`) to guarantee higher
        // specificity than kit base + variant + pseudo rules regardless of bundler CSS chunk order.
        None
    }
    pub(super) fn resolve_asset_href(&mut self, from_file: &str, raw_ref: &str) -> Option<String> {
        let resolved = self.asset_resolver.resolve_asset(from_file, raw_ref)?;
        if let Some((out_path, bytes)) = resolved.emitted {
            if self.emitted_asset_paths.insert(out_path.clone()) {
                self.emitted_assets.push((out_path, bytes));
            }
        }
        Some(resolved.href)
    }

    pub(super) fn resolve_expr_assets(&mut self, from_file: &str, expr: &Expr) -> Expr {
        match expr {
            Expr::FunctionCall { name, args } if name == "asset" => {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    let href = self
                        .resolve_asset_href(from_file, raw)
                        .unwrap_or_else(|| raw.to_string());
                    return Expr::FunctionCall {
                        name: "url".to_string(),
                        args: vec![CallArg {
                            name: None,
                            value: Expr::Str(href),
                        }],
                    };
                }
                expr.clone()
            }
            Expr::FunctionCall { name, args } if name.eq_ignore_ascii_case("url") => {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    if let Some(href) = self.resolve_asset_href(from_file, raw) {
                        return Expr::FunctionCall {
                            name: "url".to_string(),
                            args: vec![CallArg {
                                name: None,
                                value: Expr::Str(href),
                            }],
                        };
                    }
                }
                expr.clone()
            }
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_expr_assets(from_file, i))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_expr_assets(from_file, i))
                    .collect(),
            ),
            Expr::Raw(s) => Expr::Raw(self.rewrite_raw_css_urls(from_file, s)),
            other => other.clone(),
        }
    }

    pub(super) fn rewrite_raw_css_urls(&mut self, from_file: &str, raw: &str) -> String {
        if !raw.contains("url(") && !raw.contains("URL(") {
            return raw.to_string();
        }
        let bytes = raw.as_bytes();
        let mut out = String::with_capacity(raw.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes
                .get(i..i + 4)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"url("))
            {
                let mut j = i + 4;
                let mut quote: Option<u8> = None;
                while j < bytes.len() {
                    let b = bytes[j];
                    if let Some(q) = quote {
                        if b == b'\\' && j + 1 < bytes.len() {
                            j += 2;
                            continue;
                        }
                        if b == q {
                            quote = None;
                        }
                    } else if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b')' {
                        break;
                    }
                    j += 1;
                }
                if j < bytes.len() {
                    let inner = raw[i + 4..j]
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'')
                        .trim();
                    if let Some(href) = self.resolve_asset_href(from_file, inner) {
                        out.push_str(&format!("url(\"{}\")", href.replace('"', "\\\"")));
                    } else {
                        out.push_str(&raw[i..=j]);
                    }
                    i = j + 1;
                    continue;
                }
            }
            let ch = raw[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }

    pub(super) fn compile_font_decl(&mut self, owner_file: &str, fdecl: &FontDecl) -> Option<CompiledFont> {
        let mut cfg = FontConfig {
            family: Some(fdecl.family_name()),
            ..FontConfig::default()
        };
        if let Some(url_expr) = fdecl.prop("url").or_else(|| fdecl.prop("stylesheet")) {
            let resolved = self.graph.resolve_expr(owner_file, url_expr);
            if let Some(s) = resolved.as_str_like() {
                cfg.stylesheet = Some(s.to_string());
            }
        }
        if let Some(src_expr) = fdecl.prop("src") {
            let resolved = self.graph.resolve_expr(owner_file, src_expr);
            let raw_src = match &resolved {
                Expr::FunctionCall { name, args } if name == "asset" => args
                    .first()
                    .and_then(|a| a.value.as_str_like())
                    .map(str::to_string),
                other => other.as_str_like().map(str::to_string),
            };
            cfg.src = raw_src;
        }
        if let Some(w) = fdecl.prop("weight") {
            cfg.weight = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, w)));
        }
        if let Some(st) = fdecl.prop("style") {
            cfg.style = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, st)));
        }
        if let Some(d) = fdecl.prop("display") {
            cfg.display = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, d)));
        }
        if let Some(ur) = fdecl
            .prop("unicodeRange")
            .or_else(|| fdecl.prop("unicode_range"))
        {
            cfg.unicode_range = Some(expr_to_plain_text(&self.graph.resolve_expr(owner_file, ur)));
        }
        self.compile_font_config(owner_file, &cfg)
    }

    pub(super) fn compile_font_config(&mut self, from_file: &str, cfg: &FontConfig) -> Option<CompiledFont> {
        if let Some(ref sheet) = cfg.stylesheet {
            let trimmed = sheet.trim();
            if !trimmed.is_empty() && cfg.src.is_none() {
                return Some(CompiledFont {
                    stylesheet: Some(trimmed.to_string()),
                    family: cfg.family.clone(),
                    src: None,
                    format: None,
                    weight: cfg.weight.clone(),
                    style: cfg.style.clone(),
                    display: cfg.display.clone(),
                    unicode_range: cfg.unicode_range.clone(),
                    css_rule: None,
                });
            }
        }
        let raw_src = cfg.src.as_deref()?.trim();
        if raw_src.is_empty() {
            return None;
        }
        let family = cfg
            .family
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                std::path::Path::new(raw_src)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("CustomFont")
                    .to_string()
            });
        let format_hint = css_font_format(raw_src).map(str::to_string);
        let href = self
            .resolve_asset_href(from_file, raw_src)
            .unwrap_or_else(|| raw_src.to_string());
        let display = cfg
            .display
            .clone()
            .unwrap_or_else(|| "swap".to_string());

        let mut rule = String::new();
        rule.push_str("@font-face {\n");
        rule.push_str(&format!(
            "  font-family: \"{}\";\n",
            family.replace('"', "\\\"")
        ));
        if let Some(ref fmt) = format_hint {
            rule.push_str(&format!(
                "  src: url(\"{}\") format(\"{fmt}\");\n",
                href.replace('"', "\\\"")
            ));
        } else {
            rule.push_str(&format!("  src: url(\"{}\");\n", href.replace('"', "\\\"")));
        }
        if let Some(ref w) = cfg.weight {
            rule.push_str(&format!("  font-weight: {w};\n"));
        }
        if let Some(ref st) = cfg.style {
            rule.push_str(&format!("  font-style: {st};\n"));
        }
        rule.push_str(&format!("  font-display: {display};\n"));
        if let Some(ref ur) = cfg.unicode_range {
            rule.push_str(&format!("  unicode-range: {ur};\n"));
        }
        rule.push('}');

        Some(CompiledFont {
            stylesheet: cfg.stylesheet.clone(),
            family: Some(family),
            src: Some(href),
            format: format_hint,
            weight: cfg.weight.clone(),
            style: cfg.style.clone(),
            display: Some(display),
            unicode_range: cfg.unicode_range.clone(),
            css_rule: Some(rule),
        })
    }
}

pub(super) fn extract_lowered_script(graph: &PcGraph, file: &str, decl: &ScriptDecl) -> Option<LoweredScript> {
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
pub(super) fn extract_reveal_rule_from_doc(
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
pub(super) fn is_host_widget_component(graph: &PcGraph, file: &str, comp: &ComponentDecl) -> bool {
    comp.render.is_none()
        && extract_external_react_binding(graph, file, comp).is_none()
        && (!comp.all_props().is_empty() || !comp.signals.is_empty())
}

/// `script(target: "react" | "tsx" | "", src: "...", name: "...", ...)` declaration.
pub(super) fn extract_external_react_binding(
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
pub(super) fn extract_react_icon_symbol(expr: &Expr) -> Option<(String, String)> {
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

pub(super) fn match_component_prop_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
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

pub(super) fn match_component_bool_variant_name(owner_comp: &ComponentDecl, expr: &Expr) -> Option<String> {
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

pub(super) fn match_component_exclusive_variant_name(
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

pub(super) fn lookup_component_prop_default<'a>(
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
pub(super) fn match_component_prop_path(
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

pub(super) fn ns_has_public_types(ns: &NamespaceDecl) -> bool {
    ns.types.iter().any(|t| t.is_public)
        || ns
            .namespaces
            .iter()
            .any(|c| c.is_public && ns_has_public_types(c))
}

pub(super) fn collect_doc_type_namespaces(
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

pub(super) fn format_prop_css_value(expr: &Expr) -> String {
    match expr {
        Expr::Map(_) => format_css_value(expr),
        other => expr_to_plain_text(other),
    }
}

pub(super) fn flatten_map_prop_strings(prefix: &str, expr: &Expr, out: &mut BTreeMap<String, String>) {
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
pub(super) fn resolve_expr_preserving_token_vars(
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

pub(super) fn css_format_kind_for_prop_path(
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

pub(super) fn css_format_kind_for_type_path(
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

pub(super) fn style_block_prop_trigger_guard(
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

impl<'a> CssLowerCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_element(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        el: &ElementNode,
        root_class: &str,
        emit_base_css: bool,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, (Option<String>, Vec<HtmlNode>)>,
        incoming_overrides: &[IncomingOverride],
    ) -> HtmlNode {
        // Check if `el` instantiates another component in the graph (HTML OR cross-target!)
        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            let target_kind = self
                .graph
                .documents
                .get(&target_file)
                .map(|d| d.effective_target())
                .unwrap_or("html");

            // Cross-target mount (any non-html target component mounted inside `html`)
            if target_kind != "html" && target_kind != "any" {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let mount_class = scoped_class(&owner_comp.name, &target_comp.name, &el.id);
                for st in &el.styles {
                    self.emit_style_rule(file, owner_comp, root_class, &mount_class, None, st);
                }
                let mut bool_variants: BTreeSet<String> = BTreeSet::new();
                let mut exclusive_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
                let mut exclusive_states: BTreeSet<String> = BTreeSet::new();
                for v in &target_comp.variants {
                    match &v.kind {
                        VariantKind::Boolean { name, .. } => {
                            bool_variants.insert(name.clone());
                        }
                        VariantKind::Exclusive { group, states, .. } => {
                            exclusive_groups.insert(group.clone(), states.clone());
                            for st in states {
                                exclusive_states.insert(st.clone());
                            }
                        }
                    }
                }

                // Enclosing HTML component props (so `flow: flow` lowers as `BindingSource::HostProp`
                // instead of being stringified into the literal `"flow"`).
                let mut owner_prop_defaults: BTreeMap<String, Value> = BTreeMap::new();
                for (ns, p) in owner_comp.all_props() {
                    let fallback = p
                        .default
                        .as_ref()
                        .map(|d| expr_to_json_value(&self.graph.resolve_expr(file, d)))
                        .unwrap_or(Value::Null);
                    owner_prop_defaults.insert(p.name.clone(), fallback.clone());
                    if let Some(ns_name) = ns {
                        owner_prop_defaults.insert(format!("{ns_name}.{}", p.name), fallback);
                    }
                }

                let mut params = Map::new();
                let mut bindings = BTreeMap::new();
                let mut pins = BTreeMap::new();
                let mut variants = BTreeMap::new();
                for (k, v) in &el.args {
                    let resolved = self.graph.resolve_expr(file, v);
                    if bool_variants.contains(k) || exclusive_states.contains(k) {
                        // Strict boolean literal pin only — never coerce a non-bool expr to `true`!
                        if let Expr::Bool(b) = resolved {
                            pins.insert(k.clone(), VariantPin::On { active: b });
                            variants.insert(k.clone(), b);
                        }
                    } else if let Some(allowed_states) = exclusive_groups.get(k) {
                        if let Some(state_str) = resolved.as_str_like() {
                            if allowed_states.iter().any(|s| s == state_str) {
                                pins.insert(
                                    k.clone(),
                                    VariantPin::State {
                                        state: state_str.to_string(),
                                    },
                                );
                                variants.insert(state_str.to_string(), true);
                            }
                        }
                    } else {
                        // 1. Host component prop binding? (Bare single ident parses as Keyword or Reference)
                        let host_prop_ref = match v {
                            Expr::Keyword(name) => {
                                let rp = RefPath {
                                    segments: vec![name.clone()],
                                };
                                if owner_prop_defaults.contains_key(name)
                                    && self.graph.resolve_token_canonical(file, &rp).is_none()
                                {
                                    Some(name.clone())
                                } else {
                                    None
                                }
                            }
                            Expr::Reference(rp) if rp.segments.len() == 1 => {
                                let name = &rp.segments[0];
                                if owner_prop_defaults.contains_key(name)
                                    && self.graph.resolve_token_canonical(file, rp).is_none()
                                {
                                    Some(name.clone())
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        };
                        if let Some(prop_name) = host_prop_ref {
                            let fallback = if let Some(override_str) = prop_bindings.get(&prop_name) {
                                if let Some(typed_def) = owner_prop_defaults.get(&prop_name) {
                                    // Preserve typed JSON value when prop_bindings just carries the default string
                                    let def_str = match typed_def {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    };
                                    if override_str == &def_str {
                                        typed_def.clone()
                                    } else {
                                        serde_json::from_str::<Value>(override_str)
                                            .unwrap_or_else(|_| Value::String(override_str.clone()))
                                    }
                                } else {
                                    serde_json::from_str::<Value>(override_str)
                                        .unwrap_or_else(|_| Value::String(override_str.clone()))
                                }
                            } else {
                                owner_prop_defaults
                                    .get(&prop_name)
                                    .cloned()
                                    .unwrap_or(Value::Null)
                            };
                            params.insert(k.clone(), fallback.clone());
                            // Only emit `HostProp` when lowering the root component itself. Inside
                            // an expanded child instance (`!instance_stack.is_empty()`), the child's
                            // prop is already bound to a concrete value — emitting `HostProp` would
                            // reference a non-existent `props.<childProp>` on the enclosing parent!
                            if self.instance_stack.is_empty() {
                                bindings.insert(
                                    k.clone(),
                                    BindingSource::HostProp {
                                        prop: prop_name,
                                        fallback,
                                    },
                                );
                            } else {
                                bindings.insert(
                                    k.clone(),
                                    BindingSource::Literal { value: fallback },
                                );
                            }
                            continue;
                        }

                        // 2. Shared canonical token reference (`var(theme.ink)` or `theme.ink`)?
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved_val = expr_to_json_value(&resolved);
                        params.insert(k.clone(), resolved_val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: resolved_val,
                                },
                            );
                        } else {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Literal {
                                    value: resolved_val,
                                },
                            );
                        }
                    }
                }

                if !el.overrides.is_empty() {
                    let resolved_ov = paperclip::resolve_instance_overrides(
                        self.graph,
                        &target_file,
                        target_comp,
                        &el.overrides,
                    );
                    if !resolved_ov.root_variants.is_empty() {
                        let acts = paperclip::resolve_variant_activations(
                            target_comp,
                            &resolved_ov.root_variants,
                        );
                        for (vn, is_on) in acts.bool_variants {
                            variants.insert(vn, is_on);
                        }
                        for (grp, st) in acts.exclusive_variants {
                            let val = Value::String(st.clone());
                            params.insert(grp.clone(), val.clone());
                            bindings.insert(grp, BindingSource::Literal { value: val });
                            variants.insert(st, true);
                        }
                    }
                    let root_field = target_comp
                        .render
                        .as_ref()
                        .and_then(|r| r.name.as_deref());
                    let mut apply_mount_override = |k: &str, v: &Expr| {
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved = self.graph.resolve_expr(file, v);
                        let resolved_val = expr_to_json_value(&resolved);
                        params.insert(k.to_string(), resolved_val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.to_string(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: resolved_val,
                                },
                            );
                        } else {
                            bindings.insert(
                                k.to_string(),
                                BindingSource::Literal {
                                    value: resolved_val,
                                },
                            );
                        }
                    };
                    if let Some(rf) = root_field {
                        if let Some(rov) = resolved_ov.elements.get(rf) {
                            for (k, v) in &rov.attrs {
                                apply_mount_override(k, v);
                            }
                            for sb in &rov.styles {
                                if sb.variant_combos.is_empty() {
                                    for (k, v) in self.graph.flatten_style_block(file, sb) {
                                        apply_mount_override(&k, &v);
                                    }
                                }
                            }
                        }
                    }
                }

                let mut children = Vec::new();
                for ch in &el.children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        ch,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut children,
                    );
                }

                return HtmlNode::MountedTarget {
                    virt_id,
                    source_id: el.id.clone(),
                    target: target_kind.to_string(),
                    component_name: target_comp.name.clone(),
                    source_file: target_file,
                    class_name: mount_class,
                    params,
                    bindings,
                    pins,
                    variants,
                    children,
                };
            }

            if let Some(ref target_render) = target_comp.render {
                let comp_key = (target_file.clone(), target_comp.name.clone());
                if self.active_components.len() >= MAX_EXPANSION_DEPTH
                    || !self.active_components.insert(comp_key.clone())
                {
                    return HtmlNode::Element {
                        source_id: el.id.clone(),
                        virt_id: make_virt_id(&el.id, &self.instance_stack),
                        source_file: Some(file.to_string()),
                        instance_path: self.instance_stack.clone(),
                        component_ref: Some(ComponentRefMeta {
                            file: target_file,
                            name: target_comp.name.clone(),
                        }),
                        tag: "div".to_string(),
                        class_name: scoped_class(&owner_comp.name, &target_comp.name, &el.id),
                        name: None,
                        attrs: BTreeMap::from([(
                            "data-pc-cycle".to_string(),
                            target_comp.name.clone(),
                        )]),
                        attr_props: BTreeMap::new(),
                        react_instance: None,
                        children: Vec::new(),
                    };
                }
                let mut child_props = BTreeMap::new();
                let mut child_expr_props = BTreeMap::new();
                for (ns, p) in target_comp.all_props() {
                    if let Some(ref def) = p.default {
                        let resolved = self.graph.resolve_expr(&target_file, def);
                        child_expr_props.insert(p.name.clone(), resolved.clone());
                        let val_str = format_prop_css_value(&resolved);
                        child_props.insert(p.name.clone(), val_str.clone());
                        flatten_map_prop_strings(&p.name, &resolved, &mut child_props);
                        if let Some(ns_name) = ns {
                            child_props.insert(format!("{ns_name}.{}", p.name), val_str);
                        }
                    }
                }
                for (k, v) in &el.args {
                    if let Some(pname) = match_component_prop_name(owner_comp, v) {
                        if let Some(bound_val) = prop_bindings.get(&pname) {
                            let typed_expr = lookup_component_prop_default(owner_comp, &pname)
                                .map(|d| self.graph.resolve_expr(file, d))
                                .filter(|resolved| format_prop_css_value(resolved) == *bound_val)
                                .unwrap_or_else(|| Expr::Str(bound_val.clone()));
                            child_expr_props.insert(k.clone(), typed_expr);
                            child_props.insert(k.clone(), bound_val.clone());
                        }
                        // If the parent prop has no binding/default, leave target's default intact.
                        continue;
                    }
                    if match_component_bool_variant_name(owner_comp, v).is_some() {
                        continue;
                    }
                    if let Some((_, initial)) = match_component_exclusive_variant_name(owner_comp, v)
                    {
                        child_expr_props.insert(k.clone(), Expr::Str(initial.clone()));
                        child_props.insert(k.clone(), initial);
                        continue;
                    }
                    let resolved = self.graph.resolve_expr(file, v);
                    child_expr_props.insert(k.clone(), resolved.clone());
                    child_props.insert(k.clone(), format_prop_css_value(&resolved));
                    flatten_map_prop_strings(k, &resolved, &mut child_props);
                }

                let mut child_slots: BTreeMap<String, (Option<String>, Vec<HtmlNode>)> =
                    BTreeMap::new();
                let mut explicit_empty_slots: BTreeSet<String> = BTreeSet::new();
                let mut default_children = Vec::new();
                for ch in &el.children {
                    match ch {
                        ChildNode::Insert {
                            id, name, children, ..
                        } => {
                            let mut lowered = Vec::new();
                            for c in children {
                                self.lower_child_into(
                                    file,
                                    owner_comp,
                                    c,
                                    root_class,
                                    emit_base_css,
                                    prop_bindings,
                                    slot_inserts,
                                    &[],
                                    &mut lowered,
                                );
                            }
                            if lowered.is_empty() && name != "children" {
                                explicit_empty_slots.insert(name.clone());
                            }
                            child_slots.insert(name.clone(), (Some(id.clone()), lowered));
                        }
                        other => {
                            self.lower_child_into(
                                file,
                                owner_comp,
                                other,
                                root_class,
                                emit_base_css,
                                prop_bindings,
                                slot_inserts,
                                &[],
                                &mut default_children,
                            );
                        }
                    }
                }
                if !default_children.is_empty() && !child_slots.contains_key("children") {
                    child_slots.insert("children".to_string(), (None, default_children));
                }

                // Instance-specific scope class guarantees `override` NEVER leaks across sibling instances!
                let base_target_root =
                    scoped_class(&target_comp.name, &target_render.tag, &target_render.id);
                let inst_scope = format!("_pc_inst_{}", sanitize_ident(&el.id));

                let mut child_overrides: Vec<IncomingOverride> = el
                    .overrides
                    .iter()
                    .map(|ov| IncomingOverride {
                        path: ov.path.clone(),
                        styles: ov.styles.clone(),
                        attrs: ov.attrs.clone(),
                        variants: ov.variants.clone(),
                        text: ov.text.clone(),
                        scope_class: inst_scope.clone(),
                        source_file: file.to_string(),
                    })
                    .collect();
                // Forward matching caller `incoming_overrides` targeting this nested component instance
                // (e.g. `override badge { variant active; style { ... } }` or `override badge.label { ... }`).
                let mut instance_override_variants: Vec<String> = Vec::new();
                for ov in incoming_overrides {
                    if ov.path.is_empty() {
                        for vname in &ov.variants {
                            if !instance_override_variants.contains(vname) {
                                instance_override_variants.push(vname.clone());
                            }
                        }
                        let mut forwarded = ov.clone();
                        forwarded.variants.clear();
                        child_overrides.push(forwarded);
                    } else if el.name.as_deref() == Some(ov.path[0].as_str()) {
                        if ov.path.len() == 1 {
                            for vname in &ov.variants {
                                if !instance_override_variants.contains(vname) {
                                    instance_override_variants.push(vname.clone());
                                }
                            }
                            let mut targeted = ov.clone();
                            targeted.path = Vec::new();
                            targeted.variants.clear();
                            child_overrides.push(targeted);
                        } else {
                            let mut next = ov.clone();
                            next.path = ov.path[1..].to_vec();
                            child_overrides.push(next);
                        }
                    } else {
                        child_overrides.push(ov.clone());
                    }
                }
                if !el.styles.is_empty() {
                    child_overrides.push(IncomingOverride {
                        path: Vec::new(),
                        styles: el.styles.clone(),
                        attrs: Vec::new(),
                        variants: Vec::new(),
                        text: None,
                        scope_class: inst_scope.clone(),
                        source_file: file.to_string(),
                    });
                }

                // Emit the target component's base CSS rules at most once per compiled graph.
                // In multi-file React/CSS builds (`emit_imported_component_css == false`),
                // imported components own their own `.pc.css` so consumers only emit overrides!
                let emit_this_target =
                    self.emit_imported_component_css || target_file == self.graph.entry;
                let need_target_base_css =
                    emit_this_target && self.emitted_component_css.insert(comp_key.clone());
                let saved_dynamic_vars = std::mem::take(&mut self.current_dynamic_vars);
                let saved_dynamic_formats = std::mem::take(&mut self.current_dynamic_var_formats);
                let saved_dynamic_guards = std::mem::take(&mut self.current_dynamic_var_guards);
                // Legacy Paperclip provenance invariant:
                // Slotted `insert` children above were lowered with `caller_stack` (preserving caller provenance),
                // and NOW we push `el.id` before lowering `target_render` so every expanded shadow descendant
                // receives a globally unique `virt_id = "<inst1>.<inst2>.<leafId>"` and `instance_path`.
                let caller_stack = self.instance_stack.clone();
                self.instance_stack.push(el.id.clone());
                let mut node = self.lower_element(
                    &target_file,
                    target_comp,
                    target_render,
                    &base_target_root,
                    need_target_base_css,
                    &child_props,
                    &child_slots,
                    &child_overrides,
                );
                self.instance_stack.pop();
                if need_target_base_css {
                    self.emit_component_transitions(&target_file, target_comp, &base_target_root);
                    self.emit_component_blends(&target_file, target_comp, &base_target_root);
                    let child_dyn: Vec<(String, String)> =
                        std::mem::take(&mut self.current_dynamic_vars)
                            .into_iter()
                            .collect();
                    self.component_dynamic_vars
                        .insert(comp_key.clone(), child_dyn);
                }
                self.current_dynamic_vars = saved_dynamic_vars;
                self.current_dynamic_var_formats = saved_dynamic_formats;
                self.current_dynamic_var_guards = saved_dynamic_guards;
                self.active_components.remove(&comp_key);
                // Attach instance provenance (caller `source_id`, `virt_id`, `source_file`, `instance_path`,
                // `component_ref`), scope class, explicit boolean & exclusive variant classes, dynamic CSS vars,
                // and React component call metadata for TSX codegen.
                if let HtmlNode::Element {
                    ref mut source_id,
                    ref mut virt_id,
                    ref mut source_file,
                    ref mut instance_path,
                    ref mut component_ref,
                    ref mut class_name,
                    ref mut attrs,
                    ref mut react_instance,
                    ..
                } = node
                {
                    *source_id = el.id.clone();
                    *virt_id = make_virt_id(&el.id, &caller_stack);
                    *source_file = Some(file.to_string());
                    *instance_path = caller_stack;
                    *component_ref = Some(ComponentRefMeta {
                        file: target_file.clone(),
                        name: target_comp.name.clone(),
                    });
                    let mut extra = vec![inst_scope.clone()];
                    for vname in &instance_override_variants {
                        let cls = format!("v-{}", sanitize_ident(vname));
                        if !extra.contains(&cls) {
                            extra.push(cls);
                        }
                    }
                    let mut bool_variants = BTreeMap::new();
                    for v in &target_comp.variants {
                        match &v.kind {
                            VariantKind::Boolean { name, triggers } => {
                                if paperclip::is_prop_derived_variant(target_comp, v) {
                                    if paperclip::eval_prop_triggers(
                                        self.graph,
                                        &target_file,
                                        triggers,
                                        &child_expr_props,
                                    ) {
                                        extra.push(format!("v-{}", sanitize_ident(name)));
                                    }
                                } else if let Some((_, val)) = el.args.iter().find(|(k, _)| k == name) {
                                    if let Some(pname) = match_component_prop_name(owner_comp, val) {
                                        let is_on = prop_bindings
                                            .get(&pname)
                                            .map(|s| s == "true")
                                            .unwrap_or(false);
                                        if is_on {
                                            extra.push(format!("v-{}", sanitize_ident(name)));
                                        }
                                        // Leave out of `bool_variants` so `prop_args` forwards it dynamically in React!
                                    } else if match_component_bool_variant_name(owner_comp, val).is_some() {
                                        // Forward parent boolean variant dynamically via `prop_args`.
                                    } else {
                                        let is_on = matches!(
                                            self.graph.resolve_expr(file, val),
                                            Expr::Bool(true)
                                        );
                                        bool_variants.insert(name.clone(), is_on);
                                        if is_on {
                                            extra.push(format!("v-{}", sanitize_ident(name)));
                                        }
                                    }
                                }
                            }
                            VariantKind::Exclusive { group, states, .. } => {
                                if let Some((_, val)) = el.args.iter().find(|(k, _)| k == group) {
                                    let resolved = self.graph.resolve_expr(file, val);
                                    let chosen = expr_to_plain_text(&resolved);
                                    if states.iter().any(|s| s == &chosen) {
                                        extra.push(format!("v-{}", sanitize_ident(&chosen)));
                                    }
                                }
                                for st in states {
                                    if let Some((_, val)) = el.args.iter().find(|(k, _)| k == st) {
                                        if matches!(
                                            self.graph.resolve_expr(file, val),
                                            Expr::Bool(true)
                                        ) {
                                            extra.push(format!("v-{}", sanitize_ident(st)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    class_name.push(' ');
                    class_name.push_str(&extra.join(" "));

                    // Propagate dynamic `--pc-*` CSS vars from instance props onto the live canvas element
                    if let Some(dyn_vars) = self.component_dynamic_vars.get(&comp_key) {
                        let mut style_parts = Vec::new();
                        if let Some(existing) = attrs.get("style") {
                            if !existing.trim().is_empty() {
                                style_parts.push(existing.trim().trim_end_matches(';').to_string());
                            }
                        }
                        for (prop_name, css_var) in dyn_vars {
                            if let Some(val) = child_props.get(prop_name) {
                                style_parts.push(format!("{css_var}: {val}"));
                            }
                        }
                        if !style_parts.is_empty() {
                            attrs.insert("style".to_string(), style_parts.join("; "));
                        }
                    }

                    if !self.preview_mode {
                    let import_namespace = if target_file == self.graph.entry {
                        None
                    } else {
                        self.graph.documents.get(&self.graph.entry).and_then(|entry_doc| {
                            entry_doc.imports.iter().find_map(|imp| {
                                let resolved_imp =
                                    self.graph.resolve_import_path(&self.graph.entry, imp);
                                (resolved_imp == target_file).then(|| imp.namespace.clone())
                            })
                        })
                    };

                    if target_file == self.graph.entry || import_namespace.is_some() {
                        let mut static_args = BTreeMap::new();
                        let mut static_expr_args = BTreeMap::new();
                        let mut prop_args = BTreeMap::new();
                        for (k, v) in &el.args {
                            if bool_variants.contains_key(k) {
                                continue;
                            }
                            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                                prop_args.insert(k.clone(), pname.clone());
                                if let Some(def) = lookup_component_prop_default(owner_comp, &pname)
                                {
                                    let resolved = self.graph.resolve_expr(file, def);
                                    static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                                    let resolved_ts = resolve_expr_preserving_token_vars(
                                        self.graph,
                                        file,
                                        def,
                                        self.token_prefix,
                                    );
                                    static_expr_args.insert(k.clone(), resolved_ts);
                                }
                                continue;
                            }
                            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                                prop_args.insert(k.clone(), vname);
                                continue;
                            }
                            if let Some((group, initial)) =
                                match_component_exclusive_variant_name(owner_comp, v)
                            {
                                prop_args.insert(k.clone(), group);
                                static_args.insert(k.clone(), initial.clone());
                                static_expr_args.insert(k.clone(), Expr::Str(initial));
                                continue;
                            }
                            let resolved = self.graph.resolve_expr(file, v);
                            static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                            let resolved_ts = resolve_expr_preserving_token_vars(
                                self.graph,
                                file,
                                v,
                                self.token_prefix,
                            );
                            static_expr_args.insert(k.clone(), resolved_ts);
                        }
                        let resolved_ov = paperclip::resolve_instance_overrides(
                            self.graph,
                            &target_file,
                            target_comp,
                            &el.overrides,
                        );
                        // Root-level `override root { variant ... }` activates variants on the call itself.
                        if !resolved_ov.root_variants.is_empty() {
                            let root_acts = paperclip::resolve_variant_activations(
                                target_comp,
                                &resolved_ov.root_variants,
                            );
                            for (vn, on) in root_acts.bool_variants {
                                bool_variants.insert(vn, on);
                            }
                            for (grp, st) in root_acts.exclusive_variants {
                                static_args.insert(grp.clone(), st.clone());
                                static_expr_args.insert(grp, Expr::Str(st));
                            }
                        }
                        let part_overrides = build_react_part_overrides(
                            self.graph,
                            file,
                            self.token_prefix,
                            &resolved_ov,
                        );
                        *react_instance = Some(ReactComponentCall {
                            component_name: target_comp.name.clone(),
                            import_namespace,
                            scope_class: inst_scope,
                            instance_name: el.name.clone(),
                            static_args,
                            static_expr_args,
                            prop_args,
                            bool_variants,
                            slots: child_slots
                                .into_iter()
                                .map(|(k, (_, nodes))| (k, nodes))
                                .collect(),
                            explicit_empty_slots,
                            part_overrides,
                            external_script: None,
                            external_symbol_args: BTreeMap::new(),
                            signal_forwards: el.signals.clone(),
                        });
                    }
                    }
                }
                return node;
            } else if let Some(mut ext_binding) =
                extract_external_react_binding(self.graph, &target_file, target_comp)
            {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let inst_scope = format!("_pc_inst_{}", sanitize_ident(&el.id));
                let has_outer_styles = !el.styles.is_empty();
                ext_binding.has_outer_styles = has_outer_styles;
                if emit_base_css {
                    for st in &el.styles {
                        self.emit_style_rule(file, owner_comp, root_class, &inst_scope, None, st);
                    }
                }

                let mut static_args = BTreeMap::new();
                let mut static_expr_args = BTreeMap::new();
                let mut prop_args = BTreeMap::new();
                let mut bool_variants = BTreeMap::new();
                let mut external_symbol_args = BTreeMap::new();

                if !self.preview_mode {
                    let target_bool_variants: BTreeSet<String> = target_comp
                        .variants
                        .iter()
                        .filter_map(|v| match &v.kind {
                            VariantKind::Boolean { name, .. } => Some(name.clone()),
                            _ => None,
                        })
                        .collect();

                    for (k, v) in &el.args {
                        if target_bool_variants.contains(k) {
                            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                                prop_args.insert(k.clone(), pname);
                                continue;
                            }
                            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                                prop_args.insert(k.clone(), vname);
                                continue;
                            }
                            let is_on = matches!(self.graph.resolve_expr(file, v), Expr::Bool(true));
                            bool_variants.insert(k.clone(), is_on);
                            continue;
                        }
                        if let Some(pname) = match_component_prop_name(owner_comp, v) {
                            prop_args.insert(k.clone(), pname.clone());
                            if let Some(def) = lookup_component_prop_default(owner_comp, &pname) {
                                let resolved = self.graph.resolve_expr(file, def);
                                static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                                let resolved_ts = resolve_expr_preserving_token_vars(
                                    self.graph,
                                    file,
                                    def,
                                    self.token_prefix,
                                );
                                static_expr_args.insert(k.clone(), resolved_ts);
                            }
                            continue;
                        }
                        if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                            prop_args.insert(k.clone(), vname);
                            continue;
                        }
                        if let Some((group, initial)) =
                            match_component_exclusive_variant_name(owner_comp, v)
                        {
                            prop_args.insert(k.clone(), group);
                            static_args.insert(k.clone(), initial.clone());
                            static_expr_args.insert(k.clone(), Expr::Str(initial));
                            continue;
                        }
                        let resolved = self.graph.resolve_expr(file, v);
                        if let Some((sym_pkg, sym_name)) = extract_react_icon_symbol(&resolved) {
                            external_symbol_args.insert(k.clone(), (sym_pkg, sym_name));
                            continue;
                        }
                        static_args.insert(k.clone(), expr_to_plain_text(&resolved));
                        let resolved_ts = resolve_expr_preserving_token_vars(
                            self.graph,
                            file,
                            v,
                            self.token_prefix,
                        );
                        static_expr_args.insert(k.clone(), resolved_ts);
                    }
                }

                let mut child_slots: BTreeMap<String, Vec<HtmlNode>> = BTreeMap::new();
                let mut explicit_empty_slots: BTreeSet<String> = BTreeSet::new();
                let mut default_children = Vec::new();
                let mut placeholder_children = Vec::new();
                for ch in &el.children {
                    match ch {
                        ChildNode::Insert { name, children, .. } => {
                            let mut lowered = Vec::new();
                            for c in children {
                                self.lower_child_into(
                                    file,
                                    owner_comp,
                                    c,
                                    root_class,
                                    emit_base_css,
                                    prop_bindings,
                                    slot_inserts,
                                    &[],
                                    &mut lowered,
                                );
                            }
                            if self.preview_mode {
                                placeholder_children.extend(lowered);
                            } else {
                                if lowered.is_empty() && name != "children" {
                                    explicit_empty_slots.insert(name.clone());
                                }
                                placeholder_children.extend(lowered.clone());
                                child_slots.insert(name.clone(), lowered);
                            }
                        }
                        other => {
                            self.lower_child_into(
                                file,
                                owner_comp,
                                other,
                                root_class,
                                emit_base_css,
                                prop_bindings,
                                slot_inserts,
                                &[],
                                &mut default_children,
                            );
                        }
                    }
                }
                if !default_children.is_empty() && !child_slots.contains_key("children") {
                    if self.preview_mode {
                        placeholder_children.extend(default_children);
                    } else {
                        placeholder_children.extend(default_children.clone());
                        child_slots.insert("children".to_string(), default_children);
                    }
                }

                let mut placeholder_attrs = BTreeMap::new();
                placeholder_attrs.insert("data-pc-external".to_string(), target_comp.name.clone());
                placeholder_attrs.insert("data-pc-external-src".to_string(), ext_binding.src.clone());

                return HtmlNode::Element {
                    source_id: el.id.clone(),
                    virt_id,
                    source_file: Some(file.to_string()),
                    instance_path: self.instance_stack.clone(),
                    component_ref: Some(ComponentRefMeta {
                        file: target_file,
                        name: target_comp.name.clone(),
                    }),
                    tag: "div".to_string(),
                    class_name: inst_scope.clone(),
                    name: el.name.clone(),
                    attrs: placeholder_attrs,
                    attr_props: BTreeMap::new(),
                    react_instance: if self.preview_mode {
                        None
                    } else {
                        Some(ReactComponentCall {
                            component_name: target_comp.name.clone(),
                            import_namespace: None,
                            scope_class: inst_scope,
                            instance_name: el.name.clone(),
                            static_args,
                            static_expr_args,
                            prop_args,
                            bool_variants,
                            slots: child_slots,
                            explicit_empty_slots,
                            part_overrides: BTreeMap::new(),
                            external_script: Some(ext_binding),
                            external_symbol_args,
                            signal_forwards: el.signals.clone(),
                        })
                    },
                    children: placeholder_children,
                };
            } else if is_host_widget_component(self.graph, &target_file, target_comp) {
                let virt_id = make_virt_id(&el.id, &self.instance_stack);
                let mount_class = scoped_class(&owner_comp.name, &target_comp.name, &el.id);
                if emit_base_css {
                    for st in &el.styles {
                        self.emit_style_rule(file, owner_comp, root_class, &mount_class, None, st);
                    }
                }
                let mut params = Map::new();
                let mut bindings = BTreeMap::new();
                for (_, p) in target_comp.all_props() {
                    if let Some(ref def) = p.default {
                        let resolved = self.graph.resolve_expr(&target_file, def);
                        let val = expr_to_json_value(&resolved);
                        params.insert(p.name.clone(), val.clone());
                        bindings.insert(p.name.clone(), BindingSource::Literal { value: val });
                    }
                }
                for (k, v) in &el.args {
                    if let Some(pname) = match_component_prop_name(owner_comp, v) {
                        let fallback = lookup_component_prop_default(owner_comp, &pname)
                            .map(|d| expr_to_json_value(&self.graph.resolve_expr(file, d)))
                            .unwrap_or(Value::Null);
                        params.insert(k.clone(), fallback.clone());
                        bindings.insert(
                            k.clone(),
                            BindingSource::HostProp {
                                prop: pname,
                                fallback,
                            },
                        );
                    } else {
                        let token_ref = match v {
                            Expr::Var(rp) | Expr::Reference(rp) => {
                                self.graph.resolve_token_canonical(file, rp).map(|(_, id, _)| id)
                            }
                            _ => None,
                        };
                        let resolved = self.graph.resolve_expr(file, v);
                        let val = expr_to_json_value(&resolved);
                        params.insert(k.clone(), val.clone());
                        if let Some(canonical_id) = token_ref {
                            bindings.insert(
                                k.clone(),
                                BindingSource::Token {
                                    id: canonical_id,
                                    fallback: val,
                                },
                            );
                        } else {
                            bindings.insert(k.clone(), BindingSource::Literal { value: val });
                        }
                    }
                }
                let mut children = Vec::new();
                for ch in &el.children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        ch,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut children,
                    );
                }
                return HtmlNode::MountedTarget {
                    virt_id,
                    source_id: el.id.clone(),
                    target: "host".to_string(),
                    component_name: target_comp.name.clone(),
                    source_file: target_file,
                    class_name: mount_class,
                    params,
                    bindings,
                    pins: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    children,
                };
            }
        }

        let class_name = if el.id == owner_comp.render.as_ref().map(|r| r.id.as_str()).unwrap_or("")
        {
            root_class.to_string()
        } else {
            scoped_class(&owner_comp.name, &el.tag, &el.id)
        };

        // Emit explicit styles on this element (skip duplicating base rules when rendering a secondary instance)
        if emit_base_css {
            for style in &el.styles {
                self.emit_style_rule(file, owner_comp, root_class, &class_name, None, style);
            }
            // Auto-emit `container-type: inline-size` on any container whose descendants (or invoked
            // child components) use universal `container.*` queries, unless already declared!
            if self.element_children_need_container_type(file, owner_comp, el)
                && !el.styles.iter().any(|s| {
                    s.declarations.iter().any(|d| {
                        matches!(
                            canonical_css_prop(&d.name).as_str(),
                            "container-type" | "container"
                        )
                    })
                })
            {
                self.rules.push(CssRule {
                    selector: format!(".{class_name}"),
                    layer: if self.emit_imported_component_css {
                        None
                    } else {
                        Some("pc.base".to_string())
                    },
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: vec![("container-type".to_string(), "inline-size".to_string())],
                });
            }
            // Emit ambient & `style global` blocks authored directly inside direct `slot` children
            for child in &el.children {
                if let ChildNode::Slot { styles, .. } = child {
                    for slot_style in styles {
                        self.emit_style_rule(
                            file,
                            owner_comp,
                            root_class,
                            &class_name,
                            None,
                            slot_style,
                        );
                    }
                }
            }
        }

        // Apply any incoming instance-scoped overrides targeting this element
        let mut child_overrides = Vec::new();
        let mut override_attrs = Vec::new();
        let mut override_variants: Vec<String> = Vec::new();
        let mut override_text = None;
        for ov in incoming_overrides {
            if ov.path.is_empty() {
                for style in &ov.styles {
                    self.emit_style_rule(
                        &ov.source_file,
                        owner_comp,
                        root_class,
                        &class_name,
                        Some(&ov.scope_class),
                        style,
                    );
                }
                override_attrs.extend(ov.attrs.clone());
                for vname in &ov.variants {
                    if !override_variants.contains(vname) {
                        override_variants.push(vname.clone());
                    }
                }
                if ov.text.is_some() {
                    override_text = ov.text.clone();
                }
            } else if el.name.as_deref() == Some(ov.path[0].as_str()) {
                if ov.path.len() == 1 {
                    for style in &ov.styles {
                        self.emit_style_rule(
                            &ov.source_file,
                            owner_comp,
                            root_class,
                            &class_name,
                            Some(&ov.scope_class),
                            style,
                        );
                    }
                    override_attrs.extend(ov.attrs.clone());
                    for vname in &ov.variants {
                        if !override_variants.contains(vname) {
                            override_variants.push(vname.clone());
                        }
                    }
                    if ov.text.is_some() {
                        override_text = ov.text.clone();
                    }
                } else {
                    let mut next = ov.clone();
                    next.path = ov.path[1..].to_vec();
                    child_overrides.push(next);
                }
            } else {
                child_overrides.push(ov.clone());
            }
        }
        let mut final_class_name = class_name;
        for vname in override_variants {
            let cls = format!("v-{}", sanitize_ident(&vname));
            if !final_class_name.split_whitespace().any(|c| c == cls) {
                final_class_name.push(' ');
                final_class_name.push_str(&cls);
            }
        }
        let class_name = final_class_name;

        let mut attrs: BTreeMap<String, String> = BTreeMap::new();
        let mut attr_props = BTreeMap::new();
        for (k, v) in &el.args {
            if k == "mode" {
                for res in self.graph.resolve_mode_arg(file, v) {
                    if let Ok((canonical, _)) = res {
                        let clean = sanitize_ident(&canonical);
                        if !clean.is_empty() {
                            attrs
                                .entry("data-pc-variant".to_string())
                                .and_modify(|existing| {
                                    if !existing.split_whitespace().any(|t| t == clean) {
                                        existing.push(' ');
                                        existing.push_str(&clean);
                                    }
                                })
                                .or_insert(clean);
                        }
                    }
                }
                continue;
            }
            if k == "surface" {
                let resolved = self.graph.resolve_expr(file, v);
                let surf = expr_to_plain_text(&resolved).trim().to_string();
                if !surf.is_empty() {
                    let clean = sanitize_ident(&surf);
                    attrs
                        .entry("data-pc-variant".to_string())
                        .and_modify(|existing| {
                            if !existing.split_whitespace().any(|t| t == clean) {
                                existing.push(' ');
                                existing.push_str(&clean);
                            }
                        })
                        .or_insert(clean);
                }
                continue;
            }
            if let Some(pname) = match_component_prop_name(owner_comp, v) {
                attr_props.insert(k.clone(), pname.clone());
                if let Some(bound) = prop_bindings.get(&pname) {
                    attrs.insert(k.clone(), bound.clone());
                }
                continue;
            }
            if let Some(vname) = match_component_bool_variant_name(owner_comp, v) {
                attr_props.insert(k.clone(), vname);
                attrs.insert(k.clone(), "false".to_string());
                continue;
            }
            let resolved = self.graph.resolve_expr(file, v);
            let attr_val = self.resolve_html_attr_value(file, &el.tag, k, &resolved);
            attrs.insert(k.clone(), attr_val);
        }
        for (k, v) in override_attrs {
            if let Some(pname) = match_component_prop_name(owner_comp, &v) {
                attr_props.insert(k.clone(), pname.clone());
                if let Some(bound) = prop_bindings.get(&pname) {
                    attrs.insert(k, bound.clone());
                }
                continue;
            }
            if let Some(vname) = match_component_bool_variant_name(owner_comp, &v) {
                attr_props.insert(k.clone(), vname);
                attrs.insert(k, "false".to_string());
                continue;
            }
            let resolved = self.graph.resolve_expr(file, &v);
            let attr_val = self.resolve_html_attr_value(file, &el.tag, &k, &resolved);
            attrs.insert(k, attr_val);
        }

        let mut children = Vec::new();
        if let Some(ref txt_expr) = override_text {
            let resolved = self.graph.resolve_expr(file, txt_expr);
            let txt_sid = format!("{}:ovtext", el.id);
            children.push(HtmlNode::Text {
                virt_id: make_virt_id(&txt_sid, &self.instance_stack),
                source_id: txt_sid,
                source_file: Some(file.to_string()),
                instance_path: self.instance_stack.clone(),
                value: expr_to_plain_text(&resolved),
                prop_name: None,
                class_name: None,
            });
        } else {
            for ch in &el.children {
                self.lower_child_into(
                    file,
                    owner_comp,
                    ch,
                    root_class,
                    emit_base_css,
                    prop_bindings,
                    slot_inserts,
                    &child_overrides,
                    &mut children,
                );
            }
        }

        HtmlNode::Element {
            source_id: el.id.clone(),
            virt_id: make_virt_id(&el.id, &self.instance_stack),
            source_file: Some(file.to_string()),
            instance_path: self.instance_stack.clone(),
            component_ref: None,
            tag: el.tag.clone(),
            class_name,
            name: el.name.clone(),
            attrs,
            attr_props: if self.preview_mode {
                BTreeMap::new()
            } else {
                attr_props
            },
            react_instance: None,
            children,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_child_into(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        child: &ChildNode,
        root_class: &str,
        emit_base_css: bool,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, (Option<String>, Vec<HtmlNode>)>,
        incoming_overrides: &[IncomingOverride],
        out: &mut Vec<HtmlNode>,
    ) {
        match child {
            ChildNode::Element(el) => out.push(self.lower_element(
                file,
                owner_comp,
                el,
                root_class,
                emit_base_css,
                prop_bindings,
                slot_inserts,
                incoming_overrides,
            )),
            ChildNode::Text {
                id,
                value,
                styles,
                ..
            } => {
                let resolved = self.graph.resolve_expr(file, value);
                let (text_val, prop_name) = match &resolved {
                    Expr::Keyword(k) if prop_bindings.contains_key(k) => (
                        prop_bindings.get(k).cloned().unwrap_or_default(),
                        Some(k.clone()),
                    ),
                    Expr::Reference(r) if prop_bindings.contains_key(&r.display()) => (
                        prop_bindings.get(&r.display()).cloned().unwrap_or_default(),
                        Some(r.display()),
                    ),
                    _ => {
                        if let Some(pname) = match_component_prop_name(owner_comp, &resolved) {
                            (String::new(), Some(pname))
                        } else {
                            (expr_to_plain_text(&resolved), None)
                        }
                    }
                };
                let class_name = if styles.is_empty() {
                    None
                } else {
                    let cls = scoped_class(&owner_comp.name, "text", id);
                    if emit_base_css {
                        for s in styles {
                            self.emit_style_rule(file, owner_comp, root_class, &cls, None, s);
                        }
                    }
                    Some(cls)
                };
                out.push(HtmlNode::Text {
                    source_id: id.clone(),
                    virt_id: make_virt_id(id, &self.instance_stack),
                    source_file: Some(file.to_string()),
                    instance_path: self.instance_stack.clone(),
                    value: text_val,
                    prop_name,
                    class_name,
                });
            }
            ChildNode::Slot {
                id, name, children, ..
            } => {
                let slot_virt_id = make_virt_id(id, &self.instance_stack);
                let owner_virt_id = if self.instance_stack.is_empty() {
                    None
                } else {
                    Some(self.instance_stack.join("."))
                };
                if let Some((explicit_insert_id, inserted)) = slot_inserts.get(name) {
                    out.push(HtmlNode::SlotStart {
                        virt_id: slot_virt_id.clone(),
                        source_id: explicit_insert_id.clone(),
                        name: name.clone(),
                        owner_virt_id,
                        state: SlotState::Filled,
                    });
                    out.extend(inserted.iter().cloned());
                    out.push(HtmlNode::SlotEnd {
                        virt_id: slot_virt_id,
                        name: name.clone(),
                    });
                    return;
                }
                let mut fallback = Vec::new();
                for c in children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        c,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        &mut fallback,
                    );
                }
                let state = if fallback.is_empty() {
                    SlotState::Empty
                } else {
                    SlotState::Fallback
                };
                let source_id = if self.instance_stack.is_empty() {
                    Some(id.clone())
                } else {
                    None
                };
                out.push(HtmlNode::SlotStart {
                    virt_id: slot_virt_id.clone(),
                    source_id,
                    name: name.clone(),
                    owner_virt_id,
                    state,
                });
                out.extend(fallback);
                out.push(HtmlNode::SlotEnd {
                    virt_id: slot_virt_id,
                    name: name.clone(),
                });
            }
            ChildNode::Insert {
                id, name, children, ..
            } => {
                let ins_virt_id = make_virt_id(id, &self.instance_stack);
                out.push(HtmlNode::SlotStart {
                    virt_id: ins_virt_id.clone(),
                    source_id: Some(id.clone()),
                    name: name.clone(),
                    owner_virt_id: None,
                    state: SlotState::Filled,
                });
                for c in children {
                    self.lower_child_into(
                        file,
                        owner_comp,
                        c,
                        root_class,
                        emit_base_css,
                        prop_bindings,
                        slot_inserts,
                        incoming_overrides,
                        out,
                    );
                }
                out.push(HtmlNode::SlotEnd {
                    virt_id: ins_virt_id,
                    name: name.clone(),
                });
            }
        }
    }

    pub(super) fn resolve_html_attr_value(
        &mut self,
        file: &str,
        tag: &str,
        attr_name: &str,
        resolved: &Expr,
    ) -> String {
        if let Expr::FunctionCall { name, args } = resolved {
            if name == "asset" {
                if let Some(raw) = args.first().and_then(|a| a.value.as_str_like()) {
                    return self
                        .resolve_asset_href(file, raw)
                        .unwrap_or_else(|| raw.to_string());
                }
            }
        }
        let plain = expr_to_plain_text(resolved);
        let is_asset_attr = match attr_name {
            "src" | "poster" => matches!(tag, "img" | "source" | "video" | "audio" | "image"),
            "href" => tag == "image",
            _ => false,
        };
        if is_asset_attr && !plain.is_empty() && !is_external_or_data_url(&plain) {
            if let Some(href) = self.resolve_asset_href(file, &plain) {
                return href;
            }
        }
        plain
    }

    pub(super) fn emit_style_rule(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        root_class: &str,
        elem_class: &str,
        instance_scope: Option<&str>,
        style: &StyleBlock,
    ) {
        let flat = self.flatten_style_for_css(file, owner_comp, style);
        if flat.is_empty() {
            return;
        }
        let mut declarations: Vec<(String, String)> = Vec::new();
        let mut reduced_transparency_decls: Vec<(String, String)> = Vec::new();
        let mut more_contrast_decls: Vec<(String, String)> = Vec::new();
        for (k, (raw_var, resolved)) in flat {
            let chain = self.effective_target_chain();
            let resolved = paperclip::resolve_select_expr(&resolved, &chain);
            let resolved = self.resolve_expr_assets(file, &resolved);
            let css_prop = canonical_css_prop(&k);
            // CSS Borders Level 4 `cornerShape: squircle` -> `corner-shape: superellipse(1.3);`
            if css_prop == "corner-shape" {
                let raw = format_css_prop_value(&k, &resolved);
                let lowered = match raw.trim().to_ascii_lowercase().as_str() {
                    "squircle" | "continuous" => "superellipse(1.3)".to_string(),
                    other => other.to_string(),
                };
                declarations.push(("corner-shape".to_string(), lowered));
                continue;
            }
            // Layer 1 progressive capability fallbacks (glass, continuous/concentric, contrastEdge)
            if css_prop == "contrast-edge" {
                let edge_val = if let Some(ref var_name) = raw_var {
                    format_css_var_with_fallback(var_name, &format_css_prop_value(&k, &resolved))
                } else {
                    format_css_prop_value(&k, &resolved)
                };
                more_contrast_decls.push(("outline".to_string(), format!("1px solid {edge_val}")));
                more_contrast_decls.push(("outline-offset".to_string(), "-1px".to_string()));
                continue;
            }
            if matches!(css_prop.as_str(), "background" | "background-color") {
                if let Expr::FunctionCall { name, args } = &resolved {
                    if name == "glass" {
                        // Look up the unresolved raw declaration if present so token references like
                        // `glass(fallback: t.overlay)` emit reactive `var(--overlay, ...)` instead of
                        // freezing a static Light-mode literal!
                        let raw_glass_args = style
                            .declarations
                            .iter()
                            .rev()
                            .find(|d| canonical_css_prop(&d.name) == css_prop)
                            .and_then(|d| match &d.value {
                                Expr::FunctionCall { name: n, args: a } if n == "glass" => Some(a.as_slice()),
                                _ => None,
                            });
                        let resolved_fb = extract_glass_arg_css(args, "fallback");
                        let fallback_val = if resolved_fb
                            .as_deref()
                            .is_some_and(|s| s.trim_start().starts_with("var(--"))
                        {
                            resolved_fb
                        } else {
                            raw_glass_args
                                .and_then(|ra| {
                                    let raw_fb = ra
                                        .iter()
                                        .find(|a| a.name.as_deref() == Some("fallback"))
                                        .or_else(|| ra.iter().find(|a| a.name.is_none()))?;
                                    match &raw_fb.value {
                                        Expr::Var(path) | Expr::Reference(path) => self
                                            .graph
                                            .resolve_token_canonical(file, path)
                                            .map(|(tok_owner, canonical, _)| {
                                                let var_name =
                                                    self.token_css_var(&tok_owner, &canonical);
                                                let fb_lit = resolved_fb.clone().unwrap_or_else(
                                                    || "rgba(255, 255, 255, 0.88)".to_string(),
                                                );
                                                format!(
                                                    "var(--{}, {fb_lit})",
                                                    sanitize_css_var_stem(&var_name)
                                                )
                                            }),
                                        _ => None,
                                    }
                                })
                                .or(resolved_fb)
                        }
                        .unwrap_or_else(|| "rgba(255, 255, 255, 0.88)".to_string());
                        let blur_val = extract_glass_arg_css(args, "blur")
                            .unwrap_or_else(|| "20px".to_string());
                        declarations.push((
                            "background".to_string(),
                            format!("color-mix(in oklch, {fallback_val} 74%, transparent)"),
                        ));
                        let filter = format!("blur({blur_val}) saturate(1.4)");
                        declarations.push(("-webkit-backdrop-filter".to_string(), filter.clone()));
                        declarations.push(("backdrop-filter".to_string(), filter));
                        reduced_transparency_decls.push(("background".to_string(), fallback_val));
                        reduced_transparency_decls
                            .push(("-webkit-backdrop-filter".to_string(), "none".to_string()));
                        reduced_transparency_decls
                            .push(("backdrop-filter".to_string(), "none".to_string()));
                        continue;
                    }
                }
            }
            if css_prop == "border-radius" {
                if let Expr::FunctionCall { name, args } = &resolved {
                    if name == "continuous" {
                        let r_val = args
                            .first()
                            .map(|a| format_css_value(&a.value))
                            .unwrap_or_else(|| "12px".to_string());
                        if let Some(ref var_name) = raw_var {
                            declarations.push((
                                css_prop,
                                format!("var(--{}, {r_val})", sanitize_css_var_stem(var_name)),
                            ));
                        } else {
                            declarations.push((css_prop, r_val));
                        }
                        declarations.push(("corner-shape".to_string(), "superellipse(1.3)".to_string()));
                        continue;
                    }
                    if name == "concentric" && args.len() >= 2 {
                        let outer = format_css_value(&args[0].value);
                        let inset = format_css_value(&args[1].value);
                        declarations.push((
                            css_prop,
                            format!("max(4px, calc({outer} - {inset}))"),
                        ));
                        declarations.push(("corner-shape".to_string(), "superellipse(1.3)".to_string()));
                        continue;
                    }
                }
            }
            if let Expr::FunctionCall { name, args } = &resolved {
                if name == "prefer" && !args.is_empty() {
                    // `prefer(100dvh, fallback: 100vh)` — preferred value first (matching T53's
                    // `glass(fallback: ...)` convention); emit fallback first in CSS so modern
                    // browsers override it with the preferred value if supported.
                    for arg in order_prefer_args_for_css(args) {
                        let resolved_arg = self.resolve_expr_assets(file, &arg.value);
                        let token_var = match &arg.value {
                            Expr::Var(path) | Expr::Reference(path) => self
                                .graph
                                .resolve_token_canonical(file, path)
                                .map(|(tok_owner, canonical, _)| {
                                    self.token_css_var(&tok_owner, &canonical)
                                }),
                            _ => None,
                        };
                        if let Some(tv) = token_var {
                            declarations.push((
                                css_prop.clone(),
                                format!(
                                    "var(--{}, {})",
                                    sanitize_css_var_stem(&tv),
                                    format_css_prop_value(&k, &resolved_arg)
                                ),
                            ));
                        } else {
                            declarations.push((
                                css_prop.clone(),
                                format_css_prop_value(&k, &resolved_arg),
                            ));
                        }
                    }
                    continue;
                }
            }
            if let Some(var_name) = raw_var {
                declarations.push((
                    css_prop,
                    format_css_var_with_fallback(&var_name, &format_css_prop_value(&k, &resolved)),
                ));
            } else {
                expand_structured_css_decl(&k, &resolved, &mut declarations);
            }
        }

        let style_pseudo = style.pseudo.as_deref().map(str::trim).unwrap_or("");
        let global_target = match style.global_target.as_deref() {
            Some(raw) => match paperclip::validate_global_style_target(raw) {
                Ok(safe) => Some(safe),
                Err(_) => return,
            },
            None => None,
        };

        let rule_layer = if global_target.is_some() {
            Some("pc.inner".to_string())
        } else if instance_scope.is_none() {
            self.base_rule_layer()
        } else {
            None
        };

        let attach_global = |sel: String| -> String {
            match global_target {
                Some(gt) => format_global_selector(&sel, gt),
                None => sel,
            }
        };

        if style.variant_combos.is_empty() {
            let selector = attach_global(match instance_scope {
                Some(scope) if elem_class == root_class => {
                    format!(".{root_class}.{scope}.{scope}.{scope}{style_pseudo}")
                }
                Some(scope) => format!(".{scope}.{scope}.{scope} .{elem_class}{style_pseudo}"),
                None => format!(".{elem_class}{style_pseudo}"),
            });
            if !declarations.is_empty() {
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: rule_layer.clone(),
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations,
                });
            }
            if !reduced_transparency_decls.is_empty() {
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: rule_layer.clone(),
                    media: Some("(prefers-reduced-transparency: reduce)".to_string()),
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: reduced_transparency_decls,
                });
            }
            if !more_contrast_decls.is_empty() {
                self.rules.push(CssRule {
                    selector,
                    layer: rule_layer,
                    media: Some("(prefers-contrast: more)".to_string()),
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: more_contrast_decls,
                });
            }
            // Also emit any nested state/pseudo/global styles inherited from extended `public style`s
            self.emit_inherited_nested_styles(
                file,
                owner_comp,
                root_class,
                elem_class,
                instance_scope,
                style,
            );
            return;
        }

        // True DNF expansion across all OR-separated `and_group`s in `style variant a + b, c + d, e, f`!
        let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
        for and_group in &style.variant_combos {
            let mut acc = vec![CssTriggerBranch {
                always_on: true,
                ..CssTriggerBranch::default()
            }];
            for vname in and_group {
                let v_branches = self.expand_variant_to_css_branches(file, owner_comp, vname);
                let mut next = Vec::new();
                for left in &acc {
                    for right in &v_branches {
                        next.push(left.merge(right));
                    }
                }
                acc = next;
            }
            all_branches.extend(acc);
        }

        // Group selectors that share identical (media, container, supports, starting_style, position_try)
        type AtRuleKey = (
            Option<String>,
            Option<String>,
            Option<String>,
            bool,
            Option<String>,
        );
        let mut grouped: BTreeMap<AtRuleKey, Vec<String>> = BTreeMap::new();
        for branch in all_branches {
            let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
            let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
            let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));
            let starting_style = branch.starting_style;
            let position_try = branch.position_try.clone();

            let mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
            let elem_pseudos = format!("{}{}", branch.pseudo_elements.join(""), style_pseudo);
            let root_with_scope = match instance_scope {
                Some(scope) => format!(".{root_class}.{scope}.{scope}.{scope}{mods}"),
                None => format!(".{root_class}{mods}"),
            };
            let base_sel = if elem_class == root_class {
                format!("{root_with_scope}{elem_pseudos}")
            } else {
                format!("{root_with_scope} .{elem_class}{elem_pseudos}")
            };
            let full_sel = attach_global(if branch.ancestors.is_empty() {
                base_sel
            } else {
                // Substitute `&` in ancestor context selectors like `".dark &"`
                let mut sel = base_sel;
                for anc in &branch.ancestors {
                    if anc.contains('&') {
                        sel = anc.replace('&', &sel);
                    } else {
                        sel = format!("{anc} {sel}");
                    }
                }
                sel
            });

            let list = grouped
                .entry((media, container, supports, starting_style, position_try))
                .or_default();
            if !list.contains(&full_sel) {
                list.push(full_sel);
            }
        }

        for ((media, container, supports, starting_style, position_try), selectors) in grouped {
            let joined = selectors.join(", ");
            if !declarations.is_empty() {
                self.rules.push(CssRule {
                    selector: joined.clone(),
                    layer: rule_layer.clone(),
                    media: media.clone(),
                    container: container.clone(),
                    supports: supports.clone(),
                    starting_style,
                    position_try: position_try.clone(),
                    declarations: declarations.clone(),
                });
            }
            if !reduced_transparency_decls.is_empty() {
                let rt_media = match &media {
                    Some(m) => format!("{m} and (prefers-reduced-transparency: reduce)"),
                    None => "(prefers-reduced-transparency: reduce)".to_string(),
                };
                self.rules.push(CssRule {
                    selector: joined.clone(),
                    layer: rule_layer.clone(),
                    media: Some(rt_media),
                    container: container.clone(),
                    supports: supports.clone(),
                    starting_style,
                    position_try: position_try.clone(),
                    declarations: reduced_transparency_decls.clone(),
                });
            }
            if !more_contrast_decls.is_empty() {
                let mc_media = match &media {
                    Some(m) => format!("{m} and (prefers-contrast: more)"),
                    None => "(prefers-contrast: more)".to_string(),
                };
                self.rules.push(CssRule {
                    selector: joined,
                    layer: rule_layer.clone(),
                    media: Some(mc_media),
                    container,
                    supports,
                    starting_style,
                    position_try,
                    declarations: more_contrast_decls.clone(),
                });
            }
        }

        self.emit_inherited_nested_styles(
            file,
            owner_comp,
            root_class,
            elem_class,
            instance_scope,
            style,
        );
    }

    pub(super) fn emit_inherited_nested_styles(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        root_class: &str,
        elem_class: &str,
        instance_scope: Option<&str>,
        style: &StyleBlock,
    ) {
        let mut collected: Vec<(String, StyleBlock)> = Vec::new();
        let mut visited = BTreeSet::new();
        self.collect_extended_nested_styles(file, style, &mut collected, &mut visited);
        for (src_file, mut nested) in collected {
            // Merge outer variant_combos if the element's `style extends` was itself variant-guarded
            if !style.variant_combos.is_empty() {
                if nested.variant_combos.is_empty() {
                    nested.variant_combos = style.variant_combos.clone();
                } else {
                    let mut combined = Vec::new();
                    for outer in &style.variant_combos {
                        for inner in &nested.variant_combos {
                            let mut merged = outer.clone();
                            merged.extend(inner.iter().cloned());
                            combined.push(merged);
                        }
                    }
                    nested.variant_combos = combined;
                }
            }
            self.emit_style_rule(
                &src_file,
                owner_comp,
                root_class,
                elem_class,
                instance_scope,
                &nested,
            );
        }
    }

    pub(super) fn collect_extended_nested_styles(
        &self,
        from_file: &str,
        style: &StyleBlock,
        out: &mut Vec<(String, StyleBlock)>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &style.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.graph.resolve_style_mixin(from_file, ext) {
                self.collect_extended_nested_styles(&target_file, mixin, out, visited);
                for nested in &mixin.nested_styles {
                    out.push((target_file.clone(), nested.clone()));
                }
            }
        }
    }

    /// Flatten a style block while remembering direct `var(token)` and `var(prop)` references so CSS
    /// emits `var(--token, fallback)` or `var(--pc-prop, fallback)` custom properties!
    pub(super) fn flatten_style_for_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        style: &StyleBlock,
    ) -> BTreeMap<String, (Option<String>, Expr)> {
        let mut out = BTreeMap::new();
        let mut visited = BTreeSet::new();
        self.flatten_style_css_inner(from_file, owner_comp, style, &mut out, &mut visited);
        out
    }

    pub(super) fn flatten_style_css_inner(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        style: &StyleBlock,
        out: &mut BTreeMap<String, (Option<String>, Expr)>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &style.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.graph.resolve_style_mixin(from_file, ext) {
                self.flatten_style_css_inner(&target_file, owner_comp, mixin, out, visited);
            }
        }
        let guard_triggers = style_block_prop_trigger_guard(owner_comp, style);
        for decl in &style.declarations {
            let mut resolved_override: Option<Expr> = None;
            let token_ref_path: Option<RefPath> = match &decl.value {
                Expr::Var(path) | Expr::Reference(path) => Some(path.clone()),
                Expr::Keyword(word) => {
                    let single = RefPath::single(word.as_str());
                    if self.graph.resolve_token(from_file, &single).is_some() {
                        Some(single)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let mut token_owner_for_fallback: Option<String> = None;
            let var_name = if let Some(ref path) = token_ref_path {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let css_var = self.token_css_var(&tok_owner, &canonical_var);
                    token_owner_for_fallback = Some(tok_owner);
                    Some(css_var)
                } else if let Some((prop_name, sub_path)) =
                    match_component_prop_path(owner_comp, &decl.value)
                {
                    let css_var = self.register_dynamic_prop_path(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers.as_deref(),
                    );
                    if let Some((_, pdecl)) = owner_comp
                        .all_props()
                        .into_iter()
                        .find(|(_, p)| p.name == prop_name)
                    {
                        if let Some(ref def) = pdecl.default {
                            let resolved_def = self.graph.resolve_expr(from_file, def);
                            if sub_path.is_empty() {
                                resolved_override = Some(
                                    self.resolve_token_expr_for_css(from_file, &resolved_def, 0),
                                );
                            } else if let Some(sub_val) =
                                paperclip::resolve_expr_member_path(&resolved_def, &sub_path)
                            {
                                let sub_resolved = self.graph.resolve_expr(from_file, &sub_val);
                                resolved_override = Some(
                                    self.resolve_token_expr_for_css(from_file, &sub_resolved, 0),
                                );
                            }
                        }
                    }
                    if resolved_override.is_none() {
                        resolved_override = Some(Expr::Raw(String::new()));
                    }
                    Some(css_var)
                } else {
                    None
                }
            } else {
                None
            };
            let resolved = resolved_override.unwrap_or_else(|| {
                if var_name.is_some() {
                    let fb_owner = token_owner_for_fallback.as_deref().unwrap_or(from_file);
                    let raw_resolved = self.graph.resolve_expr(from_file, &decl.value);
                    self.resolve_token_expr_for_css(fb_owner, &raw_resolved, 0)
                } else {
                    self.resolve_expr_for_css(from_file, owner_comp, &decl.value, guard_triggers.as_deref())
                }
            });
            out.insert(decl.name.clone(), (var_name, resolved));
        }
    }

    /// Recursively resolve expressions for CSS output, turning nested token references
    /// inside maps/lists/functions (e.g. `border: { color: theme.hot2 }`,
    /// `linearGradient(135deg, theme.gap, theme.ink)`) AND bare component prop / member references
    /// (e.g. `padding: { left: calc(4px + depth * 12px) }`, `repeat(layout.columns, 1fr)`) into CSS `var(--..., fallback)`.
    pub(super) fn resolve_expr_for_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        expr: &Expr,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> Expr {
        match expr {
            Expr::Var(path) | Expr::Reference(path) => {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let resolved_fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, 0);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&resolved_fb)
                    ));
                }
                if let Some((prop_name, sub_path)) = match_component_prop_path(owner_comp, expr) {
                    return self.prop_path_css_var_expr(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers,
                    );
                }
                if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                    return Expr::Raw(format_unresolved_css_var(path));
                }
                self.graph.resolve_expr(from_file, expr)
            }
            Expr::Keyword(word) => {
                let single = RefPath::single(word.as_str());
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, &single)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let resolved_fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, 0);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&resolved_fb)
                    ));
                }
                if let Some((prop_name, sub_path)) = match_component_prop_path(owner_comp, expr) {
                    return self.prop_path_css_var_expr(
                        from_file,
                        owner_comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers,
                    );
                }
                expr.clone()
            }
            Expr::Map(entries) => Expr::Map(
                entries
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            self.resolve_expr_for_css(from_file, owner_comp, v, guard_triggers),
                        )
                    })
                    .collect(),
            ),
            Expr::List(items) => Expr::List(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::FunctionCall { name, args } => Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| CallArg {
                        name: a.name.clone(),
                        value: self.resolve_expr_for_css(
                            from_file,
                            owner_comp,
                            &a.value,
                            guard_triggers,
                        ),
                    })
                    .collect(),
            },
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_expr_for_css(from_file, owner_comp, i, guard_triggers))
                    .collect(),
            ),
            Expr::Raw(raw) => {
                let rewritten = self.rewrite_raw_css_vars(
                    from_file,
                    Some(owner_comp),
                    raw,
                    guard_triggers,
                    0,
                );
                if rewritten.contains("calc(")
                    || rewritten.contains("clamp(")
                    || rewritten.contains("min(")
                    || rewritten.contains("max(")
                {
                    Expr::Raw(self.resolve_props_in_raw_css(
                        from_file,
                        owner_comp,
                        &rewritten,
                        guard_triggers,
                    ))
                } else {
                    Expr::Raw(rewritten)
                }
            }
            other => self.graph.resolve_expr(from_file, other),
        }
    }

    /// Resolve token references and embedded raw `var(...)` expressions in file scope
    /// (for `:root` tokens, `token variant` overrides, `@property`, and token fallbacks).
    pub(super) fn resolve_token_expr_for_css(&mut self, from_file: &str, expr: &Expr, depth: usize) -> Expr {
        if depth > 12 {
            return expr.clone();
        }
        match expr {
            Expr::Var(path) | Expr::Reference(path) => {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, path)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&fb)
                    ));
                }
                if path.segments.len() == 1 && path.segments[0].starts_with("--") {
                    return Expr::Raw(format_unresolved_css_var(path));
                }
                expr.clone()
            }
            Expr::Keyword(word) => {
                let single = RefPath::single(word.as_str());
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(from_file, &single)
                {
                    let resolved = self.graph.resolve_expr(from_file, expr);
                    let fb = self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                    return Expr::Raw(format!(
                        "var(--{}, {})",
                        self.token_css_var(&tok_owner, &canonical_var),
                        format_css_value(&fb)
                    ));
                }
                expr.clone()
            }
            Expr::Raw(raw) => Expr::Raw(self.rewrite_raw_css_vars(from_file, None, raw, None, depth)),
            Expr::Map(entries) => Expr::Map(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), self.resolve_token_expr_for_css(from_file, v, depth + 1)))
                    .collect(),
            ),
            Expr::List(items) => Expr::List(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            Expr::FunctionCall { name, args } => Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| CallArg {
                        name: a.name.clone(),
                        value: self.resolve_token_expr_for_css(from_file, &a.value, depth + 1),
                    })
                    .collect(),
            },
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_token_expr_for_css(from_file, i, depth + 1))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Recursively rewrite every `var(...)` call inside a raw CSS expression (e.g. `calc(...)`,
    /// `clamp(...)`, `min(...)`, `max(...)`, custom properties, or shorthand values), resolving
    /// Paperclip token paths (`var(t.spacing04)`) and component props into valid CSS custom
    /// properties (`var(--spacing04, 12px)`) while preserving genuine CSS custom properties
    /// (`var(--titlebarInset)`) without double-prefixing `--`.
    pub(super) fn rewrite_raw_css_vars(
        &mut self,
        from_file: &str,
        owner_comp: Option<&ComponentDecl>,
        raw: &str,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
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
            if let Some((tok_owner, canonical_var, _)) =
                self.graph.resolve_token_canonical(from_file, &path)
            {
                let css_var = self.token_css_var(&tok_owner, &canonical_var);
                let fb = if let Some(explicit) = rewritten_fb {
                    explicit
                } else {
                    let resolved = self.graph.resolve_expr(from_file, &Expr::Var(path.clone()));
                    let resolved_css =
                        self.resolve_token_expr_for_css(&tok_owner, &resolved, depth + 1);
                    format_css_value(&resolved_css)
                };
                return Some(format_css_var_with_fallback(&css_var, &fb));
            }
            if let Some(comp) = owner_comp {
                if let Some((prop_name, sub_path)) =
                    match_component_prop_path(comp, &Expr::Var(path))
                {
                    if let Some(explicit) = rewritten_fb {
                        let css_var = self.register_dynamic_prop_path(
                            from_file,
                            comp,
                            &prop_name,
                            &sub_path,
                            guard_triggers,
                        );
                        return Some(format_css_var_with_fallback(&css_var, &explicit));
                    }
                    if let Expr::Raw(v) = self.prop_path_css_var_expr(
                        from_file,
                        comp,
                        &prop_name,
                        &sub_path,
                        guard_triggers,
                    ) {
                        return Some(v);
                    }
                }
            }
            None
        })
    }

    /// Replace bare component prop identifiers (e.g. `depth`) AND bare dotted token references
    /// (e.g. `t.spacing05`) inside raw CSS math expressions (`calc`/`clamp`/`min`/`max`) with
    /// valid CSS custom properties (`var(--pc-<prop>, <default>)` / `var(--<canonical>, <fallback>)`).
    pub(super) fn resolve_props_in_raw_css(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        raw: &str,
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> String {
        let prop_names: BTreeSet<String> = owner_comp
            .all_props()
            .into_iter()
            .map(|(_, p)| p.name.clone())
            .collect();
        if prop_names.is_empty() && !raw.contains('.') {
            return raw.to_string();
        }
        let mut out = String::with_capacity(raw.len() + 16);
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                let start = i;
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                out.push_str(&raw[start..i]);
                continue;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                let start = i;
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
                out.push_str(&raw[start..i]);
                continue;
            }
            let b = bytes[i];
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
                {
                    i += 1;
                }
                let prev_is_dash_dot_or_digit = start > 0
                    && (matches!(bytes[start - 1], b'-' | b'.')
                        || bytes[start - 1].is_ascii_digit());
                // Check for bare dotted token reference like `t.spacing05` or `theme.space.md`
                if !prev_is_dash_dot_or_digit && i < bytes.len() && bytes[i] == b'.' {
                    let mut end = i;
                    while end < bytes.len()
                        && bytes[end] == b'.'
                        && end + 1 < bytes.len()
                        && (bytes[end + 1].is_ascii_alphabetic() || bytes[end + 1] == b'_')
                    {
                        end += 1;
                        while end < bytes.len()
                            && (bytes[end].is_ascii_alphanumeric()
                                || bytes[end] == b'_'
                                || bytes[end] == b'-')
                        {
                            end += 1;
                        }
                    }
                    let dotted = &raw[start..end];
                    let next_is_paren = end < bytes.len() && bytes[end] == b'(';
                    if !next_is_paren {
                        if let Some(path) = paperclip::parse_raw_ref_path(dotted) {
                            if let Some((tok_owner, canonical_var, _)) =
                                self.graph.resolve_token_canonical(from_file, &path)
                            {
                                let css_var = self.token_css_var(&tok_owner, &canonical_var);
                                let resolved =
                                    self.graph.resolve_expr(from_file, &Expr::Reference(path));
                                let resolved_css =
                                    self.resolve_token_expr_for_css(&tok_owner, &resolved, 1);
                                out.push_str(&format_css_var_with_fallback(
                                    &css_var,
                                    &format_css_value(&resolved_css),
                                ));
                                i = end;
                                continue;
                            }
                        }
                    }
                }
                let word = &raw[start..i];
                let next_is_paren = i < bytes.len() && bytes[i] == b'(';
                if !prev_is_dash_dot_or_digit && !next_is_paren && prop_names.contains(word) {
                    if let Expr::Raw(v) =
                        self.prop_path_css_var_expr(from_file, owner_comp, word, &[], guard_triggers)
                    {
                        out.push_str(&v);
                        continue;
                    }
                }
                out.push_str(word);
            } else {
                let ch = raw[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }

    pub(super) fn register_dynamic_prop_path(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        prop_name: &str,
        sub_path: &[String],
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> String {
        let full_key = if sub_path.is_empty() {
            prop_name.to_string()
        } else {
            format!("{prop_name}.{}", sub_path.join("."))
        };
        let css_var = format!("pc-{}", sanitize_css_var(&full_key.replace('.', "-")));
        self.current_dynamic_vars
            .insert(full_key.clone(), format!("--{css_var}"));
        let fmt_kind = css_format_kind_for_prop_path(
            self.graph,
            from_file,
            owner_comp,
            prop_name,
            sub_path,
        );
        if fmt_kind != "raw" {
            self.current_dynamic_var_formats
                .insert(full_key.clone(), fmt_kind.to_string());
        }
        match guard_triggers {
            None => {
                // Any unguarded (base style) usage supersedes guarded usages on the same path.
                self.current_dynamic_var_guards.insert(full_key, None);
            }
            Some(g) => match self.current_dynamic_var_guards.entry(full_key) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(Some(g.to_vec()));
                }
                std::collections::btree_map::Entry::Occupied(mut e) => {
                    if let Some(existing) = e.get_mut() {
                        for combo in g {
                            if !existing.contains(combo) {
                                existing.push(combo.clone());
                            }
                        }
                    }
                }
            },
        }
        css_var
    }

    pub(super) fn prop_path_css_var_expr(
        &mut self,
        from_file: &str,
        owner_comp: &ComponentDecl,
        prop_name: &str,
        sub_path: &[String],
        guard_triggers: Option<&[Vec<TriggerAtom>]>,
    ) -> Expr {
        let css_var = self.register_dynamic_prop_path(
            from_file,
            owner_comp,
            prop_name,
            sub_path,
            guard_triggers,
        );
        let fallback = owner_comp
            .all_props()
            .into_iter()
            .find(|(_, p)| p.name == prop_name)
            .and_then(|(_, p)| p.default.as_ref())
            .and_then(|def| {
                let resolved = self.graph.resolve_expr(from_file, def);
                if sub_path.is_empty() {
                    Some(format_css_value(&resolved))
                } else {
                    paperclip::resolve_expr_member_path(&resolved, sub_path)
                        .map(|sub| format_css_value(&self.graph.resolve_expr(from_file, &sub)))
                }
            })
            .unwrap_or_else(|| "0".to_string());
        Expr::Raw(format!("var(--{css_var}, {fallback})"))
    }

    /// Emit CSS custom-property override rules for every `token variant <combo> { ... }` block
    /// across the loaded graph (both manual `[data-pc-variant~="..."]` global modes AND
    /// trigger-backed `@media` / `@container` / `@supports` global variants).
    pub(super) fn emit_token_variant_rules(&mut self) {
        let blocks = self.graph.collect_all_token_variants();
        for (owner_file, block) in blocks {
            if !self.emit_imported_tokens && owner_file != self.graph.entry {
                continue;
            }
            let mut declarations: Vec<(String, String)> = Vec::new();
            for ov in &block.overrides {
                if let Some((tok_owner, canonical_var, _)) =
                    self.graph.resolve_token_canonical(&owner_file, &ov.target)
                {
                    let val_expr = self.resolve_token_expr_for_css(&owner_file, &ov.value, 0);
                    let val_css = format_css_value(&val_expr);
                    declarations.push((
                        format!("--{}", self.token_css_var(&tok_owner, &canonical_var)),
                        val_css,
                    ));
                }
            }
            if declarations.is_empty() {
                continue;
            }

            // Expand DNF combos across all document variants in `block.variant_combos`
            let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
            for and_group in &block.variant_combos {
                let mut acc = vec![CssTriggerBranch {
                    always_on: true,
                    ..CssTriggerBranch::default()
                }];
                for vpath in and_group {
                    let v_branches = self.expand_doc_variant_for_tokens(&owner_file, vpath);
                    let mut next = Vec::new();
                    for left in &acc {
                        for right in &v_branches {
                            next.push(left.merge(right));
                        }
                    }
                    acc = next;
                }
                all_branches.extend(acc);
            }

            type AtRuleKey = (Option<String>, Option<String>, Option<String>);
            let mut grouped: BTreeMap<AtRuleKey, Vec<String>> = BTreeMap::new();
            for branch in all_branches {
                let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
                let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
                let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));

                let attr_mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
                let selectors: Vec<String> = if attr_mods.is_empty() && branch.ancestors.is_empty() {
                    vec![":root".to_string(), ":host".to_string()]
                } else if !attr_mods.is_empty() {
                    vec![
                        format!(":root{attr_mods}"),
                        format!(":host({attr_mods})"),
                        attr_mods,
                    ]
                } else {
                    branch
                        .ancestors
                        .iter()
                        .map(|a| a.replace('&', ":root"))
                        .collect()
                };
                let entry = grouped.entry((media, container, supports)).or_default();
                for sel in selectors {
                    if !entry.contains(&sel) {
                        entry.push(sel);
                    }
                }
            }

            for ((media, container, supports), selectors) in grouped {
                self.rules.push(CssRule {
                    selector: selectors.join(", "),
                    layer: None,
                    media,
                    container,
                    supports,
                    starting_style: false,
                    position_try: None,
                    declarations: declarations.clone(),
                });
            }
        }
    }

    /// Emit CSS `@property` registrations for explicitly typed scalar design tokens
    /// (`color`, `length`, `angle`, `percent`, `number`) so browsers can smoothly animate them.
    pub(super) fn emit_typed_token_property_rules(&mut self) {
        let mut seen = BTreeSet::new();
        for (owner_file, doc) in &self.graph.documents {
            if !self.emit_imported_tokens && owner_file != &self.graph.entry {
                continue;
            }
            for (ns, tok) in paperclip::lower::collect_doc_tokens(doc) {
                let Some(ref te) = tok.type_expr else {
                    continue;
                };
                let syntax = match te {
                    TypeExpr::Primitive { primitive } => match primitive {
                        PrimitiveType::Color => "<color>",
                        PrimitiveType::Length => "<length>",
                        PrimitiveType::Angle => "<angle>",
                        PrimitiveType::Percent => "<percentage>",
                        PrimitiveType::Number => "<number>",
                        _ => continue,
                    },
                    _ => continue,
                };
                let canonical = match ns {
                    Some(n) => format!("{n}.{}", tok.name),
                    None => tok.name.clone(),
                };
                let css_var = format!("--{}", self.token_css_var(owner_file, &canonical));
                if !seen.insert(css_var.clone()) {
                    continue;
                }
                let resolved = self.graph.resolve_expr(owner_file, &tok.value);
                let resolved = self.resolve_token_expr_for_css(owner_file, &resolved, 0);
                let initial = format_css_value(&resolved);
                if initial.trim().is_empty() || initial.contains("var(") {
                    continue;
                }
                self.property_rules.push(format!(
                    "@property {css_var} {{\n  syntax: \"{syntax}\";\n  inherits: true;\n  initial-value: {initial};\n}}"
                ));
            }
        }
    }

    /// Lower every top-level `public style` in `entry_doc` into deterministic atomic CSS classes
    /// so app code (`.tsx`) can `import { cardBase, pcStyle }` with guaranteed last-wins merging.
    pub(super) fn emit_exported_public_styles(
        &mut self,
        entry_file: &str,
        entry_doc: &Document,
    ) -> Vec<ExportedStyle> {
        let mut exported = Vec::new();
        let dummy_comp = ComponentDecl {
            id: String::new(),
            is_public: false,
            name: String::new(),
            implements: None,
            scripts: Vec::new(),
            props: Vec::new(),
            signals: Vec::new(),
            namespaces: Vec::new(),
            variants: Vec::new(),
            transitions: Vec::new(),
            blends: Vec::new(),
            render: None,
            doc: None,
            span: Span::default(),
        };

        for st in &entry_doc.styles {
            if !st.is_public {
                continue;
            }
            let Some(ref name) = st.name else {
                continue;
            };
            let mut entries: BTreeMap<String, String> = BTreeMap::new();
            self.emit_exported_style_block(entry_file, &dummy_comp, st, &mut entries);
            exported.push(ExportedStyle {
                name: name.clone(),
                entries,
            });
        }
        exported
    }

    pub(super) fn emit_exported_style_block(
        &mut self,
        file: &str,
        dummy_comp: &ComponentDecl,
        style: &StyleBlock,
        entries: &mut BTreeMap<String, String>,
    ) {
        // 1. Base declarations (flattened with transitive `extends`)
        let flat = self.flatten_style_for_css(file, dummy_comp, style);
        let mut raw_decls: Vec<(String, String)> = Vec::new();
        for (k, (raw_var, resolved)) in flat {
            let chain = self.effective_target_chain();
            let resolved = paperclip::resolve_select_expr(&resolved, &chain);
            let resolved = self.resolve_expr_assets(file, &resolved);
            let css_prop = canonical_css_prop(&k);
            // CSS Borders Level 4 `cornerShape: squircle` -> `corner-shape: superellipse(1.3);`
            if css_prop == "corner-shape" {
                let raw = format_css_prop_value(&k, &resolved);
                let lowered = match raw.trim().to_ascii_lowercase().as_str() {
                    "squircle" | "continuous" => "superellipse(1.3)".to_string(),
                    other => other.to_string(),
                };
                raw_decls.push(("corner-shape".to_string(), lowered));
                continue;
            }
            if let Expr::FunctionCall { name, args } = &resolved {
                if name == "prefer" && !args.is_empty() {
                    let vals: Vec<String> = order_prefer_args_for_css(args)
                        .into_iter()
                        .map(|a| format_css_prop_value(&k, &self.resolve_expr_assets(file, &a.value)))
                        .collect();
                    raw_decls.push((css_prop, vals.join("\x1f")));
                    continue;
                }
            }
            if let Some(var_name) = raw_var {
                raw_decls.push((
                    css_prop,
                    format_css_var_with_fallback(&var_name, &format_css_prop_value(&k, &resolved)),
                ));
            } else {
                expand_structured_css_decl(&k, &resolved, &mut raw_decls);
            }
        }
        // Expand 4-side shorthands into canonical longhands so `padding: 16px` + `paddingTop: 4px`
        // merges deterministically in BOTH directions inside `pcStyle(...)`!
        let mut expanded_decls = Vec::new();
        for (prop, val) in raw_decls {
            expand_atomic_shorthand_for_pc_style(&prop, &val, &mut expanded_decls);
        }

        let style_pseudo = style.pseudo.as_deref().map(str::trim).unwrap_or("");
        let global_target = match style.global_target.as_deref() {
            Some(raw) => match paperclip::validate_global_style_target(raw) {
                Ok(safe) => Some(safe),
                Err(_) => return,
            },
            None => None,
        };

        if style.variant_combos.is_empty() {
            for (prop, val) in expanded_decls {
                let decls = split_fallback_decls(&prop, &val);
                let cond_key = match (style_pseudo, global_target) {
                    ("", None) => String::new(),
                    (p, None) => format!("{p}|"),
                    (p, Some(gt)) => format!("{p}|global({gt})|"),
                };
                let slot_key = format!("{cond_key}{prop}");
                let hash = fnv1a_hash8(&format!("base|{slot_key}|{val}"));
                let cls = format!("pc-s-{hash}");
                if self.emitted_atomic_classes.insert(cls.clone()) {
                    let (selector, layer) = match global_target {
                        Some(gt) => (
                            format_global_selector(&format!(".{cls}.{cls}{style_pseudo}"), gt),
                            Some("pc.inner".to_string()),
                        ),
                        None => (format!(".{cls}.{cls}{style_pseudo}"), None),
                    };
                    self.rules.push(CssRule {
                        selector,
                        layer,
                        media: None,
                        container: None,
                        supports: None,
                        starting_style: false,
                        position_try: None,
                        declarations: decls,
                    });
                }
                entries.insert(slot_key, cls);
            }
        } else {
            let mut all_branches: Vec<CssTriggerBranch> = Vec::new();
            for and_group in &style.variant_combos {
                let mut acc = vec![CssTriggerBranch {
                    always_on: true,
                    ..CssTriggerBranch::default()
                }];
                for vname in and_group {
                    let v_branches = self.expand_variant_to_css_branches(file, dummy_comp, vname);
                    let mut next = Vec::new();
                    for left in &acc {
                        for right in &v_branches {
                            next.push(left.merge(right));
                        }
                    }
                    acc = next;
                }
                all_branches.extend(acc);
            }
            for (prop, val) in expanded_decls {
                let decls = split_fallback_decls(&prop, &val);
                let combo_label = style
                    .variant_combos
                    .iter()
                    .map(|g| g.join("+"))
                    .collect::<Vec<_>>()
                    .join(",");
                let cond_key = match (style_pseudo, global_target) {
                    ("", None) => format!("v({combo_label})|"),
                    (p, None) => format!("v({combo_label}){p}|"),
                    (p, Some(gt)) => format!("v({combo_label}){p}|global({gt})|"),
                };
                let slot_key = format!("{cond_key}{prop}");
                let hash = fnv1a_hash8(&format!("var|{slot_key}|{val}"));
                let cls = format!("pc-s-{hash}");
                if self.emitted_atomic_classes.insert(cls.clone()) {
                    for branch in &all_branches {
                        let media = (!branch.media.is_empty()).then(|| branch.media.join(" and "));
                        let container = (!branch.container.is_empty()).then(|| branch.container.join(" and "));
                        let supports = (!branch.supports.is_empty()).then(|| branch.supports.join(" and "));
                        let mods = format!("{}{}", branch.classes.join(""), branch.pseudos.join(""));
                        let elem_pseudos = format!("{}{}", branch.pseudo_elements.join(""), style_pseudo);
                        let base_sel = format!(".{cls}.{cls}{mods}{elem_pseudos}");
                        let full_sel = if branch.ancestors.is_empty() {
                            base_sel
                        } else {
                            let mut sel = base_sel;
                            for anc in &branch.ancestors {
                                if anc.contains('&') {
                                    sel = anc.replace('&', &sel);
                                } else {
                                    sel = format!("{anc} {sel}");
                                }
                            }
                            sel
                        };
                        let (selector, layer) = match global_target {
                            Some(gt) => (
                                format_global_selector(&full_sel, gt),
                                Some("pc.inner".to_string()),
                            ),
                            None => (full_sel, None),
                        };
                        self.rules.push(CssRule {
                            selector,
                            layer,
                            media,
                            container,
                            supports,
                            starting_style: branch.starting_style,
                            position_try: branch.position_try.clone(),
                            declarations: decls.clone(),
                        });
                    }
                }
                entries.insert(slot_key, cls);
            }
        }

        // 2. Transitive nested styles from `extends` + own `nested_styles`
        let mut inherited_nested = Vec::new();
        let mut visited = BTreeSet::new();
        self.collect_extended_nested_styles(file, style, &mut inherited_nested, &mut visited);
        for (src_file, nested) in inherited_nested {
            self.emit_exported_style_block(&src_file, dummy_comp, &nested, entries);
        }
        for nested in &style.nested_styles {
            self.emit_exported_style_block(file, dummy_comp, nested, entries);
        }
    }

    pub(super) fn expand_doc_variant_for_tokens(&self, file: &str, vpath: &RefPath) -> Vec<CssTriggerBranch> {
        let resolved = self.graph.resolve_doc_variant_canonical(file, vpath);
        let canonical_name = resolved
            .as_ref()
            .map(|(_, cid, _)| cid.as_str())
            .unwrap_or_else(|| vpath.segments.last().map(String::as_str).unwrap_or("mode"));
        let attr = format!("[data-pc-variant~=\"{}\"]", sanitize_ident(canonical_name));
        let mut out = vec![CssTriggerBranch {
            pseudos: vec![attr],
            always_on: false,
            ..CssTriggerBranch::default()
        }];
        if let Some((owner_file, _, dv)) = resolved {
            let mut visited = BTreeSet::new();
            for combo in &dv.triggers {
                out.extend(self.expand_trigger_combo(&owner_file, combo, &mut visited));
            }
        }
        out
    }

    /// Expand one variant name into all its CSS DNF activation branches:
    /// - For component-local variants: `.v-<name>` + its local `trigger { ... }` branches.
    /// - For document-level / imported global variants (e.g. `theme.light`, `web.mobile`):
    ///   `:host([data-pc-variant~="<canonical_id>"]) &` + `[data-pc-variant~="<canonical_id>"] &` + any triggers!
    pub(super) fn expand_variant_to_css_branches(
        &self,
        file: &str,
        owner_comp: &ComponentDecl,
        vname: &str,
    ) -> Vec<CssTriggerBranch> {
        let is_local = owner_comp.variants.iter().any(|vdecl| match &vdecl.kind {
            VariantKind::Boolean { name, .. } => name == vname,
            VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == vname),
        });

        if !is_local {
            // Built-in lifecycle `enter` pose: when paired with `transition enter -> <to>`,
            // emit `@starting-style` on `<to>`'s trigger branches PLUS `.v-enter` for Studio preview!
            if vname == "enter" {
                let mut out = vec![CssTriggerBranch {
                    classes: vec![".v-enter".to_string()],
                    always_on: false,
                    ..CssTriggerBranch::default()
                }];
                let enter_targets: Vec<String> = owner_comp
                    .transitions
                    .iter()
                    .filter(|tr| tr.from == "enter")
                    .map(|tr| tr.to.clone())
                    .collect();
                if enter_targets.is_empty() {
                    out.push(CssTriggerBranch {
                        starting_style: true,
                        always_on: false,
                        ..CssTriggerBranch::default()
                    });
                } else {
                    for target_state in enter_targets {
                        for mut b in self.expand_variant_to_css_branches(file, owner_comp, &target_state) {
                            b.starting_style = true;
                            out.push(b);
                        }
                    }
                }
                return out;
            }
            let vpath = RefPath {
                segments: vname.split('.').map(str::to_string).collect(),
            };
            if let Some((owner_file, canonical_id, dv)) =
                self.graph.resolve_doc_variant_canonical(file, &vpath)
            {
                let clean = sanitize_ident(&canonical_id);
                let mut out = vec![
                    CssTriggerBranch {
                        ancestors: vec![format!(":host([data-pc-variant~=\"{clean}\"]) &")],
                        always_on: false,
                        ..CssTriggerBranch::default()
                    },
                    CssTriggerBranch {
                        ancestors: vec![format!("[data-pc-variant~=\"{clean}\"] &")],
                        always_on: false,
                        ..CssTriggerBranch::default()
                    },
                ];
                let mut visited = BTreeSet::new();
                for combo in &dv.triggers {
                    out.extend(self.expand_trigger_combo(&owner_file, combo, &mut visited));
                }
                return out;
            }
            // Named `public trigger` or built-in portable trigger (e.g. `style variant hover` inside `public style`)
            if self.graph.resolve_trigger(file, &vpath).is_some()
                || paperclip::is_portable_trigger_name(vname)
            {
                let mut visited = BTreeSet::new();
                let branches = self.expand_trigger_atom(
                    file,
                    &TriggerAtom::Reference(vpath),
                    &mut visited,
                );
                if !branches.is_empty() {
                    return branches;
                }
            }
        }

        let mut trigger_branches = Vec::new();
        for vdecl in &owner_comp.variants {
            let triggers = match &vdecl.kind {
                VariantKind::Boolean { name, triggers } if name == vname => triggers,
                VariantKind::Exclusive {
                    states, triggers, ..
                } if states.contains(&vname.to_string()) => triggers,
                _ => continue,
            };
            let mut visited = BTreeSet::new();
            for combo in triggers {
                let branches = self.expand_trigger_combo(file, combo, &mut visited);
                trigger_branches.extend(branches);
            }
        }
        let pure_pseudo_element = !trigger_branches.is_empty()
            && trigger_branches.iter().all(|b| {
                !b.pseudo_elements.is_empty()
                    && b.classes.is_empty()
                    && b.pseudos.is_empty()
                    && b.ancestors.is_empty()
            });
        let mut out = Vec::new();
        if !pure_pseudo_element {
            out.push(CssTriggerBranch {
                classes: vec![format!(".v-{}", sanitize_ident(vname))],
                always_on: false,
                ..CssTriggerBranch::default()
            });
        }
        out.extend(trigger_branches);
        out
    }

    pub(super) fn expand_trigger_combo(
        &self,
        file: &str,
        combo: &[TriggerAtom],
        visited: &mut BTreeSet<String>,
    ) -> Vec<CssTriggerBranch> {
        const MAX_TRIGGER_BRANCHES: usize = 256;
        let mut acc = vec![CssTriggerBranch {
            always_on: true,
            ..CssTriggerBranch::default()
        }];
        for atom in combo {
            let atom_branches = self.expand_trigger_atom(file, atom, visited);
            if atom_branches.is_empty() {
                return Vec::new();
            }
            let mut next = Vec::with_capacity(
                acc.len()
                    .saturating_mul(atom_branches.len())
                    .min(MAX_TRIGGER_BRANCHES),
            );
            'outer: for left in &acc {
                for right in &atom_branches {
                    if next.len() >= MAX_TRIGGER_BRANCHES {
                        break 'outer;
                    }
                    next.push(left.merge(right));
                }
            }
            acc = next;
        }
        acc
    }

    pub(super) fn expand_trigger_atom(
        &self,
        file: &str,
        atom: &TriggerAtom,
        visited: &mut BTreeSet<String>,
    ) -> Vec<CssTriggerBranch> {
        if let Some(uq) = paperclip::parse_universal_query_atom(atom) {
            return vec![universal_query_to_css_branch(&uq)];
        }
        match atom {
            TriggerAtom::Bool(true) => vec![CssTriggerBranch {
                always_on: true,
                ..CssTriggerBranch::default()
            }],
            TriggerAtom::Bool(false) => Vec::new(),
            TriggerAtom::Str(s) => {
                let trimmed = s.trim();
                let mut b = CssTriggerBranch::default();
                if let Some(mq) = trimmed.strip_prefix("@media") {
                    b.media.push(mq.trim().to_string());
                } else if let Some(cq) = trimmed.strip_prefix("@container") {
                    b.container.push(cq.trim().to_string());
                } else if let Some(sq) = trimmed.strip_prefix("@supports") {
                    b.supports.push(sq.trim().to_string());
                } else if trimmed == "@starting-style" {
                    b.starting_style = true;
                } else if let Some(pt) = trimmed.strip_prefix("@position-try") {
                    let pt_name = pt.trim();
                    if !pt_name.is_empty() {
                        b.position_try = Some(pt_name.to_string());
                    }
                } else if trimmed.contains('&') {
                    b.ancestors.push(trimmed.to_string());
                } else if trimmed.starts_with("::") {
                    b.pseudo_elements.push(trimmed.to_string());
                } else if trimmed.starts_with(':') || trimmed.starts_with('[') {
                    b.pseudos.push(trimmed.to_string());
                } else if trimmed.starts_with('.') {
                    b.classes.push(trimmed.to_string());
                } else {
                    return Vec::new();
                }
                vec![b]
            }
            TriggerAtom::Reference(path) => {
                let key = format!("{file}::{}", path.display());
                if !visited.insert(key.clone()) {
                    return Vec::new();
                }
                let mut out = Vec::new();
                if let Some((target_file, trig)) = self.graph.resolve_trigger(file, path) {
                    for combo in &trig.combos {
                        out.extend(self.expand_trigger_combo(&target_file, combo, visited));
                    }
                } else if path.segments.len() == 1 {
                    // Portable semantic triggers -> pure zero-JS CSS rules
                    let mut b = CssTriggerBranch::default();
                    match path.segments[0].as_str() {
                        "hover" => {
                            b.pseudos.push(":hover".to_string());
                            out.push(b);
                        }
                        "press" | "active" => {
                            b.pseudos.push(":active".to_string());
                            out.push(b);
                        }
                        "focus" => {
                            b.pseudos.push(":focus-visible".to_string());
                            out.push(b);
                        }
                        "focusWithin" => {
                            let mut b1 = CssTriggerBranch::default();
                            b1.pseudos.push(":focus-within".to_string());
                            out.push(b1);
                            let mut b2 = CssTriggerBranch::default();
                            b2.pseudos.push(":has(:focus-visible)".to_string());
                            out.push(b2);
                        }
                        "open" => {
                            for p in [":open", ":popover-open", "[open]"] {
                                let mut ob = CssTriggerBranch::default();
                                ob.pseudos.push(p.to_string());
                                out.push(ob);
                            }
                        }
                        "disabled" => {
                            for p in [":disabled", "[aria-disabled=\"true\"]"] {
                                let mut db = CssTriggerBranch::default();
                                db.pseudos.push(p.to_string());
                                out.push(db);
                            }
                        }
                        "checked" => {
                            for p in [":checked", "[aria-checked=\"true\"]"] {
                                let mut cb = CssTriggerBranch::default();
                                cb.pseudos.push(p.to_string());
                                out.push(cb);
                            }
                        }
                        "dark" => {
                            b.media.push("(prefers-color-scheme: dark)".to_string());
                            out.push(b);
                        }
                        "light" => {
                            b.media.push("(prefers-color-scheme: light)".to_string());
                            out.push(b);
                        }
                        "highContrast" => {
                            b.media.push("(prefers-contrast: more)".to_string());
                            out.push(b);
                        }
                        "reducedMotion" | "reduced_motion" => {
                            b.media.push("(prefers-reduced-motion: reduce)".to_string());
                            out.push(b);
                        }
                        "reducedTransparency" => {
                            b.media.push("(prefers-reduced-transparency: reduce)".to_string());
                            out.push(b);
                        }
                        "rtl" => {
                            b.pseudos.push(":dir(rtl)".to_string());
                            out.push(b);
                        }
                        "compact" => {
                            b.media.push("(width < 640px)".to_string());
                            out.push(b);
                        }
                        "expanded" => {
                            b.media.push("(width >= 1024px)".to_string());
                            out.push(b);
                        }
                        _ => {}
                    }
                }
                visited.remove(&key);
                out
            }
            TriggerAtom::Call { .. } | TriggerAtom::Compare { .. } => Vec::new(),
        }
    }

    pub(super) fn collect_owned_elements_recursive<'b>(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &'b ElementNode,
        out: &mut Vec<(&'b ElementNode, String)>,
    ) {
        let el_class = scoped_class(&comp.name, &el.tag, &el.id);
        out.push((el, el_class));
        for child in &el.children {
            match child {
                ChildNode::Element(child_el) => {
                    // Only descend into host DOM elements owned by this component (not nested component invocations).
                    let is_component_call = self
                        .graph
                        .resolve_component(file, child_el.namespace.as_deref(), &child_el.tag)
                        .is_some();
                    if !is_component_call {
                        self.collect_owned_elements_recursive(file, comp, child_el, out);
                    }
                }
                ChildNode::Slot { children, .. } => {
                    for fb in children {
                        if let ChildNode::Element(fb_el) = fb {
                            let is_component_call = self
                                .graph
                                .resolve_component(file, fb_el.namespace.as_deref(), &fb_el.tag)
                                .is_some();
                            if !is_component_call {
                                self.collect_owned_elements_recursive(file, comp, fb_el, out);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_stop_css_decls(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        state: &str,
    ) -> BTreeMap<String, String> {
        let mut decls = BTreeMap::new();
        for s in &el.styles {
            let matches_stop = if state == "*" || state == "base" {
                s.variant_combos.is_empty()
            } else {
                s.variant_combos
                    .iter()
                    .any(|c| c.len() == 1 && c[0] == state)
            };
            if !matches_stop {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            let mut expanded: Vec<(String, String)> = Vec::new();
            for (k, (raw_var, resolved)) in flat {
                let resolved = self.resolve_expr_assets(file, &resolved);
                if let Some(var_name) = raw_var {
                    let css_prop = canonical_css_prop(&k);
                    expanded.push((
                        css_prop,
                        format_css_var_with_fallback(
                            &var_name,
                            &format_css_prop_value(&k, &resolved),
                        ),
                    ));
                } else {
                    expand_structured_css_decl(&k, &resolved, &mut expanded);
                }
            }
            for (css_k, css_v) in expanded {
                decls.insert(css_k, css_v);
            }
        }
        decls
    }

    pub(super) fn extract_element_animation_delay(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
    ) -> Option<f64> {
        let mut delay = None;
        for s in &el.styles {
            if !s.variant_combos.is_empty() {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            for (k, (_raw_var, resolved)) in flat {
                let prop = canonical_css_prop(&k);
                if prop == "animation-delay" || prop == "delay" {
                    if let Some(secs) = expr_to_seconds(&resolved) {
                        delay = Some(secs.max(0.0));
                    }
                }
            }
        }
        delay
    }

    pub(super) fn expand_variant_target_selectors(
        &self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
        el_class: &str,
        variant_name: &str,
    ) -> Vec<String> {
        let branches = self.expand_variant_to_css_branches(file, comp, variant_name);
        if branches.is_empty() {
            let s = if el_class == root_class {
                format!(".{root_class}.v-{}", sanitize_ident(variant_name))
            } else {
                format!(".{root_class}.v-{} .{el_class}", sanitize_ident(variant_name))
            };
            vec![s]
        } else {
            branches
                .into_iter()
                .map(|b| {
                    let mods = format!("{}{}", b.classes.join(""), b.pseudos.join(""));
                    if el_class == root_class {
                        format!(".{root_class}{mods}")
                    } else {
                        format!(".{root_class}{mods} .{el_class}")
                    }
                })
                .collect()
        }
    }

    pub(super) fn push_or_merge_animation_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        media: Option<String>,
        animation_val: String,
        animation_timeline: Option<String>,
    ) {
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
                && r.declarations.iter().any(|(k, _)| k == "animation")
        }) {
            if let Some((_, cur)) = existing.declarations.iter_mut().find(|(k, _)| k == "animation")
            {
                cur.push_str(", ");
                cur.push_str(&animation_val);
            }
            if let Some(tl) = animation_timeline {
                if let Some((_, cur_tl)) = existing
                    .declarations
                    .iter_mut()
                    .find(|(k, _)| k == "animation-timeline")
                {
                    cur_tl.push_str(", ");
                    cur_tl.push_str(&tl);
                } else {
                    existing
                        .declarations
                        .push(("animation-timeline".to_string(), tl));
                }
            }
            return;
        }
        let mut decls = vec![("animation".to_string(), animation_val)];
        if let Some(tl) = animation_timeline {
            decls.push(("animation-timeline".to_string(), tl));
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: decls,
        });
    }

    pub(super) fn push_reduced_motion_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        prop: &str,
        value: &str,
    ) {
        let media = Some("(prefers-reduced-motion: reduce)".to_string());
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
        }) {
            if !existing.declarations.iter().any(|(k, _)| k == prop) {
                existing
                    .declarations
                    .push((prop.to_string(), value.to_string()));
            }
            return;
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: vec![(prop.to_string(), value.to_string())],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_element_keyframes(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        el_idx: usize,
        kf_prefix: &str,
        track_idx: usize,
        stops: &[(f64, String, Option<String>)],
        duration_secs: f64,
        allow_empty_legacy_root: bool,
    ) -> Option<(String, Vec<CompiledHtmlTimelineKeyframe>)> {
        // 1. Collect all non-base stop declarations first so `*` base stops emit ONLY animated properties!
        let mut non_base_decls: Vec<Option<BTreeMap<String, String>>> =
            Vec::with_capacity(stops.len());
        let mut animated_props = BTreeSet::new();
        for (_, st, _) in stops {
            if st == "*" || st == "base" {
                non_base_decls.push(None);
            } else {
                let d = self.collect_stop_css_decls(file, comp, el, st);
                for k in d.keys() {
                    animated_props.insert(k.clone());
                }
                non_base_decls.push(Some(d));
            }
        }
        let has_any_stop = !animated_props.is_empty();
        if !has_any_stop && !allow_empty_legacy_root {
            return None;
        }

        let base_filtered = if has_any_stop {
            let raw_base = self.collect_stop_css_decls(file, comp, el, "*");
            raw_base
                .into_iter()
                .filter(|(k, _)| css_prop_family_matches(k, &animated_props))
                .collect::<BTreeMap<_, _>>()
        } else {
            self.collect_stop_css_decls(file, comp, el, "*")
        };

        let kf_name = if el_idx == 0 {
            format!("{kf_prefix}_{}_{track_idx}", sanitize_ident(&comp.name))
        } else {
            format!(
                "{kf_prefix}_{}_{}_{el_idx}_{track_idx}",
                sanitize_ident(&comp.name),
                sanitize_ident(el.name.as_deref().unwrap_or(&el.tag))
            )
        };

        let mut kf = format!("@keyframes {kf_name} {{\n");
        let mut timeline_keyframes = Vec::new();
        for (s_idx, (pct, st, _inline_in)) in stops.iter().enumerate() {
            let decls = match non_base_decls[s_idx].as_ref() {
                Some(d) => d.clone(),
                None => base_filtered.clone(),
            };
            if decls.is_empty() && !allow_empty_legacy_root {
                continue;
            }
            // Inline `with <curve>` on stop `s_idx + 1` governs arrival at `s_idx + 1` (segment `s_idx -> s_idx + 1`),
            // falling back to a matching `transition st -> next_st` block.
            let seg_timing = stops.get(s_idx + 1).and_then(|(_, next_st, next_inline)| {
                next_inline
                    .clone()
                    .or_else(|| self.resolve_segment_timing_fn(file, comp, st, next_st))
            });
            kf.push_str(&format!("  {}% {{\n", format_number(*pct)));
            let prop_names: Vec<String> = decls.keys().cloned().collect();
            for (k, v) in decls {
                kf.push_str(&format!("    {k}: {v};\n"));
            }
            if let Some(ref tf) = seg_timing {
                kf.push_str(&format!("    animation-timing-function: {tf};\n"));
            }
            kf.push_str("  }\n");
            if !prop_names.is_empty() {
                timeline_keyframes.push(CompiledHtmlTimelineKeyframe {
                    id: format!(
                        "kf-{kf_prefix}-{track_idx}-{}-{s_idx}",
                        sanitize_ident(&el.id)
                    ),
                    node_id: el.id.clone(),
                    time_seconds: (pct / 100.0) * duration_secs,
                    properties: prop_names,
                    easing: seg_timing,
                });
            }
        }
        kf.push('}');
        self.keyframes.push(kf);
        Some((kf_name, timeline_keyframes))
    }

    pub(super) fn collect_resolved_transition_props(
        &self,
        file: &str,
        tr: &TransitionDecl,
    ) -> Vec<(String, Expr)> {
        let mut out = Vec::new();
        if let Some(ref ext) = tr.extends {
            if let Some((preset_file, preset)) = self.graph.resolve_transition(file, ext) {
                for p in &preset.props {
                    out.push((
                        p.name.clone(),
                        self.graph.resolve_expr(&preset_file, &p.value),
                    ));
                }
            }
        }
        for p in &tr.props {
            out.push((p.name.clone(), self.graph.resolve_expr(file, &p.value)));
        }
        out
    }

    pub(super) fn resolve_segment_timing_fn(
        &self,
        file: &str,
        comp: &ComponentDecl,
        from_state: &str,
        to_state: &str,
    ) -> Option<String> {
        for tr in &comp.transitions {
            let matches = (tr.from == from_state && tr.to == to_state)
                || (tr.bidirectional && tr.from == to_state && tr.to == from_state);
            if !matches {
                continue;
            }
            let mut found = None;
            for (name, resolved) in self.collect_resolved_transition_props(file, tr) {
                if name == "motion" || name == "easing" {
                    found = Some(motion_expr_to_css_timing_fn(&resolved));
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    pub(super) fn emit_component_transitions(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
    ) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (t_idx, tr) in comp.transitions.iter().enumerate() {
            let mut css_transition = None;
            let mut duration_secs = 0.6_f64;
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut has_duration = false;
            for (name, val) in self.collect_resolved_transition_props(file, tr) {
                match name.as_str() {
                    "motion" => {
                        css_transition = Some(motion_expr_to_css_transition(&val));
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                            has_duration = true;
                        }
                    }
                    "easing" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    _ => {}
                }
            }
            if css_transition.is_none() && (has_duration || tr.from == "enter") {
                css_transition = Some(format!(
                    "all {}s {easing}",
                    format_number(duration_secs)
                ));
            }

            // Directional multi-stage transition waypoints (`transition * -> done { duration: 1.4s; 25% -> ignite with spring(...); 70% -> blastoff }`)
            if !tr.stops.is_empty() && tr.to != "*" {
                let mut full_stops: Vec<(f64, String, Option<String>)> = Vec::new();
                full_stops.push((0.0, tr.from.clone(), None));
                for stop in &tr.stops {
                    let inline_tf = stop.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    full_stops.push((blend_stop_percent(&stop.at), stop.state.clone(), inline_tf));
                }
                if full_stops
                    .last()
                    .is_none_or(|(p, _, _)| (*p - 100.0).abs() > 0.01)
                {
                    full_stops.push((100.0, tr.to.clone(), None));
                }
                full_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

                let mut keyframe_names = Vec::new();
                let mut timeline_keyframes = Vec::new();
                let mut animated_child_ordinal = 0_usize;
                for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                    let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                        file,
                        comp,
                        el,
                        el_idx,
                        "pc_tr",
                        t_idx,
                        &full_stops,
                        duration_secs,
                        false,
                    ) else {
                        continue;
                    };
                    let explicit_delay = self
                        .extract_element_animation_delay(file, comp, el)
                        .unwrap_or(0.0);
                    let total_delay =
                        explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                    animated_child_ordinal += 1;
                    keyframe_names.push(kf_name.clone());
                    timeline_keyframes.extend(el_kfs);

                    let selector = self
                        .expand_variant_target_selectors(file, comp, root_class, el_class, &tr.to)
                        .join(", ");
                    let layer = self.base_rule_layer();
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        "1",
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    self.push_reduced_motion_rule(selector, layer, "animation-duration", "0.01ms");
                }
                if !keyframe_names.is_empty() {
                    self.timelines.push(CompiledHtmlTimeline {
                        id: format!("tr-{}-{}", sanitize_ident(&comp.name), t_idx),
                        name: Some(tr.to.clone()),
                        component_name: comp.name.clone(),
                        root_class: root_class.to_string(),
                        driver: "transition".to_string(),
                        duration_seconds: duration_secs,
                        loop_mode: "once".to_string(),
                        easing,
                        when_variant: Some(tr.to.clone()),
                        keyframe_names,
                        stops: build_timeline_stops(&format!("tr-{t_idx}"), &full_stops, duration_secs),
                        keyframes: timeline_keyframes,
                    });
                }
                continue;
            }

            if let Some(t_val) = css_transition {
                let layer = self.base_rule_layer();
                let mut decls = vec![("transition".to_string(), t_val)];
                if tr.from == "enter" {
                    decls.push(("transition-behavior".to_string(), "allow-discrete".to_string()));
                }
                let selector = format!(".{root_class}");
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: layer.clone(),
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: decls,
                });
                self.push_reduced_motion_rule(selector, layer, "transition-duration", "0.01ms");
            }
        }
    }

    pub(super) fn emit_component_blends(&mut self, file: &str, comp: &ComponentDecl, root_class: &str) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (idx, blend) in comp.blends.iter().enumerate() {
            if blend.stops.is_empty() {
                continue;
            }
            let mut duration_secs = 2.0_f64;
            let mut loop_mode = "loop".to_string();
            let mut css_iter = "infinite".to_string();
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut when_variant: Option<String> = None;

            for prop in &blend.props {
                let val = self.graph.resolve_expr(file, &prop.value);
                match prop.name.as_str() {
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                        }
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    "loop" => match &val {
                        Expr::Bool(false) => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Bool(true) => {
                            loop_mode = "loop".to_string();
                            css_iter = "infinite".to_string();
                        }
                        Expr::Number(n) if *n <= 1.0 => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Number(n) => {
                            loop_mode = "loop".to_string();
                            css_iter = format_number(*n);
                        }
                        other => {
                            let s = other.as_str_like().unwrap_or("infinite").to_lowercase();
                            match s.as_str() {
                                "once" | "none" | "1" => {
                                    loop_mode = "once".to_string();
                                    css_iter = "1".to_string();
                                }
                                "pingpong" | "alternate" | "bounce" => {
                                    loop_mode = "pingpong".to_string();
                                    css_iter = "infinite alternate".to_string();
                                }
                                _ => {
                                    loop_mode = "loop".to_string();
                                    css_iter = "infinite".to_string();
                                }
                            }
                        }
                    },
                    "easing" | "motion" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "when" => {
                        if let Some(v) = val.as_str_like() {
                            when_variant = Some(v.to_string());
                        }
                    }
                    _ => {}
                }
            }

            let is_scroll_or_view =
                blend.driver.contains("scroll") || blend.driver.contains("view");
            let matched_prop = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| p.name == blend.driver);
            let is_prop_driver = !is_scroll_or_view && blend.driver != "time" && matched_prop.is_some();
            let is_time = blend.driver == "time" || (!is_scroll_or_view && !is_prop_driver);

            let prop_css_var = if let Some(prop_decl) = matched_prop {
                if is_prop_driver {
                    let var_name = format!("--pc-{}", sanitize_css_var(&blend.driver));
                    self.current_dynamic_vars
                        .insert(blend.driver.clone(), var_name.clone());
                    let default_num = prop_decl
                        .default
                        .as_ref()
                        .map(|e| self.graph.resolve_expr(file, e))
                        .and_then(|e| e.as_f64())
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0);
                    Some((var_name, default_num))
                } else {
                    None
                }
            } else {
                None
            };

            let mut parsed_stops: Vec<(f64, String, Option<String>)> = blend
                .stops
                .iter()
                .map(|s| {
                    let inline_tf = s.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    (blend_stop_percent(&s.at), s.state.clone(), inline_tf)
                })
                .collect();
            parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut keyframe_names = Vec::new();
            let mut timeline_keyframes = Vec::new();
            let mut animated_child_ordinal = 0_usize;

            for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                    file,
                    comp,
                    el,
                    el_idx,
                    "pc_blend",
                    idx,
                    &parsed_stops,
                    duration_secs,
                    el_idx == 0 && is_scroll_or_view,
                ) else {
                    continue;
                };
                let explicit_delay = self
                    .extract_element_animation_delay(file, comp, el)
                    .unwrap_or(0.0);
                let total_delay =
                    explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                animated_child_ordinal += 1;
                keyframe_names.push(kf_name.clone());
                timeline_keyframes.extend(el_kfs);

                let layer = self.base_rule_layer();
                let selector = if let Some(ref wv) = when_variant {
                    self.expand_variant_target_selectors(file, comp, root_class, el_class, wv)
                        .join(", ")
                } else {
                    format!(".{el_class}")
                };

                if is_scroll_or_view {
                    let timeline = if blend.driver.contains("scroll") {
                        "scroll()"
                    } else {
                        "view()"
                    };
                    self.push_or_merge_animation_rule(
                        selector,
                        layer,
                        None,
                        format!("{kf_name} linear both"),
                        Some(timeline.to_string()),
                    );
                } else if let Some((ref var_name, default_num)) = prop_css_var {
                    // Classic zero-JS continuous prop scrub: paused 1s linear animation scrubbed via negative delay!
                    let anim_val = format!(
                        "{kf_name} 1s linear calc(clamp(0, var({var_name}, {}), 0.9999) * -1s) 1 both paused",
                        format_number(default_num)
                    );
                    self.push_or_merge_animation_rule(selector, layer, None, anim_val, None);
                } else if is_time {
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        &css_iter,
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    if loop_mode != "once" {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-play-state",
                            "paused",
                        );
                    } else {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-duration",
                            "0.01ms",
                        );
                    }
                }
            }

            if !keyframe_names.is_empty() {
                self.timelines.push(CompiledHtmlTimeline {
                    id: format!("blend-{}-{idx}", sanitize_ident(&comp.name)),
                    name: blend.name.clone(),
                    component_name: comp.name.clone(),
                    root_class: root_class.to_string(),
                    driver: blend.driver.clone(),
                    duration_seconds: if is_prop_driver { 1.0 } else { duration_secs },
                    loop_mode,
                    easing,
                    when_variant,
                    keyframe_names,
                    stops: build_timeline_stops(
                        &format!("stop-{idx}"),
                        &parsed_stops,
                        if is_prop_driver { 1.0 } else { duration_secs },
                    ),
                    keyframes: timeline_keyframes,
                });
            }
        }
    }
}


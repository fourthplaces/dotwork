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

mod elements;
mod helpers;
mod motion;
mod styles;
mod tokens_variants;

pub(super) use helpers::*;

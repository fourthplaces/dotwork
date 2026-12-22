use super::super::*;
use super::*;

impl<'a> CssLowerCtx<'a> {
    pub(in crate::css) fn emit_style_rule(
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

    pub(in crate::css) fn emit_inherited_nested_styles(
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

    pub(in crate::css) fn collect_extended_nested_styles(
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
    pub(in crate::css) fn flatten_style_for_css(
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

    pub(in crate::css) fn flatten_style_css_inner(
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
    pub(in crate::css) fn resolve_expr_for_css(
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
    pub(in crate::css) fn resolve_token_expr_for_css(&mut self, from_file: &str, expr: &Expr, depth: usize) -> Expr {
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
    pub(in crate::css) fn rewrite_raw_css_vars(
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
    pub(in crate::css) fn resolve_props_in_raw_css(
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

    pub(in crate::css) fn register_dynamic_prop_path(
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

    pub(in crate::css) fn prop_path_css_var_expr(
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

}

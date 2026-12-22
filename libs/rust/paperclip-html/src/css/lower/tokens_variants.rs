use super::super::*;
use super::*;

impl<'a> CssLowerCtx<'a> {
    /// Emit CSS custom-property override rules for every `token variant <combo> { ... }` block
    /// across the loaded graph (both manual `[data-pc-variant~="..."]` global modes AND
    /// trigger-backed `@media` / `@container` / `@supports` global variants).
    pub(in crate::css) fn emit_token_variant_rules(&mut self) {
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
    pub(in crate::css) fn emit_typed_token_property_rules(&mut self) {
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
    pub(in crate::css) fn emit_exported_public_styles(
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

    pub(in crate::css) fn emit_exported_style_block(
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

    pub(in crate::css) fn expand_doc_variant_for_tokens(&self, file: &str, vpath: &RefPath) -> Vec<CssTriggerBranch> {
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
    pub(in crate::css) fn expand_variant_to_css_branches(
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

    pub(in crate::css) fn expand_trigger_combo(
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

    pub(in crate::css) fn expand_trigger_atom(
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
}

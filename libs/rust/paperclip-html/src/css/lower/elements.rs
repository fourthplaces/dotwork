use super::super::*;
use super::*;

impl<'a> CssLowerCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::css) fn lower_element(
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
    pub(in crate::css) fn lower_child_into(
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

    pub(in crate::css) fn resolve_html_attr_value(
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
}

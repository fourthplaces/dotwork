use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn emit_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        is_root: bool,
        parent_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        motion_plan: &ComposeMotionPlan,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        let merged_typo = parent_typo.merged_with(&extract_typography(self.graph, file, &el.styles));

        // Typed subtree mode remapping (`mode: t.block`, `mode: [t.dark, t.block]`) via CompositionLocalProvider
        let mode_list: Vec<String> = el
            .args
            .iter()
            .find(|(k, _)| k == "mode")
            .map(|(_, v)| {
                self.graph
                    .resolve_mode_arg(file, v)
                    .into_iter()
                    .filter_map(|r| r.ok().map(|(_, raw_name)| raw_name))
                    .collect()
            })
            .unwrap_or_default();
        if !mode_list.is_empty() {
            if let Some(theme_info) = self.env_themes.values().next().cloned() {
                self.require_import("androidx.compose.runtime.CompositionLocalProvider");
                let quoted: Vec<String> = mode_list
                    .iter()
                    .map(|m| format!("\"{}\"", escape_kotlin_str(m)))
                    .collect();
                out.push_str(&format!(
                    "{pad}CompositionLocalProvider({} provides {}.current.withModes(listOf({}))) {{\n",
                    theme_info.local_name,
                    theme_info.local_name,
                    quoted.join(", ")
                ));
                let mut el_without_mode = el.clone();
                el_without_mode.args.retain(|(k, _)| k != "mode");
                self.emit_element(
                    file,
                    comp,
                    &el_without_mode,
                    indent + 1,
                    is_root,
                    parent_typo,
                    override_surface,
                    motion_plan,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
        }

        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            // Cross-target engine mount (`platform-adapter` native binding OR `portable-gpu` `DotworkView`)
            if let Some(target_doc) = self.graph.documents.get(&target_file) {
                let child_target = target_doc.effective_target();
                if !matches!(child_target, "any" | "compose" | "html" | "swiftui") {
                    if let Some(binding) = self.options.platform_bindings.get(child_target) {
                        if let Some(ref imp) = binding.import {
                            if is_valid_kotlin_import(imp) {
                                self.require_import(imp.clone());
                            }
                        }
                        let view_name = binding
                            .view
                            .as_deref()
                            .filter(|v| crate::is_valid_native_type_ident(v))
                            .map(|v| v.trim().to_string())
                            .unwrap_or_else(|| pascal_case(&target_comp.name));
                        let mut call_args = Vec::new();
                        for (k, v) in &el.args {
                            if matches!(k.as_str(), "id" | "class" | "className" | "mode")
                                || !crate::is_valid_native_type_ident(k)
                            {
                                continue;
                            }
                            let val = self.kotlin_prop_or_expr(file, comp, v, None);
                            call_args.push(format!("{k} = {val}"));
                        }
                        let mount_override =
                            override_surface.element_parts.get(&el.id).map(String::as_str);
                        let empty_base = BTreeMap::new();
                        let mod_s = self
                            .resolve_element_styles(
                                file,
                                comp,
                                el,
                                &empty_base,
                                is_root,
                                mount_override,
                                motion_plan,
                                ComposeStyleRouting::default(),
                            )
                            .mod_chain;
                        call_args.push(format!("modifier = {mod_s}"));
                        if el.children.is_empty() {
                            out.push_str(&format!("{pad}{view_name}({})\n", call_args.join(", ")));
                        } else {
                            out.push_str(&format!("{pad}{view_name}({}) {{\n", call_args.join(", ")));
                            for c in &el.children {
                                self.emit_child(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    &merged_typo,
                                    override_surface,
                                    motion_plan,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}\n"));
                        }
                        return;
                    }
                    let bundle_stem = std::path::Path::new(&target_file)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&target_comp.name);
                    let mut entries = Vec::new();
                    for (k, v) in &el.args {
                        let val = self.kotlin_expr(file, v, None);
                        entries.push(format!("\"{}\" to {val}", escape_kotlin_str(k)));
                    }
                    let safe_stem = escape_kotlin_str(bundle_stem);
                    let mut mount_args = vec![format!("bundleName = \"{safe_stem}\"")];
                    if !entries.is_empty() {
                        mount_args.push(format!("params = mapOf({})", entries.join(", ")));
                    }
                    let mount_override =
                        override_surface.element_parts.get(&el.id).map(String::as_str);
                    let empty_base = BTreeMap::new();
                    let mod_s = self
                        .resolve_element_styles(
                            file,
                            comp,
                            el,
                            &empty_base,
                            is_root,
                            mount_override,
                            motion_plan,
                            ComposeStyleRouting::default(),
                        )
                        .mod_chain;
                    if mod_s != "Modifier" {
                        mount_args.push(format!("modifier = {mod_s}"));
                    }
                    out.push_str(&format!("{pad}DotworkView({})\n", mount_args.join(", ")));
                    return;
                }
            }
            if target_comp.render.is_none() {
                if let Some(sc) = self.extract_compose_script(&target_file, target_comp) {
                    for imp in &sc.imports {
                        if is_valid_kotlin_import(imp) {
                            self.require_import(imp.clone());
                        }
                    }
                    let view_name = sc
                        .controller
                        .as_deref()
                        .filter(|v| crate::is_valid_native_type_ident(v))
                        .map(|v| v.trim().to_string())
                        .unwrap_or_else(|| pascal_case(&target_comp.name));
                    let target_prop_order: Vec<(String, Option<TypeExpr>)> = target_comp
                        .all_props()
                        .into_iter()
                        .filter(|(_, p)| match p.type_expr.as_ref() {
                            Some(TypeExpr::Primitive {
                                primitive: PrimitiveType::Slot,
                            }) => false,
                            Some(TypeExpr::Optional { inner }) => !matches!(
                                inner.as_ref(),
                                TypeExpr::Primitive {
                                    primitive: PrimitiveType::Slot
                                }
                            ),
                            _ => true,
                        })
                        .map(|(_, p)| (p.name.clone(), p.type_expr.clone()))
                        .collect();
                    let mut call_args: Vec<String> = Vec::new();
                    let mut used_arg_keys = BTreeSet::new();
                    for (pname, pty) in &target_prop_order {
                        if let Some((_, v)) = el.args.iter().find(|(k, _)| k == pname) {
                            let val = self.kotlin_prop_or_expr(file, comp, v, pty.as_ref());
                            call_args.push(format!("{pname} = {val}"));
                            used_arg_keys.insert(pname.clone());
                        }
                    }
                    for (k, v) in &el.args {
                        if used_arg_keys.contains(k)
                            || matches!(k.as_str(), "id" | "class" | "className" | "mode")
                            || !crate::is_valid_native_type_ident(k)
                        {
                            continue;
                        }
                        let val = self.kotlin_prop_or_expr(file, comp, v, None);
                        call_args.push(format!("{k} = {val}"));
                    }
                    let mount_override =
                        override_surface.element_parts.get(&el.id).map(String::as_str);
                    let empty_base = BTreeMap::new();
                    let mod_s = self
                        .resolve_element_styles(
                            file,
                            comp,
                            el,
                            &empty_base,
                            is_root,
                            mount_override,
                            motion_plan,
                            ComposeStyleRouting::default(),
                        )
                        .mod_chain;
                    if mod_s != "Modifier" {
                        call_args.push(format!("modifier = {mod_s}"));
                    }

                    let mut named_slots: Vec<(String, Vec<&ChildNode>)> = Vec::new();
                    let mut default_children: Vec<&ChildNode> = Vec::new();
                    for c in &el.children {
                        match c {
                            ChildNode::Insert { name, children, .. } => {
                                if name == "children" || name == "content" {
                                    default_children.extend(children.iter());
                                } else {
                                    named_slots.push((name.clone(), children.iter().collect()));
                                }
                            }
                            other => default_children.push(other),
                        }
                    }
                    for (sname, schildren) in named_slots {
                        if crate::is_valid_native_type_ident(&sname) {
                            let mut slot_buf = String::new();
                            for c in schildren {
                                self.emit_child(
                                    file,
                                    comp,
                                    c,
                                    indent + 2,
                                    &merged_typo,
                                    override_surface,
                                    motion_plan,
                                    None,
                                    &mut slot_buf,
                                );
                            }
                            call_args.push(format!("{sname} = {{\n{slot_buf}{pad}  }}"));
                        }
                    }
                    if default_children.is_empty() {
                        out.push_str(&format!("{pad}{view_name}({})\n", call_args.join(", ")));
                    } else {
                        out.push_str(&format!("{pad}{view_name}({}) {{\n", call_args.join(", ")));
                        for c in default_children {
                            self.emit_child(
                                file,
                                comp,
                                c,
                                indent + 1,
                                &merged_typo,
                                override_surface,
                                motion_plan,
                                None,
                                out,
                            );
                        }
                        out.push_str(&format!("{pad}}}\n"));
                    }
                    return;
                }
            }
            let target_name = pascal_case(&target_comp.name);
            let target_props: BTreeMap<String, Option<TypeExpr>> = target_comp
                .all_props()
                .into_iter()
                .map(|(_, p)| (p.name.clone(), p.type_expr.clone()))
                .collect();
            let mut call_args = Vec::new();
            for (k, v) in &el.args {
                if let Some(pty) = target_props.get(k) {
                    call_args.push(format!(
                        "{k} = {}",
                        self.kotlin_prop_or_expr(file, comp, v, pty.as_ref())
                    ));
                } else if let Some(vd) = target_comp.variants.iter().find(|vd| match &vd.kind {
                    VariantKind::Boolean { name, .. } => name == k,
                    VariantKind::Exclusive { group, .. } => group == k,
                }) {
                    match &vd.kind {
                        VariantKind::Boolean { .. } => {
                            let forwarded_ident = match v {
                                Expr::Keyword(name)
                                    if comp.all_props().iter().any(|(_, p)| p.name == *name)
                                        || comp.variants.iter().any(|pv| {
                                            matches!(&pv.kind, VariantKind::Boolean { name: vn, .. } if vn == name)
                                        }) =>
                                {
                                    Some(name.clone())
                                }
                                Expr::Reference(r)
                                    if r.segments.len() == 1
                                        && (comp
                                            .all_props()
                                            .iter()
                                            .any(|(_, p)| p.name == r.segments[0])
                                            || comp.variants.iter().any(|pv| {
                                                matches!(&pv.kind, VariantKind::Boolean { name: vn, .. } if vn == &r.segments[0])
                                            })) =>
                                {
                                    Some(r.segments[0].clone())
                                }
                                _ => None,
                            };
                            if let Some(ident) = forwarded_ident {
                                call_args.push(format!("{k} = {ident}"));
                            } else {
                                let b = match v {
                                    Expr::Bool(b) => *b,
                                    _ => true,
                                };
                                call_args.push(format!("{k} = {b}"));
                            }
                        }
                        VariantKind::Exclusive { group, .. } => {
                            if let Some(s) = v.as_str_like() {
                                let enum_name = format!("{target_name}{}", pascal_case(group));
                                let entry = s.to_ascii_uppercase().replace('-', "_");
                                call_args.push(format!("{k} = {enum_name}.{entry}"));
                            }
                        }
                    }
                }
            }
            if let Some(fwds) = self
                .current_interactions
                .borrow()
                .forwarded_calls
                .get(&el.id)
                .cloned()
            {
                for (child_param, parent_param) in fwds {
                    call_args.push(format!("{child_param} = {parent_param}"));
                }
            }
            let target_surface = self.build_override_surface(&target_file, target_comp);
            if !target_surface.is_empty() {
                let resolved_ov = paperclip::resolve_instance_overrides(
                    self.graph,
                    &target_file,
                    target_comp,
                    &el.overrides,
                );
                let static_ov = if !resolved_ov.is_empty() {
                    self.kotlin_overrides_expr(file, &target_file, target_comp, &resolved_ov)
                } else {
                    None
                };
                let forwarded_field = override_surface
                    .component_parts
                    .get(&el.id)
                    .map(|(f, _)| f.as_str());
                match (static_ov, forwarded_field) {
                    (Some(st), Some(fwd)) => {
                        call_args.push(format!("overrides = ({st}).merged(overrides.{fwd})"));
                    }
                    (Some(st), None) => {
                        call_args.push(format!("overrides = {st}"));
                    }
                    (None, Some(fwd)) => {
                        call_args.push(format!("overrides = overrides.{fwd} ?: {target_name}Overrides()"));
                    }
                    (None, None) => {}
                }
            }
            if let Some(prov) = self.provenance_modifier(file, &el.id, true) {
                call_args.push(format!("modifier = Modifier{prov}"));
            }
            out.push_str(&format!("{pad}{target_name}({})\n", call_args.join(", ")));
            return;
        }

        let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);

        // Discriminated union narrowing (`when (layout) { is FlexLayout -> ...; is GridLayout -> ... }`)
        if let Some((union_prop, arm_types)) = self.find_union_arms_for_element(file, comp, el) {
            out.push_str(&format!("{pad}when ({union_prop}) {{\n"));
            for (tag, arm_type_name) in arm_types {
                out.push_str(&format!("{pad}    is {arm_type_name} -> {{\n"));
                let container = if tag == "grid" { "Column" } else { "Row" };
                let arrangement = if container == "Column" {
                    "verticalArrangement"
                } else {
                    "horizontalArrangement"
                };
                if let Some(prov) = self.provenance_modifier(file, &el.id, false) {
                    let base_mod = if is_root { "modifier" } else { "Modifier" };
                    out.push_str(&format!(
                        "{pad}        {container}(modifier = {base_mod}{prov}, {arrangement} = Arrangement.spacedBy({union_prop}.gap)) {{\n"
                    ));
                } else {
                    out.push_str(&format!(
                        "{pad}        {container}({arrangement} = Arrangement.spacedBy({union_prop}.gap)) {{\n"
                    ));
                }
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 3,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}        }}\n{pad}    }}\n"));
            }
            out.push_str(&format!("{pad}}}\n"));
            return;
        }

        let base = collect_base_style_decls(el);
        let mut is_passthrough_composable = false;
        let container = match el.tag.as_str() {
            "Column" | "Row" | "Box" | "Surface" | "Card" | "Scaffold" | "TopAppBar"
            | "CenterAlignedTopAppBar" | "NavigationBar" | "NavigationBarItem"
            | "ModalBottomSheet" | "LazyColumn" | "LazyRow" | "LazyVerticalGrid" | "Button"
            | "Icon" | "Image" | "TextField" | "Switch" | "Slider"
            | "CircularProgressIndicator" | "Spacer" | "HorizontalDivider" | "DotworkView" => {
                el.tag.as_str()
            }
            _ => {
                let is_strict = self.options.strict_native
                    || self
                        .graph
                        .documents
                        .get(file)
                        .is_some_and(|d| d.effective_target() == "compose");
                let is_raw_html_tag = matches!(
                    el.tag.as_str(),
                    "div"
                        | "span"
                        | "p"
                        | "article"
                        | "section"
                        | "header"
                        | "footer"
                        | "main"
                        | "nav"
                        | "aside"
                        | "button"
                        | "input"
                        | "textarea"
                        | "select"
                        | "a"
                        | "img"
                        | "ul"
                        | "ol"
                        | "li"
                        | "table"
                        | "form"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                );
                if is_strict && is_raw_html_tag {
                    self.strict_errors.borrow_mut().push(format!(
                        "{}:{}: Raw HTML element `<{}>` cannot be silently translated into fake Jetpack Compose inside `{}` (zero fake-native fallback policy). Author a native Compose composable (`Column`, `Row`, `Box`, `Button`, `Surface`, etc.) or implement a shared Layer 2 `contract`.",
                        file, el.span.line, el.tag, comp.name
                    ));
                    return;
                }
                if el.tag != "Text"
                    && el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                {
                    is_passthrough_composable = true;
                    el.tag.as_str()
                } else {
                    let disp = base.get("display").and_then(|e| e.as_str_like()).unwrap_or("block");
                    let dir = base
                        .get("flexDirection")
                        .or_else(|| base.get("flex-direction"))
                        .and_then(|e| e.as_str_like())
                        .unwrap_or("column");
                    if disp == "flex" && dir == "row" {
                        "Row"
                    } else {
                        "Column"
                    }
                }
            }
        };

        let styles = self.resolve_element_styles(
            file,
            comp,
            el,
            &base,
            is_root,
            this_override_field,
            motion_plan,
            Self::style_routing_for_tag(el.tag.as_str()),
        );

        if self.emit_native_material_element(
            file,
            comp,
            el,
            indent,
            &base,
            &merged_typo,
            override_surface,
            motion_plan,
            this_override_field,
            &styles,
            out,
        ) {
            return;
        }

        let ComposeElementStyles {
            mod_chain,
            resolved_gap,
            ..
        } = styles;

        if is_passthrough_composable {
            let mut pt_args: Vec<String> = el
                .args
                .iter()
                .filter(|(k, _)| {
                    !matches!(k.as_str(), "id" | "class" | "className" | "mode")
                        && crate::is_valid_native_type_ident(k)
                })
                .map(|(k, v)| {
                    let val = self.kotlin_prop_or_expr(file, comp, v, None);
                    format!("{k} = {val}")
                })
                .collect();
            pt_args.push(format!("modifier = {mod_chain}"));
            if el.children.is_empty() {
                out.push_str(&format!("{pad}{container}({})\n", pt_args.join(", ")));
            } else {
                out.push_str(&format!("{pad}{container}({}) {{\n", pt_args.join(", ")));
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 1,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}}}\n"));
            }
            return;
        }

        let sig_presses: Vec<String> = el
            .signals
            .iter()
            .filter(|s| matches!(s.event.as_str(), "press" | "click"))
            .map(|s| format!("on{}?.invoke()", pascal_case(&s.target)))
            .collect();
        let final_mod_chain = if !sig_presses.is_empty() {
            self.require_import("androidx.compose.foundation.clickable");
            let mut sig_disabled = Vec::new();
            for s in &el.signals {
                let name = format!("{}Disabled", s.target);
                if !sig_disabled.contains(&name) {
                    sig_disabled.push(name);
                }
            }
            let enabled_arg = if sig_disabled.is_empty() {
                String::new()
            } else {
                format!("enabled = !({})", sig_disabled.join(" || "))
            };
            format!(
                "{mod_chain}.clickable({enabled_arg}) {{ {} }}",
                sig_presses.join("; ")
            )
        } else {
            mod_chain
        };

        let mut layout_args = vec![format!("modifier = {final_mod_chain}")];
        if let Some(ref gap) = resolved_gap {
            if container == "Row" {
                layout_args.push(format!("horizontalArrangement = Arrangement.spacedBy({gap})"));
            } else if container == "Column" {
                layout_args.push(format!("verticalArrangement = Arrangement.spacedBy({gap})"));
            }
        }
        out.push_str(&format!("{pad}{container}({}) {{\n", layout_args.join(", ")));
        for c in &el.children {
            self.emit_child(
                file,
                comp,
                c,
                indent + 1,
                &merged_typo,
                override_surface,
                motion_plan,
                this_override_field,
                out,
            );
        }
        out.push_str(&format!("{pad}}}\n"));
    }
}

use super::super::*;
use super::*;

impl<'a> SwiftCtx<'a> {
    pub(in crate::swift) fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> SwiftOverrideSurface {
        let mut surface = SwiftOverrideSurface::default();
        let mut used_fields = BTreeSet::new();

        for part in paperclip::collect_overridable_parts(self.graph, file, comp) {
            let field = swift_camel_ident(&part.field_name);
            match part.kind {
                paperclip::OverridablePartKind::Element { .. } => {
                    if used_fields.insert(field.clone()) {
                        surface.element_parts.insert(part.element_id, field.clone());
                        surface.ordered_elements.push(field);
                    }
                }
                paperclip::OverridablePartKind::Component {
                    target_file,
                    target_component,
                    ..
                } => {
                    let is_native_comp = self
                        .graph
                        .documents
                        .get(&target_file)
                        .map(|d| matches!(d.effective_target(), "any" | "swiftui" | "html" | "compose"))
                        .unwrap_or(false);
                    if is_native_comp {
                        let target_has_ov = self
                            .graph
                            .resolve_component(&target_file, None, &target_component)
                            .map(|(_, tc)| {
                                !paperclip::collect_overridable_parts(self.graph, &target_file, tc)
                                    .is_empty()
                                    || tc.variants.iter().any(|v| {
                                        !is_swift_derived_variant(tc, v)
                                            && !is_blend_driven_variant(tc, v)
                                    })
                            })
                            .unwrap_or(false);
                        if target_has_ov && used_fields.insert(field.clone()) {
                            let target_ty = sanitize_swift_type_name(&target_component);
                            surface
                                .component_parts
                                .insert(part.element_id, (field.clone(), target_ty.clone()));
                            surface.ordered_components.push((field, target_ty));
                        }
                    } else if used_fields.insert(field.clone()) {
                        surface.element_parts.insert(part.element_id, field.clone());
                        surface.ordered_elements.push(field);
                    }
                }
            }
        }

        for v in &comp.variants {
            if is_swift_derived_variant(comp, v) || is_blend_driven_variant(comp, v) {
                continue;
            }
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    let mut field = swift_camel_ident(name);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", sanitize_swift_type_name(name));
                        used_fields.insert(field.clone());
                    }
                    surface.bool_variants.insert(name.clone(), field);
                }
                VariantKind::Exclusive { group, .. } => {
                    let enum_name = sanitize_swift_type_name(group);
                    let mut field = swift_camel_ident(group);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", sanitize_swift_type_name(group));
                        used_fields.insert(field.clone());
                    }
                    surface
                        .exclusive_variants
                        .insert(group.clone(), (field, enum_name));
                }
            }
        }

        surface
    }

    /// Collects native SwiftUI interactive bindings (`Binding<T>?`) and action closures
    /// (`(@MainActor () -> Void)?`) for every named interactive control (`Button`, `TextField`,
    /// `Toggle`, `Slider`, `Picker`) inside `render`.
    ///
    /// Naming a layer in `.pc` is the universal Paperclip hook point across targets:
    /// - Web (`paperclip-html`) lowers named layers to typed React part attribute props.
    /// - iOS (`paperclip-native`) lowers named controls to native SwiftUI `Binding` / closures.
    /// - Unnamed controls remain read-only `.constant(...)` / `{}` so existing components keep
    ///   zero-arg `#Preview` and backward-compatible initializers.
    pub(in crate::swift) fn build_swift_interaction_surface(
        &self,
        file: &str,
        comp_name: &str,
        render: &ElementNode,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        used_idents: &mut BTreeSet<String>,
    ) -> SwiftInteractionSurface {
        let mut visited = BTreeSet::new();
        visited.insert((file.to_string(), comp_name.to_string()));
        self.build_swift_interaction_surface_inner(
            file,
            render,
            prop_types,
            used_idents,
            &mut visited,
        )
    }

    pub(in crate::swift) fn build_swift_interaction_surface_inner(
        &self,
        file: &str,
        render: &ElementNode,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        used_idents: &mut BTreeSet<String>,
        visited: &mut BTreeSet<(String, String)>,
    ) -> SwiftInteractionSurface {
        fn reserve_ident(preferred: String, fallback: String, used: &mut BTreeSet<String>) -> String {
            let p = escape_swift_ident(&preferred);
            if used.insert(p.clone()) {
                return p;
            }
            let f = escape_swift_ident(&fallback);
            if used.insert(f.clone()) {
                return f;
            }
            let mut idx = 2usize;
            loop {
                let cand = escape_swift_ident(&format!("{fallback}{idx}"));
                if used.insert(cand.clone()) {
                    return cand;
                }
                idx += 1;
            }
        }

        fn action_ident(raw_name: &str) -> String {
            let camel = swift_camel_ident(raw_name);
            let bytes = camel.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'o'
                && bytes[1] == b'n'
                && bytes[2].is_ascii_uppercase()
            {
                camel
            } else {
                format!("on{}", sanitize_swift_type_name(raw_name))
            }
        }

        fn compose_forwarded_ident(instance_name: &str, child_param: &str) -> String {
            let clean_child = child_param.trim_matches('`');
            let bytes = clean_child.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'o'
                && bytes[1] == b'n'
                && bytes[2].is_ascii_uppercase()
            {
                format!("on{}{}", sanitize_swift_type_name(instance_name), &clean_child[2..])
            } else {
                format!("{}{}", swift_camel_ident(instance_name), sanitize_swift_type_name(clean_child))
            }
        }

        fn infer_picker_selection_type(
            el: &ElementNode,
            prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        ) -> String {
            let Some((_, v)) = el
                .args
                .iter()
                .find(|(k, _)| k == "selection" || k == "value")
            else {
                return "String".to_string();
            };
            match v {
                Expr::Keyword(k) => prop_types
                    .get(k)
                    .map(|(_, ty)| ty.trim_end_matches('?').to_string())
                    .unwrap_or_else(|| "String".to_string()),
                Expr::Reference(r) if r.segments.len() == 1 => prop_types
                    .get(&r.segments[0])
                    .map(|(_, ty)| ty.trim_end_matches('?').to_string())
                    .unwrap_or_else(|| "String".to_string()),
                Expr::Number(n) => {
                    if n.fract() == 0.0 {
                        "Int".to_string()
                    } else {
                        "Double".to_string()
                    }
                }
                _ => "String".to_string(),
            }
        }

        fn walk(
            ctx: &SwiftCtx<'_>,
            file: &str,
            el: &ElementNode,
            root_id: &str,
            prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
            used: &mut BTreeSet<String>,
            visited: &mut BTreeSet<(String, String)>,
            out: &mut SwiftInteractionSurface,
        ) {
            if let Some((target_file, target_comp)) =
                ctx.graph
                    .resolve_component(file, el.namespace.as_deref(), &el.tag)
            {
                // Forward named child component's interaction hooks onto the parent component!
                if let Some(ref inst_name) = el.name {
                    let key = (target_file.clone(), target_comp.name.clone());
                    let is_native_ui_child = ctx
                        .graph
                        .documents
                        .get(&target_file)
                        .is_none_or(|d| matches!(d.effective_target(), "any" | "swiftui" | "html" | "compose"));
                    if is_native_ui_child && !visited.contains(&key) {
                        if let Some(ref child_render) = target_comp.render {
                            visited.insert(key.clone());
                            let mut child_prop_types: BTreeMap<String, (Option<TypeExpr>, String)> =
                                BTreeMap::new();
                            let mut child_used: BTreeSet<String> = [
                                "overrides".to_string(),
                                "content".to_string(),
                                "body".to_string(),
                                "id".to_string(),
                            ]
                            .into_iter()
                            .collect();
                            for (_, p) in target_comp.all_props() {
                                let base_ty = match &p.type_expr {
                                    Some(te) => ctx.swift_type_for_expr(te),
                                    None => infer_swift_type_from_default(p.default.as_ref()),
                                };
                                let full_ty = if p.optional && !base_ty.ends_with('?') {
                                    format!("{base_ty}?")
                                } else {
                                    base_ty
                                };
                                child_prop_types.insert(p.name.clone(), (p.type_expr.clone(), full_ty));
                                child_used.insert(escape_swift_ident(&p.name));
                            }
                            for v in &target_comp.variants {
                                if !is_swift_derived_variant(target_comp, v)
                                    && !is_blend_driven_variant(target_comp, v)
                                {
                                    match &v.kind {
                                        VariantKind::Boolean { name, .. } => {
                                            child_used.insert(escape_swift_ident(name));
                                        }
                                        VariantKind::Exclusive { group, .. } => {
                                            child_used.insert(escape_swift_ident(group));
                                        }
                                    }
                                }
                            }
                            let child_surface = ctx.build_swift_interaction_surface_inner(
                                &target_file,
                                child_render,
                                &child_prop_types,
                                &mut child_used,
                                visited,
                            );
                            visited.remove(&key);
                            if !child_surface.params.is_empty() {
                                let mut pairs = Vec::with_capacity(child_surface.params.len());
                                for cp in child_surface.params {
                                    let pref = compose_forwarded_ident(inst_name, &cp.ident);
                                    let fb = format!("{pref}Hook");
                                    let parent_ident = reserve_ident(pref, fb, used);
                                    out.params.push(SwiftInteractionParam {
                                        ident: parent_ident.clone(),
                                        swift_type: cp.swift_type,
                                    });
                                    pairs.push((cp.ident, parent_ident));
                                }
                                out.forwarded_calls.insert(el.id.clone(), pairs);
                            }
                        }
                    }
                }
            } else if let Some(raw_name) = el.name.as_ref().filter(|_| el.signals.is_empty()) {
                match el.tag.as_str() {
                    "Button" => {
                        let (pref, fb) = if el.id == root_id && raw_name == "root" {
                            ("onTap".to_string(), "onRootTap".to_string())
                        } else {
                            let act = action_ident(raw_name);
                            (act.clone(), format!("{act}Tap"))
                        };
                        let ident = reserve_ident(pref, fb, used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "(@MainActor () -> Void)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "TextField" | "SecureField" => {
                        let base = swift_camel_ident(raw_name);
                        let bind_ident =
                            reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: bind_ident.clone(),
                            swift_type: "Binding<String>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), bind_ident);

                        let sub_pref = format!("on{}Submit", sanitize_swift_type_name(raw_name));
                        let sub_ident =
                            reserve_ident(sub_pref.clone(), format!("{sub_pref}Action"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: sub_ident.clone(),
                            swift_type: "(@MainActor () -> Void)?".to_string(),
                        });
                        out.element_submit.insert(el.id.clone(), sub_ident);
                    }
                    "TextEditor" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<String>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Toggle" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Bool>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Slider" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Double>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Stepper" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Int>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Picker" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        let sel_ty = infer_picker_selection_type(el, prop_types);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: format!("Binding<{sel_ty}>?"),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    _ => {}
                }
            }
            for child in &el.children {
                match child {
                    ChildNode::Element(cel) => {
                        walk(ctx, file, cel, root_id, prop_types, used, visited, out);
                    }
                    ChildNode::Slot { children, .. } => {
                        for fb in children {
                            if let ChildNode::Element(fel) = fb {
                                walk(ctx, file, fel, root_id, prop_types, used, visited, out);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut surface = SwiftInteractionSurface::default();
        walk(
            self,
            file,
            render,
            &render.id,
            prop_types,
            used_idents,
            visited,
            &mut surface,
        );
        surface
    }

    pub(in crate::swift) fn emit_swift_overrides_struct(
        &self,
        vis: &str,
        comp_name: &str,
        has_slot: bool,
        surface: &SwiftOverrideSurface,
        out: &mut String,
    ) {
        out.push_str(&format!("{vis}struct {comp_name}Overrides: Sendable {{\n"));
        let mut init_params = Vec::new();
        let mut init_assigns = Vec::new();
        let mut merge_args = Vec::new();

        for field in &surface.ordered_elements {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: PaperclipPartOverride?\n"));
            init_params.push(format!("{ident}: PaperclipPartOverride? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!(
                "{ident}: PaperclipPartOverride.merge(self.{ident}, with: other.{ident})"
            ));
        }
        for (field, target_ty) in &surface.ordered_components {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: {target_ty}Overrides?\n"));
            init_params.push(format!("{ident}: {target_ty}Overrides? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!(
                "{ident}: self.{ident}?.merged(with: other.{ident}) ?? other.{ident}"
            ));
        }
        for field in surface.bool_variants.values() {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: Bool?\n"));
            init_params.push(format!("{ident}: Bool? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!("{ident}: other.{ident} ?? self.{ident}"));
        }
        for (field, enum_ty) in surface.exclusive_variants.values() {
            let ident = escape_swift_ident(field);
            let qual_enum = if has_slot {
                format!("{comp_name}{enum_ty}")
            } else {
                format!("{comp_name}.{enum_ty}")
            };
            out.push_str(&format!("    {vis}var {ident}: {qual_enum}?\n"));
            init_params.push(format!("{ident}: {qual_enum}? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!("{ident}: other.{ident} ?? self.{ident}"));
        }

        out.push_str(&format!(
            "\n    {vis}init(\n        {}\n    ) {{\n{}\n    }}\n",
            init_params.join(",\n        "),
            init_assigns.join("\n")
        ));
        out.push_str(&format!(
            "\n    {vis}func merged(with other: {comp_name}Overrides?) -> {comp_name}Overrides {{\n        guard let other else {{ return self }}\n        return {comp_name}Overrides(\n            {}\n        )\n    }}\n",
            merge_args.join(",\n            ")
        ));
        out.push_str("}\n\n");
    }

    pub(in crate::swift) fn swift_overrides_expr(
        &self,
        caller_file: &str,
        target_file: &str,
        target_comp: &ComponentDecl,
        resolved: &paperclip::ResolvedInstanceOverrides,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let surface = self.build_override_surface(target_file, target_comp);
        if surface.is_empty() {
            return None;
        }
        let target_ty = sanitize_swift_type_name(&target_comp.name);
        let mut args = Vec::new();

        // Swift memberwise / explicit `init(...)` requires arguments in exact declared parameter
        // order: `ordered_elements`, then `ordered_components`, then `bool_variants`, then
        // `exclusive_variants`. Index resolved overrides by normalized Swift field name so
        // multiple overrides on the same instance never emit out of order.
        let mut elem_by_field: BTreeMap<String, &paperclip::ResolvedNodeOverride> = BTreeMap::new();
        for (field_raw, node_ov) in &resolved.elements {
            elem_by_field.insert(swift_camel_ident(field_raw), node_ov);
        }
        for field in &surface.ordered_elements {
            let Some(node_ov) = elem_by_field.get(field) else {
                continue;
            };
            if let Some(part_expr) =
                self.swift_part_override_expr(caller_file, target_comp, node_ov, prop_types)
            {
                args.push(format!("{}: {part_expr}", escape_swift_ident(field)));
            }
        }

        let mut child_by_field: BTreeMap<String, _> = BTreeMap::new();
        for (field_raw, child_ov) in &resolved.children {
            child_by_field.insert(swift_camel_ident(field_raw), child_ov);
        }
        for (field, _) in &surface.ordered_components {
            let Some(child_ov) = child_by_field.get(field) else {
                continue;
            };
            if let Some((_, child_comp)) = self.graph.resolve_component(
                &child_ov.target_file,
                None,
                &child_ov.target_component,
            ) {
                let mut child_resolved = (*child_ov.nested).clone();
                for v in &child_ov.direct.variants {
                    if !child_resolved.root_variants.contains(v) {
                        child_resolved.root_variants.push(v.clone());
                    }
                }
                // Direct text/style/attr on a named child component maps onto its root element part if named.
                if let Some(root_name) = child_comp.render.as_ref().and_then(|r| r.name.as_deref()) {
                    if !child_ov.direct.styles.is_empty()
                        || !child_ov.direct.attrs.is_empty()
                        || child_ov.direct.text.is_some()
                    {
                        let entry = child_resolved
                            .elements
                            .entry(root_name.to_string())
                            .or_default();
                        entry.styles.extend(child_ov.direct.styles.clone());
                        for (k, v) in &child_ov.direct.attrs {
                            entry.attrs.insert(k.clone(), v.clone());
                        }
                        if child_ov.direct.text.is_some() && entry.text.is_none() {
                            entry.text = child_ov.direct.text.clone();
                        }
                    }
                }
                if let Some(child_expr) = self.swift_overrides_expr(
                    caller_file,
                    &child_ov.target_file,
                    child_comp,
                    &child_resolved,
                    prop_types,
                ) {
                    args.push(format!("{}: {child_expr}", escape_swift_ident(field)));
                }
            }
        }

        if !resolved.root_variants.is_empty() {
            let acts =
                paperclip::resolve_variant_activations(target_comp, &resolved.root_variants);
            for (vname, vfield) in &surface.bool_variants {
                if let Some(is_on) = acts.bool_variants.get(vname) {
                    args.push(format!("{}: {is_on}", escape_swift_ident(vfield)));
                }
            }
            for (group, (gfield, _)) in &surface.exclusive_variants {
                if let Some(state) = acts.exclusive_variants.get(group) {
                    args.push(format!(
                        "{}: .{}",
                        escape_swift_ident(gfield),
                        swift_case_ident(state)
                    ));
                }
            }
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("{target_ty}Overrides({})", args.join(", ")))
        }
    }

    pub(in crate::swift) fn swift_part_override_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        node_ov: &paperclip::ResolvedNodeOverride,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let mut args = Vec::new();
        if let Some(ref txt) = node_ov.text {
            let txt_expr = self.swift_expr_for_type(caller_file, txt, None);
            args.push(format!("text: {txt_expr}"));
        }

        let mut base_decls: BTreeMap<String, Expr> = BTreeMap::new();
        let mut variant_decls: BTreeMap<String, BTreeMap<String, Expr>> = BTreeMap::new();
        for sb in &node_ov.styles {
            if sb.variant_combos.is_empty() {
                for d in &sb.declarations {
                    base_decls.insert(d.name.clone(), d.value.clone());
                }
            } else {
                for combo in &sb.variant_combos {
                    let key = combo.join("+");
                    let entry = variant_decls.entry(key).or_default();
                    for d in &sb.declarations {
                        entry.insert(d.name.clone(), d.value.clone());
                    }
                }
            }
        }

        if let Some(patch) = self.swift_style_patch_expr(caller_file, comp, &base_decls, prop_types)
        {
            args.push(format!("style: {patch}"));
        }

        if !variant_decls.is_empty() {
            let mut entries = Vec::new();
            for (combo, decls) in &variant_decls {
                if let Some(patch) =
                    self.swift_style_patch_expr(caller_file, comp, decls, prop_types)
                {
                    entries.push(format!("\"{}\": {patch}", escape_swift_str(combo)));
                }
            }
            if !entries.is_empty() {
                args.push(format!("variantStyles: [{}]", entries.join(", ")));
            }
        }

        if !node_ov.attrs.is_empty() {
            let mut entries = Vec::new();
            for (k, v) in &node_ov.attrs {
                let resolved = self.graph.resolve_expr(caller_file, v);
                let val_str = match &resolved {
                    Expr::Str(s) => s.clone(),
                    other => format_expr(other),
                };
                entries.push(format!(
                    "\"{}\": \"{}\"",
                    escape_swift_str(k),
                    escape_swift_str(&val_str)
                ));
            }
            args.push(format!("attrs: [{}]", entries.join(", ")));
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("PaperclipPartOverride({})", args.join(", ")))
        }
    }

    pub(in crate::swift) fn swift_style_patch_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        decls: &BTreeMap<String, Expr>,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let mut fields = Vec::new();
        if let Some(v) = decls.get("color") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
            fields.push(format!("color: {expr}"));
        }
        if let Some(v) = decls
            .get("background")
            .or_else(|| decls.get("backgroundColor"))
            .or_else(|| decls.get("background-color"))
        {
            let is_glass = matches!(v, Expr::FunctionCall { name, .. } if name == "glass")
                || matches!(
                    self.graph.resolve_expr(caller_file, v),
                    Expr::FunctionCall { name, .. } if name == "glass"
                );
            if !is_glass {
                let expr =
                    self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
                fields.push(format!("background: {expr}"));
            }
        }
        if let Some(v) = decls.get("opacity") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Number, prop_types);
            fields.push(format!("opacity: {expr}"));
        }
        if let Some(v) = decls
            .get("fontSize")
            .or_else(|| decls.get("font-size"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("fontSize: {expr}"));
        }
        if let Some(v) = decls
            .get("borderRadius")
            .or_else(|| decls.get("border-radius"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("cornerRadius: {expr}"));
        }
        if let Some(v) = decls.get("padding") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Insets, prop_types);
            fields.push(format!("padding: {expr}"));
        }
        if let Some(v) = decls.get("width") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("width: {expr}"));
        }
        if let Some(v) = decls.get("height") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("height: {expr}"));
        }
        if let Some(v) = decls
            .get("borderColor")
            .or_else(|| decls.get("border-color"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
            fields.push(format!("borderColor: {expr}"));
        }
        if let Some(v) = decls
            .get("borderWidth")
            .or_else(|| decls.get("border-width"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("borderWidth: {expr}"));
        }
        if decls
            .get("display")
            .and_then(|v| v.as_str_like())
            .is_some_and(|s| s == "none")
        {
            fields.push("hidden: true".to_string());
        }

        if fields.is_empty() {
            None
        } else {
            Some(format!("PaperclipStylePatch({})", fields.join(", ")))
        }
    }
}

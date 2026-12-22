use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    pub(in crate::compose) fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> ComposeOverrideSurface {
        let mut surface = ComposeOverrideSurface::default();
        let mut used_fields = BTreeSet::new();

        for part in paperclip::collect_overridable_parts(self.graph, file, comp) {
            let field = kt_camel_ident(&part.field_name);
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
                        .map(|d| matches!(d.effective_target(), "any" | "compose" | "html" | "swiftui"))
                        .unwrap_or(false);
                    if is_native_comp {
                        let target_has_ov = self
                            .graph
                            .resolve_component(&target_file, None, &target_component)
                            .map(|(_, tc)| {
                                !paperclip::collect_overridable_parts(self.graph, &target_file, tc)
                                    .is_empty()
                                    || tc.variants.iter().any(|v| !is_compose_derived_variant(tc, v))
                            })
                            .unwrap_or(false);
                        if target_has_ov && used_fields.insert(field.clone()) {
                            let target_ty = pascal_case(&target_component);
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

        let comp_pascal = pascal_case(&comp.name);
        for v in &comp.variants {
            if is_compose_derived_variant(comp, v) || is_compose_blend_driven_variant(comp, v) {
                continue;
            }
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    let mut field = kt_camel_ident(name);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", pascal_case(name));
                        used_fields.insert(field.clone());
                    }
                    surface.bool_variants.insert(name.clone(), field);
                }
                VariantKind::Exclusive { group, .. } => {
                    let enum_name = format!("{comp_pascal}{}", pascal_case(group));
                    let mut field = kt_camel_ident(group);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", pascal_case(group));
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

    pub(in crate::compose) fn emit_compose_overrides_class(
        &self,
        comp_name: &str,
        surface: &ComposeOverrideSurface,
        out: &mut String,
    ) {
        let mut fields = Vec::new();
        let mut merge_args = Vec::new();
        for field in &surface.ordered_elements {
            fields.push(format!("    val {field}: PaperclipPartOverride? = null"));
            merge_args.push(format!(
                "{field} = PaperclipPartOverride.merge(this.{field}, other.{field})"
            ));
        }
        for (field, target_ty) in &surface.ordered_components {
            fields.push(format!("    val {field}: {target_ty}Overrides? = null"));
            merge_args.push(format!(
                "{field} = this.{field}?.merged(other.{field}) ?: other.{field}"
            ));
        }
        for field in surface.bool_variants.values() {
            fields.push(format!("    val {field}: Boolean? = null"));
            merge_args.push(format!("{field} = other.{field} ?: this.{field}"));
        }
        for (field, enum_ty) in surface.exclusive_variants.values() {
            fields.push(format!("    val {field}: {enum_ty}? = null"));
            merge_args.push(format!("{field} = other.{field} ?: this.{field}"));
        }

        out.push_str(&format!(
            "data class {comp_name}Overrides(\n{}\n) {{\n    fun merged(other: {comp_name}Overrides?): {comp_name}Overrides =\n        if (other == null) this else {comp_name}Overrides(\n            {}\n        )\n}}\n\n",
            fields.join(",\n"),
            merge_args.join(",\n            ")
        ));
    }

    pub(in crate::compose) fn kotlin_overrides_expr(
        &self,
        caller_file: &str,
        target_file: &str,
        target_comp: &ComponentDecl,
        resolved: &paperclip::ResolvedInstanceOverrides,
    ) -> Option<String> {
        let surface = self.build_override_surface(target_file, target_comp);
        if surface.is_empty() {
            return None;
        }
        let target_ty = pascal_case(&target_comp.name);
        let mut args = Vec::new();

        for (field_raw, node_ov) in &resolved.elements {
            let field = kt_camel_ident(field_raw);
            if !surface.ordered_elements.contains(&field) {
                continue;
            }
            if let Some(part_expr) =
                self.kotlin_part_override_expr(caller_file, target_comp, node_ov)
            {
                args.push(format!("{field} = {part_expr}"));
            }
        }

        for (field_raw, child_ov) in &resolved.children {
            let field = kt_camel_ident(field_raw);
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
                if let Some(child_expr) = self.kotlin_overrides_expr(
                    caller_file,
                    &child_ov.target_file,
                    child_comp,
                    &child_resolved,
                ) {
                    args.push(format!("{field} = {child_expr}"));
                }
            }
        }

        if !resolved.root_variants.is_empty() {
            let acts =
                paperclip::resolve_variant_activations(target_comp, &resolved.root_variants);
            for (vname, is_on) in acts.bool_variants {
                if let Some(vfield) = surface.bool_variants.get(&vname) {
                    args.push(format!("{vfield} = {is_on}"));
                }
            }
            for (group, state) in acts.exclusive_variants {
                if let Some((gfield, enum_ty)) = surface.exclusive_variants.get(&group) {
                    let entry = state.to_ascii_uppercase().replace('-', "_");
                    args.push(format!("{gfield} = {enum_ty}.{entry}"));
                }
            }
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("{target_ty}Overrides({})", args.join(", ")))
        }
    }

    pub(in crate::compose) fn kotlin_part_override_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        node_ov: &paperclip::ResolvedNodeOverride,
    ) -> Option<String> {
        let mut args = Vec::new();
        if let Some(ref txt) = node_ov.text {
            let txt_expr = self.kotlin_expr(caller_file, txt, None);
            args.push(format!("text = {txt_expr}"));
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

        if let Some(patch) = self.kotlin_style_patch_expr(caller_file, comp, &base_decls) {
            args.push(format!("style = {patch}"));
        }

        if !variant_decls.is_empty() {
            let mut entries = Vec::new();
            for (combo, decls) in &variant_decls {
                if let Some(patch) = self.kotlin_style_patch_expr(caller_file, comp, decls) {
                    entries.push(format!("\"{}\" to {patch}", escape_kotlin_str(combo)));
                }
            }
            if !entries.is_empty() {
                args.push(format!("variantStyles = mapOf({})", entries.join(", ")));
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
                    "\"{}\" to \"{}\"",
                    escape_kotlin_str(k),
                    escape_kotlin_str(&val_str)
                ));
            }
            args.push(format!("attrs = mapOf({})", entries.join(", ")));
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("PaperclipPartOverride({})", args.join(", ")))
        }
    }

    pub(in crate::compose) fn kotlin_style_patch_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        decls: &BTreeMap<String, Expr>,
    ) -> Option<String> {
        let mut fields = Vec::new();
        if let Some(v) = decls.get("color") {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Color);
            fields.push(format!("color = {expr}"));
        }
        if let Some(v) = decls
            .get("background")
            .or_else(|| decls.get("backgroundColor"))
            .or_else(|| decls.get("background-color"))
        {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Color);
            fields.push(format!("background = {expr}"));
        }
        if let Some(v) = decls.get("opacity") {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Number);
            fields.push(format!("opacity = {expr}"));
        }
        if let Some(v) = decls
            .get("fontSize")
            .or_else(|| decls.get("font-size"))
        {
            self.require_import("androidx.compose.ui.unit.sp");
            let resolved = self.graph.resolve_expr(caller_file, v);
            if let Some(n) = resolved.as_f64() {
                fields.push(format!("fontSize = {}.sp", format_num(n)));
            }
        }
        if let Some(v) = decls
            .get("borderRadius")
            .or_else(|| decls.get("border-radius"))
            .or_else(|| decls.get("radius"))
        {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Length);
            fields.push(format!("cornerRadius = {expr}"));
        }
        if let Some(v) = decls.get("padding") {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Insets);
            fields.push(format!("padding = {expr}"));
        }
        if let Some(v) = decls.get("width") {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Length);
            fields.push(format!("width = {expr}"));
        }
        if let Some(v) = decls.get("height") {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Length);
            fields.push(format!("height = {expr}"));
        }
        if let Some(v) = decls
            .get("borderColor")
            .or_else(|| decls.get("border-color"))
        {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Color);
            fields.push(format!("borderColor = {expr}"));
        }
        if let Some(v) = decls
            .get("borderWidth")
            .or_else(|| decls.get("border-width"))
        {
            let expr = self.kotlin_style_val(caller_file, comp, v, PrimitiveType::Length);
            fields.push(format!("borderWidth = {expr}"));
        }
        if decls
            .get("display")
            .and_then(|v| v.as_str_like())
            .is_some_and(|s| s == "none")
        {
            fields.push("hidden = true".to_string());
        }

        if fields.is_empty() {
            None
        } else {
            Some(format!("PaperclipStylePatch({})", fields.join(", ")))
        }
    }

    /// Collects idiomatic Jetpack Compose callback lambdas (`(() -> Unit)?`, `((String) -> Unit)?`,
    /// `((Boolean) -> Unit)?`, `((Float) -> Unit)?`) for every named interactive control (`Button`,
    /// `TextField`, `Switch`, `Slider`) inside `render`, mirroring Web (`paperclip-html`) and
    /// SwiftUI (`swift.rs`) named-layer hooks with zero `.pc` syntax changes.
    pub(in crate::compose) fn build_compose_interaction_surface(
        &self,
        file: &str,
        comp_name: &str,
        render: &ElementNode,
        used_idents: &mut BTreeSet<String>,
    ) -> ComposeInteractionSurface {
        let mut visited = BTreeSet::new();
        visited.insert((file.to_string(), comp_name.to_string()));
        self.build_compose_interaction_surface_inner(file, render, used_idents, &mut visited)
    }

    pub(in crate::compose) fn build_compose_interaction_surface_inner(
        &self,
        file: &str,
        render: &ElementNode,
        used_idents: &mut BTreeSet<String>,
        visited: &mut BTreeSet<(String, String)>,
    ) -> ComposeInteractionSurface {
        fn reserve_ident(preferred: String, fallback: String, used: &mut BTreeSet<String>) -> String {
            if used.insert(preferred.clone()) {
                return preferred;
            }
            if used.insert(fallback.clone()) {
                return fallback;
            }
            let mut idx = 2usize;
            loop {
                let cand = format!("{fallback}{idx}");
                if used.insert(cand.clone()) {
                    return cand;
                }
                idx += 1;
            }
        }

        fn compose_forwarded_ident(instance_name: &str, child_param: &str) -> String {
            let bytes = child_param.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'o'
                && bytes[1] == b'n'
                && bytes[2].is_ascii_uppercase()
            {
                format!("on{}{}", pascal_case(instance_name), &child_param[2..])
            } else {
                format!("{}{}", instance_name, pascal_case(child_param))
            }
        }

        fn walk(
            ctx: &ComposeCtx<'_>,
            file: &str,
            el: &ElementNode,
            root_id: &str,
            used: &mut BTreeSet<String>,
            visited: &mut BTreeSet<(String, String)>,
            out: &mut ComposeInteractionSurface,
        ) {
            if let Some((target_file, target_comp)) =
                ctx.graph
                    .resolve_component(file, el.namespace.as_deref(), &el.tag)
            {
                if let Some(ref inst_name) = el.name {
                    let key = (target_file.clone(), target_comp.name.clone());
                    let is_native_ui_child = ctx
                        .graph
                        .documents
                        .get(&target_file)
                        .is_none_or(|d| matches!(d.effective_target(), "any" | "compose" | "html" | "swiftui"));
                    if is_native_ui_child && !visited.contains(&key) {
                        if let Some(ref child_render) = target_comp.render {
                            visited.insert(key.clone());
                            let mut child_used: BTreeSet<String> = [
                                "overrides".to_string(),
                                "modifier".to_string(),
                                "content".to_string(),
                            ]
                            .into_iter()
                            .collect();
                            for (_, p) in target_comp.all_props() {
                                child_used.insert(p.name.clone());
                            }
                            for v in &target_comp.variants {
                                if !is_compose_derived_variant(target_comp, v)
                                    && !is_compose_blend_driven_variant(target_comp, v)
                                {
                                    match &v.kind {
                                        VariantKind::Boolean { name: vname, .. } => {
                                            child_used.insert(vname.clone());
                                        }
                                        VariantKind::Exclusive { group, .. } => {
                                            child_used.insert(group.clone());
                                        }
                                    }
                                }
                            }
                            let child_surface = ctx.build_compose_interaction_surface_inner(
                                &target_file,
                                child_render,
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
                                    out.params.push(ComposeInteractionParam {
                                        ident: parent_ident.clone(),
                                        kotlin_type: cp.kotlin_type,
                                    });
                                    pairs.push((cp.ident, parent_ident));
                                }
                                out.forwarded_calls.insert(el.id.clone(), pairs);
                            }
                        }
                    }
                }
            } else if let Some(raw_name) = el.name.as_ref().filter(|_| el.signals.is_empty()) {
                let pascal = pascal_case(raw_name);
                match el.tag.as_str() {
                    "Button" | "NavigationBarItem" => {
                        let (pref, fb) = if el.id == root_id && raw_name == "root" {
                            ("onClick".to_string(), "onRootClick".to_string())
                        } else {
                            (format!("on{pascal}Click"), format!("on{pascal}Action"))
                        };
                        let ident = reserve_ident(pref, fb, used);
                        out.params.push(ComposeInteractionParam {
                            ident: ident.clone(),
                            kotlin_type: "(() -> Unit)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "ModalBottomSheet" => {
                        let (pref, fb) = if el.id == root_id && raw_name == "root" {
                            ("onDismiss".to_string(), "onRootDismiss".to_string())
                        } else {
                            (format!("on{pascal}Dismiss"), format!("on{pascal}Close"))
                        };
                        let ident = reserve_ident(pref, fb, used);
                        out.params.push(ComposeInteractionParam {
                            ident: ident.clone(),
                            kotlin_type: "(() -> Unit)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "TextField" => {
                        let change_ident = reserve_ident(
                            format!("on{pascal}Change"),
                            format!("on{pascal}ValueChange"),
                            used,
                        );
                        out.params.push(ComposeInteractionParam {
                            ident: change_ident.clone(),
                            kotlin_type: "((String) -> Unit)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), change_ident);

                        let sub_ident = reserve_ident(
                            format!("on{pascal}Submit"),
                            format!("on{pascal}SubmitAction"),
                            used,
                        );
                        out.params.push(ComposeInteractionParam {
                            ident: sub_ident.clone(),
                            kotlin_type: "(() -> Unit)?".to_string(),
                        });
                        out.element_submit.insert(el.id.clone(), sub_ident);
                    }
                    "Switch" => {
                        let change_ident = reserve_ident(
                            format!("on{pascal}Change"),
                            format!("on{pascal}CheckedChange"),
                            used,
                        );
                        out.params.push(ComposeInteractionParam {
                            ident: change_ident.clone(),
                            kotlin_type: "((Boolean) -> Unit)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), change_ident);
                    }
                    "Slider" => {
                        let change_ident = reserve_ident(
                            format!("on{pascal}Change"),
                            format!("on{pascal}ValueChange"),
                            used,
                        );
                        out.params.push(ComposeInteractionParam {
                            ident: change_ident.clone(),
                            kotlin_type: "((Float) -> Unit)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), change_ident);
                    }
                    _ => {}
                }
            }
            for child in &el.children {
                match child {
                    ChildNode::Element(cel) => walk(ctx, file, cel, root_id, used, visited, out),
                    ChildNode::Slot { children, .. } => {
                        for fb in children {
                            if let ChildNode::Element(fel) = fb {
                                walk(ctx, file, fel, root_id, used, visited, out);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut surface = ComposeInteractionSurface::default();
        walk(self, file, render, &render.id, used_idents, visited, &mut surface);
        surface
    }
}

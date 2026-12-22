use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn emit_lazy_children(
        &self,
        file: &str,
        comp: &ComponentDecl,
        children: &[ChildNode],
        indent: usize,
        pad: &str,
        merged_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        motion_plan: &ComposeMotionPlan,
        this_override_field: Option<&str>,
        out: &mut String,
    ) {
        for c in children {
            out.push_str(&format!("{pad}    item {{\n"));
            self.emit_child(
                file,
                comp,
                c,
                indent + 2,
                merged_typo,
                override_surface,
                motion_plan,
                this_override_field,
                out,
            );
            out.push_str(&format!("{pad}    }}\n"));
        }
    }

    pub(in crate::compose) fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
        let Some(ref render) = comp.render else {
            return;
        };
        let name = pascal_case(&comp.name);
        let slot_specs = collect_compose_slot_specs(render);
        let override_surface = self.build_override_surface(file, comp);
        let has_overrides = !override_surface.is_empty();
        if has_overrides {
            self.uses_overrides.set(true);
            self.require_import("androidx.compose.ui.unit.TextUnit");
        }

        let mut param_meta: Vec<(String, String, Option<String>)> = Vec::new();
        let mut params: Vec<String> = Vec::new();
        for (_, p) in comp.all_props() {
            let base_ty = p
                .type_expr
                .as_ref()
                .map(|te| self.kotlin_type(te))
                .unwrap_or_else(|| "String".to_string());
            let full_ty = if p.optional && !base_ty.ends_with('?') {
                format!("{base_ty}?")
            } else {
                base_ty
            };
            let def_val = if let Some(ref def) = p.default {
                Some(self.kotlin_expr(file, def, p.type_expr.as_ref()))
            } else if p.optional {
                Some("null".to_string())
            } else {
                None
            };
            let def_s = def_val
                .as_deref()
                .map(|d| format!(" = {d}"))
                .unwrap_or_default();
            params.push(format!("    {}: {full_ty}{def_s}", p.name));
            param_meta.push((p.name.clone(), full_ty, def_val));
        }

        for sig in &comp.signals {
            let cb_name = format!("on{}", pascal_case(&sig.name));
            let param_tys: Vec<String> = sig
                .params
                .iter()
                .map(|p| {
                    p.type_expr
                        .as_ref()
                        .map(|te| self.kotlin_type(te))
                        .unwrap_or_else(|| match p.param_type.as_str() {
                            "number" | "f64" => "Double".to_string(),
                            "i64" | "u64" | "int" => "Int".to_string(),
                            "bool" | "boolean" => "Boolean".to_string(),
                            _ => "String".to_string(),
                        })
                })
                .collect();
            let fn_ty = format!("(({}) -> Unit)?", param_tys.join(", "));
            params.push(format!("    {cb_name}: {fn_ty} = null"));
            param_meta.push((cb_name, fn_ty, Some("null".to_string())));
            let dis_name = format!("{}Disabled", sig.name);
            params.push(format!("    {dis_name}: Boolean = false"));
            param_meta.push((dis_name, "Boolean".to_string(), Some("false".to_string())));
        }

        for v in &comp.variants {
            if let VariantKind::Exclusive { group, states, .. } = &v.kind {
                let enum_name = format!("{name}{}", pascal_case(group));
                let entries: Vec<String> = states
                    .iter()
                    .map(|s| s.to_ascii_uppercase().replace('-', "_"))
                    .collect();
                out.push_str(&format!(
                    "enum class {enum_name} {{ {} }}\n\n",
                    entries.join(", ")
                ));
            }
        }

        if has_overrides {
            self.emit_compose_overrides_class(&name, &override_surface, out);
        }

        let motion_plan = self.build_compose_motion_plan(file, comp);

        for v in &comp.variants {
            if !is_compose_derived_variant(comp, v) && !is_compose_blend_driven_variant(comp, v) {
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        params.push(format!("    {vname}: Boolean = false"));
                        param_meta.push((vname.clone(), "Boolean".to_string(), Some("false".to_string())));
                    }
                    VariantKind::Exclusive {
                        group,
                        states,
                        initial,
                        ..
                    } => {
                        let enum_name = format!("{name}{}", pascal_case(group));
                        let init_state = if initial.is_empty() {
                            states.first().map(String::as_str).unwrap_or("DEFAULT")
                        } else {
                            initial.as_str()
                        };
                        let init_entry = init_state.to_ascii_uppercase().replace('-', "_");
                        let def_enum = format!("{enum_name}.{init_entry}");
                        params.push(format!("    {group}: {enum_name} = {def_enum}"));
                        param_meta.push((group.clone(), enum_name, Some(def_enum)));
                    }
                }
            }
        }
        let mut used_param_idents: BTreeSet<String> = [
            "overrides".to_string(),
            "modifier".to_string(),
            "content".to_string(),
        ]
        .into_iter()
        .collect();
        for (_, p) in comp.all_props() {
            used_param_idents.insert(p.name.clone());
        }
        for v in &comp.variants {
            if !is_compose_derived_variant(comp, v) && !is_compose_blend_driven_variant(comp, v) {
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        used_param_idents.insert(vname.clone());
                    }
                    VariantKind::Exclusive { group, .. } => {
                        used_param_idents.insert(group.clone());
                    }
                }
            }
        }
        for slot in &slot_specs {
            used_param_idents.insert(slot.param_name.clone());
        }
        let interaction_surface = self.build_compose_interaction_surface(
            file,
            &comp.name,
            render,
            &mut used_param_idents,
        );
        for param in &interaction_surface.params {
            params.push(format!("    {}: {} = null", param.ident, param.kotlin_type));
            param_meta.push((
                param.ident.clone(),
                param.kotlin_type.clone(),
                Some("null".to_string()),
            ));
        }

        if has_overrides {
            let ov_ty = format!("{name}Overrides");
            let ov_def = format!("{name}Overrides()");
            params.push(format!("    overrides: {ov_ty} = {ov_def}"));
            param_meta.push(("overrides".to_string(), ov_ty, Some(ov_def)));
        }
        params.push("    modifier: Modifier = Modifier".to_string());
        param_meta.push((
            "modifier".to_string(),
            "Modifier".to_string(),
            Some("Modifier".to_string()),
        ));
        for slot in &slot_specs {
            params.push(format!("    {}: @Composable () -> Unit = {{}}", slot.param_name));
            param_meta.push((
                slot.param_name.clone(),
                "@Composable () -> Unit".to_string(),
                Some("{}".to_string()),
            ));
        }

        let compose_script = self.extract_compose_script(file, comp);
        if let Some(ref sc) = compose_script {
            for imp in &sc.imports {
                if is_valid_kotlin_import(imp) {
                    self.require_import(imp.clone());
                }
            }
        }
        let controller_name = compose_script
            .as_ref()
            .and_then(|sc| sc.controller.as_deref());
        let fn_name = if controller_name.is_some() {
            format!("Base{name}")
        } else {
            name.clone()
        };

        if tree_uses_experimental_m3(render) {
            self.require_import("androidx.compose.material3.ExperimentalMaterial3Api");
            out.push_str("@OptIn(ExperimentalMaterial3Api::class)\n");
        }
        out.push_str("@Composable\n");
        out.push_str(&format!(
            "fun {fn_name}(\n{}\n) {{\n",
            params.join(",\n")
        ));

        // Bind effective manual variants honoring `overrides.<variant>` before style expressions!
        if has_overrides {
            for v in &comp.variants {
                if is_compose_derived_variant(comp, v) || is_compose_blend_driven_variant(comp, v) {
                    continue;
                }
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        if let Some(ov_field) = override_surface.bool_variants.get(vname) {
                            out.push_str(&format!(
                                "    val {vname} = overrides.{ov_field} ?: {vname}\n"
                            ));
                        }
                    }
                    VariantKind::Exclusive { group, .. } => {
                        if let Some((ov_field, _)) = override_surface.exclusive_variants.get(group) {
                            out.push_str(&format!(
                                "    val {group} = overrides.{ov_field} ?: {group}\n"
                            ));
                        }
                    }
                }
            }
        }

        // Check if any component variant uses universal container/viewport/system queries
        let mut needs_container_constraints = false;
        let mut query_needs_reduce_motion = false;
        for v in &comp.variants {
            if let VariantKind::Boolean { triggers, .. } = &v.kind {
                for g in triggers {
                    for a in g {
                        if let Some(uq) = paperclip::parse_universal_query_atom(a) {
                            match uq {
                                paperclip::UniversalQuery::ContainerWidth { .. }
                                | paperclip::UniversalQuery::ContainerHeight { .. } => {
                                    needs_container_constraints = true;
                                }
                                paperclip::UniversalQuery::ViewportWidth { .. }
                                | paperclip::UniversalQuery::ViewportHeight { .. }
                                | paperclip::UniversalQuery::ViewportOrientation(_) => {
                                    self.require_import("androidx.compose.ui.platform.LocalConfiguration");
                                }
                                paperclip::UniversalQuery::SystemColorScheme(_) => {
                                    self.require_import("androidx.compose.foundation.isSystemInDarkTheme");
                                }
                                paperclip::UniversalQuery::SystemReducedMotion(_) => {
                                    query_needs_reduce_motion = true;
                                }
                                paperclip::UniversalQuery::SystemDirection(_) => {
                                    self.require_import("androidx.compose.ui.platform.LocalLayoutDirection");
                                    self.require_import("androidx.compose.ui.unit.LayoutDirection");
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        self.in_composable_body.set(true);
        *self.current_interactions.borrow_mut() = interaction_surface;

        if motion_plan.needs_reduce_motion || query_needs_reduce_motion {
            self.require_import("android.provider.Settings");
            self.require_import("androidx.compose.runtime.remember");
            self.require_import("androidx.compose.ui.platform.LocalContext");
            out.push_str(
                "    val _pcContext = LocalContext.current\n\
                 \x20   val _pcReduceMotion = remember(_pcContext) {\n\
                 \x20       Settings.Global.getFloat(\n\
                 \x20           _pcContext.contentResolver,\n\
                 \x20           Settings.Global.ANIMATOR_DURATION_SCALE,\n\
                 \x20           1f,\n\
                 \x20       ) == 0f\n\
                 \x20   }\n",
            );
        }

        if needs_container_constraints {
            self.require_import("androidx.compose.foundation.layout.BoxWithConstraints");
            out.push_str("    BoxWithConstraints(modifier = modifier) {\n");
        }

        // Emit derived prop-trigger and universal-query variant locals
        for v in &comp.variants {
            if is_compose_derived_variant(comp, v) {
                if let VariantKind::Boolean { name, triggers } = &v.kind {
                    let cond = kotlin_trigger_expr(comp, triggers);
                    let pad = if needs_container_constraints { "        " } else { "    " };
                    out.push_str(&format!("{pad}val {name} = {cond}\n"));
                }
            }
        }

        if has_overrides {
            out.push_str("    val _pcActiveVariants = buildSet<String> {\n");
            for v in &comp.variants {
                if is_compose_blend_driven_variant(comp, v) {
                    continue;
                }
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        out.push_str(&format!(
                            "        if ({vname}) add(\"{}\")\n",
                            escape_kotlin_str(vname)
                        ));
                    }
                    VariantKind::Exclusive { group, .. } => {
                        out.push_str(&format!("        add({group}.name.lowercase())\n"));
                    }
                }
            }
            out.push_str("    }\n");
        }

        if !motion_plan.time_blends.is_empty() {
            self.require_import("androidx.compose.animation.core.LinearEasing");
            self.require_import("androidx.compose.animation.core.RepeatMode");
            self.require_import("androidx.compose.animation.core.animateFloat");
            self.require_import("androidx.compose.animation.core.infiniteRepeatable");
            self.require_import("androidx.compose.animation.core.rememberInfiniteTransition");
            self.require_import("androidx.compose.animation.core.tween");
            for (idx, tb) in motion_plan.time_blends.iter().enumerate() {
                out.push_str(&format!(
                    "    val {} = if (_pcReduceMotion) {{\n\
                     \x20       0f\n\
                     \x20   }} else {{\n\
                     \x20       val _pcInfiniteTransition = rememberInfiniteTransition(label = \"pcBlendTime{idx}\")\n\
                     \x20       _pcInfiniteTransition.animateFloat(\n\
                     \x20           initialValue = 0f,\n\
                     \x20           targetValue = 1f,\n\
                     \x20           animationSpec = infiniteRepeatable(\n\
                     \x20               animation = tween(durationMillis = {}, easing = LinearEasing),\n\
                     \x20               repeatMode = RepeatMode.{},\n\
                     \x20           ),\n\
                     \x20           label = \"pcBlend{idx}\",\n\
                     \x20       ).value\n\
                     \x20   }}\n",
                    tb.var_name, tb.duration_ms, tb.repeat_mode
                ));
            }
        }

        let root_typo = ResolvedTypography::default();
        if let Some(ref enter_vis) = motion_plan.enter_visibility {
            self.require_import("androidx.compose.animation.AnimatedVisibility");
            self.require_import("androidx.compose.animation.fadeIn");
            self.require_import("androidx.compose.animation.fadeOut");
            self.require_import("androidx.compose.animation.core.snap");
            if enter_vis.needs_density {
                self.require_import("androidx.compose.ui.platform.LocalDensity");
                out.push_str("    val _pcDensity = LocalDensity.current\n");
            }
            if enter_vis.needs_mounted_enter_state {
                self.require_import("androidx.compose.runtime.LaunchedEffect");
                self.require_import("androidx.compose.runtime.getValue");
                self.require_import("androidx.compose.runtime.mutableStateOf");
                self.require_import("androidx.compose.runtime.remember");
                self.require_import("androidx.compose.runtime.setValue");
                out.push_str(
                    "    var _pcEntered by remember { mutableStateOf(false) }\n\
                     \x20   LaunchedEffect(Unit) { _pcEntered = true }\n",
                );
            }
            out.push_str(&format!(
                "    AnimatedVisibility(\n\
                 \x20       visible = {},\n\
                 \x20       enter = if (_pcReduceMotion) fadeIn(animationSpec = snap()) else {},\n\
                 \x20       exit = if (_pcReduceMotion) fadeOut(animationSpec = snap()) else {},\n\
                 \x20   ) {{\n",
                enter_vis.visible_expr, enter_vis.enter_expr, enter_vis.exit_expr
            ));
            self.emit_element(
                file,
                comp,
                render,
                2,
                true,
                &root_typo,
                &override_surface,
                &motion_plan,
                out,
            );
            out.push_str("    }\n");
        } else {
            self.emit_element(
                file,
                comp,
                render,
                if needs_container_constraints { 2 } else { 1 },
                !needs_container_constraints,
                &root_typo,
                &override_surface,
                &motion_plan,
                out,
            );
        }
        if needs_container_constraints {
            out.push_str("    }\n");
        }
        *self.current_interactions.borrow_mut() = ComposeInteractionSurface::default();
        self.in_composable_body.set(false);
        out.push_str("}\n\n");

        if let Some(ctrl_name) = controller_name {
            out.push_str(&format!("data class {name}Props(\n"));
            for (p_ident, p_ty, p_def) in &param_meta {
                let def_s = p_def.as_deref().map(|d| format!(" = {d}")).unwrap_or_default();
                out.push_str(&format!("    val {p_ident}: {p_ty}{def_s},\n"));
            }
            out.push_str(")\n\n");
            out.push_str("@Composable\n");
            out.push_str(&format!("fun {name}(\n{}\n) {{\n", params.join(",\n")));
            let props_init: Vec<String> = param_meta
                .iter()
                .map(|(p_ident, _, _)| format!("{p_ident} = {p_ident}"))
                .collect();
            let base_call: Vec<String> = param_meta
                .iter()
                .map(|(p_ident, _, _)| format!("{p_ident} = p.{p_ident}"))
                .collect();
            out.push_str(&format!(
                "    {ctrl_name}(\n        props = {name}Props({}),\n        render = {{ p -> Base{name}({}) }},\n    )\n}}\n\n",
                props_init.join(", "),
                base_call.join(", ")
            ));
        }

        let can_zero_arg_preview = comp
            .all_props()
            .into_iter()
            .all(|(_, p)| p.optional || p.default.is_some());
        if comp.is_public && can_zero_arg_preview {
            self.require_import("androidx.compose.ui.tooling.preview.Preview");
            out.push_str(&format!(
                "@Preview(showBackground = true)\n@Composable\nprivate fun {name}Preview() {{\n    {name}()\n}}\n\n"
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn emit_text_composable(
        &self,
        file: &str,
        comp: &ComponentDecl,
        id: &str,
        value: &Expr,
        styles: &[StyleBlock],
        indent: usize,
        parent_typo: &ResolvedTypography<'_>,
        parent_override_field: Option<&str>,
        modifier_override: Option<&str>,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        let text_typo = parent_typo.merged_with(&extract_typography(self.graph, file, styles));
        let prop_match = match value {
            Expr::Keyword(k) => comp
                .all_props()
                .into_iter()
                .find(|(_, p)| p.name == *k)
                .map(|(_, p)| p),
            Expr::Reference(r) if r.segments.len() == 1 => comp
                .all_props()
                .into_iter()
                .find(|(_, p)| p.name == r.segments[0])
                .map(|(_, p)| p),
            _ => None,
        };
        let (mut expr_s, is_string_expr) = match (value, prop_match) {
            (_, Some(p)) => {
                let kt = p
                    .type_expr
                    .as_ref()
                    .map(|te| self.kotlin_type(te))
                    .unwrap_or_else(|| "String".to_string());
                if kt == "String" {
                    (p.name.clone(), true)
                } else if kt == "String?" {
                    (format!("({} ?: \"\")", p.name), true)
                } else if kt.ends_with('?') {
                    (format!("({}?.toString() ?: \"\")", p.name), false)
                } else {
                    (format!("{}.toString()", p.name), false)
                }
            }
            (Expr::Str(s), None) => (format!("\"{}\"", escape_kotlin_str(s)), true),
            (other, None) => (
                format!("\"{}\"", escape_kotlin_str(&format_expr(other))),
                true,
            ),
        };
        if is_string_expr {
            if let Some(ref tt) = text_typo.text_transform {
                match tt.as_str() {
                    "uppercase" => expr_s = format!("({expr_s}).uppercase()"),
                    "lowercase" => expr_s = format!("({expr_s}).lowercase()"),
                    _ => {}
                }
            }
        }

        let effective_text = if let Some(field) = parent_override_field {
            format!("overrides.{field}?.text ?: ({expr_s})")
        } else {
            expr_s
        };
        let mut text_args = vec![format!("text = {effective_text}")];
        let mut style_args: Vec<String> = Vec::new();
        if let Some(ref c) = text_typo.color {
            let base_c = self.kotlin_style_val(&c.file, comp, c.expr, PrimitiveType::Color);
            if let Some(field) = parent_override_field {
                style_args.push(format!(
                    "color = overrides.{field}?.resolvedStyle(_pcActiveVariants)?.color ?: {base_c}"
                ));
            } else {
                style_args.push(format!("color = {base_c}"));
            }
        } else if let Some(field) = parent_override_field {
            style_args.push(format!(
                "color = overrides.{field}?.resolvedStyle(_pcActiveVariants)?.color ?: Color.Unspecified"
            ));
        }
        if let Some(sz) = text_typo.font_size_pt {
            self.require_import("androidx.compose.ui.unit.sp");
            let base_sz = format!("{}.sp", format_num(sz));
            if let Some(field) = parent_override_field {
                style_args.push(format!(
                    "fontSize = overrides.{field}?.resolvedStyle(_pcActiveVariants)?.fontSize ?: {base_sz}"
                ));
            } else {
                style_args.push(format!("fontSize = {base_sz}"));
            }
        } else if let Some(field) = parent_override_field {
            style_args.push(format!(
                "fontSize = overrides.{field}?.resolvedStyle(_pcActiveVariants)?.fontSize ?: TextUnit.Unspecified"
            ));
        }
        if let Some(w) = text_typo.font_weight {
            self.require_import("androidx.compose.ui.text.font.FontWeight");
            style_args.push(format!("fontWeight = FontWeight.{}", kotlin_font_weight(w)));
        }
        if text_typo.italic == Some(true) {
            self.require_import("androidx.compose.ui.text.font.FontStyle");
            style_args.push("fontStyle = FontStyle.Italic".to_string());
        }
        if let Some(ref fam) = text_typo.font_family {
            self.require_import("androidx.compose.ui.text.font.FontFamily");
            let lower = fam.trim().to_ascii_lowercase();
            let kt_fam = match lower.as_str() {
                "monospace" | "ui-monospace" | "sf mono" | "menlo" | "courier" => {
                    "FontFamily.Monospace"
                }
                "serif" | "ui-serif" | "georgia" | "new york" => "FontFamily.Serif",
                _ => "FontFamily.SansSerif",
            };
            style_args.push(format!("fontFamily = {kt_fam}"));
        }
        if let Some(ls) = text_typo.resolved_letter_spacing_pt() {
            if ls.abs() > 1e-6 {
                self.require_import("androidx.compose.ui.unit.sp");
                style_args.push(format!("letterSpacing = {}.sp", format_num(ls)));
            }
        }
        if let Some(lh_pt) = text_typo.resolved_line_height_pt() {
            self.require_import("androidx.compose.ui.unit.sp");
            style_args.push(format!("lineHeight = {}.sp", format_num(lh_pt)));
        }
        if let Some(ref al) = text_typo.text_align {
            self.require_import("androidx.compose.ui.text.style.TextAlign");
            let kt_al = match al.as_str() {
                "center" => "TextAlign.Center",
                "right" | "end" => "TextAlign.End",
                "justify" => "TextAlign.Justify",
                _ => "TextAlign.Start",
            };
            style_args.push(format!("textAlign = {kt_al}"));
        }
        if let Some(ref dec) = text_typo.text_decoration {
            if dec == "underline" {
                self.require_import("androidx.compose.ui.text.style.TextDecoration");
                style_args.push("textDecoration = TextDecoration.Underline".to_string());
            } else if dec == "line-through" {
                self.require_import("androidx.compose.ui.text.style.TextDecoration");
                style_args.push("textDecoration = TextDecoration.LineThrough".to_string());
            }
        }
        if !style_args.is_empty() {
            self.require_import("androidx.compose.ui.text.TextStyle");
            text_args.push(format!("style = TextStyle({})", style_args.join(", ")));
        }
        if let Some(lines) = text_typo.line_clamp {
            self.require_import("androidx.compose.ui.text.style.TextOverflow");
            text_args.push(format!("maxLines = {lines}"));
            text_args.push("overflow = TextOverflow.Ellipsis".to_string());
        }
        if let Some(m) = modifier_override {
            text_args.push(format!("modifier = {m}"));
        } else if let Some(prov) = self.provenance_modifier(file, id, false) {
            text_args.push(format!("modifier = Modifier{prov}"));
        }
        out.push_str(&format!("{pad}Text({})\n", text_args.join(", ")));
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn emit_child(
        &self,
        file: &str,
        comp: &ComponentDecl,
        child: &ChildNode,
        indent: usize,
        parent_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        motion_plan: &ComposeMotionPlan,
        parent_override_field: Option<&str>,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        match child {
            ChildNode::Element(el) => self.emit_element(
                file,
                comp,
                el,
                indent,
                false,
                parent_typo,
                override_surface,
                motion_plan,
                out,
            ),
            ChildNode::Text {
                id, value, styles, ..
            } => {
                self.emit_text_composable(
                    file,
                    comp,
                    id,
                    value,
                    styles,
                    indent,
                    parent_typo,
                    parent_override_field,
                    None,
                    out,
                );
            }
            ChildNode::Slot { name, styles, .. } => {
                let is_multi = comp
                    .render
                    .as_ref()
                    .map(|r| collect_compose_slot_specs(r).len() > 1)
                    .unwrap_or(false);
                let slot_call = compose_slot_param_name(name, is_multi);
                let mut ambient_color: Option<String> = None;
                let mut link_color: Option<String> = None;
                let mut text_style_args: Vec<String> = Vec::new();
                for sb in styles {
                    if !sb.variant_combos.is_empty() {
                        continue;
                    }
                    let flat = self.graph.flatten_style_block(file, sb);
                    match sb.global_target.as_deref() {
                        None | Some("Text") => {
                            if let Some(c) = flat.get("color") {
                                ambient_color =
                                    Some(self.kotlin_style_val(file, comp, c, PrimitiveType::Color));
                            }
                            if let Some(fs) = flat.get("fontSize").or_else(|| flat.get("font-size"))
                            {
                                let resolved = self.graph.resolve_expr(file, fs);
                                if let Some(n) = resolved.as_f64() {
                                    self.require_import("androidx.compose.ui.unit.sp");
                                    text_style_args.push(format!("fontSize = {}.sp", format_num(n)));
                                }
                            }
                            if let Some(fw) =
                                flat.get("fontWeight").or_else(|| flat.get("font-weight"))
                            {
                                let resolved = self.graph.resolve_expr(file, fw);
                                if let Some(w) = resolved.as_f64() {
                                    self.require_import(
                                        "androidx.compose.ui.text.font.FontWeight",
                                    );
                                    text_style_args
                                        .push(format!("fontWeight = FontWeight({})", w.round() as i64));
                                }
                            }
                            if let Some(lh) =
                                flat.get("lineHeight").or_else(|| flat.get("line-height"))
                            {
                                let resolved = self.graph.resolve_expr(file, lh);
                                if let Some(n) = resolved.as_f64() {
                                    self.require_import("androidx.compose.ui.unit.sp");
                                    text_style_args
                                        .push(format!("lineHeight = {}.sp", format_num(n)));
                                }
                            }
                            if let Some(ls) = flat
                                .get("letterSpacing")
                                .or_else(|| flat.get("letter-spacing"))
                            {
                                let resolved = self.graph.resolve_expr(file, ls);
                                if let Some(n) = resolved.as_f64() {
                                    self.require_import("androidx.compose.ui.unit.sp");
                                    text_style_args
                                        .push(format!("letterSpacing = {}.sp", format_num(n)));
                                }
                            }
                        }
                        Some("Link") => {
                            if let Some(c) = flat.get("color") {
                                link_color =
                                    Some(self.kotlin_style_val(file, comp, c, PrimitiveType::Color));
                            }
                            if let Some(td) = flat
                                .get("textDecoration")
                                .or_else(|| flat.get("text-decoration"))
                                .and_then(Expr::as_str_like)
                            {
                                if td.contains("underline") {
                                    self.require_import(
                                        "androidx.compose.ui.text.style.TextDecoration",
                                    );
                                    text_style_args
                                        .push("textDecoration = TextDecoration.Underline".to_string());
                                }
                            }
                        }
                        Some(_) => {}
                    }
                }
                let mut providers = Vec::new();
                if let Some(col) = ambient_color {
                    self.require_import("androidx.compose.material3.LocalContentColor");
                    providers.push(format!("LocalContentColor provides {col}"));
                }
                if !text_style_args.is_empty() {
                    self.require_import("androidx.compose.material3.LocalTextStyle");
                    self.require_import("androidx.compose.ui.text.TextStyle");
                    providers.push(format!(
                        "LocalTextStyle provides LocalTextStyle.current.merge(TextStyle({}))",
                        text_style_args.join(", ")
                    ));
                }
                let inner_body = if providers.is_empty() {
                    format!("{slot_call}()")
                } else {
                    self.require_import("androidx.compose.runtime.CompositionLocalProvider");
                    format!(
                        "CompositionLocalProvider({}) {{\n{pad}    {slot_call}()\n{pad}}}",
                        providers.join(", ")
                    )
                };
                if let Some(lc) = link_color {
                    self.require_import("androidx.compose.material3.MaterialTheme");
                    out.push_str(&format!(
                        "{pad}MaterialTheme(colorScheme = MaterialTheme.colorScheme.copy(primary = {lc})) {{\n"
                    ));
                    for line in inner_body.lines() {
                        out.push_str(&format!("{pad}    {line}\n"));
                    }
                    out.push_str(&format!("{pad}}}\n"));
                } else {
                    out.push_str(&format!("{pad}{inner_body}\n"));
                }
            }
            ChildNode::Insert { .. } => {}
        }
    }
}

use super::super::*;
use super::*;

impl<'a> SwiftCtx<'a> {
    pub(in crate::swift) fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
        let Some(ref render) = comp.render else {
            return;
        };
        let vis = if comp.is_public { "public " } else { "" };
        let name = sanitize_swift_type_name(&comp.name);
        let slot_specs = collect_swift_slot_specs(render);
        let has_slot = !slot_specs.is_empty();
        let override_surface = self.build_override_surface(file, comp);
        let has_overrides = !override_surface.is_empty();
        if has_overrides {
            self.uses_overrides.set(true);
        }

        let swift_script = self.extract_swift_script(file, comp);
        if let Some(ref sc) = swift_script {
            for imp in &sc.imports {
                self.require_swift_import(imp);
            }
        }
        let controller_name = swift_script
            .as_ref()
            .and_then(|sc| sc.controller.as_deref());
        let struct_name = if controller_name.is_some() {
            format!("Base{name}")
        } else {
            name.clone()
        };
        let hoist_enums = has_slot || controller_name.is_some();

        // For generic slot components (`struct Name<Content: View>`) or controller-wrapped
        // components, emit exclusive variant enums at top level so `NameOverrides`, `BaseName`,
        // and `Name` share one unambiguous type.
        if hoist_enums {
            for v in &comp.variants {
                if let VariantKind::Exclusive { group, states, .. } = &v.kind {
                    let top_enum = format!("{name}{}", sanitize_swift_type_name(group));
                    out.push_str(&format!(
                        "{vis}enum {top_enum}: String, CaseIterable, Equatable, Sendable {{\n"
                    ));
                    for st in states {
                        out.push_str(&format!(
                            "    case {} = \"{st}\"\n",
                            swift_case_ident(st)
                        ));
                    }
                    out.push_str("}\n\n");
                }
            }
        }

        if has_overrides {
            self.emit_swift_overrides_struct(vis, &name, hoist_enums, &override_surface, out);
        }

        if has_slot {
            let generics = slot_specs
                .iter()
                .map(|s| format!("{}: View", s.generic_name))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("{vis}struct {struct_name}<{generics}>: View {{\n"));
        } else {
            out.push_str(&format!("{vis}struct {struct_name}: View {{\n"));
        }

        let mut init_params: Vec<String> = Vec::new();
        let mut init_assigns: Vec<String> = Vec::new();
        let mut prop_types: BTreeMap<String, (Option<TypeExpr>, String)> = BTreeMap::new();

        // Component props
        for (_, p) in comp.all_props() {
            let pname = escape_swift_ident(&p.name);
            let base_ty = match &p.type_expr {
                Some(te) => self.swift_type_for_expr(te),
                None => infer_swift_type_from_default(p.default.as_ref()),
            };
            let full_ty = if p.optional && !base_ty.ends_with('?') {
                format!("{base_ty}?")
            } else {
                base_ty.clone()
            };
            prop_types.insert(p.name.clone(), (p.type_expr.clone(), full_ty.clone()));
            out.push_str(&format!("    {vis}var {pname}: {full_ty}\n"));

            let default_str = if let Some(ref def) = p.default {
                format!(
                    " = {}",
                    self.swift_expr_for_type(file, def, p.type_expr.as_ref())
                )
            } else if p.optional {
                " = nil".to_string()
            } else {
                String::new()
            };
            init_params.push(format!("{pname}: {full_ty}{default_str}"));
            init_assigns.push(format!("        self.{pname} = {pname}"));
        }

        // Typed component signals -> optional SwiftUI closures + disabled flags
        for sig in &comp.signals {
            let cb_name = format!("on{}", sanitize_swift_type_name(&sig.name));
            let param_tys: Vec<String> = sig
                .params
                .iter()
                .map(|p| {
                    p.type_expr
                        .as_ref()
                        .map(|te| self.swift_type_for_expr(te))
                        .unwrap_or_else(|| match p.param_type.as_str() {
                            "number" | "f64" => "Double".to_string(),
                            "i64" | "u64" | "int" => "Int".to_string(),
                            "bool" | "boolean" => "Bool".to_string(),
                            _ => "String".to_string(),
                        })
                })
                .collect();
            let fn_ty = format!("(({}) -> Void)?", param_tys.join(", "));
            out.push_str(&format!("    {vis}var {cb_name}: {fn_ty}\n"));
            init_params.push(format!("{cb_name}: {fn_ty} = nil"));
            init_assigns.push(format!("        self.{cb_name} = {cb_name}"));
            let dis_name = format!("{}Disabled", escape_swift_ident(&sig.name));
            out.push_str(&format!("    {vis}var {dis_name}: Bool\n"));
            init_params.push(format!("{dis_name}: Bool = false"));
            init_assigns.push(format!("        self.{dis_name} = {dis_name}"));
        }

        // Manual (non-derived, non-blend-only) boolean variants become Bool props; exclusive
        // variant groups become nested Swift enums; derived variants become computed vars!
        let mut derived_variants: Vec<(&str, &[Vec<TriggerAtom>])> = Vec::new();
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Boolean { name, triggers } => {
                    if is_blend_driven_variant(comp, v) {
                        continue;
                    }
                    if is_swift_derived_variant(comp, v) {
                        derived_variants.push((name.as_str(), triggers.as_slice()));
                        continue;
                    }
                    let vname = escape_swift_ident(name);
                    out.push_str(&format!("    {vis}var {vname}: Bool\n"));
                    init_params.push(format!("{vname}: Bool = false"));
                    if let Some(ov_field) = override_surface.bool_variants.get(name) {
                        init_assigns.push(format!(
                            "        self.{vname} = overrides.{} ?? {vname}",
                            escape_swift_ident(ov_field)
                        ));
                    } else {
                        init_assigns.push(format!("        self.{vname} = {vname}"));
                    }
                }
                VariantKind::Exclusive {
                    group,
                    states,
                    initial,
                    ..
                } => {
                    let enum_name = sanitize_swift_type_name(group);
                    let gname = escape_swift_ident(group);
                    if hoist_enums {
                        out.push_str(&format!(
                            "\n    {vis}typealias {enum_name} = {name}{enum_name}\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "\n    {vis}enum {enum_name}: String, CaseIterable, Equatable, Sendable {{\n"
                        ));
                        for st in states {
                            out.push_str(&format!(
                                "        case {} = \"{st}\"\n",
                                swift_case_ident(st)
                            ));
                        }
                        out.push_str("    }\n");
                    }
                    out.push_str(&format!("    {vis}var {gname}: {enum_name}\n"));
                    let init_case = swift_case_ident(
                        if initial.is_empty() {
                            states.first().map(String::as_str).unwrap_or("default")
                        } else {
                            initial.as_str()
                        },
                    );
                    init_params.push(format!("{gname}: {enum_name} = .{init_case}"));
                    if let Some((ov_field, _)) = override_surface.exclusive_variants.get(group) {
                        init_assigns.push(format!(
                            "        self.{gname} = overrides.{} ?? {gname}",
                            escape_swift_ident(ov_field)
                        ));
                    } else {
                        init_assigns.push(format!("        self.{gname} = {gname}"));
                    }
                }
            }
        }

        let mut used_init_idents: BTreeSet<String> = [
            "overrides".to_string(),
            "content".to_string(),
            "body".to_string(),
            "id".to_string(),
        ]
        .into_iter()
        .collect();
        for (_, p) in comp.all_props() {
            used_init_idents.insert(escape_swift_ident(&p.name));
        }
        for v in &comp.variants {
            if !is_swift_derived_variant(comp, v) && !is_blend_driven_variant(comp, v) {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        used_init_idents.insert(escape_swift_ident(name));
                    }
                    VariantKind::Exclusive { group, .. } => {
                        used_init_idents.insert(escape_swift_ident(group));
                    }
                }
            }
        }
        let interaction_surface = self.build_swift_interaction_surface(
            file,
            &comp.name,
            render,
            &prop_types,
            &mut used_init_idents,
        );
        for param in &interaction_surface.params {
            out.push_str(&format!(
                "    {vis}var {}: {}\n",
                param.ident, param.swift_type
            ));
            init_params.push(format!("{}: {} = nil", param.ident, param.swift_type));
            init_assigns.push(format!("        self.{} = {}", param.ident, param.ident));
        }

        if has_overrides {
            out.push_str(&format!("    {vis}var overrides: {name}Overrides\n"));
            init_params.push(format!("overrides: {name}Overrides = .init()"));
            init_assigns.push("        self.overrides = overrides".to_string());
        }

        let motion_plan = self.build_swift_motion_plan(file, comp);
        let env_needs = scan_swift_env_needs(self.graph, file, comp, render);
        if motion_plan.time_animator.is_some()
            || motion_plan.uses_reduce_motion
            || env_needs.reduce_motion
        {
            out.push_str("    @Environment(\\.accessibilityReduceMotion) private var _pcReduceMotion\n");
        }
        if env_needs.display_scale {
            out.push_str("    @Environment(\\.displayScale) private var _pcDisplayScale\n");
        }
        if env_needs.reduce_transparency {
            out.push_str("    @Environment(\\.accessibilityReduceTransparency) private var _pcReduceTransparency\n");
        }
        if env_needs.contrast {
            out.push_str("    @Environment(\\.colorSchemeContrast) private var _pcContrast\n");
        }
        if env_needs.color_scheme {
            out.push_str("    @Environment(\\.colorScheme) private var _pcColorScheme\n");
        }
        if env_needs.layout_direction {
            out.push_str("    @Environment(\\.layoutDirection) private var _pcLayoutDir\n");
        }
        if env_needs.viewport {
            self.uses_viewport_helper.set(true);
            out.push_str("    @Environment(\\.paperclipViewport) private var _pcViewport\n");
        }
        if env_needs.container {
            out.push_str("    @State private var _pcContainerSize: CGSize = .zero\n");
        }
        for info in self.env_themes.values() {
            out.push_str(&format!(
                "    @Environment(\\.{}) private var {}\n",
                info.env_key, info.var_name
            ));
        }

        for slot in &slot_specs {
            out.push_str(&format!(
                "    private let {}: () -> {}\n",
                slot.param_name, slot.generic_name
            ));
            init_params.push(format!(
                "@ViewBuilder {}: @escaping () -> {}",
                slot.param_name, slot.generic_name
            ));
            init_assigns.push(format!("        self.{} = {}", slot.param_name, slot.param_name));
        }

        // Initializer
        out.push_str(&format!(
            "\n    {vis}init(\n        {}\n    ) {{\n{}\n    }}\n",
            init_params.join(",\n        "),
            init_assigns.join("\n")
        ));

        // Derived variant computed booleans
        for (dv_name, dv_triggers) in &derived_variants {
            let vname = escape_swift_ident(dv_name);
            let expr_swift = self.swift_trigger_expr(file, comp, dv_triggers);
            out.push_str(&format!(
                "\n    private var {vname}: Bool {{ {expr_swift} }}\n"
            ));
        }

        if has_overrides {
            out.push_str("\n    private var _pcActiveVariants: Set<String> {\n");
            let active_variant_items: Vec<&VariantDecl> = comp
                .variants
                .iter()
                .filter(|v| !is_blend_driven_variant(comp, v))
                .collect();
            if active_variant_items.is_empty() {
                out.push_str("        return []\n");
            } else {
                out.push_str("        var set = Set<String>()\n");
                for v in active_variant_items {
                    match &v.kind {
                        VariantKind::Boolean { name, .. } => {
                            let vname = escape_swift_ident(name);
                            out.push_str(&format!(
                                "        if {vname} {{ set.insert(\"{}\") }}\n",
                                escape_swift_str(name)
                            ));
                        }
                        VariantKind::Exclusive { group, .. } => {
                            let gname = escape_swift_ident(group);
                            out.push_str(&format!("        set.insert({gname}.rawValue)\n"));
                        }
                    }
                }
                out.push_str("        return set\n");
            }
            out.push_str("    }\n");
        }

        if motion_plan.uses_prop_eval {
            out.push_str(
                "\n    private static func _pcEvalStops(_ t: Double, _ stops: [(Double, Double)]) -> Double {\n        let u = min(max(t, 0.0), 1.0)\n        guard let first = stops.first else { return 0.0 }\n        if u <= first.0 { return first.1 }\n        for idx in 1..<stops.count {\n            let prev = stops[idx - 1]\n            let cur = stops[idx]\n            if u <= cur.0 {\n                let span = max(cur.0 - prev.0, 0.0001)\n                return prev.1 + (cur.1 - prev.1) * ((u - prev.0) / span)\n            }\n        }\n        return stops.last?.1 ?? first.1\n    }\n",
            );
        }

        if let Some(ref anim) = motion_plan.time_animator {
            out.push_str("\n    private struct _PcKeyframes: Sendable {\n");
            for field in &anim.fields {
                out.push_str(&format!(
                    "        var {}: {} = {}\n",
                    field.field_name,
                    field.swift_type,
                    format_swift_float(field.initial_value)
                ));
            }
            out.push_str("    }\n");
        }

        // Body
        out.push_str(&format!("\n    {vis}var body: some View {{\n"));
        self.in_view_body.set(true);
        *self.current_interactions.borrow_mut() = interaction_surface.clone();
        if let Some(ref anim) = motion_plan.time_animator {
            out.push_str("        if #available(iOS 17.0, macOS 14.0, *) {\n");
            match (&anim.when_variant, anim.loop_mode.as_str()) {
                (Some(wv), "once") => {
                    let trig = escape_swift_ident(wv);
                    out.push_str(&format!(
                        "            KeyframeAnimator(initialValue: _PcKeyframes(), trigger: _pcReduceMotion ? false : {trig}) {{ _kf in\n"
                    ));
                }
                (Some(wv), _) => {
                    let trig = escape_swift_ident(wv);
                    out.push_str(&format!(
                        "            KeyframeAnimator(initialValue: _PcKeyframes(), repeating: !_pcReduceMotion && {trig}) {{ _kf in\n"
                    ));
                }
                (None, "once") => {
                    out.push_str(
                        "            KeyframeAnimator(initialValue: _PcKeyframes(), repeating: false) { _kf in\n",
                    );
                }
                (None, _) => {
                    out.push_str(
                        "            KeyframeAnimator(initialValue: _PcKeyframes(), repeating: !_pcReduceMotion) { _kf in\n",
                    );
                }
            }
            *self.current_motion.borrow_mut() = Some(motion_plan.clone());
            self.emit_element_view(file, comp, render, 4, &prop_types, &override_surface, out);
            *self.current_motion.borrow_mut() = None;
            out.push_str("            } keyframes: { _ in\n");
            for field in &anim.fields {
                out.push_str(&format!(
                    "                KeyframeTrack(\\.{}) {{\n",
                    field.field_name
                ));
                for seg in &field.segments {
                    out.push_str(&format!("                    {}\n", seg.swift_keyframe_expr));
                }
                out.push_str("                }\n");
            }
            out.push_str("            }\n");
            for tr_mod in &motion_plan.transition_modifiers {
                out.push_str(&format!("            {tr_mod}\n"));
            }
            out.push_str("        } else {\n");
            self.emit_element_view(file, comp, render, 3, &prop_types, &override_surface, out);
            for tr_mod in &motion_plan.transition_modifiers {
                out.push_str(&format!("            {tr_mod}\n"));
            }
            out.push_str("        }\n");
        } else {
            if !motion_plan.element_bindings.is_empty() {
                *self.current_motion.borrow_mut() = Some(motion_plan.clone());
            }
            self.emit_element_view(file, comp, render, 2, &prop_types, &override_surface, out);
            *self.current_motion.borrow_mut() = None;
            for tr_mod in &motion_plan.transition_modifiers {
                out.push_str(&format!("        {tr_mod}\n"));
            }
            if env_needs.container {
                out.push_str("        .background(GeometryReader { _pcGeo in Color.clear.onAppear { _pcContainerSize = _pcGeo.size }.onChange(of: _pcGeo.size) { _, _s in _pcContainerSize = _s } })\n");
            }
        }
        *self.current_interactions.borrow_mut() = SwiftInteractionSurface::default();
        self.in_view_body.set(false);
        out.push_str("    }\n");
        out.push_str("}\n\n");

        let forward_args: Vec<String> = if has_slot || controller_name.is_some() {
            let mut args: Vec<String> = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| {
                    let pn = escape_swift_ident(&p.name);
                    format!("{pn}: {pn}")
                })
                .chain(comp.variants.iter().filter_map(|v| {
                    if !is_swift_derived_variant(comp, v) && !is_blend_driven_variant(comp, v) {
                        match &v.kind {
                            VariantKind::Boolean { name, .. } => {
                                let vn = escape_swift_ident(name);
                                return Some(format!("{vn}: {vn}"));
                            }
                            VariantKind::Exclusive { group, .. } => {
                                let gn = escape_swift_ident(group);
                                return Some(format!("{gn}: {gn}"));
                            }
                        }
                    }
                    None
                }))
                .collect();
            for param in &interaction_surface.params {
                args.push(format!("{0}: {0}", param.ident));
            }
            if has_overrides {
                args.push("overrides: overrides".to_string());
            }
            args
        } else {
            Vec::new()
        };
        let no_slot_params: Vec<String> = if has_slot {
            init_params
                .iter()
                .take(init_params.len().saturating_sub(slot_specs.len()))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        // Convenience default-slot extension so `SmartCard(title: "...")` compiles cleanly without closures!
        if has_slot {
            let where_clause = slot_specs
                .iter()
                .map(|s| format!("{} == AnyView", s.generic_name))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("{vis}extension {struct_name} where {where_clause} {{\n"));
            out.push_str(&format!(
                "    init(\n        {}\n    ) {{\n",
                no_slot_params.join(",\n        ")
            ));
            let mut init_call_parts = forward_args.clone();
            for slot in &slot_specs {
                let mut fb_body = String::new();
                if slot.fallback.is_empty() {
                    fb_body.push_str("                EmptyView()\n");
                } else {
                    fb_body.push_str("                Group {\n");
                    for child in slot.fallback {
                        self.emit_child_view(
                            file,
                            comp,
                            child,
                            5,
                            &prop_types,
                            &override_surface,
                            None,
                            &mut fb_body,
                        );
                    }
                    fb_body.push_str("                }\n");
                }
                init_call_parts.push(format!(
                    "{}: {{\n            AnyView(\n{}            )\n        }}",
                    slot.param_name, fb_body
                ));
            }
            if has_overrides && init_call_parts.iter().any(|p| p.contains("_pcActiveVariants")) {
                out.push_str("        let _pcActiveVariants: Set<String> = []\n");
            }
            out.push_str(&format!(
                "        self.init(\n            {}\n        )\n    }}\n}}\n\n",
                init_call_parts.join(",\n            ")
            ));
        }

        if let Some(ctrl_name) = controller_name {
            let (generic_decl, base_type, base_call) = if has_slot {
                let generics_decl = format!(
                    "<{}>",
                    slot_specs
                        .iter()
                        .map(|s| format!("{}: View", s.generic_name))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let generics_args = slot_specs
                    .iter()
                    .map(|s| s.generic_name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut call_parts = forward_args.clone();
                for slot in &slot_specs {
                    call_parts.push(format!("{0}: {0}", slot.param_name));
                }
                (
                    generics_decl,
                    format!("{struct_name}<{generics_args}>"),
                    call_parts.join(", "),
                )
            } else {
                (String::new(), struct_name.clone(), forward_args.join(", "))
            };
            out.push_str(&format!("{vis}struct {name}{generic_decl}: View {{\n"));
            for v in &comp.variants {
                if let VariantKind::Exclusive { group, .. } = &v.kind {
                    let enum_name = sanitize_swift_type_name(group);
                    out.push_str(&format!(
                        "    {vis}typealias {enum_name} = {name}{enum_name}\n"
                    ));
                }
            }
            out.push_str(&format!("    private let base: {base_type}\n\n"));
            out.push_str(&format!(
                "    {vis}init(\n        {}\n    ) {{\n        self.base = {struct_name}({base_call})\n    }}\n\n",
                init_params.join(",\n        "),
            ));
            out.push_str(&format!(
                "    {vis}var body: some View {{\n        {ctrl_name}(base: base)\n    }}\n}}\n\n"
            ));
            if has_slot {
                let where_clause = slot_specs
                    .iter()
                    .map(|s| format!("{} == AnyView", s.generic_name))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("{vis}extension {name} where {where_clause} {{\n"));
                out.push_str(&format!(
                    "    init(\n        {}\n    ) {{\n        self.base = {struct_name}({})\n    }}\n}}\n\n",
                    no_slot_params.join(",\n        "),
                    forward_args.join(", ")
                ));
            }
        }

        let can_zero_arg_preview = comp
            .all_props()
            .into_iter()
            .all(|(_, p)| p.optional || p.default.is_some());
        if self.options.emit_previews && comp.is_public && can_zero_arg_preview {
            out.push_str(&format!(
                "#if DEBUG\n#Preview(\"{name}\") {{\n    {name}()\n}}\n#endif\n\n"
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::swift) fn emit_child_view(
        &self,
        file: &str,
        comp: &ComponentDecl,
        child: &ChildNode,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        override_surface: &SwiftOverrideSurface,
        parent_override_field: Option<&str>,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        match child {
            ChildNode::Element(el) => {
                self.emit_element_view(file, comp, el, indent, prop_types, override_surface, out)
            }
            ChildNode::Text {
                id, value, styles, ..
            } => {
                let raw_text_expr = match value {
                    Expr::Keyword(name) if comp.all_props().iter().any(|(_, p)| p.name == *name) => {
                        escape_swift_ident(name)
                    }
                    Expr::Reference(r) if r.segments.len() == 1 => {
                        escape_swift_ident(&r.segments[0])
                    }
                    Expr::Str(s) => format!("\"{}\"", escape_swift_str(s)),
                    other => format!("\"{}\"", escape_swift_str(&format_expr(other))),
                };
                let text_expr = if let Some(field) = parent_override_field {
                    format!("overrides.{}?.text ?? ({raw_text_expr})", escape_swift_ident(field))
                } else {
                    raw_text_expr
                };
                out.push_str(&format!("{pad}Text({text_expr})"));
                let typo = extract_typography(self.graph, file, styles);
                self.emit_swift_typography_modifiers(
                    comp,
                    &typo,
                    indent,
                    prop_types,
                    true,
                    true,
                    parent_override_field,
                    out,
                );
                self.emit_node_tracking(file, id, false, indent, out);
                out.push('\n');
            }
            ChildNode::Slot { name, styles, .. } => {
                let is_multi = comp
                    .render
                    .as_ref()
                    .map(|r| collect_swift_slot_specs(r).len() > 1)
                    .unwrap_or(false);
                let (slot_param, _) = swift_slot_param_and_generic(name, is_multi);
                out.push_str(&format!("{pad}{slot_param}()"));
                for sb in styles {
                    if !sb.variant_combos.is_empty() {
                        continue;
                    }
                    let flat = self.graph.flatten_style_block(file, sb);
                    match sb.global_target.as_deref() {
                        None => {
                            if let Some(c) = flat.get("color") {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .foregroundStyle({col})"));
                            }
                            if let Some(fs) = flat.get("fontSize").or_else(|| flat.get("font-size")) {
                                let resolved = self.graph.resolve_expr(file, fs);
                                if let Some(n) = resolved.as_f64() {
                                    let weight_arg = flat
                                        .get("fontWeight")
                                        .or_else(|| flat.get("font-weight"))
                                        .and_then(|fw| self.graph.resolve_expr(file, fw).as_f64())
                                        .map(|w| format!(", weight: {}", swift_font_weight(w.round() as u16)))
                                        .unwrap_or_default();
                                    out.push_str(&format!(
                                        "\n{pad}    .font(.system(size: {}{weight_arg}))",
                                        format_num(n)
                                    ));
                                }
                            }
                            if let Some(ac) = flat.get("accentColor").or_else(|| flat.get("accent-color")) {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    ac,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                        }
                        Some("Button") => {
                            if let Some(bg) = flat
                                .get("background")
                                .or_else(|| flat.get("backgroundColor"))
                                .or_else(|| flat.get("color"))
                            {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    bg,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                            if let Some(bs) = flat.get("buttonStyle").and_then(Expr::as_str_like) {
                                let style_expr = match bs {
                                    "borderedProminent" | "prominent" => Some(".borderedProminent"),
                                    "bordered" => Some(".bordered"),
                                    "borderless" => Some(".borderless"),
                                    "plain" => Some(".plain"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .buttonStyle({se})"));
                                }
                            }
                        }
                        Some("TextField") => {
                            if let Some(c) = flat.get("color").or_else(|| flat.get("accentColor")) {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                            if let Some(ts) = flat.get("textFieldStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ts {
                                    "roundedBorder" => Some(".roundedBorder"),
                                    "plain" => Some(".plain"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .textFieldStyle({se})"));
                                }
                            }
                        }
                        Some("Toggle") => {
                            if let Some(c) = flat
                                .get("color")
                                .or_else(|| flat.get("background"))
                                .or_else(|| flat.get("accentColor"))
                            {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                            if let Some(ts) = flat.get("toggleStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ts {
                                    "switch" => Some(".switch"),
                                    "button" => Some(".button"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .toggleStyle({se})"));
                                }
                            }
                        }
                        Some("Label") => {
                            if let Some(c) = flat.get("color") {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .foregroundStyle({col})"));
                            }
                            if let Some(ls) = flat.get("labelStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ls {
                                    "titleOnly" => Some(".titleOnly"),
                                    "iconOnly" => Some(".iconOnly"),
                                    "titleAndIcon" => Some(".titleAndIcon"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .labelStyle({se})"));
                                }
                            }
                        }
                        Some("Picker") => {
                            if let Some(c) = flat.get("color").or_else(|| flat.get("accentColor")) {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                            if let Some(ps) = flat.get("pickerStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ps {
                                    "menu" => Some(".menu"),
                                    "segmented" => Some(".segmented"),
                                    "inline" => Some(".inline"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .pickerStyle({se})"));
                                }
                            }
                        }
                        Some("List") => {
                            if let Some(ls) = flat.get("listStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ls {
                                    "plain" => Some(".plain"),
                                    "inset" => Some(".inset"),
                                    "sidebar" => Some(".sidebar"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .listStyle({se})"));
                                }
                            }
                            if flat
                                .get("background")
                                .or_else(|| flat.get("backgroundColor"))
                                .and_then(Expr::as_str_like)
                                == Some("transparent")
                            {
                                out.push_str(&format!("\n{pad}    .scrollContentBackground(.hidden)"));
                            }
                        }
                        Some("ProgressView") => {
                            if let Some(c) = flat
                                .get("color")
                                .or_else(|| flat.get("background"))
                                .or_else(|| flat.get("accentColor"))
                            {
                                let col = self.swift_style_value(
                                    file,
                                    comp,
                                    c,
                                    PrimitiveType::Color,
                                    prop_types,
                                );
                                out.push_str(&format!("\n{pad}    .tint({col})"));
                            }
                            if let Some(ps) = flat.get("progressViewStyle").and_then(Expr::as_str_like) {
                                let style_expr = match ps {
                                    "circular" => Some(".circular"),
                                    "linear" => Some(".linear"),
                                    _ => None,
                                };
                                if let Some(se) = style_expr {
                                    out.push_str(&format!("\n{pad}    .progressViewStyle({se})"));
                                }
                            }
                        }
                        Some(_) => {}
                    }
                }
                out.push('\n');
            }
            ChildNode::Insert { .. } => {}
        }
    }
}

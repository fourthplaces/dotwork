use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn kotlin_animated_style_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        aliases: &[&str],
        prim: PrimitiveType,
        fallback_if_no_base: &str,
        motion_plan: &ComposeMotionPlan,
        label: &str,
        override_expr: Option<String>,
    ) -> Option<String> {
        let (_, overrides) = collect_style_property_layers(el, aliases);
        let base_expr = self.kotlin_layered_style_expr(
            file,
            comp,
            el,
            aliases,
            prim,
            fallback_if_no_base,
        )?;
        let target_expr = match override_expr {
            Some(ov) => format!("{ov} ?: ({base_expr})"),
            None => base_expr,
        };
        if motion_plan.state_specs.is_empty() && motion_plan.default_spec.is_none() {
            return Some(target_expr);
        }
        let matched_spec: Option<&str> = overrides
            .iter()
            .filter(|ov| !expr_references_optional_prop(comp, ov.value))
            .find_map(|ov| {
                for combo in ov.variant_combos {
                    for vname in combo {
                        if let Some(spec) = motion_plan.state_specs.get(vname) {
                            return Some(spec.as_str());
                        }
                        if let Some(group) = comp.variants.iter().find_map(|vd| match &vd.kind {
                            VariantKind::Exclusive { group, states, .. }
                                if states.iter().any(|s| s == vname) =>
                            {
                                Some(group.as_str())
                            }
                            _ => None,
                        }) {
                            if let Some(spec) = motion_plan.state_specs.get(group) {
                                return Some(spec.as_str());
                            }
                        }
                    }
                }
                if !ov.variant_combos.is_empty() {
                    motion_plan.default_spec.as_deref()
                } else {
                    None
                }
            });
        let Some(spec) = matched_spec else {
            return Some(target_expr);
        };
        self.require_import("androidx.compose.animation.core.snap");
        match prim {
            PrimitiveType::Color => {
                self.require_import("androidx.compose.animation.animateColorAsState");
                Some(format!(
                    "animateColorAsState(targetValue = {target_expr}, animationSpec = if (_pcReduceMotion) snap() else {spec}, label = \"{label}\").value"
                ))
            }
            PrimitiveType::Length => {
                self.require_import("androidx.compose.animation.core.animateDpAsState");
                Some(format!(
                    "animateDpAsState(targetValue = {target_expr}, animationSpec = if (_pcReduceMotion) snap() else {spec}, label = \"{label}\").value"
                ))
            }
            PrimitiveType::Number => {
                self.require_import("androidx.compose.animation.core.animateFloatAsState");
                Some(format!(
                    "animateFloatAsState(targetValue = {target_expr}, animationSpec = if (_pcReduceMotion) snap() else {spec}, label = \"{label}\").value"
                ))
            }
            _ => Some(target_expr),
        }
    }

    pub(in crate::compose) fn collect_compose_transition_props(
        &self,
        file: &str,
        tr: &TransitionDecl,
    ) -> Vec<(String, Expr)> {
        let mut out = Vec::new();
        if let Some(ref ext) = tr.extends {
            if let Some((t_file, named)) = self.graph.resolve_transition(file, ext) {
                for d in &named.props {
                    out.push((
                        d.name.clone(),
                        self.graph.resolve_expr(&t_file, &d.value),
                    ));
                }
            }
        }
        for d in &tr.props {
            out.push((d.name.clone(), self.graph.resolve_expr(file, &d.value)));
        }
        out
    }

    pub(in crate::compose) fn compose_animation_spec(&self, file: &str, tr: &TransitionDecl) -> String {
        let props = self.collect_compose_transition_props(file, tr);
        let mut duration_sec = 0.35_f64;
        for (name, val) in &props {
            if name == "duration" {
                if let Some(s) = compose_expr_to_seconds(val) {
                    duration_sec = s.max(0.05);
                }
            }
        }
        let mut spec_override: Option<String> = None;
        for (name, val) in &props {
            if name == "motion" || name == "easing" {
                spec_override = Some(self.compose_curve_expr(val, duration_sec));
            }
        }
        spec_override.unwrap_or_else(|| {
            self.require_import("androidx.compose.animation.core.FastOutSlowInEasing");
            self.require_import("androidx.compose.animation.core.tween");
            let ms = (duration_sec * 1000.0).round().max(1.0) as i64;
            format!("tween(durationMillis = {ms}, easing = FastOutSlowInEasing)")
        })
    }

    pub(in crate::compose) fn compose_curve_expr(&self, expr: &Expr, default_duration_sec: f64) -> String {
        match expr {
            Expr::FunctionCall { name, args } if name == "spring" => {
                self.require_import("androidx.compose.animation.core.spring");
                let mut duration = default_duration_sec;
                let mut bounce: Option<f64> = None;
                let mut stiffness: Option<f64> = None;
                let mut damping: Option<f64> = None;
                for (i, a) in args.iter().enumerate() {
                    match a.name.as_deref() {
                        Some("duration") => {
                            if let Some(s) = compose_expr_to_seconds(&a.value) {
                                duration = s.max(0.05);
                            }
                        }
                        Some("bounce") => {
                            if let Some(b) = a.value.as_f64() {
                                bounce = Some(b.clamp(-0.5, 0.85));
                            }
                        }
                        Some("stiffness") => {
                            if let Some(st) = a.value.as_f64() {
                                stiffness = Some(st.max(1.0));
                            }
                        }
                        Some("damping") | Some("dampingRatio") => {
                            if let Some(d) = a.value.as_f64() {
                                damping = Some(d);
                            }
                        }
                        None => match i {
                            0 => {
                                if let Some(s) = compose_expr_to_seconds(&a.value) {
                                    duration = s.max(0.05);
                                }
                            }
                            1 => {
                                if let Some(b) = a.value.as_f64() {
                                    bounce = Some(b.clamp(-0.5, 0.85));
                                }
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
                let final_stiffness = stiffness.unwrap_or_else(|| {
                    let omega = std::f64::consts::TAU / duration.max(0.05);
                    (omega * omega).clamp(50.0, 10000.0)
                });
                let final_damping = if let Some(d) = damping {
                    if d > 1.5 {
                        // Raw viscous damping coefficient c → zeta = c / (2 * sqrt(k))
                        (d / (2.0 * final_stiffness.sqrt())).clamp(0.15, 1.0)
                    } else {
                        d.clamp(0.15, 1.0)
                    }
                } else {
                    (1.0 - bounce.unwrap_or(0.15)).clamp(0.15, 1.0)
                };
                format!(
                    "spring(dampingRatio = {}f, stiffness = {}f)",
                    format_num((final_damping * 100.0).round() / 100.0),
                    format_num((final_stiffness * 100.0).round() / 100.0)
                )
            }
            Expr::FunctionCall { name, args } if name == "cubic-bezier" && args.len() == 4 => {
                self.require_import("androidx.compose.animation.core.CubicBezierEasing");
                self.require_import("androidx.compose.animation.core.tween");
                let p = |idx: usize| args[idx].value.as_f64().unwrap_or(0.5);
                let ms = (default_duration_sec * 1000.0).round().max(1.0) as i64;
                format!(
                    "tween(durationMillis = {ms}, easing = CubicBezierEasing({}f, {}f, {}f, {}f))",
                    format_num(p(0)),
                    format_num(p(1)),
                    format_num(p(2)),
                    format_num(p(3))
                )
            }
            other => {
                self.require_import("androidx.compose.animation.core.tween");
                let ms = (default_duration_sec * 1000.0).round().max(1.0) as i64;
                let s = other.as_str_like().unwrap_or("ease-in-out");
                if s.eq_ignore_ascii_case("linear") {
                    self.require_import("androidx.compose.animation.core.LinearEasing");
                    format!("tween(durationMillis = {ms}, easing = LinearEasing)")
                } else if s.eq_ignore_ascii_case("ease-in") {
                    self.require_import("androidx.compose.animation.core.FastOutLinearInEasing");
                    format!("tween(durationMillis = {ms}, easing = FastOutLinearInEasing)")
                } else if s.eq_ignore_ascii_case("ease-out") {
                    self.require_import("androidx.compose.animation.core.LinearOutSlowInEasing");
                    format!("tween(durationMillis = {ms}, easing = LinearOutSlowInEasing)")
                } else {
                    self.require_import("androidx.compose.animation.core.FastOutSlowInEasing");
                    format!("tween(durationMillis = {ms}, easing = FastOutSlowInEasing)")
                }
            }
        }
    }

    pub(in crate::compose) fn extract_compose_stop_pose(
        &self,
        file: &str,
        el: &ElementNode,
        state: &str,
    ) -> ComposeStopPose {
        let mut pose = ComposeStopPose::default();
        for s in &el.styles {
            let matches = if state == "*" || state == "base" {
                s.variant_combos.is_empty()
            } else {
                s.variant_combos
                    .iter()
                    .any(|c| c.len() == 1 && c[0] == state)
            };
            if !matches {
                continue;
            }
            for decl in &s.declarations {
                let resolved = self.graph.resolve_expr(file, &decl.value);
                match decl.name.as_str() {
                    "opacity" => {
                        if let Some(v) = resolved.as_f64() {
                            pose.opacity = Some(v);
                        }
                    }
                    "scale" => {
                        if let Some(v) = resolved.as_f64() {
                            pose.scale = Some(v);
                        }
                    }
                    "rotation" | "rotate" => {
                        if let Some(v) = resolved.as_f64() {
                            pose.rotation = Some(v);
                        }
                    }
                    "offsetX" | "offset-x" => {
                        if let Some(v) = resolved.as_f64() {
                            pose.offset_x = Some(v);
                        }
                    }
                    "offsetY" | "offset-y" => {
                        if let Some(v) = resolved.as_f64() {
                            pose.offset_y = Some(v);
                        }
                    }
                    "transform" => {
                        parse_transform_into_compose_pose(&resolved, &mut pose);
                    }
                    _ => {}
                }
            }
        }
        pose
    }

    pub(in crate::compose) fn collect_compose_owned_elements<'b>(
        &self,
        file: &str,
        el: &'b ElementNode,
        out: &mut Vec<&'b ElementNode>,
    ) {
        out.push(el);
        if self
            .graph
            .resolve_component(file, el.namespace.as_deref(), &el.tag)
            .is_some()
        {
            return;
        }
        for c in &el.children {
            if let ChildNode::Element(child_el) = c {
                self.collect_compose_owned_elements(file, child_el, out);
            }
        }
    }

    pub(in crate::compose) fn build_compose_motion_plan(&self, file: &str, comp: &ComponentDecl) -> ComposeMotionPlan {
        let mut plan = ComposeMotionPlan::default();
        let comp_name = pascal_case(&comp.name);

        // 1. State transitions (`transition a <-> b`) -> animate*AsState specs
        for tr in &comp.transitions {
            if tr.from == "enter" || tr.to == "exit" {
                continue;
            }
            let spec = self.compose_animation_spec(file, tr);
            let mut matched_any = false;
            for ep in [tr.from.as_str(), tr.to.as_str()] {
                if ep == "*" || ep == "base" {
                    continue;
                }
                if comp.variants.iter().any(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } => name == ep,
                    VariantKind::Exclusive { group, states, .. } => {
                        group == ep || states.iter().any(|s| s == ep)
                    }
                }) {
                    plan.state_specs
                        .entry(ep.to_string())
                        .or_insert_with(|| spec.clone());
                    matched_any = true;
                }
            }
            if !matched_any && (tr.from == "*" || tr.to == "*") {
                plan.default_spec.get_or_insert(spec);
            }
        }
        if !plan.state_specs.is_empty() || plan.default_spec.is_some() {
            plan.needs_reduce_motion = true;
        }

        let Some(ref render) = comp.render else {
            return plan;
        };

        // 2. Lifecycle `transition enter -> <state>` + `style variant enter` / `exit` -> `AnimatedVisibility`
        if let Some(enter_tr) = comp.transitions.iter().find(|tr| tr.from == "enter") {
            let spec = self.compose_animation_spec(file, enter_tr);
            let exit_tr = comp.transitions.iter().find(|tr| tr.to == "exit");
            let exit_spec = exit_tr
                .map(|tr| self.compose_animation_spec(file, tr))
                .unwrap_or_else(|| spec.clone());
            let enter_pose = self.extract_compose_stop_pose(file, render, "enter");
            let raw_exit_pose = self.extract_compose_stop_pose(file, render, "exit");
            let has_explicit_exit = raw_exit_pose.opacity.is_some()
                || raw_exit_pose.scale.is_some()
                || raw_exit_pose.offset_x.is_some()
                || raw_exit_pose.offset_y.is_some();
            let exit_pose = if has_explicit_exit {
                raw_exit_pose
            } else {
                enter_pose.clone()
            };
            let mut enter_parts = Vec::new();
            let mut exit_parts = Vec::new();
            let mut needs_density = false;
            if let Some(op) = enter_pose.opacity {
                if op.abs() > 1e-4 {
                    enter_parts.push(format!(
                        "fadeIn(initialAlpha = {}f, animationSpec = {spec})",
                        format_num(op)
                    ));
                } else {
                    enter_parts.push(format!("fadeIn(animationSpec = {spec})"));
                }
            }
            if let Some(sc) = enter_pose.scale {
                self.require_import("androidx.compose.animation.scaleIn");
                enter_parts.push(format!(
                    "scaleIn(initialScale = {}f, animationSpec = {spec})",
                    format_num(sc)
                ));
            }
            if let Some(oy) = enter_pose.offset_y {
                self.require_import("androidx.compose.animation.slideInVertically");
                needs_density = true;
                enter_parts.push(format!(
                    "slideInVertically(animationSpec = {spec}, initialOffsetY = {{ with(_pcDensity) {{ {}.dp.roundToPx() }} }})",
                    format_num(oy)
                ));
            }
            if let Some(ox) = enter_pose.offset_x {
                self.require_import("androidx.compose.animation.slideInHorizontally");
                needs_density = true;
                enter_parts.push(format!(
                    "slideInHorizontally(animationSpec = {spec}, initialOffsetX = {{ with(_pcDensity) {{ {}.dp.roundToPx() }} }})",
                    format_num(ox)
                ));
            }
            if let Some(op) = exit_pose.opacity {
                if op.abs() > 1e-4 {
                    exit_parts.push(format!(
                        "fadeOut(targetAlpha = {}f, animationSpec = {exit_spec})",
                        format_num(op)
                    ));
                } else {
                    exit_parts.push(format!("fadeOut(animationSpec = {exit_spec})"));
                }
            }
            if let Some(sc) = exit_pose.scale {
                self.require_import("androidx.compose.animation.scaleOut");
                exit_parts.push(format!(
                    "scaleOut(targetScale = {}f, animationSpec = {exit_spec})",
                    format_num(sc)
                ));
            }
            if let Some(oy) = exit_pose.offset_y {
                self.require_import("androidx.compose.animation.slideOutVertically");
                needs_density = true;
                exit_parts.push(format!(
                    "slideOutVertically(animationSpec = {exit_spec}, targetOffsetY = {{ with(_pcDensity) {{ {}.dp.roundToPx() }} }})",
                    format_num(oy)
                ));
            }
            if let Some(ox) = exit_pose.offset_x {
                self.require_import("androidx.compose.animation.slideOutHorizontally");
                needs_density = true;
                exit_parts.push(format!(
                    "slideOutHorizontally(animationSpec = {exit_spec}, targetOffsetX = {{ with(_pcDensity) {{ {}.dp.roundToPx() }} }})",
                    format_num(ox)
                ));
            }
            if enter_parts.is_empty() {
                enter_parts.push(format!("fadeIn(animationSpec = {spec})"));
            }
            if exit_parts.is_empty() {
                exit_parts.push(format!("fadeOut(animationSpec = {exit_spec})"));
            }
            let (visible_expr, needs_mounted_enter_state) = comp
                .variants
                .iter()
                .find_map(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } if name == &enter_tr.to => {
                        Some((name.clone(), false))
                    }
                    VariantKind::Exclusive { group, states, .. }
                        if states.iter().any(|s| s == &enter_tr.to) =>
                    {
                        let enum_name = format!("{comp_name}{}", pascal_case(group));
                        let entry = enter_tr.to.to_ascii_uppercase().replace('-', "_");
                        Some((format!("{group} == {enum_name}.{entry}"), false))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| ("_pcEntered".to_string(), true));
            plan.enter_visibility = Some(ComposeEnterVisibility {
                visible_expr,
                needs_mounted_enter_state,
                needs_density,
                enter_expr: enter_parts.join(" + "),
                exit_expr: exit_parts.join(" + "),
            });
            plan.needs_reduce_motion = true;
        }

        // 3. `blend time` -> `rememberInfiniteTransition` + `lerp(...)`; `blend <prop>` -> inline `lerp(...)`
        let mut owned_els = Vec::new();
        self.collect_compose_owned_elements(file, render, &mut owned_els);

        for blend in &comp.blends {
            if blend.stops.len() < 2 {
                continue;
            }
            let is_scroll = blend.driver.contains("scroll") || blend.driver.contains("view");
            if is_scroll {
                continue;
            }
            let mut parsed_stops: Vec<(f64, String)> = blend
                .stops
                .iter()
                .map(|s| (compose_blend_stop_frac(&s.at), s.state.clone()))
                .collect();
            parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

            let t_expr = if blend.driver == "time" {
                let mut duration_sec = 1.0_f64;
                let mut repeat_mode = "Restart";
                for p in &blend.props {
                    let resolved = self.graph.resolve_expr(file, &p.value);
                    match p.name.as_str() {
                        "duration" => {
                            if let Some(s) = compose_expr_to_seconds(&resolved) {
                                duration_sec = s.max(0.05);
                            }
                        }
                        "direction" | "repeatMode" | "repeat-mode" => {
                            if let Some(s) = resolved.as_str_like() {
                                if s.contains("alternate") || s.eq_ignore_ascii_case("reverse") {
                                    repeat_mode = "Reverse";
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let idx = plan.time_blends.len();
                let var_name = format!("_pcBlendT{idx}");
                plan.time_blends.push(ComposeTimeBlend {
                    var_name: var_name.clone(),
                    duration_ms: (duration_sec * 1000.0).round().max(1.0) as i64,
                    repeat_mode,
                });
                plan.needs_reduce_motion = true;
                var_name
            } else if comp.all_props().iter().any(|(_, p)| p.name == blend.driver) {
                format!("{}.toFloat().coerceIn(0f, 1f)", blend.driver)
            } else {
                continue;
            };

            let mut used_lerp = false;
            for el in &owned_els {
                let poses: Vec<(f64, ComposeStopPose)> = parsed_stops
                    .iter()
                    .map(|(f, st)| (*f, self.extract_compose_stop_pose(file, el, st)))
                    .collect();
                let entry = plan.element_bindings.entry(el.id.clone()).or_default();
                if let Some(e) = compose_piecewise_lerp_expr(&poses, 1.0, &t_expr, |p| p.opacity) {
                    entry.opacity = Some(e);
                    used_lerp = true;
                }
                if let Some(e) = compose_piecewise_lerp_expr(&poses, 1.0, &t_expr, |p| p.scale) {
                    entry.scale = Some(e);
                    used_lerp = true;
                }
                if let Some(e) = compose_piecewise_lerp_expr(&poses, 0.0, &t_expr, |p| p.rotation) {
                    entry.rotation = Some(e);
                    used_lerp = true;
                }
                if let Some(e) = compose_piecewise_lerp_expr(&poses, 0.0, &t_expr, |p| p.offset_x) {
                    entry.offset_x = Some(e);
                    used_lerp = true;
                }
                if let Some(e) = compose_piecewise_lerp_expr(&poses, 0.0, &t_expr, |p| p.offset_y) {
                    entry.offset_y = Some(e);
                    used_lerp = true;
                }
            }
            if used_lerp {
                self.require_import("androidx.compose.ui.util.lerp");
            }
        }

        plan
    }
}

use super::*;

#[derive(Debug, Clone, Default)]
pub(super) struct SwiftElementMotionBinding {
    pub(super) opacity: Option<String>,
    pub(super) scale: Option<String>,
    pub(super) rotation: Option<String>,
    pub(super) offset_x: Option<String>,
    pub(super) offset_y: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct SwiftKeyframeSegment {
    pub(super) swift_keyframe_expr: String,
}

#[derive(Debug, Clone)]
pub(super) struct SwiftKeyframeField {
    pub(super) field_name: String,
    pub(super) swift_type: &'static str,
    pub(super) initial_value: f64,
    pub(super) segments: Vec<SwiftKeyframeSegment>,
}

#[derive(Debug, Clone)]
pub(super) struct SwiftTimeAnimator {
    pub(super) loop_mode: String,
    pub(super) when_variant: Option<String>,
    pub(super) fields: Vec<SwiftKeyframeField>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SwiftMotionPlan {
    pub(super) time_animator: Option<SwiftTimeAnimator>,
    pub(super) element_bindings: BTreeMap<String, SwiftElementMotionBinding>,
    pub(super) transition_modifiers: Vec<String>,
    pub(super) uses_prop_eval: bool,
    pub(super) uses_reduce_motion: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SwiftStopPose {
    pub(super) opacity: Option<f64>,
    pub(super) scale: Option<f64>,
    pub(super) rotation: Option<f64>,
    pub(super) offset_x: Option<f64>,
    pub(super) offset_y: Option<f64>,
}

impl<'a> SwiftCtx<'a> {
    pub(super) fn collect_swift_owned_elements<'b>(
        &self,
        file: &str,
        el: &'b ElementNode,
        out: &mut Vec<&'b ElementNode>,
    ) {
        out.push(el);
        for child in &el.children {
            match child {
                ChildNode::Element(ch) => {
                    let is_comp = self
                        .graph
                        .resolve_component(file, ch.namespace.as_deref(), &ch.tag)
                        .is_some();
                    if !is_comp {
                        self.collect_swift_owned_elements(file, ch, out);
                    }
                }
                ChildNode::Slot { children, .. } => {
                    for fb in children {
                        if let ChildNode::Element(ch) = fb {
                            let is_comp = self
                                .graph
                                .resolve_component(file, ch.namespace.as_deref(), &ch.tag)
                                .is_some();
                            if !is_comp {
                                self.collect_swift_owned_elements(file, ch, out);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_swift_transition_props(
        &self,
        file: &str,
        tr: &TransitionDecl,
    ) -> Vec<(String, Expr)> {
        let mut out = Vec::new();
        if let Some(ref ext) = tr.extends {
            if let Some((preset_file, preset)) = self.graph.resolve_transition(file, ext) {
                for p in &preset.props {
                    out.push((
                        p.name.clone(),
                        self.graph.resolve_expr(&preset_file, &p.value),
                    ));
                }
            }
        }
        for p in &tr.props {
            out.push((p.name.clone(), self.graph.resolve_expr(file, &p.value)));
        }
        out
    }

    pub(super) fn resolve_swift_segment_curve(
        &self,
        file: &str,
        comp: &ComponentDecl,
        from_state: &str,
        to_state: &str,
    ) -> Option<Expr> {
        for tr in &comp.transitions {
            let matches = (tr.from == from_state && tr.to == to_state)
                || (tr.bidirectional && tr.from == to_state && tr.to == from_state);
            if !matches {
                continue;
            }
            let mut found = None;
            for (name, val) in self.collect_swift_transition_props(file, tr) {
                if name == "motion" || name == "easing" {
                    found = Some(val);
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    pub(super) fn extract_swift_stop_pose(
        &self,
        file: &str,
        el: &ElementNode,
        state: &str,
    ) -> SwiftStopPose {
        let mut pose = SwiftStopPose::default();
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
                        parse_transform_into_swift_pose(&resolved, &mut pose);
                    }
                    _ => {}
                }
            }
        }
        pose
    }

    pub(super) fn build_swift_motion_plan(&self, file: &str, comp: &ComponentDecl) -> SwiftMotionPlan {
        let mut plan = SwiftMotionPlan::default();

        // 1. State transitions -> `.animation(.spring(...), value: <stateProp>)`
        let real_state_props: BTreeSet<String> = comp
            .variants
            .iter()
            .filter(|v| !is_blend_driven_variant(comp, v))
            .filter_map(|v| match &v.kind {
                VariantKind::Boolean { name, .. } => Some(name.clone()),
                VariantKind::Exclusive { group, .. } => Some(group.clone()),
            })
            .collect();
        let mut emitted_anim_values = BTreeSet::new();
        for tr in &comp.transitions {
            let target_prop = [tr.to.as_str(), tr.from.as_str()]
                .into_iter()
                .find_map(|ep| {
                    if real_state_props.contains(ep) {
                        Some(ep.to_string())
                    } else {
                        comp.variants.iter().find_map(|v| match &v.kind {
                            VariantKind::Exclusive { group, states, .. }
                                if states.iter().any(|s| s == ep) =>
                            {
                                Some(group.clone())
                            }
                            _ => None,
                        })
                    }
                });
            let Some(prop_name) = target_prop else {
                continue;
            };
            if !emitted_anim_values.insert(prop_name.clone()) {
                continue;
            }
            let mut anim_expr = None;
            let mut duration = 0.35_f64;
            for (name, val) in self.collect_swift_transition_props(file, tr) {
                match name.as_str() {
                    "duration" => {
                        if let Some(s) = expr_to_seconds(&val) {
                            duration = s.max(0.05);
                        }
                    }
                    "motion" | "easing" => {
                        anim_expr = Some(swift_animation_expr(&val, duration));
                    }
                    _ => {}
                }
            }
            let swift_anim = anim_expr.unwrap_or_else(|| {
                format!(".easeInOut(duration: {})", format_swift_float(duration))
            });
            plan.transition_modifiers.push(format!(
                ".animation({swift_anim}, value: {})",
                escape_swift_ident(&prop_name)
            ));
        }

        let Some(ref render) = comp.render else {
            return plan;
        };

        // 1b. Lifecycle `transition enter -> <state>` + `style variant enter` -> SwiftUI `.transition(...)`
        let has_enter_transition = comp.transitions.iter().any(|tr| tr.from == "enter");
        if has_enter_transition {
            let enter_pose = self.extract_swift_stop_pose(file, render, "enter");
            let mut parts: Vec<String> = Vec::new();
            if enter_pose.opacity.is_some() {
                parts.push("AnyTransition.opacity".to_string());
            }
            if let Some(sc) = enter_pose.scale {
                parts.push(format!("AnyTransition.scale(scale: CGFloat({}))", format_swift_float(sc)));
            }
            if enter_pose.offset_x.is_some() || enter_pose.offset_y.is_some() {
                let ox = enter_pose.offset_x.unwrap_or(0.0);
                let oy = enter_pose.offset_y.unwrap_or(0.0);
                parts.push(format!(
                    "AnyTransition.offset(x: CGFloat({}), y: CGFloat({}))",
                    format_swift_float(ox),
                    format_swift_float(oy)
                ));
            }
            let full_tr = if parts.is_empty() {
                "AnyTransition.opacity".to_string()
            } else {
                let mut acc = parts[0].clone();
                for p in &parts[1..] {
                    acc = format!("{acc}.combined(with: {p})");
                }
                acc
            };
            plan.uses_reduce_motion = true;
            plan.transition_modifiers.push(format!(
                ".transition(_pcReduceMotion ? AnyTransition.opacity : {full_tr})"
            ));
        }

        let mut owned_els = Vec::new();
        self.collect_swift_owned_elements(file, render, &mut owned_els);

        // 2. Time-driven `blend time` -> SwiftUI `KeyframeAnimator`, `blend <prop>` -> inline lerp
        for blend in &comp.blends {
            if blend.stops.is_empty() {
                continue;
            }
            let is_scroll = blend.driver.contains("scroll") || blend.driver.contains("view");
            let matched_prop = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| p.name == blend.driver);
            let is_prop_driver = !is_scroll && blend.driver != "time" && matched_prop.is_some();

            if is_prop_driver {
                let p_ident = escape_swift_ident(&blend.driver);
                let mut parsed_stops: Vec<(f64, String)> = blend
                    .stops
                    .iter()
                    .map(|s| (swift_blend_stop_frac(&s.at), s.state.clone()))
                    .collect();
                parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                if parsed_stops.len() >= 2 {
                    let arg_expr = format!("Double({p_ident})");
                    for el in &owned_els {
                        let poses: Vec<(f64, SwiftStopPose)> = parsed_stops
                            .iter()
                            .map(|(f, st)| (*f, self.extract_swift_stop_pose(file, el, st)))
                            .collect();
                        let entry = plan.element_bindings.entry(el.id.clone()).or_default();
                        if let Some(e) = swift_piecewise_prop_expr(&poses, 1.0, &arg_expr, false, |p| p.opacity) {
                            entry.opacity = Some(e);
                            plan.uses_prop_eval = true;
                        }
                        if let Some(e) = swift_piecewise_prop_expr(&poses, 1.0, &arg_expr, true, |p| p.scale) {
                            entry.scale = Some(e);
                            plan.uses_prop_eval = true;
                        }
                        if let Some(e) = swift_piecewise_prop_expr(&poses, 0.0, &arg_expr, false, |p| p.rotation) {
                            entry.rotation = Some(e);
                            plan.uses_prop_eval = true;
                        }
                        if let Some(e) = swift_piecewise_prop_expr(&poses, 0.0, &arg_expr, true, |p| p.offset_x) {
                            entry.offset_x = Some(e);
                            plan.uses_prop_eval = true;
                        }
                        if let Some(e) = swift_piecewise_prop_expr(&poses, 0.0, &arg_expr, true, |p| p.offset_y) {
                            entry.offset_y = Some(e);
                            plan.uses_prop_eval = true;
                        }
                    }
                }
                continue;
            }

            if blend.driver != "time" || plan.time_animator.is_some() {
                continue;
            }

            let mut duration_secs = 2.0_f64;
            let mut loop_mode = "loop".to_string();
            let mut default_easing: Option<Expr> = None;
            let mut when_variant: Option<String> = None;
            for prop in &blend.props {
                let val = self.graph.resolve_expr(file, &prop.value);
                match prop.name.as_str() {
                    "duration" => {
                        if let Some(s) = expr_to_seconds(&val) {
                            duration_secs = s.max(0.05);
                        }
                    }
                    "loop" => match &val {
                        Expr::Bool(false) => loop_mode = "once".to_string(),
                        other => {
                            let s = other.as_str_like().unwrap_or("infinite").to_lowercase();
                            if matches!(s.as_str(), "once" | "none" | "1") {
                                loop_mode = "once".to_string();
                            } else if matches!(s.as_str(), "pingpong" | "alternate" | "bounce") {
                                loop_mode = "pingpong".to_string();
                            }
                        }
                    },
                    "easing" | "motion" => default_easing = Some(val),
                    "when" => {
                        if let Some(v) = val.as_str_like() {
                            if real_state_props.contains(v) {
                                when_variant = Some(v.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }

            let mut parsed_stops: Vec<(f64, String, Option<Expr>)> = blend
                .stops
                .iter()
                .map(|s| {
                    let inline_e = s.easing.as_ref().map(|e| self.graph.resolve_expr(file, e));
                    (swift_blend_stop_frac(&s.at), s.state.clone(), inline_e)
                })
                .collect();
            parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut fields = Vec::new();
            for (el_idx, el) in owned_els.iter().enumerate() {
                let prefix = if el_idx == 0 {
                    "root".to_string()
                } else {
                    format!(
                        "{}{}",
                        swift_camel_ident(el.name.as_deref().unwrap_or(&el.tag)),
                        el_idx
                    )
                };
                let poses: Vec<SwiftStopPose> = parsed_stops
                    .iter()
                    .map(|(_, st, _)| self.extract_swift_stop_pose(file, el, st))
                    .collect();

                let mut push_track = |suffix: &str,
                                      swift_type: &'static str,
                                      default_val: f64,
                                      extract: fn(&SwiftStopPose) -> Option<f64>|
                 -> Option<String> {
                    let has_non_base = parsed_stops
                        .iter()
                        .zip(&poses)
                        .any(|((_, st, _), p)| st != "*" && st != "base" && extract(p).is_some());
                    if !has_non_base {
                        return None;
                    }
                    let base_val = poses
                        .first()
                        .and_then(extract)
                        .unwrap_or(default_val);
                    let mut segments = Vec::new();
                    let mut forward_points: Vec<(f64, f64, Option<Expr>)> =
                        vec![(parsed_stops.first().map(|(f, _, _)| *f).unwrap_or(0.0), base_val, None)];
                    let mut prev_frac = parsed_stops.first().map(|(f, _, _)| *f).unwrap_or(0.0);
                    let mut prev_state = parsed_stops
                        .first()
                        .map(|(_, st, _)| st.as_str())
                        .unwrap_or("*");
                    for ((frac, st, inline_e), pose) in parsed_stops.iter().zip(&poses).skip(1) {
                        let Some(target_val) = extract(pose) else {
                            continue;
                        };
                        let seg_dur = ((frac - prev_frac) * duration_secs).max(0.01);
                        let curve = inline_e
                            .clone()
                            .or_else(|| {
                                self.resolve_swift_segment_curve(file, comp, prev_state, st)
                            })
                            .or_else(|| default_easing.clone());
                        segments.push(SwiftKeyframeSegment {
                            swift_keyframe_expr: swift_keyframe_call(
                                target_val,
                                seg_dur,
                                curve.as_ref(),
                            ),
                        });
                        forward_points.push((*frac, target_val, curve));
                        prev_frac = *frac;
                        prev_state = st.as_str();
                    }
                    if loop_mode == "pingpong" && forward_points.len() >= 2 {
                        for win in forward_points.windows(2).rev() {
                            let (f_start, v_start, _) = &win[0];
                            let (f_end, _, curve) = &win[1];
                            let seg_dur = ((*f_end - *f_start) * duration_secs).max(0.01);
                            segments.push(SwiftKeyframeSegment {
                                swift_keyframe_expr: swift_keyframe_call(
                                    *v_start,
                                    seg_dur,
                                    curve.as_ref(),
                                ),
                            });
                        }
                    }
                    if segments.is_empty() {
                        return None;
                    }
                    let field_name = format!("{prefix}{suffix}");
                    fields.push(SwiftKeyframeField {
                        field_name: field_name.clone(),
                        swift_type,
                        initial_value: base_val,
                        segments,
                    });
                    Some(format!("_kf.{field_name}"))
                };

                let opacity = push_track("Opacity", "Double", 1.0, |p| p.opacity);
                let scale = push_track("Scale", "CGFloat", 1.0, |p| p.scale);
                let rotation = push_track("Rotation", "Double", 0.0, |p| p.rotation);
                let offset_x = push_track("OffsetX", "CGFloat", 0.0, |p| p.offset_x);
                let offset_y = push_track("OffsetY", "CGFloat", 0.0, |p| p.offset_y);
                if opacity.is_some()
                    || scale.is_some()
                    || rotation.is_some()
                    || offset_x.is_some()
                    || offset_y.is_some()
                {
                    plan.element_bindings.insert(
                        el.id.clone(),
                        SwiftElementMotionBinding {
                            opacity,
                            scale,
                            rotation,
                            offset_x,
                            offset_y,
                        },
                    );
                }
            }

            if !fields.is_empty() {
                plan.time_animator = Some(SwiftTimeAnimator {
                    loop_mode,
                    when_variant,
                    fields,
                });
            }
        }

        plan
    }
}

pub(super) fn swift_blend_stop_frac(expr: &Expr) -> f64 {
    match expr {
        Expr::Number(n) => n.clamp(0.0, 1.0),
        Expr::Measurement { value, unit } if unit == "%" => (value / 100.0).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

pub(super) fn format_swift_float(v: f64) -> String {
    let s = format_num(v);
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

pub(super) fn swift_piecewise_prop_expr(
    poses: &[(f64, SwiftStopPose)],
    default_val: f64,
    arg_expr: &str,
    as_cgfloat: bool,
    extract: fn(&SwiftStopPose) -> Option<f64>,
) -> Option<String> {
    let has_any = poses.iter().skip(1).any(|(_, p)| extract(p).is_some());
    if !has_any {
        return None;
    }
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let base_v = poses.first().and_then(|(_, p)| extract(p)).unwrap_or(default_val);
    pts.push((poses.first().map(|(f, _)| *f).unwrap_or(0.0), base_v));
    for (frac, pose) in poses.iter().skip(1) {
        if let Some(v) = extract(pose) {
            pts.push((*frac, v));
        }
    }
    if pts.len() < 2 {
        return None;
    }
    let stops_lit = pts
        .iter()
        .map(|(f, v)| format!("({}, {})", format_swift_float(*f), format_swift_float(*v)))
        .collect::<Vec<_>>()
        .join(", ");
    let call = format!("Self._pcEvalStops({arg_expr}, [{stops_lit}])");
    Some(if as_cgfloat {
        format!("CGFloat({call})")
    } else {
        call
    })
}

pub(super) fn parse_transform_into_swift_pose(expr: &Expr, pose: &mut SwiftStopPose) {
    match expr {
        Expr::Spaced(items) => {
            for item in items {
                parse_transform_into_swift_pose(item, pose);
            }
        }
        Expr::FunctionCall { name, args } => match name.as_str() {
            "translateY" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_y = Some(v);
                }
            }
            "translateX" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_x = Some(v);
                }
            }
            "translate" => {
                if let Some(vx) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_x = Some(vx);
                }
                if let Some(vy) = args.get(1).and_then(|a| a.value.as_f64()) {
                    pose.offset_y = Some(vy);
                }
            }
            "scale" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.scale = Some(v);
                }
            }
            "rotate" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.rotation = Some(v);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

pub(super) fn extract_spring_params(expr: &Expr) -> Option<(f64, f64)> {
    let Expr::FunctionCall { name, args } = expr else {
        return None;
    };
    if name != "spring" {
        return None;
    }
    let mut duration = 0.45_f64;
    let mut bounce = 0.0_f64;
    for arg in args {
        match arg.name.as_deref() {
            Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
            Some("bounce") => bounce = arg.value.as_f64().unwrap_or(bounce),
            None => {
                if duration == 0.45 {
                    duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                }
            }
            _ => {}
        }
    }
    Some((duration.max(0.05), bounce.clamp(-0.99, 0.99)))
}

pub(super) fn swift_animation_expr(expr: &Expr, fallback_duration: f64) -> String {
    if let Some((dur, bounce)) = extract_spring_params(expr) {
        return format!(
            ".spring(duration: {}, bounce: {})",
            format_swift_float(dur),
            format_swift_float(bounce)
        );
    }
    if let Expr::FunctionCall { name, args } = expr {
        if name == "curve" && args.len() >= 4 {
            let nums: Vec<f64> = args.iter().filter_map(|a| a.value.as_f64()).collect();
            if nums.len() >= 4 {
                return format!(
                    ".timingCurve({}, {}, {}, {}, duration: {})",
                    format_swift_float(nums[0]),
                    format_swift_float(nums[1]),
                    format_swift_float(nums[2]),
                    format_swift_float(nums[3]),
                    format_swift_float(fallback_duration)
                );
            }
        }
    }
    let dur = format_swift_float(fallback_duration);
    match expr.as_str_like().unwrap_or("easeInOut") {
        "linear" => format!(".linear(duration: {dur})"),
        "easeIn" | "ease-in" => format!(".easeIn(duration: {dur})"),
        "easeOut" | "ease-out" => format!(".easeOut(duration: {dur})"),
        _ => format!(".easeInOut(duration: {dur})"),
    }
}

pub(super) fn swift_keyframe_call(target_val: f64, seg_duration: f64, curve: Option<&Expr>) -> String {
    let val_s = format_swift_float(target_val);
    let dur_s = format_swift_float(seg_duration);
    if let Some(c) = curve {
        if let Some((sp_dur, sp_bounce)) = extract_spring_params(c) {
            return format!(
                "SpringKeyframe({val_s}, duration: {dur_s}, spring: .init(duration: {}, bounce: {}))",
                format_swift_float(sp_dur),
                format_swift_float(sp_bounce)
            );
        }
        if c.as_str_like() == Some("linear") {
            return format!("LinearKeyframe({val_s}, duration: {dur_s})");
        }
    }
    format!("CubicKeyframe({val_s}, duration: {dur_s})")
}

pub(super) struct SwiftSlotSpec<'a> {
    pub(super) param_name: String,
    pub(super) generic_name: String,
    pub(super) fallback: &'a [ChildNode],
}

pub(super) fn swift_slot_param_and_generic(slot_name: &str, multi_slot: bool) -> (String, String) {
    if !multi_slot || slot_name.is_empty() || slot_name == "children" {
        ("content".to_string(), "Content".to_string())
    } else if slot_name == "body" {
        // Avoid shadowing SwiftUI `View.body`!
        ("bodyContent".to_string(), "BodyContent".to_string())
    } else {
        (
            escape_swift_ident(slot_name),
            format!("{}Content", sanitize_swift_type_name(slot_name)),
        )
    }
}

pub(super) fn collect_swift_slot_specs(render: &ElementNode) -> Vec<SwiftSlotSpec<'_>> {
    let raw = collect_element_slots(render);
    let unique_names: BTreeSet<&str> = raw.iter().map(|s| s.name).collect();
    let multi_slot = unique_names.len() > 1;
    let mut seen = BTreeSet::new();
    let mut named = Vec::new();
    let mut default_slot = None;
    for s in raw {
        let (param_name, generic_name) = swift_slot_param_and_generic(s.name, multi_slot);
        if !seen.insert(param_name.clone()) {
            continue;
        }
        let spec = SwiftSlotSpec {
            param_name,
            generic_name,
            fallback: s.fallback,
        };
        if spec.param_name == "content" {
            default_slot = Some(spec);
        } else {
            named.push(spec);
        }
    }
    if let Some(def) = default_slot {
        named.push(def);
    }
    named
}


use super::super::*;
use super::*;

impl<'a> CssLowerCtx<'a> {
    pub(in crate::css) fn collect_owned_elements_recursive<'b>(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &'b ElementNode,
        out: &mut Vec<(&'b ElementNode, String)>,
    ) {
        let el_class = scoped_class(&comp.name, &el.tag, &el.id);
        out.push((el, el_class));
        for child in &el.children {
            match child {
                ChildNode::Element(child_el) => {
                    // Only descend into host DOM elements owned by this component (not nested component invocations).
                    let is_component_call = self
                        .graph
                        .resolve_component(file, child_el.namespace.as_deref(), &child_el.tag)
                        .is_some();
                    if !is_component_call {
                        self.collect_owned_elements_recursive(file, comp, child_el, out);
                    }
                }
                ChildNode::Slot { children, .. } => {
                    for fb in children {
                        if let ChildNode::Element(fb_el) = fb {
                            let is_component_call = self
                                .graph
                                .resolve_component(file, fb_el.namespace.as_deref(), &fb_el.tag)
                                .is_some();
                            if !is_component_call {
                                self.collect_owned_elements_recursive(file, comp, fb_el, out);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(in crate::css) fn collect_stop_css_decls(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        state: &str,
    ) -> BTreeMap<String, String> {
        let mut decls = BTreeMap::new();
        for s in &el.styles {
            let matches_stop = if state == "*" || state == "base" {
                s.variant_combos.is_empty()
            } else {
                s.variant_combos
                    .iter()
                    .any(|c| c.len() == 1 && c[0] == state)
            };
            if !matches_stop {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            let mut expanded: Vec<(String, String)> = Vec::new();
            for (k, (raw_var, resolved)) in flat {
                let resolved = self.resolve_expr_assets(file, &resolved);
                if let Some(var_name) = raw_var {
                    let css_prop = canonical_css_prop(&k);
                    expanded.push((
                        css_prop,
                        format_css_var_with_fallback(
                            &var_name,
                            &format_css_prop_value(&k, &resolved),
                        ),
                    ));
                } else {
                    expand_structured_css_decl(&k, &resolved, &mut expanded);
                }
            }
            for (css_k, css_v) in expanded {
                decls.insert(css_k, css_v);
            }
        }
        decls
    }

    pub(in crate::css) fn extract_element_animation_delay(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
    ) -> Option<f64> {
        let mut delay = None;
        for s in &el.styles {
            if !s.variant_combos.is_empty() {
                continue;
            }
            let flat = self.flatten_style_for_css(file, comp, s);
            for (k, (_raw_var, resolved)) in flat {
                let prop = canonical_css_prop(&k);
                if prop == "animation-delay" || prop == "delay" {
                    if let Some(secs) = expr_to_seconds(&resolved) {
                        delay = Some(secs.max(0.0));
                    }
                }
            }
        }
        delay
    }

    pub(in crate::css) fn expand_variant_target_selectors(
        &self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
        el_class: &str,
        variant_name: &str,
    ) -> Vec<String> {
        let branches = self.expand_variant_to_css_branches(file, comp, variant_name);
        if branches.is_empty() {
            let s = if el_class == root_class {
                format!(".{root_class}.v-{}", sanitize_ident(variant_name))
            } else {
                format!(".{root_class}.v-{} .{el_class}", sanitize_ident(variant_name))
            };
            vec![s]
        } else {
            branches
                .into_iter()
                .map(|b| {
                    let mods = format!("{}{}", b.classes.join(""), b.pseudos.join(""));
                    if el_class == root_class {
                        format!(".{root_class}{mods}")
                    } else {
                        format!(".{root_class}{mods} .{el_class}")
                    }
                })
                .collect()
        }
    }

    pub(in crate::css) fn push_or_merge_animation_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        media: Option<String>,
        animation_val: String,
        animation_timeline: Option<String>,
    ) {
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
                && r.declarations.iter().any(|(k, _)| k == "animation")
        }) {
            if let Some((_, cur)) = existing.declarations.iter_mut().find(|(k, _)| k == "animation")
            {
                cur.push_str(", ");
                cur.push_str(&animation_val);
            }
            if let Some(tl) = animation_timeline {
                if let Some((_, cur_tl)) = existing
                    .declarations
                    .iter_mut()
                    .find(|(k, _)| k == "animation-timeline")
                {
                    cur_tl.push_str(", ");
                    cur_tl.push_str(&tl);
                } else {
                    existing
                        .declarations
                        .push(("animation-timeline".to_string(), tl));
                }
            }
            return;
        }
        let mut decls = vec![("animation".to_string(), animation_val)];
        if let Some(tl) = animation_timeline {
            decls.push(("animation-timeline".to_string(), tl));
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: decls,
        });
    }

    pub(in crate::css) fn push_reduced_motion_rule(
        &mut self,
        selector: String,
        layer: Option<String>,
        prop: &str,
        value: &str,
    ) {
        let media = Some("(prefers-reduced-motion: reduce)".to_string());
        if let Some(existing) = self.rules.iter_mut().find(|r| {
            r.selector == selector
                && r.layer == layer
                && r.media == media
                && r.container.is_none()
                && r.supports.is_none()
        }) {
            if !existing.declarations.iter().any(|(k, _)| k == prop) {
                existing
                    .declarations
                    .push((prop.to_string(), value.to_string()));
            }
            return;
        }
        self.rules.push(CssRule {
            selector,
            layer,
            media,
            container: None,
            supports: None,
            starting_style: false,
            position_try: None,
            declarations: vec![(prop.to_string(), value.to_string())],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::css) fn emit_element_keyframes(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        el_idx: usize,
        kf_prefix: &str,
        track_idx: usize,
        stops: &[(f64, String, Option<String>)],
        duration_secs: f64,
        allow_empty_legacy_root: bool,
    ) -> Option<(String, Vec<CompiledHtmlTimelineKeyframe>)> {
        // 1. Collect all non-base stop declarations first so `*` base stops emit ONLY animated properties!
        let mut non_base_decls: Vec<Option<BTreeMap<String, String>>> =
            Vec::with_capacity(stops.len());
        let mut animated_props = BTreeSet::new();
        for (_, st, _) in stops {
            if st == "*" || st == "base" {
                non_base_decls.push(None);
            } else {
                let d = self.collect_stop_css_decls(file, comp, el, st);
                for k in d.keys() {
                    animated_props.insert(k.clone());
                }
                non_base_decls.push(Some(d));
            }
        }
        let has_any_stop = !animated_props.is_empty();
        if !has_any_stop && !allow_empty_legacy_root {
            return None;
        }

        let base_filtered = if has_any_stop {
            let raw_base = self.collect_stop_css_decls(file, comp, el, "*");
            raw_base
                .into_iter()
                .filter(|(k, _)| css_prop_family_matches(k, &animated_props))
                .collect::<BTreeMap<_, _>>()
        } else {
            self.collect_stop_css_decls(file, comp, el, "*")
        };

        let kf_name = if el_idx == 0 {
            format!("{kf_prefix}_{}_{track_idx}", sanitize_ident(&comp.name))
        } else {
            format!(
                "{kf_prefix}_{}_{}_{el_idx}_{track_idx}",
                sanitize_ident(&comp.name),
                sanitize_ident(el.name.as_deref().unwrap_or(&el.tag))
            )
        };

        let mut kf = format!("@keyframes {kf_name} {{\n");
        let mut timeline_keyframes = Vec::new();
        for (s_idx, (pct, st, _inline_in)) in stops.iter().enumerate() {
            let decls = match non_base_decls[s_idx].as_ref() {
                Some(d) => d.clone(),
                None => base_filtered.clone(),
            };
            if decls.is_empty() && !allow_empty_legacy_root {
                continue;
            }
            // Inline `with <curve>` on stop `s_idx + 1` governs arrival at `s_idx + 1` (segment `s_idx -> s_idx + 1`),
            // falling back to a matching `transition st -> next_st` block.
            let seg_timing = stops.get(s_idx + 1).and_then(|(_, next_st, next_inline)| {
                next_inline
                    .clone()
                    .or_else(|| self.resolve_segment_timing_fn(file, comp, st, next_st))
            });
            kf.push_str(&format!("  {}% {{\n", format_number(*pct)));
            let prop_names: Vec<String> = decls.keys().cloned().collect();
            for (k, v) in decls {
                kf.push_str(&format!("    {k}: {v};\n"));
            }
            if let Some(ref tf) = seg_timing {
                kf.push_str(&format!("    animation-timing-function: {tf};\n"));
            }
            kf.push_str("  }\n");
            if !prop_names.is_empty() {
                timeline_keyframes.push(CompiledHtmlTimelineKeyframe {
                    id: format!(
                        "kf-{kf_prefix}-{track_idx}-{}-{s_idx}",
                        sanitize_ident(&el.id)
                    ),
                    node_id: el.id.clone(),
                    time_seconds: (pct / 100.0) * duration_secs,
                    properties: prop_names,
                    easing: seg_timing,
                });
            }
        }
        kf.push('}');
        self.keyframes.push(kf);
        Some((kf_name, timeline_keyframes))
    }

    pub(in crate::css) fn collect_resolved_transition_props(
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

    pub(in crate::css) fn resolve_segment_timing_fn(
        &self,
        file: &str,
        comp: &ComponentDecl,
        from_state: &str,
        to_state: &str,
    ) -> Option<String> {
        for tr in &comp.transitions {
            let matches = (tr.from == from_state && tr.to == to_state)
                || (tr.bidirectional && tr.from == to_state && tr.to == from_state);
            if !matches {
                continue;
            }
            let mut found = None;
            for (name, resolved) in self.collect_resolved_transition_props(file, tr) {
                if name == "motion" || name == "easing" {
                    found = Some(motion_expr_to_css_timing_fn(&resolved));
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    pub(in crate::css) fn emit_component_transitions(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
    ) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (t_idx, tr) in comp.transitions.iter().enumerate() {
            let mut css_transition = None;
            let mut duration_secs = 0.6_f64;
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut has_duration = false;
            for (name, val) in self.collect_resolved_transition_props(file, tr) {
                match name.as_str() {
                    "motion" => {
                        css_transition = Some(motion_expr_to_css_transition(&val));
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                            has_duration = true;
                        }
                    }
                    "easing" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    _ => {}
                }
            }
            if css_transition.is_none() && (has_duration || tr.from == "enter") {
                css_transition = Some(format!(
                    "all {}s {easing}",
                    format_number(duration_secs)
                ));
            }

            // Directional multi-stage transition waypoints (`transition * -> done { duration: 1.4s; 25% -> ignite with spring(...); 70% -> blastoff }`)
            if !tr.stops.is_empty() && tr.to != "*" {
                let mut full_stops: Vec<(f64, String, Option<String>)> = Vec::new();
                full_stops.push((0.0, tr.from.clone(), None));
                for stop in &tr.stops {
                    let inline_tf = stop.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    full_stops.push((blend_stop_percent(&stop.at), stop.state.clone(), inline_tf));
                }
                if full_stops
                    .last()
                    .is_none_or(|(p, _, _)| (*p - 100.0).abs() > 0.01)
                {
                    full_stops.push((100.0, tr.to.clone(), None));
                }
                full_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

                let mut keyframe_names = Vec::new();
                let mut timeline_keyframes = Vec::new();
                let mut animated_child_ordinal = 0_usize;
                for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                    let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                        file,
                        comp,
                        el,
                        el_idx,
                        "pc_tr",
                        t_idx,
                        &full_stops,
                        duration_secs,
                        false,
                    ) else {
                        continue;
                    };
                    let explicit_delay = self
                        .extract_element_animation_delay(file, comp, el)
                        .unwrap_or(0.0);
                    let total_delay =
                        explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                    animated_child_ordinal += 1;
                    keyframe_names.push(kf_name.clone());
                    timeline_keyframes.extend(el_kfs);

                    let selector = self
                        .expand_variant_target_selectors(file, comp, root_class, el_class, &tr.to)
                        .join(", ");
                    let layer = self.base_rule_layer();
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        "1",
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    self.push_reduced_motion_rule(selector, layer, "animation-duration", "0.01ms");
                }
                if !keyframe_names.is_empty() {
                    self.timelines.push(CompiledHtmlTimeline {
                        id: format!("tr-{}-{}", sanitize_ident(&comp.name), t_idx),
                        name: Some(tr.to.clone()),
                        component_name: comp.name.clone(),
                        root_class: root_class.to_string(),
                        driver: "transition".to_string(),
                        duration_seconds: duration_secs,
                        loop_mode: "once".to_string(),
                        easing,
                        when_variant: Some(tr.to.clone()),
                        keyframe_names,
                        stops: build_timeline_stops(&format!("tr-{t_idx}"), &full_stops, duration_secs),
                        keyframes: timeline_keyframes,
                    });
                }
                continue;
            }

            if let Some(t_val) = css_transition {
                let layer = self.base_rule_layer();
                let mut decls = vec![("transition".to_string(), t_val)];
                if tr.from == "enter" {
                    decls.push(("transition-behavior".to_string(), "allow-discrete".to_string()));
                }
                let selector = format!(".{root_class}");
                self.rules.push(CssRule {
                    selector: selector.clone(),
                    layer: layer.clone(),
                    media: None,
                    container: None,
                    supports: None,
                    starting_style: false,
                    position_try: None,
                    declarations: decls,
                });
                self.push_reduced_motion_rule(selector, layer, "transition-duration", "0.01ms");
            }
        }
    }

    pub(in crate::css) fn emit_component_blends(&mut self, file: &str, comp: &ComponentDecl, root_class: &str) {
        let Some(ref render) = comp.render else {
            return;
        };
        let mut owned_els = Vec::new();
        self.collect_owned_elements_recursive(file, comp, render, &mut owned_els);

        for (idx, blend) in comp.blends.iter().enumerate() {
            if blend.stops.is_empty() {
                continue;
            }
            let mut duration_secs = 2.0_f64;
            let mut loop_mode = "loop".to_string();
            let mut css_iter = "infinite".to_string();
            let mut easing = "ease-in-out".to_string();
            let mut stagger_secs = 0.0_f64;
            let mut when_variant: Option<String> = None;

            for prop in &blend.props {
                let val = self.graph.resolve_expr(file, &prop.value);
                match prop.name.as_str() {
                    "duration" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            duration_secs = secs.max(0.05);
                        }
                    }
                    "stagger" => {
                        if let Some(secs) = expr_to_seconds(&val) {
                            stagger_secs = secs.max(0.0);
                        }
                    }
                    "loop" => match &val {
                        Expr::Bool(false) => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Bool(true) => {
                            loop_mode = "loop".to_string();
                            css_iter = "infinite".to_string();
                        }
                        Expr::Number(n) if *n <= 1.0 => {
                            loop_mode = "once".to_string();
                            css_iter = "1".to_string();
                        }
                        Expr::Number(n) => {
                            loop_mode = "loop".to_string();
                            css_iter = format_number(*n);
                        }
                        other => {
                            let s = other.as_str_like().unwrap_or("infinite").to_lowercase();
                            match s.as_str() {
                                "once" | "none" | "1" => {
                                    loop_mode = "once".to_string();
                                    css_iter = "1".to_string();
                                }
                                "pingpong" | "alternate" | "bounce" => {
                                    loop_mode = "pingpong".to_string();
                                    css_iter = "infinite alternate".to_string();
                                }
                                _ => {
                                    loop_mode = "loop".to_string();
                                    css_iter = "infinite".to_string();
                                }
                            }
                        }
                    },
                    "easing" | "motion" => {
                        easing = motion_expr_to_css_timing_fn(&val);
                    }
                    "when" => {
                        if let Some(v) = val.as_str_like() {
                            when_variant = Some(v.to_string());
                        }
                    }
                    _ => {}
                }
            }

            let is_scroll_or_view =
                blend.driver.contains("scroll") || blend.driver.contains("view");
            let matched_prop = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| p.name == blend.driver);
            let is_prop_driver = !is_scroll_or_view && blend.driver != "time" && matched_prop.is_some();
            let is_time = blend.driver == "time" || (!is_scroll_or_view && !is_prop_driver);

            let prop_css_var = if let Some(prop_decl) = matched_prop {
                if is_prop_driver {
                    let var_name = format!("--pc-{}", sanitize_css_var(&blend.driver));
                    self.current_dynamic_vars
                        .insert(blend.driver.clone(), var_name.clone());
                    let default_num = prop_decl
                        .default
                        .as_ref()
                        .map(|e| self.graph.resolve_expr(file, e))
                        .and_then(|e| e.as_f64())
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0);
                    Some((var_name, default_num))
                } else {
                    None
                }
            } else {
                None
            };

            let mut parsed_stops: Vec<(f64, String, Option<String>)> = blend
                .stops
                .iter()
                .map(|s| {
                    let inline_tf = s.easing.as_ref().map(|e| {
                        let resolved = self.graph.resolve_expr(file, e);
                        motion_expr_to_css_timing_fn(&resolved)
                    });
                    (blend_stop_percent(&s.at), s.state.clone(), inline_tf)
                })
                .collect();
            parsed_stops.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut keyframe_names = Vec::new();
            let mut timeline_keyframes = Vec::new();
            let mut animated_child_ordinal = 0_usize;

            for (el_idx, (el, el_class)) in owned_els.iter().enumerate() {
                let Some((kf_name, el_kfs)) = self.emit_element_keyframes(
                    file,
                    comp,
                    el,
                    el_idx,
                    "pc_blend",
                    idx,
                    &parsed_stops,
                    duration_secs,
                    el_idx == 0 && is_scroll_or_view,
                ) else {
                    continue;
                };
                let explicit_delay = self
                    .extract_element_animation_delay(file, comp, el)
                    .unwrap_or(0.0);
                let total_delay =
                    explicit_delay + stagger_secs * (animated_child_ordinal as f64);
                animated_child_ordinal += 1;
                keyframe_names.push(kf_name.clone());
                timeline_keyframes.extend(el_kfs);

                let layer = self.base_rule_layer();
                let selector = if let Some(ref wv) = when_variant {
                    self.expand_variant_target_selectors(file, comp, root_class, el_class, wv)
                        .join(", ")
                } else {
                    format!(".{el_class}")
                };

                if is_scroll_or_view {
                    let timeline = if blend.driver.contains("scroll") {
                        "scroll()"
                    } else {
                        "view()"
                    };
                    self.push_or_merge_animation_rule(
                        selector,
                        layer,
                        None,
                        format!("{kf_name} linear both"),
                        Some(timeline.to_string()),
                    );
                } else if let Some((ref var_name, default_num)) = prop_css_var {
                    // Classic zero-JS continuous prop scrub: paused 1s linear animation scrubbed via negative delay!
                    let anim_val = format!(
                        "{kf_name} 1s linear calc(clamp(0, var({var_name}, {}), 0.9999) * -1s) 1 both paused",
                        format_number(default_num)
                    );
                    self.push_or_merge_animation_rule(selector, layer, None, anim_val, None);
                } else if is_time {
                    let anim_val = format_css_animation_shorthand(
                        &kf_name,
                        duration_secs,
                        &easing,
                        total_delay,
                        &css_iter,
                    );
                    self.push_or_merge_animation_rule(
                        selector.clone(),
                        layer.clone(),
                        None,
                        anim_val,
                        None,
                    );
                    if loop_mode != "once" {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-play-state",
                            "paused",
                        );
                    } else {
                        self.push_reduced_motion_rule(
                            selector,
                            layer,
                            "animation-duration",
                            "0.01ms",
                        );
                    }
                }
            }

            if !keyframe_names.is_empty() {
                self.timelines.push(CompiledHtmlTimeline {
                    id: format!("blend-{}-{idx}", sanitize_ident(&comp.name)),
                    name: blend.name.clone(),
                    component_name: comp.name.clone(),
                    root_class: root_class.to_string(),
                    driver: blend.driver.clone(),
                    duration_seconds: if is_prop_driver { 1.0 } else { duration_secs },
                    loop_mode,
                    easing,
                    when_variant,
                    keyframe_names,
                    stops: build_timeline_stops(
                        &format!("stop-{idx}"),
                        &parsed_stops,
                        if is_prop_driver { 1.0 } else { duration_secs },
                    ),
                    keyframes: timeline_keyframes,
                });
            }
        }
    }
}


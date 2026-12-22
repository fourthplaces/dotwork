use super::super::*;
use super::*;

impl<'a> SwiftCtx<'a> {
    pub(in crate::swift) fn emit_style_modifiers(&self, target: StyleModifierTarget<'_>, out: &mut String) {
        let StyleModifierTarget {
            file,
            comp,
            el,
            indent,
            prop_types,
            override_surface,
        } = target;
        let pad = "    ".repeat(indent);
        let ov_field = override_surface.element_parts.get(&el.id).map(String::as_str);
        let ov_patch = ov_field.map(|f| {
            format!(
                "PaperclipStylePatch.resolve(overrides.{}, activeVariants: _pcActiveVariants)",
                escape_swift_ident(f)
            )
        });
        let mut skip_flags: Vec<&'static str> = Vec::new();

        if let Some(expr_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["padding"],
            PrimitiveType::Insets,
            "EdgeInsets()",
            prop_types,
        ) {
            if let Some(ref ovp) = ov_patch {
                out.push_str(&format!("\n{pad}.padding({ovp}.resolvedPadding({expr_s}))"));
                skip_flags.push(".padding");
            } else {
                out.push_str(&format!("\n{pad}.padding({expr_s})"));
            }
        }
        for (props, edge) in [
            (&["paddingInline", "padding-inline", "paddingHorizontal", "padding-horizontal"][..], ".horizontal"),
            (&["paddingBlock", "padding-block", "paddingVertical", "padding-vertical"][..], ".vertical"),
            (&["paddingTop", "padding-top"][..], ".top"),
            (&["paddingBottom", "padding-bottom"][..], ".bottom"),
            (&["paddingLeft", "padding-left", "paddingLeading", "padding-leading"][..], ".leading"),
            (&["paddingRight", "padding-right", "paddingTrailing", "padding-trailing"][..], ".trailing"),
        ] {
            if let Some(expr_s) = self.swift_layered_style_expr(
                file,
                comp,
                el,
                props,
                PrimitiveType::Length,
                "0",
                prop_types,
            ) {
                out.push_str(&format!("\n{pad}.padding({edge}, {expr_s})"));
            }
        }

        let width_is_full_pct = matches!(
            self.collect_flattened_style_layers(file, el, &["width"]).0.as_ref().map(|(_, e)| *e),
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if width_is_full_pct {
            out.push_str(&format!("\n{pad}.frame(maxWidth: .infinity, alignment: .leading)"));
        } else if let Some(w) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["width"],
            PrimitiveType::Length,
            "0",
            prop_types,
        ) {
            if let Some(ref ovp) = ov_patch {
                out.push_str(&format!("\n{pad}.frame(width: {ovp}.width ?? ({w}))"));
                skip_flags.push(".width");
            } else {
                out.push_str(&format!("\n{pad}.frame(width: {w})"));
            }
        }
        let height_is_full_pct = matches!(
            self.collect_flattened_style_layers(file, el, &["height"]).0.as_ref().map(|(_, e)| *e),
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if height_is_full_pct {
            out.push_str(&format!("\n{pad}.frame(maxHeight: .infinity, alignment: .top)"));
        } else if let Some(h) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["height"],
            PrimitiveType::Length,
            "0",
            prop_types,
        ) {
            if let Some(ref ovp) = ov_patch {
                out.push_str(&format!("\n{pad}.frame(height: {ovp}.height ?? ({h}))"));
                skip_flags.push(".height");
            } else {
                out.push_str(&format!("\n{pad}.frame(height: {h})"));
            }
        }
        if let Some(h) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["minHeight", "min-height"],
            PrimitiveType::Length,
            "0",
            prop_types,
        ) {
            out.push_str(&format!("\n{pad}.frame(minHeight: {h})"));
        }

        let is_shape = matches!(
            el.tag.as_str(),
            "Circle" | "Capsule" | "Rectangle" | "RoundedRectangle"
        );
        // Check for Layer 1 `borderRadius` first so `glass(...)` and `contrastEdge` can share exact shape!
        let (radius_raw_base, _) = self.collect_flattened_style_layers(file, el, &["borderRadius", "border-radius"]);
        let is_pill_radius = radius_raw_base
            .as_ref()
            .is_some_and(|(rf, e)| is_pill_radius_expr(self.graph, rf, e));
        let radius_expr = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["borderRadius", "border-radius"],
            PrimitiveType::Length,
            "0",
            prop_types,
        );
        let eff_radius_expr = match (&radius_expr, &ov_patch) {
            (Some(r), Some(ovp)) => {
                skip_flags.push(".cornerRadius");
                Some(format!("({ovp}.cornerRadius ?? ({r}))"))
            }
            (Some(r), None) => Some(r.clone()),
            (None, _) => None,
        };
        let corner_style = self
            .collect_flattened_style_layers(file, el, &["cornerShape", "corner-shape"])
            .0
            .and_then(|(_, e)| e.as_str_like())
            .map(|s| match s.to_ascii_lowercase().as_str() {
                "round" | "circular" => ".circular",
                _ => ".continuous",
            })
            .unwrap_or(".continuous");
        let shape_for_clip = |r_opt: Option<&str>| -> String {
            if is_pill_radius {
                "Capsule()".to_string()
            } else if let Some(r) = r_opt {
                format!("RoundedRectangle(cornerRadius: {r}, style: {corner_style})")
            } else {
                "Rectangle()".to_string()
            }
        };

        if !is_shape {
            // Preserve symbolic token refs inside `glass(fallback: t.overlay)` (even when inherited via
            // `style extends`!) so SwiftUI reads reactive `@Environment` `_pcEnvTheme.overlay`!
            let (bg_base_raw, _) =
                self.collect_flattened_style_layers(file, el, &["background", "backgroundColor"]);
            let glass_fallback = bg_base_raw.as_ref().and_then(|(bf, e)| {
                extract_glass_fallback_expr(e)
                    .map(|fb| (bf.clone(), fb))
                    .or_else(|| {
                        let r = self.graph.resolve_expr(bf, e);
                        extract_glass_fallback_expr(&r).map(|fb| (bf.clone(), fb))
                    })
            });
            let gradient_bg = bg_base_raw.as_ref().and_then(|(_, e)| swift_linear_gradient_expr(e));
            if let Some((fb_file, fb_expr)) = glass_fallback {
                self.uses_glass_helper.set(true);
                let fb_color =
                    self.swift_style_value(&fb_file, comp, &fb_expr, PrimitiveType::Color, prop_types);
                let shape_s = shape_for_clip(eff_radius_expr.as_deref());
                out.push_str(&format!(
                    "\n{pad}.background(_pcGlassBackground({fb_color}, in: {shape_s}, reduceTransparency: _pcReduceTransparency))"
                ));
            } else if let Some(grad_s) = gradient_bg {
                out.push_str(&format!("\n{pad}.background({grad_s})"));
            } else if let Some(bg_s) = self.swift_layered_style_expr(
                file,
                comp,
                el,
                &["background", "backgroundColor"],
                PrimitiveType::Color,
                "Color.clear",
                prop_types,
            ) {
                if let Some(ref ovp) = ov_patch {
                    out.push_str(&format!("\n{pad}.background({ovp}.background ?? ({bg_s}))"));
                    skip_flags.push(".background");
                } else {
                    out.push_str(&format!("\n{pad}.background({bg_s})"));
                }
            }
        }

        let emitted_fg = if let Some(fg_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["color"],
            PrimitiveType::Color,
            "Color.primary",
            prop_types,
        ) {
            if let Some(ref ovp) = ov_patch {
                out.push_str(&format!("\n{pad}.foregroundStyle({ovp}.color ?? ({fg_s}))"));
                skip_flags.push(".color");
            } else {
                out.push_str(&format!("\n{pad}.foregroundStyle({fg_s})"));
            }
            true
        } else {
            false
        };

        let typo = extract_typography(self.graph, file, &el.styles);
        let is_text_el = matches!(el.tag.as_str(), "Text" | "Label");
        let (typo_emitted_color, typo_emitted_font_size) = self.emit_swift_typography_modifiers(
            comp,
            &typo,
            indent,
            prop_types,
            !emitted_fg,
            is_text_el,
            ov_field,
            out,
        );
        if ov_patch.is_some() {
            if typo_emitted_color && !skip_flags.contains(&".color") {
                skip_flags.push(".color");
            }
            if typo_emitted_font_size {
                skip_flags.push(".fontSize");
            }
        }

        if is_pill_radius {
            out.push_str(&format!("\n{pad}.clipShape(Capsule())"));
        } else if let Some(ref r) = eff_radius_expr {
            out.push_str(&format!(
                "\n{pad}.clipShape(RoundedRectangle(cornerRadius: {r}, style: .continuous))"
            ));
        }

        // Optional record variant border (`style variant hasBorder { borderWidth: border.width; ... }`)
        let has_border_style = el.styles.iter().any(|sb| {
            sb.variant_combos.iter().flatten().any(|v| {
                comp.variants.iter().any(|vd| match &vd.kind {
                    VariantKind::Boolean { name, triggers } if name == v => {
                        triggers.iter().flatten().any(|atom| {
                            matches!(atom, TriggerAtom::Reference(r) if r.segments.first().map(String::as_str) == Some("border"))
                        })
                    }
                    _ => false,
                })
            })
        });
        let stroke_shape = shape_for_clip(eff_radius_expr.as_deref().or(Some("0")));
        if has_border_style && prop_types.contains_key("border") {
            out.push_str(&format!(
                "\n{pad}.overlay {{\n{pad}    if let border = border {{\n{pad}        {stroke_shape}\n{pad}            .stroke(border.color, lineWidth: border.width)\n{pad}    }}\n{pad}}}"
            ));
        } else if let Some(bc_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["borderColor", "border-color"],
            PrimitiveType::Color,
            "Color.clear",
            prop_types,
        ) {
            let (bw_raw, _) =
                self.collect_flattened_style_layers(file, el, &["borderWidth", "border-width"]);
            let is_hairline = bw_raw
                .as_ref()
                .is_some_and(|(_, e)| e.as_str_like() == Some("hairline"));
            let bw_s = if is_hairline {
                "(1.0 / _pcDisplayScale)".to_string()
            } else {
                self.swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["borderWidth", "border-width"],
                    PrimitiveType::Length,
                    "1",
                    prop_types,
                )
                .unwrap_or_else(|| "1".to_string())
            };
            if let Some(ref ovp) = ov_patch {
                out.push_str(&format!(
                    "\n{pad}.overlay(\n{pad}    {stroke_shape}\n{pad}        .stroke({ovp}.borderColor ?? ({bc_s}), lineWidth: {ovp}.borderWidth ?? ({bw_s}))\n{pad})"
                ));
                skip_flags.push(".border");
            } else {
                out.push_str(&format!(
                    "\n{pad}.overlay(\n{pad}    {stroke_shape}\n{pad}        .stroke({bc_s}, lineWidth: {bw_s})\n{pad})"
                ));
            }
        }

        // Layer 1 Increased Contrast edge (`contrastEdge: t.borderStrong`)
        if let Some(ce_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["contrastEdge", "contrast-edge"],
            PrimitiveType::Color,
            "Color.clear",
            prop_types,
        ) {
            out.push_str(&format!(
                "\n{pad}.overlay(\n{pad}    {stroke_shape}\n{pad}        .stroke(_pcContrast == .increased ? {ce_s} : Color.clear, lineWidth: 1.0 / _pcDisplayScale)\n{pad})"
            ));
        }

        // Native iOS 44pt minimum hit target (`hitTarget: 44px`)
        if let Some(ht_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["hitTarget", "hit-target"],
            PrimitiveType::Length,
            "44",
            prop_types,
        ) {
            out.push_str(&format!(
                "\n{pad}.frame(minWidth: {ht_s}, minHeight: {ht_s})\n{pad}.contentShape(Rectangle())"
            ));
        }

        // Native iOS numeric text transition (`contentTransition: "numericText"`)
        let base_decls_mod = self.collect_flattened_base_decls(file, el);
        if base_decls_mod
            .get("contentTransition")
            .or_else(|| base_decls_mod.get("content-transition"))
            .and_then(|e| e.as_str_like())
            .is_some_and(|s| s.eq_ignore_ascii_case("numericText") || s.eq_ignore_ascii_case("numeric"))
            || el
                .args
                .iter()
                .find(|(k, _)| k == "contentTransition")
                .and_then(|(_, v)| v.as_str_like())
                .is_some_and(|s| s.eq_ignore_ascii_case("numericText") || s.eq_ignore_ascii_case("numeric"))
        {
            out.push_str(&format!("\n{pad}.contentTransition(.numericText())"));
        }

        // Native iOS haptic feedback (`sensoryFeedback: "selection" | "impact" | "success"`)
        if let Some((_, fb_v)) = el.args.iter().find(|(k, _)| k == "sensoryFeedback") {
            if let Some(fb) = fb_v.as_str_like() {
                let fb_expr = match fb.trim() {
                    "impact" => ".impact(flexibility: .soft)",
                    "success" => ".success",
                    "warning" => ".warning",
                    "error" => ".error",
                    _ => ".selection",
                };
                let trig_s = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "feedbackTrigger" || k == "trigger")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "true".to_string());
                out.push_str(&format!(
                    "\n{pad}.sensoryFeedback({fb_expr}, trigger: {trig_s})"
                ));
            }
        }

        // Typed subtree mode remapping (`mode: t.block`, `mode: [t.dark, t.block]`, or legacy `surface: "block"`)
        let mode_arg_list: Vec<String> = el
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
        if !mode_arg_list.is_empty() {
            if let Some(theme_info) = self.env_themes.values().next() {
                if mode_arg_list.len() == 1 {
                    out.push_str(&format!(
                        "\n{pad}.{}(\"{}\")",
                        theme_info.surface_method,
                        escape_swift_str(&mode_arg_list[0])
                    ));
                } else {
                    let quoted: Vec<String> = mode_arg_list
                        .iter()
                        .map(|m| format!("\"{}\"", escape_swift_str(m)))
                        .collect();
                    out.push_str(&format!(
                        "\n{pad}.{}([{}])",
                        theme_info.surface_method,
                        quoted.join(", ")
                    ));
                }
            }
        } else {
            let surface_opt = el
                .args
                .iter()
                .find(|(k, _)| k == "surface")
                .and_then(|(_, v)| v.as_str_like())
                .or_else(|| {
                    base_decls_mod
                        .get("surface")
                        .and_then(|e| e.as_str_like())
                });
            if let Some(surf) = surface_opt {
                if let Some(theme_info) = self.env_themes.values().next() {
                    out.push_str(&format!(
                        "\n{pad}.{}(\"{}\")",
                        theme_info.surface_method,
                        escape_swift_str(surf)
                    ));
                }
            }
        }

        let motion_binding = self
            .current_motion
            .borrow()
            .as_ref()
            .and_then(|m| m.element_bindings.get(&el.id).cloned());

        if let Some(ref mb) = motion_binding {
            if let Some(ref op_expr) = mb.opacity {
                out.push_str(&format!("\n{pad}.opacity({op_expr})"));
            }
            if let Some(ref sc_expr) = mb.scale {
                out.push_str(&format!("\n{pad}.scaleEffect({sc_expr})"));
            }
            if let Some(ref rot_expr) = mb.rotation {
                out.push_str(&format!("\n{pad}.rotationEffect(.degrees({rot_expr}))"));
            }
            if mb.offset_x.is_some() || mb.offset_y.is_some() {
                let ox = mb.offset_x.as_deref().unwrap_or("0");
                let oy = mb.offset_y.as_deref().unwrap_or("0");
                out.push_str(&format!("\n{pad}.offset(x: {ox}, y: {oy})"));
            }
        }

        if motion_binding
            .as_ref()
            .is_none_or(|mb| mb.opacity.is_none())
        {
            if let Some(op_s) = self.swift_layered_style_expr(
                file,
                comp,
                el,
                &["opacity"],
                PrimitiveType::Number,
                "1.0",
                prop_types,
            ) {
                if let Some(ref ovp) = ov_patch {
                    out.push_str(&format!("\n{pad}.opacity({ovp}.opacity ?? ({op_s}))"));
                    skip_flags.push(".opacity");
                } else {
                    out.push_str(&format!("\n{pad}.opacity({op_s})"));
                }
            }
        }

        if let Some(field) = ov_field {
            if skip_flags.is_empty() {
                out.push_str(&format!(
                    "\n{pad}.paperclipOverride(overrides.{}, activeVariants: _pcActiveVariants)",
                    escape_swift_ident(field)
                ));
            } else {
                out.push_str(&format!(
                    "\n{pad}.paperclipOverride(overrides.{}, activeVariants: _pcActiveVariants, skip: [{}])",
                    escape_swift_ident(field),
                    skip_flags.join(", ")
                ));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::swift) fn emit_swift_typography_modifiers(
        &self,
        comp: &ComponentDecl,
        typo: &ResolvedTypography<'_>,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        emit_color: bool,
        is_text_node: bool,
        override_field: Option<&str>,
        out: &mut String,
    ) -> (bool, bool) {
        if typo.is_empty() {
            return (false, false);
        }
        let pad = "    ".repeat(indent);
        let ov_patch = override_field.map(|f| {
            format!(
                "PaperclipStylePatch.resolve(overrides.{}, activeVariants: _pcActiveVariants)",
                escape_swift_ident(f)
            )
        });
        let wrap_size = |base_sz: String| -> String {
            if let Some(ref ovp) = ov_patch {
                format!("{ovp}.fontSize ?? {base_sz}")
            } else {
                base_sz
            }
        };

        let mut emitted_font_size = false;
        let weight_tok = typo.font_weight.map(swift_font_weight);
        let family_lower = typo
            .font_family
            .as_deref()
            .map(|f| f.trim().to_ascii_lowercase());

        // Dynamic Type first (`textStyle: "headline" | "body" | "largeTitle" ...`)
        if let Some(ref ts) = typo.text_style {
            if let Some(swift_ts) = swift_dynamic_text_style(ts) {
                out.push_str(&format!("\n{pad}.font({swift_ts})"));
                if let Some(w) = weight_tok {
                    out.push_str(&format!("\n{pad}.fontWeight({w})"));
                }
                if let Some(ref des) = typo.font_design {
                    let d_tok = match des.as_str() {
                        "serif" => Some(".serif"),
                        "monospaced" | "mono" => Some(".monospaced"),
                        "rounded" => Some(".rounded"),
                        _ => None,
                    };
                    if let Some(d) = d_tok {
                        out.push_str(&format!("\n{pad}.fontDesign({d})"));
                    }
                } else if matches!(
                    family_lower.as_deref(),
                    Some("monospace" | "ui-monospace" | "sf mono" | "menlo" | "courier")
                ) {
                    out.push_str(&format!("\n{pad}.fontDesign(.monospaced)"));
                } else if matches!(
                    family_lower.as_deref(),
                    Some("serif" | "ui-serif" | "georgia" | "new york")
                ) {
                    out.push_str(&format!("\n{pad}.fontDesign(.serif)"));
                }
            }
        } else {
            match family_lower.as_deref() {
                Some("monospace" | "ui-monospace" | "sf mono" | "menlo" | "courier") => {
                    let sz = wrap_size(format_num(typo.font_size_pt.unwrap_or(14.0)));
                    emitted_font_size = true;
                    if let Some(w) = weight_tok {
                        out.push_str(&format!(
                            "\n{pad}.font(.system(size: {sz}, weight: {w}, design: .monospaced))"
                        ));
                    } else {
                        out.push_str(&format!(
                            "\n{pad}.font(.system(size: {sz}, design: .monospaced))"
                        ));
                    }
                }
                Some("serif" | "ui-serif" | "georgia" | "new york") => {
                    let sz = wrap_size(format_num(typo.font_size_pt.unwrap_or(14.0)));
                    emitted_font_size = true;
                    if let Some(w) = weight_tok {
                        out.push_str(&format!(
                            "\n{pad}.font(.system(size: {sz}, weight: {w}, design: .serif))"
                        ));
                    } else {
                        out.push_str(&format!(
                            "\n{pad}.font(.system(size: {sz}, design: .serif))"
                        ));
                    }
                }
                None | Some("system-ui" | "sans-serif" | "-apple-system" | "sf pro") => {
                    if let Some(sz_val) = typo.font_size_pt {
                        let sz = wrap_size(format_num(sz_val));
                        emitted_font_size = true;
                        if let Some(w) = weight_tok {
                            out.push_str(&format!("\n{pad}.font(.system(size: {sz}, weight: {w}))"));
                        } else {
                            out.push_str(&format!("\n{pad}.font(.system(size: {sz}))"));
                        }
                    } else if let Some(w) = weight_tok {
                        out.push_str(&format!("\n{pad}.fontWeight({w})"));
                    }
                }
                Some(_) => {
                    if let Some(ref fam) = typo.font_family {
                        let sz = wrap_size(format_num(typo.font_size_pt.unwrap_or(14.0)));
                        emitted_font_size = true;
                        out.push_str(&format!(
                            "\n{pad}.font(.custom(\"{}\", size: {sz}))",
                            escape_swift_str(fam)
                        ));
                    }
                    if let Some(w) = weight_tok {
                        out.push_str(&format!("\n{pad}.fontWeight({w})"));
                    }
                }
            }
        }
        if typo.tabular_nums {
            out.push_str(&format!("\n{pad}.monospacedDigit()"));
        }

        let mut emitted_color = false;
        if emit_color {
            if let Some(ref c) = typo.color {
                let fg_s =
                    self.swift_style_value(&c.file, comp, c.expr, PrimitiveType::Color, prop_types);
                if let Some(ref ovp) = ov_patch {
                    out.push_str(&format!("\n{pad}.foregroundStyle({ovp}.color ?? ({fg_s}))"));
                } else {
                    out.push_str(&format!("\n{pad}.foregroundStyle({fg_s})"));
                }
                emitted_color = true;
            }
        }

        if typo.italic == Some(true) {
            out.push_str(&format!("\n{pad}.italic()"));
        }
        if let Some(ref dec) = typo.text_decoration {
            if dec == "underline" {
                out.push_str(&format!("\n{pad}.underline()"));
            } else if dec == "line-through" {
                out.push_str(&format!("\n{pad}.strikethrough()"));
            }
        }
        if let Some(ls) = typo.resolved_letter_spacing_pt() {
            if ls.abs() > 1e-6 {
                out.push_str(&format!("\n{pad}.kerning({})", format_num(ls)));
            }
        }
        if let Some(lh_pt) = typo.resolved_line_height_pt() {
            let base = typo.font_size_pt.unwrap_or(14.0);
            let extra = ((lh_pt - base).max(0.0) * 100.0).round() / 100.0;
            out.push_str(&format!("\n{pad}.lineSpacing({})", format_num(extra)));
        }
        if let Some(ref al) = typo.text_align {
            let swift_al = match al.as_str() {
                "center" => ".center",
                "right" | "end" => ".trailing",
                _ => ".leading",
            };
            out.push_str(&format!("\n{pad}.multilineTextAlignment({swift_al})"));
        }
        if let Some(ref tt) = typo.text_transform {
            match tt.as_str() {
                "uppercase" => out.push_str(&format!("\n{pad}.textCase(.uppercase)")),
                "lowercase" => out.push_str(&format!("\n{pad}.textCase(.lowercase)")),
                _ => {}
            }
        }
        if is_text_node {
            if let Some(lines) = typo.line_clamp {
                out.push_str(&format!("\n{pad}.lineLimit({lines})"));
            }
        }
        (emitted_color, emitted_font_size)
    }

    pub(in crate::swift) fn collect_flattened_raw_style_block<'b>(
        &'b self,
        from_file: &str,
        sb: &'b StyleBlock,
        out: &mut BTreeMap<String, (String, &'b Expr)>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &sb.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.graph.resolve_style_mixin(from_file, ext) {
                self.collect_flattened_raw_style_block(&target_file, mixin, out, visited);
            }
        }
        for d in &sb.declarations {
            out.insert(d.name.clone(), (from_file.to_string(), &d.value));
        }
    }

    pub(in crate::swift) fn collect_flattened_base_decls<'b>(
        &'b self,
        file: &str,
        el: &'b ElementNode,
    ) -> BTreeMap<String, &'b Expr> {
        let mut flat: BTreeMap<String, (String, &'b Expr)> = BTreeMap::new();
        for sb in &el.styles {
            if sb.is_base() {
                let mut visited = BTreeSet::new();
                self.collect_flattened_raw_style_block(file, sb, &mut flat, &mut visited);
            }
        }
        flat.into_iter().map(|(k, (_, e))| (k, e)).collect()
    }

    #[allow(clippy::type_complexity)]
    pub(in crate::swift) fn collect_flattened_style_layers<'b>(
        &'b self,
        file: &str,
        el: &'b ElementNode,
        aliases: &[&str],
    ) -> (Option<(String, &'b Expr)>, Vec<(Vec<Vec<String>>, String, &'b Expr)>) {
        let mut base: Option<(String, &'b Expr)> = None;
        let mut overrides: Vec<(Vec<Vec<String>>, String, &'b Expr)> = Vec::new();
        for sb in &el.styles {
            if sb.pseudo.is_some() || sb.global_target.is_some() {
                continue;
            }
            let mut flat = BTreeMap::new();
            let mut visited = BTreeSet::new();
            self.collect_flattened_raw_style_block(file, sb, &mut flat, &mut visited);
            let mut found: Option<(String, &'b Expr)> = None;
            for alias in aliases {
                if let Some((owner_f, expr)) = flat.get(*alias) {
                    found = Some((owner_f.clone(), *expr));
                }
            }
            if let Some((owner_f, expr)) = found {
                if sb.variant_combos.is_empty() {
                    base = Some((owner_f, expr));
                } else {
                    overrides.push((sb.variant_combos.clone(), owner_f, expr));
                }
            }
            // Inherit 1-level `nested_styles` (`style variant ...`) from extended `public style` mixins!
            if sb.variant_combos.is_empty() {
                for ext in &sb.extends {
                    if let Some((mixin_file, mixin)) = self.graph.resolve_style_mixin(file, ext) {
                        for nested in &mixin.nested_styles {
                            if nested.pseudo.is_some()
                                || nested.global_target.is_some()
                                || nested.variant_combos.is_empty()
                            {
                                continue;
                            }
                            let mut nflat = BTreeMap::new();
                            let mut nvisited = BTreeSet::new();
                            self.collect_flattened_raw_style_block(
                                &mixin_file,
                                nested,
                                &mut nflat,
                                &mut nvisited,
                            );
                            for alias in aliases {
                                if let Some((owner_f, expr)) = nflat.get(*alias) {
                                    overrides.push((
                                        nested.variant_combos.clone(),
                                        owner_f.clone(),
                                        *expr,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        (base, overrides)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::swift) fn swift_layered_style_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        aliases: &[&str],
        prim: PrimitiveType,
        fallback_if_no_base: &str,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let (base, overrides) = self.collect_flattened_style_layers(file, el, aliases);
        let valid_overrides: Vec<(String, String)> = overrides
            .into_iter()
            .filter(|(_, _, v)| !expr_references_optional_prop(comp, v))
            .filter_map(|(combos, owner_f, v)| {
                let cond = swift_variant_combos_cond(comp, &combos)?;
                let val = self.swift_style_value(&owner_f, comp, v, prim, prop_types);
                Some((cond, val))
            })
            .collect();

        if base.is_none() && valid_overrides.is_empty() {
            return None;
        }
        let mut acc = base
            .map(|(owner_f, e)| self.swift_style_value(&owner_f, comp, e, prim, prop_types))
            .unwrap_or_else(|| fallback_if_no_base.to_string());
        for (cond, val) in valid_overrides {
            acc = format!("({cond} ? {val} : {acc})");
        }
        Some(acc)
    }

    pub(in crate::swift) fn swift_style_value(
        &self,
        file: &str,
        comp: &ComponentDecl,
        expr: &Expr,
        prim: PrimitiveType,
        _prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> String {
        match expr {
            Expr::Keyword(k) if comp.all_props().iter().any(|(_, p)| p.name == *k) => {
                escape_swift_ident(k)
            }
            Expr::Reference(r) if comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) => {
                r.segments
                    .iter()
                    .map(|s| escape_swift_ident(s))
                    .collect::<Vec<_>>()
                    .join(".")
            }
            other => self.swift_expr_for_type(file, other, Some(&TypeExpr::Primitive { primitive: prim })),
        }
    }

    pub(in crate::swift) fn find_union_switch_for_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
    ) -> Option<(String, paperclip::DiscriminatedUnionInfo)> {
        for sb in &el.styles {
            for vname in sb.variant_combos.iter().flatten() {
                let triggers = comp.variants.iter().find_map(|v| match &v.kind {
                    VariantKind::Boolean { name, triggers } if name == vname => Some(triggers),
                    _ => None,
                });
                let Some(triggers) = triggers else {
                    continue;
                };
                for group in triggers {
                    for atom in group {
                        if let TriggerAtom::Compare { left, .. } = atom {
                            if left.segments.len() == 2 {
                                let prop_name = &left.segments[0];
                                if let Some((_, p)) =
                                    comp.all_props().into_iter().find(|(_, p)| p.name == *prop_name)
                                {
                                    if let Some(ref te) = p.type_expr {
                                        if let Some((owner, TypeExpr::Union { variants })) =
                                            self.graph.resolve_type_expr(file, te)
                                        {
                                            if let Some(du) =
                                                extract_discriminated_union(self.graph, &owner, &variants)
                                            {
                                                return Some((prop_name.clone(), du));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

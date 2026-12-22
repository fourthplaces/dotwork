use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    /// Routing policy telling `resolve_element_styles` which style properties are passed as
    /// native Material 3 composable parameters instead of outer `Modifier` chains.
    pub(in crate::compose) fn style_routing_for_tag(tag: &str) -> ComposeStyleRouting {
        let is_m3_control = matches!(
            tag,
            "Button" | "TextField" | "Switch" | "Slider" | "Surface" | "Card" | "ModalBottomSheet"
        );
        ComposeStyleRouting {
            routes_native_shape: is_m3_control,
            routes_native_bg: is_m3_control
                || matches!(
                    tag,
                    "Scaffold"
                        | "TopAppBar"
                        | "CenterAlignedTopAppBar"
                        | "NavigationBar"
                        | "HorizontalDivider"
                ),
            routes_inner_padding: matches!(
                tag,
                "Button" | "Surface" | "Card" | "LazyColumn" | "LazyRow" | "LazyVerticalGrid"
            ),
            needs_fg_or_tint: is_m3_control
                || matches!(
                    tag,
                    "Scaffold"
                        | "TopAppBar"
                        | "CenterAlignedTopAppBar"
                        | "NavigationBar"
                        | "Icon"
                        | "CircularProgressIndicator"
                        | "HorizontalDivider"
                ),
            needs_border: matches!(tag, "Surface" | "Card"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::compose) fn resolve_element_styles(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        base: &BTreeMap<String, Expr>,
        is_root: bool,
        this_override_field: Option<&str>,
        motion_plan: &ComposeMotionPlan,
        routing: ComposeStyleRouting,
    ) -> ComposeElementStyles {
        let ov_patch = this_override_field
            .map(|f| format!("PaperclipStylePatch.resolve(overrides.{f}, _pcActiveVariants)"));
        let mut skip_args: Vec<&'static str> = Vec::new();
        let el_motion = motion_plan.element_bindings.get(&el.id);

        let mut mod_chain = if is_root {
            "modifier".to_string()
        } else {
            "Modifier".to_string()
        };
        if let Some(bm) = el_motion {
            if bm.offset_x.is_some() || bm.offset_y.is_some() {
                let ox = bm.offset_x.as_deref().unwrap_or("0f");
                let oy = bm.offset_y.as_deref().unwrap_or("0f");
                mod_chain.push_str(&format!(".offset(x = ({ox}).dp, y = ({oy}).dp)"));
            }
            if let Some(ref sc) = bm.scale {
                self.require_import("androidx.compose.ui.draw.scale");
                mod_chain.push_str(&format!(".scale({sc})"));
            }
            if let Some(ref rot) = bm.rotation {
                self.require_import("androidx.compose.ui.draw.rotate");
                mod_chain.push_str(&format!(".rotate({rot})"));
            }
        }
        let width_is_full_pct = matches!(
            collect_style_property_layers(el, &["width"]).0,
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if width_is_full_pct {
            mod_chain.push_str(".fillMaxWidth()");
        } else if let Some(w) = self.kotlin_animated_style_expr(
            file,
            comp,
            el,
            &["width"],
            PrimitiveType::Length,
            "0.dp",
            motion_plan,
            "width",
            ov_patch.as_deref().map(|o| format!("{o}.width")),
        ) {
            mod_chain.push_str(&format!(".width({w})"));
            if ov_patch.is_some() {
                skip_args.push("skipWidth = true");
            }
        }
        let height_is_full_pct = matches!(
            collect_style_property_layers(el, &["height"]).0,
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if height_is_full_pct {
            mod_chain.push_str(".fillMaxHeight()");
        } else if let Some(h) = self.kotlin_animated_style_expr(
            file,
            comp,
            el,
            &["height"],
            PrimitiveType::Length,
            "0.dp",
            motion_plan,
            "height",
            ov_patch.as_deref().map(|o| format!("{o}.height")),
        ) {
            mod_chain.push_str(&format!(".height({h})"));
            if ov_patch.is_some() {
                skip_args.push("skipHeight = true");
            }
        }
        let resolved_radius = self.kotlin_animated_style_expr(
            file,
            comp,
            el,
            &["borderRadius", "border-radius"],
            PrimitiveType::Length,
            "0.dp",
            motion_plan,
            "cornerRadius",
            ov_patch.as_deref().map(|o| format!("{o}.cornerRadius")),
        );
        let resolved_bg = self.kotlin_animated_style_expr(
            file,
            comp,
            el,
            &["background", "backgroundColor"],
            PrimitiveType::Color,
            "Color.Transparent",
            motion_plan,
            "background",
            ov_patch.as_deref().map(|o| format!("{o}.background")),
        );
        let resolved_fg = if routing.needs_fg_or_tint {
            self.kotlin_layered_style_expr(
                file,
                comp,
                el,
                &["color"],
                PrimitiveType::Color,
                "Color.Unspecified",
            )
        } else {
            None
        };
        let resolved_tint = if routing.needs_fg_or_tint {
            el.args
                .iter()
                .find(|(k, _)| k == "tint")
                .map(|(_, v)| {
                    self.kotlin_prop_or_expr(
                        file,
                        comp,
                        v,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Color,
                        }),
                    )
                })
        } else {
            None
        };
        let resolved_border_color = if routing.needs_border {
            self.kotlin_layered_style_expr(
                file,
                comp,
                el,
                &["borderColor", "border-color"],
                PrimitiveType::Color,
                "Color.Transparent",
            )
        } else {
            None
        };
        let resolved_border_width = if routing.needs_border {
            self.kotlin_layered_style_expr(
                file,
                comp,
                el,
                &["borderWidth", "border-width"],
                PrimitiveType::Length,
                "1.dp",
            )
        } else {
            None
        };
        let resolved_gap = base.get("gap").map(|g| {
            self.kotlin_expr(
                file,
                g,
                Some(&TypeExpr::Primitive {
                    primitive: PrimitiveType::Length,
                }),
            )
        });
        let resolved_padding = self.kotlin_layered_style_expr(
            file,
            comp,
            el,
            &["padding"],
            PrimitiveType::Insets,
            "PaddingValues(0.dp)",
        );

        // In Jetpack Compose, modifier order is outer-to-inner: clip -> background -> border -> padding -> alpha.
        if !routing.routes_native_shape {
            if let Some(ref r) = resolved_radius {
                mod_chain.push_str(&format!(".clip(RoundedCornerShape({r}))"));
                if ov_patch.is_some() {
                    skip_args.push("skipCornerRadius = true");
                }
            }
        } else if resolved_radius.is_some() && ov_patch.is_some() {
            skip_args.push("skipCornerRadius = true");
        }
        if !routing.routes_native_bg {
            if let Some(ref bg) = resolved_bg {
                mod_chain.push_str(&format!(".background({bg})"));
                if ov_patch.is_some() {
                    skip_args.push("skipBackground = true");
                }
            }
        } else if resolved_bg.is_some() && ov_patch.is_some() {
            skip_args.push("skipBackground = true");
        }
        let has_border = el
            .styles
            .iter()
            .any(|sb| sb.variant_combos.iter().flatten().any(|v| v == "hasBorder"));
        if has_border && comp.all_props().iter().any(|(_, p)| p.name == "border") {
            mod_chain
                .push_str(".let { m -> border?.let { b -> m.border(b.width, b.color) } ?: m }");
        }
        if let Some(ref p) = resolved_padding {
            if routing.routes_inner_padding {
                if ov_patch.is_some() {
                    skip_args.push("skipPadding = true");
                }
            } else if let Some(ref ovp) = ov_patch {
                mod_chain.push_str(&format!(".padding({ovp}.resolvedPadding({p}))"));
                skip_args.push("skipPadding = true");
            } else {
                mod_chain.push_str(&format!(".padding({p})"));
            }
        }
        if let Some(blend_op) = el_motion.and_then(|bm| bm.opacity.as_deref()) {
            mod_chain.push_str(&format!(".alpha({blend_op})"));
        } else if let Some(op) = self.kotlin_animated_style_expr(
            file,
            comp,
            el,
            &["opacity"],
            PrimitiveType::Number,
            "1f",
            motion_plan,
            "opacity",
            ov_patch.as_deref().map(|o| format!("{o}.opacity")),
        ) {
            mod_chain.push_str(&format!(".alpha({op})"));
            if ov_patch.is_some() {
                skip_args.push("skipOpacity = true");
            }
        }
        if let Some(field) = this_override_field {
            if skip_args.is_empty() {
                mod_chain.push_str(&format!(
                    ".paperclipOverride(overrides.{field}, _pcActiveVariants)"
                ));
            } else {
                mod_chain.push_str(&format!(
                    ".paperclipOverride(overrides.{field}, _pcActiveVariants, {})",
                    skip_args.join(", ")
                ));
            }
        }
        if let Some(prov) = self.provenance_modifier(file, &el.id, false) {
            mod_chain.push_str(&prov);
        }

        ComposeElementStyles {
            mod_chain,
            ov_patch,
            resolved_radius,
            resolved_bg,
            resolved_fg,
            resolved_tint,
            resolved_border_color,
            resolved_border_width,
            resolved_gap,
            resolved_padding,
        }
    }

    pub(in crate::compose) fn find_union_arms_for_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
    ) -> Option<(String, Vec<(String, String)>)> {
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
                                                let arms = du
                                                    .branches
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(idx, (tag, _, _))| {
                                                        let ty_name = match variants.get(idx) {
                                                            Some(TypeExpr::Named { path }) => {
                                                                pascal_case(
                                                                    path.segments.last().map(String::as_str).unwrap_or(tag),
                                                                )
                                                            }
                                                            _ => pascal_case(tag),
                                                        };
                                                        (tag.clone(), ty_name)
                                                    })
                                                    .collect();
                                                return Some((prop_name.clone(), arms));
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

    pub(in crate::compose) fn kotlin_layered_style_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        aliases: &[&str],
        prim: PrimitiveType,
        fallback_if_no_base: &str,
    ) -> Option<String> {
        let (base, overrides) = collect_style_property_layers(el, aliases);
        let valid_overrides: Vec<(String, String)> = overrides
            .into_iter()
            .filter(|ov| !expr_references_optional_prop(comp, ov.value))
            .filter_map(|ov| {
                let cond = kotlin_variant_combos_cond(comp, ov.variant_combos)?;
                let val = self.kotlin_style_val(file, comp, ov.value, prim);
                Some((cond, val))
            })
            .collect();

        if base.is_none() && valid_overrides.is_empty() {
            return None;
        }
        let mut acc = base
            .map(|e| self.kotlin_style_val(file, comp, e, prim))
            .unwrap_or_else(|| fallback_if_no_base.to_string());
        for (cond, val) in valid_overrides {
            acc = format!("(if ({cond}) {val} else {acc})");
        }
        Some(acc)
    }

    pub(in crate::compose) fn kotlin_style_val(
        &self,
        file: &str,
        comp: &ComponentDecl,
        expr: &Expr,
        prim: PrimitiveType,
    ) -> String {
        match expr {
            Expr::Keyword(k) if comp.all_props().iter().any(|(_, p)| p.name == *k) => k.clone(),
            Expr::Reference(r) if comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) => {
                r.segments.join(".")
            }
            other => self.kotlin_expr(file, other, Some(&TypeExpr::Primitive { primitive: prim })),
        }
    }
}

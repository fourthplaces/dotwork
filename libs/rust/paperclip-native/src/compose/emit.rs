use super::*;

#[derive(Default)]
pub(super) struct ComposeOverrideSurface {
    pub(super) element_parts: BTreeMap<String, String>,
    pub(super) ordered_elements: Vec<String>,
    pub(super) component_parts: BTreeMap<String, (String, String)>,
    pub(super) ordered_components: Vec<(String, String)>,
    pub(super) bool_variants: BTreeMap<String, String>,
    pub(super) exclusive_variants: BTreeMap<String, (String, String)>,
}

impl ComposeOverrideSurface {
    pub(super) fn is_empty(&self) -> bool {
        self.ordered_elements.is_empty()
            && self.ordered_components.is_empty()
            && self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
    }
}

#[derive(Default, Debug, Clone)]
pub(super) struct ComposeStopPose {
    pub(super) opacity: Option<f64>,
    pub(super) scale: Option<f64>,
    pub(super) rotation: Option<f64>,
    pub(super) offset_x: Option<f64>,
    pub(super) offset_y: Option<f64>,
}

#[derive(Default, Debug, Clone)]
pub(super) struct ComposeElementMotionBindings {
    pub(super) opacity: Option<String>,
    pub(super) scale: Option<String>,
    pub(super) rotation: Option<String>,
    pub(super) offset_x: Option<String>,
    pub(super) offset_y: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct ComposeEnterVisibility {
    pub(super) visible_expr: String,
    pub(super) needs_mounted_enter_state: bool,
    pub(super) needs_density: bool,
    pub(super) enter_expr: String,
    pub(super) exit_expr: String,
}

#[derive(Debug, Clone)]
pub(super) struct ComposeTimeBlend {
    pub(super) var_name: String,
    pub(super) duration_ms: i64,
    pub(super) repeat_mode: &'static str,
}

#[derive(Default, Debug, Clone)]
pub(super) struct ComposeMotionPlan {
    /// Per-variant or exclusive-group Compose animationSpec expression (e.g. `spring(...)` / `tween(...)`).
    pub(super) state_specs: BTreeMap<String, String>,
    /// Wildcard `* -> *` fallback animationSpec when present.
    pub(super) default_spec: Option<String>,
    /// Lifecycle `transition enter -> <state>` + `style variant enter` → `AnimatedVisibility(...)`.
    pub(super) enter_visibility: Option<ComposeEnterVisibility>,
    /// Time-driven `blend time` infinite transitions.
    pub(super) time_blends: Vec<ComposeTimeBlend>,
    /// Per-element dynamic modifier bindings driven by `blend time` or `blend <prop>`.
    pub(super) element_bindings: BTreeMap<String, ComposeElementMotionBindings>,
    /// Emit Android `Settings.Global.ANIMATOR_DURATION_SCALE == 0f` reduced-motion guard.
    pub(super) needs_reduce_motion: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ComposeInteractionParam {
    pub(super) ident: String,
    pub(super) kotlin_type: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ComposeInteractionSurface {
    /// Ordered callback parameters emitted on the `@Composable` function.
    pub(super) params: Vec<ComposeInteractionParam>,
    /// Element `id` -> primary callback ident (`onClick` / `onValueChange` / `onCheckedChange`).
    pub(super) element_primary: BTreeMap<String, String>,
    /// Element `id` -> secondary submit callback ident (for `TextField`).
    pub(super) element_submit: BTreeMap<String, String>,
    /// Named child component call `el.id` -> ordered `(child_param_ident, parent_param_ident)` pairs to forward.
    pub(super) forwarded_calls: BTreeMap<String, Vec<(String, String)>>,
}

#[derive(Debug, Clone)]
pub(super) struct ComposeEnvThemeInfo {
    pub(super) local_name: String,
    pub(super) fields: BTreeMap<String, String>,
}

pub(super) struct ComposeCtx<'a> {
    pub(super) graph: &'a PcGraph,
    pub(super) options: &'a ComposeOptions,
    pub(super) token_refs: BTreeMap<(String, String), String>,
    pub(super) env_themes: BTreeMap<String, ComposeEnvThemeInfo>,
    pub(super) in_composable_body: std::cell::Cell<bool>,
    pub(super) emitted_types: Vec<String>,
    pub(super) emitted_components: Vec<String>,
    /// Map `(file, arm_record_name)` -> union membership metadata.
    pub(super) union_arm_membership: BTreeMap<(String, String), LoweredUnionArm>,
    /// Exact optional Compose imports recorded during emission (never substring-sniffed).
    pub(super) extra_imports: RefCell<BTreeSet<String>>,
    pub(super) uses_overrides: std::cell::Cell<bool>,
    pub(super) uses_provenance: std::cell::Cell<bool>,
    pub(super) strict_errors: RefCell<Vec<String>>,
    pub(super) current_interactions: RefCell<ComposeInteractionSurface>,
}

impl<'a> ComposeCtx<'a> {
    pub(super) fn new(graph: &'a PcGraph, options: &'a ComposeOptions) -> Self {
        Self {
            graph,
            options,
            token_refs: BTreeMap::new(),
            env_themes: BTreeMap::new(),
            in_composable_body: std::cell::Cell::new(false),
            emitted_types: Vec::new(),
            emitted_components: Vec::new(),
            union_arm_membership: BTreeMap::new(),
            extra_imports: RefCell::new(BTreeSet::new()),
            uses_overrides: std::cell::Cell::new(false),
            uses_provenance: std::cell::Cell::new(false),
            strict_errors: RefCell::new(Vec::new()),
            current_interactions: RefCell::new(ComposeInteractionSurface::default()),
        }
    }

    pub(super) fn effective_target_chain(&self) -> Vec<&str> {
        let mut chain: Vec<&str> = self
            .options
            .target_chain
            .iter()
            .map(String::as_str)
            .collect();
        for def in ["compose", "android"] {
            if !chain.iter().any(|t| t.eq_ignore_ascii_case(def)) {
                chain.push(def);
            }
        }
        chain
    }

    pub(super) fn provenance_modifier(&self, file: &str, id: &str, is_instance: bool) -> Option<String> {
        let prov_file = self.options.dev_provenance_file.as_deref()?;
        if id.is_empty() {
            return None;
        }
        let effective_file = if file == self.graph.entry {
            prov_file.trim().trim_start_matches('/')
        } else {
            file.trim_start_matches('/')
        };
        if effective_file.is_empty() {
            return None;
        }
        self.uses_provenance.set(true);
        if self.options.emit_runtime_shim {
            self.require_import("androidx.compose.runtime.staticCompositionLocalOf");
            self.require_import("androidx.compose.ui.composed");
            self.require_import("androidx.compose.ui.layout.boundsInRoot");
            self.require_import("androidx.compose.ui.layout.onGloballyPositioned");
        }
        let key = format!("{effective_file}#{id}");
        let fn_name = if is_instance { "pcInst" } else { "pcNode" };
        Some(format!(".{fn_name}(\"{}\")", escape_kotlin_str(&key)))
    }

    pub(super) fn require_import(&self, imp: impl Into<String>) {
        self.extra_imports.borrow_mut().insert(imp.into());
    }

    pub(super) fn collect_compose_nested_style_variants(
        &self,
        file: &str,
        st: &StyleBlock,
        dummy_comp: &ComponentDecl,
    ) -> BTreeMap<String, String> {
        let by_combo = crate::collect_nested_style_variant_decls(self.graph, file, st, false);
        let mut out = BTreeMap::new();
        for (combo_key, decls) in by_combo {
            if let Some(patch_expr) = self.kotlin_style_patch_expr(file, dummy_comp, &decls) {
                out.insert(combo_key, patch_expr);
            }
        }
        out
    }

    pub(super) fn extract_compose_script(
        &self,
        file: &str,
        comp: &ComponentDecl,
    ) -> Option<crate::NativeScriptSpec> {
        crate::extract_native_script(
            self.graph,
            file,
            comp,
            "compose",
            &["compose", "kotlin", "android"],
            pascal_case,
        )
    }

    /// Routing policy telling `resolve_element_styles` which style properties are passed as
    /// native Material 3 composable parameters instead of outer `Modifier` chains.
    pub(super) fn style_routing_for_tag(tag: &str) -> ComposeStyleRouting {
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
    pub(super) fn resolve_element_styles(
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_lazy_children(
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

    pub(super) fn compile(&mut self) -> Result<ComposeOutput, String> {
        // 1. Identify discriminated union arms & shared properties via shared target-agnostic IR.
        self.union_arm_membership = index_discriminated_union_arms(self.graph);

        let current_kt_pkg = self.options.package.trim();
        let external_kotlin_pkg = |file: &str| -> Option<&str> {
            if file == self.graph.entry {
                return None;
            }
            let kp = self
                .graph
                .file_packages
                .get(file)
                .and_then(|p| p.kotlin_package.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())?;
            if kp == current_kt_pkg {
                return None;
            }
            Some(kp)
        };
        let mut external_packages: BTreeSet<String> = BTreeSet::new();
        for file in self.graph.documents.keys() {
            if let Some(kp) = external_kotlin_pkg(file) {
                external_packages.insert(kp.to_string());
            }
        }

        let mut body = String::new();

        // 2. Design tokens (+ reactive CompositionLocal ThemeValues when `token variant` blocks exist)
        let select_chain: Vec<String> = self
            .effective_target_chain()
            .into_iter()
            .map(str::to_string)
            .collect();
        let select_refs: Vec<&str> = select_chain.iter().map(String::as_str).collect();
        for (file, doc) in &self.graph.documents {
            let toks = doc_tokens(doc);
            if toks.is_empty() {
                continue;
            }
            let obj_name = kotlin_tokens_obj_name(file);
            let is_external = external_kotlin_pkg(file).is_some();
            if !is_external {
                body.push_str(&format!("object {obj_name} {{\n"));
            }
            let mut seen = BTreeSet::new();
            let mut field_map: BTreeMap<String, String> = BTreeMap::new();
            let mut fields: Vec<(String, String, &'static str, String)> = Vec::new();
            for (ns, tok) in toks {
                let key = match ns {
                    Some(n) => format!("{n}.{}", tok.name),
                    None => tok.name.clone(),
                };
                let ident = kt_camel_ident(&key.replace('.', "_"));
                if !seen.insert(ident.clone()) {
                    continue;
                }
                if !is_external {
                    let resolved = paperclip::resolve_select_expr(
                        &self.graph.resolve_expr(file, &tok.value),
                        &select_refs,
                    );
                    let (ty, lit) = kotlin_token_type_and_literal(&resolved, tok.type_expr.as_ref());
                    body.push_str(&format!("    val {ident}: {ty} = {lit}\n"));
                    field_map.insert(key.clone(), ident.clone());
                    if ns.is_none() {
                        field_map.insert(tok.name.clone(), ident.clone());
                    }
                    fields.push((key.clone(), ident.clone(), ty, lit));
                }
                self.token_refs
                    .insert((file.clone(), key), format!("{obj_name}.{ident}"));
            }
            if !is_external {
                body.push_str("}\n\n");
                let file_tvs = collect_compose_token_variants(doc);
                if !file_tvs.is_empty() {
                    let stem = obj_name.trim_end_matches("Tokens");
                    let theme_name = if stem == "Theme" {
                        "ThemeValues".to_string()
                    } else {
                        format!("{stem}Theme")
                    };
                    let local_name = format!("Local{theme_name}");
                    self.require_import("androidx.compose.runtime.staticCompositionLocalOf");
                    self.emit_compose_env_theme(
                        file,
                        &theme_name,
                        &local_name,
                        &fields,
                        &field_map,
                        &file_tvs,
                        &select_refs,
                        &mut body,
                    );
                    self.env_themes.insert(
                        file.clone(),
                        ComposeEnvThemeInfo {
                            local_name,
                            fields: field_map,
                        },
                    );
                }
            }
        }

        // 2b. Exported `public style` blocks as composable `PaperclipStylePatch` handles
        let ordered_files = self.ordered_files();
        let dummy_comp = ComponentDecl {
            id: String::new(),
            is_public: false,
            name: String::new(),
            implements: None,
            scripts: Vec::new(),
            props: Vec::new(),
            signals: Vec::new(),
            namespaces: Vec::new(),
            variants: Vec::new(),
            transitions: Vec::new(),
            blends: Vec::new(),
            render: None,
            doc: None,
            span: Span::default(),
        };
        for file in &ordered_files {
            if external_kotlin_pkg(file).is_some() {
                continue;
            }
            let Some(doc) = self.graph.documents.get(file) else {
                continue;
            };
            let mut style_entries = Vec::new();
            for st in &doc.styles {
                if !st.is_public {
                    continue;
                }
                let Some(ref sname) = st.name else {
                    continue;
                };
                let flat = self.graph.flatten_style_block(file, st);
                let nested_variants = self.collect_compose_nested_style_variants(file, st, &dummy_comp);
                let base_patch = self.kotlin_style_patch_expr(file, &dummy_comp, &flat);
                if base_patch.is_some() || !nested_variants.is_empty() {
                    let mut patch_expr = base_patch
                        .unwrap_or_else(|| "PaperclipStylePatch()".to_string());
                    if !nested_variants.is_empty() {
                        let map_entries: Vec<String> = nested_variants
                            .into_iter()
                            .map(|(k, v)| format!("\"{}\" to {v}", escape_kotlin_str(&k)))
                            .collect();
                        let v_arg = format!("variantStyles = mapOf({})", map_entries.join(", "));
                        if patch_expr == "PaperclipStylePatch()" {
                            patch_expr = format!("PaperclipStylePatch({v_arg})");
                        } else if let Some(inner) = patch_expr
                            .strip_prefix("PaperclipStylePatch(")
                            .and_then(|s| s.strip_suffix(')'))
                        {
                            patch_expr = format!("PaperclipStylePatch({inner}, {v_arg})");
                        }
                    }
                    let ident = kt_camel_ident(sname);
                    style_entries.push(format!("    val {ident}: PaperclipStylePatch = {patch_expr}"));
                }
            }
            if !style_entries.is_empty() {
                self.uses_overrides.set(true);
                let obj_name = format!(
                    "{}Styles",
                    kotlin_tokens_obj_name(file).trim_end_matches("Tokens")
                );
                body.push_str(&format!("object {obj_name} {{\n"));
                for entry in style_entries {
                    body.push_str(&entry);
                    body.push('\n');
                }
                body.push_str("}\n\n");
            }
        }

        // 3. Emit `sealed interface` discriminated unions first, then `data class` records & enums.
        let ordered_files = self.ordered_files();
        let mut seen_types = BTreeSet::new();
        for pass in 0..2 {
            for file in &ordered_files {
                if external_kotlin_pkg(file).is_some() {
                    continue;
                }
                let Some(doc) = self.graph.documents.get(file) else {
                    continue;
                };
                for (_, td) in doc_types(doc) {
                    let is_du = matches!(&td.ty, TypeExpr::Union { variants } if extract_discriminated_union(self.graph, file, variants).is_some());
                    if (pass == 0 && !is_du) || (pass == 1 && is_du) {
                        continue;
                    }
                    if !seen_types.insert(td.name.clone()) {
                        continue;
                    }
                    self.emit_type_decl(file, td, &mut body);
                    self.emitted_types.push(td.name.clone());
                }
            }
        }

        // 4. Components
        let mut seen_comps = BTreeSet::new();
        for file in &ordered_files {
            if external_kotlin_pkg(file).is_some() {
                continue;
            }
            let Some(doc) = self.graph.documents.get(file) else {
                continue;
            };
            // Skip GPU/platform-adapter engine targets (`dotwork/skin`, `dotwork/brushwork`, `custom/*`):
            // those are mounted via `platform_bindings` or `DotworkView` rather than lowered to `@Composable` functions.
            if !matches!(doc.effective_target(), "any" | "compose" | "html" | "swiftui") {
                continue;
            }
            for comp in &doc.components {
                if comp.render.is_none() || !seen_comps.insert(comp.name.clone()) {
                    continue;
                }
                self.emit_component(file, comp, &mut body);
                self.emitted_components.push(comp.name.clone());
            }
        }

        let strict_errs = self.strict_errors.borrow();
        if !strict_errs.is_empty() {
            return Err(strict_errs.join("\n"));
        }

        let mut out = String::new();
        out.push_str("// Generated by paperclip-native (Jetpack Compose / Kotlin)\n");
        let pkg = self.options.package.trim();
        if !pkg.is_empty() {
            if !is_valid_kotlin_package(pkg) {
                return Err(format!(
                    "Invalid Kotlin package identifier \"{pkg}\": expected dot-separated identifiers."
                ));
            }
            out.push_str(&format!("package {pkg}\n\n"));
        }
        for ext_pkg in &external_packages {
            if !is_valid_kotlin_package(ext_pkg) {
                return Err(format!(
                    "Invalid external Kotlin package identifier \"{ext_pkg}\"."
                ));
            }
            out.push_str(&format!("import {ext_pkg}.*\n"));
        }
        out.push_str("import androidx.compose.foundation.background\n");
        out.push_str("import androidx.compose.foundation.border\n");
        out.push_str("import androidx.compose.foundation.layout.*\n");
        out.push_str("import androidx.compose.foundation.shape.RoundedCornerShape\n");
        out.push_str("import androidx.compose.material3.Text\n");
        out.push_str("import androidx.compose.runtime.Composable\n");
        out.push_str("import androidx.compose.ui.Modifier\n");
        out.push_str("import androidx.compose.ui.draw.alpha\n");
        out.push_str("import androidx.compose.ui.draw.clip\n");
        out.push_str("import androidx.compose.ui.geometry.Offset\n");
        out.push_str("import androidx.compose.ui.graphics.Color\n");
        for imp in self.extra_imports.borrow().iter() {
            out.push_str(&format!("import {imp}\n"));
        }
        out.push_str("import androidx.compose.ui.unit.Dp\n");
        out.push_str("import androidx.compose.ui.unit.dp\n\n");
        if self.uses_overrides.get() && self.options.emit_runtime_shim {
            out.push_str(COMPOSE_OVERRIDES_SHIM);
            out.push('\n');
        }
        if self.uses_provenance.get() && self.options.emit_runtime_shim {
            out.push_str(COMPOSE_PROVENANCE_SHIM);
            out.push('\n');
        }
        out.push_str(&body);

        Ok(ComposeOutput {
            kotlin: out,
            emitted_types: self.emitted_types.clone(),
            emitted_components: self.emitted_components.clone(),
        })
    }

    pub(super) fn emit_compose_env_theme(
        &self,
        file: &str,
        theme_name: &str,
        local_name: &str,
        fields: &[(String, String, &'static str, String)],
        field_map: &BTreeMap<String, String>,
        token_variants: &[(Option<String>, &TokenVariantBlock)],
        select_refs: &[&str],
        out: &mut String,
    ) {
        out.push_str(&format!("data class {theme_name}(\n"));
        for (_, ident, ty, lit) in fields {
            out.push_str(&format!("    val {ident}: {ty} = {lit},\n"));
        }
        out.push_str("    val darkTheme: Boolean = false,\n");
        out.push_str("    val activeVariants: Set<String> = emptySet(),\n");
        out.push_str(") {\n");
        out.push_str(&format!(
            "    fun withModes(modes: List<String>): {theme_name} {{\n        val merged = activeVariants.toMutableSet()\n        var dark = darkTheme\n        for (m in modes) {{\n            when (m) {{\n                \"dark\" -> {{ dark = true; merged.remove(\"light\") }}\n                \"light\" -> {{ dark = false; merged.remove(\"dark\") }}\n                else -> merged.add(m)\n            }}\n        }}\n        return resolve(darkTheme = dark, variants = merged)\n    }}\n\n"
        ));
        out.push_str("    companion object {\n");
        out.push_str(&format!(
            "        fun resolve(darkTheme: Boolean = false, variants: Set<String> = emptySet()): {theme_name} {{\n            var t = {theme_name}(darkTheme = darkTheme, activeVariants = variants)\n"
        ));
        let resolve_target_ident = |ns: Option<&str>, target: &RefPath| -> Option<String> {
            let joined = target.segments.join(".");
            if let Some(id) = field_map.get(&joined) {
                return Some(id.clone());
            }
            if let Some(p) = ns {
                let prefixed = format!("{p}.{joined}");
                if let Some(id) = field_map.get(&prefixed) {
                    return Some(id.clone());
                }
            }
            target.segments.last().and_then(|s| field_map.get(s)).cloned()
        };
        let field_types: BTreeMap<&str, &str> = fields
            .iter()
            .map(|(_, ident, ty, _)| (ident.as_str(), *ty))
            .collect();
        for (ns, tv) in token_variants {
            let or_parts: Vec<String> = tv
                .variant_combos
                .iter()
                .filter_map(|and_group| {
                    let and_parts: Vec<String> = and_group
                        .iter()
                        .filter_map(|rp| {
                            let name = rp.segments.last()?.as_str();
                            if name == "dark" {
                                Some("(darkTheme || \"dark\" in variants)".to_string())
                            } else if name == "light" {
                                Some("(!darkTheme || \"light\" in variants)".to_string())
                            } else {
                                Some(format!("(\"{}\" in variants)", escape_kotlin_str(name)))
                            }
                        })
                        .collect();
                    if and_parts.is_empty() {
                        None
                    } else {
                        Some(format!("({})", and_parts.join(" && ")))
                    }
                })
                .collect();
            if or_parts.is_empty() {
                continue;
            }
            let cond = or_parts.join(" || ");
            let mut copy_args = Vec::new();
            for ov in &tv.overrides {
                if let Some(ident) = resolve_target_ident(ns.as_deref(), &ov.target) {
                    let rhs = match &ov.value {
                        Expr::Reference(p) | Expr::Var(p) => resolve_target_ident(ns.as_deref(), p)
                            .map(|other| format!("t.{other}")),
                        Expr::Keyword(k) => {
                            let single = RefPath::single(k.as_str());
                            resolve_target_ident(ns.as_deref(), &single)
                                .map(|other| format!("t.{other}"))
                        }
                        _ => None,
                    }
                    .unwrap_or_else(|| {
                        let resolved = paperclip::resolve_select_expr(
                            &self.graph.resolve_expr(file, &ov.value),
                            select_refs,
                        );
                        let prim_ty = match field_types.get(ident.as_str()).copied() {
                            Some("Color") => Some(TypeExpr::Primitive {
                                primitive: PrimitiveType::Color,
                            }),
                            Some("Dp") => Some(TypeExpr::Primitive {
                                primitive: PrimitiveType::Length,
                            }),
                            _ => None,
                        };
                        let (_, lit) = kotlin_token_type_and_literal(&resolved, prim_ty.as_ref());
                        lit
                    });
                    copy_args.push(format!("{ident} = {rhs}"));
                }
            }
            if !copy_args.is_empty() {
                out.push_str(&format!(
                    "            if ({cond}) {{ t = t.copy({}) }}\n",
                    copy_args.join(", ")
                ));
            }
        }
        out.push_str("            return t\n        }\n    }\n}\n\n");
        out.push_str(&format!(
            "val {local_name} = staticCompositionLocalOf {{ {theme_name}() }}\n\n"
        ));
    }

    pub(super) fn ordered_files(&self) -> Vec<String> {
        let mut files: Vec<String> = self
            .graph
            .documents
            .keys()
            .filter(|f| *f != &self.graph.entry)
            .cloned()
            .collect();
        files.push(self.graph.entry.clone());
        files
    }

    pub(super) fn emit_type_decl(&self, file: &str, td: &TypeDecl, out: &mut String) {
        if crate::type_expr_contains_slot(&td.ty) {
            return;
        }
        let name = pascal_case(&td.name);
        match &td.ty {
            TypeExpr::Union { variants } => {
                if let Some(du) = extract_discriminated_union(self.graph, file, variants) {
                    let shared = find_shared_fields(&du);
                    out.push_str(&format!("sealed interface {name} {{\n"));
                    out.push_str(&format!("    val {}: String\n", du.discriminator));
                    if let Some((_, _, first_fields)) = du.branches.first() {
                        for f in first_fields {
                            if shared.contains(&f.name) {
                                let fty = self.kotlin_type(&f.ty);
                                let full_ty = if f.optional && !fty.ends_with('?') {
                                    format!("{fty}?")
                                } else {
                                    fty
                                };
                                out.push_str(&format!("    val {}: {full_ty}\n", f.name));
                            }
                        }
                    }
                    out.push_str("}\n\n");
                } else if is_literal_union(variants) {
                    let entries: Vec<String> = variants
                        .iter()
                        .filter_map(|v| match v {
                            TypeExpr::Literal {
                                value: TypeLiteral::Str(s),
                            } => Some(s.to_ascii_uppercase().replace('-', "_")),
                            _ => None,
                        })
                        .collect();
                    out.push_str(&format!(
                        "enum class {name} {{ {} }}\n\n",
                        entries.join(", ")
                    ));
                } else {
                    out.push_str(&format!(
                        "typealias {name} = {}\n\n",
                        self.kotlin_type(&td.ty)
                    ));
                }
            }
            TypeExpr::Record { fields } => {
                let membership = self
                    .union_arm_membership
                    .get(&(file.to_string(), td.name.clone()));

                // Nested enums for inline string-literal unions
                let mut inline_enums: BTreeMap<String, String> = BTreeMap::new();
                for f in fields {
                    if let Some(m) = membership {
                        if f.name == m.discriminator {
                            continue;
                        }
                    }
                    if let Some(opts) = kt_literal_union_strings(&f.ty) {
                        let enum_name = format!("{name}{}", pascal_case(&f.name));
                        inline_enums.insert(f.name.clone(), enum_name.clone());
                        let items: Vec<String> = opts
                            .iter()
                            .map(|o| o.to_ascii_uppercase().replace('-', "_"))
                            .collect();
                        out.push_str(&format!(
                            "enum class {enum_name} {{ {} }}\n\n",
                            items.join(", ")
                        ));
                    }
                }

                let mut params = Vec::new();
                for f in fields {
                    if let Some(m) = membership {
                        if f.name == m.discriminator {
                            continue;
                        }
                    }
                    let is_override = membership
                        .map(|m| m.shared_fields.contains(&f.name))
                        .unwrap_or(false);
                    let ov = if is_override { "override " } else { "" };
                    let base_ty = inline_enums
                        .get(&f.name)
                        .cloned()
                        .unwrap_or_else(|| self.kotlin_type(&f.ty));
                    let full_ty = if f.optional && !base_ty.ends_with('?') {
                        format!("{base_ty}? = null")
                    } else {
                        base_ty
                    };
                    params.push(format!("    {ov}val {}: {full_ty}", f.name));
                }

                if let Some(m) = membership {
                    out.push_str(&format!(
                        "data class {name}(\n{}\n) : {} {{\n    override val {}: String = \"{}\"\n}}\n\n",
                        params.join(",\n"),
                        pascal_case(&m.union_name),
                        m.discriminator,
                        escape_kotlin_str(&m.tag),
                    ));
                } else {
                    out.push_str(&format!(
                        "data class {name}(\n{}\n)\n\n",
                        params.join(",\n")
                    ));
                }
            }
            _ => {
                out.push_str(&format!(
                    "typealias {name} = {}\n\n",
                    self.kotlin_type(&td.ty)
                ));
            }
        }
    }

    pub(super) fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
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
    pub(super) fn emit_element(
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

        let ComposeElementStyles {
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
        } = self.resolve_element_styles(
            file,
            comp,
            el,
            &base,
            is_root,
            this_override_field,
            motion_plan,
            Self::style_routing_for_tag(el.tag.as_str()),
        );

        // Native Material 3 interactive controls wired directly to named-layer callbacks & native M3 styling
        match el.tag.as_str() {
            "Button" => {
                self.require_import("androidx.compose.material3.Button");
                let sig_presses: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                    .map(|s| format!("on{}?.invoke()", pascal_case(&s.target)))
                    .collect();
                let mut sig_disabled = Vec::new();
                for s in &el.signals {
                    let name = format!("{}Disabled", s.target);
                    if !sig_disabled.contains(&name) {
                        sig_disabled.push(name);
                    }
                }
                let on_click = if !sig_presses.is_empty() {
                    format!("{{ {} }}", sig_presses.join("; "))
                } else {
                    self.current_interactions
                        .borrow()
                        .element_primary
                        .get(&el.id)
                        .map(|cb| format!("{{ {cb}?.invoke() }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let mut btn_args = vec![
                    format!("onClick = {on_click}"),
                    format!("modifier = {mod_chain}"),
                ];
                if !sig_disabled.is_empty() {
                    btn_args.push(format!("enabled = !({})", sig_disabled.join(" || ")));
                }
                if let Some(ref r) = resolved_radius {
                    btn_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                let container_color = resolved_bg.as_deref().or(resolved_tint.as_deref());
                if container_color.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.ButtonDefaults");
                    let mut color_args = Vec::new();
                    if let Some(bg) = container_color {
                        color_args.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        color_args.push(format!("contentColor = {fg}"));
                    }
                    btn_args.push(format!(
                        "colors = ButtonDefaults.buttonColors({})",
                        color_args.join(", ")
                    ));
                }
                if let Some(ref p) = resolved_padding {
                    if let Some(ref ovp) = ov_patch {
                        btn_args.push(format!("contentPadding = {ovp}.resolvedPadding({p})"));
                    } else {
                        btn_args.push(format!("contentPadding = {p}"));
                    }
                }
                out.push_str(&format!("{pad}Button({}) {{\n", btn_args.join(", ")));
                if el.children.is_empty() {
                    let lbl = el
                        .args
                        .iter()
                        .find(|(k, _)| k == "label" || k == "title")
                        .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                        .unwrap_or_else(|| "\"Button\"".to_string());
                    out.push_str(&format!("{pad}    Text(text = {lbl})\n"));
                } else {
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
                }
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "TextField" => {
                self.require_import("androidx.compose.material3.OutlinedTextField");
                let value_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let placeholder_opt = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "placeholder" || k == "prompt" || k == "label")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let (on_change_cb, on_submit_cb) = {
                    let inter = self.current_interactions.borrow();
                    (
                        inter.element_primary.get(&el.id).cloned(),
                        inter.element_submit.get(&el.id).cloned(),
                    )
                };
                let sig_inputs: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "input" | "change"))
                    .map(|s| format!("on{}?.invoke(it)", pascal_case(&s.target)))
                    .collect();
                let sig_commits: Vec<(String, bool)> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "commit" | "submit"))
                    .map(|s| {
                        let has_params = comp
                            .signals
                            .iter()
                            .find(|d| d.name == s.target)
                            .is_some_and(|d| !d.params.is_empty());
                        (format!("on{}", pascal_case(&s.target)), has_params)
                    })
                    .collect();
                let mut sig_disabled = Vec::new();
                for s in &el.signals {
                    let name = format!("{}Disabled", s.target);
                    if !sig_disabled.contains(&name) {
                        sig_disabled.push(name);
                    }
                }
                let on_change = if !sig_inputs.is_empty() {
                    format!("{{ {} }}", sig_inputs.join("; "))
                } else {
                    on_change_cb
                        .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let mut tf_args = vec![
                    format!("value = {value_expr}"),
                    format!("onValueChange = {on_change}"),
                    format!("modifier = {mod_chain}"),
                    "singleLine = true".to_string(),
                ];
                if !sig_disabled.is_empty() {
                    tf_args.push(format!("enabled = !({})", sig_disabled.join(" || ")));
                }
                if let Some(ph) = placeholder_opt {
                    tf_args.push(format!("placeholder = {{ Text(text = {ph}) }}"));
                }
                if let Some(ref r) = resolved_radius {
                    tf_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if resolved_bg.is_some() || resolved_fg.is_some() || resolved_tint.is_some() {
                    self.require_import("androidx.compose.material3.OutlinedTextFieldDefaults");
                    let mut c_args = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        c_args.push(format!("focusedContainerColor = {bg}"));
                        c_args.push(format!("unfocusedContainerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        c_args.push(format!("focusedTextColor = {fg}"));
                        c_args.push(format!("unfocusedTextColor = {fg}"));
                    }
                    if let Some(ref tint) = resolved_tint {
                        c_args.push(format!("focusedBorderColor = {tint}"));
                        c_args.push(format!("cursorColor = {tint}"));
                    }
                    tf_args.push(format!(
                        "colors = OutlinedTextFieldDefaults.colors({})",
                        c_args.join(", ")
                    ));
                }
                if let Some((_, submit)) = el.args.iter().find(|(k, _)| k == "submitLabel") {
                    if let Some(s) = submit.as_str_like() {
                        self.require_import("androidx.compose.foundation.text.KeyboardOptions");
                        self.require_import("androidx.compose.ui.text.input.ImeAction");
                        let ime = match s.trim().to_ascii_lowercase().as_str() {
                            "send" => "ImeAction.Send",
                            "search" => "ImeAction.Search",
                            "go" => "ImeAction.Go",
                            "next" => "ImeAction.Next",
                            _ => "ImeAction.Done",
                        };
                        tf_args.push(format!("keyboardOptions = KeyboardOptions(imeAction = {ime})"));
                    }
                }
                if !sig_commits.is_empty() {
                    self.require_import("androidx.compose.foundation.text.KeyboardActions");
                    let calls: Vec<String> = sig_commits
                        .iter()
                        .map(|(cb, has_p)| if *has_p { format!("{cb}?.invoke({value_expr})") } else { format!("{cb}?.invoke()") })
                        .collect();
                    tf_args.push(format!(
                        "keyboardActions = KeyboardActions(onAny = {{ {} }})",
                        calls.join("; ")
                    ));
                } else if let Some(sub_cb) = on_submit_cb {
                    self.require_import("androidx.compose.foundation.text.KeyboardActions");
                    tf_args.push(format!(
                        "keyboardActions = KeyboardActions(onAny = {{ {sub_cb}?.invoke() }})"
                    ));
                }
                out.push_str(&format!("{pad}OutlinedTextField({})\n", tf_args.join(", ")));
                return;
            }
            "Switch" => {
                self.require_import("androidx.compose.material3.Switch");
                let checked_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "checked" || k == "isOn" || k == "value")
                    .map(|(_, v)| {
                        self.kotlin_prop_or_expr(
                            file,
                            comp,
                            v,
                            Some(&TypeExpr::Primitive {
                                primitive: PrimitiveType::Bool,
                            }),
                        )
                    })
                    .unwrap_or_else(|| "false".to_string());
                let on_checked = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sw_args = vec![
                    format!("checked = {checked_expr}"),
                    format!("onCheckedChange = {on_checked}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(accent) = resolved_tint
                    .as_deref()
                    .or(resolved_bg.as_deref())
                    .or(resolved_fg.as_deref())
                {
                    self.require_import("androidx.compose.material3.SwitchDefaults");
                    sw_args.push(format!(
                        "colors = SwitchDefaults.colors(checkedTrackColor = {accent})"
                    ));
                }
                out.push_str(&format!("{pad}Switch({})\n", sw_args.join(", ")));
                return;
            }
            "Slider" => {
                self.require_import("androidx.compose.material3.Slider");
                let val_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0.5f".to_string());
                let min_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "min")
                    .and_then(|(_, v)| v.as_f64())
                    .unwrap_or(0.0);
                let max_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "max")
                    .and_then(|(_, v)| v.as_f64())
                    .unwrap_or(1.0);
                let on_change = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sl_args = vec![
                    format!("value = ({val_expr}).toFloat()"),
                    format!("onValueChange = {on_change}"),
                    format!("valueRange = {}f..{}f", format_num(min_v), format_num(max_v)),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(step) = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .filter(|s| *s > 0.0 && max_v > min_v)
                {
                    let steps = (((max_v - min_v) / step).round() as i64).saturating_sub(1).max(0);
                    sl_args.push(format!("steps = {steps}"));
                }
                if let Some(accent) = resolved_tint
                    .as_deref()
                    .or(resolved_bg.as_deref())
                    .or(resolved_fg.as_deref())
                {
                    self.require_import("androidx.compose.material3.SliderDefaults");
                    sl_args.push(format!(
                        "colors = SliderDefaults.colors(thumbColor = {accent}, activeTrackColor = {accent})"
                    ));
                }
                out.push_str(&format!("{pad}Slider({})\n", sl_args.join(", ")));
                return;
            }
            "Spacer" => {
                out.push_str(&format!("{pad}Spacer(modifier = {mod_chain})\n"));
                return;
            }
            "HorizontalDivider" => {
                self.require_import("androidx.compose.material3.HorizontalDivider");
                let mut dv_args = vec![format!("modifier = {mod_chain}")];
                if let Some((_, th)) = el.args.iter().find(|(k, _)| k == "thickness") {
                    let th_s = self.kotlin_prop_or_expr(
                        file,
                        comp,
                        th,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                    dv_args.push(format!("thickness = {th_s}"));
                }
                if let Some(c) = resolved_fg.as_deref().or(resolved_bg.as_deref()) {
                    dv_args.push(format!("color = {c}"));
                }
                out.push_str(&format!("{pad}HorizontalDivider({})\n", dv_args.join(", ")));
                return;
            }
            "CircularProgressIndicator" => {
                self.require_import("androidx.compose.material3.CircularProgressIndicator");
                let mut cp_args = Vec::new();
                if let Some((_, p)) = el.args.iter().find(|(k, _)| k == "progress" || k == "value") {
                    let p_s = self.kotlin_prop_or_expr(file, comp, p, None);
                    cp_args.push(format!("progress = {{ ({p_s}).toFloat() }}"));
                }
                cp_args.push(format!("modifier = {mod_chain}"));
                if let Some(c) = resolved_tint.as_deref().or(resolved_fg.as_deref()) {
                    cp_args.push(format!("color = {c}"));
                }
                out.push_str(&format!(
                    "{pad}CircularProgressIndicator({})\n",
                    cp_args.join(", ")
                ));
                return;
            }
            "Icon" => {
                self.require_import("androidx.compose.material3.Icon");
                self.require_import("androidx.compose.material.icons.Icons");
                let raw_icon_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "name" | "icon" | "material" | "symbol" | "systemName" | "imageVector"
                        )
                    })
                    .map(|(_, v)| v);
                let chain = self.effective_target_chain();
                let material_name = raw_icon_expr
                    .and_then(|v| resolve_material_icon_name(self.graph, file, v, &chain))
                    .unwrap_or_else(|| "Star".to_string());
                self.require_import(format!("androidx.compose.material.icons.rounded.{material_name}"));
                let content_desc = el
                    .args
                    .iter()
                    .find(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "contentDescription" | "accessibilityLabel" | "aria-label" | "label" | "alt"
                        )
                    })
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "null".to_string());
                let mut icon_args = vec![
                    format!("imageVector = Icons.Rounded.{material_name}"),
                    format!("contentDescription = {content_desc}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(tint) = resolved_tint.as_deref().or(resolved_fg.as_deref()) {
                    icon_args.push(format!("tint = {tint}"));
                }
                out.push_str(&format!("{pad}Icon({})\n", icon_args.join(", ")));
                return;
            }
            "Image" => {
                self.require_import("androidx.compose.foundation.Image");
                self.require_import("androidx.compose.ui.res.painterResource");
                let res_name = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "src" | "painter" | "name" | "resource"))
                    .and_then(|(_, v)| {
                        let resolved = paperclip::resolve_select_expr(
                            &self.graph.resolve_expr(file, v),
                            &self.effective_target_chain(),
                        );
                        resolved.as_str_like().map(str::to_string)
                    })
                    .unwrap_or_else(|| "ic_placeholder".to_string());
                let safe_res: String = res_name
                    .rsplit('/')
                    .next()
                    .unwrap_or(&res_name)
                    .split('.')
                    .next()
                    .unwrap_or("ic_placeholder")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                    .collect();
                let drawable = if safe_res.is_empty() {
                    "ic_placeholder".to_string()
                } else {
                    safe_res
                };
                let content_desc = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "contentDescription" | "alt" | "label"))
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "null".to_string());
                let mut im_args = vec![
                    format!("painter = painterResource(id = R.drawable.{drawable})"),
                    format!("contentDescription = {content_desc}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some((_, scale)) = el.args.iter().find(|(k, _)| k == "contentScale") {
                    if let Some(s) = scale.as_str_like() {
                        self.require_import("androidx.compose.ui.layout.ContentScale");
                        let cs = match s.trim().to_ascii_lowercase().as_str() {
                            "fit" | "contain" => "ContentScale.Fit",
                            "fillbounds" | "stretch" => "ContentScale.FillBounds",
                            _ => "ContentScale.Crop",
                        };
                        im_args.push(format!("contentScale = {cs}"));
                    }
                }
                out.push_str(&format!("{pad}Image({})\n", im_args.join(", ")));
                return;
            }
            "DotworkView" => {
                let bundle = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "bundle" || k == "bundleName" || k == "name")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"default\"".to_string());
                let mut args_out = vec![format!("bundleName = {bundle}")];
                let mut role_pairs = Vec::new();
                let color_to_hex_kt = |kt_color_expr: String| -> String {
                    format!(
                        "{kt_color_expr}.let {{ c -> \"#%02X%02X%02X\".format((c.red * 255).toInt(), (c.green * 255).toInt(), (c.blue * 255).toInt()) }}"
                    )
                };
                let resolve_compose_role_hex = |v: &Expr| -> String {
                    if let Expr::Var(path) | Expr::Reference(path) = v {
                        if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                            let key = path
                                .segments
                                .last()
                                .cloned()
                                .unwrap_or_else(|| tok.name.clone());
                            if self.in_composable_body.get() {
                                if let Some(env_info) = self.env_themes.get(&tok_file) {
                                    if let Some(field) = env_info
                                        .fields
                                        .get(&key)
                                        .or_else(|| env_info.fields.get(&tok.name))
                                    {
                                        return color_to_hex_kt(format!(
                                            "{}.current.{field}",
                                            env_info.local_name
                                        ));
                                    }
                                }
                            }
                        }
                        if path.segments.len() == 1 {
                            let pname = &path.segments[0];
                            let is_color_prop = comp.all_props().iter().any(|(_, p)| {
                                p.name == *pname
                                    && matches!(
                                        p.type_expr,
                                        Some(TypeExpr::Primitive {
                                            primitive: PrimitiveType::Color
                                        })
                                    )
                            });
                            if is_color_prop {
                                let kt_expr = self.kotlin_prop_or_expr(file, comp, v, None);
                                return color_to_hex_kt(kt_expr);
                            }
                        }
                    }
                    let resolved = self.graph.resolve_expr(file, v);
                    if let Some(hex) = crate::color::color_expr_to_hex(&resolved) {
                        return format!("\"{}\"", hex.replace('"', "\\\""));
                    }
                    self.kotlin_prop_or_expr(file, comp, v, None)
                };
                if let Some((_, accent)) = el.args.iter().find(|(k, _)| k == "accentRole") {
                    role_pairs.push(format!("\"accent\" to {}", resolve_compose_role_hex(accent)));
                }
                if let Some((_, ground)) = el.args.iter().find(|(k, _)| k == "groundRole") {
                    role_pairs.push(format!("\"ground\" to {}", resolve_compose_role_hex(ground)));
                }
                if !role_pairs.is_empty() {
                    args_out.push(format!("roles = mapOf({})", role_pairs.join(", ")));
                }
                if let Some((_, scene)) = el.args.iter().find(|(k, _)| k == "scene") {
                    args_out.push(format!(
                        "scene = {}",
                        self.kotlin_prop_or_expr(file, comp, scene, None)
                    ));
                }
                if let Some((_, calm)) = el.args.iter().find(|(k, _)| k == "calm") {
                    args_out.push(format!(
                        "calm = {}",
                        self.kotlin_prop_or_expr(file, comp, calm, None)
                    ));
                }
                if let Some((_, fallback)) = el.args.iter().find(|(k, _)| k == "fallback") {
                    args_out.push(format!(
                        "fallback = {}",
                        self.kotlin_prop_or_expr(file, comp, fallback, None)
                    ));
                }
                args_out.push(format!("modifier = {mod_chain}"));
                out.push_str(&format!("{pad}DotworkView({})\n", args_out.join(", ")));
                return;
            }
            "Box" => {
                let mut box_args = vec![format!("modifier = {mod_chain}")];
                if let Some(align) = compose_box_alignment(&base) {
                    self.require_import("androidx.compose.ui.Alignment");
                    box_args.push(format!("contentAlignment = {align}"));
                }
                out.push_str(&format!("{pad}Box({}) {{\n", box_args.join(", ")));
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
                return;
            }
            "Surface" => {
                self.require_import("androidx.compose.material3.Surface");
                let mut sf_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref r) = resolved_radius {
                    sf_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if let Some(ref bg) = resolved_bg {
                    sf_args.push(format!("color = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    sf_args.push(format!("contentColor = {fg}"));
                }
                if let Some(ref bc) = resolved_border_color {
                    self.require_import("androidx.compose.foundation.BorderStroke");
                    let bw = resolved_border_width.as_deref().unwrap_or("1.dp");
                    sf_args.push(format!("border = BorderStroke({bw}, {bc})"));
                }
                out.push_str(&format!("{pad}Surface({}) {{\n", sf_args.join(", ")));
                let inner_indent = if let Some(ref p) = resolved_padding {
                    let pad_expr = ov_patch
                        .as_deref()
                        .map(|ovp| format!("{ovp}.resolvedPadding({p})"))
                        .unwrap_or_else(|| p.clone());
                    out.push_str(&format!(
                        "{pad}    Box(modifier = Modifier.padding({pad_expr})) {{\n"
                    ));
                    indent + 2
                } else {
                    indent + 1
                };
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        inner_indent,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                if resolved_padding.is_some() {
                    out.push_str(&format!("{pad}    }}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "Card" => {
                self.require_import("androidx.compose.material3.Card");
                let mut cd_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref r) = resolved_radius {
                    cd_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if resolved_bg.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.CardDefaults");
                    let mut c_args = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        c_args.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        c_args.push(format!("contentColor = {fg}"));
                    }
                    cd_args.push(format!("colors = CardDefaults.cardColors({})", c_args.join(", ")));
                }
                if let Some(ref bc) = resolved_border_color {
                    self.require_import("androidx.compose.foundation.BorderStroke");
                    let bw = resolved_border_width.as_deref().unwrap_or("1.dp");
                    cd_args.push(format!("border = BorderStroke({bw}, {bc})"));
                }
                out.push_str(&format!("{pad}Card({}) {{\n", cd_args.join(", ")));
                let inner_indent = if let Some(ref p) = resolved_padding {
                    let pad_expr = ov_patch
                        .as_deref()
                        .map(|ovp| format!("{ovp}.resolvedPadding({p})"))
                        .unwrap_or_else(|| p.clone());
                    if let Some(ref gap) = resolved_gap {
                        out.push_str(&format!(
                            "{pad}    Column(modifier = Modifier.padding({pad_expr}), verticalArrangement = Arrangement.spacedBy({gap})) {{\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "{pad}    Column(modifier = Modifier.padding({pad_expr})) {{\n"
                        ));
                    }
                    indent + 2
                } else {
                    indent + 1
                };
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        inner_indent,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                if resolved_padding.is_some() {
                    out.push_str(&format!("{pad}    }}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "TopAppBar" | "CenterAlignedTopAppBar" => {
                let m3_name = el.tag.as_str();
                self.require_import(format!("androidx.compose.material3.{m3_name}"));
                let title_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "title" || k == "label")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let mut bar_args = Vec::new();
                if let Some(t) = title_expr {
                    bar_args.push(format!("title = {{ Text(text = {t}) }}"));
                } else {
                    bar_args.push("title = {}".to_string());
                }
                bar_args.push(format!("modifier = {mod_chain}"));
                if resolved_bg.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.TopAppBarDefaults");
                    let mut cargs = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        cargs.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        cargs.push(format!("titleContentColor = {fg}"));
                    }
                    bar_args.push(format!(
                        "colors = TopAppBarDefaults.topAppBarColors({})",
                        cargs.join(", ")
                    ));
                }
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}{m3_name}({})\n", bar_args.join(", ")));
                } else {
                    out.push_str(&format!("{pad}{m3_name}(\n{pad}    title = {{\n"));
                    for c in &el.children {
                        self.emit_child(
                            file,
                            comp,
                            c,
                            indent + 2,
                            &merged_typo,
                            override_surface,
                            motion_plan,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}    }},\n{pad}    modifier = {mod_chain},\n"));
                    if resolved_bg.is_some() || resolved_fg.is_some() {
                        let mut cargs = Vec::new();
                        if let Some(ref bg) = resolved_bg {
                            cargs.push(format!("containerColor = {bg}"));
                        }
                        if let Some(ref fg) = resolved_fg {
                            cargs.push(format!("titleContentColor = {fg}"));
                        }
                        out.push_str(&format!(
                            "{pad}    colors = TopAppBarDefaults.topAppBarColors({}),\n",
                            cargs.join(", ")
                        ));
                    }
                    out.push_str(&format!("{pad})\n"));
                }
                return;
            }
            "NavigationBar" => {
                self.require_import("androidx.compose.material3.NavigationBar");
                let mut nb_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref bg) = resolved_bg {
                    nb_args.push(format!("containerColor = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    nb_args.push(format!("contentColor = {fg}"));
                }
                out.push_str(&format!("{pad}NavigationBar({}) {{\n", nb_args.join(", ")));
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
                return;
            }
            "NavigationBarItem" => {
                self.require_import("androidx.compose.material3.NavigationBarItem");
                let selected = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "selected")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "false".to_string());
                let on_click = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke() }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let chain = self.effective_target_chain();
                let icon_name = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "icon" | "material" | "symbol"))
                    .and_then(|(_, v)| resolve_material_icon_name(self.graph, file, v, &chain))
                    .unwrap_or_else(|| "Home".to_string());
                self.require_import("androidx.compose.material3.Icon");
                self.require_import("androidx.compose.material.icons.Icons");
                self.require_import(format!("androidx.compose.material.icons.rounded.{icon_name}"));
                let lbl = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let mut item_args = vec![
                    format!("selected = {selected}"),
                    format!("onClick = {on_click}"),
                    format!(
                        "icon = {{ Icon(imageVector = Icons.Rounded.{icon_name}, contentDescription = null) }}"
                    ),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(l) = lbl {
                    item_args.push(format!("label = {{ Text(text = {l}) }}"));
                }
                out.push_str(&format!("{pad}NavigationBarItem({})\n", item_args.join(", ")));
                return;
            }
            "ModalBottomSheet" => {
                self.require_import("androidx.compose.material3.ModalBottomSheet");
                let on_dismiss = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke() }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sheet_args = vec![
                    format!("onDismissRequest = {on_dismiss}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(ref r) = resolved_radius {
                    sheet_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if let Some(ref bg) = resolved_bg {
                    sheet_args.push(format!("containerColor = {bg}"));
                }
                out.push_str(&format!(
                    "{pad}ModalBottomSheet({}) {{\n",
                    sheet_args.join(", ")
                ));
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
                return;
            }
            "Scaffold" => {
                self.require_import("androidx.compose.material3.Scaffold");
                let mut top_bar_el: Option<&ElementNode> = None;
                let mut bottom_bar_el: Option<&ElementNode> = None;
                let mut body_children: Vec<&ChildNode> = Vec::new();
                for c in &el.children {
                    match c {
                        ChildNode::Element(sub)
                            if matches!(sub.tag.as_str(), "TopAppBar" | "CenterAlignedTopAppBar")
                                && top_bar_el.is_none() =>
                        {
                            top_bar_el = Some(sub);
                        }
                        ChildNode::Element(sub)
                            if sub.tag == "NavigationBar" && bottom_bar_el.is_none() =>
                        {
                            bottom_bar_el = Some(sub);
                        }
                        other => body_children.push(other),
                    }
                }
                let mut sc_args = vec![format!("modifier = {mod_chain}")];
                if let Some(tb) = top_bar_el {
                    let mut tb_buf = String::new();
                    self.emit_element(
                        file,
                        comp,
                        tb,
                        indent + 2,
                        false,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        &mut tb_buf,
                    );
                    sc_args.push(format!("topBar = {{\n{tb_buf}{pad}    }}"));
                }
                if let Some(bb) = bottom_bar_el {
                    let mut bb_buf = String::new();
                    self.emit_element(
                        file,
                        comp,
                        bb,
                        indent + 2,
                        false,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        &mut bb_buf,
                    );
                    sc_args.push(format!("bottomBar = {{\n{bb_buf}{pad}    }}"));
                }
                if let Some(ref bg) = resolved_bg {
                    sc_args.push(format!("containerColor = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    sc_args.push(format!("contentColor = {fg}"));
                }
                out.push_str(&format!(
                    "{pad}Scaffold({}) {{ innerPadding ->\n{pad}    Box(modifier = Modifier.padding(innerPadding)) {{\n",
                    sc_args.join(", ")
                ));
                for c in body_children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 2,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}    }}\n{pad}}}\n"));
                return;
            }
            "LazyColumn" => {
                self.require_import("androidx.compose.foundation.lazy.LazyColumn");
                let mut lc_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref p) = resolved_padding {
                    lc_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lc_args.push(format!("verticalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyColumn({}) {{\n", lc_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "LazyRow" => {
                self.require_import("androidx.compose.foundation.lazy.LazyRow");
                let mut lr_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref p) = resolved_padding {
                    lr_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lr_args.push(format!("horizontalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyRow({}) {{\n", lr_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "LazyVerticalGrid" => {
                self.require_import("androidx.compose.foundation.lazy.grid.GridCells");
                self.require_import("androidx.compose.foundation.lazy.grid.LazyVerticalGrid");
                let cols = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "columns")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let mut lg_args = vec![
                    format!("columns = GridCells.Fixed({cols})"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(ref p) = resolved_padding {
                    lg_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lg_args.push(format!("verticalArrangement = Arrangement.spacedBy({gap})"));
                    lg_args.push(format!("horizontalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyVerticalGrid({}) {{\n", lg_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return;
            }
            "Text" => {
                // Direct `Text(...)` emission with zero redundant wrapper `Column`.
                let direct_text = match el.children.as_slice() {
                    [ChildNode::Text { id, value, styles, .. }] => {
                        Some((id.as_str(), value.clone(), styles.as_slice()))
                    }
                    [] => el
                        .args
                        .iter()
                        .find(|(k, _)| k == "text" || k == "label")
                        .map(|(_, v)| (el.id.as_str(), v.clone(), &[][..])),
                    _ => None,
                };
                if let Some((text_id, value, extra_styles)) = direct_text {
                    let mod_opt = if mod_chain != "Modifier" {
                        Some(mod_chain.as_str())
                    } else {
                        None
                    };
                    self.emit_text_composable(
                        file,
                        comp,
                        text_id,
                        &value,
                        extra_styles,
                        indent,
                        &merged_typo,
                        this_override_field,
                        mod_opt,
                        out,
                    );
                    return;
                }
            }
            _ => {}
        }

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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_text_composable(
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
    pub(super) fn emit_child(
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

    pub(super) fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> ComposeOverrideSurface {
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

    pub(super) fn emit_compose_overrides_class(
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

    pub(super) fn kotlin_overrides_expr(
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

    pub(super) fn kotlin_part_override_expr(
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

    pub(super) fn kotlin_style_patch_expr(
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

    pub(super) fn find_union_arms_for_element(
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn kotlin_animated_style_expr(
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

    pub(super) fn collect_compose_transition_props(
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

    pub(super) fn compose_animation_spec(&self, file: &str, tr: &TransitionDecl) -> String {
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

    pub(super) fn compose_curve_expr(&self, expr: &Expr, default_duration_sec: f64) -> String {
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

    pub(super) fn extract_compose_stop_pose(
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

    pub(super) fn collect_compose_owned_elements<'b>(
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

    pub(super) fn build_compose_motion_plan(&self, file: &str, comp: &ComponentDecl) -> ComposeMotionPlan {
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

    pub(super) fn kotlin_layered_style_expr(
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

    pub(super) fn kotlin_style_val(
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

    pub(super) fn kotlin_type(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Primitive { primitive } => match primitive {
                PrimitiveType::String | PrimitiveType::Asset | PrimitiveType::Slot => "String",
                PrimitiveType::Int => "Int",
                PrimitiveType::Seed => "Long",
                PrimitiveType::Number | PrimitiveType::Percent | PrimitiveType::Angle => "Float",
                PrimitiveType::Bool => "Boolean",
                PrimitiveType::Color => "Color",
                PrimitiveType::Length => "Dp",
                PrimitiveType::Insets => "PaddingValues",
                PrimitiveType::Vec2 => "Offset",
                PrimitiveType::Vec3 => "Triple<Float, Float, Float>",
            }
            .to_string(),
            TypeExpr::Named { path } => {
                pascal_case(path.segments.last().map(String::as_str).unwrap_or("Any"))
            }
            TypeExpr::Optional { inner } => {
                let s = self.kotlin_type(inner);
                if s.ends_with('?') { s } else { format!("{s}?") }
            }
            TypeExpr::Array { element } => format!("List<{}>", self.kotlin_type(element)),
            _ => "String".to_string(),
        }
    }

    /// Collects idiomatic Jetpack Compose callback lambdas (`(() -> Unit)?`, `((String) -> Unit)?`,
    /// `((Boolean) -> Unit)?`, `((Float) -> Unit)?`) for every named interactive control (`Button`,
    /// `TextField`, `Switch`, `Slider`) inside `render`, mirroring Web (`paperclip-html`) and
    /// SwiftUI (`swift.rs`) named-layer hooks with zero `.pc` syntax changes.
    pub(super) fn build_compose_interaction_surface(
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

    pub(super) fn build_compose_interaction_surface_inner(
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

    pub(super) fn kotlin_prop_or_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        expr: &Expr,
        ty: Option<&TypeExpr>,
    ) -> String {
        match expr {
            Expr::Keyword(k) if comp.all_props().iter().any(|(_, p)| p.name == *k) => k.clone(),
            Expr::Reference(r)
                if r.segments.len() == 1
                    && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
            {
                r.segments[0].clone()
            }
            _ => self.kotlin_expr(file, expr, ty),
        }
    }

    pub(super) fn kotlin_expr(&self, file: &str, expr: &Expr, ty: Option<&TypeExpr>) -> String {
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                let key = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tok.name.clone());
                if self.in_composable_body.get() {
                    if let Some(env_info) = self.env_themes.get(&tok_file) {
                        if let Some(field) = env_info
                            .fields
                            .get(&key)
                            .or_else(|| env_info.fields.get(&tok.name))
                        {
                            return format!("{}.current.{field}", env_info.local_name);
                        }
                    }
                }
                if let Some(kt_ref) = self
                    .token_refs
                    .get(&(tok_file.clone(), key))
                    .or_else(|| self.token_refs.get(&(tok_file, tok.name.clone())))
                {
                    return kt_ref.clone();
                }
            }
        }
        if let Expr::FunctionCall { name, args } = expr {
            if name.eq_ignore_ascii_case("select") {
                let chain = self.effective_target_chain();
                let picked = paperclip::resolve_select_expr(expr, &chain);
                return self.kotlin_expr(file, &picked, ty);
            }
            if name == "continuous" {
                if let Some(first) = args.first() {
                    return self.kotlin_expr(
                        file,
                        &first.value,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                }
                return "12.dp".to_string();
            }
            if name == "concentric" && args.len() >= 2 {
                let outer = self.kotlin_expr(
                    file,
                    &args[0].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                let inset = self.kotlin_expr(
                    file,
                    &args[1].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                return format!("maxOf(4.dp, ({outer}) - ({inset}))");
            }
            if name == "icon" {
                let mat = args
                    .iter()
                    .find(|a| matches!(a.name.as_deref(), Some("material" | "android")))
                    .or_else(|| args.first())
                    .and_then(|a| a.value.as_str_like())
                    .unwrap_or("star");
                return format!("\"{}\"", escape_kotlin_str(mat));
            }
        }
        if let Expr::FunctionCall { name, args } = expr {
            if name == "prefer" && !args.is_empty() {
                let fallback_arg = args.iter().find(|a| a.name.as_deref() == Some("fallback"));
                let primary_arg = args
                    .iter()
                    .find(|a| a.name.as_deref() != Some("fallback"))
                    .or(fallback_arg);
                let chosen = match (primary_arg, fallback_arg) {
                    (Some(p), Some(fb)) if is_web_only_viewport_unit(&p.value) => fb,
                    (Some(p), _) => p,
                    (None, Some(fb)) => fb,
                    (None, None) => unreachable!(),
                };
                return self.kotlin_expr(file, &chosen.value, ty);
            }
        }
        if let Some(TypeExpr::Optional { inner }) = ty {
            return self.kotlin_expr(file, expr, Some(inner));
        }
        if let Some(TypeExpr::Named { path }) = ty {
            if let Some((owner_file, td)) = self.graph.resolve_type(file, path) {
                match &td.ty {
                    TypeExpr::Union { variants } => {
                        if let Some(du) =
                            extract_discriminated_union(self.graph, &owner_file, variants)
                        {
                            if let Expr::Map(entries) = expr {
                                let emap: BTreeMap<&str, &Expr> =
                                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                                if let Some(tag) = emap
                                    .get(du.discriminator.as_str())
                                    .and_then(|e| e.as_str_like())
                                {
                                    if let Some((idx, (_, _, arm_fields))) =
                                        du.branches.iter().enumerate().find(|(_, (t, _, _))| t == tag)
                                    {
                                        let arm_name = match variants.get(idx) {
                                            Some(TypeExpr::Named { path: p }) => pascal_case(
                                                p.segments.last().map(String::as_str).unwrap_or(tag),
                                            ),
                                            _ => pascal_case(tag),
                                        };
                                        let args = self.kotlin_record_args(
                                            file,
                                            &arm_name,
                                            arm_fields,
                                            &emap,
                                            Some(&du.discriminator),
                                        );
                                        return format!("{arm_name}({args})");
                                    }
                                }
                            }
                        }
                    }
                    TypeExpr::Record { fields } => {
                        if let Expr::Map(entries) = expr {
                            let emap: BTreeMap<&str, &Expr> =
                                entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                            let rec_name = pascal_case(&td.name);
                            let args = self.kotlin_record_args(file, &rec_name, fields, &emap, None);
                            return format!("{rec_name}({args})");
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(TypeExpr::Primitive { primitive }) = ty {
            match primitive {
                PrimitiveType::Length => {
                    return format!("{}.dp", format_num(expr.as_f64().unwrap_or(0.0)));
                }
                PrimitiveType::Number | PrimitiveType::Percent | PrimitiveType::Angle => {
                    return format!("{}f", format_num(expr.as_f64().unwrap_or(0.0)));
                }
                PrimitiveType::Int => return format!("{}", expr.as_f64().unwrap_or(0.0) as i64),
                PrimitiveType::Seed => return format!("{}L", expr.as_f64().unwrap_or(0.0) as i64),
                PrimitiveType::Color => {
                    return kotlin_color_literal(&self.graph.resolve_expr(file, expr));
                }
                PrimitiveType::Insets => return self.kotlin_insets_expr(file, expr),
                PrimitiveType::Vec2 => {
                    if let Expr::List(items) = expr {
                        let x = items.first().and_then(Expr::as_f64).unwrap_or(0.0);
                        let y = items.get(1).and_then(Expr::as_f64).unwrap_or(0.0);
                        return format!("Offset({}f, {}f)", format_num(x), format_num(y));
                    }
                    return "Offset.Zero".to_string();
                }
                _ => {}
            }
        }
        match expr {
            Expr::Bool(b) => b.to_string(),
            Expr::Number(n) => format!("{}f", format_num(*n)),
            Expr::Measurement { value, .. } => format!("{}.dp", format_num(*value)),
            Expr::HexColor(_) => kotlin_color_literal(expr),
            Expr::Str(s) | Expr::Keyword(s) => format!("\"{}\"", escape_kotlin_str(s)),
            other => format!("\"{}\"", escape_kotlin_str(&format_expr(other))),
        }
    }

    pub(super) fn kotlin_record_args(
        &self,
        file: &str,
        owner_record: &str,
        fields: &[TypeField],
        emap: &BTreeMap<&str, &Expr>,
        skip_disc: Option<&str>,
    ) -> String {
        let mut parts = Vec::new();
        for f in fields {
            if skip_disc == Some(f.name.as_str()) {
                continue;
            }
            if let Some(v) = emap.get(f.name.as_str()) {
                let val_s = if kt_literal_union_strings(&f.ty).is_some() {
                    if let Some(s) = v.as_str_like() {
                        format!(
                            "{owner_record}{}.{}",
                            pascal_case(&f.name),
                            s.to_ascii_uppercase().replace('-', "_")
                        )
                    } else {
                        self.kotlin_expr(file, v, Some(&f.ty))
                    }
                } else {
                    self.kotlin_expr(file, v, Some(&f.ty))
                };
                parts.push(format!("{} = {val_s}", f.name));
            }
        }
        parts.join(", ")
    }

    pub(super) fn kotlin_insets_expr(&self, file: &str, expr: &Expr) -> String {
        let len_ty = Some(TypeExpr::Primitive {
            primitive: PrimitiveType::Length,
        });
        let parse_shorthand_dp = |tok: &str| -> Option<String> {
            let t = tok.trim();
            if t == "0" {
                return Some("0.dp".to_string());
            }
            if let Some(num_s) = t.strip_suffix("px").or_else(|| t.strip_suffix("dp")).or_else(|| t.strip_suffix("pt")) {
                if let Ok(v) = num_s.parse::<f64>() {
                    return Some(format!("{}.dp", format_num(v)));
                }
            }
            if let Ok(v) = t.parse::<f64>() {
                return Some(format!("{}.dp", format_num(v)));
            }
            None
        };
        match expr {
            Expr::Map(entries) => {
                let map: BTreeMap<&str, &Expr> =
                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                let side = |k: &str| {
                    map.get(k)
                        .map(|e| self.kotlin_expr(file, e, len_ty.as_ref()))
                        .unwrap_or_else(|| "0.dp".to_string())
                };
                format!(
                    "PaddingValues(start = {}, top = {}, end = {}, bottom = {})",
                    side("left"),
                    side("top"),
                    side("right"),
                    side("bottom")
                )
            }
            Expr::List(items) | Expr::Spaced(items) if !items.is_empty() => {
                let vals: Vec<String> = items
                    .iter()
                    .map(|e| self.kotlin_expr(file, e, len_ty.as_ref()))
                    .collect();
                match vals.as_slice() {
                    [a] => format!("PaddingValues({a})"),
                    [v, h] => format!("PaddingValues(horizontal = {h}, vertical = {v})"),
                    [t, h, b] => format!("PaddingValues(start = {h}, top = {t}, end = {h}, bottom = {b})"),
                    [t, r, b, l, ..] => format!("PaddingValues(start = {l}, top = {t}, end = {r}, bottom = {b})"),
                    _ => "PaddingValues(0.dp)".to_string(),
                }
            }
            Expr::Raw(s) | Expr::Str(s) if s.split_whitespace().count() >= 2 => {
                let parts: Vec<String> = s
                    .split_whitespace()
                    .filter_map(parse_shorthand_dp)
                    .collect();
                match parts.as_slice() {
                    [v, h] => format!("PaddingValues(horizontal = {h}, vertical = {v})"),
                    [t, h, b] => format!("PaddingValues(start = {h}, top = {t}, end = {h}, bottom = {b})"),
                    [t, r, b, l, ..] => format!("PaddingValues(start = {l}, top = {t}, end = {r}, bottom = {b})"),
                    _ => format!("PaddingValues({})", self.kotlin_expr(file, expr, len_ty.as_ref())),
                }
            }
            other => format!(
                "PaddingValues({})",
                self.kotlin_expr(file, other, len_ty.as_ref())
            ),
        }
    }
}

pub(super) fn kotlin_token_type_and_literal(expr: &Expr, ty: Option<&TypeExpr>) -> (&'static str, String) {
    if let Some(TypeExpr::Primitive {
        primitive: PrimitiveType::Color,
    }) = ty
    {
        return ("Color", kotlin_color_literal(expr));
    }
    if crate::color::parse_oklch(expr).is_some() {
        return ("Color", kotlin_color_literal(expr));
    }
    match expr {
        Expr::HexColor(_) => ("Color", kotlin_color_literal(expr)),
        Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" || name == "glass" => {
            ("Color", kotlin_color_literal(expr))
        }
        Expr::FunctionCall { name, args } if name == "continuous" => {
            let n = args.first().and_then(|a| a.value.as_f64()).unwrap_or(12.0);
            ("Dp", format!("{}.dp", format_num(n)))
        }
        Expr::FunctionCall { name, args } if name == "concentric" && args.len() >= 2 => {
            let outer = args[0].value.as_f64().unwrap_or(24.0);
            let inset = args[1].value.as_f64().unwrap_or(12.0);
            ("Dp", format!("{}.dp", format_num((outer - inset).max(4.0))))
        }
        Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("select") => {
            let picked = paperclip::resolve_select_expr(expr, &["compose", "android"]);
            kotlin_token_type_and_literal(&picked, ty)
        }
        Expr::FunctionCall { name, args } if name == "icon" => {
            let mat = args
                .iter()
                .find(|a| matches!(a.name.as_deref(), Some("material" | "android" | "web")))
                .or_else(|| args.first())
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("auto_awesome");
            ("String", format!("\"{}\"", escape_kotlin_str(mat)))
        }
        Expr::Measurement { value, unit } if matches!(unit.as_str(), "deg" | "rad" | "turn") => {
            ("Float", format!("{}f", format_num(*value)))
        }
        Expr::Measurement { value, unit } if unit == "ms" => {
            ("Int", format!("{}", value.round() as i64))
        }
        Expr::Measurement { value, unit } if unit == "s" => {
            ("Int", format!("{}", (value * 1000.0).round() as i64))
        }
        Expr::Measurement { value, unit } if unit == "sp" => {
            ("TextUnit", format!("{}.sp", format_num(*value)))
        }
        Expr::Measurement { value, .. } => ("Dp", format!("{}.dp", format_num(*value))),
        Expr::Number(n) => ("Float", format!("{}f", format_num(*n))),
        Expr::Bool(b) => ("Boolean", b.to_string()),
        Expr::Str(s) | Expr::Keyword(s) => ("String", format!("\"{}\"", escape_kotlin_str(s))),
        other => (
            "String",
            format!("\"{}\"", escape_kotlin_str(&format_expr(other))),
        ),
    }
}

pub(super) fn is_web_only_viewport_unit(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Measurement { unit, .. }
            if matches!(
                unit.as_str(),
                "vh" | "vw" | "dvh" | "dvw" | "svh" | "svw" | "lvh" | "lvw" | "vmin" | "vmax" | "cqw" | "cqh"
            )
    )
}

pub(super) fn escape_kotlin_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\u0000"),
            other => out.push(other),
        }
    }
    out
}

pub(super) fn is_valid_kotlin_package(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.split('.').all(|seg| {
            let mut chars = seg.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            (first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

pub(super) fn kotlin_color_literal(expr: &Expr) -> String {
    if let Expr::FunctionCall { name, args } = expr {
        if name == "glass" {
            let fb = args
                .iter()
                .find(|a| a.name.as_deref() == Some("fallback"))
                .or_else(|| args.iter().find(|a| a.name.is_none()))
                .map(|a| &a.value);
            if let Some(fb_expr) = fb {
                return kotlin_color_literal(fb_expr);
            }
        }
    }
    let (r, g, b, a) = if let Some(ok) = crate::color::parse_oklch(expr) {
        let (sr, sg, sb) = crate::color::oklch_to_srgb(ok);
        (sr, sg, sb, ok.alpha)
    } else {
        match expr {
            Expr::HexColor(h) => parse_hex_rgba(h),
            Expr::FunctionCall { name, args } if name == "rgba" || name == "rgb" => (
                args.first().and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(1).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(2).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
                args.get(3).and_then(|a| a.value.as_f64()).unwrap_or(1.0),
            ),
            _ => return "Color.Transparent".to_string(),
        }
    };
    let to_u8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "Color(0x{:02X}{:02X}{:02X}{:02X})",
        to_u8(a),
        to_u8(r),
        to_u8(g),
        to_u8(b)
    )
}

pub(super) fn kotlin_trigger_expr(comp: &ComponentDecl, triggers: &[Vec<TriggerAtom>]) -> String {
    let or_parts: Vec<String> = triggers
        .iter()
        .filter_map(|g| {
            let and_parts: Vec<String> = g
                .iter()
                .filter_map(|a| {
                    if let Some(uq) = paperclip::parse_universal_query_atom(a) {
                        return Some(universal_query_to_kotlin_expr(&uq));
                    }
                    match a {
                    TriggerAtom::Reference(r) => {
                        let head = r.segments.first()?;
                        let is_opt = comp
                            .all_props()
                            .into_iter()
                            .find(|(_, p)| p.name == *head)
                            .is_some_and(|(_, p)| p.optional);
                        let p = r.segments.join(".");
                        Some(if is_opt { format!("{p} != null") } else { p })
                    }
                    TriggerAtom::Compare { left, op, right } => {
                        let op_s = op.as_str();
                        let rhs = match right {
                            Expr::Str(s) | Expr::Keyword(s) => format!("\"{}\"", escape_kotlin_str(s)),
                            Expr::Number(n) => format_num(*n),
                            other => format_expr(other),
                        };
                        Some(format!("{} {op_s} {rhs}", left.segments.join(".")))
                    }
                    _ => None,
                    }
                })
                .collect();
            if and_parts.is_empty() {
                None
            } else {
                Some(and_parts.join(" && "))
            }
        })
        .collect();
    if or_parts.is_empty() {
        "false".to_string()
    } else {
        or_parts.join(" || ")
    }
}

pub(super) fn is_compose_derived_variant(comp: &ComponentDecl, v: &VariantDecl) -> bool {
    if is_prop_derived_variant(comp, v) {
        return true;
    }
    if let VariantKind::Boolean { triggers, .. } = &v.kind {
        return !triggers.is_empty()
            && triggers.iter().all(|combo| {
                !combo.is_empty()
                    && combo
                        .iter()
                        .all(|a| paperclip::parse_universal_query_atom(a).is_some())
            });
    }
    false
}

pub(super) fn collect_compose_token_variants(doc: &Document) -> Vec<(Option<String>, &TokenVariantBlock)> {
    let mut out = Vec::new();
    for tv in &doc.token_variants {
        out.push((None, tv));
    }
    fn walk_ns<'a>(
        prefix: Option<String>,
        namespaces: &'a [NamespaceDecl],
        out: &mut Vec<(Option<String>, &'a TokenVariantBlock)>,
    ) {
        for ns in namespaces {
            let next = match &prefix {
                Some(p) => format!("{p}.{}", ns.name),
                None => ns.name.clone(),
            };
            for tv in &ns.token_variants {
                out.push((Some(next.clone()), tv));
            }
            walk_ns(Some(next), &ns.namespaces, out);
        }
    }
    walk_ns(None, &doc.namespaces, &mut out);
    out
}


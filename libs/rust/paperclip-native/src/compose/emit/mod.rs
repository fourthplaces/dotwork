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
}

mod component;
mod controls;
mod elements;
mod exprs;
mod motion;
mod overrides;
mod styles;

pub(super) use exprs::*;

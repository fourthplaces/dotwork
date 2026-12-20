use super::*;

pub(super) struct StyleModifierTarget<'a> {
    pub(super) file: &'a str,
    pub(super) comp: &'a ComponentDecl,
    pub(super) el: &'a ElementNode,
    pub(super) indent: usize,
    pub(super) prop_types: &'a BTreeMap<String, (Option<TypeExpr>, String)>,
    pub(super) override_surface: &'a SwiftOverrideSurface,
}

#[derive(Default)]
pub(super) struct SwiftOverrideSurface {
    /// Element `id` -> Swift field name inside `Overrides` (`PaperclipPartOverride?`).
    pub(super) element_parts: BTreeMap<String, String>,
    /// Ordered `(field_name, element_id)` for deterministic emission.
    pub(super) ordered_elements: Vec<String>,
    /// Child component call `id` -> `(field_name, swift_target_type_name)`.
    pub(super) component_parts: BTreeMap<String, (String, String)>,
    /// Ordered `(field_name, swift_target_type_name)` for deterministic emission.
    pub(super) ordered_components: Vec<(String, String)>,
    /// Manual boolean variant name -> field name in `Overrides`.
    pub(super) bool_variants: BTreeMap<String, String>,
    /// Exclusive variant group name -> `(field_name_in_overrides, swift_enum_name)`.
    pub(super) exclusive_variants: BTreeMap<String, (String, String)>,
}

impl SwiftOverrideSurface {
    pub(super) fn is_empty(&self) -> bool {
        self.ordered_elements.is_empty()
            && self.ordered_components.is_empty()
            && self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
    }
}

#[derive(Debug, Clone)]
pub(super) struct SwiftInteractionParam {
    pub(super) ident: String,
    pub(super) swift_type: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SwiftInteractionSurface {
    /// Ordered interaction parameters (bindings and action closures) emitted on the SwiftUI `View`.
    pub(super) params: Vec<SwiftInteractionParam>,
    /// Element `id` -> primary binding (`Binding<T>?`) or action (`(@MainActor () -> Void)?`) ident.
    pub(super) element_primary: BTreeMap<String, String>,
    /// Element `id` -> secondary submit action (`(@MainActor () -> Void)?`) ident (for `TextField` / `SecureField`).
    pub(super) element_submit: BTreeMap<String, String>,
    /// Named child component call `el.id` -> ordered `(child_param_ident, parent_param_ident)` pairs to forward.
    pub(super) forwarded_calls: BTreeMap<String, Vec<(String, String)>>,
}

#[derive(Debug, Clone)]
pub(super) struct SwiftEnvThemeInfo {
    pub(super) struct_name: String,
    pub(super) env_key: String,
    pub(super) var_name: String,
    pub(super) surface_method: String,
    /// Map token key (`"ground"`, `"color.ground"`) -> Swift stored field ident (`"ground"`, `"colorGround"`).
    pub(super) fields: BTreeMap<String, String>,
}

pub(super) struct SwiftCtx<'a> {
    pub(super) graph: &'a PcGraph,
    pub(super) options: SwiftUiOptions,
    /// Map `(file, token_name)` -> Swift qualified reference (e.g. `ThemeTokens.space04`).
    pub(super) token_refs: BTreeMap<(String, String), String>,
    /// Themeable token files (with `token variant` blocks) lowered to reactive SwiftUI `@Environment` structs.
    pub(super) env_themes: BTreeMap<String, SwiftEnvThemeInfo>,
    /// True while emitting a SwiftUI `View.body` (reads `@Environment` themes instead of static constants).
    pub(super) in_view_body: std::cell::Cell<bool>,
    /// True while emitting a reactive `public static func <style>(_ theme: ThemeValues)` helper (reads theme tokens without View-only `@Environment` vars like `_pcDisplayScale`).
    pub(super) in_theme_style_func: std::cell::Cell<bool>,
    /// Map `(file, type_name)` -> Swift type name.
    pub(super) emitted_types: Vec<String>,
    pub(super) emitted_components: Vec<String>,
    pub(super) previewable_components: Vec<String>,
    /// Named record structs that are arms of a discriminated union, storing their discriminator field
    /// name so the struct skips storing the redundant literal tag field (it exposes a computed `var`).
    pub(super) union_arms: BTreeMap<(String, String), LoweredUnionArm>,
    pub(super) uses_simd: bool,
    pub(super) uses_overrides: std::cell::Cell<bool>,
    pub(super) uses_glass_helper: std::cell::Cell<bool>,
    pub(super) uses_viewport_helper: std::cell::Cell<bool>,
    pub(super) uses_dotwork_view: std::cell::Cell<bool>,
    pub(super) uses_provenance: std::cell::Cell<bool>,
    pub(super) extra_imports: std::cell::RefCell<BTreeSet<String>>,
    pub(super) strict_errors: std::cell::RefCell<Vec<String>>,
    pub(super) current_motion: std::cell::RefCell<Option<SwiftMotionPlan>>,
    pub(super) current_interactions: std::cell::RefCell<SwiftInteractionSurface>,
}

impl<'a> SwiftCtx<'a> {
    pub(super) fn new(graph: &'a PcGraph, options: SwiftUiOptions) -> Self {
        Self {
            graph,
            options,
            token_refs: BTreeMap::new(),
            env_themes: BTreeMap::new(),
            in_view_body: std::cell::Cell::new(false),
            in_theme_style_func: std::cell::Cell::new(false),
            emitted_types: Vec::new(),
            emitted_components: Vec::new(),
            previewable_components: Vec::new(),
            union_arms: BTreeMap::new(),
            uses_simd: false,
            uses_overrides: std::cell::Cell::new(false),
            uses_glass_helper: std::cell::Cell::new(false),
            uses_viewport_helper: std::cell::Cell::new(false),
            uses_dotwork_view: std::cell::Cell::new(false),
            uses_provenance: std::cell::Cell::new(false),
            extra_imports: std::cell::RefCell::new(BTreeSet::new()),
            strict_errors: std::cell::RefCell::new(Vec::new()),
            current_motion: std::cell::RefCell::new(None),
            current_interactions: std::cell::RefCell::new(SwiftInteractionSurface::default()),
        }
    }

    pub(super) fn require_swift_import(&self, module: &str) {
        let trimmed = module.trim();
        if trimmed != "SwiftUI" && crate::is_valid_native_type_ident(trimmed) {
            self.extra_imports.borrow_mut().insert(trimmed.to_string());
        }
    }

    pub(super) fn collect_swift_nested_style_variants(
        &self,
        file: &str,
        st: &StyleBlock,
        dummy_comp: &ComponentDecl,
        empty_prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        keep_raw_tokens: bool,
    ) -> BTreeMap<String, String> {
        let by_combo =
            crate::collect_nested_style_variant_decls(self.graph, file, st, keep_raw_tokens);
        let mut out = BTreeMap::new();
        for (combo_key, decls) in by_combo {
            if let Some(patch_expr) =
                self.swift_style_patch_expr(file, dummy_comp, &decls, empty_prop_types)
            {
                out.insert(combo_key, patch_expr);
            }
        }
        out
    }

    pub(super) fn extract_swift_script(
        &self,
        file: &str,
        comp: &ComponentDecl,
    ) -> Option<crate::NativeScriptSpec> {
        crate::extract_native_script(
            self.graph,
            file,
            comp,
            "swiftui",
            &["swiftui", "swift", "ios", "macos"],
            sanitize_swift_type_name,
        )
    }

    pub(super) fn effective_target_chain(&self) -> Vec<&str> {
        let mut chain: Vec<&str> = self
            .options
            .target_chain
            .iter()
            .map(String::as_str)
            .collect();
        for def in ["swiftui", "ios", "macos"] {
            if !chain.iter().any(|t| t.eq_ignore_ascii_case(def)) {
                chain.push(def);
            }
        }
        chain
    }

    pub(super) fn emit_node_tracking(
        &self,
        file: &str,
        id: &str,
        is_instance: bool,
        indent: usize,
        out: &mut String,
    ) {
        if id.is_empty() {
            return;
        }
        let pad = "    ".repeat(indent);
        if self.options.instrument_bounds {
            let modifier = if is_instance {
                "dwTrackInstance"
            } else {
                "dwTrackRect"
            };
            out.push_str(&format!("\n{pad}.{modifier}(\"{}\")", escape_swift_str(id)));
        }
        if let Some(ref prov_file) = self.options.dev_provenance_file {
            let effective_file = if file == self.graph.entry {
                prov_file.trim().trim_start_matches('/')
            } else {
                file.trim_start_matches('/')
            };
            if !effective_file.is_empty() {
                self.uses_provenance.set(true);
                let key = format!("{effective_file}#{id}");
                let modifier = if is_instance { "pcInst" } else { "pcNode" };
                out.push_str(&format!(
                    "\n{pad}#if DEBUG\n{pad}.{modifier}(\"{}\")\n{pad}#endif",
                    escape_swift_str(&key)
                ));
            }
        }
    }

    pub(super) fn compile(&mut self) -> Result<SwiftUiOutput, String> {
        // 1. Index discriminated union arms via shared target-agnostic lowering IR.
        self.union_arms = index_discriminated_union_arms(self.graph);

        // 2. Scan whether any prop or type uses `vec3` (needs `import simd`).
        for doc in self.graph.documents.values() {
            for (_, td) in collect_doc_types(doc) {
                if type_expr_uses_vec3(&td.ty) {
                    self.uses_simd = true;
                }
            }
            for comp in &doc.components {
                for (_, p) in comp.all_props() {
                    if p.type_expr.as_ref().is_some_and(type_expr_uses_vec3) {
                        self.uses_simd = true;
                    }
                }
            }
        }

        let entry_swift_mod = self
            .graph
            .file_packages
            .get(&self.graph.entry)
            .and_then(|p| p.swift_module.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let external_swift_module = |file: &str| -> Option<&str> {
            if file == self.graph.entry {
                return None;
            }
            let m = self
                .graph
                .file_packages
                .get(file)
                .and_then(|p| p.swift_module.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())?;
            if entry_swift_mod == Some(m) {
                return None;
            }
            Some(m)
        };
        let mut external_modules: BTreeSet<String> = BTreeSet::new();
        for file in self.graph.documents.keys() {
            if let Some(m) = external_swift_module(file) {
                external_modules.insert(m.to_string());
            }
        }

        let mut body = String::new();

        // 3. Emit design tokens for every file that declares tokens (referencing external Swift modules without duplicating them).
        let mut token_enums = String::new();
        for (file, doc) in &self.graph.documents {
            let toks = collect_doc_tokens(doc);
            if toks.is_empty() {
                continue;
            }
            let enum_name = token_enum_name_for_file(file);
            let ext_mod = external_swift_module(file);
            let emit_this_file =
                ext_mod.is_none() && (self.options.emit_imported_decls || file == &self.graph.entry);
            if emit_this_file {
                token_enums.push_str(&format!("public enum {enum_name} {{\n"));
            }
            let mut emitted_tok_names = BTreeSet::new();
            let mut file_fields: Vec<(String, String, &'static str, String, Option<String>)> =
                Vec::new();
            let mut field_map: BTreeMap<String, String> = BTreeMap::new();
            for (ns, tok) in toks {
                let key = match ns {
                    Some(n) => format!("{n}.{}", tok.name),
                    None => tok.name.clone(),
                };
                let swift_ident = swift_camel_ident(&key.replace('.', "_"));
                if !emitted_tok_names.insert(swift_ident.clone()) {
                    continue;
                }
                if let Some(m) = ext_mod {
                    self.token_refs.insert(
                        (file.clone(), key.clone()),
                        format!("{m}.{enum_name}.{swift_ident}"),
                    );
                } else {
                    let chain = self.effective_target_chain();
                    let resolved = paperclip::resolve_select_expr(
                        &self.graph.resolve_expr(file, &tok.value),
                        &chain,
                    );
                    let (ty, lit) = swift_token_type_and_literal(&resolved, tok.type_expr.as_ref());
                    let hex_opt = if ty == "Color" {
                        color_expr_to_hex(&resolved)
                    } else {
                        None
                    };
                    if emit_this_file {
                        token_enums.push_str(&format!(
                            "    public static let {swift_ident}: {ty} = {lit}\n"
                        ));
                    }
                    self.token_refs.insert(
                        (file.clone(), key.clone()),
                        format!("{enum_name}.{swift_ident}"),
                    );
                    field_map.insert(key.clone(), swift_ident.clone());
                    if ns.is_none() {
                        field_map.insert(tok.name.clone(), swift_ident.clone());
                    }
                    file_fields.push((key, swift_ident, ty, lit, hex_opt));
                }
            }
            if ext_mod.is_none() {
                if emit_this_file {
                    token_enums.push_str("}\n\n");
                }
                let file_tvs = collect_doc_token_variants(doc);
                if !file_tvs.is_empty() {
                    let base_stem = enum_name.strip_suffix("Tokens").unwrap_or(&enum_name);
                    let struct_name = if base_stem == "Theme" {
                        "ThemeValues".to_string()
                    } else {
                        format!("{base_stem}Theme")
                    };
                    let env_key = swift_camel_ident(&struct_name);
                    let surface_method = if base_stem == "Theme" {
                        "paperclipSurface".to_string()
                    } else {
                        format!("{}Surface", swift_camel_ident(base_stem))
                    };
                    let var_name = format!("_pcEnv{}", sanitize_swift_type_name(base_stem));

                    if emit_this_file {
                        self.emit_swift_env_theme(
                            file,
                            &struct_name,
                            &env_key,
                            &surface_method,
                            &file_fields,
                            &field_map,
                            &file_tvs,
                            &mut token_enums,
                        );
                    }

                    self.env_themes.insert(
                        file.clone(),
                        SwiftEnvThemeInfo {
                            struct_name,
                            env_key,
                            var_name,
                            surface_method,
                            fields: field_map,
                        },
                    );
                }
            }
        }
        body.push_str(&token_enums);

        // 4. Emit named `type` declarations across imported files first, then entry file.
        let ordered_files = self.ordered_files();
        let mut seen_type_names = BTreeSet::new();
        for file in &ordered_files {
            if external_swift_module(file).is_some()
                || (!self.options.emit_imported_decls && file != &self.graph.entry)
            {
                continue;
            }
            let Some(doc) = self.graph.documents.get(file) else {
                continue;
            };
            for (_, td) in collect_doc_types(doc) {
                if !seen_type_names.insert(td.name.clone()) {
                    continue;
                }
                self.emit_type_decl(file, td, &mut body);
                self.emitted_types.push(td.name.clone());
            }
        }

        // 4b. Emit exported `public style` blocks as composable `PaperclipStylePatch` handles.
        self.in_view_body.set(false);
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
        let empty_prop_types: BTreeMap<String, (Option<TypeExpr>, String)> = BTreeMap::new();
        for file in &ordered_files {
            if external_swift_module(file).is_some()
                || (!self.options.emit_imported_decls && file != &self.graph.entry)
            {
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
                let mut flat = BTreeMap::new();
                fn collect_raw_style_decls(
                    graph: &PcGraph,
                    from_file: &str,
                    sb: &StyleBlock,
                    out: &mut BTreeMap<String, Expr>,
                    visited: &mut BTreeSet<String>,
                ) {
                    for ext in &sb.extends {
                        let key = format!("{from_file}::{}", ext.display());
                        if !visited.insert(key) {
                            continue;
                        }
                        if let Some((target_file, mixin)) = graph.resolve_style_mixin(from_file, ext)
                        {
                            collect_raw_style_decls(graph, &target_file, mixin, out, visited);
                        }
                    }
                    for decl in &sb.declarations {
                        out.insert(decl.name.clone(), decl.value.clone());
                    }
                }
                collect_raw_style_decls(self.graph, file, st, &mut flat, &mut BTreeSet::new());
                let nested_variants = self.collect_swift_nested_style_variants(
                    file,
                    st,
                    &dummy_comp,
                    &empty_prop_types,
                    false,
                );
                let base_patch =
                    self.swift_style_patch_expr(file, &dummy_comp, &flat, &empty_prop_types);
                if base_patch.is_some() || !nested_variants.is_empty() {
                    let patch_expr = attach_swift_variant_styles(base_patch, &nested_variants);
                    let ident = escape_swift_ident(&swift_camel_ident(sname));
                    style_entries.push(format!(
                        "    public static let {ident} = {patch_expr}"
                    ));
                    // If this graph has a reactive `@Environment` theme struct and this `public style`
                    // references theme tokens, also emit a theme-aware overload so Swift app code
                    // reacts live to all Light/Dark/Page/Accent/mode changes!
                    if let Some(theme_info) = self.env_themes.values().next() {
                        let mut raw_flat = BTreeMap::new();
                        let mut visited = BTreeSet::new();
                        self.collect_flattened_raw_style_block(file, st, &mut raw_flat, &mut visited);
                        let raw_decls: BTreeMap<String, Expr> = raw_flat
                            .into_iter()
                            .map(|(k, (_, e))| (k, e.clone()))
                            .collect();
                        self.in_theme_style_func.set(true);
                        let reactive_base = self.swift_style_patch_expr(
                            file,
                            &dummy_comp,
                            &raw_decls,
                            &empty_prop_types,
                        );
                        let reactive_variants = self.collect_swift_nested_style_variants(
                            file,
                            st,
                            &dummy_comp,
                            &empty_prop_types,
                            true,
                        );
                        self.in_theme_style_func.set(false);
                        if reactive_base.is_some() || !reactive_variants.is_empty() {
                            let r_expr =
                                attach_swift_variant_styles(reactive_base, &reactive_variants);
                            if r_expr.contains(&format!("{}.", theme_info.var_name)) {
                                style_entries.push(format!(
                                    "    public static func {ident}(_ {}: {}) -> PaperclipStylePatch {{\n        {r_expr}\n    }}",
                                    theme_info.var_name,
                                    theme_info.struct_name
                                ));
                            }
                        }
                    }
                }
            }
            if !style_entries.is_empty() {
                self.uses_overrides.set(true);
                let enum_name = format!(
                    "{}Styles",
                    token_enum_name_for_file(file).trim_end_matches("Tokens")
                );
                body.push_str(&format!("public enum {enum_name} {{\n"));
                for entry in style_entries {
                    body.push_str(&entry);
                    body.push('\n');
                }
                body.push_str("}\n\n");
            }
        }

        // 5. Emit components (dependencies first, then entry components).
        let mut seen_comps = BTreeSet::new();
        for file in &ordered_files {
            if external_swift_module(file).is_some()
                || (!self.options.emit_imported_decls && file != &self.graph.entry)
            {
                continue;
            }
            let Some(doc) = self.graph.documents.get(file) else {
                continue;
            };
            // Skip GPU/canvas engine targets (`dotwork/skin`, `dotwork/brushwork`, `custom/*`):
            // those are mounted via `DotworkView("...")` rather than lowered to SwiftUI `View` structs,
            // while UI targets (`any`, `swiftui`, `html`, `compose`) still lower to SwiftUI views!
            if !matches!(doc.effective_target(), "any" | "swiftui" | "html" | "compose") {
                continue;
            }
            for comp in &doc.components {
                if comp.render.is_none() || !seen_comps.insert(comp.name.clone()) {
                    continue;
                }
                self.emit_component(file, comp, &mut body);
                let swift_comp_name = sanitize_swift_type_name(&comp.name);
                let can_zero_arg_preview = comp
                    .all_props()
                    .iter()
                    .all(|(_, p)| p.optional || p.default.is_some());
                if comp.is_public && can_zero_arg_preview {
                    self.previewable_components.push(swift_comp_name);
                }
                self.emitted_components.push(comp.name.clone());
            }
        }

        let strict_errs = self.strict_errors.borrow();
        if !strict_errs.is_empty() {
            return Err(strict_errs.join("\n"));
        }

        let mut out = String::new();
        out.push_str("// Generated by paperclip-native (SwiftUI / Swift 6)\n");
        out.push_str("import SwiftUI\n");
        if self.uses_dotwork_view.get() {
            out.push_str("#if canImport(DotworkPlayer)\nimport DotworkPlayer\n#endif\n");
        }
        if self.uses_simd {
            out.push_str("import simd\n");
        }
        for ext_mod in &external_modules {
            out.push_str(&format!("import {ext_mod}\n"));
        }
        for imp_mod in self.extra_imports.borrow().iter() {
            if !external_modules.contains(imp_mod)
                && !(self.uses_dotwork_view.get() && imp_mod == "DotworkPlayer")
            {
                out.push_str(&format!("#if canImport({imp_mod})\nimport {imp_mod}\n#endif\n"));
            }
        }
        out.push('\n');
        if self.uses_overrides.get() && self.options.emit_runtime_shim {
            out.push_str(SWIFT_OVERRIDES_SHIM);
            out.push('\n');
        }
        if self.uses_provenance.get() && self.options.emit_runtime_shim {
            out.push_str(SWIFT_PROVENANCE_SHIM);
            out.push('\n');
        }
        if self.uses_glass_helper.get() && self.options.emit_runtime_shim {
            out.push_str(SWIFT_GLASS_HELPER);
            out.push('\n');
        }
        if self.uses_viewport_helper.get() && self.options.emit_runtime_shim {
            out.push_str(SWIFT_VIEWPORT_HELPER);
            out.push('\n');
        }
        out.push_str(&body);

        Ok(SwiftUiOutput {
            swift: out,
            emitted_types: self.emitted_types.clone(),
            emitted_components: self.emitted_components.clone(),
            previewable_components: self.previewable_components.clone(),
        })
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_swift_env_theme(
        &self,
        file: &str,
        struct_name: &str,
        env_key: &str,
        surface_method: &str,
        fields: &[(String, String, &'static str, String, Option<String>)],
        field_map: &BTreeMap<String, String>,
        token_variants: &[(Option<String>, &TokenVariantBlock)],
        out: &mut String,
    ) {
        out.push_str(&format!(
            "public struct {struct_name}: Equatable, Sendable {{\n"
        ));
        for (_, ident, ty, lit, _) in fields {
            out.push_str(&format!("    public var {ident}: {ty} = {lit}\n"));
        }
        // Hex color mirror map for live pure-Metal `DotworkView.role(...)` tinting
        let hex_entries: Vec<String> = fields
            .iter()
            .filter_map(|(_, ident, _, _, hex)| {
                hex.as_ref().map(|h| format!("\"{ident}\": \"{h}\""))
            })
            .collect();
        if hex_entries.is_empty() {
            out.push_str("    public var colorHexes: [String: String] = [:]\n");
        } else {
            out.push_str(&format!(
                "    public var colorHexes: [String: String] = [{}]\n",
                hex_entries.join(", ")
            ));
        }
        out.push_str("    public var resolvedColorScheme: ColorScheme = .light\n");
        out.push_str("    public var activeVariants: Set<String> = []\n");
        out.push_str("    public var resolvedViewport: CGSize? = nil\n");
        out.push_str("\n    public init() {}\n\n");
        out.push_str(&format!("    public static let `default` = {struct_name}()\n\n"));
        out.push_str(
            "    public func hex(_ token: String, fallback: String = \"#888888\") -> String {\n        colorHexes[token] ?? fallback\n    }\n\n",
        );

        let resolve_target_ident = |ns: Option<&str>, target: &RefPath| -> Option<String> {
            let joined = target.segments.join(".");
            if let Some(id) = field_map.get(&joined) {
                return Some(id.clone());
            }
            if let Some(prefix) = ns {
                let prefixed = format!("{prefix}.{joined}");
                if let Some(id) = field_map.get(&prefixed) {
                    return Some(id.clone());
                }
            }
            target
                .segments
                .last()
                .and_then(|last| field_map.get(last).cloned())
        };

        let resolve_override_rhs =
            |ns: Option<&str>, target_ty: &str, expr: &Expr| -> (String, Option<String>) {
                // If override value references another token in this same theme struct (e.g. `well: blockWell`),
                // read dynamically from `t.<other>` so contextual remapping preserves active Page Color + Light/Dark!
                match expr {
                    Expr::Reference(p) | Expr::Var(p) => {
                        if let Some(other_ident) = resolve_target_ident(ns, p) {
                            return (format!("t.{other_ident}"), Some(format!("t.colorHexes[\"{other_ident}\"]")));
                        }
                    }
                    Expr::Keyword(k) => {
                        let single = RefPath::single(k.as_str());
                        if let Some(other_ident) = resolve_target_ident(ns, &single) {
                            return (format!("t.{other_ident}"), Some(format!("t.colorHexes[\"{other_ident}\"]")));
                        }
                    }
                    _ => {}
                }
                let resolved = self.graph.resolve_expr(file, expr);
                let prim_ty = match target_ty {
                    "Color" => Some(TypeExpr::Primitive {
                        primitive: PrimitiveType::Color,
                    }),
                    "CGFloat" => Some(TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                    _ => None,
                };
                let (_, lit) = swift_token_type_and_literal(&resolved, prim_ty.as_ref());
                let hex_expr = if target_ty == "Color" {
                    color_expr_to_hex(&resolved).map(|h| format!("\"{h}\""))
                } else {
                    None
                };
                (lit, hex_expr)
            };

        let field_types: BTreeMap<&str, &str> = fields
            .iter()
            .map(|(_, ident, ty, _, _)| (ident.as_str(), *ty))
            .collect();

        // Helper closure to format a DNF variant combo condition against `(colorScheme, variants, viewport)`
        let format_tv_cond = |combos: &[Vec<RefPath>]| -> String {
            let or_parts: Vec<String> = combos
                .iter()
                .filter_map(|and_group| {
                    let and_parts: Vec<String> = and_group
                        .iter()
                        .filter_map(|rp| {
                            let name = rp.segments.last()?.as_str();
                            let mut clauses: Vec<String> = Vec::new();
                            if name == "dark" {
                                clauses.push("colorScheme == .dark".to_string());
                            } else if name == "light" {
                                clauses.push("colorScheme == .light".to_string());
                            }
                            clauses.push(format!("variants.contains(\"{}\")", escape_swift_str(name)));
                            // If this document variant declares universal viewport triggers (e.g. `viewport.width < 640px`),
                            // evaluate them automatically against `viewport: CGSize?` too!
                            if let Some((_, dv)) = self.graph.resolve_doc_variant(file, rp) {
                                let vp_or: Vec<String> = dv
                                    .triggers
                                    .iter()
                                    .filter_map(|tgroup| {
                                        let vp_and: Vec<String> = tgroup
                                            .iter()
                                            .filter_map(|atom| {
                                                let uq = paperclip::parse_universal_query_atom(atom)?;
                                                match uq {
                                                    paperclip::UniversalQuery::ViewportWidth { op, value_px } => {
                                                        Some(format!("($0.width {op} {})", format_num(value_px)))
                                                    }
                                                    paperclip::UniversalQuery::ViewportHeight { op, value_px } => {
                                                        Some(format!("($0.height {op} {})", format_num(value_px)))
                                                    }
                                                    paperclip::UniversalQuery::ViewportOrientation(o) => {
                                                        if o == "landscape" {
                                                            Some("($0.width > $0.height)".to_string())
                                                        } else {
                                                            Some("($0.height >= $0.width)".to_string())
                                                        }
                                                    }
                                                    _ => None,
                                                }
                                            })
                                            .collect();
                                        if vp_and.is_empty() {
                                            None
                                        } else {
                                            Some(vp_and.join(" && "))
                                        }
                                    })
                                    .collect();
                                if !vp_or.is_empty() {
                                    clauses.push(format!(
                                        "(viewport.map {{ {} }} ?? false)",
                                        vp_or.join(" || ")
                                    ));
                                }
                            }
                            if clauses.len() == 1 {
                                Some(clauses.remove(0))
                            } else {
                                Some(format!("({})", clauses.join(" || ")))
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
                "false".to_string()
            } else {
                or_parts.join(" || ")
            }
        };

        out.push_str(&format!(
            "    public static func resolve(colorScheme: ColorScheme = .light, variants: Set<String> = [], viewport: CGSize? = nil) -> {struct_name} {{\n        var t = {struct_name}()\n        t.resolvedColorScheme = colorScheme\n        t.activeVariants = variants\n        t.resolvedViewport = viewport\n"
        ));
        for (ns, tv) in token_variants {
            let cond = format_tv_cond(&tv.variant_combos);
            let mut stmts = Vec::new();
            for ov in &tv.overrides {
                if let Some(ident) = resolve_target_ident(ns.as_deref(), &ov.target) {
                    let ty = field_types.get(ident.as_str()).copied().unwrap_or("String");
                    let (rhs, hex_rhs) = resolve_override_rhs(ns.as_deref(), ty, &ov.value);
                    stmts.push(format!("            t.{ident} = {rhs}"));
                    if let Some(h) = hex_rhs {
                        if h.starts_with("t.colorHexes") {
                            stmts.push(format!(
                                "            if let _h = {h} {{ t.colorHexes[\"{ident}\"] = _h }}"
                            ));
                        } else {
                            stmts.push(format!("            t.colorHexes[\"{ident}\"] = {h}"));
                        }
                    }
                }
            }
            if !stmts.is_empty() {
                out.push_str(&format!("        if {cond} {{\n"));
                for s in stmts {
                    out.push_str(&s);
                    out.push('\n');
                }
                out.push_str("        }\n");
            }
        }
        out.push_str("        return t\n    }\n\n");

        // `withModes(_ modes: [String])` & `withSurface(_ surface: String)` preserve ALL parent
        // Page Color + Accent + Viewport + ColorScheme state while layering contextual subtree modes
        // (e.g. `mode: t.block` or `mode: [t.dark, t.block]` on a Light Sage page -> Dark Sage + Block)!
        out.push_str(&format!(
            "    public func withSurface(_ surface: String) -> {struct_name} {{\n        withModes([surface])\n    }}\n\n"
        ));
        out.push_str(&format!(
            "    public func withModes(_ modes: [String]) -> {struct_name} {{\n        var merged = self.activeVariants\n        var scheme = self.resolvedColorScheme\n        for m in modes {{\n            if m == \"dark\" {{\n                scheme = .dark\n                merged.remove(\"light\")\n            }} else if m == \"light\" {{\n                scheme = .light\n                merged.remove(\"dark\")\n            }} else {{\n                merged.insert(m)\n            }}\n        }}\n        return Self.resolve(colorScheme: scheme, variants: merged, viewport: self.resolvedViewport)\n    }}\n}}\n\n"
        ));

        out.push_str(&format!(
            "private struct _{struct_name}Key: EnvironmentKey {{\n    static let defaultValue: {struct_name} = .default\n}}\n\n"
        ));
        out.push_str(&format!(
            "public extension EnvironmentValues {{\n    var {env_key}: {struct_name} {{\n        get {{ self[_{struct_name}Key.self] }}\n        set {{ self[_{struct_name}Key.self] = newValue }}\n    }}\n}}\n\n"
        ));
        out.push_str(&format!(
            "private struct _{struct_name}SurfaceModifier: ViewModifier {{\n    let modes: [String]\n    @Environment(\\.{env_key}) private var current\n    func body(content: Content) -> some View {{\n        content.environment(\\.{env_key}, current.withModes(modes))\n    }}\n}}\n\n"
        ));
        out.push_str(&format!(
            "public extension View {{\n    func {surface_method}(_ surface: String) -> some View {{\n        modifier(_{struct_name}SurfaceModifier(modes: [surface]))\n    }}\n    func {surface_method}(_ modes: [String]) -> some View {{\n        modifier(_{struct_name}SurfaceModifier(modes: modes))\n    }}\n    func {env_key}(colorScheme: ColorScheme, variants: Set<String> = [], viewport: CGSize? = nil) -> some View {{\n        environment(\\.{env_key}, {struct_name}.resolve(colorScheme: colorScheme, variants: variants, viewport: viewport))\n    }}\n}}\n\n"
        ));
    }

    pub(super) fn emit_type_decl(&self, file: &str, td: &TypeDecl, out: &mut String) {
        if crate::type_expr_contains_slot(&td.ty) {
            return;
        }
        let vis = if td.is_public { "public " } else { "" };
        let name = sanitize_swift_type_name(&td.name);

        match &td.ty {
            TypeExpr::Record { fields } => {
                let arm_disc = self.union_arms.get(&(file.to_string(), td.name.clone()));

                out.push_str(&format!("{vis}struct {name}: Equatable, Sendable {{\n"));

                // Emit nested enums for any inline string-literal union fields
                let mut nested_enum_names: BTreeMap<String, String> = BTreeMap::new();
                for f in fields {
                    if let Some(arm) = arm_disc {
                        if f.name == arm.discriminator {
                            continue;
                        }
                    }
                    if let Some(opts) = literal_union_strings(&f.ty) {
                        let enum_name = pascal_case(&f.name);
                        nested_enum_names.insert(f.name.clone(), enum_name.clone());
                        out.push_str(&format!(
                            "    {vis}enum {enum_name}: String, CaseIterable, Equatable, Sendable {{\n"
                        ));
                        for opt in opts {
                            out.push_str(&format!(
                                "        case {} = \"{}\"\n",
                                swift_case_ident(&opt),
                                escape_swift_str(&opt)
                            ));
                        }
                        out.push_str("    }\n\n");
                    }
                }

                // Stored properties
                let mut init_params: Vec<String> = Vec::new();
                let mut init_assigns: Vec<String> = Vec::new();
                for f in fields {
                    if let Some(arm) = arm_disc {
                        if f.name == arm.discriminator {
                            out.push_str(&format!(
                                "    {vis}var {}: String {{ \"{}\" }}\n",
                                escape_swift_ident(&arm.discriminator),
                                escape_swift_str(&arm.tag)
                            ));
                            continue;
                        }
                    }
                    let fname = escape_swift_ident(&f.name);
                    let fty = if let Some(en) = nested_enum_names.get(&f.name) {
                        if f.optional {
                            format!("{en}?")
                        } else {
                            en.clone()
                        }
                    } else {
                        let base = self.swift_type_for_expr(&f.ty);
                        if f.optional && !base.ends_with('?') {
                            format!("{base}?")
                        } else {
                            base
                        }
                    };
                    out.push_str(&format!("    {vis}var {fname}: {fty}\n"));
                    let param_def = if f.optional { " = nil" } else { "" };
                    init_params.push(format!("{fname}: {fty}{param_def}"));
                    init_assigns.push(format!("        self.{fname} = {fname}"));
                }

                out.push_str(&format!(
                    "\n    {vis}init({}) {{\n{}\n    }}\n",
                    init_params.join(", "),
                    init_assigns.join("\n")
                ));
                out.push_str("}\n\n");
            }

            TypeExpr::Union { variants } => {
                if let Some(du) = extract_discriminated_union(self.graph, file, variants) {
                    out.push_str(&format!("{vis}enum {name}: Equatable, Sendable {{\n"));
                    let mut arm_payloads: Vec<(String, String, String, Vec<TypeField>)> =
                        Vec::new();
                    for (idx, (tag, arm_file, arm_fields)) in du.branches.iter().enumerate() {
                        let case_name = swift_case_ident(tag);
                        let payload_ty = match variants.get(idx) {
                            Some(TypeExpr::Named { path }) => {
                                sanitize_swift_type_name(path.segments.last().map(String::as_str).unwrap_or(tag))
                            }
                            _ => format!("{name}{}", pascal_case(tag)),
                        };
                        out.push_str(&format!("    case {case_name}({payload_ty})\n"));
                        arm_payloads.push((
                            tag.clone(),
                            case_name,
                            arm_file.clone(),
                            arm_fields.clone(),
                        ));
                    }

                    // Computed discriminator accessor (`var display: String`)
                    let disc_ident = escape_swift_ident(&du.discriminator);
                    out.push_str(&format!(
                        "\n    {vis}var {disc_ident}: String {{\n        switch self {{\n"
                    ));
                    for (tag, case_name, _, _) in &arm_payloads {
                        out.push_str(&format!(
                            "        case .{case_name}: return \"{}\"\n",
                            escape_swift_str(tag)
                        ));
                    }
                    out.push_str("        }\n    }\n");

                    // Computed accessors for shared fields present with the same type on ALL arms (e.g. `gap: CGFloat`)!
                    if let Some((_, _, _, first_fields)) = arm_payloads.first() {
                        for f in first_fields {
                            if f.name == du.discriminator {
                                continue;
                            }
                            let fty = self.swift_type_for_expr(&f.ty);
                            let all_have = arm_payloads.iter().all(|(_, _, _, afields)| {
                                afields.iter().any(|cand| {
                                    cand.name == f.name
                                        && cand.optional == f.optional
                                        && self.swift_type_for_expr(&cand.ty) == fty
                                })
                            });
                            if all_have {
                                let fname = escape_swift_ident(&f.name);
                                let ret_ty = if f.optional && !fty.ends_with('?') {
                                    format!("{fty}?")
                                } else {
                                    fty
                                };
                                out.push_str(&format!(
                                    "\n    {vis}var {fname}: {ret_ty} {{\n        switch self {{\n"
                                ));
                                for (_, case_name, _, _) in &arm_payloads {
                                    out.push_str(&format!(
                                        "        case .{case_name}(let v): return v.{fname}\n"
                                    ));
                                }
                                out.push_str("        }\n    }\n");
                            }
                        }
                    }

                    out.push_str("}\n\n");
                } else if is_literal_union(variants) {
                    out.push_str(&format!(
                        "{vis}enum {name}: String, CaseIterable, Equatable, Sendable {{\n"
                    ));
                    for v in variants {
                        if let TypeExpr::Literal {
                            value: TypeLiteral::Str(s),
                        } = v
                        {
                            out.push_str(&format!(
                                "    case {} = \"{}\"\n",
                                swift_case_ident(s),
                                escape_swift_str(s)
                            ));
                        }
                    }
                    out.push_str("}\n\n");
                } else {
                    out.push_str(&format!(
                        "{vis}typealias {name} = {}\n\n",
                        self.swift_type_for_expr(&td.ty)
                    ));
                }
            }

            _ => {
                out.push_str(&format!(
                    "{vis}typealias {name} = {}\n\n",
                    self.swift_type_for_expr(&td.ty)
                ));
            }
        }
    }

    pub(super) fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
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
    pub(super) fn emit_child_view(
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_element_view(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        override_surface: &SwiftOverrideSurface,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);

        // Component instantiation (`SmartCard(...)` or cross-target `DotworkView` mount)?
        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            // Cross-target engine mount (`platform-adapter` native binding OR `portable-gpu` Metal `DotworkView`)
            if let Some(target_doc) = self.graph.documents.get(&target_file) {
                let child_target = target_doc.effective_target();
                if !matches!(child_target, "any" | "swiftui" | "html" | "compose") {
                    if let Some(binding) = self.options.platform_bindings.get(child_target) {
                        if let Some(ref imp) = binding.import {
                            self.require_swift_import(imp);
                        }
                        let view_name = binding
                            .view
                            .as_deref()
                            .filter(|v| crate::is_valid_native_type_ident(v))
                            .map(|v| v.trim().to_string())
                            .unwrap_or_else(|| sanitize_swift_type_name(&target_comp.name));
                        let mut raw_args: Vec<(String, String)> = Vec::new();
                        if let Some(asset_arg) = binding
                            .asset_arg
                            .as_deref()
                            .filter(|a| crate::is_valid_native_type_ident(a))
                        {
                            let explicit_asset = el.args.iter().any(|(k, _)| k == asset_arg);
                            if !explicit_asset {
                                let bundle_stem = std::path::Path::new(&target_file)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(&target_comp.name);
                                let safe_stem = escape_swift_str(bundle_stem);
                                raw_args.push((
                                    asset_arg.to_string(),
                                    format!("\"{safe_stem}\""),
                                ));
                            }
                        }
                        for (k, v) in &el.args {
                            if matches!(k.as_str(), "id" | "class" | "className" | "mode") {
                                continue;
                            }
                            let val = self.swift_prop_or_expr(file, comp, v, None);
                            raw_args.push((k.clone(), val));
                        }
                        let mut bind_args = Vec::with_capacity(raw_args.len());
                        if !binding.arg_order.is_empty() {
                            let mut used = vec![false; raw_args.len()];
                            for ordered_key in &binding.arg_order {
                                for (idx, (k, val)) in raw_args.iter().enumerate() {
                                    if !used[idx] && k == ordered_key {
                                        bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                                        used[idx] = true;
                                    }
                                }
                            }
                            for (idx, (k, val)) in raw_args.iter().enumerate() {
                                if !used[idx] {
                                    bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                                }
                            }
                        } else {
                            for (k, val) in &raw_args {
                                bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                            }
                        }
                        if el.children.is_empty() {
                            out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                        } else {
                            out.push_str(&format!(
                                "{pad}{view_name}({}) {{\n",
                                bind_args.join(", ")
                            ));
                            for c in &el.children {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
                        }
                        self.emit_style_modifiers(
                            StyleModifierTarget {
                                file,
                                comp,
                                el,
                                indent,
                                prop_types,
                                override_surface,
                            },
                            out,
                        );
                        self.emit_node_tracking(file, &el.id, false, indent, out);
                        out.push('\n');
                        return;
                    }
                    self.uses_dotwork_view.set(true);
                    let bundle_stem = std::path::Path::new(&target_file)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&target_comp.name);
                    let safe_stem = escape_swift_str(bundle_stem);
                    out.push_str(&format!("{pad}DotworkView(\"{safe_stem}\")"));
                    for (k, v) in &el.args {
                        if matches!(k.as_str(), "id" | "class" | "className" | "mode") {
                            continue;
                        }
                        let safe_k = escape_swift_str(k);
                        match k.as_str() {
                            "playing" => {
                                let p_expr = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.playing({p_expr})"));
                            }
                            "calm" => {
                                let c_expr = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.calm({c_expr})"));
                            }
                            "scene" => {
                                let sc = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.scene({sc})"));
                            }
                            "fallback" => {
                                let fb = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.fallback({fb})"));
                            }
                            "storyboard" => {
                                let dv = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.driver(\"storyboard\", {dv})"));
                            }
                            other if other.ends_with("Role") && other.len() > 4 => {
                                let role_name = escape_swift_str(&other[..other.len() - 4]);
                                let color_or_hex = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.role(\"{role_name}\", {color_or_hex})"));
                            }
                            other
                                if other.starts_with("driver")
                                    && other.len() > 6
                                    && other.as_bytes()[6].is_ascii_uppercase() =>
                            {
                                let rest = &other[6..];
                                let mut chars = rest.chars();
                                let driver_name = match chars.next() {
                                    Some(first) => format!("{}{}", first.to_ascii_lowercase(), chars.as_str()),
                                    None => rest.to_string(),
                                };
                                let safe_driver = escape_swift_str(&driver_name);
                                let dv = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.driver(\"{safe_driver}\", {dv})"));
                            }
                            _ => match v {
                                Expr::Bool(b) => {
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {b})"));
                                }
                                Expr::Number(n) => {
                                    let num_s = if n.fract() == 0.0 {
                                        format!("{n:.1}")
                                    } else {
                                        format!("{n}")
                                    };
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {num_s})"));
                                }
                                Expr::Str(s) => {
                                    let safe_v = escape_swift_str(s);
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", \"{safe_v}\")"));
                                }
                                other => {
                                    let val = self.swift_prop_or_expr(file, comp, other, None);
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {val})"));
                                }
                            },
                        }
                    }
                    self.emit_style_modifiers(
                        StyleModifierTarget {
                            file,
                            comp,
                            el,
                            indent,
                            prop_types,
                            override_surface,
                        },
                        out,
                    );
                    self.emit_node_tracking(file, &el.id, false, indent, out);
                    out.push('\n');
                    return;
                }
            }
            if target_comp.render.is_none() {
                if let Some(sc) = self.extract_swift_script(&target_file, target_comp) {
                    for imp in &sc.imports {
                        self.require_swift_import(imp);
                    }
                    let view_name = sc
                        .controller
                        .as_deref()
                        .filter(|v| crate::is_valid_native_type_ident(v))
                        .map(|v| v.trim().to_string())
                        .unwrap_or_else(|| sanitize_swift_type_name(&target_comp.name));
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
                    let mut bind_args: Vec<String> = Vec::new();
                    let mut used_arg_keys = BTreeSet::new();
                    for (pname, pty) in &target_prop_order {
                        if let Some((_, v)) = el.args.iter().find(|(k, _)| k == pname) {
                            let arg_val = self.swift_prop_or_expr(file, comp, v, pty.as_ref());
                            bind_args.push(format!("{}: {arg_val}", escape_swift_ident(pname)));
                            used_arg_keys.insert(pname.clone());
                        }
                    }
                    for (k, v) in &el.args {
                        if used_arg_keys.contains(k)
                            || matches!(k.as_str(), "id" | "class" | "className" | "mode")
                        {
                            continue;
                        }
                        let arg_val = self.swift_prop_or_expr(file, comp, v, None);
                        bind_args.push(format!("{}: {arg_val}", escape_swift_ident(k)));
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

                    if default_children.is_empty() && named_slots.is_empty() {
                        out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                    } else {
                        out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                        if !default_children.is_empty() {
                            out.push_str(" {\n");
                            for c in default_children {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
                        }
                        for (idx, (sname, schildren)) in named_slots.into_iter().enumerate() {
                            if idx == 0 && !out.ends_with('}') {
                                out.push_str(" {\n");
                            } else {
                                out.push_str(&format!(" {}: {{\n", escape_swift_ident(&sname)));
                            }
                            for c in schildren {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
                        }
                    }
                    self.emit_style_modifiers(
                        StyleModifierTarget {
                            file,
                            comp,
                            el,
                            indent,
                            prop_types,
                            override_surface,
                        },
                        out,
                    );
                    self.emit_node_tracking(file, &el.id, false, indent, out);
                    out.push('\n');
                    return;
                }
            }
            let target_name = sanitize_swift_type_name(&target_comp.name);
            let target_props: BTreeMap<String, Option<TypeExpr>> = target_comp
                .all_props()
                .into_iter()
                .map(|(_, p)| (p.name.clone(), p.type_expr.clone()))
                .collect();
            let mut call_args: Vec<String> = Vec::new();
            for (k, v) in &el.args {
                if let Some(pty) = target_props.get(k) {
                    let arg_val = self.swift_prop_or_expr(file, comp, v, pty.as_ref());
                    call_args.push(format!("{}: {arg_val}", escape_swift_ident(k)));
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
                                    Some(escape_swift_ident(name))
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
                                    Some(escape_swift_ident(&r.segments[0]))
                                }
                                _ => None,
                            };
                            if let Some(ident) = forwarded_ident {
                                call_args.push(format!("{}: {ident}", escape_swift_ident(k)));
                            } else {
                                let b = match v {
                                    Expr::Bool(b) => *b,
                                    _ => true,
                                };
                                call_args.push(format!("{}: {b}", escape_swift_ident(k)));
                            }
                        }
                        VariantKind::Exclusive { .. } => {
                            if let Some(s) = v.as_str_like() {
                                call_args.push(format!(
                                    "{}: .{}",
                                    escape_swift_ident(k),
                                    swift_case_ident(s)
                                ));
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
                    call_args.push(format!("{child_param}: {parent_param}"));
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
                    self.swift_overrides_expr(
                        file,
                        &target_file,
                        target_comp,
                        &resolved_ov,
                        prop_types,
                    )
                } else {
                    None
                };
                let forwarded_field = override_surface
                    .component_parts
                    .get(&el.id)
                    .map(|(f, _)| escape_swift_ident(f));
                match (static_ov, forwarded_field) {
                    (Some(st), Some(fwd)) => {
                        call_args.push(format!("overrides: ({st}).merged(with: overrides.{fwd})"));
                    }
                    (Some(st), None) => {
                        call_args.push(format!("overrides: {st}"));
                    }
                    (None, Some(fwd)) => {
                        call_args.push(format!("overrides: overrides.{fwd} ?? .init()"));
                    }
                    (None, None) => {}
                }
            }
            out.push_str(&format!("{pad}{target_name}({})", call_args.join(", ")));
            self.emit_node_tracking(file, &el.id, true, indent, out);
            out.push('\n');
            return;
        }

        // Native SwiftUI leaf primitives (`Spacer`, `Divider`, `Image`, shapes, `ProgressView`)
        match el.tag.as_str() {
            "Spacer" => {
                if let Some((_, v)) = el.args.iter().find(|(k, _)| k == "minLength") {
                    let expr = self.swift_expr_for_type(
                        file,
                        v,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                    out.push_str(&format!("{pad}Spacer(minLength: {expr})\n"));
                } else {
                    out.push_str(&format!("{pad}Spacer()\n"));
                }
                return;
            }
            "Divider" => {
                out.push_str(&format!("{pad}Divider()"));
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Image" => {
                let sym_or_prop = |v: &Expr| -> String {
                    match v {
                        Expr::Keyword(name)
                            if comp.all_props().iter().any(|(_, p)| p.name == *name) =>
                        {
                            escape_swift_ident(name)
                        }
                        Expr::Reference(r)
                            if r.segments.len() == 1
                                && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
                        {
                            escape_swift_ident(&r.segments[0])
                        }
                        other => self.swift_expr_for_type(file, other, None),
                    }
                };
                if let Some((_, v)) = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemName" || k == "icon" || k == "symbol")
                {
                    let sym = sym_or_prop(v);
                    out.push_str(&format!("{pad}Image(systemName: {sym})"));
                } else if let Some((_, v)) = el.args.iter().find(|(k, _)| k == "name" || k == "src") {
                    let img = sym_or_prop(v);
                    out.push_str(&format!("{pad}Image({img})"));
                } else {
                    out.push_str(&format!("{pad}Image(systemName: \"sparkles\")"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "RoundedRectangle" => {
                let r = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "cornerRadius" || k == "radius")
                    .map(|(_, v)| {
                        self.swift_expr_for_type(
                            file,
                            v,
                            Some(&TypeExpr::Primitive {
                                primitive: PrimitiveType::Length,
                            }),
                        )
                    })
                    .unwrap_or_else(|| "12".to_string());
                let shape_ctor = format!("RoundedRectangle(cornerRadius: {r}, style: .continuous)");
                if let Some(fill_s) = self.swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["background", "backgroundColor", "fill"],
                    PrimitiveType::Color,
                    "Color.accentColor",
                    prop_types,
                ) {
                    out.push_str(&format!("{pad}{shape_ctor}\n{pad}.fill({fill_s})"));
                } else {
                    out.push_str(&format!("{pad}{shape_ctor}"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Circle" | "Capsule" | "Rectangle" => {
                let shape_ctor = format!("{}()", el.tag);
                if let Some(fill_s) = self.swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["background", "backgroundColor", "fill"],
                    PrimitiveType::Color,
                    "Color.accentColor",
                    prop_types,
                ) {
                    out.push_str(&format!("{pad}{shape_ctor}\n{pad}.fill({fill_s})"));
                } else {
                    out.push_str(&format!("{pad}{shape_ctor}"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Label" => {
                let title = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "title" || k == "label" || k == "text")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Label\"".to_string());
                let icon = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemImage" || k == "systemName" || k == "icon")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"sparkles\"".to_string());
                out.push_str(&format!("{pad}Label({title}, systemImage: {icon})"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "AsyncImage" => {
                let url = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "url" || k == "src")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                out.push_str(&format!("{pad}AsyncImage(url: URL(string: {url}))"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "TextField" | "SecureField" => {
                let is_secure = el.tag == "SecureField";
                let ctor = if is_secure { "SecureField" } else { "TextField" };
                let placeholder = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "placeholder" || k == "prompt" || k == "label")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| if is_secure { "\"Password\"" } else { "\"Search\"" }.to_string());
                let text_val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let (binding_param, submit_param) = {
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
                    .map(|s| format!("on{}", sanitize_swift_type_name(&s.target)))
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
                        (format!("on{}", sanitize_swift_type_name(&s.target)), has_params)
                    })
                    .collect();
                let sig_disabled: Vec<String> = {
                    let mut d = Vec::new();
                    for s in &el.signals {
                        let name = format!("{}Disabled", escape_swift_ident(&s.target));
                        if !d.contains(&name) {
                            d.push(name);
                        }
                    }
                    d
                };
                if !sig_inputs.is_empty() {
                    let calls: Vec<String> = sig_inputs.iter().map(|cb| format!("{cb}?($0)")).collect();
                    out.push_str(&format!(
                        "{pad}{ctor}({placeholder}, text: Binding(get: {{ {text_val} }}, set: {{ {} }}))",
                        calls.join("; ")
                    ));
                } else if let Some(bind) = binding_param {
                    out.push_str(&format!(
                        "{pad}{ctor}({placeholder}, text: {bind} ?? .constant({text_val}))"
                    ));
                } else {
                    out.push_str(&format!("{pad}{ctor}({placeholder}, text: .constant({text_val}))"));
                }
                if let Some((_, submit)) = el.args.iter().find(|(k, _)| k == "submitLabel") {
                    if let Some(s) = submit.as_str_like() {
                        out.push_str(&format!("\n{pad}.submitLabel(.{})", swift_case_ident(s)));
                    }
                }
                if !sig_commits.is_empty() {
                    let calls: Vec<String> = sig_commits
                        .iter()
                        .map(|(cb, has_p)| if *has_p { format!("{cb}?({text_val})") } else { format!("{cb}?()") })
                        .collect();
                    out.push_str(&format!("\n{pad}.onSubmit {{ {} }}", calls.join("; ")));
                } else if let Some(on_sub) = submit_param {
                    out.push_str(&format!("\n{pad}.onSubmit {{ {on_sub}?() }}"));
                }
                if !sig_disabled.is_empty() {
                    out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "TextEditor" => {
                let text_val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                if let Some(bind) = binding_param {
                    out.push_str(&format!(
                        "{pad}TextEditor(text: {bind} ?? .constant({text_val}))"
                    ));
                } else {
                    out.push_str(&format!("{pad}TextEditor(text: .constant({text_val}))"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Stepper" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Count\"".to_string());
                let val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let value_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant(Int({val}))")
                } else {
                    format!(".constant(Int({val}))")
                };
                let min_v = el.args.iter().find(|(k, _)| k == "min").and_then(|(_, v)| v.as_f64());
                let max_v = el.args.iter().find(|(k, _)| k == "max").and_then(|(_, v)| v.as_f64());
                let step_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|s| s.round() as i64)
                    .filter(|s| *s > 0);
                match (min_v, max_v, step_v) {
                    (Some(lo), Some(hi), Some(st)) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, in: {}...{}, step: {st})",
                            lo.round() as i64,
                            hi.round() as i64
                        ));
                    }
                    (Some(lo), Some(hi), None) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, in: {}...{})",
                            lo.round() as i64,
                            hi.round() as i64
                        ));
                    }
                    (_, _, Some(st)) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, step: {st})"
                        ));
                    }
                    _ => {
                        out.push_str(&format!("{pad}Stepper({label}, value: {value_binding})"));
                    }
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Toggle" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Toggle\"".to_string());
                let is_on = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "isOn" || k == "checked" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Bool })))
                    .unwrap_or_else(|| "false".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                if let Some(bind) = binding_param {
                    out.push_str(&format!("{pad}Toggle({label}, isOn: {bind} ?? .constant({is_on}))"));
                } else {
                    out.push_str(&format!("{pad}Toggle({label}, isOn: .constant({is_on}))"));
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Slider" => {
                let val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0.5".to_string());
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
                let step_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .filter(|s| *s > 0.0);
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let value_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant(Double({val}))")
                } else {
                    format!(".constant(Double({val}))")
                };
                if let Some(st) = step_v {
                    out.push_str(&format!(
                        "{pad}Slider(value: {value_binding}, in: {}...{}, step: {})",
                        format_swift_float(min_v),
                        format_swift_float(max_v),
                        format_swift_float(st)
                    ));
                } else {
                    out.push_str(&format!(
                        "{pad}Slider(value: {value_binding}, in: {}...{})",
                        format_swift_float(min_v),
                        format_swift_float(max_v)
                    ));
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Button" => {
                let role_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "role")
                    .and_then(|(_, v)| v.as_str_like())
                    .map(|r| format!("role: .{}, ", swift_case_ident(r)))
                    .unwrap_or_default();
                let sig_presses: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                    .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                    .collect();
                let sig_disabled: Vec<String> = {
                    let mut d = Vec::new();
                    for s in &el.signals {
                        let name = format!("{}Disabled", escape_swift_ident(&s.target));
                        if !d.contains(&name) {
                            d.push(name);
                        }
                    }
                    d
                };
                let action_body = if !sig_presses.is_empty() {
                    format!("{{ {} }}", sig_presses.join("; "))
                } else {
                    self.current_interactions
                        .borrow()
                        .element_primary
                        .get(&el.id)
                        .map(|act| format!("{{ {act}?() }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                if el.children.is_empty() {
                    let lbl = el
                        .args
                        .iter()
                        .find(|(k, _)| k == "label" || k == "title")
                        .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                        .unwrap_or_else(|| "\"Button\"".to_string());
                    out.push_str(&format!("{pad}Button({lbl}, {role_arg}action: {action_body})"));
                } else {
                    out.push_str(&format!("{pad}Button({role_arg}action: {action_body}) {{\n"));
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                    out.push_str(&format!("{pad}}}"));
                }
                if let Some((_, bs)) = el.args.iter().find(|(k, _)| k == "buttonStyle") {
                    if let Some(s) = bs.as_str_like() {
                        let style_s = match s.trim() {
                            "borderedProminent" | "prominent" | "primary" => ".borderedProminent",
                            "bordered" | "secondary" => ".bordered",
                            "borderless" => ".borderless",
                            _ => ".plain",
                        };
                        out.push_str(&format!("\n{pad}.buttonStyle({style_s})"));
                    }
                }
                if let Some((_, cs)) = el.args.iter().find(|(k, _)| k == "controlSize") {
                    if let Some(s) = cs.as_str_like() {
                        out.push_str(&format!("\n{pad}.controlSize(.{})", swift_case_ident(s)));
                    }
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                if !sig_disabled.is_empty() {
                    out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Picker" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Select\"".to_string());
                let sel = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "selection" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"0\"".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let sel_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant({sel})")
                } else {
                    format!(".constant({sel})")
                };
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                out.push_str(&format!("{pad}Picker({label}, selection: {sel_binding}) {{\n"));
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}    Text({sel}).tag({sel})\n"));
                } else {
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                }
                out.push_str(&format!("{pad}}}"));
                if let Some((_, ps)) = el.args.iter().find(|(k, _)| k == "pickerStyle") {
                    if let Some(s) = ps.as_str_like() {
                        let style_s = match s.trim() {
                            "segmented" => ".segmented",
                            "inline" => ".inline",
                            _ => ".menu",
                        };
                        out.push_str(&format!("\n{pad}.pickerStyle({style_s})"));
                    }
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "Text" if el.args.iter().any(|(k, _)| k == "tag")
                && el.children.len() == 1
                && matches!(el.children[0], ChildNode::Text { .. }) =>
            {
                if let ChildNode::Text { value, .. } = &el.children[0] {
                    let txt = self.swift_prop_or_expr(file, comp, value, None);
                    out.push_str(&format!("{pad}Text({txt})"));
                    if let Some((_, tag_v)) = el.args.iter().find(|(k, _)| k == "tag") {
                        let tg = self.swift_prop_or_expr(file, comp, tag_v, None);
                        out.push_str(&format!("\n{pad}.tag({tg})"));
                    }
                    self.emit_style_modifiers(
                        StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                        out,
                    );
                    self.emit_node_tracking(file, &el.id, false, indent, out);
                    out.push('\n');
                    return;
                }
            }
            "Menu" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Options\"".to_string());
                let icon_opt = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemImage" || k == "systemName" || k == "icon")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None));
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                if let Some(icon) = icon_opt {
                    out.push_str(&format!("{pad}Menu({label}, systemImage: {icon}) {{\n"));
                } else {
                    out.push_str(&format!("{pad}Menu({label}) {{\n"));
                }
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}    EmptyView()\n"));
                } else {
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                }
                out.push_str(&format!("{pad}}}"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "DotworkView" => {
                self.uses_dotwork_view.set(true);
                let bundle = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "bundle" || k == "bundleName" || k == "name")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"agent-thinking\"".to_string());
                out.push_str(&format!("{pad}DotworkView({bundle})"));
                // Support direct reactive theme color tokens (`accentRole: t.accent`) -> `_pcEnvTheme.hex("accent")`
                // as well as explicit hex string props (`accentRole: accentHex`).
                let resolve_role_hex = |v: &Expr| -> String {
                    if let Expr::Var(path) | Expr::Reference(path) = v {
                        if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                            let tail_key = if path.segments.len() >= 3 {
                                path.segments[1..].join(".")
                            } else {
                                path.segments.join(".")
                            };
                            let last_key = path
                                .segments
                                .last()
                                .cloned()
                                .unwrap_or_else(|| tok.name.clone());
                            if let Some(env_info) = self.env_themes.get(&tok_file) {
                                if let Some(field) = env_info
                                    .fields
                                    .get(&tail_key)
                                    .or_else(|| env_info.fields.get(&last_key))
                                    .or_else(|| env_info.fields.get(&tok.name))
                                {
                                    return format!("{}.hex(\"{field}\")", env_info.var_name);
                                }
                            }
                            let resolved = self.graph.resolve_expr(file, v);
                            if let Some(hex) = color_expr_to_hex(&resolved) {
                                return format!("\"{hex}\"");
                            }
                        }
                    }
                    self.swift_prop_or_expr(file, comp, v, None)
                };
                if let Some((_, accent)) = el.args.iter().find(|(k, _)| k == "accentRole") {
                    let a_s = resolve_role_hex(accent);
                    out.push_str(&format!("\n{pad}.role(\"accent\", {a_s})"));
                }
                if let Some((_, ground)) = el.args.iter().find(|(k, _)| k == "groundRole") {
                    let g_s = resolve_role_hex(ground);
                    out.push_str(&format!("\n{pad}.role(\"ground\", {g_s})"));
                }
                if let Some((_, scene)) = el.args.iter().find(|(k, _)| k == "scene") {
                    let sc = self.swift_prop_or_expr(file, comp, scene, None);
                    out.push_str(&format!("\n{pad}.scene({sc})"));
                }
                if let Some((_, calm)) = el.args.iter().find(|(k, _)| k == "calm") {
                    let c_expr = self.swift_prop_or_expr(file, comp, calm, None);
                    out.push_str(&format!("\n{pad}.calm({c_expr})"));
                } else {
                    out.push_str(&format!("\n{pad}.calm(_pcReduceMotion)"));
                }
                if let Some((_, fallback)) = el.args.iter().find(|(k, _)| k == "fallback") {
                    let fb = self.swift_prop_or_expr(file, comp, fallback, None);
                    out.push_str(&format!("\n{pad}.fallback({fb})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            "ProgressView" => {
                let num_or_prop = |v: &Expr| -> String {
                    match v {
                        Expr::Keyword(name)
                            if comp.all_props().iter().any(|(_, p)| p.name == *name) =>
                        {
                            escape_swift_ident(name)
                        }
                        Expr::Reference(r)
                            if r.segments.len() == 1
                                && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
                        {
                            escape_swift_ident(&r.segments[0])
                        }
                        other => self.swift_expr_for_type(file, other, None),
                    }
                };
                let val_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| num_or_prop(v));
                let tot_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "total")
                    .map(|(_, v)| num_or_prop(v));
                match (val_arg, tot_arg) {
                    (Some(v), Some(t)) => {
                        out.push_str(&format!("{pad}ProgressView(value: Double({v}), total: Double({t}))"));
                    }
                    (Some(v), None) => {
                        out.push_str(&format!("{pad}ProgressView(value: Double({v}))"));
                    }
                    _ => out.push_str(&format!("{pad}ProgressView()")),
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return;
            }
            _ => {}
        }

        // Check if this element switches on a discriminated union prop via derived variant styles!
        let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
        if let Some((union_prop, disc_info)) = self.find_union_switch_for_element(file, comp, el) {
            let prop_ident = escape_swift_ident(&union_prop);
            out.push_str(&format!("{pad}switch {prop_ident} {{\n"));
            for (tag, _, _) in &disc_info.branches {
                let case_name = swift_case_ident(tag);
                out.push_str(&format!("{pad}case .{case_name}(let _{prop_ident}):\n"));
                let is_grid = tag == "grid";
                if is_grid {
                    out.push_str(&format!(
                        "{pad}    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: _{prop_ident}.gap), count: max(1, _{prop_ident}.columns)), spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 2,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}    }}\n"));
                } else {
                    out.push_str(&format!(
                        "{pad}    Group {{\n{pad}        if _{prop_ident}.direction == .row {{\n{pad}            HStack(spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 4,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!(
                        "{pad}            }}\n{pad}        }} else {{\n{pad}            VStack(alignment: .leading, spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 4,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}            }}\n{pad}        }}\n{pad}    }}\n"));
                }
            }
            out.push_str(&format!("{pad}}}\n"));
            return;
        }

        // Determine container view from style `display` + `flexDirection` (or native SwiftUI tag)
        let base_decls = self.collect_flattened_base_decls(file, el);
        let mut is_passthrough_view = false;
        let container = match el.tag.as_str() {
            "VStack"
            | "HStack"
            | "ZStack"
            | "LazyVStack"
            | "LazyHStack"
            | "LazyVGrid"
            | "LazyHGrid"
            | "Group"
            | "ScrollView"
            | "NavigationStack"
            | "NavigationSplitView"
            | "NavigationLink"
            | "TabView"
            | "List"
            | "Section"
            | "Form"
            | "Grid"
            | "GridRow"
            | "DisclosureGroup"
            | "ViewThatFits" => el.tag.as_str(),
            _ => {
                let is_strict = self.options.strict_native
                    || self
                        .graph
                        .documents
                        .get(file)
                        .is_some_and(|d| d.effective_target() == "swiftui");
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
                        "{}:{}: Raw HTML element `<{}>` cannot be silently translated into fake native SwiftUI inside `{}` (zero fake-native fallback policy). Author a native SwiftUI view (`VStack`, `HStack`, `Button`, `List`, etc.) or implement a shared Layer 2 `contract`.",
                        file, el.span.line, el.tag, comp.name
                    ));
                    return;
                }
                // Pass through PascalCase SwiftUI / companion views (`DatePicker`, `Chart`, `Map`,
                // custom `PencilCanvas`) instead of silently downgrading them to `VStack`.
                if el.tag != "Text"
                    && el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                {
                    is_passthrough_view = true;
                    el.tag.as_str()
                } else {
                    let disp = base_decls
                        .get("display")
                        .and_then(|e| e.as_str_like())
                        .unwrap_or("block");
                    let dir = base_decls
                        .get("flexDirection")
                        .or_else(|| base_decls.get("flex-direction"))
                        .and_then(|e| e.as_str_like())
                        .unwrap_or("column");
                    if disp == "flex" && dir == "row" {
                        "HStack"
                    } else {
                        "VStack"
                    }
                }
            }
        };

        let spacing_arg = base_decls.get("gap").map(|g| {
            format!(
                "spacing: {}",
                self.swift_expr_for_type(
                    file,
                    g,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length
                    })
                )
            )
        });

        let header = match (container, spacing_arg) {
            ("HStack", Some(sp)) => format!("HStack(alignment: .center, {sp})"),
            ("HStack", None) => "HStack(alignment: .center)".to_string(),
            ("VStack", Some(sp)) => format!("VStack(alignment: .leading, {sp})"),
            ("VStack", None) => "VStack(alignment: .leading)".to_string(),
            ("LazyHStack", Some(sp)) => format!("LazyHStack(alignment: .center, {sp})"),
            ("LazyHStack", None) => "LazyHStack(alignment: .center)".to_string(),
            ("LazyVStack", Some(sp)) => format!("LazyVStack(alignment: .leading, {sp})"),
            ("LazyVStack", None) => "LazyVStack(alignment: .leading)".to_string(),
            ("LazyVGrid", sp) => {
                let cols = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "columns")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let sp_s = sp.unwrap_or_else(|| "spacing: 12".to_string());
                format!("LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: {cols}), {sp_s})")
            }
            ("LazyHGrid", sp) => {
                let rows = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "rows")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let sp_s = sp.unwrap_or_else(|| "spacing: 12".to_string());
                format!("LazyHGrid(rows: Array(repeating: GridItem(.flexible()), count: {rows}), {sp_s})")
            }
            ("Section", _) => {
                if let Some((_, hdr)) = el.args.iter().find(|(k, _)| k == "header") {
                    let h_s = self.swift_prop_or_expr(file, comp, hdr, None);
                    format!("Section({h_s})")
                } else {
                    "Section".to_string()
                }
            }
            ("NavigationLink", _) => {
                let lbl = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Open\"".to_string());
                format!("NavigationLink({lbl})")
            }
            ("ScrollView", _) => {
                let horiz = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "axis" || k == "axes")
                    .and_then(|(_, v)| v.as_str_like())
                    .is_some_and(|s| s.eq_ignore_ascii_case("horizontal"));
                let indicators = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "showsIndicators")
                    .map(|(_, v)| matches!(v, Expr::Bool(true)))
                    .unwrap_or(false);
                if horiz {
                    format!("ScrollView(.horizontal, showsIndicators: {indicators})")
                } else {
                    format!("ScrollView(.vertical, showsIndicators: {indicators})")
                }
            }
            (other, _) => {
                if is_passthrough_view {
                    let passthrough_args: Vec<String> = el
                        .args
                        .iter()
                        .filter(|(k, _)| {
                            !matches!(
                                k.as_str(),
                                "id"
                                    | "class"
                                    | "className"
                                    | "mode"
                                    | "navigationTitle"
                                    | "navigationBarTitleDisplayMode"
                                    | "titleDisplayMode"
                                    | "tabTitle"
                                    | "tabIcon"
                                    | "scrollDismissesKeyboard"
                                    | "tag"
                            )
                        })
                        .map(|(k, v)| {
                            let val = self.swift_prop_or_expr(file, comp, v, None);
                            format!("{}: {val}", escape_swift_ident(k))
                        })
                        .collect();
                    if passthrough_args.is_empty() {
                        format!("{other}()")
                    } else {
                        format!("{other}({})", passthrough_args.join(", "))
                    }
                } else {
                    other.to_string()
                }
            }
        };

        if is_passthrough_view && el.children.is_empty() {
            out.push_str(&format!("{pad}{header}"));
        } else {
            out.push_str(&format!("{pad}{header} {{\n"));
            if el.children.is_empty() {
                out.push_str(&format!("{pad}    EmptyView()\n"));
            } else {
                for c in &el.children {
                    self.emit_child_view(
                        file,
                        comp,
                        c,
                        indent + 1,
                        prop_types,
                        override_surface,
                        this_override_field,
                        out,
                    );
                }
            }
            out.push_str(&format!("{pad}}}"));
        }

        // Native iOS chrome modifiers from element args (guarded with `#if os(iOS)` where UIKit-only)
        if let Some((_, title_v)) = el.args.iter().find(|(k, _)| k == "navigationTitle") {
            let t_s = self.swift_prop_or_expr(file, comp, title_v, None);
            out.push_str(&format!("\n{pad}.navigationTitle({t_s})"));
        }
        if let Some((_, mode_v)) = el
            .args
            .iter()
            .find(|(k, _)| k == "navigationBarTitleDisplayMode" || k == "titleDisplayMode")
        {
            if let Some(m) = mode_v.as_str_like() {
                let m_case = match m.trim() {
                    "inline" => ".inline",
                    "automatic" => ".automatic",
                    _ => ".large",
                };
                out.push_str(&format!(
                    "\n{pad}#if os(iOS)\n{pad}.navigationBarTitleDisplayMode({m_case})\n{pad}#endif"
                ));
            }
        }
        if container == "List" {
            if let Some((_, ls_v)) = el.args.iter().find(|(k, _)| k == "listStyle") {
                if let Some(s) = ls_v.as_str_like() {
                    match s.trim() {
                        "insetGrouped" => {
                            out.push_str(&format!(
                                "\n{pad}#if os(iOS)\n{pad}.listStyle(.insetGrouped)\n{pad}#endif"
                            ));
                        }
                        "plain" => {
                            out.push_str(&format!("\n{pad}.listStyle(.plain)"));
                        }
                        "inset" => {
                            out.push_str(&format!("\n{pad}.listStyle(.inset)"));
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some((_, tt_v)) = el.args.iter().find(|(k, _)| k == "tabTitle") {
            let tt_s = self.swift_prop_or_expr(file, comp, tt_v, None);
            let ti_s = el
                .args
                .iter()
                .find(|(k, _)| k == "tabIcon")
                .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                .unwrap_or_else(|| "\"circle\"".to_string());
            out.push_str(&format!(
                "\n{pad}.tabItem {{ Label({tt_s}, systemImage: {ti_s}) }}"
            ));
        }
        if let Some((_, kb_v)) = el.args.iter().find(|(k, _)| k == "scrollDismissesKeyboard") {
            if let Some(mode) = kb_v.as_str_like() {
                let m = match mode.trim() {
                    "immediately" => ".immediately",
                    "never" => ".never",
                    _ => ".interactively",
                };
                out.push_str(&format!(
                    "\n{pad}#if os(iOS)\n{pad}.scrollDismissesKeyboard({m})\n{pad}#endif"
                ));
            }
        }
        if let Some((_, tag_v)) = el.args.iter().find(|(k, _)| k == "tag") {
            let tg = self.swift_prop_or_expr(file, comp, tag_v, None);
            out.push_str(&format!("\n{pad}.tag({tg})"));
        }

        if !el.signals.is_empty() {
            let sig_presses: Vec<String> = el
                .signals
                .iter()
                .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                .collect();
            let sig_submits: Vec<String> = el
                .signals
                .iter()
                .filter(|s| matches!(s.event.as_str(), "submit" | "commit"))
                .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                .collect();
            let mut sig_disabled = Vec::new();
            for s in &el.signals {
                let name = format!("{}Disabled", escape_swift_ident(&s.target));
                if !sig_disabled.contains(&name) {
                    sig_disabled.push(name);
                }
            }
            if !sig_presses.is_empty() {
                out.push_str(&format!("\n{pad}.onTapGesture {{ {} }}", sig_presses.join("; ")));
            }
            if !sig_submits.is_empty() {
                out.push_str(&format!("\n{pad}.onSubmit {{ {} }}", sig_submits.join("; ")));
            }
            if !sig_disabled.is_empty() {
                out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
            }
        }

        // Emit core SwiftUI modifiers from base styles + optional border variant
        self.emit_style_modifiers(
            StyleModifierTarget {
                file,
                comp,
                el,
                indent,
                prop_types,
                override_surface,
            },
            out,
        );
        self.emit_node_tracking(file, &el.id, false, indent, out);
        out.push('\n');
    }

    pub(super) fn emit_style_modifiers(&self, target: StyleModifierTarget<'_>, out: &mut String) {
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

    pub(super) fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> SwiftOverrideSurface {
        let mut surface = SwiftOverrideSurface::default();
        let mut used_fields = BTreeSet::new();

        for part in paperclip::collect_overridable_parts(self.graph, file, comp) {
            let field = swift_camel_ident(&part.field_name);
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
                        .map(|d| matches!(d.effective_target(), "any" | "swiftui" | "html" | "compose"))
                        .unwrap_or(false);
                    if is_native_comp {
                        let target_has_ov = self
                            .graph
                            .resolve_component(&target_file, None, &target_component)
                            .map(|(_, tc)| {
                                !paperclip::collect_overridable_parts(self.graph, &target_file, tc)
                                    .is_empty()
                                    || tc.variants.iter().any(|v| {
                                        !is_swift_derived_variant(tc, v)
                                            && !is_blend_driven_variant(tc, v)
                                    })
                            })
                            .unwrap_or(false);
                        if target_has_ov && used_fields.insert(field.clone()) {
                            let target_ty = sanitize_swift_type_name(&target_component);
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

        for v in &comp.variants {
            if is_swift_derived_variant(comp, v) || is_blend_driven_variant(comp, v) {
                continue;
            }
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    let mut field = swift_camel_ident(name);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", sanitize_swift_type_name(name));
                        used_fields.insert(field.clone());
                    }
                    surface.bool_variants.insert(name.clone(), field);
                }
                VariantKind::Exclusive { group, .. } => {
                    let enum_name = sanitize_swift_type_name(group);
                    let mut field = swift_camel_ident(group);
                    if !used_fields.insert(field.clone()) {
                        field = format!("variant{}", sanitize_swift_type_name(group));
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

    /// Collects native SwiftUI interactive bindings (`Binding<T>?`) and action closures
    /// (`(@MainActor () -> Void)?`) for every named interactive control (`Button`, `TextField`,
    /// `Toggle`, `Slider`, `Picker`) inside `render`.
    ///
    /// Naming a layer in `.pc` is the universal Paperclip hook point across targets:
    /// - Web (`paperclip-html`) lowers named layers to typed React part attribute props.
    /// - iOS (`paperclip-native`) lowers named controls to native SwiftUI `Binding` / closures.
    /// - Unnamed controls remain read-only `.constant(...)` / `{}` so existing components keep
    ///   zero-arg `#Preview` and backward-compatible initializers.
    pub(super) fn build_swift_interaction_surface(
        &self,
        file: &str,
        comp_name: &str,
        render: &ElementNode,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        used_idents: &mut BTreeSet<String>,
    ) -> SwiftInteractionSurface {
        let mut visited = BTreeSet::new();
        visited.insert((file.to_string(), comp_name.to_string()));
        self.build_swift_interaction_surface_inner(
            file,
            render,
            prop_types,
            used_idents,
            &mut visited,
        )
    }

    pub(super) fn build_swift_interaction_surface_inner(
        &self,
        file: &str,
        render: &ElementNode,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        used_idents: &mut BTreeSet<String>,
        visited: &mut BTreeSet<(String, String)>,
    ) -> SwiftInteractionSurface {
        fn reserve_ident(preferred: String, fallback: String, used: &mut BTreeSet<String>) -> String {
            let p = escape_swift_ident(&preferred);
            if used.insert(p.clone()) {
                return p;
            }
            let f = escape_swift_ident(&fallback);
            if used.insert(f.clone()) {
                return f;
            }
            let mut idx = 2usize;
            loop {
                let cand = escape_swift_ident(&format!("{fallback}{idx}"));
                if used.insert(cand.clone()) {
                    return cand;
                }
                idx += 1;
            }
        }

        fn action_ident(raw_name: &str) -> String {
            let camel = swift_camel_ident(raw_name);
            let bytes = camel.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'o'
                && bytes[1] == b'n'
                && bytes[2].is_ascii_uppercase()
            {
                camel
            } else {
                format!("on{}", sanitize_swift_type_name(raw_name))
            }
        }

        fn compose_forwarded_ident(instance_name: &str, child_param: &str) -> String {
            let clean_child = child_param.trim_matches('`');
            let bytes = clean_child.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'o'
                && bytes[1] == b'n'
                && bytes[2].is_ascii_uppercase()
            {
                format!("on{}{}", sanitize_swift_type_name(instance_name), &clean_child[2..])
            } else {
                format!("{}{}", swift_camel_ident(instance_name), sanitize_swift_type_name(clean_child))
            }
        }

        fn infer_picker_selection_type(
            el: &ElementNode,
            prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        ) -> String {
            let Some((_, v)) = el
                .args
                .iter()
                .find(|(k, _)| k == "selection" || k == "value")
            else {
                return "String".to_string();
            };
            match v {
                Expr::Keyword(k) => prop_types
                    .get(k)
                    .map(|(_, ty)| ty.trim_end_matches('?').to_string())
                    .unwrap_or_else(|| "String".to_string()),
                Expr::Reference(r) if r.segments.len() == 1 => prop_types
                    .get(&r.segments[0])
                    .map(|(_, ty)| ty.trim_end_matches('?').to_string())
                    .unwrap_or_else(|| "String".to_string()),
                Expr::Number(n) => {
                    if n.fract() == 0.0 {
                        "Int".to_string()
                    } else {
                        "Double".to_string()
                    }
                }
                _ => "String".to_string(),
            }
        }

        fn walk(
            ctx: &SwiftCtx<'_>,
            file: &str,
            el: &ElementNode,
            root_id: &str,
            prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
            used: &mut BTreeSet<String>,
            visited: &mut BTreeSet<(String, String)>,
            out: &mut SwiftInteractionSurface,
        ) {
            if let Some((target_file, target_comp)) =
                ctx.graph
                    .resolve_component(file, el.namespace.as_deref(), &el.tag)
            {
                // Forward named child component's interaction hooks onto the parent component!
                if let Some(ref inst_name) = el.name {
                    let key = (target_file.clone(), target_comp.name.clone());
                    let is_native_ui_child = ctx
                        .graph
                        .documents
                        .get(&target_file)
                        .is_none_or(|d| matches!(d.effective_target(), "any" | "swiftui" | "html" | "compose"));
                    if is_native_ui_child && !visited.contains(&key) {
                        if let Some(ref child_render) = target_comp.render {
                            visited.insert(key.clone());
                            let mut child_prop_types: BTreeMap<String, (Option<TypeExpr>, String)> =
                                BTreeMap::new();
                            let mut child_used: BTreeSet<String> = [
                                "overrides".to_string(),
                                "content".to_string(),
                                "body".to_string(),
                                "id".to_string(),
                            ]
                            .into_iter()
                            .collect();
                            for (_, p) in target_comp.all_props() {
                                let base_ty = match &p.type_expr {
                                    Some(te) => ctx.swift_type_for_expr(te),
                                    None => infer_swift_type_from_default(p.default.as_ref()),
                                };
                                let full_ty = if p.optional && !base_ty.ends_with('?') {
                                    format!("{base_ty}?")
                                } else {
                                    base_ty
                                };
                                child_prop_types.insert(p.name.clone(), (p.type_expr.clone(), full_ty));
                                child_used.insert(escape_swift_ident(&p.name));
                            }
                            for v in &target_comp.variants {
                                if !is_swift_derived_variant(target_comp, v)
                                    && !is_blend_driven_variant(target_comp, v)
                                {
                                    match &v.kind {
                                        VariantKind::Boolean { name, .. } => {
                                            child_used.insert(escape_swift_ident(name));
                                        }
                                        VariantKind::Exclusive { group, .. } => {
                                            child_used.insert(escape_swift_ident(group));
                                        }
                                    }
                                }
                            }
                            let child_surface = ctx.build_swift_interaction_surface_inner(
                                &target_file,
                                child_render,
                                &child_prop_types,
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
                                    out.params.push(SwiftInteractionParam {
                                        ident: parent_ident.clone(),
                                        swift_type: cp.swift_type,
                                    });
                                    pairs.push((cp.ident, parent_ident));
                                }
                                out.forwarded_calls.insert(el.id.clone(), pairs);
                            }
                        }
                    }
                }
            } else if let Some(raw_name) = el.name.as_ref().filter(|_| el.signals.is_empty()) {
                match el.tag.as_str() {
                    "Button" => {
                        let (pref, fb) = if el.id == root_id && raw_name == "root" {
                            ("onTap".to_string(), "onRootTap".to_string())
                        } else {
                            let act = action_ident(raw_name);
                            (act.clone(), format!("{act}Tap"))
                        };
                        let ident = reserve_ident(pref, fb, used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "(@MainActor () -> Void)?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "TextField" | "SecureField" => {
                        let base = swift_camel_ident(raw_name);
                        let bind_ident =
                            reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: bind_ident.clone(),
                            swift_type: "Binding<String>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), bind_ident);

                        let sub_pref = format!("on{}Submit", sanitize_swift_type_name(raw_name));
                        let sub_ident =
                            reserve_ident(sub_pref.clone(), format!("{sub_pref}Action"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: sub_ident.clone(),
                            swift_type: "(@MainActor () -> Void)?".to_string(),
                        });
                        out.element_submit.insert(el.id.clone(), sub_ident);
                    }
                    "TextEditor" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<String>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Toggle" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Bool>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Slider" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Double>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Stepper" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: "Binding<Int>?".to_string(),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    "Picker" => {
                        let base = swift_camel_ident(raw_name);
                        let ident = reserve_ident(base.clone(), format!("{base}Binding"), used);
                        let sel_ty = infer_picker_selection_type(el, prop_types);
                        out.params.push(SwiftInteractionParam {
                            ident: ident.clone(),
                            swift_type: format!("Binding<{sel_ty}>?"),
                        });
                        out.element_primary.insert(el.id.clone(), ident);
                    }
                    _ => {}
                }
            }
            for child in &el.children {
                match child {
                    ChildNode::Element(cel) => {
                        walk(ctx, file, cel, root_id, prop_types, used, visited, out);
                    }
                    ChildNode::Slot { children, .. } => {
                        for fb in children {
                            if let ChildNode::Element(fel) = fb {
                                walk(ctx, file, fel, root_id, prop_types, used, visited, out);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut surface = SwiftInteractionSurface::default();
        walk(
            self,
            file,
            render,
            &render.id,
            prop_types,
            used_idents,
            visited,
            &mut surface,
        );
        surface
    }

    pub(super) fn emit_swift_overrides_struct(
        &self,
        vis: &str,
        comp_name: &str,
        has_slot: bool,
        surface: &SwiftOverrideSurface,
        out: &mut String,
    ) {
        out.push_str(&format!("{vis}struct {comp_name}Overrides: Sendable {{\n"));
        let mut init_params = Vec::new();
        let mut init_assigns = Vec::new();
        let mut merge_args = Vec::new();

        for field in &surface.ordered_elements {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: PaperclipPartOverride?\n"));
            init_params.push(format!("{ident}: PaperclipPartOverride? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!(
                "{ident}: PaperclipPartOverride.merge(self.{ident}, with: other.{ident})"
            ));
        }
        for (field, target_ty) in &surface.ordered_components {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: {target_ty}Overrides?\n"));
            init_params.push(format!("{ident}: {target_ty}Overrides? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!(
                "{ident}: self.{ident}?.merged(with: other.{ident}) ?? other.{ident}"
            ));
        }
        for field in surface.bool_variants.values() {
            let ident = escape_swift_ident(field);
            out.push_str(&format!("    {vis}var {ident}: Bool?\n"));
            init_params.push(format!("{ident}: Bool? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!("{ident}: other.{ident} ?? self.{ident}"));
        }
        for (field, enum_ty) in surface.exclusive_variants.values() {
            let ident = escape_swift_ident(field);
            let qual_enum = if has_slot {
                format!("{comp_name}{enum_ty}")
            } else {
                format!("{comp_name}.{enum_ty}")
            };
            out.push_str(&format!("    {vis}var {ident}: {qual_enum}?\n"));
            init_params.push(format!("{ident}: {qual_enum}? = nil"));
            init_assigns.push(format!("        self.{ident} = {ident}"));
            merge_args.push(format!("{ident}: other.{ident} ?? self.{ident}"));
        }

        out.push_str(&format!(
            "\n    {vis}init(\n        {}\n    ) {{\n{}\n    }}\n",
            init_params.join(",\n        "),
            init_assigns.join("\n")
        ));
        out.push_str(&format!(
            "\n    {vis}func merged(with other: {comp_name}Overrides?) -> {comp_name}Overrides {{\n        guard let other else {{ return self }}\n        return {comp_name}Overrides(\n            {}\n        )\n    }}\n",
            merge_args.join(",\n            ")
        ));
        out.push_str("}\n\n");
    }

    pub(super) fn swift_overrides_expr(
        &self,
        caller_file: &str,
        target_file: &str,
        target_comp: &ComponentDecl,
        resolved: &paperclip::ResolvedInstanceOverrides,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let surface = self.build_override_surface(target_file, target_comp);
        if surface.is_empty() {
            return None;
        }
        let target_ty = sanitize_swift_type_name(&target_comp.name);
        let mut args = Vec::new();

        // Swift memberwise / explicit `init(...)` requires arguments in exact declared parameter
        // order: `ordered_elements`, then `ordered_components`, then `bool_variants`, then
        // `exclusive_variants`. Index resolved overrides by normalized Swift field name so
        // multiple overrides on the same instance never emit out of order.
        let mut elem_by_field: BTreeMap<String, &paperclip::ResolvedNodeOverride> = BTreeMap::new();
        for (field_raw, node_ov) in &resolved.elements {
            elem_by_field.insert(swift_camel_ident(field_raw), node_ov);
        }
        for field in &surface.ordered_elements {
            let Some(node_ov) = elem_by_field.get(field) else {
                continue;
            };
            if let Some(part_expr) =
                self.swift_part_override_expr(caller_file, target_comp, node_ov, prop_types)
            {
                args.push(format!("{}: {part_expr}", escape_swift_ident(field)));
            }
        }

        let mut child_by_field: BTreeMap<String, _> = BTreeMap::new();
        for (field_raw, child_ov) in &resolved.children {
            child_by_field.insert(swift_camel_ident(field_raw), child_ov);
        }
        for (field, _) in &surface.ordered_components {
            let Some(child_ov) = child_by_field.get(field) else {
                continue;
            };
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
                // Direct text/style/attr on a named child component maps onto its root element part if named.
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
                if let Some(child_expr) = self.swift_overrides_expr(
                    caller_file,
                    &child_ov.target_file,
                    child_comp,
                    &child_resolved,
                    prop_types,
                ) {
                    args.push(format!("{}: {child_expr}", escape_swift_ident(field)));
                }
            }
        }

        if !resolved.root_variants.is_empty() {
            let acts =
                paperclip::resolve_variant_activations(target_comp, &resolved.root_variants);
            for (vname, vfield) in &surface.bool_variants {
                if let Some(is_on) = acts.bool_variants.get(vname) {
                    args.push(format!("{}: {is_on}", escape_swift_ident(vfield)));
                }
            }
            for (group, (gfield, _)) in &surface.exclusive_variants {
                if let Some(state) = acts.exclusive_variants.get(group) {
                    args.push(format!(
                        "{}: .{}",
                        escape_swift_ident(gfield),
                        swift_case_ident(state)
                    ));
                }
            }
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("{target_ty}Overrides({})", args.join(", ")))
        }
    }

    pub(super) fn swift_part_override_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        node_ov: &paperclip::ResolvedNodeOverride,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let mut args = Vec::new();
        if let Some(ref txt) = node_ov.text {
            let txt_expr = self.swift_expr_for_type(caller_file, txt, None);
            args.push(format!("text: {txt_expr}"));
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

        if let Some(patch) = self.swift_style_patch_expr(caller_file, comp, &base_decls, prop_types)
        {
            args.push(format!("style: {patch}"));
        }

        if !variant_decls.is_empty() {
            let mut entries = Vec::new();
            for (combo, decls) in &variant_decls {
                if let Some(patch) =
                    self.swift_style_patch_expr(caller_file, comp, decls, prop_types)
                {
                    entries.push(format!("\"{}\": {patch}", escape_swift_str(combo)));
                }
            }
            if !entries.is_empty() {
                args.push(format!("variantStyles: [{}]", entries.join(", ")));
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
                    "\"{}\": \"{}\"",
                    escape_swift_str(k),
                    escape_swift_str(&val_str)
                ));
            }
            args.push(format!("attrs: [{}]", entries.join(", ")));
        }

        if args.is_empty() {
            None
        } else {
            Some(format!("PaperclipPartOverride({})", args.join(", ")))
        }
    }

    pub(super) fn swift_style_patch_expr(
        &self,
        caller_file: &str,
        comp: &ComponentDecl,
        decls: &BTreeMap<String, Expr>,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let mut fields = Vec::new();
        if let Some(v) = decls.get("color") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
            fields.push(format!("color: {expr}"));
        }
        if let Some(v) = decls
            .get("background")
            .or_else(|| decls.get("backgroundColor"))
            .or_else(|| decls.get("background-color"))
        {
            let is_glass = matches!(v, Expr::FunctionCall { name, .. } if name == "glass")
                || matches!(
                    self.graph.resolve_expr(caller_file, v),
                    Expr::FunctionCall { name, .. } if name == "glass"
                );
            if !is_glass {
                let expr =
                    self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
                fields.push(format!("background: {expr}"));
            }
        }
        if let Some(v) = decls.get("opacity") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Number, prop_types);
            fields.push(format!("opacity: {expr}"));
        }
        if let Some(v) = decls
            .get("fontSize")
            .or_else(|| decls.get("font-size"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("fontSize: {expr}"));
        }
        if let Some(v) = decls
            .get("borderRadius")
            .or_else(|| decls.get("border-radius"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("cornerRadius: {expr}"));
        }
        if let Some(v) = decls.get("padding") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Insets, prop_types);
            fields.push(format!("padding: {expr}"));
        }
        if let Some(v) = decls.get("width") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("width: {expr}"));
        }
        if let Some(v) = decls.get("height") {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("height: {expr}"));
        }
        if let Some(v) = decls
            .get("borderColor")
            .or_else(|| decls.get("border-color"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
            fields.push(format!("borderColor: {expr}"));
        }
        if let Some(v) = decls
            .get("borderWidth")
            .or_else(|| decls.get("border-width"))
        {
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Length, prop_types);
            fields.push(format!("borderWidth: {expr}"));
        }
        if decls
            .get("display")
            .and_then(|v| v.as_str_like())
            .is_some_and(|s| s == "none")
        {
            fields.push("hidden: true".to_string());
        }

        if fields.is_empty() {
            None
        } else {
            Some(format!("PaperclipStylePatch({})", fields.join(", ")))
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_swift_typography_modifiers(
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

    pub(super) fn collect_flattened_raw_style_block<'b>(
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

    pub(super) fn collect_flattened_base_decls<'b>(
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
    pub(super) fn collect_flattened_style_layers<'b>(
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
    pub(super) fn swift_layered_style_expr(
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

    pub(super) fn swift_style_value(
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

    pub(super) fn find_union_switch_for_element(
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

    pub(super) fn swift_trigger_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        triggers: &[Vec<TriggerAtom>],
    ) -> String {
        let or_parts: Vec<String> = triggers
            .iter()
            .filter_map(|group| {
                let and_parts: Vec<String> = group
                    .iter()
                    .filter_map(|atom| {
                        if let Some(uq) = paperclip::parse_universal_query_atom(atom) {
                            return Some(universal_query_to_swift_expr(&uq));
                        }
                        match atom {
                        TriggerAtom::Reference(r) => {
                            let head = r.segments.first()?;
                            let prop = comp.all_props().into_iter().find(|(_, p)| p.name == *head);
                            let path_s = r
                                .segments
                                .iter()
                                .map(|s| escape_swift_ident(s))
                                .collect::<Vec<_>>()
                                .join(".");
                            if prop.is_some_and(|(_, p)| p.optional) {
                                Some(format!("{path_s} != nil"))
                            } else {
                                Some(path_s)
                            }
                        }
                        TriggerAtom::Compare { left, op, right } => {
                            let lhs = left
                                .segments
                                .iter()
                                .map(|s| escape_swift_ident(s))
                                .collect::<Vec<_>>()
                                .join(".");
                            let op_s = op.as_str();
                            // Check if `left` resolves to a nested enum field (e.g. `badge.tone == "accent"` -> `badge.tone == .accent`)
                            let rhs = if self.prop_path_is_enum(file, comp, &left.segments) {
                                if let Expr::Str(s) | Expr::Keyword(s) = right {
                                    format!(".{}", swift_case_ident(s))
                                } else {
                                    self.swift_expr_for_type(file, right, None)
                                }
                            } else {
                                self.swift_expr_for_type(file, right, None)
                            };
                            Some(format!("{lhs} {op_s} {rhs}"))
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

    pub(super) fn prop_path_is_enum(&self, file: &str, comp: &ComponentDecl, segments: &[String]) -> bool {
        if segments.len() < 2 {
            return false;
        }
        let Some((_, prop)) = comp
            .all_props()
            .into_iter()
            .find(|(_, p)| p.name == segments[0])
        else {
            return false;
        };
        let Some(ref te) = prop.type_expr else {
            return false;
        };
        let Some((owner, resolved)) = self.graph.resolve_type_expr(file, te) else {
            return false;
        };
        if let TypeExpr::Record { fields } = resolved {
            if let Some(f) = fields.iter().find(|f| f.name == segments[1]) {
                if literal_union_strings(&f.ty).is_some() {
                    return true;
                }
                if let Some((_, TypeExpr::Union { variants })) =
                    self.graph.resolve_type_expr(&owner, &f.ty)
                {
                    return is_literal_union(&variants);
                }
            }
        }
        false
    }

    pub(super) fn swift_type_for_expr(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Primitive { primitive } => swift_primitive_type(*primitive).to_string(),
            TypeExpr::Named { path } => {
                sanitize_swift_type_name(path.segments.last().map(String::as_str).unwrap_or("Any"))
            }
            TypeExpr::Optional { inner } => {
                let inner_s = self.swift_type_for_expr(inner);
                if inner_s.ends_with('?') {
                    inner_s
                } else {
                    format!("{inner_s}?")
                }
            }
            TypeExpr::Array { element } => format!("[{}]", self.swift_type_for_expr(element)),
            TypeExpr::Tuple { elements } => format!(
                "({})",
                elements
                    .iter()
                    .map(|e| self.swift_type_for_expr(e))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            TypeExpr::Literal { value } => match value {
                TypeLiteral::Str(_) => "String".to_string(),
                TypeLiteral::Int(_) => "Int".to_string(),
                TypeLiteral::Number(_) => "Double".to_string(),
                TypeLiteral::Bool(_) => "Bool".to_string(),
            },
            TypeExpr::Union { variants } => {
                if is_literal_union(variants) {
                    "String".to_string()
                } else {
                    "Any".to_string()
                }
            }
            TypeExpr::Record { .. } => "Any".to_string(),
        }
    }

    pub(super) fn swift_prop_or_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        expr: &Expr,
        ty: Option<&TypeExpr>,
    ) -> String {
        match expr {
            Expr::Keyword(name) if comp.all_props().iter().any(|(_, p)| p.name == *name) => {
                escape_swift_ident(name)
            }
            Expr::Reference(r)
                if r.segments.len() == 1
                    && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
            {
                escape_swift_ident(&r.segments[0])
            }
            other => self.swift_expr_for_type(file, other, ty),
        }
    }

    pub(super) fn swift_expr_for_type(
        &self,
        file: &str,
        expr: &Expr,
        ty: Option<&TypeExpr>,
    ) -> String {
        // Preserve symbolic token references (`var(theme.space04)` -> `ThemeTokens.space04` or `@Environment` `_pcEnvTheme.space04`)!
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            let wrap_if_insets = |sym: String| -> String {
                if matches!(ty, Some(TypeExpr::Primitive { primitive: PrimitiveType::Insets })) {
                    format!("EdgeInsets(top: {sym}, leading: {sym}, bottom: {sym}, trailing: {sym})")
                } else {
                    sym
                }
            };
            if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                let tail_key = if path.segments.len() >= 3 {
                    path.segments[1..].join(".")
                } else {
                    path.segments.join(".")
                };
                let last_key = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tok.name.clone());
                // Inside `View.body` or reactive `public style` func, read `@Environment` theme when available!
                if self.in_view_body.get() || self.in_theme_style_func.get() {
                    if let Some(env_info) = self.env_themes.get(&tok_file) {
                        if let Some(field) = env_info
                            .fields
                            .get(&tail_key)
                            .or_else(|| env_info.fields.get(&last_key))
                            .or_else(|| env_info.fields.get(&tok.name))
                        {
                            return wrap_if_insets(format!("{}.{field}", env_info.var_name));
                        }
                    }
                }
                if let Some(swift_ref) = self
                    .token_refs
                    .get(&(tok_file.clone(), tail_key))
                    .or_else(|| self.token_refs.get(&(tok_file.clone(), last_key)))
                    .or_else(|| self.token_refs.get(&(tok_file, tok.name.clone())))
                {
                    return wrap_if_insets(swift_ref.clone());
                }
            }
        }

        // Layer 1 semantic functions (`continuous(r)`, `concentric(outer, inset)`, `icon(sf: ..., material: ...)`)
        if let Expr::FunctionCall { name, args } = expr {
            if name == "prefer" && !args.is_empty() {
                // `prefer(100dvh, fallback: 640px)` — pick explicit `fallback:` if preferred uses a
                // web-only viewport unit, otherwise emit the preferred expression natively.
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
                return self.swift_expr_for_type(file, &chosen.value, ty);
            }
            if name == "continuous" {
                if let Some(first) = args.first() {
                    return self.swift_expr_for_type(
                        file,
                        &first.value,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                }
                return "CGFloat(12)".to_string();
            }
            if name == "concentric" && args.len() >= 2 {
                let outer = self.swift_expr_for_type(
                    file,
                    &args[0].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                let inset = self.swift_expr_for_type(
                    file,
                    &args[1].value,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length,
                    }),
                );
                return format!("max(CGFloat(4), ({outer}) - ({inset}))");
            }
            if name.eq_ignore_ascii_case("select") {
                let chain = self.effective_target_chain();
                let picked = paperclip::resolve_select_expr(expr, &chain);
                return self.swift_expr_for_type(file, &picked, ty);
            }
            if name == "icon" {
                let sf = args
                    .iter()
                    .find(|a| matches!(a.name.as_deref(), Some("sf" | "ios" | "symbol")))
                    .or_else(|| args.first())
                    .and_then(|a| a.value.as_str_like())
                    .unwrap_or("sparkles");
                return format!("\"{}\"", escape_swift_str(sf));
            }
            if name.eq_ignore_ascii_case("oklch") {
                return swift_color_literal(expr);
            }
        }

        // Unwrap Optional<T>
        if let Some(TypeExpr::Optional { inner }) = ty {
            return self.swift_expr_for_type(file, expr, Some(inner));
        }

        // Resolve Named type for Discriminated Union / Record / Enum literals
        if let Some(TypeExpr::Named { path }) = ty {
            if let Some((owner_file, td)) = self.graph.resolve_type(file, path) {
                let type_name = sanitize_swift_type_name(&td.name);
                match &td.ty {
                    TypeExpr::Union { variants } => {
                        if let Some(du) =
                            extract_discriminated_union(self.graph, &owner_file, variants)
                        {
                            if let Expr::Map(entries) = expr {
                                let entry_map: BTreeMap<&str, &Expr> =
                                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                                if let Some(tag_val) = entry_map
                                    .get(du.discriminator.as_str())
                                    .and_then(|e| e.as_str_like())
                                {
                                    if let Some((idx, (_, arm_file, arm_fields))) = du
                                        .branches
                                        .iter()
                                        .enumerate()
                                        .find(|(_, (t, _, _))| t == tag_val)
                                    {
                                        let payload_name = match variants.get(idx) {
                                            Some(TypeExpr::Named { path: p }) => {
                                                sanitize_swift_type_name(
                                                    p.segments.last().map(String::as_str).unwrap_or(tag_val),
                                                )
                                            }
                                            _ => format!("{type_name}{}", pascal_case(tag_val)),
                                        };
                                        let init_args = self.swift_record_init_args(
                                            file,
                                            arm_file,
                                            arm_fields,
                                            &entry_map,
                                            Some(&du.discriminator),
                                        );
                                        return format!(
                                            ".{}({payload_name}({init_args}))",
                                            swift_case_ident(tag_val)
                                        );
                                    }
                                }
                            }
                        } else if is_literal_union(variants) {
                            if let Some(s) = expr.as_str_like() {
                                return format!(".{}", swift_case_ident(s));
                            }
                        }
                    }
                    TypeExpr::Record { fields } => {
                        if let Expr::Map(entries) = expr {
                            let entry_map: BTreeMap<&str, &Expr> =
                                entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                            let disc_skip = self
                                .union_arms
                                .get(&(owner_file.clone(), td.name.clone()))
                                .map(|arm| arm.discriminator.as_str());
                            let init_args = self.swift_record_init_args(
                                file,
                                &owner_file,
                                fields,
                                &entry_map,
                                disc_skip,
                            );
                            return format!("{type_name}({init_args})");
                        }
                    }
                    _ => {}
                }
            }
        }

        // Inline string literal union enum case (e.g. `style: "solid" | "dashed"` -> `.solid`)
        if let Some(te) = ty {
            if literal_union_strings(te).is_some() {
                if let Some(s) = expr.as_str_like() {
                    return format!(".{}", swift_case_ident(s));
                }
            }
        }

        // Semantic primitives
        if let Some(TypeExpr::Primitive { primitive }) = ty {
            match primitive {
                PrimitiveType::Angle => {
                    let deg = match expr {
                        Expr::Measurement { value, unit } if unit == "rad" => {
                            return format!(".radians({})", format_num(*value));
                        }
                        Expr::Measurement { value, .. } | Expr::Number(value) => *value,
                        _ => 0.0,
                    };
                    return format!(".degrees({})", format_num(deg));
                }
                PrimitiveType::Insets => {
                    return self.swift_insets_expr(file, expr);
                }
                PrimitiveType::Vec2 => {
                    if let Expr::List(items) = expr {
                        let x = items.first().and_then(Expr::as_f64).unwrap_or(0.0);
                        let y = items.get(1).and_then(Expr::as_f64).unwrap_or(0.0);
                        return format!("CGPoint(x: {}, y: {})", format_num(x), format_num(y));
                    }
                    return "CGPoint.zero".to_string();
                }
                PrimitiveType::Vec3 => {
                    if let Expr::List(items) = expr {
                        let x = items.first().and_then(Expr::as_f64).unwrap_or(0.0);
                        let y = items.get(1).and_then(Expr::as_f64).unwrap_or(0.0);
                        let z = items.get(2).and_then(Expr::as_f64).unwrap_or(0.0);
                        return format!(
                            "SIMD3<Double>({}, {}, {})",
                            format_num(x),
                            format_num(y),
                            format_num(z)
                        );
                    }
                    return "SIMD3<Double>(0, 0, 0)".to_string();
                }
                PrimitiveType::Color => {
                    return swift_color_literal(&self.graph.resolve_expr(file, expr));
                }
                PrimitiveType::Length => {
                    if expr.as_str_like() == Some("hairline") {
                        return if self.in_view_body.get() {
                            "(1.0 / _pcDisplayScale)".to_string()
                        } else {
                            "CGFloat(0.5)".to_string()
                        };
                    }
                    if let Some(n) = expr.as_f64() {
                        return format!("CGFloat({})", format_num(n));
                    }
                    let resolved = self.graph.resolve_expr(file, expr);
                    if let Some(n) = resolved.as_f64() {
                        return format!("CGFloat({})", format_num(n));
                    }
                    // Never emit a Swift String literal where a CGFloat length is required
                    // (e.g. CSS `calc(...)` or percentage expressions in HTML-authored .pc files).
                    if let Some(raw) = resolved.as_str_like() {
                        let digits: String = raw
                            .trim_start_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.')
                            .chars()
                            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                            .collect();
                        if let Ok(n) = digits.parse::<f64>() {
                            return format!("CGFloat({})", format_num(n));
                        }
                    }
                    return "CGFloat(0)".to_string();
                }
                PrimitiveType::Int | PrimitiveType::Seed => {
                    if let Some(n) = expr.as_f64() {
                        return format!("{}", n as i64);
                    }
                }
                PrimitiveType::Number | PrimitiveType::Percent => {
                    if let Some(n) = expr.as_f64() {
                        return format_num(n);
                    }
                }
                PrimitiveType::Bool => {
                    if let Expr::Bool(b) = expr {
                        return b.to_string();
                    }
                }
                PrimitiveType::String | PrimitiveType::Asset | PrimitiveType::Slot => {
                    if let Some(s) = expr.as_str_like() {
                        return format!("\"{}\"", escape_swift_str(s));
                    }
                }
            }
        }

        // Generic fallback
        match expr {
            Expr::Bool(b) => b.to_string(),
            Expr::Number(n) => format_num(*n),
            Expr::Measurement { value, unit } if unit == "deg" => {
                format!(".degrees({})", format_num(*value))
            }
            Expr::Measurement { value, .. } => format_num(*value),
            Expr::HexColor(_) => swift_color_literal(expr),
            Expr::Str(s) | Expr::Keyword(s) => format!("\"{}\"", escape_swift_str(s)),
            Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" => {
                swift_color_literal(expr)
            }
            other => format!("\"{}\"", escape_swift_str(&format_expr(other))),
        }
    }

    pub(super) fn swift_record_init_args(
        &self,
        expr_file: &str,
        _type_file: &str,
        fields: &[TypeField],
        entry_map: &BTreeMap<&str, &Expr>,
        skip_disc: Option<&str>,
    ) -> String {
        let mut parts = Vec::new();
        for f in fields {
            if skip_disc == Some(f.name.as_str()) {
                continue;
            }
            if let Some(v) = entry_map.get(f.name.as_str()) {
                let val_s = self.swift_expr_for_type(expr_file, v, Some(&f.ty));
                parts.push(format!("{}: {val_s}", escape_swift_ident(&f.name)));
            }
        }
        parts.join(", ")
    }

    pub(super) fn swift_insets_expr(&self, file: &str, expr: &Expr) -> String {
        let len_ty = Some(TypeExpr::Primitive {
            primitive: PrimitiveType::Length,
        });
        match expr {
            Expr::Map(entries) => {
                let map: BTreeMap<&str, &Expr> =
                    entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
                let side = |k: &str| {
                    map.get(k)
                        .map(|e| self.swift_expr_for_type(file, e, len_ty.as_ref()))
                        .unwrap_or_else(|| "0".to_string())
                };
                format!(
                    "EdgeInsets(top: {}, leading: {}, bottom: {}, trailing: {})",
                    side("top"),
                    side("left"),
                    side("bottom"),
                    side("right")
                )
            }
            Expr::Spaced(items) if items.len() == 2 => {
                let v = self.swift_expr_for_type(file, &items[0], len_ty.as_ref());
                let h = self.swift_expr_for_type(file, &items[1], len_ty.as_ref());
                format!("EdgeInsets(top: {v}, leading: {h}, bottom: {v}, trailing: {h})")
            }
            Expr::Spaced(items) if items.len() == 4 => {
                let t = self.swift_expr_for_type(file, &items[0], len_ty.as_ref());
                let r = self.swift_expr_for_type(file, &items[1], len_ty.as_ref());
                let b = self.swift_expr_for_type(file, &items[2], len_ty.as_ref());
                let l = self.swift_expr_for_type(file, &items[3], len_ty.as_ref());
                format!("EdgeInsets(top: {t}, leading: {l}, bottom: {b}, trailing: {r})")
            }
            other => {
                let all = self.swift_expr_for_type(file, other, len_ty.as_ref());
                format!("EdgeInsets(top: {all}, leading: {all}, bottom: {all}, trailing: {all})")
            }
        }
    }
}

pub(super) fn swift_primitive_type(p: PrimitiveType) -> &'static str {
    match p {
        PrimitiveType::String | PrimitiveType::Asset | PrimitiveType::Slot => "String",
        PrimitiveType::Int | PrimitiveType::Seed => "Int",
        PrimitiveType::Number | PrimitiveType::Percent => "Double",
        PrimitiveType::Bool => "Bool",
        PrimitiveType::Color => "Color",
        PrimitiveType::Length => "CGFloat",
        PrimitiveType::Angle => "Angle",
        PrimitiveType::Insets => "EdgeInsets",
        PrimitiveType::Vec2 => "CGPoint",
        PrimitiveType::Vec3 => "SIMD3<Double>",
    }
}

pub(super) fn infer_swift_type_from_default(def: Option<&Expr>) -> String {
    match def {
        Some(Expr::Bool(_)) => "Bool".to_string(),
        Some(Expr::Number(_)) => "Double".to_string(),
        Some(Expr::Measurement { unit, .. }) if matches!(unit.as_str(), "deg" | "rad") => {
            "Angle".to_string()
        }
        Some(Expr::Measurement { .. }) => "CGFloat".to_string(),
        Some(Expr::HexColor(_)) => "Color".to_string(),
        _ => "String".to_string(),
    }
}

pub(super) fn swift_token_type_and_literal(expr: &Expr, ty: Option<&TypeExpr>) -> (&'static str, String) {
    if let Some(TypeExpr::Primitive { primitive }) = ty {
        if *primitive == PrimitiveType::Color {
            return ("Color", swift_color_literal(expr));
        }
        if *primitive == PrimitiveType::Length {
            return ("CGFloat", format_num(expr.as_f64().unwrap_or(0.0)));
        }
    }
    if parse_oklch(expr).is_some() {
        return ("Color", swift_color_literal(expr));
    }
    match expr {
        Expr::HexColor(_) => ("Color", swift_color_literal(expr)),
        Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" => {
            ("Color", swift_color_literal(expr))
        }
        Expr::FunctionCall { name, args } if name == "continuous" => {
            let n = args.first().and_then(|a| a.value.as_f64()).unwrap_or(12.0);
            ("CGFloat", format_num(n))
        }
        Expr::FunctionCall { name, args } if name == "concentric" && args.len() >= 2 => {
            let outer = args[0].value.as_f64().unwrap_or(24.0);
            let inset = args[1].value.as_f64().unwrap_or(12.0);
            ("CGFloat", format_num((outer - inset).max(4.0)))
        }
        Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("select") => {
            let picked = paperclip::resolve_select_expr(expr, &["swiftui", "ios", "macos"]);
            swift_token_type_and_literal(&picked, ty)
        }
        Expr::FunctionCall { name, args } if name == "icon" => {
            let sf = args
                .iter()
                .find(|a| matches!(a.name.as_deref(), Some("sf" | "ios" | "symbol")))
                .or_else(|| args.first())
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("sparkles");
            ("String", format!("\"{}\"", escape_swift_str(sf)))
        }
        Expr::Measurement { value, unit } if unit == "deg" => {
            ("Angle", format!(".degrees({})", format_num(*value)))
        }
        Expr::Measurement { value, .. } => ("CGFloat", format_num(*value)),
        Expr::Number(n) => ("Double", format_num(*n)),
        Expr::Bool(b) => ("Bool", b.to_string()),
        Expr::Str(s) | Expr::Keyword(s) => ("String", format!("\"{}\"", escape_swift_str(s))),
        other => (
            "String",
            format!("\"{}\"", escape_swift_str(&format_expr(other))),
        ),
    }
}

pub(super) fn swift_color_literal(expr: &Expr) -> String {
    swift_color_literal_from_expr(expr)
}

pub(super) fn is_swift_derived_variant(comp: &ComponentDecl, v: &VariantDecl) -> bool {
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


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
}

mod component;
mod elements;
mod exprs;
mod overrides;
mod primitives;
mod styles;

pub(super) use exprs::*;

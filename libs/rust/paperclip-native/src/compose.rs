//! Android Jetpack Compose (Kotlin) code generator for Paperclip's Portable Core.
//!
//! Lowers any multi-file [`PcGraph`] into idiomatic Kotlin + Jetpack Compose:
//! - Design tokens → `object <Namespace>Tokens` (`Color`, `Dp`, `Float`, `String`)
//! - Named `type` records → `data class` (with nested `enum class` for string-literal unions)
//! - Named discriminated unions → `sealed interface` with `data class` arms + shared abstract properties
//! - Components → `@Composable fun <Name>(...)` with `when (layout)` / `border?.let { ... }` sound
//!   smart-cast narrowing, `Column`/`Row`/`Box`/`Text`, and `Modifier` chains.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use paperclip::ast::*;
use paperclip::lower::{
    collect_base_style_decls, collect_doc_tokens as doc_tokens, collect_doc_types as doc_types,
    collect_element_slots, collect_style_property_layers, expr_references_optional_prop,
    format_clean_number as format_num, index_discriminated_union_arms,
    literal_union_strings as kt_literal_union_strings, parse_hex_rgba,
    shared_discriminated_union_fields as find_shared_fields, to_pascal_case as pascal_case,
    LoweredUnionArm,
};
use paperclip::semantic::PcGraph;
use paperclip::serialize::format_expr;
use paperclip::{extract_discriminated_union, is_literal_union, is_prop_derived_variant};

use crate::typography::{extract_typography, ResolvedTypography};

/// Compiled Jetpack Compose / Kotlin output for a Paperclip entry file.
#[derive(Debug, Clone)]
pub struct ComposeOutput {
    pub kotlin: String,
    pub emitted_types: Vec<String>,
    pub emitted_components: Vec<String>,
}

/// Options for Jetpack Compose / Kotlin code generation.
#[derive(Debug, Clone)]
pub struct ComposeOptions {
    /// Kotlin `package` header emitted at the top of the file.
    pub package: String,
}

impl Default for ComposeOptions {
    fn default() -> Self {
        Self {
            package: "paperclip.generated".to_string(),
        }
    }
}

/// Compile a loaded [`PcGraph`] into idiomatic Kotlin + Jetpack Compose source code.
pub fn compile_compose(graph: &PcGraph) -> Result<ComposeOutput, String> {
    compile_compose_with_options(graph, &ComposeOptions::default())
}

/// Compile a loaded [`PcGraph`] into Kotlin + Jetpack Compose with explicit options.
pub fn compile_compose_with_options(
    graph: &PcGraph,
    options: &ComposeOptions,
) -> Result<ComposeOutput, String> {
    let mut ctx = ComposeCtx::new(graph, options);
    ctx.compile()
}

#[derive(Default)]
struct ComposeOverrideSurface {
    element_parts: BTreeMap<String, String>,
    ordered_elements: Vec<String>,
    component_parts: BTreeMap<String, (String, String)>,
    ordered_components: Vec<(String, String)>,
    bool_variants: BTreeMap<String, String>,
    exclusive_variants: BTreeMap<String, (String, String)>,
}

impl ComposeOverrideSurface {
    fn is_empty(&self) -> bool {
        self.ordered_elements.is_empty()
            && self.ordered_components.is_empty()
            && self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
    }
}

struct ComposeCtx<'a> {
    graph: &'a PcGraph,
    options: &'a ComposeOptions,
    token_refs: BTreeMap<(String, String), String>,
    emitted_types: Vec<String>,
    emitted_components: Vec<String>,
    /// Map `(file, arm_record_name)` -> union membership metadata.
    union_arm_membership: BTreeMap<(String, String), LoweredUnionArm>,
    /// Exact optional Compose imports recorded during emission (never substring-sniffed).
    extra_imports: RefCell<BTreeSet<&'static str>>,
    uses_overrides: std::cell::Cell<bool>,
}

impl<'a> ComposeCtx<'a> {
    fn new(graph: &'a PcGraph, options: &'a ComposeOptions) -> Self {
        Self {
            graph,
            options,
            token_refs: BTreeMap::new(),
            emitted_types: Vec::new(),
            emitted_components: Vec::new(),
            union_arm_membership: BTreeMap::new(),
            extra_imports: RefCell::new(BTreeSet::new()),
            uses_overrides: std::cell::Cell::new(false),
        }
    }

    fn require_import(&self, imp: &'static str) {
        self.extra_imports.borrow_mut().insert(imp);
    }

    fn compile(&mut self) -> Result<ComposeOutput, String> {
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

        // 2. Design tokens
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
                    let resolved = self.graph.resolve_expr(file, &tok.value);
                    let (ty, lit) = kotlin_token_type_and_literal(&resolved, tok.type_expr.as_ref());
                    body.push_str(&format!("    val {ident}: {ty} = {lit}\n"));
                }
                self.token_refs
                    .insert((file.clone(), key), format!("{obj_name}.{ident}"));
            }
            if !is_external {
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
            for comp in &doc.components {
                if comp.render.is_none() || !seen_comps.insert(comp.name.clone()) {
                    continue;
                }
                self.emit_component(file, comp, &mut body);
                self.emitted_components.push(comp.name.clone());
            }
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
        if self.uses_overrides.get() {
            out.push_str(COMPOSE_OVERRIDES_SHIM);
            out.push('\n');
        }
        out.push_str(&body);

        Ok(ComposeOutput {
            kotlin: out,
            emitted_types: self.emitted_types.clone(),
            emitted_components: self.emitted_components.clone(),
        })
    }

    fn ordered_files(&self) -> Vec<String> {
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

    fn emit_type_decl(&self, file: &str, td: &TypeDecl, out: &mut String) {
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

    fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
        let Some(ref render) = comp.render else {
            return;
        };
        let name = pascal_case(&comp.name);
        let has_slot = !collect_element_slots(render).is_empty();
        let override_surface = self.build_override_surface(file, comp);
        let has_overrides = !override_surface.is_empty();
        if has_overrides {
            self.uses_overrides.set(true);
            self.require_import("androidx.compose.ui.unit.TextUnit");
        }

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
            let def_s = if let Some(ref def) = p.default {
                format!(" = {}", self.kotlin_expr(file, def, p.type_expr.as_ref()))
            } else if p.optional {
                " = null".to_string()
            } else {
                String::new()
            };
            params.push(format!("    {}: {full_ty}{def_s}", p.name));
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

        for v in &comp.variants {
            if !is_prop_derived_variant(comp, v) {
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        params.push(format!("    {vname}: Boolean = false"));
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
                        params.push(format!("    {group}: {enum_name} = {enum_name}.{init_entry}"));
                    }
                }
            }
        }
        if has_overrides {
            params.push(format!("    overrides: {name}Overrides = {name}Overrides()"));
        }
        params.push("    modifier: Modifier = Modifier".to_string());
        if has_slot {
            params.push("    content: @Composable () -> Unit = {}".to_string());
        }

        out.push_str("@Composable\n");
        out.push_str(&format!(
            "fun {name}(\n{}\n) {{\n",
            params.join(",\n")
        ));

        // Emit derived prop-trigger variant locals
        for v in &comp.variants {
            if is_prop_derived_variant(comp, v) {
                if let VariantKind::Boolean { name, triggers } = &v.kind {
                    let cond = kotlin_trigger_expr(comp, triggers);
                    out.push_str(&format!("    val {name} = {cond}\n"));
                }
            }
        }

        if has_overrides {
            out.push_str("    val _pcActiveVariants = buildSet<String> {\n");
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name: vname, .. } => {
                        let cond = if let Some(ov_field) = override_surface.bool_variants.get(vname) {
                            format!("(overrides.{ov_field} ?: {vname})")
                        } else {
                            vname.clone()
                        };
                        out.push_str(&format!(
                            "        if ({cond}) add(\"{}\")\n",
                            escape_kotlin_str(vname)
                        ));
                    }
                    VariantKind::Exclusive { group, .. } => {
                        let expr = if let Some((ov_field, _)) =
                            override_surface.exclusive_variants.get(group)
                        {
                            format!("(overrides.{ov_field} ?: {group})")
                        } else {
                            group.clone()
                        };
                        out.push_str(&format!("        add({expr}.name.lowercase())\n"));
                    }
                }
            }
            out.push_str("    }\n");
        }

        let root_typo = ResolvedTypography::default();
        self.emit_element(file, comp, render, 1, &root_typo, &override_surface, out);
        out.push_str("}\n\n");

        let can_zero_arg_preview = comp
            .all_props()
            .into_iter()
            .all(|(_, p)| p.optional || p.default.is_some());
        if comp.is_public && can_zero_arg_preview {
            self.extra_imports
                .borrow_mut()
                .insert("androidx.compose.ui.tooling.preview.Preview");
            out.push_str(&format!(
                "@Preview(showBackground = true)\n@Composable\nprivate fun {name}Preview() {{\n    {name}()\n}}\n\n"
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        parent_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        let merged_typo = parent_typo.merged_with(&extract_typography(self.graph, file, &el.styles));

        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            // Cross-target GPU/engine mount (e.g. `dotwork/skin` or `custom/*` portable-gpu)
            if let Some(target_doc) = self.graph.documents.get(&target_file) {
                let child_target = target_doc.effective_target();
                if !matches!(child_target, "any" | "compose" | "html" | "swiftui") {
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
                    if entries.is_empty() {
                        out.push_str(&format!("{pad}DotworkView(bundleName = \"{safe_stem}\")\n"));
                    } else {
                        out.push_str(&format!(
                            "{pad}DotworkView(bundleName = \"{safe_stem}\", params = mapOf({}))\n",
                            entries.join(", ")
                        ));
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
                    call_args.push(format!("{k} = {}", self.kotlin_expr(file, v, pty.as_ref())));
                } else if let Some(vd) = target_comp.variants.iter().find(|vd| match &vd.kind {
                    VariantKind::Boolean { name, .. } => name == k,
                    VariantKind::Exclusive { group, .. } => group == k,
                }) {
                    match &vd.kind {
                        VariantKind::Boolean { .. } => {
                            let b = match v {
                                Expr::Bool(b) => *b,
                                _ => true,
                            };
                            call_args.push(format!("{k} = {b}"));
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
                out.push_str(&format!(
                    "{pad}        {container}({arrangement} = Arrangement.spacedBy({union_prop}.gap)) {{\n"
                ));
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 3,
                        &merged_typo,
                        override_surface,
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
        let disp = base.get("display").and_then(|e| e.as_str_like()).unwrap_or("block");
        let dir = base
            .get("flexDirection")
            .or_else(|| base.get("flex-direction"))
            .and_then(|e| e.as_str_like())
            .unwrap_or("column");
        let container = if disp == "flex" && dir == "row" {
            "Row"
        } else {
            "Column"
        };

        let mut mod_chain = if indent == 1 {
            "modifier".to_string()
        } else {
            "Modifier".to_string()
        };
        let width_is_full_pct = matches!(
            collect_style_property_layers(el, &["width"]).0,
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if width_is_full_pct {
            mod_chain.push_str(".fillMaxWidth()");
        } else if let Some(w) = self.kotlin_layered_style_expr(file, comp, el, &["width"], PrimitiveType::Length, "0.dp") {
            mod_chain.push_str(&format!(".width({w})"));
        }
        let height_is_full_pct = matches!(
            collect_style_property_layers(el, &["height"]).0,
            Some(Expr::Measurement { value, unit }) if (*value - 100.0).abs() < f64::EPSILON && unit == "%"
        );
        if height_is_full_pct {
            mod_chain.push_str(".fillMaxHeight()");
        } else if let Some(h) = self.kotlin_layered_style_expr(file, comp, el, &["height"], PrimitiveType::Length, "0.dp") {
            mod_chain.push_str(&format!(".height({h})"));
        }
        // In Jetpack Compose, modifier order is outer-to-inner: clip -> background -> border -> padding -> alpha.
        if let Some(r) = self.kotlin_layered_style_expr(file, comp, el, &["borderRadius", "border-radius"], PrimitiveType::Length, "0.dp") {
            mod_chain.push_str(&format!(".clip(RoundedCornerShape({r}))"));
        }
        if let Some(bg) = self.kotlin_layered_style_expr(file, comp, el, &["background", "backgroundColor"], PrimitiveType::Color, "Color.Transparent") {
            mod_chain.push_str(&format!(".background({bg})"));
        }
        let has_border = el.styles.iter().any(|sb| {
            sb.variant_combos.iter().flatten().any(|v| v == "hasBorder")
        });
        if has_border && comp.all_props().iter().any(|(_, p)| p.name == "border") {
            mod_chain.push_str(".let { m -> border?.let { b -> m.border(b.width, b.color) } ?: m }");
        }
        if let Some(p) = self.kotlin_layered_style_expr(file, comp, el, &["padding"], PrimitiveType::Insets, "PaddingValues(0.dp)") {
            mod_chain.push_str(&format!(".padding({p})"));
        }
        if let Some(op) = self.kotlin_layered_style_expr(file, comp, el, &["opacity"], PrimitiveType::Number, "1f") {
            mod_chain.push_str(&format!(".alpha({op})"));
        }
        if let Some(field) = this_override_field {
            mod_chain.push_str(&format!(
                ".paperclipOverride(overrides.{field}, _pcActiveVariants)"
            ));
        }

        out.push_str(&format!("{pad}{container}(modifier = {mod_chain}) {{\n"));
        for c in &el.children {
            self.emit_child(
                file,
                comp,
                c,
                indent + 1,
                &merged_typo,
                override_surface,
                this_override_field,
                out,
            );
        }
        out.push_str(&format!("{pad}}}\n"));
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_child(
        &self,
        file: &str,
        comp: &ComponentDecl,
        child: &ChildNode,
        indent: usize,
        parent_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        parent_override_field: Option<&str>,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);
        match child {
            ChildNode::Element(el) => {
                self.emit_element(file, comp, el, indent, parent_typo, override_surface, out)
            }
            ChildNode::Text { value, styles, .. } => {
                let text_typo =
                    parent_typo.merged_with(&extract_typography(self.graph, file, styles));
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
                out.push_str(&format!("{pad}Text({})\n", text_args.join(", ")));
            }
            ChildNode::Slot { .. } => out.push_str(&format!("{pad}content()\n")),
            ChildNode::Insert { .. } => {}
        }
    }

    fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> ComposeOverrideSurface {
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
                                    || tc.variants.iter().any(|v| !is_prop_derived_variant(tc, v))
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
            if is_prop_derived_variant(comp, v) {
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

    fn emit_compose_overrides_class(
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

    fn kotlin_overrides_expr(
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

    fn kotlin_part_override_expr(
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

    fn kotlin_style_patch_expr(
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

    fn find_union_arms_for_element(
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

    fn kotlin_layered_style_expr(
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

    fn kotlin_style_val(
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

    fn kotlin_type(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Primitive { primitive } => match primitive {
                PrimitiveType::String | PrimitiveType::Asset => "String",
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

    fn kotlin_expr(&self, file: &str, expr: &Expr, ty: Option<&TypeExpr>) -> String {
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                let key = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tok.name.clone());
                if let Some(kt_ref) = self
                    .token_refs
                    .get(&(tok_file.clone(), key))
                    .or_else(|| self.token_refs.get(&(tok_file, tok.name.clone())))
                {
                    return kt_ref.clone();
                }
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

    fn kotlin_record_args(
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

    fn kotlin_insets_expr(&self, file: &str, expr: &Expr) -> String {
        let len_ty = Some(TypeExpr::Primitive {
            primitive: PrimitiveType::Length,
        });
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
            other => format!(
                "PaddingValues({})",
                self.kotlin_expr(file, other, len_ty.as_ref())
            ),
        }
    }
}

fn kotlin_token_type_and_literal(expr: &Expr, ty: Option<&TypeExpr>) -> (&'static str, String) {
    if let Some(TypeExpr::Primitive {
        primitive: PrimitiveType::Color,
    }) = ty
    {
        return ("Color", kotlin_color_literal(expr));
    }
    match expr {
        Expr::HexColor(_) => ("Color", kotlin_color_literal(expr)),
        Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" => {
            ("Color", kotlin_color_literal(expr))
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

fn escape_kotlin_str(s: &str) -> String {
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

fn is_valid_kotlin_package(pkg: &str) -> bool {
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

fn kotlin_color_literal(expr: &Expr) -> String {
    let (r, g, b, a) = match expr {
        Expr::HexColor(h) => parse_hex_rgba(h),
        Expr::FunctionCall { name, args } if name == "rgba" || name == "rgb" => (
            args.first().and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
            args.get(1).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
            args.get(2).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0,
            args.get(3).and_then(|a| a.value.as_f64()).unwrap_or(1.0),
        ),
        _ => return "Color.Transparent".to_string(),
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

fn kotlin_trigger_expr(comp: &ComponentDecl, triggers: &[Vec<TriggerAtom>]) -> String {
    let or_parts: Vec<String> = triggers
        .iter()
        .filter_map(|g| {
            let and_parts: Vec<String> = g
                .iter()
                .filter_map(|a| match a {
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

fn kotlin_variant_combos_cond(comp: &ComponentDecl, combos: &[Vec<String>]) -> Option<String> {
    let comp_name = pascal_case(&comp.name);
    let or_parts: Vec<String> = combos
        .iter()
        .filter_map(|group| {
            let and_parts: Vec<String> = group
                .iter()
                .filter_map(|vname| {
                    for vd in &comp.variants {
                        match &vd.kind {
                            VariantKind::Boolean { name, .. } if name == vname => {
                                return Some(name.clone());
                            }
                            VariantKind::Exclusive { group, states, .. }
                                if states.iter().any(|s| s == vname) =>
                            {
                                let enum_name = format!("{comp_name}{}", pascal_case(group));
                                let entry = vname.to_ascii_uppercase().replace('-', "_");
                                return Some(format!("{group} == {enum_name}.{entry}"));
                            }
                            _ => {}
                        }
                    }
                    None
                })
                .collect();
            if and_parts.len() == group.len() && !and_parts.is_empty() {
                Some(if and_parts.len() > 1 {
                    format!("({})", and_parts.join(" && "))
                } else {
                    and_parts[0].clone()
                })
            } else {
                None
            }
        })
        .collect();
    if or_parts.is_empty() {
        None
    } else if or_parts.len() == 1 {
        Some(or_parts[0].clone())
    } else {
        Some(format!("({})", or_parts.join(" || ")))
    }
}

fn kotlin_tokens_obj_name(file: &str) -> String {
    let stem = file
        .rsplit('/')
        .next()
        .unwrap_or(file)
        .trim_end_matches(".pc");
    if stem.eq_ignore_ascii_case("tokens") {
        "ThemeTokens".to_string()
    } else {
        format!("{}Tokens", pascal_case(stem))
    }
}

fn kotlin_font_weight(weight: u16) -> &'static str {
    match weight {
        0..=149 => "Thin",
        150..=249 => "ExtraLight",
        250..=349 => "Light",
        350..=449 => "Normal",
        450..=549 => "Medium",
        550..=649 => "SemiBold",
        650..=749 => "Bold",
        750..=849 => "ExtraBold",
        _ => "Black",
    }
}

fn kt_camel_ident(s: &str) -> String {
    let parts: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let mut chars = part.chars();
            if let Some(c) = chars.next() {
                out.push(c.to_ascii_lowercase());
                out.push_str(chars.as_str());
            }
        } else {
            out.push_str(&pascal_case(part));
        }
    }
    out
}

const COMPOSE_OVERRIDES_SHIM: &str = r#"// Paperclip Universal Override Adapter (Jetpack Compose)
data class PaperclipStylePatch(
    val color: Color? = null,
    val background: Color? = null,
    val opacity: Float? = null,
    val fontSize: TextUnit? = null,
    val cornerRadius: Dp? = null,
    val padding: PaddingValues? = null,
    val width: Dp? = null,
    val height: Dp? = null,
    val borderColor: Color? = null,
    val borderWidth: Dp? = null,
    val hidden: Boolean? = null,
) {
    fun merged(other: PaperclipStylePatch): PaperclipStylePatch = PaperclipStylePatch(
        color = other.color ?: color,
        background = other.background ?: background,
        opacity = other.opacity ?: opacity,
        fontSize = other.fontSize ?: fontSize,
        cornerRadius = other.cornerRadius ?: cornerRadius,
        padding = other.padding ?: padding,
        width = other.width ?: width,
        height = other.height ?: height,
        borderColor = other.borderColor ?: borderColor,
        borderWidth = other.borderWidth ?: borderWidth,
        hidden = other.hidden ?: hidden,
    )
}

data class PaperclipPartOverride(
    val text: String? = null,
    val style: PaperclipStylePatch = PaperclipStylePatch(),
    val variantStyles: Map<String, PaperclipStylePatch> = emptyMap(),
    val attrs: Map<String, String> = emptyMap(),
) {
    fun resolvedStyle(activeVariants: Set<String>): PaperclipStylePatch {
        var patch = style
        for ((combo, vPatch) in variantStyles) {
            val parts = combo.split("+").filter { it.isNotEmpty() }
            if (parts.isNotEmpty() && parts.all { activeVariants.contains(it) }) {
                patch = patch.merged(vPatch)
            }
        }
        return patch
    }

    companion object {
        fun merge(
            base: PaperclipPartOverride?,
            other: PaperclipPartOverride?,
        ): PaperclipPartOverride? = when {
            base == null -> other
            other == null -> base
            else -> {
                val mergedVariants = base.variantStyles.toMutableMap()
                for ((k, v) in other.variantStyles) {
                    mergedVariants[k] = mergedVariants[k]?.merged(v) ?: v
                }
                PaperclipPartOverride(
                    text = other.text ?: base.text,
                    style = base.style.merged(other.style),
                    variantStyles = mergedVariants,
                    attrs = base.attrs + other.attrs,
                )
            }
        }
    }
}

private fun Modifier.paperclipOverride(
    override: PaperclipPartOverride?,
    activeVariants: Set<String>,
): Modifier {
    if (override == null) return this
    val patch = override.resolvedStyle(activeVariants)
    if (patch.hidden == true) return this.size(0.dp)
    var m = this
    patch.width?.let { m = m.width(it) }
    patch.height?.let { m = m.height(it) }
    patch.cornerRadius?.let { m = m.clip(RoundedCornerShape(it)) }
    patch.background?.let { m = m.background(it) }
    patch.borderColor?.let { bc -> m = m.border(patch.borderWidth ?: 1.dp, bc) }
    patch.padding?.let { m = m.padding(it) }
    patch.opacity?.let { m = m.alpha(it) }
    return m
}
"#;

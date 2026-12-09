//! Apple Swift 6 + SwiftUI code generator for Paperclip's Portable Core.
//!
//! Lowers any multi-file [`PcGraph`] into strictly typed, `Sendable`, `Equatable` SwiftUI code:
//! - Design tokens → `public enum <Namespace>Tokens` (`Color`, `CGFloat`, `Angle`, `Double`, `String`)
//! - Named `type` records → `public struct` (with inline string-literal union nested `enum`s + `public init`)
//! - Named discriminated unions → `public enum` with associated payload structs + computed discriminator
//!   and shared-field accessors (e.g. `layout.display`, `layout.gap`)
//! - Components → `public struct <Name>: View` with typed stored props, derived prop-trigger variants
//!   lowered to computed booleans + sound Swift `switch` / `if let` narrowing, `@ViewBuilder` slots with
//!   convenience fallback initializers, and SwiftUI layout/styling modifiers.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::ast::*;
use paperclip::lower::{
    collect_base_style_decls, collect_doc_tokens, collect_doc_types, collect_element_slots,
    collect_style_property_layers, expr_references_optional_prop,
    format_clean_number as format_num, index_discriminated_union_arms, literal_union_strings,
    parse_hex_rgba, to_pascal_case as pascal_case, LoweredUnionArm,
};
use paperclip::semantic::PcGraph;
use paperclip::serialize::format_expr;
use paperclip::{extract_discriminated_union, is_literal_union, is_prop_derived_variant};

use crate::typography::{extract_typography, ResolvedTypography};

/// Options controlling SwiftUI code generation.
#[derive(Debug, Clone)]
pub struct SwiftUiOptions {
    /// When `true`, emits `.dwTrackRect("<source_id>")` modifiers on every laid-out view node
    /// so Dotwork's live `Surface::Native` preview harness can extract pixel-accurate SwiftUI
    /// `PreferenceKey` bounding boxes for Studio selection & hit-testing. Always `false` for
    /// production `dotwork build` exports.
    pub instrument_bounds: bool,
    /// When `true` (default), emits `#if DEBUG #Preview(...)` blocks for Xcode canvas previews.
    /// Set `false` for bare `swiftc` live-preview compilation without macro plugins.
    pub emit_previews: bool,
}

impl Default for SwiftUiOptions {
    fn default() -> Self {
        Self {
            instrument_bounds: false,
            emit_previews: true,
        }
    }
}

/// Compiled SwiftUI output for a Paperclip entry file.
#[derive(Debug, Clone)]
pub struct SwiftUiOutput {
    pub swift: String,
    pub emitted_types: Vec<String>,
    pub emitted_components: Vec<String>,
    pub previewable_components: Vec<String>,
}

/// Compile a loaded [`PcGraph`] into idiomatic Swift 6 + SwiftUI source code.
pub fn compile_swiftui(graph: &PcGraph) -> Result<SwiftUiOutput, String> {
    compile_swiftui_with_options(graph, &SwiftUiOptions::default())
}

/// Compile a loaded [`PcGraph`] into Swift 6 + SwiftUI with explicit [`SwiftUiOptions`].
pub fn compile_swiftui_with_options(
    graph: &PcGraph,
    options: &SwiftUiOptions,
) -> Result<SwiftUiOutput, String> {
    let mut ctx = SwiftCtx::new(graph, options.clone());
    ctx.compile()
}

struct StyleModifierTarget<'a> {
    file: &'a str,
    comp: &'a ComponentDecl,
    el: &'a ElementNode,
    indent: usize,
    prop_types: &'a BTreeMap<String, (Option<TypeExpr>, String)>,
    override_surface: &'a SwiftOverrideSurface,
}

#[derive(Default)]
struct SwiftOverrideSurface {
    /// Element `id` -> Swift field name inside `Overrides` (`PaperclipPartOverride?`).
    element_parts: BTreeMap<String, String>,
    /// Ordered `(field_name, element_id)` for deterministic emission.
    ordered_elements: Vec<String>,
    /// Child component call `id` -> `(field_name, swift_target_type_name)`.
    component_parts: BTreeMap<String, (String, String)>,
    /// Ordered `(field_name, swift_target_type_name)` for deterministic emission.
    ordered_components: Vec<(String, String)>,
    /// Manual boolean variant name -> field name in `Overrides`.
    bool_variants: BTreeMap<String, String>,
    /// Exclusive variant group name -> `(field_name_in_overrides, swift_enum_name)`.
    exclusive_variants: BTreeMap<String, (String, String)>,
}

impl SwiftOverrideSurface {
    fn is_empty(&self) -> bool {
        self.ordered_elements.is_empty()
            && self.ordered_components.is_empty()
            && self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
    }
}

struct SwiftCtx<'a> {
    graph: &'a PcGraph,
    options: SwiftUiOptions,
    /// Map `(file, token_name)` -> Swift qualified reference (e.g. `ThemeTokens.space04`).
    token_refs: BTreeMap<(String, String), String>,
    /// Map `(file, type_name)` -> Swift type name.
    emitted_types: Vec<String>,
    emitted_components: Vec<String>,
    previewable_components: Vec<String>,
    /// Named record structs that are arms of a discriminated union, storing their discriminator field
    /// name so the struct skips storing the redundant literal tag field (it exposes a computed `var`).
    union_arms: BTreeMap<(String, String), LoweredUnionArm>,
    uses_simd: bool,
    uses_overrides: std::cell::Cell<bool>,
}

impl<'a> SwiftCtx<'a> {
    fn new(graph: &'a PcGraph, options: SwiftUiOptions) -> Self {
        Self {
            graph,
            options,
            token_refs: BTreeMap::new(),
            emitted_types: Vec::new(),
            emitted_components: Vec::new(),
            previewable_components: Vec::new(),
            union_arms: BTreeMap::new(),
            uses_simd: false,
            uses_overrides: std::cell::Cell::new(false),
        }
    }

    fn compile(&mut self) -> Result<SwiftUiOutput, String> {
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
            if ext_mod.is_none() {
                token_enums.push_str(&format!("public enum {enum_name} {{\n"));
            }
            let mut emitted_tok_names = BTreeSet::new();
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
                        (file.clone(), key),
                        format!("{m}.{enum_name}.{swift_ident}"),
                    );
                } else {
                    let resolved = self.graph.resolve_expr(file, &tok.value);
                    let (ty, lit) = swift_token_type_and_literal(&resolved, tok.type_expr.as_ref());
                    token_enums.push_str(&format!(
                        "    public static let {swift_ident}: {ty} = {lit}\n"
                    ));
                    self.token_refs.insert(
                        (file.clone(), key),
                        format!("{enum_name}.{swift_ident}"),
                    );
                }
            }
            if ext_mod.is_none() {
                token_enums.push_str("}\n\n");
            }
        }
        body.push_str(&token_enums);

        // 4. Emit named `type` declarations across imported files first, then entry file.
        let ordered_files = self.ordered_files();
        let mut seen_type_names = BTreeSet::new();
        for file in &ordered_files {
            if external_swift_module(file).is_some() {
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

        // 5. Emit components (dependencies first, then entry components).
        let mut seen_comps = BTreeSet::new();
        for file in &ordered_files {
            if external_swift_module(file).is_some() {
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

        let mut out = String::new();
        out.push_str("// Generated by paperclip-native (SwiftUI / Swift 6)\n");
        out.push_str("import SwiftUI\n");
        if self.uses_simd {
            out.push_str("import simd\n");
        }
        for ext_mod in &external_modules {
            out.push_str(&format!("import {ext_mod}\n"));
        }
        out.push('\n');
        if self.uses_overrides.get() {
            out.push_str(SWIFT_OVERRIDES_SHIM);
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

    fn emit_component(&self, file: &str, comp: &ComponentDecl, out: &mut String) {
        let Some(ref render) = comp.render else {
            return;
        };
        let vis = if comp.is_public { "public " } else { "" };
        let name = sanitize_swift_type_name(&comp.name);
        let slots = collect_element_slots(render);
        let has_slot = !slots.is_empty();
        let override_surface = self.build_override_surface(file, comp);
        let has_overrides = !override_surface.is_empty();
        if has_overrides {
            self.uses_overrides.set(true);
        }

        // For generic slot components (`struct Name<Content: View>`), emit exclusive variant enums at
        // top level so top-level `NameOverrides` can reference them without generic arguments.
        if has_slot {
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
            self.emit_swift_overrides_struct(vis, &name, has_slot, &override_surface, out);
        }

        if has_slot {
            out.push_str(&format!("{vis}struct {name}<Content: View>: View {{\n"));
        } else {
            out.push_str(&format!("{vis}struct {name}: View {{\n"));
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

        // Manual (non-derived) boolean variants become Bool props; exclusive variant groups
        // become nested Swift enums; derived variants become computed vars!
        let mut derived_variants: Vec<(&str, &[Vec<TriggerAtom>])> = Vec::new();
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Boolean { name, triggers } => {
                    if is_prop_derived_variant(comp, v) {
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
                    if has_slot {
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

        if has_overrides {
            out.push_str(&format!("    {vis}var overrides: {name}Overrides\n"));
            init_params.push(format!("overrides: {name}Overrides = .init()"));
            init_assigns.push("        self.overrides = overrides".to_string());
        }

        if has_slot {
            out.push_str("    private let content: () -> Content\n");
            init_params.push("@ViewBuilder content: @escaping () -> Content".to_string());
            init_assigns.push("        self.content = content".to_string());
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
            out.push_str("        var set = Set<String>()\n");
            for v in &comp.variants {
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
            out.push_str("    }\n");
        }

        // Body
        out.push_str(&format!("\n    {vis}var body: some View {{\n"));
        self.emit_element_view(file, comp, render, 2, &prop_types, &override_surface, out);
        out.push_str("    }\n");
        out.push_str("}\n\n");

        // Convenience default-slot extension so `SmartCard(title: "...")` compiles cleanly without a trailing closure!
        if has_slot {
            let no_slot_params: Vec<String> = init_params
                .iter()
                .take(init_params.len().saturating_sub(1))
                .cloned()
                .collect();
            let mut forward_args: Vec<String> = comp
                .all_props()
                .into_iter()
                .map(|(_, p)| {
                    let pn = escape_swift_ident(&p.name);
                    format!("{pn}: {pn}")
                })
                .chain(comp.variants.iter().filter_map(|v| {
                    if !is_prop_derived_variant(comp, v) {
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
            if has_overrides {
                forward_args.push("overrides: overrides".to_string());
            }

            out.push_str(&format!("{vis}extension {name} where Content == AnyView {{\n"));
            out.push_str(&format!(
                "    init(\n        {}\n    ) {{\n",
                no_slot_params.join(",\n        ")
            ));
            if has_overrides {
                out.push_str("        let _pcActiveVariants: Set<String> = []\n");
            }
            out.push_str(&format!(
                "        self.init({}) {{\n            AnyView(\n",
                forward_args.join(", ")
            ));
            if let Some(first_slot) = slots.first() {
                if first_slot.fallback.is_empty() {
                    out.push_str("                EmptyView()\n");
                } else {
                    out.push_str("                Group {\n");
                    for child in first_slot.fallback {
                        self.emit_child_view(
                            file,
                            comp,
                            child,
                            5,
                            &prop_types,
                            &override_surface,
                            None,
                            out,
                        );
                    }
                    out.push_str("                }\n");
                }
            } else {
                out.push_str("                EmptyView()\n");
            }
            out.push_str("            )\n        }\n    }\n}\n\n");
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
    fn emit_child_view(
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
                self.emit_swift_typography_modifiers(comp, &typo, indent, prop_types, true, true, out);
                if self.options.instrument_bounds && !id.is_empty() {
                    out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(id)));
                }
                out.push('\n');
            }
            ChildNode::Slot { .. } => {
                out.push_str(&format!("{pad}content()\n"));
            }
            ChildNode::Insert { .. } => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_element_view(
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
            // Cross-target GPU/engine mount (e.g. `dotwork/skin` or `custom/*` portable-gpu -> pure Metal DotworkView)
            if let Some(target_doc) = self.graph.documents.get(&target_file) {
                let child_target = target_doc.effective_target();
                if !matches!(child_target, "any" | "swiftui" | "html" | "compose") {
                    let bundle_stem = std::path::Path::new(&target_file)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&target_comp.name);
                    let mut entries = Vec::new();
                    for (k, v) in &el.args {
                        let val = self.swift_expr_for_type(file, v, None);
                        entries.push(format!("\"{}\": {val}", escape_swift_str(k)));
                    }
                    let safe_stem = escape_swift_str(bundle_stem);
                    if entries.is_empty() {
                        out.push_str(&format!("{pad}DotworkView(bundle: .module(\"{safe_stem}\"))"));
                    } else {
                        out.push_str(&format!(
                            "{pad}DotworkView(bundle: .module(\"{safe_stem}\"), params: [{}])",
                            entries.join(", ")
                        ));
                    }
                    if let Some(field) = override_surface.element_parts.get(&el.id) {
                        out.push_str(&format!(
                            "\n{pad}.paperclipOverride(overrides.{}, activeVariants: _pcActiveVariants)",
                            escape_swift_ident(field)
                        ));
                    }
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
                    let arg_val = self.swift_expr_for_type(file, v, pty.as_ref());
                    call_args.push(format!("{}: {arg_val}", escape_swift_ident(k)));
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
                            call_args.push(format!("{}: {b}", escape_swift_ident(k)));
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
            if self.options.instrument_bounds && !el.id.is_empty() {
                out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
            }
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
                if self.options.instrument_bounds && !el.id.is_empty() {
                    out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
                }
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
                if self.options.instrument_bounds && !el.id.is_empty() {
                    out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
                }
                out.push('\n');
                return;
            }
            "Circle" | "Capsule" | "Rectangle" | "RoundedRectangle" => {
                let shape_ctor = if el.tag == "RoundedRectangle" {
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
                    format!("RoundedRectangle(cornerRadius: {r})")
                } else {
                    format!("{}()", el.tag)
                };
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
                if self.options.instrument_bounds && !el.id.is_empty() {
                    out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
                }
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
                if self.options.instrument_bounds && !el.id.is_empty() {
                    out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
                }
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
        let base_decls = collect_base_style_decls(el);
        let container = match el.tag.as_str() {
            "VStack" | "HStack" | "ZStack" | "Group" | "ScrollView" => el.tag.as_str(),
            _ => {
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
            ("ScrollView", _) => {
                let horiz = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "axis" || k == "axes")
                    .and_then(|(_, v)| v.as_str_like())
                    .is_some_and(|s| s.eq_ignore_ascii_case("horizontal"));
                if horiz {
                    "ScrollView(.horizontal, showsIndicators: false)".to_string()
                } else {
                    "ScrollView(.vertical, showsIndicators: false)".to_string()
                }
            }
            (other, _) => other.to_string(),
        };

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
        if self.options.instrument_bounds && !el.id.is_empty() {
            out.push_str(&format!("\n{pad}.dwTrackRect(\"{}\")", escape_swift_str(&el.id)));
        }
        out.push('\n');
    }

    fn emit_style_modifiers(&self, target: StyleModifierTarget<'_>, out: &mut String) {
        let StyleModifierTarget {
            file,
            comp,
            el,
            indent,
            prop_types,
            override_surface,
        } = target;
        let pad = "    ".repeat(indent);

        if let Some(expr_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["padding"],
            PrimitiveType::Insets,
            "EdgeInsets()",
            prop_types,
        ) {
            out.push_str(&format!("\n{pad}.padding({expr_s})"));
        }

        let width_is_full_pct = matches!(
            collect_style_property_layers(el, &["width"]).0,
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
            out.push_str(&format!("\n{pad}.frame(width: {w})"));
        }
        let height_is_full_pct = matches!(
            collect_style_property_layers(el, &["height"]).0,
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
            out.push_str(&format!("\n{pad}.frame(height: {h})"));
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
        if !is_shape {
            if let Some(bg_s) = self.swift_layered_style_expr(
                file,
                comp,
                el,
                &["background", "backgroundColor"],
                PrimitiveType::Color,
                "Color.clear",
                prop_types,
            ) {
                out.push_str(&format!("\n{pad}.background({bg_s})"));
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
            out.push_str(&format!("\n{pad}.foregroundStyle({fg_s})"));
            true
        } else {
            false
        };

        let typo = extract_typography(self.graph, file, &el.styles);
        self.emit_swift_typography_modifiers(comp, &typo, indent, prop_types, !emitted_fg, false, out);

        let radius_expr = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["borderRadius", "border-radius"],
            PrimitiveType::Length,
            "0",
            prop_types,
        );
        if let Some(ref r) = radius_expr {
            out.push_str(&format!(
                "\n{pad}.clipShape(RoundedRectangle(cornerRadius: {r}))"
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
        if has_border_style && prop_types.contains_key("border") {
            let r = radius_expr.as_deref().unwrap_or("0");
            out.push_str(&format!(
                "\n{pad}.overlay {{\n{pad}    if let border = border {{\n{pad}        RoundedRectangle(cornerRadius: {r})\n{pad}            .stroke(border.color, lineWidth: border.width)\n{pad}    }}\n{pad}}}"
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
            let r = radius_expr.as_deref().unwrap_or("0");
            let bw_s = self
                .swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["borderWidth", "border-width"],
                    PrimitiveType::Length,
                    "1",
                    prop_types,
                )
                .unwrap_or_else(|| "1".to_string());
            out.push_str(&format!(
                "\n{pad}.overlay(\n{pad}    RoundedRectangle(cornerRadius: {r})\n{pad}        .stroke({bc_s}, lineWidth: {bw_s})\n{pad})"
            ));
        }

        if let Some(op_s) = self.swift_layered_style_expr(
            file,
            comp,
            el,
            &["opacity"],
            PrimitiveType::Number,
            "1.0",
            prop_types,
        ) {
            out.push_str(&format!("\n{pad}.opacity({op_s})"));
        }

        if let Some(field) = override_surface.element_parts.get(&el.id) {
            out.push_str(&format!(
                "\n{pad}.paperclipOverride(overrides.{}, activeVariants: _pcActiveVariants)",
                escape_swift_ident(field)
            ));
        }
    }

    fn build_override_surface(&self, file: &str, comp: &ComponentDecl) -> SwiftOverrideSurface {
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
                                    || tc.variants.iter().any(|v| !is_prop_derived_variant(tc, v))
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
            if is_prop_derived_variant(comp, v) {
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

    fn emit_swift_overrides_struct(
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

    fn swift_overrides_expr(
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

        for (field_raw, node_ov) in &resolved.elements {
            let field = swift_camel_ident(field_raw);
            if !surface.ordered_elements.contains(&field) {
                continue;
            }
            if let Some(part_expr) =
                self.swift_part_override_expr(caller_file, target_comp, node_ov, prop_types)
            {
                args.push(format!("{}: {part_expr}", escape_swift_ident(&field)));
            }
        }

        for (field_raw, child_ov) in &resolved.children {
            let field = swift_camel_ident(field_raw);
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
                    args.push(format!("{}: {child_expr}", escape_swift_ident(&field)));
                }
            }
        }

        if !resolved.root_variants.is_empty() {
            let acts =
                paperclip::resolve_variant_activations(target_comp, &resolved.root_variants);
            for (vname, is_on) in acts.bool_variants {
                if let Some(vfield) = surface.bool_variants.get(&vname) {
                    args.push(format!("{}: {is_on}", escape_swift_ident(vfield)));
                }
            }
            for (group, state) in acts.exclusive_variants {
                if let Some((gfield, _)) = surface.exclusive_variants.get(&group) {
                    args.push(format!(
                        "{}: .{}",
                        escape_swift_ident(gfield),
                        swift_case_ident(&state)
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

    fn swift_part_override_expr(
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

    fn swift_style_patch_expr(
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
            let expr = self.swift_style_value(caller_file, comp, v, PrimitiveType::Color, prop_types);
            fields.push(format!("background: {expr}"));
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

    fn emit_swift_typography_modifiers(
        &self,
        comp: &ComponentDecl,
        typo: &ResolvedTypography<'_>,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        emit_color: bool,
        is_text_node: bool,
        out: &mut String,
    ) {
        if typo.is_empty() {
            return;
        }
        let pad = "    ".repeat(indent);

        let weight_tok = typo.font_weight.map(swift_font_weight);
        let family_lower = typo
            .font_family
            .as_deref()
            .map(|f| f.trim().to_ascii_lowercase());
        match family_lower.as_deref() {
            Some("monospace" | "ui-monospace" | "sf mono" | "menlo" | "courier") => {
                let sz = format_num(typo.font_size_pt.unwrap_or(14.0));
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
                let sz = format_num(typo.font_size_pt.unwrap_or(14.0));
                if let Some(w) = weight_tok {
                    out.push_str(&format!(
                        "\n{pad}.font(.system(size: {sz}, weight: {w}, design: .serif))"
                    ));
                } else {
                    out.push_str(&format!("\n{pad}.font(.system(size: {sz}, design: .serif))"));
                }
            }
            None | Some("system-ui" | "sans-serif" | "-apple-system" | "sf pro") => {
                if let Some(sz_val) = typo.font_size_pt {
                    let sz = format_num(sz_val);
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
                    let sz = format_num(typo.font_size_pt.unwrap_or(14.0));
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

        if emit_color {
            if let Some(ref c) = typo.color {
                let fg_s =
                    self.swift_style_value(&c.file, comp, c.expr, PrimitiveType::Color, prop_types);
                out.push_str(&format!("\n{pad}.foregroundStyle({fg_s})"));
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
    }

    #[allow(clippy::too_many_arguments)]
    fn swift_layered_style_expr(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        aliases: &[&str],
        prim: PrimitiveType,
        fallback_if_no_base: &str,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
    ) -> Option<String> {
        let (base, overrides) = collect_style_property_layers(el, aliases);
        let valid_overrides: Vec<(String, String)> = overrides
            .into_iter()
            .filter(|ov| !expr_references_optional_prop(comp, ov.value))
            .filter_map(|ov| {
                let cond = swift_variant_combos_cond(comp, ov.variant_combos)?;
                let val = self.swift_style_value(file, comp, ov.value, prim, prop_types);
                Some((cond, val))
            })
            .collect();

        if base.is_none() && valid_overrides.is_empty() {
            return None;
        }
        let mut acc = base
            .map(|e| self.swift_style_value(file, comp, e, prim, prop_types))
            .unwrap_or_else(|| fallback_if_no_base.to_string());
        for (cond, val) in valid_overrides {
            acc = format!("({cond} ? {val} : {acc})");
        }
        Some(acc)
    }

    fn swift_style_value(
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

    fn find_union_switch_for_element(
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

    fn swift_trigger_expr(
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
                    .filter_map(|atom| match atom {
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

    fn prop_path_is_enum(&self, file: &str, comp: &ComponentDecl, segments: &[String]) -> bool {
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

    fn swift_type_for_expr(&self, ty: &TypeExpr) -> String {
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

    fn swift_expr_for_type(
        &self,
        file: &str,
        expr: &Expr,
        ty: Option<&TypeExpr>,
    ) -> String {
        // Preserve symbolic token references (`var(theme.space04)` -> `ThemeTokens.space04`)!
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                let key = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tok.name.clone());
                if let Some(swift_ref) = self
                    .token_refs
                    .get(&(tok_file.clone(), key))
                    .or_else(|| self.token_refs.get(&(tok_file, tok.name.clone())))
                {
                    return swift_ref.clone();
                }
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
                    if let Some(n) = expr.as_f64() {
                        return format!("CGFloat({})", format_num(n));
                    }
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
                PrimitiveType::String | PrimitiveType::Asset => {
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

    fn swift_record_init_args(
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

    fn swift_insets_expr(&self, file: &str, expr: &Expr) -> String {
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

fn swift_primitive_type(p: PrimitiveType) -> &'static str {
    match p {
        PrimitiveType::String | PrimitiveType::Asset => "String",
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

fn infer_swift_type_from_default(def: Option<&Expr>) -> String {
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

fn swift_token_type_and_literal(expr: &Expr, ty: Option<&TypeExpr>) -> (&'static str, String) {
    if let Some(TypeExpr::Primitive { primitive }) = ty {
        if *primitive == PrimitiveType::Color {
            return ("Color", swift_color_literal(expr));
        }
        if *primitive == PrimitiveType::Length {
            return ("CGFloat", format_num(expr.as_f64().unwrap_or(0.0)));
        }
    }
    match expr {
        Expr::HexColor(_) => ("Color", swift_color_literal(expr)),
        Expr::FunctionCall { name, .. } if name == "rgba" || name == "rgb" => {
            ("Color", swift_color_literal(expr))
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

fn swift_color_literal(expr: &Expr) -> String {
    match expr {
        Expr::HexColor(h) => {
            let (r, g, b, a) = parse_hex_rgba(h);
            format!(
                "Color(red: {r:.4}, green: {g:.4}, blue: {b:.4}, opacity: {a:.4})"
            )
        }
        Expr::FunctionCall { name, args } if name == "rgba" || name == "rgb" => {
            let r = args.first().and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0;
            let g = args.get(1).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0;
            let b = args.get(2).and_then(|a| a.value.as_f64()).unwrap_or(0.0) / 255.0;
            let a = args.get(3).and_then(|a| a.value.as_f64()).unwrap_or(1.0);
            format!(
                "Color(red: {r:.4}, green: {g:.4}, blue: {b:.4}, opacity: {a:.4})"
            )
        }
        _ => "Color.clear".to_string(),
    }
}

fn type_expr_uses_vec3(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Primitive {
            primitive: PrimitiveType::Vec3,
        } => true,
        TypeExpr::Optional { inner } | TypeExpr::Array { element: inner } => {
            type_expr_uses_vec3(inner)
        }
        TypeExpr::Tuple { elements } | TypeExpr::Union { variants: elements } => {
            elements.iter().any(type_expr_uses_vec3)
        }
        TypeExpr::Record { fields } => fields.iter().any(|f| type_expr_uses_vec3(&f.ty)),
        _ => false,
    }
}

fn token_enum_name_for_file(file: &str) -> String {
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

fn sanitize_swift_type_name(name: &str) -> String {
    let p = pascal_case(name);
    if p.is_empty() {
        "GeneratedType".to_string()
    } else {
        p
    }
}

fn swift_camel_ident(s: &str) -> String {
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
    escape_swift_ident(&out)
}

fn swift_case_ident(tag: &str) -> String {
    swift_camel_ident(tag)
}

fn escape_swift_ident(s: &str) -> String {
    const SWIFT_KEYWORDS: &[&str] = &[
        "default", "class", "struct", "enum", "func", "var", "let", "in", "for", "if", "else",
        "switch", "case", "return", "import", "public", "private", "internal", "static", "self",
        "Self", "true", "false", "nil", "where", "typealias", "protocol", "extension", "init",
        "as", "is", "try", "catch", "throw", "repeat", "while", "break", "continue", "operator",
    ];
    if SWIFT_KEYWORDS.contains(&s) {
        format!("`{s}`")
    } else {
        s.to_string()
    }
}

fn swift_variant_combos_cond(comp: &ComponentDecl, combos: &[Vec<String>]) -> Option<String> {
    let or_parts: Vec<String> = combos
        .iter()
        .filter_map(|group| {
            let and_parts: Vec<String> = group
                .iter()
                .filter_map(|vname| {
                    for vd in &comp.variants {
                        match &vd.kind {
                            VariantKind::Boolean { name, .. } if name == vname => {
                                return Some(escape_swift_ident(name));
                            }
                            VariantKind::Exclusive { group, states, .. }
                                if states.iter().any(|s| s == vname) =>
                            {
                                return Some(format!(
                                    "{} == .{}",
                                    escape_swift_ident(group),
                                    swift_case_ident(vname)
                                ));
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

fn swift_font_weight(weight: u16) -> &'static str {
    match weight {
        0..=149 => ".ultraLight",
        150..=249 => ".thin",
        250..=349 => ".light",
        350..=449 => ".regular",
        450..=549 => ".medium",
        550..=649 => ".semibold",
        650..=749 => ".bold",
        750..=849 => ".heavy",
        _ => ".black",
    }
}

fn escape_swift_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            other => out.push(other),
        }
    }
    out
}

const SWIFT_OVERRIDES_SHIM: &str = r#"// Paperclip Universal Override Adapter (SwiftUI)
public struct PaperclipStylePatch: Sendable {
    public var color: Color?
    public var background: Color?
    public var opacity: Double?
    public var fontSize: CGFloat?
    public var cornerRadius: CGFloat?
    public var padding: EdgeInsets?
    public var width: CGFloat?
    public var height: CGFloat?
    public var borderColor: Color?
    public var borderWidth: CGFloat?
    public var hidden: Bool?

    public init(
        color: Color? = nil,
        background: Color? = nil,
        opacity: Double? = nil,
        fontSize: CGFloat? = nil,
        cornerRadius: CGFloat? = nil,
        padding: EdgeInsets? = nil,
        width: CGFloat? = nil,
        height: CGFloat? = nil,
        borderColor: Color? = nil,
        borderWidth: CGFloat? = nil,
        hidden: Bool? = nil
    ) {
        self.color = color
        self.background = background
        self.opacity = opacity
        self.fontSize = fontSize
        self.cornerRadius = cornerRadius
        self.padding = padding
        self.width = width
        self.height = height
        self.borderColor = borderColor
        self.borderWidth = borderWidth
        self.hidden = hidden
    }

    public func merged(with other: PaperclipStylePatch) -> PaperclipStylePatch {
        PaperclipStylePatch(
            color: other.color ?? color,
            background: other.background ?? background,
            opacity: other.opacity ?? opacity,
            fontSize: other.fontSize ?? fontSize,
            cornerRadius: other.cornerRadius ?? cornerRadius,
            padding: other.padding ?? padding,
            width: other.width ?? width,
            height: other.height ?? height,
            borderColor: other.borderColor ?? borderColor,
            borderWidth: other.borderWidth ?? borderWidth,
            hidden: other.hidden ?? hidden
        )
    }
}

public struct PaperclipPartOverride: Sendable {
    public var text: String?
    public var style: PaperclipStylePatch
    public var variantStyles: [String: PaperclipStylePatch]
    public var attrs: [String: String]

    public init(
        text: String? = nil,
        style: PaperclipStylePatch = .init(),
        variantStyles: [String: PaperclipStylePatch] = [:],
        attrs: [String: String] = [:]
    ) {
        self.text = text
        self.style = style
        self.variantStyles = variantStyles
        self.attrs = attrs
    }

    public static func merge(
        _ base: PaperclipPartOverride?,
        with other: PaperclipPartOverride?
    ) -> PaperclipPartOverride? {
        guard let base else { return other }
        guard let other else { return base }
        var mergedVariants = base.variantStyles
        for (k, v) in other.variantStyles {
            mergedVariants[k] = mergedVariants[k]?.merged(with: v) ?? v
        }
        var mergedAttrs = base.attrs
        for (k, v) in other.attrs {
            mergedAttrs[k] = v
        }
        return PaperclipPartOverride(
            text: other.text ?? base.text,
            style: base.style.merged(with: other.style),
            variantStyles: mergedVariants,
            attrs: mergedAttrs
        )
    }

    public func resolvedStyle(activeVariants: Set<String>) -> PaperclipStylePatch {
        var patch = style
        for combo in variantStyles.keys.sorted() {
            if let vPatch = variantStyles[combo] {
                let parts = combo.split(separator: "+").map(String.init)
                if !parts.isEmpty && parts.allSatisfy({ activeVariants.contains($0) }) {
                    patch = patch.merged(with: vPatch)
                }
            }
        }
        return patch
    }
}

private struct PaperclipStylePatchModifier: ViewModifier {
    let patch: PaperclipStylePatch
    let attrs: [String: String]

    @ViewBuilder
    func body(content: Content) -> some View {
        if patch.hidden == true {
            EmptyView()
        } else {
            content
                .modifier(PaperclipOptPadding(insets: patch.padding))
                .modifier(PaperclipOptFrame(width: patch.width, height: patch.height))
                .modifier(PaperclipOptFont(size: patch.fontSize))
                .modifier(PaperclipOptColor(color: patch.color))
                .modifier(PaperclipOptBackground(color: patch.background, radius: patch.cornerRadius))
                .modifier(PaperclipOptBorder(color: patch.borderColor, width: patch.borderWidth, radius: patch.cornerRadius))
                .modifier(PaperclipOptOpacity(opacity: patch.opacity))
                .modifier(PaperclipOptAttrs(attrs: attrs))
        }
    }
}

private struct PaperclipOptPadding: ViewModifier {
    let insets: EdgeInsets?
    @ViewBuilder func body(content: Content) -> some View {
        if let insets { content.padding(insets) } else { content }
    }
}

private struct PaperclipOptFrame: ViewModifier {
    let width: CGFloat?
    let height: CGFloat?
    @ViewBuilder func body(content: Content) -> some View {
        if width != nil || height != nil { content.frame(width: width, height: height) } else { content }
    }
}

private struct PaperclipOptFont: ViewModifier {
    let size: CGFloat?
    @ViewBuilder func body(content: Content) -> some View {
        if let size { content.font(.system(size: size)) } else { content }
    }
}

private struct PaperclipOptColor: ViewModifier {
    let color: Color?
    @ViewBuilder func body(content: Content) -> some View {
        if let color { content.foregroundStyle(color) } else { content }
    }
}

private struct PaperclipOptBackground: ViewModifier {
    let color: Color?
    let radius: CGFloat?
    @ViewBuilder func body(content: Content) -> some View {
        if let color, let radius {
            content.background(color).clipShape(RoundedRectangle(cornerRadius: radius))
        } else if let color {
            content.background(color)
        } else if let radius {
            content.clipShape(RoundedRectangle(cornerRadius: radius))
        } else {
            content
        }
    }
}

private struct PaperclipOptBorder: ViewModifier {
    let color: Color?
    let width: CGFloat?
    let radius: CGFloat?
    @ViewBuilder func body(content: Content) -> some View {
        if let color {
            content.overlay(RoundedRectangle(cornerRadius: radius ?? 0).stroke(color, lineWidth: width ?? 1))
        } else {
            content
        }
    }
}

private struct PaperclipOptOpacity: ViewModifier {
    let opacity: Double?
    @ViewBuilder func body(content: Content) -> some View {
        if let opacity { content.opacity(opacity) } else { content }
    }
}

private struct PaperclipOptAttrs: ViewModifier {
    let attrs: [String: String]
    @ViewBuilder func body(content: Content) -> some View {
        if let label = attrs["aria-label"] ?? attrs["accessibilityLabel"] {
            content.accessibilityLabel(Text(label))
        } else {
            content
        }
    }
}

private extension View {
    @ViewBuilder
    func paperclipOverride(
        _ override: PaperclipPartOverride?,
        activeVariants: Set<String>
    ) -> some View {
        if let override {
            modifier(
                PaperclipStylePatchModifier(
                    patch: override.resolvedStyle(activeVariants: activeVariants),
                    attrs: override.attrs
                )
            )
        } else {
            self
        }
    }
}
"#;

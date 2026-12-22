use super::*;

/// Configurable mount element codegen for cross-target components embedded inside HTML/React.
///
/// Defaults to renderer-neutral `<PaperclipMount />` (`@paperclip/mount`) and `<paperclip-mount>`
/// so `paperclip-html` has zero host-framework coupling. Host adapters supply their own runtime
/// component/tag, optional bundle asset extension, per-target overrides, and child-owned
/// [`MountInterface`] metadata via [`emit_react_tsx_with`] / [`emit_html_preview_with`].
#[derive(Debug, Clone, PartialEq)]
pub struct MountCodegen {
    pub react_import: String,
    pub react_component: String,
    pub html_tag: String,
    /// Optional compiled asset extension (e.g. `".bundle"`) — when set, emits `src={new URL(...)}`
    /// in React and `src="./<stem><ext>"` in HTML preview.
    pub bundle_extension: Option<String>,
    /// Optional direct ESM engine module import path (e.g. `"../engines/liquid-glass/engine"`) —
    /// when set, React codegen imports the engine module directly and passes `engine={<ident>}`
    /// so Vite/Next/Webpack bundle and HMR the custom renderer with zero export-copy drift.
    pub esm_module_import: Option<String>,
    /// Optional `PropDecl.constraints` key whose presence routes a binding into a `roles` map
    /// (resolved as CSS `var(--<canonical>)` for `BindingSource::Token`).
    pub role_constraint_key: Option<String>,
    /// Optional per-target overrides so one HTML file can mix multiple foreign runtimes/widgets.
    pub per_target: BTreeMap<String, MountCodegen>,
    /// Child-owned [`MountInterface`] table keyed by `"<source_file>::<component_name>"`
    /// (provides `bind` key remapping, role tags, and scene names without leaking into HTML).
    pub mount_interfaces: BTreeMap<String, MountInterface>,
}

impl Default for MountCodegen {
    fn default() -> Self {
        Self {
            react_import: "@paperclip/mount".to_string(),
            react_component: "PaperclipMount".to_string(),
            html_tag: "paperclip-mount".to_string(),
            bundle_extension: None,
            esm_module_import: None,
            role_constraint_key: None,
            per_target: BTreeMap::new(),
            mount_interfaces: BTreeMap::new(),
        }
    }
}

impl MountCodegen {
    pub fn resolve_for_target(&self, target: &str) -> &MountCodegen {
        self.per_target.get(target).unwrap_or(self)
    }

    pub fn interface_for(&self, source_file: &str, component_name: &str) -> Option<&MountInterface> {
        let key = format!("{source_file}::{component_name}");
        self.mount_interfaces.get(&key)
    }
}

/// Codegen options for React/TSX output.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReactCodegenOptions {
    pub mount: MountCodegen,
    /// When `false` (default, matching original Paperclip), children inside `slot name { ... }`
    /// are design-time canvas previews only and omitted in production JSX (`{props.name}`).
    /// When `true`, compiled JSX falls back to them at runtime (`{props.name ?? (<>...</>)}`).
    pub slot_fallbacks_at_runtime: bool,
    /// Extension appended to relative `.pc` module imports (defaults to `".tsx"` when `None`).
    /// Published npm package builds (`dotwork build --package`) set this to `Some(".js")`.
    pub relative_pc_import_ext: Option<String>,
    /// When `Some(rel_file)` (dev-only), emits a single compact `data-pc-id="<file>#<source_id>"`
    /// attribute (plus `data-pc-inst="<file>#<inst_id>"` on component calls) that indexes directly
    /// into [`paperclip::source_map::PcSourceMap`] for exact line/column spans, semantic layer
    /// names, and AST expression traversal. Strictly `None` by default (0 bytes in production).
    pub dev_provenance_file: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) enum NamedTargetKind {
    HtmlTag(String),
    ComponentRef(String),
}

#[derive(Default)]
pub(super) struct ComponentReactMeta {
    pub(super) slots: BTreeSet<String>,
    pub(super) named_nodes: BTreeMap<String, NamedTargetKind>,
    pub(super) source_id_to_prop: BTreeMap<String, String>,
    pub(super) signal_forwards: BTreeMap<String, Vec<paperclip::SignalForward>>,
    pub(super) signal_names: Vec<String>,
    pub(super) signal_params: BTreeMap<String, Vec<String>>,
    pub(super) signal_param_names: BTreeMap<String, Vec<String>>,
}

/// Deduplicated table mapping `(module_src, export_name, is_default)` to collision-free local JS
/// identifiers for caller-site external component & icon-symbol imports.
#[derive(Debug, Default)]
pub(super) struct ExternalImportTable {
    pub(super) reserved: BTreeSet<String>,
    /// `(src, export_name, is_default) -> local_ident`
    pub(super) locals: BTreeMap<(String, String, bool), String>,
}

impl ExternalImportTable {
    pub(super) fn from_output(output: &HtmlCssOutput, include_slot_fallbacks: bool) -> Self {
        let mut tbl = Self::default();
        tbl.reserved.insert("React".to_string());
        for c in &output.components {
            tbl.reserved.insert(c.name.clone());
        }
        for imp in &output.imports {
            tbl.reserved.insert(imp.namespace.clone());
        }
        for (tok, _) in &output.public_tokens {
            tbl.reserved.insert(tok.clone());
        }
        for st in &output.public_styles {
            tbl.reserved.insert(st.name.clone());
        }
        for comp in &output.components {
            tbl.collect_node(&comp.root, include_slot_fallbacks);
        }
        tbl
    }

    pub(super) fn alloc(&mut self, src: &str, export_name: &str, is_default: bool) -> String {
        let key = (src.to_string(), export_name.to_string(), is_default);
        if let Some(existing) = self.locals.get(&key) {
            return existing.clone();
        }
        let candidate = if is_safe_js_ident(export_name) && !self.reserved.contains(export_name) {
            export_name.to_string()
        } else {
            let base = format!("_ext_{}", sanitize_ident(export_name));
            let mut name = base.clone();
            let mut n = 2usize;
            while self.reserved.contains(&name) {
                name = format!("{base}_{n}");
                n += 1;
            }
            name
        };
        self.reserved.insert(candidate.clone());
        self.locals.insert(key, candidate.clone());
        candidate
    }

    pub(super) fn local_ident(&self, src: &str, export_name: &str, is_default: bool) -> String {
        self.locals
            .get(&(src.to_string(), export_name.to_string(), is_default))
            .cloned()
            .unwrap_or_else(|| export_name.to_string())
    }

    pub(super) fn collect_children(&mut self, children: &[HtmlNode], include_slot_fallbacks: bool) {
        let mut slot_depth = 0usize;
        for ch in children {
            match ch {
                HtmlNode::SlotStart { .. } => slot_depth += 1,
                HtmlNode::SlotEnd { .. } => slot_depth = slot_depth.saturating_sub(1),
                other => {
                    if slot_depth == 0 || include_slot_fallbacks {
                        self.collect_node(other, include_slot_fallbacks);
                    }
                }
            }
        }
    }

    pub(super) fn collect_node(&mut self, node: &HtmlNode, include_slot_fallbacks: bool) {
        match node {
            HtmlNode::Element {
                react_instance,
                children,
                ..
            } => {
                if let Some(call) = react_instance {
                    if let Some(ref ext) = call.external_script {
                        self.alloc(&ext.src, &ext.export_name, ext.is_default);
                    }
                    for (sym_pkg, sym_name) in call.external_symbol_args.values() {
                        self.alloc(sym_pkg, sym_name, false);
                    }
                    for slot_nodes in call.slots.values() {
                        self.collect_children(slot_nodes, include_slot_fallbacks);
                    }
                    return;
                }
                self.collect_children(children, include_slot_fallbacks);
            }
            HtmlNode::MountedTarget { children, .. } => {
                self.collect_children(children, include_slot_fallbacks);
            }
            HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
        }
    }

    pub(super) fn emit_imports(&self, out: &mut String, type_only: bool, filter_locals: Option<&BTreeSet<String>>) {
        let mut defaults_by_src: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut named_by_src: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for ((src, export_name, is_default), local) in &self.locals {
            if let Some(allowed) = filter_locals {
                if !allowed.contains(local) {
                    continue;
                }
            }
            if *is_default {
                defaults_by_src.entry(src.as_str()).or_default().push(local.as_str());
            } else {
                named_by_src
                    .entry(src.as_str())
                    .or_default()
                    .push((export_name.as_str(), local.as_str()));
            }
        }
        let kw = if type_only { "import type" } else { "import" };
        let mut all_srcs: BTreeSet<&str> = BTreeSet::new();
        all_srcs.extend(defaults_by_src.keys().copied());
        all_srcs.extend(named_by_src.keys().copied());
        for src in all_srcs {
            let safe_src = serde_json::to_string(src).unwrap_or_else(|_| "\"\"".to_string());
            if let Some(defs) = defaults_by_src.get(src) {
                for local in defs {
                    out.push_str(&format!("{kw} {local} from {safe_src};\n"));
                }
            }
            if let Some(named) = named_by_src.get(src) {
                let specifiers: Vec<String> = named
                    .iter()
                    .map(|(exp, loc)| {
                        if exp == loc {
                            (*exp).to_string()
                        } else {
                            format!("{exp} as {loc}")
                        }
                    })
                    .collect();
                out.push_str(&format!("{kw} {{ {} }} from {safe_src};\n", specifiers.join(", ")));
            }
        }
    }
}

pub(super) fn collect_component_react_meta(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    meta: &mut ComponentReactMeta,
) {
    let mut raw: Vec<(Vec<String>, String, NamedTargetKind)> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    collect_component_react_meta_raw(
        node,
        include_slot_fallbacks,
        ext_imports,
        &mut path,
        &mut meta.slots,
        &mut raw,
    );

    let mut leaf_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (p, _, _) in &raw {
        if let Some(leaf) = p.last() {
            *leaf_counts.entry(leaf.clone()).or_insert(0) += 1;
        }
    }

    let mut used_fields: BTreeSet<String> = BTreeSet::new();
    for (name_path, source_id, kind) in raw {
        let leaf = name_path.last().cloned().unwrap_or_default();
        let candidate = if leaf_counts.get(&leaf).copied().unwrap_or(0) <= 1 {
            leaf.clone()
        } else {
            let trimmed: &[String] =
                if name_path.len() > 2 && name_path.first().map(String::as_str) == Some("root") {
                    &name_path[1..]
                } else {
                    &name_path
                };
            trimmed.join("_")
        };
        let mut field_name = candidate;
        let mut suffix = 2usize;
        while !used_fields.insert(field_name.clone()) {
            field_name = format!("{leaf}_{suffix}");
            suffix += 1;
        }
        meta.named_nodes.insert(field_name.clone(), kind);
        meta.source_id_to_prop.insert(source_id, field_name);
    }
}

pub(super) fn collect_children_react_meta(
    children: &[HtmlNode],
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    path: &mut Vec<String>,
    slots: &mut BTreeSet<String>,
    out: &mut Vec<(Vec<String>, String, NamedTargetKind)>,
) {
    let mut slot_depth = 0usize;
    for ch in children {
        match ch {
            HtmlNode::SlotStart { name, .. } => {
                if slot_depth == 0 || include_slot_fallbacks {
                    slots.insert(name.clone());
                }
                slot_depth += 1;
            }
            HtmlNode::SlotEnd { .. } => {
                slot_depth = slot_depth.saturating_sub(1);
            }
            other => {
                if slot_depth == 0 || include_slot_fallbacks {
                    collect_component_react_meta_raw(
                        other,
                        include_slot_fallbacks,
                        ext_imports,
                        path,
                        slots,
                        out,
                    );
                }
            }
        }
    }
}

pub(super) fn collect_component_react_meta_raw(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    ext_imports: &ExternalImportTable,
    path: &mut Vec<String>,
    slots: &mut BTreeSet<String>,
    out: &mut Vec<(Vec<String>, String, NamedTargetKind)>,
) {
    match node {
        HtmlNode::Element {
            source_id,
            tag,
            name,
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                let pushed = if let Some(ref inst_name) = call.instance_name {
                    path.push(inst_name.clone());
                    let qualified = if let Some(ref ext) = call.external_script {
                        ext_imports.local_ident(&ext.src, &ext.export_name, ext.is_default)
                    } else {
                        match &call.import_namespace {
                            Some(ns) => format!("{ns}.{}", call.component_name),
                            None => call.component_name.clone(),
                        }
                    };
                    out.push((
                        path.clone(),
                        source_id.clone(),
                        NamedTargetKind::ComponentRef(qualified),
                    ));
                    true
                } else {
                    false
                };
                for slot_children in call.slots.values() {
                    collect_children_react_meta(
                        slot_children,
                        include_slot_fallbacks,
                        ext_imports,
                        path,
                        slots,
                        out,
                    );
                }
                if pushed {
                    path.pop();
                }
                // Stop descent into inlined child component internals
                return;
            }
            let pushed = if let Some(ref el_name) = name {
                path.push(el_name.clone());
                out.push((
                    path.clone(),
                    source_id.clone(),
                    NamedTargetKind::HtmlTag(tag.clone()),
                ));
                true
            } else {
                false
            };
            collect_children_react_meta(
                children,
                include_slot_fallbacks,
                ext_imports,
                path,
                slots,
                out,
            );
            if pushed {
                path.pop();
            }
        }
        HtmlNode::SlotStart { name, .. } => {
            slots.insert(name.clone());
        }
        HtmlNode::MountedTarget { children, .. } => {
            collect_children_react_meta(
                children,
                include_slot_fallbacks,
                ext_imports,
                path,
                slots,
                out,
            );
        }
        HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

pub(super) fn html_attr_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "React.AnchorHTMLAttributes<HTMLAnchorElement>",
        "button" => "React.ButtonHTMLAttributes<HTMLButtonElement>",
        "dialog" => "React.DialogHTMLAttributes<HTMLDialogElement>",
        "form" => "React.FormHTMLAttributes<HTMLFormElement>",
        "img" => "React.ImgHTMLAttributes<HTMLImageElement>",
        "input" => "React.InputHTMLAttributes<HTMLInputElement>",
        "label" => "React.LabelHTMLAttributes<HTMLLabelElement>",
        "select" => "React.SelectHTMLAttributes<HTMLSelectElement>",
        "textarea" => "React.TextareaHTMLAttributes<HTMLTextAreaElement>",
        "video" => "React.VideoHTMLAttributes<HTMLVideoElement>",
        "canvas" => "React.CanvasHTMLAttributes<HTMLCanvasElement>",
        "svg" => "React.SVGAttributes<SVGSVGElement>",
        _ => "React.HTMLAttributes<HTMLElement>",
    }
}

pub(super) fn html_ref_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "React.RefAttributes<HTMLAnchorElement>",
        "button" => "React.RefAttributes<HTMLButtonElement>",
        "dialog" => "React.RefAttributes<HTMLDialogElement>",
        "form" => "React.RefAttributes<HTMLFormElement>",
        "img" => "React.RefAttributes<HTMLImageElement>",
        "input" => "React.RefAttributes<HTMLInputElement>",
        "label" => "React.RefAttributes<HTMLLabelElement>",
        "select" => "React.RefAttributes<HTMLSelectElement>",
        "textarea" => "React.RefAttributes<HTMLTextAreaElement>",
        "video" => "React.RefAttributes<HTMLVideoElement>",
        "canvas" => "React.RefAttributes<HTMLCanvasElement>",
        "svg" => "React.RefAttributes<SVGSVGElement>",
        _ => "React.RefAttributes<HTMLElement>",
    }
}

pub(super) fn html_element_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "a" => "HTMLAnchorElement",
        "button" => "HTMLButtonElement",
        "dialog" => "HTMLDialogElement",
        "form" => "HTMLFormElement",
        "img" => "HTMLImageElement",
        "input" => "HTMLInputElement",
        "label" => "HTMLLabelElement",
        "select" => "HTMLSelectElement",
        "textarea" => "HTMLTextAreaElement",
        "video" => "HTMLVideoElement",
        "canvas" => "HTMLCanvasElement",
        "svg" => "SVGSVGElement",
        _ => "HTMLElement",
    }
}

pub(super) fn component_root_tag(comp: &LoweredComponent) -> Option<&str> {
    match &comp.root {
        HtmlNode::Element {
            tag,
            react_instance: None,
            ..
        } => Some(tag.as_str()),
        _ => None,
    }
}

pub(super) fn strip_ts_ext(src: &str) -> &str {
    src.strip_suffix(".tsx")
        .or_else(|| src.strip_suffix(".ts"))
        .unwrap_or(src)
}

pub(super) fn react_script_for_component(comp: &LoweredComponent) -> Option<&LoweredScript> {
    comp.scripts
        .iter()
        .find(|s| s.target == "react" || s.target == "tsx")
}

#[derive(Default)]
pub(super) struct TsTypeUsage {
    pub(super) used_namespaces: BTreeSet<String>,
    pub(super) uses_len: bool,
    pub(super) uses_angle: bool,
    pub(super) uses_insets: bool,
}

pub(super) fn collect_ts_type_usage(ty: &TypeExpr, import_aliases: &BTreeSet<String>, out: &mut TsTypeUsage) {
    match ty {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::Length => out.uses_len = true,
            PrimitiveType::Angle => out.uses_angle = true,
            PrimitiveType::Insets => {
                out.uses_insets = true;
                out.uses_len = true;
            }
            _ => {}
        },
        TypeExpr::Named { path } => {
            if path.segments.len() >= 2 && import_aliases.contains(&path.segments[0]) {
                out.used_namespaces.insert(path.segments[0].clone());
            }
        }
        TypeExpr::Record { fields } => {
            for f in fields {
                collect_ts_type_usage(&f.ty, import_aliases, out);
            }
        }
        TypeExpr::Array { element } => collect_ts_type_usage(element, import_aliases, out),
        TypeExpr::Tuple { elements } => {
            for e in elements {
                collect_ts_type_usage(e, import_aliases, out);
            }
        }
        TypeExpr::Union { variants } => {
            for v in variants {
                collect_ts_type_usage(v, import_aliases, out);
            }
        }
        TypeExpr::Optional { inner } => collect_ts_type_usage(inner, import_aliases, out),
        TypeExpr::Literal { .. } => {}
    }
}

pub(super) fn collect_output_ts_type_usage(output: &HtmlCssOutput) -> TsTypeUsage {
    let import_aliases: BTreeSet<String> =
        output.imports.iter().map(|i| i.namespace.clone()).collect();
    let mut usage = TsTypeUsage::default();
    for td in &output.types {
        collect_ts_type_usage(&td.ty, &import_aliases, &mut usage);
    }
    for (_, tds) in &output.type_namespaces {
        for td in tds {
            collect_ts_type_usage(&td.ty, &import_aliases, &mut usage);
        }
    }
    for comp in &output.components {
        for (_, prop, _) in &comp.props {
            if let Some(ref te) = prop.type_expr {
                collect_ts_type_usage(te, &import_aliases, &mut usage);
            }
        }
        for fmt in comp.dynamic_var_formats.values() {
            match fmt.as_str() {
                "len" => usage.uses_len = true,
                "angle" => usage.uses_angle = true,
                "insets" => {
                    usage.uses_insets = true;
                    usage.uses_len = true;
                }
                _ => {}
            }
        }
    }
    usage
}

/// Convert a Paperclip [`TypeExpr`] to strongly typed TypeScript for `pc-react` `.pc.tsx` / `.d.ts`.
pub(super) fn type_expr_to_react_ts(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Color | PrimitiveType::Asset => {
                "string".to_string()
            }
            PrimitiveType::Seed => "string | number".to_string(),
            PrimitiveType::Int | PrimitiveType::Number => "number".to_string(),
            PrimitiveType::Bool => "boolean".to_string(),
            PrimitiveType::Length => "PcLength".to_string(),
            PrimitiveType::Percent => "number | string".to_string(),
            PrimitiveType::Angle => "PcAngle".to_string(),
            PrimitiveType::Insets => "PcInsets".to_string(),
            PrimitiveType::Vec2 => "[number, number]".to_string(),
            PrimitiveType::Vec3 => "[number, number, number]".to_string(),
            PrimitiveType::Slot => "React.ReactNode".to_string(),
        },
        TypeExpr::Literal { value } => value.format_inline(),
        TypeExpr::Named { path } => path.display(),
        TypeExpr::Record { fields } => {
            if fields.is_empty() {
                "Record<string, never>".to_string()
            } else {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| {
                        let opt = if f.optional { "?" } else { "" };
                        format!("{}{}: {}", f.name, opt, type_expr_to_react_ts(&f.ty))
                    })
                    .collect();
                format!("{{ {} }}", parts.join("; "))
            }
        }
        TypeExpr::Array { element } => match element.as_ref() {
            TypeExpr::Union { .. } | TypeExpr::Optional { .. } => {
                format!("({})[]", type_expr_to_react_ts(element))
            }
            _ => format!("{}[]", type_expr_to_react_ts(element)),
        },
        TypeExpr::Tuple { elements } => format!(
            "[{}]",
            elements
                .iter()
                .map(type_expr_to_react_ts)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeExpr::Union { variants } => variants
            .iter()
            .map(type_expr_to_react_ts)
            .collect::<Vec<_>>()
            .join(" | "),
        TypeExpr::Optional { inner } => format!("{} | undefined", type_expr_to_react_ts(inner)),
    }
}

pub(super) fn write_ts_type_decls(out: &mut String, output: &HtmlCssOutput, usage: &TsTypeUsage) {
    let mut wrote_any = false;
    if usage.uses_len {
        out.push_str("export type PcLength = number | string;\n");
        wrote_any = true;
    }
    if usage.uses_angle {
        out.push_str("export type PcAngle = number | string;\n");
        wrote_any = true;
    }
    if usage.uses_insets {
        out.push_str("export type PcInsets = PcLength | { top: PcLength; right: PcLength; bottom: PcLength; left: PcLength };\n");
        wrote_any = true;
    }
    if wrote_any {
        out.push('\n');
    }
    for td in &output.types {
        let exp = if td.is_public { "export " } else { "" };
        out.push_str(&format!(
            "{exp}type {} = {};\n",
            td.name,
            type_expr_to_react_ts(&td.ty)
        ));
    }
    if !output.types.is_empty() {
        out.push('\n');
    }
    for (ns_path, tds) in &output.type_namespaces {
        let segs: Vec<&str> = ns_path.split('.').collect();
        for (depth, seg) in segs.iter().enumerate() {
            out.push_str(&"  ".repeat(depth));
            out.push_str(&format!("export namespace {seg} {{\n"));
        }
        let body_pad = "  ".repeat(segs.len());
        for td in tds {
            let exp = if td.is_public { "export " } else { "" };
            out.push_str(&format!(
                "{body_pad}{exp}type {} = {};\n",
                td.name,
                type_expr_to_react_ts(&td.ty)
            ));
        }
        for depth in (0..segs.len()).rev() {
            out.push_str(&"  ".repeat(depth));
            out.push_str("}\n");
        }
        out.push('\n');
    }
}

pub(super) fn expr_to_ts_literal(expr: &Expr) -> String {
    match expr {
        Expr::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e12 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Expr::Bool(b) => b.to_string(),
        Expr::Str(s) | Expr::HexColor(s) | Expr::Keyword(s) | Expr::Raw(s) => {
            serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
        }
        Expr::Measurement { value, unit } => {
            let s = format!("{}{unit}", format_number(*value));
            serde_json::to_string(&s).unwrap_or_else(|_| "\"0\"".to_string())
        }
        Expr::List(items) => format!(
            "[{}]",
            items
                .iter()
                .map(expr_to_ts_literal)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Map(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{k}: {}", expr_to_ts_literal(v)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        Expr::Spaced(items) => {
            let s = items
                .iter()
                .map(format_css_value)
                .collect::<Vec<_>>()
                .join(" ");
            serde_json::to_string(&s).unwrap_or_else(|_| "\"\"".to_string())
        }
        other => serde_json::to_string(&format_css_value(other)).unwrap_or_else(|_| "\"\"".to_string()),
    }
}

pub(super) fn collect_trigger_referenced_props(triggers: &[Vec<TriggerAtom>], out: &mut BTreeSet<String>) {
    for combo in triggers {
        for atom in combo {
            match atom {
                TriggerAtom::Compare { left, .. } | TriggerAtom::Reference(left) => {
                    if let Some(head) = left.segments.first() {
                        out.insert(head.clone());
                    }
                }
                _ => {}
            }
        }
    }
}

pub(super) fn trigger_combos_to_ts_expr(
    triggers: &[Vec<TriggerAtom>],
    non_null_props: &BTreeSet<String>,
    bool_props: &BTreeSet<String>,
) -> String {
    let branches: Vec<String> = triggers
        .iter()
        .filter(|c| !c.is_empty())
        .map(|combo| {
            let parts: Vec<String> = combo
                .iter()
                .filter_map(|atom| match atom {
                    TriggerAtom::Compare { left, op, right } => {
                        let head = left.segments.first()?;
                        let ts_op = match op.as_str() {
                            "==" => "===",
                            "!=" => "!==",
                            other => other,
                        };
                        let rhs = expr_to_ts_literal(right);
                        if left.segments.len() == 1 {
                            Some(format!("_p_{head} {ts_op} {rhs}"))
                        } else {
                            let tail = left.segments[1..].join(".");
                            if non_null_props.contains(head) {
                                Some(format!("_p_{head}.{tail} {ts_op} {rhs}"))
                            } else {
                                Some(format!(
                                    "_p_{head} !== undefined && _p_{head}.{tail} {ts_op} {rhs}"
                                ))
                            }
                        }
                    }
                    TriggerAtom::Reference(path) => {
                        let head = path.segments.first()?;
                        if path.segments.len() == 1 {
                            if bool_props.contains(head) {
                                if non_null_props.contains(head) {
                                    Some(format!("_p_{head}"))
                                } else {
                                    Some(format!("_p_{head} === true"))
                                }
                            } else {
                                Some(format!(
                                    "_p_{head} !== undefined && _p_{head} !== null && (_p_{head} as unknown) !== false"
                                ))
                            }
                        } else {
                            let tail = path.segments[1..].join(".");
                            Some(format!(
                                "_p_{head} !== undefined && _p_{head} !== null && _p_{head}.{tail} !== undefined && _p_{head}.{tail} !== null && (_p_{head}.{tail} as unknown) !== false"
                            ))
                        }
                    }
                    _ => None,
                })
                .collect();
            if parts.is_empty() {
                "false".to_string()
            } else if parts.len() == 1 {
                parts.into_iter().next().unwrap()
            } else {
                format!("({})", parts.join(" && "))
            }
        })
        .collect();
    if branches.is_empty() {
        "false".to_string()
    } else if branches.len() == 1 {
        branches.into_iter().next().unwrap()
    } else {
        format!("({})", branches.join(" || "))
    }
}

pub(super) fn wrap_css_var_fmt(expr_ts: &str, fmt: Option<&str>) -> String {
    match fmt {
        Some("len") => format!("_pcLen({expr_ts})"),
        Some("angle") => format!("_pcAngle({expr_ts})"),
        Some("insets") => format!("_pcInsets({expr_ts})"),
        _ => expr_ts.to_string(),
    }
}

pub(super) fn write_pc_style_ts_types(out: &mut String) {
    out.push_str(
        "export type PcStyle = Readonly<Record<string, string>>;\n\
         export type PcStyleInput = PcStyle | string | false | null | undefined | readonly PcStyleInput[];\n\n",
    );
}

pub(super) fn write_pc_style_runtime_helper(out: &mut String) {
    out.push_str(
        "export function pcStyle(...inputs: PcStyleInput[]): string {\n\
           const slots: Record<string, string> = {};\n\
           const extra: string[] = [];\n\
           const visit = (item: PcStyleInput): void => {\n\
             if (!item) return;\n\
             if (typeof item === \"string\") {\n\
               if (item.trim()) extra.push(item.trim());\n\
               return;\n\
             }\n\
             if (Array.isArray(item)) {\n\
               for (const sub of item) visit(sub);\n\
               return;\n\
             }\n\
             for (const k of Object.keys(item)) {\n\
               const v = (item as PcStyle)[k];\n\
               if (v) slots[k] = v;\n\
             }\n\
           };\n\
           for (const inp of inputs) visit(inp);\n\
           return [...Object.values(slots), ...extra].join(\" \");\n\
         }\n\n",
    );
}

pub(super) fn write_base_props_type(
    out: &mut String,
    comp: &LoweredComponent,
    meta: &ComponentReactMeta,
) -> Vec<String> {
    let root_tag = component_root_tag(comp);
    out.push_str(&format!("export type Base{}Props = {{\n", comp.name));
    let mut emitted_keys = BTreeSet::new();
    for (_ns, prop, inferred_ty) in &comp.props {
        if let Some(ref te) = prop.type_expr {
            let ts_ty = type_expr_to_react_ts(te);
            let is_required = !prop.optional && prop.default.is_none();
            let opt = if is_required { "" } else { "?" };
            if emitted_keys.insert(prop.name.clone()) {
                out.push_str(&format!("  {}{opt}: {ts_ty};\n", prop.name));
            }
        } else {
            let is_dynamic_css = comp
                .dynamic_css_vars
                .iter()
                .any(|(pname, _)| pname == &prop.name);
            let ts_ty = if is_dynamic_css {
                "string | number"
            } else {
                match inferred_ty.as_str() {
                    "number" | "angle" => "number",
                    "bool" | "boolean" => "boolean",
                    _ => "string",
                }
            };
            if emitted_keys.insert(prop.name.clone()) {
                out.push_str(&format!("  {}?: {ts_ty};\n", prop.name));
            }
        }
    }
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                // Derived prop-trigger variants and blend-only animation poses are never manual props!
                if comp.derived_variants.contains_key(name)
                    || comp.blend_driven_variants.contains(name)
                {
                    continue;
                }
                if emitted_keys.insert(name.clone()) {
                    out.push_str(&format!("  {name}?: boolean;\n"));
                }
            }
            VariantKind::Exclusive { group, states, .. } => {
                if emitted_keys.insert(group.clone()) {
                    let union = states
                        .iter()
                        .map(|s| format!("\"{s}\""))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    out.push_str(&format!("  {group}?: {union};\n"));
                }
            }
        }
    }
    for slot_name in &meta.slots {
        if slot_name != "children" && emitted_keys.insert(slot_name.clone()) {
            out.push_str(&format!("  {slot_name}?: React.ReactNode;\n"));
        }
    }
    for sig in &comp.signals {
        let mut chars = sig.name.chars();
        let pascal = match chars.next() {
            None => String::new(),
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        };
        let cb_name = format!("on{pascal}");
        if emitted_keys.insert(cb_name.clone()) {
            let params_s: Vec<String> = sig
                .params
                .iter()
                .map(|p| {
                    let ts_ty = p
                        .type_expr
                        .as_ref()
                        .map(type_expr_to_react_ts)
                        .unwrap_or_else(|| match p.param_type.as_str() {
                            "number" | "i64" | "f64" | "u64" => "number".to_string(),
                            "bool" | "boolean" => "boolean".to_string(),
                            _ => "string".to_string(),
                        });
                    format!("{}: {ts_ty}", p.name)
                })
                .collect();
            out.push_str(&format!("  {cb_name}?: ({}) => void;\n", params_s.join(", ")));
        }
        let dis_name = format!("{}Disabled", sig.name);
        if emitted_keys.insert(dis_name.clone()) {
            out.push_str(&format!("  {dis_name}?: boolean;\n"));
        }
    }
    for (node_name, kind) in &meta.named_nodes {
        if emitted_keys.insert(node_name.clone()) {
            match kind {
                NamedTargetKind::HtmlTag(tag) => {
                    let attr_ty = html_attr_type_for_tag(tag);
                    let ref_ty = html_ref_type_for_tag(tag);
                    out.push_str(&format!(
                        "  {node_name}?: {{ as?: React.ElementType; className?: string; [dataAttr: `data-${{string}}`]: string | number | boolean | undefined }} & {attr_ty} & {ref_ty};\n"
                    ));
                }
                NamedTargetKind::ComponentRef(comp_name) => {
                    out.push_str(&format!(
                        "  {node_name}?: {{ as?: React.ElementType; className?: string }} & Partial<React.ComponentProps<typeof {comp_name}>>;\n"
                    ));
                }
            }
        }
    }
    out.push_str("  className?: string;\n");
    out.push_str("  style?: React.CSSProperties;\n");
    out.push_str("  pcStyle?: PcStyleInput;\n");
    out.push_str("  $$scopeClassName?: string;\n");
    out.push_str("  children?: React.ReactNode;\n");
    if matches!(comp.root, HtmlNode::MountedTarget { .. }) {
        out.push_str("  onSurfaceEvent?: (event: string, detail?: unknown) => void;\n");
        emitted_keys.insert("onSurfaceEvent".to_string());
    }
    for k in ["className", "style", "pcStyle", "$$scopeClassName", "children"] {
        emitted_keys.insert(k.to_string());
    }
    if let Some(tag) = root_tag {
        let attr_ty = html_attr_type_for_tag(tag);
        let omit_union = emitted_keys
            .iter()
            .map(|k| serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")))
            .collect::<Vec<_>>()
            .join(" | ");
        out.push_str(&format!(
            "}} & Omit<{attr_ty}, {omit_union}> & {{ [dataAttr: `data-${{string}}`]: string | number | boolean | undefined }};\n\n"
        ));
    } else {
        out.push_str("};\n\n");
    }
    emitted_keys.into_iter().collect()
}

/// One-way React/TSX codegen from a lowered [`HtmlCssOutput`] using default [`MountCodegen`].
pub fn emit_react_tsx(output: &HtmlCssOutput, css_import_path: &str) -> String {
    emit_react_tsx_with_options(output, css_import_path, &ReactCodegenOptions::default())
}

/// One-way React/TSX codegen with custom cross-target [`MountCodegen`].
pub fn emit_react_tsx_with(
    output: &HtmlCssOutput,
    css_import_path: &str,
    mount: &MountCodegen,
) -> String {
    emit_react_tsx_with_options(
        output,
        css_import_path,
        &ReactCodegenOptions {
            mount: mount.clone(),
            ..ReactCodegenOptions::default()
        },
    )
}

pub(super) fn collect_children_import_namespaces(
    children: &[HtmlNode],
    include_slot_fallbacks: bool,
    out: &mut BTreeSet<String>,
) {
    let mut slot_depth = 0usize;
    for ch in children {
        match ch {
            HtmlNode::SlotStart { .. } => slot_depth += 1,
            HtmlNode::SlotEnd { .. } => slot_depth = slot_depth.saturating_sub(1),
            other => {
                if slot_depth == 0 || include_slot_fallbacks {
                    collect_used_import_namespaces(other, include_slot_fallbacks, out);
                }
            }
        }
    }
}

pub(super) fn collect_used_import_namespaces(
    node: &HtmlNode,
    include_slot_fallbacks: bool,
    out: &mut BTreeSet<String>,
) {
    match node {
        HtmlNode::Element {
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                if let Some(ns) = &call.import_namespace {
                    out.insert(ns.clone());
                }
                for nodes in call.slots.values() {
                    collect_children_import_namespaces(nodes, include_slot_fallbacks, out);
                }
                return;
            }
            collect_children_import_namespaces(children, include_slot_fallbacks, out);
        }
        HtmlNode::MountedTarget { children, .. } => {
            collect_children_import_namespaces(children, include_slot_fallbacks, out);
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

pub(super) fn prune_shadowed_named_nodes(comp: &LoweredComponent, meta: &mut ComponentReactMeta) {
    let mut reserved: BTreeSet<String> = [
        "className".to_string(),
        "style".to_string(),
        "children".to_string(),
        "pcStyle".to_string(),
        "$$scopeClassName".to_string(),
    ]
    .into_iter()
    .collect();
    for (_ns, prop, _ty) in &comp.props {
        reserved.insert(prop.name.clone());
    }
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                reserved.insert(name.clone());
            }
            VariantKind::Exclusive { group, .. } => {
                reserved.insert(group.clone());
            }
        }
    }
    for slot_name in &meta.slots {
        reserved.insert(slot_name.clone());
    }
    meta.named_nodes.retain(|name, _| !reserved.contains(name));
}

pub(super) fn collect_mounted_targets_rec(node: &HtmlNode, out: &mut Vec<(String, String, String)>) {
    match node {
        HtmlNode::MountedTarget {
            target,
            source_file,
            component_name,
            children,
            ..
        } => {
            out.push((target.clone(), source_file.clone(), component_name.clone()));
            for ch in children {
                collect_mounted_targets_rec(ch, out);
            }
        }
        HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_mounted_targets_rec(ch, out);
            }
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } | HtmlNode::Text { .. } => {}
    }
}

pub(super) fn mount_bundle_stem(source_file: &str, component_name: &str) -> String {
    let raw = std::path::Path::new(source_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(component_name);
    let stem: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = stem.trim_matches(|c| c == '.' || c == '-');
    if trimmed.is_empty() {
        "mount".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn mount_src_ident(source_file: &str, component_name: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in format!("{source_file}::{component_name}").as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("_mount_src_{h:08x}")
}

pub(super) fn format_binding_jsx_value(binding: &BindingSource, as_css_var: bool) -> String {
    match binding {
        BindingSource::Literal { value } => {
            serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
        }
        BindingSource::Token { id, fallback } => {
            if as_css_var {
                let css_var = format!("--{}", sanitize_css_var(id));
                let expr = format!("var({css_var})");
                serde_json::to_string(&expr).unwrap_or_else(|_| "\"\"".to_string())
            } else {
                serde_json::to_string(fallback).unwrap_or_else(|_| "null".to_string())
            }
        }
        BindingSource::HostProp { prop, fallback } => {
            let fb = serde_json::to_string(fallback).unwrap_or_else(|_| "undefined".to_string());
            format!("props.{prop} ?? {fb}")
        }
    }
}

pub(super) fn format_jsx_obj(entries: &[(String, String)]) -> String {
    let inner = entries
        .iter()
        .map(|(k, v)| {
            let key = serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\""));
            format!("{key}: {v}")
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{{ {inner} }}")
}

/// Full self-hosting React/TSX codegen supporting `Base<Comp>Props`, named-element & composed-component
/// prop threading, polymorphic `as`, `$$scopeClassName`, named slots, prop-bound dynamic attributes,
/// dynamic `--pc-*` CSS vars, and inversion-of-control `script(target: "react")` controller HOCs.
pub fn emit_react_tsx_with_options(
    output: &HtmlCssOutput,
    css_import_path: &str,
    opts: &ReactCodegenOptions,
) -> String {
    let mut out = String::new();
    if !output.components.is_empty() {
        out.push_str("import React from \"react\";\n");
    }
    let mut mounted_refs = Vec::new();
    for comp in &output.components {
        collect_mounted_targets_rec(&comp.root, &mut mounted_refs);
    }
    let mut emitted_mount_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (target, _, _) in &mounted_refs {
        let mc = opts.mount.resolve_for_target(target);
        emitted_mount_imports
            .entry(mc.react_import.clone())
            .or_default()
            .insert(mc.react_component.clone());
    }
    for (imp_path, names) in &emitted_mount_imports {
        let joined = names.iter().cloned().collect::<Vec<_>>().join(", ");
        out.push_str(&format!("import {{ {joined} }} from \"{imp_path}\";\n"));
    }
    let mut emitted_bundle_srcs = BTreeSet::new();
    let mut emitted_esm_engines = BTreeSet::new();
    for (target, source_file, component_name) in &mounted_refs {
        let mc = opts.mount.resolve_for_target(target);
        if let Some(ref ext) = mc.bundle_extension {
            let ident = mount_src_ident(source_file, component_name);
            if emitted_bundle_srcs.insert(ident.clone()) {
                let stem = mount_bundle_stem(source_file, component_name);
                out.push_str(&format!(
                    "const {ident} = new URL(\"./{stem}{ext}\", import.meta.url).href;\n"
                ));
            }
        } else if let Some(ref esm_path) = mc.esm_module_import {
            let ident = mount_src_ident(source_file, component_name);
            if emitted_esm_engines.insert(ident.clone()) {
                let safe_path =
                    serde_json::to_string(esm_path).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!("import {ident} from {safe_path};\n"));
            }
        }
    }

    // Deduplicated React controller script imports
    let mut script_aliases: BTreeMap<String, String> = BTreeMap::new();
    for comp in &output.components {
        if let Some(script) = react_script_for_component(comp) {
            let import_path = strip_ts_ext(&script.src).to_string();
            let next_idx = script_aliases.len();
            let alias = script_aliases
                .entry(import_path.clone())
                .or_insert_with(|| format!("_script_{next_idx}"))
                .clone();
            if next_idx == script_aliases.len() - 1 {
                let safe_path =
                    serde_json::to_string(&import_path).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!("import * as {alias} from {safe_path};\n"));
            }
        }
    }

    if output.external_token_imports {
        let mut emitted_token_css = BTreeSet::new();
        for imp in &output.imports {
            if imp.has_tokens {
                let tok_css = imp
                    .css_import
                    .clone()
                    .or_else(|| imp.path.ends_with(".pc").then(|| format!("{}.css", imp.path)));
                if let Some(tok_css) = tok_css {
                    if emitted_token_css.insert(tok_css.clone()) {
                        out.push_str(&format!("import \"{tok_css}\";\n"));
                    }
                }
            }
        }
    }

    if !css_import_path.is_empty()
        && (!output.components.is_empty()
            || !output.public_tokens.is_empty()
            || !output.public_styles.is_empty())
    {
        out.push_str(&format!("import \"{css_import_path}\";\n"));
    }

    // Emit cross-file `.pc` component module imports only when referenced by JSX calls,
    // and `import type * as ns` for type-only `.pc` imports!
    let ext_imports = ExternalImportTable::from_output(output, opts.slot_fallbacks_at_runtime);
    ext_imports.emit_imports(&mut out, false, None);

    let mut used_namespaces = BTreeSet::new();
    for comp in &output.components {
        collect_used_import_namespaces(&comp.root, opts.slot_fallbacks_at_runtime, &mut used_namespaces);
    }
    let ts_usage = collect_output_ts_type_usage(output);
    let mut emitted_pc_imports = BTreeSet::new();
    let rel_pc_ext = opts.relative_pc_import_ext.as_deref().unwrap_or(".tsx");
    for imp in &output.imports {
        let tsx_imp = if let Some(ref pkg_imp) = imp.react_import {
            pkg_imp.clone()
        } else if imp.path.ends_with(".pc") {
            format!("{}{rel_pc_ext}", imp.path)
        } else {
            imp.path.clone()
        };
        if imp.has_html_components && used_namespaces.contains(&imp.namespace) {
            if emitted_pc_imports.insert(imp.namespace.clone()) {
                out.push_str(&format!("import * as {} from \"{tsx_imp}\";\n", imp.namespace));
            }
        } else if imp.has_public_types && ts_usage.used_namespaces.contains(&imp.namespace) {
            if emitted_pc_imports.insert(imp.namespace.clone()) {
                out.push_str(&format!(
                    "import type * as {} from \"{tsx_imp}\";\n",
                    imp.namespace
                ));
            }
        }
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }

    // Emit TypeScript-lite `export type` aliases & shared `PcLength`/`PcAngle`/`PcInsets` aliases
    write_ts_type_decls(&mut out, output, &ts_usage);

    // Emit tiny on-demand runtime CSS formatting helpers ONLY when referenced by dynamic CSS vars
    let need_len_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "len" || f == "insets"));
    let need_angle_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "angle"));
    let need_insets_helper = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "insets"));
    let mut wrote_helpers = false;
    if need_len_helper {
        out.push_str("const _pcLen = (v: PcLength): string => (typeof v === \"number\" ? `${v}px` : v);\n");
        wrote_helpers = true;
    }
    if need_angle_helper {
        out.push_str("const _pcAngle = (v: PcAngle): string => (typeof v === \"number\" ? `${v}deg` : v);\n");
        wrote_helpers = true;
    }
    if need_insets_helper {
        out.push_str(
            "const _pcInsets = (v: PcInsets): string => (typeof v === \"object\" && v !== null ? `${_pcLen(v.top)} ${_pcLen(v.right)} ${_pcLen(v.bottom)} ${_pcLen(v.left)}` : _pcLen(v));\n",
        );
        wrote_helpers = true;
    }
    if wrote_helpers {
        out.push('\n');
    }

    // Emit `PcStyle` / `pcStyle(...)` helper when exporting `public style`s or React components
    if !output.public_styles.is_empty() || !output.components.is_empty() {
        write_pc_style_ts_types(&mut out);
        write_pc_style_runtime_helper(&mut out);
    }

    // Export public design tokens as CSS variable references (matching original Paperclip)
    if !output.public_tokens.is_empty() {
        for (name, css_var) in &output.public_tokens {
            out.push_str(&format!("export const {name} = \"var({css_var})\";\n"));
        }
        out.push('\n');
    }

    // Export public styles as deterministic atomic `PcStyle` handles (composable via `pcStyle(...)`)
    if !output.public_styles.is_empty() {
        for es in &output.public_styles {
            let entries: Vec<String> = es
                .entries
                .iter()
                .map(|(k, cls)| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")),
                        serde_json::to_string(cls).unwrap_or_else(|_| format!("\"{cls}\""))
                    )
                })
                .collect();
            out.push_str(&format!(
                "export const {}: PcStyle = {{ {} }};\n",
                es.name,
                entries.join(", ")
            ));
        }
        out.push('\n');
    }

    let metas: Vec<ComponentReactMeta> = output
        .components
        .iter()
        .map(|comp| {
            let mut m = ComponentReactMeta::default();
            collect_component_react_meta(
                &comp.root,
                opts.slot_fallbacks_at_runtime,
                &ext_imports,
                &mut m,
            );
            prune_shadowed_named_nodes(comp, &mut m);
            m.signal_forwards = comp.signal_forwards.clone();
            m.signal_names = comp.signals.iter().map(|s| s.name.clone()).collect();
            for sig in &comp.signals {
                let param_tys: Vec<String> = sig
                    .params
                    .iter()
                    .map(|p| {
                        p.type_expr
                            .as_ref()
                            .map(type_expr_to_react_ts)
                            .unwrap_or_else(|| match p.param_type.as_str() {
                                "number" | "i64" | "f64" | "u64" => "number".to_string(),
                                "bool" | "boolean" => "boolean".to_string(),
                                _ => "string".to_string(),
                            })
                    })
                    .collect();
                m.signal_params.insert(sig.name.clone(), param_tys);
                m.signal_param_names.insert(
                    sig.name.clone(),
                    sig.params.iter().map(|p| p.name.clone()).collect(),
                );
            }
            m
        })
        .collect();

    let mut comps_out = String::new();
    for (comp, meta) in output.components.iter().zip(metas.iter()) {
        let own_prop_keys = write_base_props_type(&mut comps_out, comp, meta);
        let root_el_ty = component_root_tag(comp)
            .map(html_element_type_for_tag)
            .unwrap_or("HTMLElement");

        let react_script = react_script_for_component(comp);
        let export_kw = if comp.is_public { "export " } else { "" };

        let root_uses_ref_and_classes = !matches!(
            &comp.root,
            HtmlNode::Element {
                react_instance: Some(_),
                ..
            }
        );
        let ref_param = if root_uses_ref_and_classes { "ref" } else { "_ref" };
        let mut comp_body = String::new();
        let out_prev = &mut comp_body;

        // Polymorphic tag locals for named elements
        let mut emitted_tag_locals = BTreeSet::new();
        for (node_name, kind) in &meta.named_nodes {
            if let NamedTargetKind::HtmlTag(tag) = kind {
                if emitted_tag_locals.insert(node_name.clone()) {
                    let var_ident = format!("_{}Tag", sanitize_ident(node_name));
                    out_prev.push_str(&format!(
                        "  const {var_ident} = (props.{node_name}?.as ?? \"{tag}\") as React.ElementType;\n"
                    ));
                }
            }
        }

        let root_named = match &comp.root {
            HtmlNode::Element { name, .. } => name
                .as_deref()
                .filter(|n| meta.named_nodes.contains_key(*n)),
            _ => None,
        };

        // Local resolved bindings for props referenced by derived triggers or member-path CSS vars
        let mut needed_local_props = BTreeSet::new();
        for triggers in comp.derived_variants.values() {
            collect_trigger_referenced_props(triggers, &mut needed_local_props);
        }
        for triggers in comp.dynamic_var_guards.values() {
            collect_trigger_referenced_props(triggers, &mut needed_local_props);
        }
        for (prop_path, _) in &comp.dynamic_css_vars {
            if let Some((head, _)) = prop_path.split_once('.') {
                needed_local_props.insert(head.to_string());
            }
        }
        let mut non_null_local_props = BTreeSet::new();
        let mut bool_local_props = BTreeSet::new();
        for pname in &needed_local_props {
            let pdecl = comp
                .props
                .iter()
                .find(|(_, p, _)| p.name == *pname)
                .map(|(_, p, _)| p);
            let is_bool_prop = pdecl
                .and_then(|p| p.type_expr.as_ref())
                .is_some_and(|te| matches!(
                    te,
                    TypeExpr::Primitive { primitive: PrimitiveType::Bool }
                ) || matches!(
                    te,
                    TypeExpr::Optional { inner } if matches!(
                        inner.as_ref(),
                        TypeExpr::Primitive { primitive: PrimitiveType::Bool }
                    )
                ))
                || matches!(comp.resolved_prop_defaults.get(pname), Some(Expr::Bool(_)));
            if is_bool_prop {
                bool_local_props.insert(pname.clone());
            }
            let ts_ann = pdecl
                .and_then(|p| p.type_expr.as_ref())
                .map(type_expr_to_react_ts);
            if let Some(def_expr) = comp.resolved_prop_defaults.get(pname) {
                non_null_local_props.insert(pname.clone());
                let def_lit = expr_to_ts_literal(def_expr);
                if let Some(ty_str) = ts_ann {
                    out_prev.push_str(&format!(
                        "  const _p_{pname}: {ty_str} = props.{pname} ?? {def_lit};\n"
                    ));
                } else {
                    out_prev.push_str(&format!("  const _p_{pname} = props.{pname} ?? {def_lit};\n"));
                }
            } else {
                if pdecl.is_some_and(|p| !p.optional && p.type_expr.is_some()) {
                    non_null_local_props.insert(pname.clone());
                }
                out_prev.push_str(&format!("  const _p_{pname} = props.{pname};\n"));
            }
        }
        for (vname, triggers) in &comp.derived_variants {
            let cond =
                trigger_combos_to_ts_expr(triggers, &non_null_local_props, &bool_local_props);
            out_prev.push_str(&format!("  const _v_{} = {cond};\n", sanitize_ident(vname)));
        }

        if root_uses_ref_and_classes {
            out_prev.push_str(&format!("  const rootClasses = [\"{}\"", comp.root_class));
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        if comp.blend_driven_variants.contains(name) {
                            continue;
                        }
                        if comp.derived_variants.contains_key(name) {
                            let s = sanitize_ident(name);
                            out_prev.push_str(&format!(", _v_{s} ? \"v-{s}\" : \"\""));
                        } else {
                            out_prev.push_str(&format!(
                                ", props.{name} ? \"v-{}\" : \"\"",
                                sanitize_ident(name)
                            ));
                        }
                    }
                    VariantKind::Exclusive { group, initial, .. } => {
                        out_prev.push_str(&format!(", `v-${{props.{group} ?? \"{initial}\"}}`"));
                    }
                }
            }
            out_prev.push_str(", props.$$scopeClassName, props.pcStyle ? pcStyle(props.pcStyle) : \"\"");
            if let Some(rn) = root_named {
                out_prev.push_str(&format!(", props.{rn}?.className"));
            }
            out_prev.push_str(", props.className].filter(Boolean).join(\" \");\n");
        }

        if !comp.dynamic_css_vars.is_empty() {
            out_prev.push_str("  const rootStyle = {\n");
            for (prop_path, css_var) in &comp.dynamic_css_vars {
                let fmt = comp.dynamic_var_formats.get(prop_path).map(String::as_str);
                if let Some((head, tail)) = prop_path.split_once('.') {
                    let access = format!("_p_{head}.{tail}");
                    let val_expr = wrap_css_var_fmt(&access, fmt);
                    if let Some(guard_triggers) = comp.dynamic_var_guards.get(prop_path) {
                        let guard_ts = trigger_combos_to_ts_expr(
                            guard_triggers,
                            &non_null_local_props,
                            &bool_local_props,
                        );
                        let wrapped_guard =
                            if guard_triggers.len() > 1 && !guard_ts.starts_with('(') {
                                format!("({guard_ts})")
                            } else {
                                guard_ts
                            };
                        out_prev.push_str(&format!(
                            "    ...({wrapped_guard} && {access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    } else if non_null_local_props.contains(head) {
                        out_prev.push_str(&format!(
                            "    ...({access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    } else {
                        out_prev.push_str(&format!(
                            "    ...(_p_{head} !== undefined && {access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                        ));
                    }
                } else {
                    let access = format!("props.{prop_path}");
                    let val_expr = wrap_css_var_fmt(&access, fmt);
                    out_prev.push_str(&format!(
                        "    ...({access} !== undefined ? {{ \"{css_var}\": {val_expr} }} : {{}}),\n"
                    ));
                }
            }
            if let Some(rn) = root_named {
                out_prev.push_str(&format!("    ...props.{rn}?.style,\n"));
            }
            out_prev.push_str("    ...props.style,\n  } as React.CSSProperties;\n");
        }

        let required_props: BTreeSet<String> = comp
            .props
            .iter()
            .filter(|(_, p, _)| p.type_expr.is_some() && !p.optional && p.default.is_none())
            .map(|(_, p, _)| p.name.clone())
            .collect();

        out_prev.push_str("  return (\n");
        write_jsx_node(
            out_prev,
            &comp.root,
            2,
            true,
            !comp.dynamic_css_vars.is_empty(),
            &own_prop_keys,
            &meta,
            &required_props,
            &comp.name,
            opts,
            &ext_imports,
        );
        let props_param = if comp_body.contains("props.") || comp_body.contains("props ") || comp_body.contains("(props)") {
            "props"
        } else {
            "_props"
        };
        comps_out.push_str(&format!(
            "const _{} = React.forwardRef<{root_el_ty}, Base{}Props>(function _{}({props_param}, {ref_param}) {{\n",
            comp.name, comp.name, comp.name
        ));
        comps_out.push_str(&comp_body);
        comps_out.push_str("  );\n});\n\n");

        if let Some(script) = react_script {
            let import_path = strip_ts_ext(&script.src);
            let alias = script_aliases
                .get(import_path)
                .map(String::as_str)
                .unwrap_or("_script_0");
            let fn_name = script.name.as_deref().unwrap_or(&comp.name);
            let member_access = if is_safe_js_ident(fn_name) {
                format!("{alias}.{fn_name}")
            } else {
                let key = serde_json::to_string(fn_name).unwrap_or_else(|_| "\"default\"".to_string());
                format!("{alias}[{key}]")
            };
            comps_out.push_str(&format!(
                "{export_kw}const {} = React.memo({member_access}(_{}));\n",
                comp.name, comp.name
            ));
            comps_out.push_str(&format!(
                "export type {}Props = React.ComponentProps<typeof {}>;\n\n",
                comp.name, comp.name
            ));
        } else {
            comps_out.push_str(&format!(
                "export type {}Props = Base{}Props;\n",
                comp.name, comp.name
            ));
            comps_out.push_str(&format!(
                "{export_kw}const {} = React.memo(_{});\n",
                comp.name, comp.name
            ));
        }
        if opts.dev_provenance_file.is_some() && !comp.variants.is_empty() {
            let mut flags: Vec<String> = Vec::new();
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        if !comp.blend_driven_variants.contains(name)
                            && !comp.derived_variants.contains_key(name)
                        {
                            flags.push(name.clone());
                        }
                    }
                    VariantKind::Exclusive { group, states, .. } => {
                        groups.push((group.clone(), states.clone()));
                    }
                }
            }
            if !flags.is_empty() || !groups.is_empty() {
                let flags_json = serde_json::to_string(&flags).unwrap_or_else(|_| "[]".to_string());
                let groups_map: std::collections::BTreeMap<String, Vec<String>> =
                    groups.into_iter().collect();
                let groups_json =
                    serde_json::to_string(&groups_map).unwrap_or_else(|_| "{}".to_string());
                comps_out.push_str(&format!(
                    "Object.assign({}, {{ __dwVariants: {{ flags: {flags_json}, groups: {groups_json} }} }});\n",
                    comp.name
                ));
            }
        }
        comps_out.push('\n');
    }

    if comps_out.contains("_omit(") {
        out.push_str(
            "function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {\n\
               if (!obj) return {};\n\
               const next: Record<string, unknown> = {};\n\
               for (const key of Object.keys(obj)) {\n\
                 if (!keys.includes(key)) next[key] = obj[key];\n\
               }\n\
               return next;\n\
             }\n\n",
        );
    }
    out.push_str(&comps_out);

    out
}

/// Emit standalone `.d.ts` TypeScript declarations for a lowered [`HtmlCssOutput`].
pub fn emit_react_dts(output: &HtmlCssOutput) -> String {
    emit_react_dts_with_import_ext(output, None)
}

/// Emit standalone `.d.ts` TypeScript declarations with an optional extension suffix for relative
/// `.pc` type imports (e.g. `Some(".js")` for published ESM packages).
pub fn emit_react_dts_with_import_ext(
    output: &HtmlCssOutput,
    relative_pc_import_ext: Option<&str>,
) -> String {
    let mut out = String::new();
    if !output.components.is_empty() {
        out.push_str("import type React from \"react\";\n");
    }
    let ts_usage = collect_output_ts_type_usage(output);
    let ext_imports = ExternalImportTable::from_output(output, false);
    let mut comp_metas: Vec<(&LoweredComponent, ComponentReactMeta)> =
        Vec::with_capacity(output.components.len());
    let mut referenced_comp_namespaces: BTreeSet<String> = BTreeSet::new();
    let mut referenced_ext_locals: BTreeSet<String> = BTreeSet::new();
    for comp in &output.components {
        let mut meta = ComponentReactMeta::default();
        collect_component_react_meta(&comp.root, false, &ext_imports, &mut meta);
        prune_shadowed_named_nodes(comp, &mut meta);
        for kind in meta.named_nodes.values() {
            if let NamedTargetKind::ComponentRef(cref) = kind {
                if let Some((ns, _)) = cref.split_once('.') {
                    referenced_comp_namespaces.insert(ns.to_string());
                } else {
                    referenced_ext_locals.insert(cref.clone());
                }
            }
        }
        comp_metas.push((comp, meta));
    }
    ext_imports.emit_imports(&mut out, true, Some(&referenced_ext_locals));
    for imp in &output.imports {
        let needs_types = imp.has_public_types && ts_usage.used_namespaces.contains(&imp.namespace);
        let needs_comps =
            imp.has_html_components && referenced_comp_namespaces.contains(&imp.namespace);
        if needs_types || needs_comps {
            let dts_imp = if let Some(ref pkg_imp) = imp.react_import {
                pkg_imp.clone()
            } else if let Some(ext) = relative_pc_import_ext {
                if imp.path.ends_with(".pc") {
                    format!("{}{ext}", imp.path)
                } else {
                    imp.path.clone()
                }
            } else {
                imp.path.clone()
            };
            out.push_str(&format!(
                "import type * as {} from \"{dts_imp}\";\n",
                imp.namespace
            ));
        }
    }
    let mut script_aliases: BTreeMap<String, String> = BTreeMap::new();
    for comp in &output.components {
        for script in &comp.scripts {
            let is_react = script.target.is_empty()
                || script.target.eq_ignore_ascii_case("react")
                || script.target.eq_ignore_ascii_case("tsx");
            if is_react && !script.src.is_empty() {
                let import_path = strip_ts_ext(&script.src).to_string();
                let next_idx = script_aliases.len();
                script_aliases
                    .entry(import_path)
                    .or_insert_with(|| format!("_script_{next_idx}"));
            }
        }
    }
    for (import_path, alias) in &script_aliases {
        let escaped = serde_json::to_string(import_path).unwrap_or_else(|_| "\"\"".to_string());
        out.push_str(&format!("import type * as {alias} from {escaped};\n"));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    write_ts_type_decls(&mut out, output, &ts_usage);
    if !output.public_styles.is_empty() || !output.components.is_empty() {
        write_pc_style_ts_types(&mut out);
        out.push_str("export declare function pcStyle(...inputs: PcStyleInput[]): string;\n\n");
    }
    if !output.public_tokens.is_empty() {
        for (name, _) in &output.public_tokens {
            out.push_str(&format!("export declare const {name}: string;\n"));
        }
        out.push('\n');
    }
    if !output.public_styles.is_empty() {
        for es in &output.public_styles {
            out.push_str(&format!("export declare const {}: PcStyle;\n", es.name));
        }
        out.push('\n');
    }
    for (comp, meta) in &comp_metas {
        write_base_props_type(&mut out, comp, meta);
        let root_el_ty = component_root_tag(comp)
            .map(html_element_type_for_tag)
            .unwrap_or("HTMLElement");
        let react_script = comp.scripts.iter().find(|s| {
            !s.src.is_empty()
                && (s.target.is_empty()
                    || s.target.eq_ignore_ascii_case("react")
                    || s.target.eq_ignore_ascii_case("tsx"))
        });
        if comp.is_public {
            if let Some(script) = react_script {
                let import_path = strip_ts_ext(&script.src);
                let alias = script_aliases
                    .get(import_path)
                    .map(String::as_str)
                    .unwrap_or("_script_0");
                let fn_name = script.name.as_deref().unwrap_or(&comp.name);
                let member_access = if is_safe_js_ident(fn_name) {
                    format!("{alias}.{fn_name}")
                } else {
                    let key =
                        serde_json::to_string(fn_name).unwrap_or_else(|_| "\"default\"".to_string());
                    format!("{alias}[{key}]")
                };
                out.push_str(&format!(
                    "export declare const {}: ReturnType<typeof {member_access}>;\n",
                    comp.name
                ));
                out.push_str(&format!(
                    "export type {}Props = React.ComponentProps<typeof {}>;\n\n",
                    comp.name, comp.name
                ));
            } else {
                out.push_str(&format!(
                    "export type {}Props = Base{}Props;\n",
                    comp.name, comp.name
                ));
                out.push_str(&format!(
                    "export declare const {}: React.ComponentType<Base{}Props & React.RefAttributes<{root_el_ty}>>;\n\n",
                    comp.name, comp.name
                ));
            }
        }
    }
    out
}

pub(super) fn build_react_part_overrides(
    graph: &PcGraph,
    caller_file: &str,
    token_prefix: Option<&str>,
    resolved: &paperclip::ResolvedInstanceOverrides,
) -> BTreeMap<String, ReactPartOverride> {
    let mut out = BTreeMap::new();
    for (field_name, node_ov) in &resolved.elements {
        let mut part = ReactPartOverride::default();
        for (k, v) in &node_ov.attrs {
            part.attrs.insert(
                k.clone(),
                resolve_expr_preserving_token_vars(graph, caller_file, v, token_prefix),
            );
        }
        if let Some(ref txt) = node_ov.text {
            part.text = Some(resolve_expr_preserving_token_vars(
                graph,
                caller_file,
                txt,
                token_prefix,
            ));
        }
        for vname in &node_ov.variants {
            let cls = format!("v-{}", sanitize_ident(vname));
            if !part.class_names.contains(&cls) {
                part.class_names.push(cls);
            }
        }
        if !part.is_empty() {
            out.insert(field_name.clone(), part);
        }
    }
    for (field_name, child_ov) in &resolved.children {
        let mut part = ReactPartOverride::default();
        for (k, v) in &child_ov.direct.attrs {
            part.attrs.insert(
                k.clone(),
                resolve_expr_preserving_token_vars(graph, caller_file, v, token_prefix),
            );
        }
        if let Some(ref txt) = child_ov.direct.text {
            part.text = Some(resolve_expr_preserving_token_vars(
                graph,
                caller_file,
                txt,
                token_prefix,
            ));
        }
        if !child_ov.direct.variants.is_empty() {
            if let Some((_, child_comp)) = graph.resolve_component(
                &child_ov.target_file,
                None,
                &child_ov.target_component,
            ) {
                let acts =
                    paperclip::resolve_variant_activations(child_comp, &child_ov.direct.variants);
                part.bool_variants = acts.bool_variants;
                part.exclusive_variants = acts.exclusive_variants;
                for raw in acts.raw_variants {
                    let cls = format!("v-{}", sanitize_ident(&raw));
                    if !part.class_names.contains(&cls) {
                        part.class_names.push(cls);
                    }
                }
            } else {
                for raw in &child_ov.direct.variants {
                    let cls = format!("v-{}", sanitize_ident(raw));
                    if !part.class_names.contains(&cls) {
                        part.class_names.push(cls);
                    }
                }
            }
        }
        part.nested =
            build_react_part_overrides(graph, caller_file, token_prefix, &child_ov.nested);
        if !part.is_empty() {
            out.insert(field_name.clone(), part);
        }
    }
    out
}

pub(super) fn ts_object_key(key: &str) -> String {
    let valid_ident = !key.is_empty()
        && key
            .chars()
            .enumerate()
            .all(|(i, c)| c == '_' || c == '$' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit()));
    if valid_ident {
        key.to_string()
    } else {
        serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
    }
}

pub(super) fn react_part_override_to_ts(part: &ReactPartOverride) -> String {
    let mut entries = Vec::new();
    for (k, v) in &part.attrs {
        entries.push(format!("{}: {}", ts_object_key(k), expr_to_ts_literal(v)));
    }
    for (vn, on) in &part.bool_variants {
        entries.push(format!("{}: {on}", ts_object_key(vn)));
    }
    for (grp, st) in &part.exclusive_variants {
        let lit = serde_json::to_string(st).unwrap_or_else(|_| format!("\"{st}\""));
        entries.push(format!("{}: {lit}", ts_object_key(grp)));
    }
    if !part.class_names.is_empty() {
        let cls = serde_json::to_string(&part.class_names.join(" "))
            .unwrap_or_else(|_| "\"\"".to_string());
        entries.push(format!("className: {cls}"));
    }
    if let Some(ref txt) = part.text {
        entries.push(format!("children: {}", expr_to_ts_literal(txt)));
    }
    for (sub_name, sub_ov) in &part.nested {
        if !sub_ov.is_empty() {
            entries.push(format!(
                "{}: {}",
                ts_object_key(sub_name),
                react_part_override_to_ts(sub_ov)
            ));
        }
    }
    format!("{{ {} }}", entries.join(", "))
}

pub(super) fn collect_descendant_source_ids(nodes: &[HtmlNode], out: &mut BTreeSet<String>) {
    for node in nodes {
        match node {
            HtmlNode::Element {
                source_id,
                react_instance,
                children,
                ..
            } => {
                if !source_id.is_empty() {
                    out.insert(source_id.clone());
                }
                if let Some(call) = react_instance {
                    for slot_nodes in call.slots.values() {
                        collect_descendant_source_ids(slot_nodes, out);
                    }
                }
                collect_descendant_source_ids(children, out);
            }
            HtmlNode::Text { source_id, .. } => {
                if !source_id.is_empty() {
                    out.insert(source_id.clone());
                }
            }
            HtmlNode::SlotStart { source_id, .. } => {
                if let Some(id) = source_id {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn pascal_signal_ident(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// Returns a direct JS expression (without JSX Fragment wrapping `<>...</>`) when a named slot's
/// body is a single unstyled text node or a single forwarded slot. Preserves `typeof value === "string"`
/// for external components like Prism `Item.label` / `Item.description` that detect plain strings
/// for single-line ellipsis truncation.
pub(super) fn direct_slot_prop_expr(
    slot_nodes: &[HtmlNode],
    required_props: &BTreeSet<String>,
    opts: &ReactCodegenOptions,
) -> Option<String> {
    match slot_nodes {
        [HtmlNode::Text {
            value,
            prop_name,
            class_name: None,
            ..
        }] => {
            if let Some(pname) = prop_name {
                if required_props.contains(pname) {
                    Some(format!("props.{pname}"))
                } else {
                    let def_json =
                        serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
                    Some(format!("props.{pname} ?? {def_json}"))
                }
            } else {
                Some(serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string()))
            }
        }
        [HtmlNode::SlotStart { name, .. }, HtmlNode::SlotEnd { .. }] => {
            Some(format!("props.{name}"))
        }
        _ => {
            if let (Some(HtmlNode::SlotStart { name, .. }), Some(HtmlNode::SlotEnd { .. })) =
                (slot_nodes.first(), slot_nodes.last())
            {
                let mut depth = 0usize;
                let mut balanced_to_end = true;
                for (idx, n) in slot_nodes.iter().enumerate() {
                    match n {
                        HtmlNode::SlotStart { .. } => depth += 1,
                        HtmlNode::SlotEnd { .. } => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 && idx + 1 < slot_nodes.len() {
                                balanced_to_end = false;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if balanced_to_end && depth == 0 {
                    let inner = &slot_nodes[1..slot_nodes.len() - 1];
                    if !opts.slot_fallbacks_at_runtime || inner.is_empty() {
                        return Some(format!("props.{name}"));
                    }
                    if let Some(fallback_expr) =
                        direct_slot_prop_expr(inner, required_props, opts)
                    {
                        return Some(format!("props.{name} ?? {fallback_expr}"));
                    }
                }
            }
            None
        }
    }
}

/// Computes the combined De Morgan signal-disabled expression (`props.aDisabled && props.bDisabled`)
/// across all signal forwards on a component call.
pub(super) fn combined_signal_disabled_expr(fwds: &[paperclip::SignalForward]) -> Option<String> {
    let mut all_dis_props: Vec<String> = Vec::new();
    for f in fwds {
        let dis = format!("props.{}Disabled", f.target);
        if !all_dis_props.contains(&dis) {
            all_dis_props.push(dis);
        }
    }
    if all_dis_props.is_empty() {
        None
    } else {
        Some(all_dis_props.join(" && "))
    }
}

/// Computes per-event `<event>Disabled` gate expressions for internal Paperclip child components.
pub(super) fn child_event_disabled_gates(fwds: &[paperclip::SignalForward]) -> BTreeMap<String, String> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in fwds {
        let entry = grouped.entry(f.event.clone()).or_default();
        let dis = format!("props.{}Disabled", f.target);
        if !entry.contains(&dis) {
            entry.push(dis);
        }
    }
    grouped
        .into_iter()
        .map(|(ev, dis)| (format!("{ev}Disabled"), dis.join(" && ")))
        .collect()
}

/// Emit `on<Event>={...}` callbacks and auto-disabled props for signal forwards (`on press -> save`)
/// declared on external `script(target: "react")` components (e.g. Prism UI) and internal Paperclip
/// child components.
pub(super) fn emit_component_signal_forward_props(
    out: &mut String,
    fwds: &[paperclip::SignalForward],
    meta: &ComponentReactMeta,
    explicit_arg_keys: &BTreeSet<&str>,
    external_disabled_prop: Option<&str>,
    forward_child_disabled: bool,
) {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    let mut all_dis_props: Vec<String> = Vec::new();
    for f in fwds {
        let dis = format!("props.{}Disabled", f.target);
        if !all_dis_props.contains(&dis) {
            all_dis_props.push(dis);
        }
        if let Some((_, targets)) = grouped.iter_mut().find(|(ev, _)| ev == &f.event) {
            if !targets.contains(&f.target) {
                targets.push(f.target.clone());
            }
        } else {
            grouped.push((f.event.clone(), vec![f.target.clone()]));
        }
    }

    // Guard every forwarded target independently with `!props.<target>Disabled` so partially
    // disabled multi-signal controls (e.g. `TextField` with `change` enabled and `commit` disabled)
    // and external controls without `isDisabled` (e.g. `Banner.onAction`) never fire disabled signals.
    let guard_callbacks_with_disabled = true;

    for (event, targets) in &grouped {
        let ev_pascal = pascal_signal_ident(event);
        let cb_prop = format!("on{ev_pascal}");
        if !explicit_arg_keys.contains(cb_prop.as_str()) {
            let max_arity = targets
                .iter()
                .map(|t| meta.signal_params.get(t).map_or(0, Vec::len))
                .max()
                .unwrap_or(0);
            if max_arity == 0 {
                let calls: Vec<String> = targets
                    .iter()
                    .map(|t| {
                        let call = format!("props.on{}?.()", pascal_signal_ident(t));
                        if guard_callbacks_with_disabled {
                            format!("if (!props.{t}Disabled) {call}")
                        } else {
                            call
                        }
                    })
                    .collect();
                out.push_str(&format!(" {cb_prop}={{() => {{ {}; }}}}", calls.join("; ")));
            } else {
                let param_names: Vec<String> = (0..max_arity).map(|i| format!("_a{i}")).collect();
                let mut stmts: Vec<String> = Vec::new();
                for t in targets {
                    let t_pascal = pascal_signal_ident(t);
                    let tys = meta.signal_params.get(t).map(Vec::as_slice).unwrap_or(&[]);
                    if tys.is_empty() {
                        let call = format!("props.on{t_pascal}?.()");
                        if guard_callbacks_with_disabled {
                            stmts.push(format!("if (!props.{t}Disabled) {call}"));
                        } else {
                            stmts.push(call);
                        }
                    } else {
                        let mut args: Vec<String> = Vec::new();
                        let mut guards: Vec<String> = Vec::new();
                        if guard_callbacks_with_disabled {
                            guards.push(format!("!props.{t}Disabled"));
                        }
                        for (idx, ty) in tys.iter().enumerate() {
                            let arg_name = format!("_a{idx}");
                            match ty.as_str() {
                                "string" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("String({arg_name})"));
                                }
                                "number" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Number({arg_name})"));
                                }
                                "boolean" => {
                                    args.push(format!("Boolean({arg_name})"));
                                }
                                "string[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, String)"));
                                }
                                "number[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, Number)"));
                                }
                                "boolean[]" => {
                                    guards.push(format!("{arg_name} != null"));
                                    args.push(format!("Array.from({arg_name}, Boolean)"));
                                }
                                _ => {
                                    args.push(arg_name);
                                }
                            }
                        }
                        let call_expr = format!("props.on{t_pascal}?.({})", args.join(", "));
                        if guards.is_empty() {
                            stmts.push(call_expr);
                        } else {
                            stmts.push(format!("if ({}) {call_expr}", guards.join(" && ")));
                        }
                    }
                }
                out.push_str(&format!(
                    " {cb_prop}={{({}) => {{ {}; }}}}",
                    param_names.join(", "),
                    stmts.join("; ")
                ));
            }
        }
        if forward_child_disabled {
            let dis_prop_name = format!("{event}Disabled");
            if !explicit_arg_keys.contains(dis_prop_name.as_str()) {
                let ev_dis: Vec<String> = targets
                    .iter()
                    .map(|t| format!("props.{t}Disabled"))
                    .collect();
                out.push_str(&format!(
                    " {dis_prop_name}={{Boolean({})}}",
                    ev_dis.join(" && ")
                ));
            }
        }
    }

    if !forward_child_disabled {
        if let Some(dis_attr) = external_disabled_prop {
            if !explicit_arg_keys.contains(dis_attr) && !all_dis_props.is_empty() {
                out.push_str(&format!(
                    " {dis_attr}={{Boolean({})}}",
                    all_dis_props.join(" && ")
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn write_jsx_node(
    out: &mut String,
    node: &HtmlNode,
    indent_lvl: usize,
    is_root: bool,
    has_dynamic_vars: bool,
    root_own_keys: &[String],
    meta: &ComponentReactMeta,
    required_props: &BTreeSet<String>,
    comp_name: &str,
    opts: &ReactCodegenOptions,
    ext_imports: &ExternalImportTable,
) {
    let named_nodes = &meta.named_nodes;
    let pad = "  ".repeat(indent_lvl);
    match node {
        HtmlNode::Element {
            source_id,
            tag,
            class_name,
            name,
            attrs,
            attr_props,
            react_instance,
            children,
            ..
        } => {
            if let Some(call) = react_instance {
                if let Some(ref ext) = call.external_script {
                    let tag_ref =
                        ext_imports.local_ident(&ext.src, &ext.export_name, ext.is_default);
                    let use_style_wrapper =
                        ext.has_outer_styles && ext.style_mode.as_deref() == Some("wrapper");
                    let prov_mode = ext.provenance_mode.as_deref().unwrap_or("wrapper");
                    let dev_inst_id = opts.dev_provenance_file.as_deref().and_then(|dev_file| {
                        (!dev_file.is_empty() && !source_id.is_empty())
                            .then(|| format!("{}#{}", escape_html(dev_file), escape_html(source_id)))
                    });
                    let use_prov_wrapper = dev_inst_id.is_some() && prov_mode == "wrapper";

                    let mut inner_indent = indent_lvl;
                    let traps_focus_attr = if ext.traps_focus {
                        " data-pc-traps-focus=\"true\""
                    } else {
                        ""
                    };
                    let reveal_attr = ext
                        .reveal_rule
                        .as_ref()
                        .map(|(p, v)| {
                            let mut attr = format!(
                                " data-pc-reveal=\"{}={}\"",
                                escape_html(p),
                                escape_html(v)
                            );
                            if dev_inst_id.is_some() {
                                let mut desc_ids = BTreeSet::new();
                                for slot_nodes in call.slots.values() {
                                    collect_descendant_source_ids(slot_nodes, &mut desc_ids);
                                }
                                collect_descendant_source_ids(children, &mut desc_ids);
                                if !desc_ids.is_empty() {
                                    let joined: Vec<String> =
                                        desc_ids.into_iter().map(|id| escape_html(&id)).collect();
                                    attr.push_str(&format!(
                                        " data-pc-reveal-descendants=\"{}\"",
                                        joined.join(",")
                                    ));
                                }
                            }
                            attr
                        })
                        .unwrap_or_default();
                    if use_prov_wrapper {
                        let inst_attr = dev_inst_id.as_deref().unwrap_or("");
                        out.push_str(&format!(
                            "{pad}<span data-pc-inst=\"{inst_attr}\" data-pc-external=\"{}\"{traps_focus_attr}{reveal_attr} style={{{{ display: \"contents\" }}}}>\n",
                            escape_html(&call.component_name)
                        ));
                        inner_indent += 1;
                    }
                    if use_style_wrapper {
                        let wpad = "  ".repeat(inner_indent);
                        out.push_str(&format!("{wpad}<div className=\"{}\">\n", call.scope_class));
                        inner_indent += 1;
                    }
                    let cpad = "  ".repeat(inner_indent);
                    out.push_str(&format!("{cpad}<{tag_ref}"));
                    if let Some(ref inst_attr) = dev_inst_id {
                        if prov_mode == "attr" {
                            out.push_str(&format!(
                                " data-pc-inst=\"{inst_attr}\"{traps_focus_attr}{reveal_attr}"
                            ));
                        }
                    }
                    let mut all_arg_keys: BTreeSet<&str> = BTreeSet::new();
                    for k in call.static_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    for k in call.prop_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    for k in call.external_symbol_args.keys() {
                        all_arg_keys.insert(k.as_str());
                    }
                    let ext_auto_dis = if ext.disabled_prop.is_some() {
                        combined_signal_disabled_expr(&call.signal_forwards)
                    } else {
                        None
                    };
                    for &k in &all_arg_keys {
                        let merge_dis_gate = if ext.disabled_prop.as_deref() == Some(k) {
                            ext_auto_dis.as_deref()
                        } else {
                            None
                        };
                        if let Some((sym_pkg, sym_name)) = call.external_symbol_args.get(k) {
                            let local_sym = ext_imports.local_ident(sym_pkg, sym_name, false);
                            out.push_str(&format!(" {k}={{{local_sym}}}"));
                        } else if let Some(pname) = call.prop_args.get(k) {
                            let val_expr = if let Some(expr) = call.static_expr_args.get(k) {
                                let def_ts = expr_to_ts_literal(expr);
                                format!("props.{pname} ?? {def_ts}")
                            } else {
                                format!("props.{pname}")
                            };
                            if let Some(gate) = merge_dis_gate {
                                if val_expr == gate {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                                } else {
                                    out.push_str(&format!(
                                        " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                                    ));
                                }
                            } else {
                                out.push_str(&format!(" {k}={{{val_expr}}}"));
                            }
                        } else if let Some(expr) = call.static_expr_args.get(k) {
                            let v = call.static_args.get(k).map(String::as_str).unwrap_or("");
                            if let Some(gate) = merge_dis_gate {
                                match expr {
                                    Expr::Bool(true) => out.push_str(&format!(" {k}={{true}}")),
                                    Expr::Bool(false) => {
                                        out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                    }
                                    _ => out.push_str(&format!(
                                        " {k}={{Boolean({}) || Boolean({gate})}}",
                                        expr_to_ts_literal(expr)
                                    )),
                                }
                            } else {
                                match expr {
                                    Expr::Map(_) | Expr::List(_) | Expr::Number(_) | Expr::Bool(_) => {
                                        out.push_str(&format!(" {k}={{{}}}", expr_to_ts_literal(expr)));
                                    }
                                    _ => {
                                        out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                                    }
                                }
                            }
                        } else if let Some(v) = call.static_args.get(k) {
                            if let Some(gate) = merge_dis_gate {
                                match v.as_str() {
                                    "true" => out.push_str(&format!(" {k}={{true}}")),
                                    "false" | "" => {
                                        out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                    }
                                    _ => out.push_str(&format!(
                                        " {k}={{Boolean({}) || Boolean({gate})}}",
                                        serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                                    )),
                                }
                            } else {
                                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                            }
                        }
                    }
                    for (vname, is_on) in &call.bool_variants {
                        out.push_str(&format!(" {vname}={{{is_on}}}"));
                    }
                    if !call.signal_forwards.is_empty() {
                        emit_component_signal_forward_props(
                            out,
                            &call.signal_forwards,
                            meta,
                            &all_arg_keys,
                            ext.disabled_prop.as_deref(),
                            false,
                        );
                    }
                    let exposed_inst_name = meta
                        .source_id_to_prop
                        .get(source_id)
                        .map(String::as_str)
                        .or(call.instance_name.as_deref())
                        .filter(|n| named_nodes.contains_key(*n));
                    for (slot_name, slot_nodes) in &call.slots {
                        if slot_name == "children" {
                            continue;
                        }
                        if slot_nodes.is_empty() {
                            if call.explicit_empty_slots.contains(slot_name) {
                                out.push_str(&format!(" {slot_name}={{null}}"));
                            }
                            continue;
                        }
                        if let Some(render_params) = ext.slot_render_params.get(slot_name) {
                            let param_list = render_params.join(", ");
                            out.push_str(&format!(" {slot_name}={{({{ {param_list} }}: any) => (<>"));
                            write_jsx_children(
                                out,
                                slot_nodes,
                                0,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str("</>)}}");
                        } else if let Some(direct_expr) =
                            direct_slot_prop_expr(slot_nodes, required_props, opts)
                        {
                            out.push_str(&format!(" {slot_name}={{{direct_expr}}}"));
                        } else {
                            out.push_str(&format!(" {slot_name}={{<>"));
                            write_jsx_children(
                                out,
                                slot_nodes,
                                0,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str("</>}");
                        }
                    }
                    if ext.has_outer_styles && !use_style_wrapper {
                        if let Some(inst_name) = exposed_inst_name {
                            out.push_str(&format!(
                                " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [\"as\", \"className\"])}} className={{[\"{}\", props.{inst_name}?.className].filter(Boolean).join(\" \")}}",
                                call.scope_class
                            ));
                        } else {
                            out.push_str(&format!(" className=\"{}\"", call.scope_class));
                        }
                    } else if let Some(inst_name) = exposed_inst_name {
                        out.push_str(&format!(
                            " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [\"as\"])}}"
                        ));
                    }
                    if let Some(ref inst_attr) = dev_inst_id {
                        out.push_str(&format!(
                            " {{...((globalThis as Record<string, any>).__dwStageOverrides?.[{}])}}",
                            serde_json::to_string(inst_attr).unwrap_or_else(|_| format!("\"{inst_attr}\""))
                        ));
                    }
                    if let Some(default_children) = call.slots.get("children") {
                        if !default_children.is_empty() {
                            out.push_str(">\n");
                            write_jsx_children(
                                out,
                                default_children,
                                inner_indent + 1,
                                meta,
                                required_props,
                                comp_name,
                                opts,
                                ext_imports,
                            );
                            out.push_str(&format!("{cpad}</{tag_ref}>\n"));
                        } else {
                            out.push_str(" />\n");
                        }
                    } else {
                        out.push_str(" />\n");
                    }
                    if use_style_wrapper {
                        let wpad = "  ".repeat(if use_prov_wrapper {
                            indent_lvl + 1
                        } else {
                            indent_lvl
                        });
                        out.push_str(&format!("{wpad}</div>\n"));
                    }
                    if use_prov_wrapper {
                        out.push_str(&format!("{pad}</span>\n"));
                    }
                    return;
                }

                let tag_ref = match &call.import_namespace {
                    Some(ns) => format!("{ns}.{}", call.component_name),
                    None => call.component_name.clone(),
                };
                out.push_str(&format!("{pad}<{tag_ref}"));
                out.push_str(&format!(" $$scopeClassName=\"{}\"", call.scope_class));
                if let Some(ref dev_file) = opts.dev_provenance_file {
                    if !dev_file.is_empty() && !source_id.is_empty() {
                        out.push_str(&format!(
                            " data-pc-inst=\"{}#{}\"",
                            escape_html(dev_file),
                            escape_html(source_id)
                        ));
                    }
                }
                let mut all_arg_keys: BTreeSet<&str> = BTreeSet::new();
                for k in call.static_args.keys() {
                    all_arg_keys.insert(k.as_str());
                }
                for k in call.prop_args.keys() {
                    all_arg_keys.insert(k.as_str());
                }
                let child_dis_gates = child_event_disabled_gates(&call.signal_forwards);
                for &k in &all_arg_keys {
                    let merge_dis_gate = child_dis_gates.get(k).map(String::as_str);
                    if let Some(pname) = call.prop_args.get(k) {
                        let val_expr = if let Some(expr) = call.static_expr_args.get(k) {
                            let def_ts = expr_to_ts_literal(expr);
                            format!("props.{pname} ?? {def_ts}")
                        } else {
                            format!("props.{pname}")
                        };
                        if let Some(gate) = merge_dis_gate {
                            if val_expr == gate {
                                out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                            } else {
                                out.push_str(&format!(
                                    " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                                ));
                            }
                        } else {
                            out.push_str(&format!(" {k}={{{val_expr}}}"));
                        }
                    } else if let Some(expr) = call.static_expr_args.get(k) {
                        let v = call.static_args.get(k).map(String::as_str).unwrap_or("");
                        if let Some(gate) = merge_dis_gate {
                            match expr {
                                Expr::Bool(true) => out.push_str(&format!(" {k}={{true}}")),
                                Expr::Bool(false) => {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                }
                                _ => out.push_str(&format!(
                                    " {k}={{Boolean({}) || Boolean({gate})}}",
                                    expr_to_ts_literal(expr)
                                )),
                            }
                        } else {
                            match expr {
                                Expr::Map(_) | Expr::List(_) | Expr::Number(_) | Expr::Bool(_) => {
                                    out.push_str(&format!(" {k}={{{}}}", expr_to_ts_literal(expr)));
                                }
                                _ => {
                                    out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                                }
                            }
                        }
                    } else if let Some(v) = call.static_args.get(k) {
                        if let Some(gate) = merge_dis_gate {
                            match v.as_str() {
                                "true" => out.push_str(&format!(" {k}={{true}}")),
                                "false" | "" => {
                                    out.push_str(&format!(" {k}={{Boolean({gate})}}"))
                                }
                                _ => out.push_str(&format!(
                                    " {k}={{Boolean({}) || Boolean({gate})}}",
                                    serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                                )),
                            }
                        } else {
                            out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                        }
                    }
                }
                for (vname, is_on) in &call.bool_variants {
                    out.push_str(&format!(" {vname}={{{is_on}}}"));
                }
                if !call.signal_forwards.is_empty() {
                    emit_component_signal_forward_props(
                        out,
                        &call.signal_forwards,
                        meta,
                        &all_arg_keys,
                        None,
                        true,
                    );
                }
                let exposed_inst_name = meta
                    .source_id_to_prop
                    .get(source_id)
                    .map(String::as_str)
                    .or(call.instance_name.as_deref())
                    .filter(|n| named_nodes.contains_key(*n));
                for (part_name, part_ov) in &call.part_overrides {
                    if part_ov.is_empty() {
                        continue;
                    }
                    let ts_obj = react_part_override_to_ts(part_ov);
                    if let Some(inst_name) = exposed_inst_name {
                        out.push_str(&format!(
                            " {part_name}={{{{ ...{ts_obj}, ...(props.{inst_name} as Record<string, Record<string, unknown>> | undefined)?.{part_name} }}}}"
                        ));
                    } else {
                        out.push_str(&format!(" {part_name}={{{ts_obj}}}"));
                    }
                }
                for (slot_name, slot_nodes) in &call.slots {
                    if slot_name == "children" {
                        continue;
                    }
                    if slot_nodes.is_empty() {
                        if call.explicit_empty_slots.contains(slot_name) {
                            out.push_str(&format!(" {slot_name}={{null}}"));
                        }
                        continue;
                    }
                    if let Some(direct_expr) =
                        direct_slot_prop_expr(slot_nodes, required_props, opts)
                    {
                        out.push_str(&format!(" {slot_name}={{{direct_expr}}}"));
                    } else {
                        out.push_str(&format!(" {slot_name}={{<>"));
                        write_jsx_children(
                            out,
                            slot_nodes,
                            0,
                            meta,
                            required_props,
                            comp_name,
                            opts,
                            ext_imports,
                        );
                        out.push_str("</>}");
                    }
                }
                if let Some(inst_name) = exposed_inst_name {
                    let mut omit_list = vec!["\"as\"".to_string(), "\"className\"".to_string()];
                    for part_name in call.part_overrides.keys() {
                        omit_list.push(format!("\"{part_name}\""));
                    }
                    out.push_str(&format!(
                        " {{..._omit(props.{inst_name} as Record<string, unknown> | undefined, [{}])}} className={{props.{inst_name}?.className}}",
                        omit_list.join(", ")
                    ));
                }
                if let Some(default_children) = call.slots.get("children") {
                    if !default_children.is_empty() {
                        out.push_str(">\n");
                        write_jsx_children(
                            out,
                            default_children,
                            indent_lvl + 1,
                            meta,
                            required_props,
                            comp_name,
                            opts,
                            ext_imports,
                        );
                        out.push_str(&format!("{pad}</{tag_ref}>\n"));
                        return;
                    }
                }
                out.push_str(" />\n");
                return;
            }

            let exposed_name = meta
                .source_id_to_prop
                .get(source_id)
                .map(String::as_str)
                .or(name.as_deref())
                .filter(|n| named_nodes.contains_key(*n));

            let jsx_tag = if let Some(el_name) = exposed_name {
                format!("_{}Tag", sanitize_ident(el_name))
            } else {
                tag.clone()
            };

            out.push_str(&format!("{pad}<{jsx_tag}"));
            if is_root {
                if exposed_name.is_some() {
                    out.push_str(" ref={ref as React.Ref<never>}");
                } else if html_element_type_for_tag(tag) != "HTMLElement" {
                    out.push_str(" ref={ref}");
                } else {
                    let jsx_el = match tag.as_str() {
                        "div" => "HTMLDivElement",
                        "span" => "HTMLSpanElement",
                        "p" => "HTMLParagraphElement",
                        "ul" => "HTMLUListElement",
                        "ol" => "HTMLOListElement",
                        "li" => "HTMLLIElement",
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "HTMLHeadingElement",
                        "table" => "HTMLTableElement",
                        "tr" => "HTMLTableRowElement",
                        "td" | "th" => "HTMLTableCellElement",
                        "hr" => "HTMLHRElement",
                        "pre" => "HTMLPreElement",
                        _ => "HTMLElement",
                    };
                    if jsx_el == "HTMLElement" {
                        out.push_str(" ref={ref}");
                    } else {
                        out.push_str(&format!(" ref={{ref as React.Ref<{jsx_el}>}}"));
                    }
                }
            }
            let is_form_input = matches!(tag.as_str(), "input" | "textarea" | "select");
            let mut all_attr_keys: BTreeSet<&str> = BTreeSet::new();
            for k in attrs.keys() {
                all_attr_keys.insert(k.as_str());
            }
            for k in attr_props.keys() {
                all_attr_keys.insert(k.as_str());
            }
            let is_interactive_control =
                matches!(tag.as_str(), "button" | "input" | "select" | "textarea");
            let native_dis_gate: Option<String> = if is_interactive_control {
                meta.signal_forwards.get(source_id).and_then(|fwds| {
                    let mut dis_props: Vec<String> = Vec::new();
                    for f in fwds {
                        let dis = format!("props.{}Disabled", f.target);
                        if !dis_props.contains(&dis) {
                            dis_props.push(dis);
                        }
                    }
                    if dis_props.is_empty() {
                        None
                    } else {
                        Some(dis_props.join(" && "))
                    }
                })
            } else {
                None
            };
            for &k in &all_attr_keys {
                let merge_native_dis = if k == "disabled" {
                    native_dis_gate.as_deref()
                } else {
                    None
                };
                if let Some(pname) = attr_props.get(k) {
                    if let Some(gate) = merge_native_dis {
                        let val_expr = match attrs.get(k).map(String::as_str) {
                            Some("true") => format!("props.{pname} ?? true"),
                            Some("false") => format!("props.{pname} ?? false"),
                            Some(v) => {
                                let def_json =
                                    serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string());
                                format!("props.{pname} ?? {def_json}")
                            }
                            None => format!("props.{pname}"),
                        };
                        if val_expr == gate {
                            out.push_str(&format!(" {k}={{Boolean({gate})}}"));
                        } else {
                            out.push_str(&format!(
                                " {k}={{Boolean({val_expr}) || Boolean({gate})}}"
                            ));
                        }
                    } else if let Some(v) = attrs.get(k) {
                        let def_json =
                            serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string());
                        if k.starts_with("aria-") && v == "false" {
                            out.push_str(&format!(" {k}={{props.{pname} ? \"true\" : \"false\"}}"));
                        } else {
                            out.push_str(&format!(" {k}={{props.{pname} ?? {def_json}}}"));
                        }
                    } else {
                        out.push_str(&format!(" {k}={{props.{pname}}}"));
                    }
                } else if let Some(v) = attrs.get(k) {
                    if let Some(gate) = merge_native_dis {
                        match v.as_str() {
                            "true" => out.push_str(" disabled={true}"),
                            "false" => out.push_str(&format!(" disabled={{Boolean({gate})}}")),
                            _ => out.push_str(&format!(
                                " disabled={{Boolean({}) || Boolean({gate})}}",
                                serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
                            )),
                        }
                    } else {
                        let jsx_k = if is_form_input && k == "value" {
                            "defaultValue"
                        } else {
                            k
                        };
                        out.push_str(&format!(" {jsx_k}=\"{}\"", escape_html(v)));
                    }
                }
            }
            if let Some(fwds) = meta.signal_forwards.get(source_id) {
                let mut click_sigs: Vec<(String, String)> = Vec::new();
                let mut dblclick_sigs: Vec<(String, String)> = Vec::new();
                let mut change_sigs: Vec<(String, String)> = Vec::new();
                let mut submit_sigs: Vec<(String, String)> = Vec::new();
                let mut commit_sigs: Vec<(String, String)> = Vec::new();
                let mut cancel_sigs: Vec<(String, String)> = Vec::new();
                let mut dis_props: Vec<String> = Vec::new();
                for f in fwds {
                    let mut chars = f.target.chars();
                    let pascal = match chars.next() {
                        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                        None => f.target.clone(),
                    };
                    let dis = format!("props.{}Disabled", f.target);
                    if !dis_props.contains(&dis) {
                        dis_props.push(dis);
                    }
                    let pair = (f.target.clone(), pascal);
                    match f.event.as_str() {
                        "press" | "click" => click_sigs.push(pair),
                        "dblclick" | "doublePress" => dblclick_sigs.push(pair),
                        "input" | "change" => change_sigs.push(pair),
                        "submit" => submit_sigs.push(pair),
                        "commit" => commit_sigs.push(pair),
                        "cancel" => cancel_sigs.push(pair),
                        _ => {}
                    }
                }
                if !click_sigs.is_empty() {
                    let mut needs_ev = false;
                    let calls: Vec<String> = click_sigs
                        .iter()
                        .map(|(t, p)| {
                            let args: Vec<&str> = meta
                                .signal_param_names
                                .get(t)
                                .map(|names| {
                                    names
                                        .iter()
                                        .map(|name| match name.as_str() {
                                            "stack" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey || e.metaKey || e.ctrlKey)"
                                            }
                                            "shiftKey" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey)"
                                            }
                                            "metaKey" => {
                                                needs_ev = true;
                                                "Boolean(e.metaKey)"
                                            }
                                            "ctrlKey" => {
                                                needs_ev = true;
                                                "Boolean(e.ctrlKey)"
                                            }
                                            "altKey" => {
                                                needs_ev = true;
                                                "Boolean(e.altKey)"
                                            }
                                            _ => "undefined as never",
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            format!("if (!props.{t}Disabled) props.on{p}?.({})", args.join(", "))
                        })
                        .collect();
                    let ev_param = if needs_ev { "e: React.MouseEvent" } else { "" };
                    out.push_str(&format!(" onClick={{({ev_param}) => {{ {}; }}}}", calls.join("; ")));
                }
                if !dblclick_sigs.is_empty() {
                    let mut needs_ev = false;
                    let calls: Vec<String> = dblclick_sigs
                        .iter()
                        .map(|(t, p)| {
                            let args: Vec<&str> = meta
                                .signal_param_names
                                .get(t)
                                .map(|names| {
                                    names
                                        .iter()
                                        .map(|name| match name.as_str() {
                                            "stack" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey || e.metaKey || e.ctrlKey)"
                                            }
                                            "shiftKey" => {
                                                needs_ev = true;
                                                "Boolean(e.shiftKey)"
                                            }
                                            "metaKey" => {
                                                needs_ev = true;
                                                "Boolean(e.metaKey)"
                                            }
                                            "ctrlKey" => {
                                                needs_ev = true;
                                                "Boolean(e.ctrlKey)"
                                            }
                                            "altKey" => {
                                                needs_ev = true;
                                                "Boolean(e.altKey)"
                                            }
                                            _ => "undefined as never",
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            format!("if (!props.{t}Disabled) props.on{p}?.({})", args.join(", "))
                        })
                        .collect();
                    let ev_param = if needs_ev { "e: React.MouseEvent" } else { "" };
                    out.push_str(&format!(" onDoubleClick={{({ev_param}) => {{ {}; }}}}", calls.join("; ")));
                }
                if !change_sigs.is_empty() {
                    let calls: Vec<String> = change_sigs
                        .iter()
                        .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                        .collect();
                    out.push_str(&format!(" onChange={{(e: React.ChangeEvent<HTMLInputElement>) => {{ {}; }}}}", calls.join("; ")));
                }
                if !submit_sigs.is_empty() {
                    let calls: Vec<String> = submit_sigs
                        .iter()
                        .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.()"))
                        .collect();
                    out.push_str(&format!(" onSubmit={{(e: React.FormEvent<HTMLFormElement>) => {{ e.preventDefault(); {}; }}}}", calls.join("; ")));
                }
                if !commit_sigs.is_empty() || !cancel_sigs.is_empty() {
                    let mut branches = Vec::new();
                    if !commit_sigs.is_empty() {
                        let calls: Vec<String> = commit_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                            .collect();
                        branches.push(format!("if (e.key === \"Enter\") {{ {}; }}", calls.join("; ")));
                    }
                    if !cancel_sigs.is_empty() {
                        let calls: Vec<String> = cancel_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.()"))
                            .collect();
                        branches.push(format!("if (e.key === \"Escape\") {{ {}; }}", calls.join("; ")));
                    }
                    out.push_str(&format!(" onKeyDown={{(e: React.KeyboardEvent<HTMLInputElement>) => {{ {} }}}}", branches.join(" ")));
                    if !commit_sigs.is_empty() {
                        let calls: Vec<String> = commit_sigs
                            .iter()
                            .map(|(t, p)| format!("if (!props.{t}Disabled) props.on{p}?.(e.currentTarget.value)"))
                            .collect();
                        out.push_str(&format!(" onBlur={{(e: React.FocusEvent<HTMLInputElement>) => {{ {}; }}}}", calls.join("; ")));
                    }
                }
                if !dis_props.is_empty()
                    && !all_attr_keys.contains("disabled")
                    && matches!(tag.as_str(), "button" | "input" | "select" | "textarea")
                {
                    out.push_str(&format!(" disabled={{Boolean({})}}", dis_props.join(" && ")));
                }
            }
            if is_root {
                let own_list = root_own_keys
                    .iter()
                    .map(|k| serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\"")))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!(
                    " {{..._omit(props as Record<string, unknown>, [{own_list}])}}"
                ));
            }
            if let Some(el_name) = exposed_name {
                let omit_keys = match (is_root, !children.is_empty()) {
                    (true, true) => "[\"as\", \"className\", \"style\", \"children\"]",
                    (true, false) => "[\"as\", \"className\", \"style\"]",
                    (false, true) => "[\"as\", \"className\", \"children\"]",
                    (false, false) => "[\"as\", \"className\"]",
                };
                out.push_str(&format!(
                    " {{..._omit(props.{el_name} as Record<string, unknown> | undefined, {omit_keys})}}"
                ));
            }
            if is_root {
                out.push_str(" className={rootClasses}");
                if has_dynamic_vars {
                    out.push_str(" style={rootStyle}");
                } else if let Some(el_name) = exposed_name {
                    out.push_str(&format!(" style={{{{ ...props.{el_name}?.style, ...props.style }}}}"));
                } else {
                    out.push_str(" style={props.style}");
                }
            } else if let Some(el_name) = exposed_name {
                out.push_str(&format!(
                    " className={{[\"{class_name}\", props.{el_name}?.className].filter(Boolean).join(\" \")}}"
                ));
            } else {
                out.push_str(&format!(" className=\"{class_name}\""));
            }
            if let Some(ref dev_file) = opts.dev_provenance_file {
                if !dev_file.is_empty() && !source_id.is_empty() {
                    out.push_str(&format!(
                        " data-pc-id=\"{}#{}\"",
                        escape_html(dev_file),
                        escape_html(source_id)
                    ));
                }
            }
            if children.is_empty() {
                out.push_str(" />\n");
            } else if let Some(el_name) = exposed_name {
                out.push_str(">\n");
                out.push_str(&format!(
                    "{pad}  {{props.{el_name}?.children !== undefined ? props.{el_name}.children : (<>\n"
                ));
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 2,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}  </>)}}\n"));
                out.push_str(&format!("{pad}</{jsx_tag}>\n"));
            } else {
                out.push_str(">\n");
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 1,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}</{jsx_tag}>\n"));
            }
        }
        HtmlNode::Text {
            value,
            prop_name,
            class_name,
            ..
        } => {
            let content = if let Some(pname) = prop_name {
                if required_props.contains(pname) {
                    format!("{{props.{pname}}}")
                } else {
                    format!(
                        "{{props.{pname} ?? {}}}",
                        serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
                    )
                }
            } else {
                escape_jsx_text(value)
            };
            if let Some(cls) = class_name {
                out.push_str(&format!("{pad}<span className=\"{cls}\">{content}</span>\n"));
            } else {
                out.push_str(&format!("{pad}{content}\n"));
            }
        }
        HtmlNode::SlotStart { name, .. } => {
            out.push_str(&format!("{pad}{{props.{name}}}\n"));
        }
        HtmlNode::SlotEnd { .. } => {}
        HtmlNode::MountedTarget {
            source_id,
            target,
            component_name,
            source_file,
            class_name,
            params,
            bindings,
            pins,
            variants,
            children,
            ..
        } => {
            let mc = opts.mount.resolve_for_target(target);
            let iface = opts
                .mount
                .interface_for(source_file, component_name)
                .or_else(|| mc.interface_for(source_file, component_name));
            let role_key = mc
                .role_constraint_key
                .as_deref()
                .or(opts.mount.role_constraint_key.as_deref());

            let mut param_entries: Vec<(String, String)> = Vec::new();
            let mut role_entries: Vec<(String, String)> = Vec::new();
            let mut token_entries: Vec<(String, String)> = Vec::new();
            if !bindings.is_empty() {
                for (raw_key, binding) in bindings {
                    let spec = iface.and_then(|mi| {
                        mi.params.iter().find(|p| {
                            p.name == *raw_key
                                || p.name.rsplit('.').next() == Some(raw_key.as_str())
                        })
                    });
                    let maybe_role = role_key.and_then(|rk| {
                        spec.and_then(|s| s.constraints.get(rk))
                            .and_then(Value::as_str)
                    });
                    if let Some(role_name) = maybe_role {
                        role_entries.push((
                            role_name.to_string(),
                            format_binding_jsx_value(binding, true),
                        ));
                    } else if mc.esm_module_import.is_some()
                        && matches!(binding, BindingSource::Token { .. })
                    {
                        let bound_key = spec
                            .and_then(|s| s.bind.clone())
                            .unwrap_or_else(|| raw_key.clone());
                        token_entries.push((bound_key, format_binding_jsx_value(binding, true)));
                    } else {
                        let bound_key = spec
                            .and_then(|s| s.bind.clone())
                            .unwrap_or_else(|| raw_key.clone());
                        param_entries.push((bound_key, format_binding_jsx_value(binding, false)));
                    }
                }
            } else {
                for (k, v) in params {
                    param_entries.push((
                        k.clone(),
                        serde_json::to_string(v).unwrap_or_else(|_| "null".to_string()),
                    ));
                }
            }

            let class_attr = if is_root {
                "className={rootClasses}".to_string()
            } else {
                format!("className=\"{class_name}\"")
            };
            let style_attr = if is_root {
                Some(if has_dynamic_vars {
                    "style={rootStyle}".to_string()
                } else {
                    "style={props.style}".to_string()
                })
            } else {
                None
            };

            let open_tag = if mc.bundle_extension.is_some() {
                let src_ident = mount_src_ident(source_file, component_name);
                let mut attrs = vec![class_attr, format!("src={{{src_ident}}}")];
                if let Some(sa) = style_attr {
                    attrs.push(sa);
                }
                if !param_entries.is_empty() {
                    attrs.push(format!("params={{{}}}", format_jsx_obj(&param_entries)));
                }
                if !role_entries.is_empty() {
                    attrs.push(format!("roles={{{}}}", format_jsx_obj(&role_entries)));
                }
                // If an active pinned variant matches a declared scene in MountInterface, emit `scene`
                let pinned_scene = iface.and_then(|mi| {
                    pins.iter().find_map(|(k, pin)| match pin {
                        VariantPin::On { active: true } if mi.scenes.iter().any(|s| s == k) => {
                            Some(k.as_str())
                        }
                        VariantPin::State { state } if mi.scenes.iter().any(|s| s == state) => {
                            Some(state.as_str())
                        }
                        _ => None,
                    })
                });
                if let Some(scene_id) = pinned_scene {
                    attrs.push(format!("scene=\"{scene_id}\""));
                }
                format!("{} {}", mc.react_component, attrs.join(" "))
            } else if mc.esm_module_import.is_some() {
                let engine_ident = mount_src_ident(source_file, component_name);
                let mut attrs = Vec::new();
                if is_root {
                    attrs.push("ref={ref as React.Ref<HTMLDivElement>}".to_string());
                }
                attrs.push(class_attr);
                if let Some(sa) = style_attr {
                    attrs.push(sa);
                }
                attrs.push(format!("engine={{{engine_ident}}}"));
                if !param_entries.is_empty() {
                    attrs.push(format!("params={{{}}}", format_jsx_obj(&param_entries)));
                }
                if !token_entries.is_empty() {
                    attrs.push(format!("tokens={{{}}}", format_jsx_obj(&token_entries)));
                }
                if !variants.is_empty() {
                    let variants_json =
                        serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string());
                    attrs.push(format!("variants={{{variants_json}}}"));
                }
                if is_root {
                    attrs.push("onSurfaceEvent={props.onSurfaceEvent}".to_string());
                }
                format!("{} {}", mc.react_component, attrs.join(" "))
            } else {
                let params_expr = if param_entries.is_empty() {
                    "{}".to_string()
                } else {
                    format_jsx_obj(&param_entries)
                };
                let variants_json =
                    serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string());
                let style_part = style_attr.map(|s| format!(" {s}")).unwrap_or_default();
                let mut sig_entries: Vec<(String, String)> = Vec::new();
                if let Some(fwds) = meta.signal_forwards.get(source_id) {
                    for f in fwds {
                        let mut ch = f.target.chars();
                        let pascal = match ch.next() {
                            Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                            None => String::new(),
                        };
                        sig_entries.push((f.event.clone(), format!("props.on{pascal}")));
                    }
                }
                if is_root {
                    for sname in &meta.signal_names {
                        if !sig_entries.iter().any(|(k, _)| k == sname) {
                            let mut ch = sname.chars();
                            let pascal = match ch.next() {
                                Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                                None => String::new(),
                            };
                            sig_entries.push((sname.clone(), format!("props.on{pascal}")));
                        }
                    }
                }
                let signals_part = if sig_entries.is_empty() {
                    String::new()
                } else {
                    format!(" signals={{{}}}", format_jsx_obj(&sig_entries))
                };
                format!(
                    "{} {class_attr}{style_part} target=\"{target}\" design=\"{component_name}\" params={{{params_expr}}} variants={{{variants_json}}}{signals_part}",
                    mc.react_component
                )
            };

            if children.is_empty() {
                out.push_str(&format!("{pad}<{open_tag} />\n"));
            } else {
                out.push_str(&format!("{pad}<{open_tag}>\n"));
                write_jsx_children(
                    out,
                    children,
                    indent_lvl + 1,
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                out.push_str(&format!("{pad}</{}>\n", mc.react_component));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn write_jsx_children(
    out: &mut String,
    children: &[HtmlNode],
    indent_lvl: usize,
    meta: &ComponentReactMeta,
    required_props: &BTreeSet<String>,
    comp_name: &str,
    opts: &ReactCodegenOptions,
    ext_imports: &ExternalImportTable,
) {
    let pad = "  ".repeat(indent_lvl);
    let mut i = 0;
    while i < children.len() {
        match &children[i] {
            HtmlNode::SlotStart { name, .. } => {
                let mut depth = 1usize;
                let mut j = i + 1;
                while j < children.len() && depth > 0 {
                    match &children[j] {
                        HtmlNode::SlotStart { .. } => depth += 1,
                        HtmlNode::SlotEnd { .. } => depth -= 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                let inner = &children[i + 1..j.min(children.len())];
                if !opts.slot_fallbacks_at_runtime || inner.is_empty() {
                    out.push_str(&format!("{pad}{{props.{name}}}\n"));
                } else {
                    out.push_str(&format!("{pad}{{props.{name} ?? (\n"));
                    out.push_str(&format!("{pad}  <>\n"));
                    write_jsx_children(
                        out,
                        inner,
                        indent_lvl + 2,
                        meta,
                        required_props,
                        comp_name,
                        opts,
                        ext_imports,
                    );
                    out.push_str(&format!("{pad}  </>\n"));
                    out.push_str(&format!("{pad})}}\n"));
                }
                i = if j < children.len() { j + 1 } else { children.len() };
            }
            HtmlNode::SlotEnd { .. } => {
                i += 1;
            }
            other => {
                write_jsx_node(
                    out,
                    other,
                    indent_lvl,
                    false,
                    false,
                    &[],
                    meta,
                    required_props,
                    comp_name,
                    opts,
                    ext_imports,
                );
                i += 1;
            }
        }
    }
}


//! Compiled Paperclip Direct-DOM target (`pc-dom` / Paperclip Metal Layer 1).
//!
//! Compiles [`HtmlCssOutput`] directly into standalone zero-React ES modules:
//! - Shared SVG-namespace-safe `<template>` (`tpl(html, isSvg)`)
//! - DOM Comment anchors (`<!--s:name-->` / `<!--/s:name-->`) for slots (zero wrapper `<span>`)
//! - Compile-time `.firstChild` / `.nextSibling` child-pointer walks (ZERO `querySelector` / `querySelectorAll`)
//! - Monomorphic ES6 `class` handles (1 V8 object per row, zero per-row closures) + direct prototype setters
//! - Compiled `className` fast path (no `DOMTokenList` allocation on <=3-variant non-SVG components)
//! - Optional SSR hydration via `createComp(initial, existingRoot)`
//! - Full Paperclip v2 IR parity: dynamic text, dynamic attrs with `safeUrl()`, boolean/exclusive/derived
//!   variants, `dynamic_css_vars` (`len`/`angle`/`insets`/`raw`) + 120fps `blend` CSS vars,
//!   slot fallback restoration (`hasFallback` / `soleChild`), nested `.pc` component composition, and `MountedTarget` hooks.
//!
//! Pure `paperclip-html` module: ZERO `dotwork-*` and ZERO `airail` dependencies.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::ast::{Expr, TriggerAtom, VariantKind};
use paperclip::engine::BindingSource;

use crate::css::{HtmlCssOutput, HtmlNode, LoweredComponent, ReactComponentCall};
use paperclip::SlotState;

/// Options controlling compiled `pc-dom` ES module emission.
#[derive(Debug, Clone)]
pub struct DomCodegenOptions {
    /// Optional CSS import specifier (e.g. `"./ReceiptApp.pc.css"`). Omit when CSS is injected externally.
    pub css_import_path: Option<String>,
    /// Runtime module specifier (default: `"@dotwork/pc-dom"`).
    pub runtime_import: String,
    /// When `true`, emit TypeScript types (`.pc.dom.ts`); when `false`, emit plain ES module (`.pc.dom.mjs`).
    pub emit_types: bool,
    /// File extension used for imported `.pc` sibling modules (e.g. `".pc.dom.ts"` or `".pc.dom.mjs"`).
    pub import_ext: String,
}

impl Default for DomCodegenOptions {
    fn default() -> Self {
        Self {
            css_import_path: None,
            runtime_import: "@dotwork/pc-dom".to_string(),
            emit_types: true,
            import_ext: ".pc.dom.ts".to_string(),
        }
    }
}

/// Emit a typed TypeScript Direct-DOM module (`.pc.dom.ts`).
pub fn emit_dom_ts(output: &HtmlCssOutput, opts: &DomCodegenOptions) -> String {
    let mut o = opts.clone();
    o.emit_types = true;
    emit_dom_module(output, &o)
}

/// Emit a zero-build plain ES module (`.pc.dom.mjs`).
pub fn emit_dom_js(output: &HtmlCssOutput, opts: &DomCodegenOptions) -> String {
    let mut o = opts.clone();
    o.emit_types = false;
    emit_dom_module(output, &o)
}

/// Return the map of Paperclip port name -> compiled zero-alloc prototype setter method name
/// (e.g. `"title"` -> `"set_title"`) emitted on `class <Comp>Handle` for `comp`.
///
/// Uses the exact same `local_components` / `imported_namespaces` context as `emit_dom_module`
/// so external fused binders can NEVER emit a setter call missing from the compiled module!
pub fn dom_direct_setters(
    output: &HtmlCssOutput,
    comp: &LoweredComponent,
) -> BTreeMap<String, String> {
    let local_components: BTreeSet<String> =
        output.components.iter().map(|c| c.name.clone()).collect();
    let mut imported_namespaces: BTreeSet<String> = BTreeSet::new();
    for imp in &output.imports {
        if imp.has_html_components {
            imported_namespaces.insert(imp.namespace.clone());
        }
    }
    let mut ctx = CompileCtx {
        local_components: &local_components,
        imported_namespaces: &imported_namespaces,
        signal_forwards: &comp.signal_forwards,
        tpl: CompiledTemplate::default(),
    };
    ctx.compile_root(comp);
    collect_direct_setters(comp, &ctx.tpl)
}

fn is_valid_js_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn js_prop_access(obj: &str, prop: &str) -> String {
    if is_valid_js_ident(prop) {
        format!("{obj}.{prop}")
    } else {
        format!("{obj}[{}]", js_str(prop))
    }
}

fn collect_direct_setters(comp: &LoweredComponent, tpl: &CompiledTemplate) -> BTreeMap<String, String> {
    // Exclude props that participate in cross-prop derived variants, member-path CSS vars,
    // dynamic var guards, child component forwarding, or mounted target host_prop forwarding
    // (those stay cleanly coordinated through `update(next)`).
    let mut excluded: BTreeSet<String> = BTreeSet::new();
    for triggers in comp.derived_variants.values() {
        collect_trigger_props(triggers, &mut excluded);
    }
    for triggers in comp.dynamic_var_guards.values() {
        collect_trigger_props(triggers, &mut excluded);
    }
    for (prop_path, _) in &comp.dynamic_css_vars {
        if let Some((head, _)) = prop_path.split_once('.') {
            excluded.insert(head.to_string());
        } else if comp.dynamic_var_guards.contains_key(prop_path) {
            excluded.insert(prop_path.clone());
        }
    }
    for cc in &tpl.child_comps {
        for host_prop in cc.prop_args.values() {
            excluded.insert(host_prop.clone());
        }
    }
    for mt in &tpl.mounted_targets {
        for (_, host_prop) in &mt.host_prop_bindings {
            excluded.insert(host_prop.clone());
        }
    }

    let mut candidate_ports: BTreeSet<String> = BTreeSet::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if !comp.blend_driven_variants.contains(name)
                    && !comp.derived_variants.contains_key(name)
                {
                    candidate_ports.insert(name.clone());
                }
            }
            VariantKind::Exclusive { group, .. } => {
                candidate_ports.insert(group.clone());
            }
        }
    }
    for (prop_path, _) in &comp.dynamic_css_vars {
        if !prop_path.contains('.') {
            candidate_ports.insert(prop_path.clone());
        }
    }
    for dt in &tpl.dyn_texts {
        candidate_ports.insert(dt.prop_name.clone());
    }
    for da in &tpl.dyn_attrs {
        candidate_ports.insert(da.prop_name.clone());
    }
    for s in &tpl.slots {
        candidate_ports.insert(s.name.clone());
    }

    // Map each eligible port to `set_<sanitized>`, dropping any sanitized-name collision.
    let mut by_method: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for port in candidate_ports {
        if excluded.contains(&port) {
            continue;
        }
        let method = format!("set_{}", sanitize_ident(&port));
        by_method.entry(method).or_default().push(port);
    }
    let mut out = BTreeMap::new();
    for (method, ports) in by_method {
        if ports.len() == 1 {
            out.insert(ports.into_iter().next().unwrap(), method);
        }
    }
    out
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_svg_tag(tag: &str) -> bool {
    matches!(
        tag,
        "svg"
            | "g"
            | "path"
            | "circle"
            | "rect"
            | "line"
            | "polyline"
            | "polygon"
            | "ellipse"
            | "text"
            | "tspan"
            | "defs"
            | "use"
            | "clipPath"
            | "mask"
            | "linearGradient"
            | "radialGradient"
            | "stop"
            | "pattern"
            | "filter"
            | "foreignObject"
            | "symbol"
            | "marker"
    )
}

fn is_url_attr(attr: &str) -> bool {
    matches!(
        attr.to_ascii_lowercase().as_str(),
        "href" | "src" | "action" | "formaction" | "xlink:href" | "poster" | "data"
    )
}

fn url_destination_for_attr(attr: &str) -> &'static str {
    match attr.to_ascii_lowercase().as_str() {
        "href" | "action" | "formaction" => "navigation",
        "src" | "poster" | "xlink:href" => "image",
        _ => "any",
    }
}

fn is_bool_attr(attr: &str) -> bool {
    matches!(
        attr.to_ascii_lowercase().as_str(),
        "disabled"
            | "checked"
            | "selected"
            | "readonly"
            | "required"
            | "hidden"
            | "open"
            | "multiple"
            | "autofocus"
            | "novalidate"
    )
}

fn is_interactive_tag(tag: &str) -> bool {
    matches!(tag, "button" | "input" | "textarea" | "select" | "a" | "summary")
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, ch) in raw.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "_".to_string()
    } else {
        out
    }
}

fn escape_html_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_html_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

#[derive(Debug, Clone)]
struct DynTextBinding {
    path: Vec<usize>,
    prop_name: String,
    default_value: String,
}

#[derive(Debug, Clone)]
struct DynAttrBinding {
    path: Vec<usize>,
    attr: String,
    prop_name: String,
    default_value: Option<String>,
}

#[derive(Debug, Clone)]
struct SlotAnchorBinding {
    name: String,
    start_path: Vec<usize>,
    end_path: Vec<usize>,
    has_fallback: bool,
    sole_child: bool,
}

#[derive(Debug, Clone)]
struct NamedNodeBinding {
    name: String,
    path: Vec<usize>,
}

#[derive(Debug, Clone)]
struct ChildCompBinding {
    anchor_path: Vec<usize>,
    callee: String,
    scope_class: String,
    instance_name: Option<String>,
    static_args: BTreeMap<String, String>,
    prop_args: BTreeMap<String, String>,
    bool_variants: BTreeMap<String, bool>,
}

#[derive(Debug, Clone)]
struct MountedSlotTemplate {
    name: String,
    tpl: CompiledTemplate,
}

#[derive(Debug, Clone)]
struct MountedTargetBinding {
    path: Vec<usize>,
    target: String,
    component_name: String,
    source_file: String,
    params_json: String,
    host_prop_bindings: Vec<(String, String)>,
    /// Canonical `.pc` token bindings preserved across the mount boundary: `(param, tokenId, fallbackJson)`.
    token_bindings: Vec<(String, String, String)>,
    /// `(emitted_signal, outer_component_signal)` mappings for black-box host widgets.
    signal_map: Vec<(String, String)>,
    /// Named slot templates authored via `insert <slot> { ... }` inside this widget (live or static).
    slots: Vec<MountedSlotTemplate>,
}

#[derive(Debug, Clone)]
struct SignalTargetBinding {
    signal_name: String,
    event: String,
    path: Vec<usize>,
    child_idx: Option<usize>,
}

#[derive(Debug, Default, Clone)]
struct CompiledTemplate {
    html: String,
    is_svg: bool,
    root_base_class: String,
    dyn_texts: Vec<DynTextBinding>,
    dyn_attrs: Vec<DynAttrBinding>,
    slots: Vec<SlotAnchorBinding>,
    named_nodes: Vec<NamedNodeBinding>,
    signal_targets: Vec<SignalTargetBinding>,
    child_comps: Vec<ChildCompBinding>,
    mounted_targets: Vec<MountedTargetBinding>,
    controls: Vec<Vec<usize>>,
}

struct CompileCtx<'a> {
    local_components: &'a BTreeSet<String>,
    imported_namespaces: &'a BTreeSet<String>,
    signal_forwards: &'a BTreeMap<String, Vec<paperclip::SignalForward>>,
    tpl: CompiledTemplate,
}

impl<'a> CompileCtx<'a> {
    fn compile_root(&mut self, comp: &LoweredComponent) {
        match &comp.root {
            HtmlNode::Element { tag, class_name, .. } => {
                self.tpl.is_svg = is_svg_tag(tag);
                self.tpl.root_base_class = class_name.clone();
            }
            HtmlNode::MountedTarget { class_name, .. } => {
                self.tpl.root_base_class = class_name.clone();
            }
            _ => {}
        }
        let initial_exclusive: Vec<String> = comp
            .variants
            .iter()
            .filter_map(|v| match &v.kind {
                VariantKind::Exclusive { initial, .. } => {
                    Some(format!("v-{}", sanitize_ident(initial)))
                }
                _ => None,
            })
            .collect();
        self.emit_node(&comp.root, &[], true, &initial_exclusive);
        // For bodyless host widgets whose root is a `MountedTarget`, forward all declared signals directly.
        if !comp.signals.is_empty() {
            if let Some(root_mt) = self.tpl.mounted_targets.iter_mut().find(|m| m.path.is_empty()) {
                for sig in &comp.signals {
                    if !root_mt.signal_map.iter().any(|(k, _)| k == &sig.name) {
                        root_mt.signal_map.push((sig.name.clone(), sig.name.clone()));
                    }
                }
            }
        }
    }

    fn can_compose_child(&self, call: &ReactComponentCall, source_id: &str) -> bool {
        if call.external_script.is_some() || !call.part_overrides.is_empty() || !call.slots.is_empty() {
            return false;
        }
        if call.prop_args.is_empty() && !self.signal_forwards.contains_key(source_id) {
            return false;
        }
        match &call.import_namespace {
            None => self.local_components.contains(&call.component_name),
            Some(ns) => self.imported_namespaces.contains(ns),
        }
    }

    fn emit_node(
        &mut self,
        node: &HtmlNode,
        path: &[usize],
        is_root: bool,
        initial_root_classes: &[String],
    ) {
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
                // Dynamic nested .pc component composition at a comment anchor
                if !is_root {
                    if let Some(call) = react_instance {
                        if self.can_compose_child(call, source_id) {
                            let idx = self.tpl.child_comps.len();
                            self.tpl.html.push_str(&format!("<!--c:{idx}-->"));
                            let callee = match &call.import_namespace {
                                Some(ns) => format!("_pc_{ns}.create{}", call.component_name),
                                None => format!("create{}", call.component_name),
                            };
                            if let Some(fwds) = self.signal_forwards.get(source_id) {
                                for fwd in fwds {
                                    self.tpl.signal_targets.push(SignalTargetBinding {
                                        signal_name: fwd.target.clone(),
                                        event: fwd.event.clone(),
                                        path: path.to_vec(),
                                        child_idx: Some(idx),
                                    });
                                }
                            }
                            self.tpl.child_comps.push(ChildCompBinding {
                                anchor_path: path.to_vec(),
                                callee,
                                scope_class: call.scope_class.clone(),
                                instance_name: call.instance_name.clone().or_else(|| name.clone()),
                                static_args: call.static_args.clone(),
                                prop_args: call.prop_args.clone(),
                                bool_variants: call.bool_variants.clone(),
                            });
                            return;
                        }
                    }
                }

                let first_signal = self.tpl.signal_targets.len();
                if let Some(fwds) = self.signal_forwards.get(source_id) {
                    for fwd in fwds {
                        self.tpl.signal_targets.push(SignalTargetBinding {
                            signal_name: fwd.target.clone(),
                            event: fwd.event.clone(),
                            path: path.to_vec(),
                            child_idx: None,
                        });
                    }
                }
                let end_signal = self.tpl.signal_targets.len();

                if is_interactive_tag(tag) {
                    self.tpl.controls.push(path.to_vec());
                }
                let node_index = self.tpl.named_nodes.len();
                if let Some(n) = name {
                    self.tpl.named_nodes.push(NamedNodeBinding {
                        name: n.clone(),
                        path: path.to_vec(),
                    });
                }

                for (attr, prop) in attr_props {
                    let default_value = attrs.get(attr).map(|v| {
                        if is_url_attr(attr) {
                            sanitize_static_url(v, url_destination_for_attr(attr))
                        } else {
                            v.clone()
                        }
                    });
                    self.tpl.dyn_attrs.push(DynAttrBinding {
                        path: path.to_vec(),
                        attr: attr.clone(),
                        prop_name: prop.clone(),
                        default_value,
                    });
                }

                self.tpl.html.push('<');
                self.tpl.html.push_str(tag);
                let mut full_class = class_name.clone();
                if is_root {
                    for extra in initial_root_classes {
                        if !full_class.is_empty() {
                            full_class.push(' ');
                        }
                        full_class.push_str(extra);
                    }
                }
                if !full_class.is_empty() {
                    self.tpl.html.push_str(" class=\"");
                    self.tpl.html.push_str(&escape_html_attr(&full_class));
                    self.tpl.html.push('"');
                }
                for (k, v) in attrs {
                    if k == "class" {
                        continue;
                    }
                    if is_bool_attr(k) {
                        if v == "true" || v.is_empty() || v == k {
                            self.tpl.html.push(' ');
                            self.tpl.html.push_str(k);
                        }
                        continue;
                    }
                    let safe_v = if is_url_attr(k) {
                        sanitize_static_url(v, url_destination_for_attr(k))
                    } else {
                        v.clone()
                    };
                    self.tpl.html.push(' ');
                    self.tpl.html.push_str(k);
                    self.tpl.html.push_str("=\"");
                    self.tpl.html.push_str(&escape_html_attr(&safe_v));
                    self.tpl.html.push('"');
                }
                self.tpl.html.push('>');

                if is_void_html_tag(tag) {
                    return;
                }

                let first_control = self.tpl.controls.len();
                self.emit_children(children, path);

                // Forward a wrapper's own name and events to its only control.
                // Use the emitted path: filled slots have no DOM anchor nodes.
                if react_instance.is_some() && !is_interactive_tag(tag) {
                    if let [target] = &self.tpl.controls[first_control..] {
                        if name.is_some() {
                            self.tpl.named_nodes[node_index].path.clone_from(target);
                        }
                        for signal in &mut self.tpl.signal_targets[first_signal..end_signal] {
                            signal.path.clone_from(target);
                        }
                    }
                }

                self.tpl.html.push_str("</");
                self.tpl.html.push_str(tag);
                self.tpl.html.push('>');
            }
            HtmlNode::Text { value, prop_name, .. } => {
                if let Some(p) = prop_name {
                    // Emit non-empty placeholder so HTML parser never drops an empty Text node!
                    let emitted = if value.is_empty() { " " } else { value.as_str() };
                    self.tpl.html.push_str(&escape_html_text(emitted));
                    self.tpl.dyn_texts.push(DynTextBinding {
                        path: path.to_vec(),
                        prop_name: p.clone(),
                        default_value: value.clone(),
                    });
                } else {
                    self.tpl.html.push_str(&escape_html_text(value));
                }
            }
            HtmlNode::SlotStart { name, .. } => {
                self.tpl.html.push_str(&format!("<!--s:{name}-->"));
            }
            HtmlNode::SlotEnd { name, .. } => {
                self.tpl.html.push_str(&format!("<!--/s:{name}-->"));
            }
            HtmlNode::MountedTarget {
                source_id,
                target,
                component_name,
                source_file,
                class_name,
                params,
                bindings,
                children,
                ..
            } => {
                self.tpl.html.push_str("<div");
                if !class_name.is_empty() {
                    self.tpl.html.push_str(" class=\"");
                    self.tpl.html.push_str(&escape_html_attr(class_name));
                    self.tpl.html.push('"');
                }
                self.tpl.html.push_str(" data-pc-target=\"");
                self.tpl.html.push_str(&escape_html_attr(target));
                self.tpl.html.push_str("\" data-pc-component=\"");
                self.tpl.html.push_str(&escape_html_attr(component_name));
                self.tpl.html.push_str("\"></div>");

                let mut host_prop_bindings = Vec::new();
                let mut token_bindings = Vec::new();
                for (param_name, src) in bindings {
                    match src {
                        BindingSource::HostProp { prop, .. } => {
                            host_prop_bindings.push((param_name.clone(), prop.clone()));
                        }
                        BindingSource::Token { id, fallback } => {
                            let fb_json = serde_json::to_string(fallback)
                                .unwrap_or_else(|_| "null".to_string());
                            token_bindings.push((param_name.clone(), id.clone(), fb_json));
                        }
                        BindingSource::Literal { .. } => {}
                    }
                }
                let mut signal_map = Vec::new();
                if let Some(fwds) = self.signal_forwards.get(source_id) {
                    for fwd in fwds {
                        signal_map.push((fwd.event.clone(), fwd.target.clone()));
                    }
                }
                let slots = compile_mounted_slots(
                    children,
                    self.local_components,
                    self.imported_namespaces,
                    self.signal_forwards,
                );
                let params_json =
                    serde_json::to_string(params).unwrap_or_else(|_| "{}".to_string());
                self.tpl.mounted_targets.push(MountedTargetBinding {
                    path: path.to_vec(),
                    target: target.clone(),
                    component_name: component_name.clone(),
                    source_file: source_file.clone(),
                    params_json,
                    host_prop_bindings,
                    token_bindings,
                    signal_map,
                    slots,
                });
            }
        }
    }

    fn emit_children(&mut self, children: &[HtmlNode], parent_path: &[usize]) {
        let mut child_idx = 0usize;
        let mut prev_was_text = false;
        let mut open_slots: Vec<(String, Option<Vec<usize>>)> = Vec::new();
        let mut outside_slot_nodes = 0usize;
        let mut completed_slots_in_parent: Vec<usize> = Vec::new();

        for child in children {
            match child {
                HtmlNode::Text { value, prop_name, .. } => {
                    // Static empty text nodes are skipped (HTML parser creates no node for "")
                    if prop_name.is_none() && value.is_empty() {
                        continue;
                    }
                    // Prevent adjacent DOM Text nodes from merging inside `<template>`
                    if prev_was_text {
                        self.tpl.html.push_str("<!---->");
                        child_idx += 1;
                    }
                    let mut p = parent_path.to_vec();
                    p.push(child_idx);
                    self.emit_node(child, &p, false, &[]);
                    if open_slots.iter().all(|(_, sp)| sp.is_none()) {
                        outside_slot_nodes += 1;
                    }
                    child_idx += 1;
                    prev_was_text = true;
                }
                HtmlNode::SlotStart { name, owner_virt_id, state, .. } => {
                    let is_public_slot = owner_virt_id.is_none()
                        && !matches!(state, SlotState::Filled)
                        && !self.tpl.slots.iter().any(|s| s.name == *name)
                        && !open_slots.iter().any(|(n, sp)| sp.is_some() && n == name);
                    if is_public_slot {
                        let mut p = parent_path.to_vec();
                        p.push(child_idx);
                        self.emit_node(child, &p, false, &[]);
                        open_slots.push((name.clone(), Some(p)));
                        child_idx += 1;
                        prev_was_text = false;
                    } else {
                        open_slots.push((name.clone(), None));
                    }
                }
                HtmlNode::SlotEnd { name, .. } => {
                    if let Some((open_name, Some(start_path))) = open_slots.pop() {
                        let mut p = parent_path.to_vec();
                        p.push(child_idx);
                        self.emit_node(child, &p, false, &[]);
                        let slot_name = if open_name.is_empty() {
                            name.clone()
                        } else {
                            open_name
                        };
                        let start_idx = start_path.last().copied().unwrap_or(0);
                        let end_idx = p.last().copied().unwrap_or(0);
                        let has_fallback = end_idx > start_idx + 1;
                        let slot_vec_idx = self.tpl.slots.len();
                        self.tpl.slots.push(SlotAnchorBinding {
                            name: slot_name,
                            start_path,
                            end_path: p,
                            has_fallback,
                            sole_child: false,
                        });
                        if open_slots.iter().all(|(_, sp)| sp.is_none()) {
                            completed_slots_in_parent.push(slot_vec_idx);
                        }
                        child_idx += 1;
                        prev_was_text = false;
                    }
                }
                other => {
                    let mut p = parent_path.to_vec();
                    p.push(child_idx);
                    self.emit_node(other, &p, false, &[]);
                    if open_slots.iter().all(|(_, sp)| sp.is_none()) {
                        outside_slot_nodes += 1;
                    }
                    child_idx += 1;
                    prev_was_text = false;
                }
            }
        }
        if outside_slot_nodes == 0 && completed_slots_in_parent.len() == 1 {
            self.tpl.slots[completed_slots_in_parent[0]].sole_child = true;
        }
    }
}

/// Mirror `safeUrl(raw, destination)` allowlist policy in `@dotwork/pc-dom` for static template URLs.
fn sanitize_static_url(raw: &str, destination: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_ascii_control())
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty()
        || cleaned.starts_with("//")
        || cleaned.starts_with("/\\")
        || cleaned.starts_with('\\')
    {
        return "about:blank".to_string();
    }
    let lower = cleaned.to_ascii_lowercase();
    let is_http = lower.starts_with("https:") || lower.starts_with("http:");
    let is_rel_path = (cleaned.starts_with('/') && !cleaned.starts_with("//") && !cleaned.starts_with("/\\"))
        || cleaned.starts_with("./")
        || cleaned.starts_with("../");
    let is_nav_scheme = is_http
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || is_rel_path
        || cleaned.starts_with('#');
    let safe_data_img = (lower.starts_with("data:image/png;base64,")
        || lower.starts_with("data:image/jpeg;base64,")
        || lower.starts_with("data:image/jpg;base64,")
        || lower.starts_with("data:image/webp;base64,")
        || lower.starts_with("data:image/gif;base64,")
        || lower.starts_with("data:image/avif;base64,"))
        && cleaned
            .split_once(',')
            .map(|(_, b64)| {
                b64.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | ' ' | '\t'))
            })
            .unwrap_or(false);
    let colon = cleaned.find(':');
    let slash = cleaned.find('/');
    let is_plain_rel = colon.is_none() || slash.is_some_and(|s| s < colon.unwrap());

    match destination {
        "navigation" => {
            if is_nav_scheme || is_plain_rel {
                return cleaned;
            }
        }
        "image" => {
            if is_http || safe_data_img || is_rel_path || is_plain_rel {
                return cleaned;
            }
        }
        "bundledAsset" => {
            if safe_data_img || is_rel_path || is_plain_rel {
                return cleaned;
            }
        }
        _ => {
            if is_nav_scheme || safe_data_img || is_plain_rel {
                return cleaned;
            }
        }
    }
    "about:blank".to_string()
}

/// Trie of DOM child-index paths so we emit minimal O(1) `first()` / `next()` walks with zero `querySelector`.
#[derive(Default)]
struct WalkTrie {
    children: BTreeMap<usize, WalkTrie>,
    needed: bool,
}

impl WalkTrie {
    fn insert(&mut self, path: &[usize]) {
        if path.is_empty() {
            self.needed = true;
            return;
        }
        self.children.entry(path[0]).or_default().insert(&path[1..]);
    }
}

struct WalkEmitCtx<'a> {
    cur_path: Vec<usize>,
    var_map: BTreeMap<Vec<usize>, String>,
    counter: usize,
    indent: &'a str,
    emit_types: bool,
    used_next: &'a mut bool,
    out: &'a mut String,
}

fn emit_walk_trie(trie: &WalkTrie, parent_var: &str, ctx: &mut WalkEmitCtx<'_>) {
    let mut prev_idx: Option<usize> = None;
    let mut prev_var: Option<String> = None;
    let ty = if ctx.emit_types { ": any" } else { "" };

    for (&idx, child_trie) in &trie.children {
        ctx.cur_path.push(idx);
        let var = format!("_n{}", ctx.counter);
        ctx.counter += 1;

        match (prev_idx, &prev_var) {
            (None, _) => match idx {
                0 => ctx.out.push_str(&format!(
                    "{}const {var}{ty} = {parent_var}.firstChild;\n",
                    ctx.indent
                )),
                1 => ctx.out.push_str(&format!(
                    "{}const {var}{ty} = {parent_var}.firstChild.nextSibling;\n",
                    ctx.indent
                )),
                2 => ctx.out.push_str(&format!(
                    "{}const {var}{ty} = {parent_var}.firstChild.nextSibling.nextSibling;\n",
                    ctx.indent
                )),
                n => {
                    *ctx.used_next = true;
                    ctx.out.push_str(&format!(
                        "{}const {var}{ty} = next({parent_var}.firstChild, {n});\n",
                        ctx.indent
                    ));
                }
            },
            (Some(p_idx), Some(p_var)) => {
                let delta = idx - p_idx;
                match delta {
                    1 => ctx.out.push_str(&format!(
                        "{}const {var}{ty} = {p_var}.nextSibling;\n",
                        ctx.indent
                    )),
                    2 => ctx.out.push_str(&format!(
                        "{}const {var}{ty} = {p_var}.nextSibling.nextSibling;\n",
                        ctx.indent
                    )),
                    n => {
                        *ctx.used_next = true;
                        ctx.out.push_str(&format!(
                            "{}const {var}{ty} = next({p_var}, {n});\n",
                            ctx.indent
                        ));
                    }
                }
            }
            _ => unreachable!(),
        }

        if child_trie.needed {
            ctx.var_map.insert(ctx.cur_path.clone(), var.clone());
        }
        if !child_trie.children.is_empty() {
            emit_walk_trie(child_trie, &var, ctx);
        }

        prev_idx = Some(idx);
        prev_var = Some(var);
        ctx.cur_path.pop();
    }
}

fn emit_dom_module(output: &HtmlCssOutput, opts: &DomCodegenOptions) -> String {
    let mut header = String::with_capacity(1024);
    header.push_str("// Auto-generated by Paperclip Metal (`paperclip-html` pc-dom). Do not edit.\n");

    if let Some(css_path) = &opts.css_import_path {
        // Emit transitive CSS imports for imported `.pc` token/component modules BEFORE this
        // module's own CSS so consumer overrides win the cascade (mirrors `emit_react_tsx`).
        // Critical when imported components (e.g. `kit-icons.pc`) are statically inlined into
        // the caller's `<template>` without importing their `.pc.dom.ts` JS module.
        let mut emitted_css: BTreeSet<String> = BTreeSet::new();
        emitted_css.insert(css_path.clone());
        for imp in &output.imports {
            if imp.has_tokens || imp.has_html_components {
                let imp_css = imp
                    .css_import
                    .clone()
                    .or_else(|| imp.path.ends_with(".pc").then(|| format!("{}.css", imp.path)));
                if let Some(spec) = imp_css {
                    if emitted_css.insert(spec.clone()) {
                        header.push_str(&format!("import {};\n", js_str(&spec)));
                    }
                }
            }
        }
        header.push_str(&format!("import {};\n", js_str(css_path)));
    }

    // Import runtime primitives from @dotwork/pc-dom (computed lazily from emitted body!)
    let mut runtime_syms: BTreeSet<&'static str> = BTreeSet::new();
    runtime_syms.insert("tpl");

    let local_components: BTreeSet<String> =
        output.components.iter().map(|c| c.name.clone()).collect();
    let mut imported_namespaces: BTreeSet<String> = BTreeSet::new();
    for imp in &output.imports {
        if imp.has_html_components {
            imported_namespaces.insert(imp.namespace.clone());
        }
    }

    let mut compiled: Vec<(&LoweredComponent, CompiledTemplate)> = Vec::new();
    let mut need_empty_sentinel = false;
    for comp in &output.components {
        let mut ctx = CompileCtx {
            local_components: &local_components,
            imported_namespaces: &imported_namespaces,
            signal_forwards: &comp.signal_forwards,
            tpl: CompiledTemplate::default(),
        };
        ctx.compile_root(comp);
        let t = ctx.tpl;
        if t.dyn_attrs.iter().any(|a| is_url_attr(&a.attr)) {
            runtime_syms.insert("safeUrl");
        }
        if !t.slots.is_empty() {
            runtime_syms.insert("createSlot");
        } else {
            need_empty_sentinel = true;
        }
        let has_named_child = t.child_comps.iter().any(|c| c.instance_name.is_some());
        if t.named_nodes.is_empty() && !has_named_child && t.signal_targets.is_empty() {
            need_empty_sentinel = true;
        }
        if !t.mounted_targets.is_empty() {
            runtime_syms.insert("mountTarget");
        }
        compiled.push((comp, t));
    }

    // Index unconditional base class rules (`.className`) so `.pc`-authored `height`/`min-height`
    // and slot-container `gap`/`row-gap` flow directly onto compiled DOM factories (zero hardcoded px in `.pcm`).
    let mut base_class_rules: BTreeMap<&str, &Vec<(String, String)>> = BTreeMap::new();
    for rule in &output.rules {
        if rule.media.is_some()
            || rule.container.is_some()
            || rule.supports.is_some()
            || rule.starting_style
            || rule.position_try.is_some()
        {
            continue;
        }
        let sel = rule.selector.trim();
        if let Some(cls) = sel.strip_prefix('.') {
            if !cls.is_empty()
                && !cls.contains(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | ',' | '>' | '+' | '~' | '['))
            {
                base_class_rules.insert(cls, &rule.declarations);
            }
        }
    }

    // Emit all component classes first so we know exact runtime symbols actually needed!
    let mut comp_body = String::with_capacity(4096);
    let mut used_next = false;
    for (comp, tpl) in &compiled {
        let has_exit_anim = component_has_exit_animation(comp, output);
        let (intrinsic_height, slot_gaps) = extract_component_layout_meta(comp, &base_class_rules);
        emit_component_class(
            &mut comp_body,
            comp,
            tpl,
            has_exit_anim,
            intrinsic_height,
            &slot_gaps,
            opts.emit_types,
            &mut used_next,
            &mut runtime_syms,
        );
    }
    if used_next {
        runtime_syms.insert("next");
    }

    let syms: Vec<&str> = runtime_syms.into_iter().collect();
    header.push_str(&format!(
        "import {{ {} }} from {};\n",
        syms.join(", "),
        js_str(&opts.runtime_import)
    ));

    // Import sibling .pc modules referenced by dynamic child component composition
    let mut used_namespaces: BTreeSet<String> = BTreeSet::new();
    for (_, t) in &compiled {
        for cc in &t.child_comps {
            if let Some(rest) = cc.callee.strip_prefix("_pc_") {
                if let Some((ns, _)) = rest.split_once('.') {
                    used_namespaces.insert(ns.to_string());
                }
            }
        }
    }
    for imp in &output.imports {
        if used_namespaces.contains(&imp.namespace) {
            let spec = imp
                .path
                .strip_suffix(".pc")
                .map(|stem| format!("{stem}{}", opts.import_ext))
                .unwrap_or_else(|| imp.path.clone());
            header.push_str(&format!(
                "import * as _pc_{} from {};\n",
                imp.namespace,
                js_str(&spec)
            ));
        }
    }
    header.push('\n');

    if need_empty_sentinel {
        if opts.emit_types {
            header.push_str("const _EMPTY: Record<string, any> = Object.freeze({});\n");
        } else {
            header.push_str("const _EMPTY = Object.freeze({});\n");
        }
    }

    // Emit on-demand CSS formatting helpers
    let need_len = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "len" || f == "insets"));
    let need_angle = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "angle"));
    let need_insets = output
        .components
        .iter()
        .any(|c| c.dynamic_var_formats.values().any(|f| f == "insets"));
    if need_len {
        if opts.emit_types {
            header.push_str("const _pcLen = (v: number | string): string => (typeof v === \"number\" ? `${v}px` : String(v));\n");
        } else {
            header.push_str("const _pcLen = (v) => (typeof v === \"number\" ? `${v}px` : String(v));\n");
        }
    }
    if need_angle {
        if opts.emit_types {
            header.push_str("const _pcAngle = (v: number | string): string => (typeof v === \"number\" ? `${v}deg` : String(v));\n");
        } else {
            header.push_str("const _pcAngle = (v) => (typeof v === \"number\" ? `${v}deg` : String(v));\n");
        }
    }
    if need_insets {
        if opts.emit_types {
            header.push_str("const _pcInsets = (v: any): string => (typeof v === \"object\" && v !== null ? `${_pcLen(v.top)} ${_pcLen(v.right)} ${_pcLen(v.bottom)} ${_pcLen(v.left)}` : _pcLen(v));\n");
        } else {
            header.push_str("const _pcInsets = (v) => (typeof v === \"object\" && v !== null ? `${_pcLen(v.top)} ${_pcLen(v.right)} ${_pcLen(v.bottom)} ${_pcLen(v.left)}` : _pcLen(v));\n");
        }
    }
    if need_empty_sentinel || need_len || need_angle || need_insets {
        header.push('\n');
    }

    // Export public design tokens
    for (name, css_var) in &output.public_tokens {
        header.push_str(&format!("export const {name} = \"var({css_var})\";\n"));
    }
    if !output.public_tokens.is_empty() {
        header.push('\n');
    }

    // Emit shared handle TS interface if emit_types
    if opts.emit_types && !compiled.is_empty() {
        header.push_str(
            "export type RenderMode = \"canvas\" | \"preview\" | \"export\";\n\
             export interface PcDomCreateOptions { renderMode?: RenderMode; registry?: any; themeRevision?: number; onTargetDiagnostic?: (diag: any) => void; }\n\
             export interface PcDomHandle<P = Record<string, any>> {\n\
             \x20 readonly root: Element;\n\
             \x20 readonly nodes: Record<string, Element>;\n\
             \x20 readonly slots: Record<string, any>;\n\
             \x20 readonly slotGaps?: Readonly<Record<string, number>>;\n\
             \x20 readonly primaryControl?: Element;\n\
             \x20 onSignal?(signal: string, handler: (payload?: unknown) => void): () => void;\n\
             \x20 setSignalDisabled?(signal: string, disabled: boolean): void;\n\
             \x20 snapshotTargets?(): Record<string, unknown>;\n\
             \x20 restoreTargets?(state: Record<string, unknown>): void;\n\
             \x20 setVar(cssVar: string, value: string | number | undefined): void;\n\
             \x20 update(next: Partial<P>): void;\n\
             \x20 destroy(): void;\n\
             }\n\n",
        );
    }

    header.push_str(&comp_body);
    header
}

fn component_has_exit_animation(comp: &LoweredComponent, output: &HtmlCssOutput) -> bool {
    let rc = comp.root_class.as_str();
    output.rules.iter().any(|rule| {
        if !rule.selector.contains(rc) {
            return false;
        }
        if rule.selector.contains("v-exiting") || rule.selector.contains("data-pc-exiting") {
            return true;
        }
        rule.declarations.iter().any(|(prop, _)| {
            matches!(
                prop.as_str(),
                "transition" | "transition-duration" | "animation" | "animation-duration"
            )
        })
    })
}

fn parse_static_px(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "0" {
        return Some(0.0);
    }
    if let Some(inner) = trimmed.strip_prefix("var(").and_then(|s| s.strip_suffix(')')) {
        // Unwrap compile-time token fallback: `var(--dw-space01, 2px)` -> `2px`.
        if let Some((_, fallback)) = inner.split_once(',') {
            return parse_static_px(fallback);
        }
        return None;
    }
    if let Some(num) = trimmed.strip_suffix("px") {
        let parsed = num.trim().parse::<f64>().ok()?;
        if parsed.is_finite() && parsed >= 0.0 {
            return Some(parsed);
        }
        return None;
    }
    // Shorthand `gap: <row> <col>` -> take the first token (row-gap), respecting parens.
    let mut depth = 0usize;
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                return parse_static_px(&trimmed[..idx]);
            }
            _ => {}
        }
    }
    None
}

fn lookup_px_prop(decls: &[(String, String)], prop: &str) -> Option<f64> {
    decls
        .iter()
        .rev()
        .find(|(k, _)| k == prop)
        .and_then(|(_, v)| parse_static_px(v))
}

fn collect_slot_gaps_from_node(
    node: &HtmlNode,
    base_rules: &BTreeMap<&str, &Vec<(String, String)>>,
    out: &mut BTreeMap<String, f64>,
) {
    if let HtmlNode::Element {
        class_name,
        children,
        ..
    } = node
    {
        let mut gap_opt: Option<f64> = None;
        for cls in class_name.split_whitespace() {
            if let Some(decls) = base_rules.get(cls) {
                if let Some(g) =
                    lookup_px_prop(decls, "row-gap").or_else(|| lookup_px_prop(decls, "gap"))
                {
                    gap_opt = Some(g);
                }
            }
        }
        if let Some(g) = gap_opt {
            for child in children {
                if let HtmlNode::SlotStart { name, .. } = child {
                    out.entry(name.clone()).or_insert(g);
                }
            }
        }
        for child in children {
            collect_slot_gaps_from_node(child, base_rules, out);
        }
    }
}

fn extract_component_layout_meta(
    comp: &LoweredComponent,
    base_rules: &BTreeMap<&str, &Vec<(String, String)>>,
) -> (Option<f64>, BTreeMap<String, f64>) {
    let mut intrinsic_height: Option<f64> = None;
    for cls in comp.root_class.split_whitespace() {
        if let Some(decls) = base_rules.get(cls) {
            if let Some(h) =
                lookup_px_prop(decls, "height").or_else(|| lookup_px_prop(decls, "min-height"))
            {
                if h > 0.0 {
                    intrinsic_height = Some(h);
                }
            }
        }
    }
    let mut slot_gaps = BTreeMap::new();
    collect_slot_gaps_from_node(&comp.root, base_rules, &mut slot_gaps);
    (intrinsic_height, slot_gaps)
}

fn format_js_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_component_class(
    out: &mut String,
    comp: &LoweredComponent,
    tpl: &CompiledTemplate,
    has_exit_anim: bool,
    intrinsic_height: Option<f64>,
    slot_gaps: &BTreeMap<String, f64>,
    emit_types: bool,
    used_next: &mut bool,
    runtime_syms: &mut BTreeSet<&'static str>,
) {
    let cname = &comp.name;
    let export_kw = if comp.is_public { "export " } else { "" };

    let active_variant_count = comp
        .variants
        .iter()
        .filter(|v| match &v.kind {
            VariantKind::Boolean { name, .. } => !comp.blend_driven_variants.contains(name),
            VariantKind::Exclusive { .. } => true,
        })
        .count();
    let use_class_name = !tpl.is_svg && active_variant_count <= 3;
    let direct_setters = collect_direct_setters(comp, tpl);

    // Map signal name -> first declared param name (e.g. `signal changed(value: string)` -> "value")
    let sig_param_names: BTreeMap<&str, &str> = comp
        .signals
        .iter()
        .filter_map(|s| s.params.first().map(|p| (s.name.as_str(), p.name.as_str())))
        .collect();

    // Group element-level input signals (`input`/`change`/`commit`/`cancel`) by DOM path so one
    // lazy `bindInput(el, ...)` owns IME composition, Enter commit, Escape cancel, and `syncValue`!
    struct InputSigGroup<'a> {
        path: &'a [usize],
        entries: Vec<(&'a str, &'a str)>, // (event, signal_name)
    }
    let mut input_groups: Vec<InputSigGroup<'_>> = Vec::new();
    let mut path_to_input_group: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
    let mut control_sig_targets: Vec<&SignalTargetBinding> = Vec::new();
    let mut child_sig_targets: Vec<&SignalTargetBinding> = Vec::new();
    for st in &tpl.signal_targets {
        if st.child_idx.is_some() {
            child_sig_targets.push(st);
        } else if matches!(
            st.event.as_str(),
            "input" | "change" | "commit" | "enter" | "altCommit" | "cancel" | "blur" | "moveNext" | "movePrev" | "tab" | "settings"
        ) {
            let gi = if let Some(&existing) = path_to_input_group.get(&st.path) {
                existing
            } else {
                let idx = input_groups.len();
                path_to_input_group.insert(st.path.clone(), idx);
                input_groups.push(InputSigGroup {
                    path: &st.path,
                    entries: Vec::new(),
                });
                idx
            };
            input_groups[gi].entries.push((st.event.as_str(), st.signal_name.as_str()));
        } else {
            control_sig_targets.push(st);
        }
    }

    let has_target_signals = tpl.mounted_targets.iter().any(|m| !m.signal_map.is_empty());
    let has_any_signals = has_target_signals || !tpl.signal_targets.is_empty();
    let has_mounted = !tpl.mounted_targets.is_empty();

    // Collect props that must persist across partial `update(next)` calls (derived variants / member CSS vars)
    let mut needed_locals: BTreeSet<String> = BTreeSet::new();
    for triggers in comp.derived_variants.values() {
        collect_trigger_props(triggers, &mut needed_locals);
    }
    for triggers in comp.dynamic_var_guards.values() {
        collect_trigger_props(triggers, &mut needed_locals);
    }
    for (prop_path, _) in &comp.dynamic_css_vars {
        if let Some((head, _)) = prop_path.split_once('.') {
            needed_locals.insert(head.to_string());
        }
    }

    // Shared `<template>` singleton (created once per component class, cloned on every mount!)
    out.push_str(&format!(
        "const _t_{cname} = tpl({}, {});\n",
        js_str(&tpl.html),
        if tpl.is_svg { "true" } else { "false" }
    ));
    if !slot_gaps.is_empty() {
        let pairs: Vec<String> = slot_gaps
            .iter()
            .map(|(k, v)| format!("{}: {}", js_str(k), format_js_num(*v)))
            .collect();
        if emit_types {
            out.push_str(&format!(
                "const _sg_{cname}: Readonly<Record<string, number>> = Object.freeze({{ {} }});\n",
                pairs.join(", ")
            ));
        } else {
            out.push_str(&format!(
                "const _sg_{cname} = Object.freeze({{ {} }});\n",
                pairs.join(", ")
            ));
        }
    }

    // Shared `<template>` fragment singletons & live slot factories for named widget slots (`insert pin { ... }`)
    for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
        if !mt.slots.is_empty() {
            runtime_syms.insert("tplFrag");
            runtime_syms.insert("createLiveSlotProjector");
            for (si, ms) in mt.slots.iter().enumerate() {
                out.push_str(&format!(
                    "const _ms_{cname}_{mi}_{si} = tplFrag({});\n",
                    js_str(&ms.tpl.html)
                ));
                if is_live_mounted_slot(&ms.tpl) {
                    if !ms.tpl.mounted_targets.is_empty() {
                        runtime_syms.insert("mountTarget");
                    }
                    if ms.tpl.dyn_attrs.iter().any(|da| is_url_attr(&da.attr)) {
                        runtime_syms.insert("safeUrl");
                    }
                    emit_live_slot_factory(
                        &format!("_msf_{cname}_{mi}_{si}"),
                        &format!("_ms_{cname}_{mi}_{si}"),
                        &ms.tpl,
                        emit_types,
                        used_next,
                        out,
                    );
                }
            }
        }
    }

    // Monomorphic ES6 class handle (1 V8 object per row, prototype methods, zero closures!)
    if emit_types {
        out.push_str(&format!("class _H_{cname} implements PcDomHandle {{\n"));
        out.push_str("  readonly root: any;\n");
        out.push_str("  readonly nodes: Record<string, Element>;\n");
        out.push_str("  readonly slots: Record<string, any>;\n");
        if !slot_gaps.is_empty() {
            out.push_str(&format!(
                "  readonly slotGaps: Readonly<Record<string, number>> = _sg_{cname};\n"
            ));
        }
        out.push_str("  readonly hasExitAnimation: boolean;\n");
        if has_mounted {
            out.push_str("  _inInit: boolean;\n");
            out.push_str("  _rm: RenderMode;\n");
            out.push_str("  _tr: number | undefined;\n");
        }
        if has_any_signals {
            out.push_str("  _sig: Map<string, Set<(payload?: unknown) => void>> | null;\n");
            out.push_str("  _sigWired: Set<string> | null;\n");
            out.push_str("  _sigClean: Array<() => void> | null;\n");
        }
        for gi in 0..input_groups.len() {
            out.push_str(&format!("  _ib{gi}: any;\n"));
            out.push_str(&format!("  _ie{gi}: any;\n"));
        }
        for ci in 0..control_sig_targets.len() {
            out.push_str(&format!("  _se{ci}: any;\n"));
        }
        if tpl.controls.len() == 1 {
            out.push_str("  readonly primaryControl: Element;\n");
        }
        for ti in 0..tpl.dyn_texts.len() {
            out.push_str(&format!("  _t{ti}: any;\n"));
            out.push_str(&format!("  _dt{ti}: string;\n"));
        }
        for ai in 0..tpl.dyn_attrs.len() {
            out.push_str(&format!("  _a{ai}: any;\n"));
            out.push_str(&format!("  _da{ai}: any;\n"));
        }
        for ci in 0..tpl.child_comps.len() {
            out.push_str(&format!("  _c{ci}: any;\n"));
        }
        for mi in 0..tpl.mounted_targets.len() {
            out.push_str(&format!("  _m{mi}: any;\n"));
            if !tpl.mounted_targets[mi].slots.is_empty() {
                out.push_str(&format!("  _msp{mi}: any;\n"));
            }
        }
        for (vi, v) in comp.variants.iter().enumerate() {
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    if !comp.blend_driven_variants.contains(name) {
                        out.push_str(&format!("  _vb{vi}: boolean;\n"));
                    }
                }
                VariantKind::Exclusive { .. } => {
                    out.push_str(&format!("  _ve{vi}: string;\n"));
                }
            }
        }
        for di in 0..comp.dynamic_css_vars.len() {
            out.push_str(&format!("  _cv{di}: any;\n"));
        }
        for si in 0..tpl.slots.len() {
            out.push_str(&format!("  _sl{si}: any;\n"));
        }
        for pname in &needed_locals {
            out.push_str(&format!("  _pv_{}: any;\n", sanitize_ident(pname)));
        }
        out.push_str("  _sc: string;\n");
        out.push_str("  constructor(initial?: Record<string, any>, existingRoot?: Element, opts?: PcDomCreateOptions) {\n");
    } else {
        out.push_str(&format!("class _H_{cname} {{\n"));
        if !slot_gaps.is_empty() {
            out.push_str(&format!("  slotGaps = _sg_{cname};\n"));
        }
        out.push_str("  constructor(initial, existingRoot, opts) {\n");
    }

    if emit_types {
        out.push_str(&format!("    const root: any = existingRoot ?? _t_{cname}();\n"));
    } else {
        out.push_str(&format!("    const root = existingRoot ?? _t_{cname}();\n"));
    }
    out.push_str("    this.root = root;\n");

    // Build minimal walk trie across ALL referenced DOM paths (zero querySelector!)
    let mut trie = WalkTrie::default();
    for dt in &tpl.dyn_texts {
        trie.insert(&dt.path);
    }
    for da in &tpl.dyn_attrs {
        trie.insert(&da.path);
    }
    for s in &tpl.slots {
        trie.insert(&s.start_path);
        trie.insert(&s.end_path);
    }
    for nn in &tpl.named_nodes {
        trie.insert(&nn.path);
    }
    for st in &tpl.signal_targets {
        if st.child_idx.is_none() {
            trie.insert(&st.path);
        }
    }
    for cc in &tpl.child_comps {
        trie.insert(&cc.anchor_path);
    }
    for mt in &tpl.mounted_targets {
        trie.insert(&mt.path);
    }
    if let [pcp] = tpl.controls.as_slice() {
        trie.insert(pcp);
    }

    let mut walk_ctx = WalkEmitCtx {
        cur_path: Vec::new(),
        var_map: BTreeMap::from([(vec![], "root".to_string())]),
        counter: 0,
        indent: "    ",
        emit_types,
        used_next,
        out,
    };
    emit_walk_trie(&trie, "root", &mut walk_ctx);
    let var_map = walk_ctx.var_map;

    // Store referenced dynamic text & attr DOM nodes on `this`
    for (ti, dt) in tpl.dyn_texts.iter().enumerate() {
        let tv = &var_map[&dt.path];
        out.push_str(&format!("    this._t{ti} = {tv};\n"));
        out.push_str(&format!("    this._dt{ti} = {};\n", js_str(&dt.default_value)));
        if dt.default_value.is_empty() {
            out.push_str(&format!("    {tv}.data = \"\";\n"));
        }
    }
    for (ai, da) in tpl.dyn_attrs.iter().enumerate() {
        let av = &var_map[&da.path];
        out.push_str(&format!("    this._a{ai} = {av};\n"));
        let init_da = match &da.default_value {
            Some(v) if is_bool_attr(&da.attr) => {
                if v == "true" || v.is_empty() || v == &da.attr {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Some(v) => js_str(v),
            None => "undefined".to_string(),
        };
        out.push_str(&format!("    this._da{ai} = {init_da};\n"));
    }
    for pname in &needed_locals {
        let def_lit = comp
            .resolved_prop_defaults
            .get(pname)
            .map(expr_to_js_literal)
            .unwrap_or_else(|| "undefined".to_string());
        out.push_str(&format!(
            "    this._pv_{} = {def_lit};\n",
            sanitize_ident(pname)
        ));
    }

    // Initialize slot handles (comment-anchor backed, with static `hasFallback` & `soleChild`!)
    if tpl.slots.is_empty() {
        out.push_str("    this.slots = _EMPTY;\n");
    } else {
        out.push_str("    this.slots = {\n");
        for s in &tpl.slots {
            let sv = &var_map[&s.start_path];
            let ev = &var_map[&s.end_path];
            out.push_str(&format!(
                "      {}: createSlot({sv}, {ev}, {}, {}),\n",
                js_str(&s.name),
                if s.has_fallback { "true" } else { "false" },
                if s.sole_child { "true" } else { "false" }
            ));
        }
        out.push_str("    };\n");
        for si in 0..tpl.slots.len() {
            out.push_str(&format!("    this._sl{si} = undefined;\n"));
        }
    }

    // Mount dynamic nested .pc child components at their comment anchors
    for (ci, cc) in tpl.child_comps.iter().enumerate() {
        let av = &var_map[&cc.anchor_path];
        out.push_str(&format!("    const _c{ci} = {}({{", cc.callee));
        let mut first_arg = true;
        for (k, v) in &cc.static_args {
            if !first_arg {
                out.push_str(", ");
            }
            first_arg = false;
            out.push_str(&format!("{}: {}", js_str(k), js_str(v)));
        }
        for (k, b) in &cc.bool_variants {
            if !first_arg {
                out.push_str(", ");
            }
            first_arg = false;
            out.push_str(&format!("{}: {}", js_str(k), if *b { "true" } else { "false" }));
        }
        if !cc.scope_class.is_empty() {
            if !first_arg {
                out.push_str(", ");
            }
            out.push_str(&format!("$$scopeClassName: {}", js_str(&cc.scope_class)));
        }
        out.push_str("}, undefined, opts);\n");
        out.push_str(&format!(
            "    if ({av}.parentNode) {av}.parentNode.insertBefore(_c{ci}.root, {av});\n"
        ));
        out.push_str(&format!("    this._c{ci} = _c{ci};\n"));
    }

    // Initialize lazy signal registry + store element refs for signal targets (zero listeners until `onSignal` is called!)
    if has_any_signals {
        out.push_str("    this._sig = null;\n");
        out.push_str("    this._sigWired = null;\n");
        out.push_str("    this._sigClean = null;\n");
    }
    for (gi, grp) in input_groups.iter().enumerate() {
        let ev = &var_map[grp.path];
        out.push_str(&format!("    this._ie{gi} = {ev};\n"));
        out.push_str(&format!("    this._ib{gi} = null;\n"));
    }
    for (si, st) in control_sig_targets.iter().enumerate() {
        let sv = &var_map[&st.path];
        out.push_str(&format!("    this._se{si} = {sv};\n"));
    }

    // Mount unified cross-target widgets & engines (`HtmlNode::MountedTarget`) — merge initial HostProp bindings
    // directly into initial `params`, preserve canonical token IDs, and pass host-scoped registry + live `mountSlot`!
    if has_mounted {
        out.push_str("    this._rm = opts?.renderMode ?? \"preview\";\n");
        out.push_str("    this._tr = opts?.themeRevision;\n");
    }
    for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
        let mv = &var_map[&mt.path];
        // Never leak absolute host filesystem paths (`/Users/...`) into compiled browser bundles!
        let safe_source = std::path::Path::new(&mt.source_file)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&mt.source_file);
        let emit_prop = if mt.signal_map.is_empty() {
            String::new()
        } else {
            let direct_identity = mt.signal_map.iter().all(|(k, v)| k == v);
            let p_sig = if emit_types { "sig: string, payload?: unknown" } else { "sig, payload" };
            if direct_identity {
                format!(", emit: ({p_sig}) => this._emitSig(sig, payload)")
            } else {
                let map_entries = mt
                    .signal_map
                    .iter()
                    .map(|(k, v)| format!("{}: {}", js_str(k), js_str(v)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    ", emit: ({p_sig}) => this._emitSig(({{ {map_entries} }} as any)[sig] ?? sig, payload)"
                )
                .replace(if emit_types { "" } else { " as any" }, "")
            }
        };
        let token_prop = if mt.token_bindings.is_empty() {
            String::new()
        } else {
            let items = mt
                .token_bindings
                .iter()
                .map(|(param, tid, fb)| {
                    format!(
                        "{{ param: {}, tokenId: {}, fallback: {fb} }}",
                        js_str(param),
                        js_str(tid)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(", tokenBindings: [{items}]")
        };
        let host_ctx_props = ", themeRevision: this._tr, registry: opts?.registry, onDiagnostic: opts?.onTargetDiagnostic";
        let slot_prop = if mt.slots.is_empty() {
            String::new()
        } else {
            let p_init = if emit_types { "p?: Record<string, unknown>" } else { "p" };
            let entries = mt
                .slots
                .iter()
                .enumerate()
                .map(|(si, ms)| {
                    if is_live_mounted_slot(&ms.tpl) {
                        format!(
                            "{}: ({p_init}) => _msf_{cname}_{mi}_{si}(p, opts)",
                            js_str(&ms.name)
                        )
                    } else {
                        format!("{}: _ms_{cname}_{mi}_{si}", js_str(&ms.name))
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "    this._msp{mi} = createLiveSlotProjector({{ {entries} }}, initial, opts?.onTargetDiagnostic, {{ target: {}, component: {} }});\n",
                js_str(&mt.target),
                js_str(&mt.component_name)
            ));
            format!(", mountSlot: this._msp{mi}.mountSlot")
        };
        if mt.host_prop_bindings.is_empty() {
            out.push_str(&format!(
                "    this._m{mi} = mountTarget({mv}, {{ target: {}, component: {}, sourceFile: {}, params: {}, renderMode: this._rm{token_prop}{host_ctx_props}{emit_prop}{slot_prop} }});\n",
                js_str(&mt.target),
                js_str(&mt.component_name),
                js_str(safe_source),
                mt.params_json
            ));
        } else {
            let ty_ann = if emit_types { ": any" } else { "" };
            out.push_str(&format!(
                "    const _mp{mi}{ty_ann} = Object.assign({{}}, {});\n",
                mt.params_json
            ));
            out.push_str("    if (initial) { ");
            for (param_name, host_prop) in &mt.host_prop_bindings {
                let acc = js_prop_access("initial", host_prop);
                out.push_str(&format!(
                    "if ({acc} !== undefined) _mp{mi}[{}] = {acc}; ",
                    js_str(param_name)
                ));
            }
            out.push_str("}\n");
            out.push_str(&format!(
                "    this._m{mi} = mountTarget({mv}, {{ target: {}, component: {}, sourceFile: {}, params: _mp{mi}, renderMode: this._rm{token_prop}{host_ctx_props}{emit_prop}{slot_prop} }});\n",
                js_str(&mt.target),
                js_str(&mt.component_name),
                js_str(safe_source)
            ));
        }
    }

    // Expose named nodes + public signal target elements (so `.rail` can wire `on <signal>` with ZERO internal node names!)
    let has_named_child = tpl.child_comps.iter().any(|c| c.instance_name.is_some());
    let has_signal_targets = !tpl.signal_targets.is_empty();
    if tpl.named_nodes.is_empty() && !has_named_child && !has_signal_targets {
        out.push_str("    this.nodes = _EMPTY;\n");
    } else {
        out.push_str("    this.nodes = {\n");
        let mut emitted_node_keys = BTreeSet::new();
        for nn in &tpl.named_nodes {
            if emitted_node_keys.insert(nn.name.clone()) {
                let nv = &var_map[&nn.path];
                out.push_str(&format!("      {}: {nv},\n", js_str(&nn.name)));
            }
        }
        for (ci, cc) in tpl.child_comps.iter().enumerate() {
            if let Some(inst) = &cc.instance_name {
                if emitted_node_keys.insert(inst.clone()) {
                    out.push_str(&format!(
                        "      {}: this._c{ci}.primaryControl ?? this._c{ci}.root,\n",
                        js_str(inst)
                    ));
                }
            }
        }
        for st in &tpl.signal_targets {
            if emitted_node_keys.insert(st.signal_name.clone()) {
                if let Some(ci) = st.child_idx {
                    out.push_str(&format!(
                        "      {}: this._c{ci}.nodes?.[{}] ?? this._c{ci}.primaryControl ?? this._c{ci}.root,\n",
                        js_str(&st.signal_name),
                        js_str(&st.event)
                    ));
                } else {
                    let sv = &var_map[&st.path];
                    out.push_str(&format!("      {}: {sv},\n", js_str(&st.signal_name)));
                }
            }
        }
        out.push_str("    };\n");
    }

    if let [pcp] = tpl.controls.as_slice() {
        out.push_str(&format!("    this.primaryControl = {};\n", &var_map[pcp]));
    }

    // Initialize monomorphic dirty-check fields on `this` (initial exclusive `v-*` is baked into `<template>`!)
    for (vi, v) in comp.variants.iter().enumerate() {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if !comp.blend_driven_variants.contains(name) {
                    out.push_str(&format!("    this._vb{vi} = false;\n"));
                }
            }
            VariantKind::Exclusive { initial, .. } => {
                out.push_str(&format!("    this._ve{vi} = {};\n", js_str(initial)));
            }
        }
    }
    for di in 0..comp.dynamic_css_vars.len() {
        out.push_str(&format!("    this._cv{di} = undefined;\n"));
    }
    out.push_str("    this._sc = \"\";\n");
    out.push_str(&format!(
        "    this.hasExitAnimation = {};\n",
        if has_exit_anim { "true" } else { "false" }
    ));
    if !tpl.mounted_targets.is_empty() {
        out.push_str("    this._inInit = true;\n");
        out.push_str("    if (initial) this.update(initial);\n");
        out.push_str("    this._inInit = false;\n");
    } else {
        out.push_str("    if (initial) this.update(initial);\n");
    }
    out.push_str("  }\n");

    // Compiled `className` helper (zero DOMTokenList allocation on <=3-variant non-SVG components!)
    if use_class_name {
        out.push_str("  _cls() {\n");
        let base = &tpl.root_base_class;
        if base.is_empty() {
            out.push_str("    let c = \"\";\n");
        } else {
            out.push_str(&format!("    let c = {};\n", js_str(base)));
        }
        for (vi, v) in comp.variants.iter().enumerate() {
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    if comp.blend_driven_variants.contains(name) {
                        continue;
                    }
                    let cls = format!("v-{}", sanitize_ident(name));
                    if base.is_empty() {
                        out.push_str(&format!(
                            "    if (this._vb{vi}) c = c ? c + {} : {};\n",
                            js_str(&format!(" {cls}")),
                            js_str(&cls)
                        ));
                    } else {
                        out.push_str(&format!(
                            "    if (this._vb{vi}) c += {};\n",
                            js_str(&format!(" {cls}"))
                        ));
                    }
                }
                VariantKind::Exclusive { .. } => {
                    if base.is_empty() {
                        out.push_str(&format!(
                            "    if (this._ve{vi}) c = c ? c + \" v-\" + this._ve{vi} : \"v-\" + this._ve{vi};\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "    if (this._ve{vi}) c += \" v-\" + this._ve{vi};\n"
                        ));
                    }
                }
            }
        }
        if base.is_empty() {
            out.push_str("    if (this._sc) c = c ? c + \" \" + this._sc : this._sc;\n");
        } else {
            out.push_str("    if (this._sc) c += \" \" + this._sc;\n");
        }
        out.push_str("    this.root.className = c;\n");
        out.push_str("  }\n");
    }

    // 120fps direct CSS custom property fast path (for `blend` drivers)
    if emit_types {
        out.push_str("  setVar(cssVar: string, value: string | number | undefined) {\n");
    } else {
        out.push_str("  setVar(cssVar, value) {\n");
    }
    out.push_str("    if (value === undefined) this.root.style.removeProperty(cssVar);\n");
    out.push_str("    else this.root.style.setProperty(cssVar, String(value));\n");
    out.push_str("  }\n");

    // Direct zero-alloc prototype setters `set_<port>(v)`!
    for (port, method) in &direct_setters {
        if emit_types {
            out.push_str(&format!("  {method}(v: any) {{\n"));
        } else {
            out.push_str(&format!("  {method}(v) {{\n"));
        }
        let mut touched_cls = false;
        // Variant target
        for (vi, v) in comp.variants.iter().enumerate() {
            match &v.kind {
                VariantKind::Boolean { name, .. }
                    if name == port
                        && !comp.blend_driven_variants.contains(name)
                        && !comp.derived_variants.contains_key(name) =>
                {
                    let cls = format!("v-{}", sanitize_ident(name));
                    if use_class_name {
                        out.push_str(&format!(
                            "    const _b = Boolean(v); if (_b !== this._vb{vi}) {{ this._vb{vi} = _b; this._cls(); }}\n"
                        ));
                        touched_cls = true;
                    } else {
                        out.push_str(&format!(
                            "    const _b = Boolean(v); if (_b !== this._vb{vi}) {{ this._vb{vi} = _b; this.root.classList.toggle({}, _b); }}\n",
                            js_str(&cls)
                        ));
                    }
                }
                VariantKind::Exclusive { group, initial, .. } if group == port => {
                    if use_class_name {
                        out.push_str(&format!(
                            "    const _e = v ?? {}; if (_e !== this._ve{vi}) {{ this._ve{vi} = _e; this._cls(); }}\n",
                            js_str(initial)
                        ));
                        touched_cls = true;
                    } else {
                        out.push_str(&format!(
                            "    const _e = v ?? {}; if (_e !== this._ve{vi}) {{ this.root.classList.remove(\"v-\" + this._ve{vi}); this._ve{vi} = _e; this.root.classList.add(\"v-\" + _e); }}\n",
                            js_str(initial)
                        ));
                    }
                }
                _ => {}
            }
        }
        let _ = touched_cls;
        // Dynamic CSS var target
        for (di, (prop_path, css_var)) in comp.dynamic_css_vars.iter().enumerate() {
            if prop_path == port {
                let fmt = comp.dynamic_var_formats.get(prop_path).map(String::as_str);
                let formatted = match fmt {
                    Some("len") => "_pcLen(v)",
                    Some("angle") => "_pcAngle(v)",
                    Some("insets") => "_pcInsets(v)",
                    _ => "String(v)",
                };
                out.push_str(&format!(
                    "    const _cv = v === undefined ? undefined : {formatted}; if (_cv !== this._cv{di}) {{ this._cv{di} = _cv; if (_cv === undefined) this.root.style.removeProperty({}); else this.root.style.setProperty({}, _cv); }}\n",
                    js_str(css_var),
                    js_str(css_var)
                ));
            }
        }
        // Dynamic text targets
        for (ti, dt) in tpl.dyn_texts.iter().enumerate() {
            if &dt.prop_name == port {
                out.push_str(&format!(
                    "    const _s{ti} = v == null ? {} : String(v); if (_s{ti} !== this._dt{ti}) {{ this._dt{ti} = _s{ti}; this._t{ti}.data = _s{ti}; }}\n",
                    js_str(&dt.default_value)
                ));
            }
        }
        // Dynamic attribute targets
        for (ai, da) in tpl.dyn_attrs.iter().enumerate() {
            if &da.prop_name == port {
                let a = js_str(&da.attr);
                if is_url_attr(&da.attr) {
                    let dest = js_str(url_destination_for_attr(&da.attr));
                    out.push_str(&format!(
                        "    const _u{ai} = safeUrl(v, {dest}); if (_u{ai} !== this._da{ai}) {{ this._da{ai} = _u{ai}; this._a{ai}.setAttribute({a}, _u{ai}); }}\n"
                    ));
                } else if is_bool_attr(&da.attr) {
                    out.push_str(&format!(
                        "    const _ba{ai} = Boolean(v); if (_ba{ai} !== this._da{ai}) {{ this._da{ai} = _ba{ai}; this._a{ai}[{a}] = _ba{ai}; if (_ba{ai}) this._a{ai}.setAttribute({a}, \"\"); else this._a{ai}.removeAttribute({a}); }}\n"
                    ));
                } else if da.attr == "value" {
                    if let Some(&gi) = path_to_input_group.get(&da.path) {
                        out.push_str(&format!(
                            "    const _va{ai} = v == null ? \"\" : String(v); if (_va{ai} !== this._da{ai}) {{ this._da{ai} = _va{ai}; if (this._ib{gi}) this._ib{gi}.syncValue(_va{ai}); else if (this._a{ai}.value !== _va{ai}) this._a{ai}.value = _va{ai}; }}\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "    const _va{ai} = v == null ? \"\" : String(v); if (_va{ai} !== this._da{ai}) {{ this._da{ai} = _va{ai}; if (this._a{ai}.value !== _va{ai}) this._a{ai}.value = _va{ai}; }}\n"
                        ));
                    }
                } else if da.attr == "data-focus-seq" {
                    out.push_str(&format!(
                        "    const _fs{ai} = v == null ? null : String(v); if (_fs{ai} !== this._da{ai}) {{ this._da{ai} = _fs{ai}; if (_fs{ai} === null) this._a{ai}.removeAttribute({a}); else {{ this._a{ai}.setAttribute({a}, _fs{ai}); if (Number(_fs{ai}) > 0) this._a{ai}.focus?.(); }} }}\n"
                    ));
                } else {
                    out.push_str(&format!(
                        "    const _sa{ai} = v == null ? null : String(v); if (_sa{ai} !== this._da{ai}) {{ this._da{ai} = _sa{ai}; if (_sa{ai} === null) this._a{ai}.removeAttribute({a}); else this._a{ai}.setAttribute({a}, _sa{ai}); }}\n"
                    ));
                }
            }
        }
        // Slot targets
        for (si, s) in tpl.slots.iter().enumerate() {
            if &s.name == port {
                let sn = js_str(&s.name);
                out.push_str(&format!(
                    "    if (v !== this._sl{si}) {{ this._sl{si} = v; this.slots[{sn}].set(v); }}\n"
                ));
            }
        }
        out.push_str("  }\n");
    }

    // Compiled direct-DOM `update(next)` patcher (monomorphic property access, zero `in` operator!)
    if emit_types {
        out.push_str("  update(next: Record<string, any>) {\n");
    } else {
        out.push_str("  update(next) {\n");
    }
    out.push_str("    if (!next) return;\n");
    if use_class_name {
        out.push_str("    let _cd = false;\n");
        out.push_str("    const _sc = next.$$scopeClassName;\n");
        out.push_str("    if (_sc !== undefined && _sc !== this._sc) { this._sc = _sc || \"\"; _cd = true; }\n");
    } else {
        out.push_str("    const _sc = next.$$scopeClassName;\n");
        out.push_str("    if (_sc !== undefined && _sc !== this._sc) {\n");
        out.push_str("      if (this._sc) this.root.classList.remove(this._sc);\n");
        out.push_str("      this._sc = _sc || \"\";\n");
        out.push_str("      if (this._sc) this.root.classList.add(this._sc);\n");
        out.push_str("    }\n");
    }

    // Update persisted local props for derived variants & member-path CSS vars (preserves omitted props on partial updates!)
    for pname in &needed_locals {
        let san = sanitize_ident(pname);
        let acc = js_prop_access("next", pname);
        if let Some(def_expr) = comp.resolved_prop_defaults.get(pname) {
            let lit = expr_to_js_literal(def_expr);
            out.push_str(&format!(
                "    if ({} in next) this._pv_{san} = {acc} ?? {lit};\n    const _lp_{san} = this._pv_{san};\n",
                js_str(pname)
            ));
        } else {
            out.push_str(&format!(
                "    if ({} in next) this._pv_{san} = {acc};\n    const _lp_{san} = this._pv_{san};\n",
                js_str(pname)
            ));
        }
    }

    // 1. Boolean, exclusive, and derived variants
    for (vi, v) in comp.variants.iter().enumerate() {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if comp.blend_driven_variants.contains(name) {
                    continue;
                }
                let cls = format!("v-{}", sanitize_ident(name));
                if let Some(triggers) = comp.derived_variants.get(name) {
                    let cond = triggers_to_js(triggers);
                    out.push_str(&format!("    const _nv_{vi} = Boolean({cond});\n"));
                    if use_class_name {
                        out.push_str(&format!(
                            "    if (_nv_{vi} !== this._vb{vi}) {{ this._vb{vi} = _nv_{vi}; _cd = true; }}\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "    if (_nv_{vi} !== this._vb{vi}) {{ this._vb{vi} = _nv_{vi}; this.root.classList.toggle({}, _nv_{vi}); }}\n",
                            js_str(&cls)
                        ));
                    }
                } else {
                    let acc = js_prop_access("next", name);
                    if use_class_name {
                        out.push_str(&format!(
                            "    if ({acc} !== undefined) {{ const _b = Boolean({acc}); if (_b !== this._vb{vi}) {{ this._vb{vi} = _b; _cd = true; }} }}\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "    if ({acc} !== undefined) {{ const _b = Boolean({acc}); if (_b !== this._vb{vi}) {{ this._vb{vi} = _b; this.root.classList.toggle({}, _b); }} }}\n",
                            js_str(&cls)
                        ));
                    }
                }
            }
            VariantKind::Exclusive { group, initial, .. } => {
                let acc = js_prop_access("next", group);
                if use_class_name {
                    out.push_str(&format!(
                        "    if ({acc} !== undefined) {{ const _e = {acc} ?? {}; if (_e !== this._ve{vi}) {{ this._ve{vi} = _e; _cd = true; }} }}\n",
                        js_str(initial)
                    ));
                } else {
                    out.push_str(&format!(
                        "    if ({acc} !== undefined) {{ const _e = {acc} ?? {}; if (_e !== this._ve{vi}) {{ this.root.classList.remove(\"v-\" + this._ve{vi}); this._ve{vi} = _e; this.root.classList.add(\"v-\" + _e); }} }}\n",
                        js_str(initial)
                    ));
                }
            }
        }
    }
    if use_class_name {
        out.push_str("    if (_cd) this._cls();\n");
    }

    // 2. Dynamic CSS variables (`--pc-*` + `blend` drivers — supports `undefined` removal!)
    for (di, (prop_path, css_var)) in comp.dynamic_css_vars.iter().enumerate() {
        let fmt = comp.dynamic_var_formats.get(prop_path).map(String::as_str);
        if let Some((head, tail)) = prop_path.split_once('.') {
            let lh = format!("_lp_{}", sanitize_ident(head));
            let acc = format!("{lh}?.{tail}");
            let guard = comp
                .dynamic_var_guards
                .get(prop_path)
                .map(|g| format!("!({}) || ", triggers_to_js(g)))
                .unwrap_or_default();
            let formatted = match fmt {
                Some("len") => format!("_pcLen({acc})"),
                Some("angle") => format!("_pcAngle({acc})"),
                Some("insets") => format!("_pcInsets({acc})"),
                _ => format!("String({acc})"),
            };
            out.push_str(&format!(
                "    {{ const _v = ({guard}{acc} === undefined || {acc} === null) ? undefined : {formatted}; if (_v !== this._cv{di}) {{ this._cv{di} = _v; if (_v === undefined) this.root.style.removeProperty({}); else this.root.style.setProperty({}, _v); }} }}\n",
                js_str(css_var),
                js_str(css_var)
            ));
        } else {
            let acc = js_prop_access("next", prop_path);
            let formatted = match fmt {
                Some("len") => format!("_pcLen({acc})"),
                Some("angle") => format!("_pcAngle({acc})"),
                Some("insets") => format!("_pcInsets({acc})"),
                _ => format!("String({acc})"),
            };
            out.push_str(&format!(
                "    if ({} in next) {{ const _v = ({acc} === undefined || {acc} === null) ? undefined : {formatted}; if (_v !== this._cv{di}) {{ this._cv{di} = _v; if (_v === undefined) this.root.style.removeProperty({}); else this.root.style.setProperty({}, _v); }} }}\n",
                js_str(prop_path),
                js_str(css_var),
                js_str(css_var)
            ));
        }
    }

    // 3. Dynamic text nodes
    for (ti, dt) in tpl.dyn_texts.iter().enumerate() {
        let acc = js_prop_access("next", &dt.prop_name);
        out.push_str(&format!(
            "    if ({acc} !== undefined) {{ const _s = {acc} === null ? {} : String({acc}); if (_s !== this._dt{ti}) {{ this._dt{ti} = _s; this._t{ti}.data = _s; }} }}\n",
            js_str(&dt.default_value)
        ));
    }

    // 4. Dynamic attributes (with `safeUrl` on URL sinks, boolean & value property handling)
    for (ai, da) in tpl.dyn_attrs.iter().enumerate() {
        let acc = js_prop_access("next", &da.prop_name);
        let a = js_str(&da.attr);
        if is_url_attr(&da.attr) {
            let dest = js_str(url_destination_for_attr(&da.attr));
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _u = safeUrl({acc}, {dest}); if (_u !== this._da{ai}) {{ this._da{ai} = _u; this._a{ai}.setAttribute({a}, _u); }} }}\n"
            ));
        } else if is_bool_attr(&da.attr) {
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _b = Boolean({acc}); if (_b !== this._da{ai}) {{ this._da{ai} = _b; this._a{ai}[{a}] = _b; if (_b) this._a{ai}.setAttribute({a}, \"\"); else this._a{ai}.removeAttribute({a}); }} }}\n"
            ));
        } else if da.attr == "value" {
            if let Some(&gi) = path_to_input_group.get(&da.path) {
                out.push_str(&format!(
                    "    if ({acc} !== undefined) {{ const _s = {acc} === null ? \"\" : String({acc}); if (_s !== this._da{ai}) {{ this._da{ai} = _s; if (this._ib{gi}) this._ib{gi}.syncValue(_s); else if (this._a{ai}.value !== _s) this._a{ai}.value = _s; }} }}\n"
                ));
            } else {
                out.push_str(&format!(
                    "    if ({acc} !== undefined) {{ const _s = {acc} === null ? \"\" : String({acc}); if (_s !== this._da{ai}) {{ this._da{ai} = _s; if (this._a{ai}.value !== _s) this._a{ai}.value = _s; }} }}\n"
                ));
            }
        } else if da.attr == "data-focus-seq" {
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _s = {acc} === null ? null : String({acc}); if (_s !== this._da{ai}) {{ this._da{ai} = _s; if (_s === null) this._a{ai}.removeAttribute({a}); else {{ this._a{ai}.setAttribute({a}, _s); if (Number(_s) > 0) this._a{ai}.focus?.(); }} }} }}\n"
            ));
        } else {
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _s = {acc} === null ? null : String({acc}); if (_s !== this._da{ai}) {{ this._da{ai} = _s; if (_s === null) this._a{ai}.removeAttribute({a}); else this._a{ai}.setAttribute({a}, _s); }} }}\n"
            ));
        }
    }

    // 5. Slot prop updates (supports explicit `{ slot: undefined }` fallback restoration!)
    for (si, s) in tpl.slots.iter().enumerate() {
        let sn = js_str(&s.name);
        let acc = js_prop_access("next", &s.name);
        out.push_str(&format!(
            "    if ({acc} !== undefined || Object.prototype.hasOwnProperty.call(next, {sn})) {{ const _v = {acc}; if (_v !== this._sl{si}) {{ this._sl{si} = _v; this.slots[{sn}].set(_v); }} }}\n"
        ));
    }

    // 6. Forward dynamic props to nested `.pc` child component factories
    for (ci, cc) in tpl.child_comps.iter().enumerate() {
        if !cc.prop_args.is_empty() {
            out.push_str("    { const _cp: any = {}; let _ch = false; ".replace(
                if emit_types { "" } else { ": any" },
                "",
            ).as_str());
            for (child_prop, host_prop) in &cc.prop_args {
                let acc = js_prop_access("next", host_prop);
                out.push_str(&format!(
                    "if ({acc} !== undefined) {{ _cp[{}] = {acc}; _ch = true; }} ",
                    js_str(child_prop)
                ));
            }
            out.push_str(&format!("if (_ch) this._c{ci}.update(_cp); }}\n"));
        }
    }

    // 7. Forward dynamic HostProp bindings, theme revisions, and live slot updates to `MountedTarget` engines
    if has_mounted {
        out.push_str("    const _trChanged = next.$$themeRevision !== undefined && next.$$themeRevision !== this._tr;\n");
        out.push_str("    if (_trChanged) this._tr = next.$$themeRevision;\n");
    }
    for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
        if !mt.host_prop_bindings.is_empty() {
            let ty_ann = if emit_types { ": any" } else { "" };
            out.push_str(&format!(
                "    if (this._m{mi} && !this._inInit) {{ const _mp{ty_ann} = {{}}; let _mh = false; "
            ));
            for (param_name, host_prop) in &mt.host_prop_bindings {
                let acc = js_prop_access("next", host_prop);
                out.push_str(&format!(
                    "if ({acc} !== undefined) {{ _mp[{}] = {acc}; _mh = true; }} ",
                    js_str(param_name)
                ));
            }
            out.push_str(&format!("if (_mh || _trChanged) this._m{mi}.update(_mp, this._rm, this._tr); }}\n"));
        } else {
            out.push_str(&format!(
                "    if (this._m{mi} && !this._inInit && _trChanged) this._m{mi}.update({{}}, this._rm, this._tr);\n"
            ));
        }
        if !mt.slots.is_empty() {
            out.push_str(&format!(
                "    if (this._msp{mi} && !this._inInit) this._msp{mi}.update(next);\n"
            ));
        }
    }

    out.push_str("  }\n");

    if has_any_signals {
        if emit_types {
            out.push_str("  _emitSig(name: string, payload?: unknown) {\n");
        } else {
            out.push_str("  _emitSig(name, payload) {\n");
        }
        out.push_str("    const _s = this._sig?.get(name);\n");
        out.push_str("    if (_s) for (const _f of _s) _f(payload);\n");
        out.push_str("  }\n");

        if emit_types {
            out.push_str("  onSignal(name: string, fn: (payload?: unknown) => void): () => void {\n");
        } else {
            out.push_str("  onSignal(name, fn) {\n");
        }
        out.push_str("    if (!this._sig) this._sig = new Map();\n");
        out.push_str("    let _s = this._sig.get(name);\n");
        out.push_str("    if (!_s) { _s = new Set(); this._sig.set(name, _s); }\n");
        out.push_str("    _s.add(fn);\n");

        if !input_groups.is_empty() || !control_sig_targets.is_empty() || !child_sig_targets.is_empty() {
            out.push_str("    if (!this._sigWired) this._sigWired = new Set();\n");
            out.push_str("    if (!this._sigClean) this._sigClean = [];\n");
            for (gi, grp) in input_groups.iter().enumerate() {
                runtime_syms.insert("bindInput");
                let sig_cond = grp
                    .entries
                    .iter()
                    .map(|(_, sname)| format!("name === {}", js_str(sname)))
                    .collect::<Vec<_>>()
                    .join(" || ");
                let mut opts_parts = Vec::new();
                for (ev, sname) in &grp.entries {
                    let pname = sig_param_names.get(sname).copied().unwrap_or("value");
                    let v_arg = if emit_types { "v: string" } else { "v" };
                    match *ev {
                        "input" => opts_parts.push(format!(
                            "onInput: ({v_arg}) => this._emitSig({}, {{ {}: v }})",
                            js_str(sname),
                            js_str(pname)
                        )),
                        "change" => opts_parts.push(format!(
                            "onChange: ({v_arg}) => this._emitSig({}, {{ {}: v }})",
                            js_str(sname),
                            js_str(pname)
                        )),
                        "commit" => opts_parts.push(format!(
                            "onCommit: ({v_arg}) => this._emitSig({}, {{ {}: v }})",
                            js_str(sname),
                            js_str(pname)
                        )),
                        "enter" => opts_parts.push(format!(
                            "onEnter: ({v_arg}) => this._emitSig({}, {{ {}: v }})",
                            js_str(sname),
                            js_str(pname)
                        )),
                        "altCommit" => opts_parts.push(format!(
                            "onAltEnter: ({v_arg}) => this._emitSig({}, {{ {}: v }})",
                            js_str(sname),
                            js_str(pname)
                        )),
                        "cancel" => opts_parts.push(format!(
                            "onCancel: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        "blur" => opts_parts.push(format!(
                            "onBlur: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        "moveNext" => opts_parts.push(format!(
                            "onMoveNext: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        "movePrev" => opts_parts.push(format!(
                            "onMovePrev: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        "tab" => opts_parts.push(format!(
                            "onTab: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        "settings" => opts_parts.push(format!(
                            "onSettings: () => this._emitSig({}, {{}})",
                            js_str(sname)
                        )),
                        _ => {}
                    }
                }
                out.push_str(&format!(
                    "    if (({sig_cond}) && !this._ib{gi} && this._ie{gi}) {{\n\
                     \x20     this._ib{gi} = bindInput(this._ie{gi}, {{ {} }});\n\
                     \x20     this._sigClean.push(() => {{ if (this._ib{gi}) {{ this._ib{gi}.destroy(); this._ib{gi} = null; }} }});\n\
                     \x20   }}\n",
                    opts_parts.join(", ")
                ));
            }
            for (si, st) in control_sig_targets.iter().enumerate() {
                let sname = js_str(&st.signal_name);
                let wkey = js_str(&format!("c{si}"));
                if st.event == "dismiss" {
                    runtime_syms.insert("pushTopLayer");
                    out.push_str(&format!(
                        "    if (name === {sname} && !this._sigWired.has({wkey})) {{\n\
                         \x20     this._sigWired.add({wkey});\n\
                         \x20     const _tl = this._se{si} ?? this.root;\n\
                         \x20     const _isModal = _tl.getAttribute?.(\"aria-modal\") === \"true\";\n\
                         \x20     this._sigClean.push(pushTopLayer(_tl, {{ onDismiss: () => this._emitSig({sname}, {{}}), trapFocus: _isModal, dismissOnOutsidePointer: _isModal }}));\n\
                         \x20   }}\n"
                    ));
                } else {
                    let dom_ev = match st.event.as_str() {
                        "press" | "click" => "click",
                        "dblclick" | "doublePress" => "dblclick",
                        "hover" | "pointerEnter" | "mouseEnter" => "pointerenter",
                        "hoverEnd" | "pointerLeave" | "mouseLeave" => "pointerleave",
                        "submit" => "submit",
                        other => other,
                    };
                    let prevent = if dom_ev == "submit" {
                        "ev.preventDefault(); "
                    } else if !st.path.is_empty() && matches!(dom_ev, "click" | "dblclick") {
                        "ev.stopPropagation(); "
                    } else {
                        ""
                    };
                    let ev_arg = if emit_types { "ev: Event" } else { "ev" };
                    let payload_expr = if matches!(dom_ev, "click" | "dblclick") {
                        if emit_types {
                            "{ shiftKey: !!(ev as MouseEvent).shiftKey, metaKey: !!(ev as MouseEvent).metaKey, ctrlKey: !!(ev as MouseEvent).ctrlKey, altKey: !!(ev as MouseEvent).altKey, stack: !!((ev as MouseEvent).metaKey || (ev as MouseEvent).ctrlKey || (ev as MouseEvent).shiftKey) }"
                        } else {
                            "{ shiftKey: !!ev.shiftKey, metaKey: !!ev.metaKey, ctrlKey: !!ev.ctrlKey, altKey: !!ev.altKey, stack: !!(ev.metaKey || ev.ctrlKey || ev.shiftKey) }"
                        }
                    } else {
                        "{}"
                    };
                    out.push_str(&format!(
                        "    if (name === {sname} && !this._sigWired.has({wkey}) && this._se{si}) {{\n\
                         \x20     this._sigWired.add({wkey});\n\
                         \x20     const _el = this._se{si};\n\
                         \x20     const _l = ({ev_arg}) => {{ {prevent}this._emitSig({sname}, {payload_expr}); }};\n\
                         \x20     _el.addEventListener({}, _l);\n\
                         \x20     this._sigClean.push(() => _el.removeEventListener({}, _l));\n\
                         \x20   }}\n",
                        js_str(dom_ev),
                        js_str(dom_ev)
                    ));
                }
            }
            for (chi, st) in child_sig_targets.iter().enumerate() {
                let ci = st.child_idx.unwrap();
                let sname = js_str(&st.signal_name);
                let wkey = js_str(&format!("ch{chi}"));
                let cev = js_str(&st.event);
                let p_arg = if emit_types { "p?: unknown" } else { "p" };
                out.push_str(&format!(
                    "    if (name === {sname} && !this._sigWired.has({wkey})) {{\n\
                     \x20     this._sigWired.add({wkey});\n\
                     \x20     if (typeof this._c{ci}.onSignal === \"function\") {{\n\
                     \x20       this._sigClean.push(this._c{ci}.onSignal({cev}, ({p_arg}) => this._emitSig({sname}, p)));\n\
                     \x20     }} else {{\n\
                     \x20       const _el = this._c{ci}.nodes?.[{cev}] ?? this._c{ci}.primaryControl ?? this._c{ci}.root;\n\
                     \x20       if (_el) {{ const _l = () => this._emitSig({sname}, {{}}); _el.addEventListener(\"click\", _l); this._sigClean.push(() => _el.removeEventListener(\"click\", _l)); }}\n\
                     \x20     }}\n\
                     \x20   }}\n"
                ));
            }
        }
        out.push_str("    return () => { _s!.delete(fn); };\n".replace(if emit_types { "" } else { "!" }, "").as_str());
        out.push_str("  }\n");

        // Uniform `setSignalDisabled(name, disabled)` so `.rail` auto-disable never touches raw DOM nodes!
        if !input_groups.is_empty() || !control_sig_targets.is_empty() {
            runtime_syms.insert("setControlDisabled");
        }
        if emit_types {
            out.push_str("  setSignalDisabled(name: string, disabled: boolean) {\n");
        } else {
            out.push_str("  setSignalDisabled(name, disabled) {\n");
        }
        for (gi, grp) in input_groups.iter().enumerate() {
            let cond = grp
                .entries
                .iter()
                .map(|(_, sname)| format!("name === {}", js_str(sname)))
                .collect::<Vec<_>>()
                .join(" || ");
            out.push_str(&format!(
                "    if ({cond}) setControlDisabled(this._ie{gi}, disabled);\n"
            ));
        }
        for (si, st) in control_sig_targets.iter().enumerate() {
            out.push_str(&format!(
                "    if (name === {}) setControlDisabled(this._se{si}, disabled);\n",
                js_str(&st.signal_name)
            ));
        }
        for st in &child_sig_targets {
            let ci = st.child_idx.unwrap();
            out.push_str(&format!(
                "    if (name === {}) this._c{ci}.setSignalDisabled?.({}, disabled);\n",
                js_str(&st.signal_name),
                js_str(&st.event)
            ));
        }
        out.push_str("  }\n");
    }

    if has_mounted {
        if emit_types {
            out.push_str("  snapshotTargets(): Record<string, unknown> {\n    const out: Record<string, unknown> = {};\n");
        } else {
            out.push_str("  snapshotTargets() {\n    const out = {};\n");
        }
        for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
            let key = js_str(&format!("{}:{mi}", mt.component_name));
            out.push_str(&format!(
                "    if (this._m{mi}?.snapshot) out[{key}] = this._m{mi}.snapshot();\n"
            ));
        }
        out.push_str("    return out;\n  }\n");
        if emit_types {
            out.push_str("  restoreTargets(state: Record<string, unknown>) {\n    if (!state) return;\n");
        } else {
            out.push_str("  restoreTargets(state) {\n    if (!state) return;\n");
        }
        for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
            let key = js_str(&format!("{}:{mi}", mt.component_name));
            out.push_str(&format!(
                "    if (this._m{mi}?.restore && {key} in state) this._m{mi}.restore(state[{key}]);\n"
            ));
        }
        out.push_str("  }\n");
    }

    // Clean destroy() (zero detached node, listener, or engine leaks!)
    out.push_str("  destroy() {\n");
    if has_any_signals {
        out.push_str("    if (this._sigClean) { for (let i = 0; i < this._sigClean.length; i++) this._sigClean[i](); this._sigClean.length = 0; }\n");
        out.push_str("    if (this._sig) this._sig.clear();\n");
        out.push_str("    if (this._sigWired) this._sigWired.clear();\n");
    }
    for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
        out.push_str(&format!("    if (this._m{mi}) this._m{mi}.destroy();\n"));
        if !mt.slots.is_empty() {
            out.push_str(&format!("    if (this._msp{mi}) this._msp{mi}.destroy();\n"));
        }
    }
    for ci in 0..tpl.child_comps.len() {
        out.push_str(&format!("    this._c{ci}.destroy();\n"));
    }
    for s in &tpl.slots {
        out.push_str(&format!(
            "    this.slots[{}].destroy();\n",
            js_str(&s.name)
        ));
    }
    out.push_str("    this.root.remove();\n");
    out.push_str("  }\n");
    out.push_str("}\n");

    if emit_types {
        out.push_str(&format!(
            "{export_kw}function create{cname}(initial?: Record<string, any>, existingRoot?: Element, opts?: PcDomCreateOptions): PcDomHandle {{\n  return new _H_{cname}(initial, existingRoot, opts);\n}}\n"
        ));
    } else {
        out.push_str(&format!(
            "{export_kw}function create{cname}(initial, existingRoot, opts) {{\n  return new _H_{cname}(initial, existingRoot, opts);\n}}\n"
        ));
    }
    if let Some(h) = intrinsic_height {
        out.push_str(&format!(
            "create{cname}.intrinsicHeight = {};\n",
            format_js_num(h)
        ));
    }
    if !slot_gaps.is_empty() {
        out.push_str(&format!("create{cname}.slotGaps = _sg_{cname};\n"));
    }
    out.push('\n');
}

fn is_live_mounted_slot(tpl: &CompiledTemplate) -> bool {
    !tpl.dyn_texts.is_empty()
        || !tpl.dyn_attrs.is_empty()
        || !tpl.child_comps.is_empty()
        || !tpl.mounted_targets.is_empty()
}

fn compile_mounted_slots(
    children: &[HtmlNode],
    local_components: &BTreeSet<String>,
    imported_namespaces: &BTreeSet<String>,
    signal_forwards: &BTreeMap<String, Vec<paperclip::SignalForward>>,
) -> Vec<MountedSlotTemplate> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < children.len() {
        if let HtmlNode::SlotStart { name, .. } = &children[i] {
            let slot_name = name.clone();
            i += 1;
            let mut slot_nodes: Vec<HtmlNode> = Vec::new();
            let mut depth = 1usize;
            while i < children.len() && depth > 0 {
                match &children[i] {
                    HtmlNode::SlotStart { .. } => {
                        depth += 1;
                        slot_nodes.push(children[i].clone());
                    }
                    HtmlNode::SlotEnd { .. } => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                        slot_nodes.push(children[i].clone());
                    }
                    node => slot_nodes.push(node.clone()),
                }
                i += 1;
            }
            if !slot_nodes.is_empty() {
                let mut ctx = CompileCtx {
                    local_components,
                    imported_namespaces,
                    signal_forwards,
                    tpl: CompiledTemplate::default(),
                };
                ctx.emit_children(&slot_nodes, &[]);
                if !ctx.tpl.html.is_empty() {
                    out.push(MountedSlotTemplate {
                        name: slot_name,
                        tpl: ctx.tpl,
                    });
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn emit_live_slot_factory(
    fn_name: &str,
    tpl_var: &str,
    tpl: &CompiledTemplate,
    emit_types: bool,
    used_next: &mut bool,
    out: &mut String,
) {
    let mut trie = WalkTrie::default();
    for dt in &tpl.dyn_texts {
        trie.insert(&dt.path);
    }
    for da in &tpl.dyn_attrs {
        trie.insert(&da.path);
    }
    for cc in &tpl.child_comps {
        trie.insert(&cc.anchor_path);
    }
    for mt in &tpl.mounted_targets {
        trie.insert(&mt.path);
    }
    if emit_types {
        out.push_str(&format!(
            "function {fn_name}(initial?: Record<string, any>, opts?: PcDomCreateOptions) {{\n"
        ));
    } else {
        out.push_str(&format!("function {fn_name}(initial, opts) {{\n"));
    }
    out.push_str(&format!("  const _root = {tpl_var}();\n"));
    let mut wctx = WalkEmitCtx {
        cur_path: Vec::new(),
        var_map: BTreeMap::new(),
        counter: 0,
        indent: "  ",
        emit_types,
        used_next,
        out,
    };
    wctx.var_map.insert(Vec::new(), "_root".to_string());
    emit_walk_trie(&trie, "_root", &mut wctx);
    let var_map = wctx.var_map;

    let any_ty = if emit_types { ": any" } else { "" };
    for (ti, dt) in tpl.dyn_texts.iter().enumerate() {
        out.push_str(&format!("  let _dt{ti} = {};\n", js_str(&dt.default_value)));
    }
    for (ai, da) in tpl.dyn_attrs.iter().enumerate() {
        let init_da = match &da.default_value {
            Some(v) => js_str(v),
            None => "null".to_string(),
        };
        out.push_str(&format!("  let _da{ai}{any_ty} = {init_da};\n"));
    }
    for (ci, cc) in tpl.child_comps.iter().enumerate() {
        let av = &var_map[&cc.anchor_path];
        out.push_str(&format!("  const _c{ci} = {}({{", cc.callee));
        let mut first_arg = true;
        for (k, v) in &cc.static_args {
            if !first_arg {
                out.push_str(", ");
            }
            first_arg = false;
            out.push_str(&format!("{}: {}", js_str(k), js_str(v)));
        }
        for (k, b) in &cc.bool_variants {
            if !first_arg {
                out.push_str(", ");
            }
            first_arg = false;
            out.push_str(&format!("{}: {}", js_str(k), if *b { "true" } else { "false" }));
        }
        if !cc.scope_class.is_empty() {
            if !first_arg {
                out.push_str(", ");
            }
            out.push_str(&format!("$$scopeClassName: {}", js_str(&cc.scope_class)));
        }
        out.push_str("}, undefined, opts);\n");
        out.push_str(&format!(
            "  if ({av}.parentNode) {av}.parentNode.insertBefore(_c{ci}.root, {av});\n"
        ));
    }
    let has_mt = !tpl.mounted_targets.is_empty();
    if has_mt {
        out.push_str("  const _rm = opts?.renderMode ?? \"preview\";\n");
        out.push_str("  let _tr = opts?.themeRevision;\n");
    }
    for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
        let mv = &var_map[&mt.path];
        let safe_source = std::path::Path::new(&mt.source_file)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&mt.source_file);
        let token_prop = if mt.token_bindings.is_empty() {
            String::new()
        } else {
            let items = mt
                .token_bindings
                .iter()
                .map(|(param, tid, fb)| {
                    format!(
                        "{{ param: {}, tokenId: {}, fallback: {fb} }}",
                        js_str(param),
                        js_str(tid)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(", tokenBindings: [{items}]")
        };
        out.push_str(&format!(
            "  const _mp{mi}{any_ty} = Object.assign({{}}, {});\n",
            mt.params_json
        ));
        if !mt.host_prop_bindings.is_empty() {
            out.push_str("  if (initial) { ");
            for (param_name, host_prop) in &mt.host_prop_bindings {
                let acc = js_prop_access("initial", host_prop);
                out.push_str(&format!(
                    "if ({acc} !== undefined) _mp{mi}[{}] = {acc}; ",
                    js_str(param_name)
                ));
            }
            out.push_str("}\n");
        }
        out.push_str(&format!(
            "  const _m{mi} = mountTarget({mv}, {{ target: {}, component: {}, sourceFile: {}, params: _mp{mi}, renderMode: _rm{token_prop}, themeRevision: _tr, registry: opts?.registry, onDiagnostic: opts?.onTargetDiagnostic }});\n",
            js_str(&mt.target),
            js_str(&mt.component_name),
            js_str(safe_source),
        ));
    }

    let p_next = if emit_types { "next?: Record<string, any>" } else { "next" };
    out.push_str(&format!("  const update = ({p_next}) => {{\n"));
    out.push_str("    if (!next) return;\n");
    for (ti, dt) in tpl.dyn_texts.iter().enumerate() {
        let tv = &var_map[&dt.path];
        let acc = js_prop_access("next", &dt.prop_name);
        out.push_str(&format!(
            "    if ({acc} !== undefined) {{ const _s = {acc} === null ? {} : String({acc}); if (_s !== _dt{ti}) {{ _dt{ti} = _s; {tv}.data = _s; }} }}\n",
            js_str(&dt.default_value)
        ));
    }
    for (ai, da) in tpl.dyn_attrs.iter().enumerate() {
        let av = &var_map[&da.path];
        let acc = js_prop_access("next", &da.prop_name);
        let a = js_str(&da.attr);
        if is_url_attr(&da.attr) {
            let dest = js_str(url_destination_for_attr(&da.attr));
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _u = safeUrl({acc}, {dest}); if (_u !== _da{ai}) {{ _da{ai} = _u; {av}.setAttribute({a}, _u); }} }}\n"
            ));
        } else if is_bool_attr(&da.attr) {
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _b = Boolean({acc}); if (_b !== _da{ai}) {{ _da{ai} = _b; {av}[{a}] = _b; if (_b) {av}.setAttribute({a}, \"\"); else {av}.removeAttribute({a}); }} }}\n"
            ));
        } else {
            out.push_str(&format!(
                "    if ({acc} !== undefined) {{ const _s = {acc} === null ? null : String({acc}); if (_s !== _da{ai}) {{ _da{ai} = _s; if (_s === null) {av}.removeAttribute({a}); else {av}.setAttribute({a}, _s); }} }}\n"
            ));
        }
    }
    for (ci, cc) in tpl.child_comps.iter().enumerate() {
        if !cc.prop_args.is_empty() {
            out.push_str(&format!("    {{ const _cp{any_ty} = {{}}; let _ch = false; "));
            for (child_prop, host_prop) in &cc.prop_args {
                let acc = js_prop_access("next", host_prop);
                out.push_str(&format!(
                    "if ({acc} !== undefined) {{ _cp[{}] = {acc}; _ch = true; }} ",
                    js_str(child_prop)
                ));
            }
            out.push_str(&format!("if (_ch) _c{ci}.update(_cp); }}\n"));
        }
    }
    if has_mt {
        out.push_str("    const _trChanged = next.$$themeRevision !== undefined && next.$$themeRevision !== _tr;\n");
        out.push_str("    if (_trChanged) _tr = next.$$themeRevision;\n");
        for (mi, mt) in tpl.mounted_targets.iter().enumerate() {
            if !mt.host_prop_bindings.is_empty() {
                out.push_str(&format!("    if (_m{mi}) {{ const _mp{any_ty} = {{}}; let _mh = false; "));
                for (param_name, host_prop) in &mt.host_prop_bindings {
                    let acc = js_prop_access("next", host_prop);
                    out.push_str(&format!(
                        "if ({acc} !== undefined) {{ _mp[{}] = {acc}; _mh = true; }} ",
                        js_str(param_name)
                    ));
                }
                out.push_str(&format!("if (_mh || _trChanged) _m{mi}.update(_mp, _rm, _tr); }}\n"));
            } else {
                out.push_str(&format!(
                    "    if (_m{mi} && _trChanged) _m{mi}.update({{}}, _rm, _tr);\n"
                ));
            }
        }
    }
    out.push_str("  };\n");
    out.push_str("  if (initial) update(initial);\n");
    out.push_str("  return {\n");
    out.push_str("    root: _root,\n");
    out.push_str("    update,\n");
    out.push_str("    destroy() {\n");
    for mi in 0..tpl.mounted_targets.len() {
        out.push_str(&format!("      if (_m{mi}) _m{mi}.destroy();\n"));
    }
    for ci in 0..tpl.child_comps.len() {
        out.push_str(&format!("      _c{ci}.destroy();\n"));
    }
    out.push_str("    },\n");
    out.push_str("  };\n");
    out.push_str("}\n");
}

fn collect_trigger_props(triggers: &[Vec<TriggerAtom>], out: &mut BTreeSet<String>) {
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

fn triggers_to_js(triggers: &[Vec<TriggerAtom>]) -> String {
    let mut or_parts = Vec::new();
    for combo in triggers {
        let mut and_parts = Vec::new();
        for atom in combo {
            match atom {
                TriggerAtom::Compare { left, op, right } => {
                    if let Some(head) = left.segments.first() {
                        let ts_op = match op.as_str() {
                            "==" => "===",
                            "!=" => "!==",
                            other => other,
                        };
                        let rhs = expr_to_js_literal(right);
                        let lhs = if left.segments.len() == 1 {
                            format!("_lp_{}", sanitize_ident(head))
                        } else {
                            format!("_lp_{}?.{}", sanitize_ident(head), left.segments[1..].join("."))
                        };
                        and_parts.push(format!("({lhs} {ts_op} {rhs})"));
                    }
                }
                TriggerAtom::Reference(path) => {
                    if let Some(head) = path.segments.first() {
                        let lhs = if path.segments.len() == 1 {
                            format!("_lp_{}", sanitize_ident(head))
                        } else {
                            format!("_lp_{}?.{}", sanitize_ident(head), path.segments[1..].join("."))
                        };
                        and_parts.push(format!(
                            "({lhs} !== undefined && {lhs} !== null && {lhs} !== false)"
                        ));
                    }
                }
                _ => {}
            }
        }
        if !and_parts.is_empty() {
            or_parts.push(format!("({})", and_parts.join(" && ")));
        }
    }
    if or_parts.is_empty() {
        "false".to_string()
    } else {
        or_parts.join(" || ")
    }
}

fn expr_to_js_literal(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) | Expr::HexColor(s) | Expr::Keyword(s) | Expr::Raw(s) => js_str(s),
        Expr::Number(n) => format!("{n}"),
        Expr::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::Measurement { value, unit } => js_str(&format!("{value}{unit}")),
        _ => "undefined".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::lower_html_css;
    use paperclip::semantic::{MemoryFileLoader, PcGraph};

    fn lower_single(src: &str) -> HtmlCssOutput {
        let mut loader = MemoryFileLoader::default();
        loader.files.insert("test.pc".to_string(), src.to_string());
        let graph = PcGraph::load("test.pc", &loader).expect("valid .pc");
        lower_html_css(&graph).expect("lower ok")
    }

    #[test]
    fn emits_zero_query_selector_comment_anchors_and_safe_url() {
        let src = r##"
public component Card {
  prop title: string = "Hello"
  prop href: string = "https://example.com"
  variant active
  variant phase = idle | saving

  render div {
    style { display: flex }
    h2 heading { text title }
    a link (href: href) { text "Open" }
    div body {
      slot content {
        span { text "Empty fallback" }
      }
    }
    button saveBtn { text "Save" }
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());

        // ZERO querySelector anywhere in generated code!
        assert!(!ts.contains("querySelector"), "must not emit querySelector:\n{ts}");
        // ZERO <span data-pc-slot> wrapper bug!
        assert!(!ts.contains("data-pc-slot"), "must not wrap slots in span:\n{ts}");
        // Uses DOM Comment anchors for slots with static hasFallback=true, soleChild=true!
        assert!(ts.contains("<!--s:content-->"), "missing SlotStart anchor:\n{ts}");
        assert!(ts.contains("<!--/s:content-->"), "missing SlotEnd anchor:\n{ts}");
        assert!(ts.contains("createSlot(") && ts.contains(", true, true)"), "missing hasFallback/soleChild flags:\n{ts}");
        // Uses inlined .firstChild / .nextSibling pointer walks (zero first() wrapper)!
        assert!(ts.contains(".firstChild"), "missing inlined .firstChild walk:\n{ts}");
        assert!(ts.contains(".nextSibling"), "missing inlined .nextSibling walk:\n{ts}");
        assert!(!ts.contains("first("), "should inline .firstChild instead of first():\n{ts}");
        // Emits monomorphic ES6 class handle + SSR existingRoot + direct prototype setters!
        assert!(ts.contains("class _H_Card"), "missing monomorphic ES6 class:\n{ts}");
        assert!(ts.contains("existingRoot ?? _t_Card()"), "missing SSR hydration hook:\n{ts}");
        assert!(ts.contains("set_title("), "missing direct set_title setter:\n{ts}");
        assert!(ts.contains("set_active("), "missing direct set_active setter:\n{ts}");
        // Compiled className fast path (zero classList on <=3-variant non-SVG root)!
        assert!(ts.contains("this.root.className = c;"), "missing compiled className fast path:\n{ts}");
        assert!(!ts.contains("root.classList"), "should not allocate DOMTokenList on 2-variant Card:\n{ts}");
        // Sanitizes dynamic URL attrs via safeUrl!
        assert!(ts.contains("safeUrl("), "missing safeUrl on href:\n{ts}");
        // Bakes initial exclusive variant straight into <template>!
        assert!(ts.contains("v-idle"), "missing exclusive variant initial:\n{ts}");
        // Exposes named nodes directly!
        assert!(ts.contains("\"saveBtn\""), "missing saveBtn in nodes:\n{ts}");
        // dom_direct_setters helper matches emitted setters!
        let setters = dom_direct_setters(&out, &out.components[0]);
        assert_eq!(setters.get("title").map(String::as_str), Some("set_title"));
        assert_eq!(setters.get("active").map(String::as_str), Some("set_active"));
        assert_eq!(setters.get("phase").map(String::as_str), Some("set_phase"));
        assert_eq!(setters.get("href").map(String::as_str), Some("set_href"));
        assert_eq!(setters.get("content").map(String::as_str), Some("set_content"));
    }

    #[test]
    fn emits_svg_namespace_flag_and_default_attr_props_for_svg_root_components() {
        let src = r##"
public component BadgeIcon {
  prop stroke: string = "#fff"
  render svg (viewBox: "0 0 24 24") {
    circle dot (cx: "12", cy: "12", r: "8", stroke: stroke)
  }
}
"##;
        let out = lower_single(src);
        let js = emit_dom_js(&out, &DomCodegenOptions::default());
        assert!(js.contains("tpl(\"<svg"), "expected svg template:\n{js}");
        assert!(js.contains(", true);"), "expected isSvg=true flag:\n{js}");
        // Default dynamic attribute MUST be baked into <template> AND _da0 cache!
        assert!(js.contains("stroke=\\\"#fff\\\""), "missing default stroke in template:\n{js}");
        assert!(js.contains("this._da0 = \"#fff\";"), "missing default _da0 cache:\n{js}");
        assert!(!js.contains("querySelector"), "zero querySelector:\n{js}");
        // Static URL sanitizer matches dynamic safeUrl allowlist!
        assert_eq!(sanitize_static_url("java\tscript:alert(1)", "navigation"), "about:blank");
        assert_eq!(sanitize_static_url("https://dotwork.dev/docs", "navigation"), "https://dotwork.dev/docs");
        assert_eq!(sanitize_static_url("//evil.example/x", "navigation"), "about:blank");
        assert_eq!(sanitize_static_url("/\\evil.example/x", "image"), "about:blank");
        assert_eq!(sanitize_static_url("data:image/png;base64,AA==", "navigation"), "about:blank");
        assert_eq!(sanitize_static_url("data:image/png;base64,AA==", "image"), "data:image/png;base64,AA==");
        assert_eq!(sanitize_static_url("mailto:a@b.com", "image"), "about:blank");
        assert_eq!(sanitize_static_url("mailto:a@b.com", "navigation"), "mailto:a@b.com");
    }

    #[test]
    fn emits_bodyless_host_widget_with_props_and_signals() {
        let src = r##"
public component MarkdownStream {
  prop markdown: string = ""
  signal linkClicked(href: string)
}

public component ChatBubble {
  prop body: string = ""
  signal linkOpened(href: string)
  render div bubble {
    MarkdownStream (markdown: body) {
      on linkClicked -> linkOpened
    }
  }
}
"##;
        let out = lower_single(src);
        assert_eq!(out.components.len(), 2, "both bodyless host widget and wrapper must lower");
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(ts.contains("data-pc-target=\\\"host\\\""), "missing host target attr:\n{ts}");
        assert!(ts.contains("data-pc-component=\\\"MarkdownStream\\\""), "missing component attr:\n{ts}");
        assert!(ts.contains("export function createMarkdownStream"), "missing standalone host widget factory:\n{ts}");
        assert!(ts.contains("onSignal(name: string, fn: (payload?: unknown) => void)"), "missing onSignal method:\n{ts}");
        assert!(ts.contains("\"linkClicked\": \"linkOpened\""), "missing forwarded host signal mapping:\n{ts}");
        assert!(ts.contains("this._m0.update(_mp, this._rm, this._tr)"), "missing dynamic prop + renderMode + themeRevision forwarding to host widget:\n{ts}");

        // Verify `pc-react` ALSO forwards typed signals on both standalone and embedded host widgets!
        let tsx = crate::css::emit_react_tsx(&out, "./test.pc.css");
        assert!(tsx.contains("onLinkClicked?: (href: string) => void;"), "pc-react missing standalone signal prop:\n{tsx}");
        assert!(tsx.contains("signals={{ \"linkClicked\": props.onLinkClicked }}"), "pc-react missing standalone host signals:\n{tsx}");
        assert!(tsx.contains("signals={{ \"linkClicked\": props.onLinkOpened }}"), "pc-react missing embedded host signal forward:\n{tsx}");
    }

    #[test]
    fn emits_unified_widget_slots_render_mode_and_complete_on_signal_handle() {
        let src = r##"
public component InteractiveMap {
  prop zoom: number = 12
  signal panned(x: number, y: number)
}

public component MapCard {
  prop title: string = "Locations"
  prop zoom: number = 12
  prop query: string = ""
  signal mapPanned(x: number, y: number)
  signal queryChanged(value: string)
  signal queryCommitted(value: string)
  signal resetClicked

  render section card {
    input search(value: query) {
      on input -> queryChanged
      on commit -> queryCommitted
    }
    button resetBtn(type: "button") {
      on press -> resetClicked
      text "Reset"
    }
    InteractiveMap map(zoom: zoom) {
      on panned -> mapPanned
      insert pin {
        span pinBadge {
          text "SF Studio"
        }
      }
    }
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(ts.contains("createLiveSlotProjector"), "missing createLiveSlotProjector import:\n{ts}");
        assert!(ts.contains("tplFrag"), "missing tplFrag import:\n{ts}");
        assert!(ts.contains("this._msp0 = createLiveSlotProjector({ \"pin\": _ms_MapCard_0_0 }"), "missing widget live slot projector:\n{ts}");
        assert!(ts.contains("mountSlot: this._msp0.mountSlot"), "missing mountSlot forwarding:\n{ts}");
        assert!(ts.contains("this._msp0.update(next)"), "missing live slot update forwarding:\n{ts}");
        assert!(ts.contains("this._msp0.destroy()"), "missing live slot destroy:\n{ts}");
        assert!(ts.contains("renderMode: this._rm"), "missing renderMode forwarding:\n{ts}");
        assert!(ts.contains("snapshotTargets()"), "missing snapshotTargets:\n{ts}");
        assert!(ts.contains("restoreTargets(state: Record<string, unknown>)"), "missing restoreTargets:\n{ts}");
        assert!(ts.contains("this._ib0 = bindInput(this._ie0,"), "missing lazy bindInput inside onSignal:\n{ts}");
        assert!(ts.contains("if (this._ib0) this._ib0.syncValue("), "missing IME-safe syncValue in update/setter:\n{ts}");
        assert!(ts.contains("setSignalDisabled(name: string, disabled: boolean)"), "missing setSignalDisabled:\n{ts}");
        assert!(ts.contains("setControlDisabled(this._se0, disabled)"), "missing setControlDisabled on press control:\n{ts}");
    }

    #[test]
    fn emits_multi_element_signals_and_transitive_child_signal_forwarding() {
        let src = r##"
public component ModalHeader {
  signal closeClicked
  render header bar {
    button xBtn(type: "button") {
      on press -> closeClicked
      text "X"
    }
  }
}

public component ConfirmDialog {
  signal dismissed
  render div backdrop {
    on press -> dismissed
    ModalHeader {
      on closeClicked -> dismissed
    }
    button cancelBtn(type: "button") {
      on press -> dismissed
      text "Cancel"
    }
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(ts.contains("const _c0 = createModalHeader("), "static child with signal_forwards must compose:\n{ts}");
        assert!(ts.contains("this._sigWired.has(\"c0\")"), "first element signal key missing:\n{ts}");
        assert!(ts.contains("this._sigWired.has(\"c1\")"), "second element signal key missing:\n{ts}");
        assert!(ts.contains("this._sigWired.has(\"ch0\")"), "child component signal key missing:\n{ts}");
        assert!(ts.contains("this._c0.onSignal(\"closeClicked\""), "transitive child onSignal missing:\n{ts}");
        assert!(ts.contains("this._c0.setSignalDisabled?.(\"closeClicked\", disabled)"), "transitive child disable missing:\n{ts}");
    }

    #[test]
    fn emits_live_slot_factory_with_dynamic_text_and_nested_mounted_target() {
        let src = r##"
public component SkinSurface {
  prop speed: number = 1
}

public component FrameworkDialog {
  prop open: bool = true
}

public component HostView {
  prop caption: string = "Initial"
  prop speed: number = 2

  render div page {
    FrameworkDialog dlg(open: true) {
      insert body {
        div slotBody {
          span lbl {
            text caption
          }
          SkinSurface bg(speed: speed)
        }
      }
    }
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(ts.contains("function _msf_HostView_0_0("), "missing live slot factory for dynamic + nested MountedTarget slot:\n{ts}");
        assert!(ts.contains("const _m0 = mountTarget("), "nested MountedTarget inside projected slot must mount live (not static div placeholder):\n{ts}");
        assert!(ts.contains("if (_m0) _m0.destroy();"), "nested MountedTarget inside projected slot must destroy cleanly:\n{ts}");
        assert!(ts.contains("this._msp0 = createLiveSlotProjector({ \"body\": (p?: Record<string, unknown>) => _msf_HostView_0_0(p, opts) }"), "missing live slot factory wiring:\n{ts}");
    }

    #[test]
    fn forwarded_control_uses_emitted_indices_after_inlined_slots() {
        let out = lower_single(r#"
public component Picker {
  render div picker {
    slot heading
    div { slot children }
    input choice(type: "radio")
  }
}
public component Shell {
  render div {
    Picker picker {
      insert heading { span { text "Models" } }
      span { text "Model" }
    }
  }
}
"#);
        let comp = out.components.iter().find(|comp| comp.name == "Shell").unwrap();
        let mut ctx = CompileCtx {
            local_components: &BTreeSet::new(),
            imported_namespaces: &BTreeSet::new(),
            signal_forwards: &comp.signal_forwards,
            tpl: CompiledTemplate::default(),
        };
        ctx.compile_root(comp);
        let named = |key| &ctx.tpl.named_nodes.iter().find(|n| n.name == key).unwrap().path;
        assert_eq!(named("choice"), &[0, 2]);
        assert_eq!(named("picker"), named("choice"));
    }

    #[test]
    fn skips_inlined_child_slot_anchors_to_prevent_duplicate_slot_keys() {
        let src = r##"
public component Box {
  render div box {
    slot children {
      span { text "default" }
    }
  }
}

public component Shell {
  render div shell {
    Box {
      span { text "one" }
    }
    Box {
      span { text "two" }
    }
    slot body
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(ts.contains("export function createShell"), "missing Shell factory:\n{ts}");
        let shell_block = ts.split("class _H_Shell").nth(1).expect("missing _H_Shell");
        assert_eq!(
            shell_block.matches("\"children\": createSlot(").count(),
            0,
            "inlined filled child slots must not register on parent _H_Shell:\n{shell_block}"
        );
        assert_eq!(
            shell_block.matches("\"body\": createSlot(").count(),
            1,
            "parent open slot must register exactly once:\n{shell_block}"
        );
    }

    #[test]
    fn emits_intrinsic_height_and_slot_gaps_from_pc_styles() {
        let src = r##"
token rowGap = 2px

public component CompactRow {
  render div root {
    style { height: 24px }
    text "row"
  }
}

public component TallRow {
  render div root {
    style { minHeight: 30px }
    text "tall"
  }
}

public component ListPanel {
  render div root {
    div scroller {
      style {
        display: flex
        flexDirection: column
        gap: rowGap
        overflowY: auto
      }
      slot rows
    }
  }
}
"##;
        let out = lower_single(src);
        let ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(
            ts.contains("createCompactRow.intrinsicHeight = 24;"),
            "CompactRow must emit intrinsicHeight = 24:\n{ts}"
        );
        assert!(
            ts.contains("createTallRow.intrinsicHeight = 30;"),
            "TallRow must emit intrinsicHeight = 30:\n{ts}"
        );
        assert!(
            ts.contains("const _sg_ListPanel: Readonly<Record<string, number>> = Object.freeze({ \"rows\": 2 });"),
            "ListPanel must unwrap token fallback gap into slotGaps:\n{ts}"
        );
        assert!(
            ts.contains("createListPanel.slotGaps = _sg_ListPanel;"),
            "ListPanel factory must expose slotGaps:\n{ts}"
        );
    }

    #[test]
    fn boolean_prop_variant_triggers_respect_false_in_react_and_dom() {
        let src = r##"
target html
public type Border = { width: length }
public component PricingCard {
  prop featured: bool = false
  prop optFlag?: bool
  prop border?: Border
  variant isFeatured trigger { featured }
  variant hasOptFlag trigger { optFlag }
  variant hasBorder trigger { border }
  render article card {
    style { color: #ffffff }
    style variant isFeatured { color: #3b82f6 }
    style variant hasOptFlag { color: #10b981 }
    style variant hasBorder { borderWidth: border.width }
  }
}
"##;
        let out = lower_single(src);
        let tsx = crate::css::emit_react_tsx(&out, "pricing.pc.css");
        assert!(
            tsx.contains("const _v_isFeatured = _p_featured;"),
            "non-optional bool trigger must evaluate boolean value, not !== undefined:\n{tsx}"
        );
        assert!(
            tsx.contains("const _v_hasOptFlag = _p_optFlag === true;"),
            "optional bool trigger must compare === true:\n{tsx}"
        );
        assert!(
            tsx.contains("const _v_hasBorder = _p_border !== undefined && _p_border !== null"),
            "optional object trigger must check !== undefined && !== null:\n{tsx}"
        );

        let dom_ts = emit_dom_ts(&out, &DomCodegenOptions::default());
        assert!(
            dom_ts.contains("_lp_featured !== undefined && _lp_featured !== null && _lp_featured !== false"),
            "pc-dom derived variant trigger must exclude false and null:\n{dom_ts}"
        );
    }
}

//! Paperclip <-> Air Rail SRP adapters:
//! - `dotwork ui-manifest <file.pc...>` -> emits canonical `ui.manifest.v1` JSON with pure `ports`
//!   (`prop` | `variant` | `slot` | `signal` — zero DOM `nodes` or `inputs` leaked)
//! - `dotwork rail-scaffold <topology.v1.json>` -> scaffolds starter `.pc` components with typed `signal`s
//! - `dotwork rail-mounts <topology.v1.json>` -> deserializes `topology.v1.json` ONCE into a typed
//!   `TopologyPlan` IR, validates taint sinks up front, and emits compiled target bindings:
//!     - `--target dom` (alias `metal`): fused compiled ES module importing Layer 1 `pc-dom` + `@dotwork/pc-dom`
//!     - `--target react` (alias `web`): typed React `<Comp>Screen` + `useSyncExternalStore` `<Comp>Mount`
//!     - `--target swiftui`: typed SwiftUI `.mounts.swift`
//!
//! Keeps `airail-core` 100% free of Paperclip, React, SwiftUI, and DOM codegen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use paperclip::ast::{ChildNode, ElementNode, VariantKind};
use serde::Deserialize;
use serde_json::json;

use crate::exit;

// ── Typed Binding IR (deserialized ONCE from `topology.v1.json`) ─────────────

#[derive(Debug, Clone, Deserialize)]
struct TopologyPlan {
    schema: String,
    #[serde(default = "default_app_name")]
    name: String,
    #[serde(default)]
    taints: Vec<TaintRule>,
    #[serde(default)]
    mounts: Vec<MountPlan>,
}

fn default_app_name() -> String {
    "app".to_string()
}

#[derive(Debug, Clone, Deserialize)]
struct TaintRule {
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct MountPlan {
    component: String,
    #[serde(default)]
    machines: Vec<String>,
    /// Legacy singular `"machine"` fallback for v0.2 topologies.
    #[serde(default)]
    machine: Option<String>,
    #[serde(default)]
    bindings: Vec<BindingSpec>,
    #[serde(default)]
    signals: Vec<SignalSpec>,
    #[serde(default)]
    each: Vec<EachPlan>,
    #[serde(default)]
    submounts: Vec<SubmountPlan>,
}

impl MountPlan {
    fn effective_machines(&self) -> Vec<String> {
        if !self.machines.is_empty() {
            self.machines.clone()
        } else if let Some(ref m) = self.machine {
            vec![m.clone()]
        } else {
            Vec::new()
        }
    }
}

/// Active context scope for a mount: empty `multi` means single-context (or inherited single-context);
/// non-empty `multi` maps context alias (e.g. `"chat"`) -> full machine path (e.g. `"chat.flow"`).
#[derive(Debug, Clone, Default)]
struct MountCtxScope {
    multi: BTreeMap<String, String>,
}

impl MountCtxScope {
    fn resolve_for_mount(&self, m: &MountPlan) -> Self {
        let ms = m.effective_machines();
        if ms.len() > 1 {
            let mut multi = BTreeMap::new();
            for mp in ms {
                let ctx_name = mp.split('.').next().unwrap_or(mp.as_str()).to_string();
                multi.insert(ctx_name, mp);
            }
            Self { multi }
        } else if ms.len() == 1 {
            Self::default()
        } else {
            self.clone()
        }
    }

    fn is_multi(&self) -> bool {
        !self.multi.is_empty()
    }

    /// Split a view path (`"ui.title"` in single-context, or `"chat.ui.title"` in multi-context)
    /// into `(optional_ctx_name, view_name, field_tail)`.
    fn split_view_path<'a>(&self, path: &'a str) -> (Option<&'a str>, &'a str, Option<&'a str>) {
        if self.is_multi() {
            let mut parts = path.splitn(3, '.');
            let ctx = parts.next().unwrap_or("");
            let view = parts.next().unwrap_or("");
            let tail = parts.next();
            (Some(ctx), view, tail)
        } else {
            let mut parts = path.splitn(2, '.');
            let view = parts.next().unwrap_or("");
            let tail = parts.next();
            (None, view, tail)
        }
    }

    /// Split a fact send (`"save"` in single-context, or `"composer.send"` in multi-context)
    /// into `(optional_ctx_name, fact_name)`.
    fn split_fact<'a>(&self, send: &'a str) -> (Option<&'a str>, &'a str) {
        if self.is_multi() {
            if let Some((ctx, fact)) = send.split_once('.') {
                return (Some(ctx), fact);
            }
        }
        (None, send)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct BindingSpec {
    port: String,
    from: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ArgSpec {
    Positional(String),
    Named {
        name: String,
        kind: String,
        value: serde_json::Value,
    },
}

impl ArgSpec {
    fn field_name(&self) -> String {
        match self {
            ArgSpec::Positional(p) => p.rsplit('.').next().unwrap_or(p).to_string(),
            ArgSpec::Named { name, .. } => name.clone(),
        }
    }

    fn path_ref(&self) -> Option<&str> {
        match self {
            ArgSpec::Positional(p) => Some(p.as_str()),
            ArgSpec::Named { kind, value, .. } if kind == "path" => value.as_str(),
            _ => None,
        }
    }

    fn to_js_view_expr(&self, scope: &MountCtxScope) -> String {
        match self {
            ArgSpec::Positional(p) => direct_view_expr(p, scope),
            ArgSpec::Named { kind, value, .. } => match kind.as_str() {
                "path" => direct_view_expr(value.as_str().unwrap_or(""), scope),
                "str" => js_str(value.as_str().unwrap_or("")),
                "num" => value.to_string(),
                "bool" => if value.as_bool().unwrap_or(false) { "true".into() } else { "false".into() },
                _ => "undefined".into(),
            },
        }
    }

    fn to_js_item_expr(&self, scope: &MountCtxScope) -> String {
        match self {
            ArgSpec::Positional(p) => direct_item_expr(p, scope),
            ArgSpec::Named { kind, value, .. } => match kind.as_str() {
                "path" => direct_item_expr(value.as_str().unwrap_or(""), scope),
                "str" => js_str(value.as_str().unwrap_or("")),
                "num" => value.to_string(),
                "bool" => if value.as_bool().unwrap_or(false) { "true".into() } else { "false".into() },
                _ => "undefined".into(),
            },
        }
    }

    fn to_react_view_expr(&self) -> String {
        match self {
            ArgSpec::Positional(p) => react_view_expr(p),
            ArgSpec::Named { kind, value, .. } => match kind.as_str() {
                "path" => react_view_expr(value.as_str().unwrap_or("")),
                "str" => js_str(value.as_str().unwrap_or("")),
                "num" => value.to_string(),
                "bool" => if value.as_bool().unwrap_or(false) { "true".into() } else { "false".into() },
                _ => "undefined".into(),
            },
        }
    }

    fn to_react_item_expr(&self) -> String {
        match self {
            ArgSpec::Positional(p) => react_item_expr(p),
            ArgSpec::Named { kind, value, .. } => match kind.as_str() {
                "path" => react_item_expr(value.as_str().unwrap_or("")),
                "str" => js_str(value.as_str().unwrap_or("")),
                "num" => value.to_string(),
                "bool" => if value.as_bool().unwrap_or(false) { "true".into() } else { "false".into() },
                _ => "undefined".into(),
            },
        }
    }

    fn to_swift_expr(&self, scope: &MountCtxScope, allow_row: bool) -> String {
        match self {
            ArgSpec::Positional(p) => {
                if allow_row {
                    if let Some(rest) = p.strip_prefix("row.").or_else(|| p.strip_prefix("item.")) {
                        return format!("row.{rest}");
                    }
                }
                swift_view_expr(p, scope)
            }
            ArgSpec::Named { kind, value, .. } => match kind.as_str() {
                "path" => {
                    let p = value.as_str().unwrap_or("");
                    if allow_row {
                        if let Some(rest) = p.strip_prefix("row.").or_else(|| p.strip_prefix("item.")) {
                            return format!("row.{rest}");
                        }
                    }
                    swift_view_expr(p, scope)
                }
                "str" => js_str(value.as_str().unwrap_or("")),
                "num" => value.to_string(),
                "bool" => if value.as_bool().unwrap_or(false) { "true".into() } else { "false".into() },
                _ => "\"\"".into(),
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct SignalSpec {
    signal: String,
    send: String,
    #[serde(default)]
    args: Vec<ArgSpec>,
    #[serde(default = "default_true")]
    auto_disable: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
struct EachPlan {
    port: String,
    from: String,
    key: String,
    #[serde(default)]
    match_field: Option<String>,
    #[serde(default)]
    arms: Vec<EachArmPlan>,
}

#[derive(Debug, Clone, Deserialize)]
struct EachArmPlan {
    #[serde(default)]
    tag: Option<String>,
    target: String,
    #[serde(default)]
    bindings: Vec<BindingSpec>,
    #[serde(default)]
    signals: Vec<SignalSpec>,
}

#[derive(Debug, Clone, Deserialize)]
struct SubmountPlan {
    #[serde(default)]
    port: Option<String>,
    #[serde(default = "default_always")]
    kind: String,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    cases: Vec<SubmountCasePlan>,
}

fn default_always() -> String {
    "always".to_string()
}

#[derive(Debug, Clone, Deserialize)]
struct SubmountCasePlan {
    #[serde(default)]
    tag: Option<String>,
    mount: MountPlan,
}

#[derive(Debug, Default, Deserialize)]
struct MachineManifestLite {
    #[serde(default)]
    machines: BTreeMap<String, MachineStatesLite>,
    #[serde(default)]
    in_facts: Vec<MachineFactLite>,
}

#[derive(Debug, Default, Deserialize)]
struct MachineStatesLite {
    #[serde(default)]
    states: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct MachineFactLite {
    name: String,
    #[serde(default)]
    fields: BTreeMap<String, String>,
}

// ── Shared Paperclip Signal Contract Index ───────────────────────────────────

#[derive(Debug, Clone)]
struct SignalTargetMeta {
    event: String,
    source_id: String,
    params: Vec<String>,
    /// True when the signal originates from a plain HTML element inside this component
    /// (eligible for O(1) list-container DOM delegation); false for `MountedTarget` widgets,
    /// child `.pc` component forwards, or bodyless widgets (routed via `handle.onSignal`).
    is_dom_control: bool,
}

type CompSignalIndex = BTreeMap<String, BTreeMap<String, SignalTargetMeta>>;

fn collect_non_dom_signal_sources(node: &paperclip_html::HtmlNode, out: &mut BTreeSet<String>) {
    match node {
        paperclip_html::HtmlNode::MountedTarget { source_id, children, .. } => {
            out.insert(source_id.clone());
            for ch in children {
                collect_non_dom_signal_sources(ch, out);
            }
        }
        paperclip_html::HtmlNode::Element { source_id, react_instance, children, .. } => {
            if let Some(call) = react_instance {
                if call.external_script.is_none() && call.part_overrides.is_empty() && call.slots.is_empty() {
                    out.insert(source_id.clone());
                }
            }
            for ch in children {
                collect_non_dom_signal_sources(ch, out);
            }
        }
        _ => {}
    }
}

fn build_comp_signal_index(lowered: &paperclip_html::HtmlCssOutput) -> CompSignalIndex {
    let mut index: CompSignalIndex = BTreeMap::new();
    for comp in &lowered.components {
        let mut non_dom_sources = BTreeSet::new();
        collect_non_dom_signal_sources(&comp.root, &mut non_dom_sources);

        let mut decl_params: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in &comp.signals {
            decl_params.insert(
                s.name.clone(),
                s.params.iter().map(|p| p.name.clone()).collect(),
            );
        }

        let mut sig_map: BTreeMap<String, SignalTargetMeta> = BTreeMap::new();
        for (source_id, fwds) in &comp.signal_forwards {
            let is_dom = !non_dom_sources.contains(source_id);
            for fwd in fwds {
                let params = decl_params.get(&fwd.target).cloned().unwrap_or_default();
                let delegatable = is_dom
                    && matches!(
                        fwd.event.as_str(),
                        "press" | "click" | "dblclick" | "doublePress" | "hover" | "pointerenter" | "pointerover" | "input" | "change" | "commit" | "cancel"
                    );
                sig_map
                    .entry(fwd.target.clone())
                    .and_modify(|existing| {
                        if !delegatable {
                            existing.is_dom_control = false;
                        }
                    })
                    .or_insert_with(|| SignalTargetMeta {
                        event: fwd.event.clone(),
                        source_id: source_id.clone(),
                        params,
                        is_dom_control: delegatable,
                    });
            }
        }
        for s in &comp.signals {
            sig_map.entry(s.name.clone()).or_insert_with(|| SignalTargetMeta {
                event: "press".to_string(),
                source_id: format!("sig:{}", s.name),
                params: s.params.iter().map(|p| p.name.clone()).collect(),
                is_dom_control: false,
            });
        }
        index.insert(comp.name.clone(), sig_map);
    }
    index
}

/// Standalone Paperclip Direct-DOM compiler (`dotwork pc-dom <file.pc> [--out <dir>] [--runtime <spec>] [--js]`).
/// Compiles a `.pc` file and its full import graph into zero-React `.pc.dom.ts` (or `.pc.dom.mjs`) + `.pc.css`
/// without requiring `.rail`.
pub(crate) fn run_pc_dom_cli(args: &[String]) -> u8 {
    let mut pc_path: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut runtime_spec = "@dotwork/pc-dom".to_string();
    let mut emit_js = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                out_dir = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            "--runtime" => {
                if let Some(v) = args.get(i + 1) {
                    runtime_spec = v.clone();
                }
                i += 2;
            }
            "--js" | "--mjs" => {
                emit_js = true;
                i += 1;
            }
            other if !other.starts_with("--") => {
                pc_path = Some(other.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(pc_file_str) = pc_path else {
        eprintln!("Usage: dotwork pc-dom <file.pc> [--out <dir>] [--runtime <spec>] [--js]");
        return exit::USAGE;
    };
    let pc_file = Path::new(&pc_file_str);
    let graph = match paperclip::PcGraph::load_fs(pc_file) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("dotwork pc-dom: failed to load '{}': {e}", pc_file.display());
            return exit::COMMAND_ERROR;
        }
    };
    let dest_root = out_dir.unwrap_or_else(|| {
        pc_file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    });
    if let Err(e) = std::fs::create_dir_all(&dest_root) {
        eprintln!("dotwork pc-dom: failed to create '{}': {e}", dest_root.display());
        return exit::COMMAND_ERROR;
    }

    let doc_paths: Vec<&Path> = graph.documents.keys().map(|p| Path::new(p.as_str())).collect();
    let common_root = common_parent_dir(&doc_paths);
    let ext = if emit_js { ".pc.dom.mjs" } else { ".pc.dom.ts" };

    let mut ordered_paths: Vec<String> = graph
        .documents
        .iter()
        .filter(|(k, d)| {
            *k != &graph.entry && matches!(d.effective_target(), "html" | "any")
        })
        .map(|(k, _)| k.clone())
        .collect();
    ordered_paths.push(graph.entry.clone());

    let mut css = String::new();
    let mut emitted_count = 0usize;
    for doc_path in ordered_paths {
        let mut sub_graph = graph.clone();
        sub_graph.entry = doc_path.clone();
        let lowered = match paperclip_html::lower_html_css(&sub_graph) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("dotwork pc-dom: failed to lower '{doc_path}': {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let mod_css = paperclip_html::render_output_css(&lowered);
        if !mod_css.is_empty() {
            if !css.is_empty() {
                css.push('\n');
            }
            css.push_str(&mod_css);
        }
        let p = Path::new(&doc_path);
        let rel = p
            .strip_prefix(&common_root)
            .unwrap_or_else(|_| Path::new(p.file_name().unwrap_or_default()));
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let dom_rel = rel_str
            .strip_suffix(".pc")
            .map(|stem| format!("{stem}{ext}"))
            .unwrap_or_else(|| format!("{rel_str}{ext}"));
        let depth = dom_rel.matches('/').count();
        let opts = paperclip_html::DomCodegenOptions {
            css_import_path: None,
            runtime_import: adjust_relative_spec(&runtime_spec, depth),
            emit_types: !emit_js,
            import_ext: ext.to_string(),
        };
        let code = if emit_js {
            paperclip_html::emit_dom_js(&lowered, &opts)
        } else {
            paperclip_html::emit_dom_ts(&lowered, &opts)
        };
        let dest = dest_root.join(&dom_rel);
        if let Some(parent) = dest.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!("dotwork pc-dom: failed creating '{}': {e}", parent.display());
                return exit::COMMAND_ERROR;
            }
        }
        if let Err(e) = std::fs::write(&dest, code) {
            eprintln!("dotwork pc-dom: failed writing '{}': {e}", dest.display());
            return exit::COMMAND_ERROR;
        }
        emitted_count += 1;
    }

    let entry_stem = pc_file.file_stem().and_then(|s| s.to_str()).unwrap_or("app");
    let css_dest = dest_root.join(format!("{entry_stem}.pc.css"));
    if let Err(e) = std::fs::write(&css_dest, css) {
        eprintln!("dotwork pc-dom: failed writing '{}': {e}", css_dest.display());
        return exit::COMMAND_ERROR;
    }
    println!(
        "dotwork pc-dom: emitted {emitted_count} module(s) + {} to '{}'",
        css_dest.file_name().unwrap_or_default().to_string_lossy(),
        dest_root.display()
    );
    exit::DONE
}

// ── 1. `dotwork ui-manifest` (Pure Canonical `ports` Only) ───────────────────

/// Export canonical `ui.manifest.v1` JSON for one or more `.pc` files (consumed by Air Rail `rail check`).
/// Exposes ONLY the public encapsulated interface (`ports`: `prop` | `variant` | `slot` | `signal`).
pub(crate) fn run_ui_manifest_cli(args: &[String]) -> u8 {
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        eprintln!("Usage: dotwork ui-manifest <file.pc...>");
        return exit::USAGE;
    }

    fn walk_element(
        el: &ElementNode,
        slots: &mut BTreeSet<String>,
        signal_events: &mut BTreeMap<String, String>,
    ) {
        for fwd in &el.signals {
            signal_events
                .entry(fwd.target.clone())
                .or_insert_with(|| fwd.event.clone());
        }
        for child in &el.children {
            match child {
                ChildNode::Element(sub) => walk_element(sub, slots, signal_events),
                ChildNode::Slot { name, children, .. } => {
                    slots.insert(name.clone());
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, signal_events);
                        }
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, signal_events);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }

    let mut components = serde_json::Map::new();
    let mut digest_acc: u64 = 0xcbf29ce484222325;
    let mut seen_files: BTreeSet<String> = BTreeSet::new();
    for path_str in files {
        let graph = match paperclip::PcGraph::load_fs(Path::new(path_str)) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("dotwork ui-manifest: failed to load {path_str}: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        // Process imported documents first, then the entry document so entry components win on any name collision.
        let mut ordered_docs: Vec<(&String, &paperclip::ast::Document)> = graph
            .documents
            .iter()
            .filter(|(k, _)| *k != &graph.entry)
            .map(|(k, d)| (k, d.as_ref()))
            .collect();
        if let Some(entry_doc) = graph.documents.get(&graph.entry) {
            ordered_docs.push((&graph.entry, entry_doc.as_ref()));
        }

        for (doc_path, doc) in ordered_docs {
            let is_entry = doc_path == &graph.entry;
            if seen_files.insert(doc_path.clone()) {
                if let Ok(src) = std::fs::read_to_string(doc_path) {
                    for b in src.as_bytes() {
                        digest_acc ^= *b as u64;
                        digest_acc = digest_acc.wrapping_mul(0x100000001b3);
                    }
                }
            }
            let display_source = if is_entry {
                path_str.as_str()
            } else {
                doc_path.as_str()
            };
            for comp in &doc.components {
                if !is_entry && !comp.is_public {
                    continue;
                }
                let mut ports = serde_json::Map::new();

                for v in &comp.variants {
                    match &v.kind {
                        VariantKind::Boolean { name, .. } => {
                            ports.insert(
                                name.clone(),
                                json!({ "kind": "variant", "states": ["false", "true"] }),
                            );
                        }
                        VariantKind::Exclusive { group, states, .. } => {
                            ports.insert(
                                group.clone(),
                                json!({ "kind": "variant", "states": states }),
                            );
                        }
                    }
                }
                for (_, p) in comp.all_props() {
                    ports
                        .entry(p.name.clone())
                        .or_insert_with(|| json!({ "kind": "prop" }));
                }

                let mut slots = BTreeSet::new();
                let mut signal_events = BTreeMap::new();
                if let Some(root) = &comp.render {
                    walk_element(root, &mut slots, &mut signal_events);
                }
                for s in slots {
                    ports.entry(s).or_insert_with(|| json!({ "kind": "slot" }));
                }
                for sig in &comp.signals {
                    let mut params_obj = serde_json::Map::new();
                    let mut param_order: Vec<String> = Vec::with_capacity(sig.params.len());
                    for p in &sig.params {
                        let ty_str = p
                            .type_expr
                            .as_ref()
                            .map(|t| t.format_inline())
                            .unwrap_or_else(|| "any".to_string());
                        params_obj.insert(p.name.clone(), json!(ty_str));
                        param_order.push(p.name.clone());
                    }
                    let ev = signal_events
                        .get(&sig.name)
                        .cloned()
                        .unwrap_or_else(|| "press".to_string());
                    ports.insert(
                        sig.name.clone(),
                        json!({
                            "kind": "signal",
                            "event": ev,
                            "params": params_obj,
                            "param_order": param_order,
                            "required": true,
                        }),
                    );
                }

                components.insert(
                    comp.name.clone(),
                    json!({
                        "public": comp.is_public,
                        "source": display_source,
                        "ports": ports,
                    }),
                );
            }
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "ui.manifest.v1",
            "producer": "dotwork",
            "source_digest": format!("fnv1a64:{digest_acc:016x}"),
            "components": components,
        }))
        .unwrap_or_default()
    );
    exit::DONE
}

// ── 2. `dotwork rail-scaffold` (Typed Plan -> Encapsulated `.pc` Signals) ────

/// Paperclip adapter for Air Rail: ingests `topology.v1.json` (+ optional `machine.manifest.v1.json`)
/// and deterministically emits a tokenized, lint-clean `.pc` component skeleton with typed `signal`s.
pub(crate) fn run_rail_scaffold_cli(args: &[String]) -> u8 {
    let mut topo_path: Option<String> = None;
    let mut machine_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--machine" => {
                machine_path = args.get(i + 1).cloned();
                i += 2;
            }
            "--out" => {
                out_path = args.get(i + 1).cloned();
                i += 2;
            }
            other if !other.starts_with("--") => {
                topo_path = Some(other.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(tp) = topo_path else {
        eprintln!("Usage: dotwork rail-scaffold <topology.v1.json> [--machine <machine.manifest.v1.json>] [--out <file.pc>]");
        return exit::USAGE;
    };
    let plan = match load_topology_plan(&tp, "rail-scaffold") {
        Ok(p) => p,
        Err(code) => return code,
    };
    let mach: MachineManifestLite = machine_path
        .and_then(|mp| std::fs::read_to_string(mp).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut state_list: Vec<String> = Vec::new();
    if let Some(first) = mach.machines.values().next() {
        for st in &first.states {
            let top = st.split('.').next().unwrap_or(st).to_string();
            if !state_list.contains(&top) {
                state_list.push(top);
            }
        }
    }
    if state_list.is_empty() {
        state_list = vec!["idle".into(), "active".into()];
    }

    let fact_fields: BTreeMap<String, BTreeMap<String, String>> = mach
        .in_facts
        .into_iter()
        .map(|f| (f.name, f.fields))
        .collect();

    let mut pc = String::new();
    pc.push_str("target html\n\n");
    pc.push_str("// Auto-scaffolded by `dotwork rail-scaffold` from Air Rail topology.v1.json\n");
    pc.push_str("public token bgSurface = #0f1115\n");
    pc.push_str("public token bgCard = #171a21\n");
    pc.push_str("public token borderSubtle = #282e3a\n");
    pc.push_str("public token inkPrimary = #f3f5f8\n");
    pc.push_str("public token inkMuted = #9aa4b2\n");
    pc.push_str("public token accent = #3b82f6\n");
    pc.push_str("public token danger = #ef4444\n");
    pc.push_str("public token space2 = 8px\n");
    pc.push_str("public token space3 = 12px\n");
    pc.push_str("public token space4 = 16px\n");
    pc.push_str("public token radiusMd = 8px\n\n");

    let mut emitted = BTreeSet::new();
    for m in &plan.mounts {
        scaffold_mount_recursive(m, &state_list, &fact_fields, &mut emitted, &mut pc);
    }

    if let Some(out) = out_path {
        if let Err(e) = std::fs::write(&out, &pc) {
            eprintln!("dotwork rail-scaffold: failed to write {out}: {e}");
            return exit::COMMAND_ERROR;
        }
        println!("dotwork rail-scaffold: wrote {out}");
    } else {
        print!("{pc}");
    }
    exit::DONE
}

fn infer_signal_is_input(
    sig: &SignalSpec,
    fact_fields: &BTreeMap<String, BTreeMap<String, String>>,
) -> bool {
    if let Some(fields) = fact_fields.get(&sig.send) {
        if fields.contains_key("value") {
            return true;
        }
    }
    let lower = sig.signal.to_ascii_lowercase();
    lower.contains("changed") || lower.contains("input") || lower.contains("edited")
}

fn scaffold_mount_recursive(
    m: &MountPlan,
    state_list: &[String],
    fact_fields: &BTreeMap<String, BTreeMap<String, String>>,
    emitted: &mut BTreeSet<String>,
    pc: &mut String,
) {
    for e in &m.each {
        for arm in &e.arms {
            if emitted.insert(arm.target.clone()) {
                pc.push_str(&format!("public component {} {{\n", arm.target));
                for b in &arm.bindings {
                    pc.push_str(&format!("  prop {}: string = \"\"\n", b.port));
                }
                for s in &arm.signals {
                    if infer_signal_is_input(s, fact_fields) {
                        pc.push_str(&format!("  signal {}(value: string)\n", s.signal));
                    } else {
                        pc.push_str(&format!("  signal {}\n", s.signal));
                    }
                }
                pc.push_str("  render div rowRoot {\n");
                pc.push_str("    style {\n      display: flex\n      alignItems: center\n      justifyContent: space-between\n      gap: space3\n      padding: space3\n      background: bgCard\n      borderRadius: radiusMd\n      color: inkPrimary\n    }\n");
                for b in &arm.bindings {
                    pc.push_str(&format!("    span {{ text {} }}\n", b.port));
                }
                for s in &arm.signals {
                    if infer_signal_is_input(s, fact_fields) {
                        pc.push_str(&format!(
                            "    input (type: \"text\", placeholder: \"{}\") {{\n      on commit -> {}\n      style {{ minHeight: 36px; padding: space2; background: bgSurface; color: inkPrimary; borderRadius: radiusMd }}\n    }}\n",
                            s.signal, s.signal
                        ));
                    } else {
                        pc.push_str(&format!(
                            "    button (type: \"button\") {{\n      on press -> {}\n      style {{ minHeight: 36px; padding: space2; background: accent; color: inkPrimary; borderRadius: radiusMd }}\n      text \"{}\"\n    }}\n",
                            s.signal, s.signal
                        ));
                    }
                }
                pc.push_str("  }\n}\n\n");
            }
        }
    }

    for sub in &m.submounts {
        for c in &sub.cases {
            scaffold_mount_recursive(&c.mount, state_list, fact_fields, emitted, pc);
        }
    }

    if !emitted.insert(m.component.clone()) {
        return;
    }

    let mut input_sigs: Vec<&SignalSpec> = Vec::new();
    let mut button_sigs: Vec<&SignalSpec> = Vec::new();
    for s in &m.signals {
        if infer_signal_is_input(s, fact_fields) {
            input_sigs.push(s);
        } else {
            button_sigs.push(s);
        }
    }

    pc.push_str(&format!("public component {} {{\n", m.component));
    let mut text_props = Vec::new();
    for b in &m.bindings {
        if b.port == "phase" || b.port == "state" || b.port == "mode" {
            pc.push_str(&format!("  variant {} = {}\n", b.port, state_list.join(" | ")));
        } else if b.port.starts_with("is") || b.port.starts_with("over") || b.port.starts_with("has") {
            pc.push_str(&format!("  variant {}\n", b.port));
        } else {
            pc.push_str(&format!("  prop {}: string = \"\"\n", b.port));
            text_props.push(b.port.clone());
        }
    }
    for s in &input_sigs {
        pc.push_str(&format!("  signal {}(value: string)\n", s.signal));
    }
    for s in &button_sigs {
        pc.push_str(&format!("  signal {}\n", s.signal));
    }

    // Match input signals to a corresponding value prop (e.g. `queryChanged` -> `query`) when available
    let mut input_value_props: BTreeMap<&str, String> = BTreeMap::new();
    let mut used_as_input_val: BTreeSet<String> = BTreeSet::new();
    for s in &input_sigs {
        let sl = s.signal.to_ascii_lowercase();
        if let Some(tp) = text_props.iter().find(|p| {
            let pl = p.to_ascii_lowercase();
            sl.starts_with(&pl) || pl.contains("query") && sl.contains("query")
        }) {
            input_value_props.insert(s.signal.as_str(), tp.clone());
            used_as_input_val.insert(tp.clone());
        }
    }

    pc.push_str("\n  render div root {\n");
    pc.push_str("    style {\n      display: flex\n      flexDirection: column\n      gap: space4\n      padding: space4\n      background: bgSurface\n      color: inkPrimary\n    }\n");
    for tp in &text_props {
        if used_as_input_val.contains(tp) {
            continue;
        }
        pc.push_str(&format!(
            "    div {tp}Wrap {{\n      style {{ display: flex; padding: space2; background: bgCard; borderRadius: radiusMd }}\n      text {tp}\n    }}\n"
        ));
    }
    for s in &input_sigs {
        let val_attr = input_value_props
            .get(s.signal.as_str())
            .map(|p| format!(", value: {p}"))
            .unwrap_or_default();
        pc.push_str(&format!(
            "    input (type: \"text\", placeholder: \"{}\"{val_attr}) {{\n      on input -> {}\n      style {{ minHeight: 44px; padding: space2; background: bgCard; color: inkPrimary; borderRadius: radiusMd }}\n    }}\n",
            s.signal, s.signal
        ));
    }
    if !button_sigs.is_empty() {
        pc.push_str("    div actionBar {\n      style { display: flex; flexWrap: wrap; gap: space2 }\n");
        for s in &button_sigs {
            pc.push_str(&format!(
                "      button (type: \"button\") {{\n        on press -> {}\n        style {{ minHeight: 44px; padding: space2 space3; background: accent; color: inkPrimary; borderRadius: radiusMd }}\n        text \"{}\"\n      }}\n",
                s.signal, s.signal
            ));
        }
        pc.push_str("    }\n");
    }
    for e in &m.each {
        pc.push_str(&format!("    slot {} {{\n      text \"Empty\"\n    }}\n", e.port));
    }
    for sub in &m.submounts {
        if let Some(ref p) = sub.port {
            pc.push_str(&format!("    slot {p} {{\n      text \"\"\n    }}\n"));
        }
    }
    pc.push_str("  }\n}\n\n");
}

// ── 3. `dotwork rail-mounts` (Typed Plan -> DOM / React / SwiftUI) ───────────

fn load_topology_plan(tp: &str, cmd: &str) -> Result<TopologyPlan, u8> {
    let raw = std::fs::read_to_string(tp).map_err(|e| {
        eprintln!("dotwork {cmd}: failed to read {tp}: {e}");
        exit::COMMAND_ERROR
    })?;
    let plan: TopologyPlan = serde_json::from_str(&raw).map_err(|e| {
        eprintln!("dotwork {cmd}: invalid topology.v1.json in {tp}: {e}");
        exit::COMMAND_ERROR
    })?;
    if plan.schema != "topology.v1" {
        eprintln!("dotwork {cmd}: expected schema \"topology.v1\" in {tp}");
        return Err(exit::COMMAND_ERROR);
    }
    Ok(plan)
}

/// Paperclip mount adapter for Air Rail: ingests `topology.v1.json` (+ `.pc` for Direct-DOM)
/// and emits compiled Direct-DOM (`--target dom|metal`), typed React (`--target web`),
/// and/or typed SwiftUI (`--target swiftui`) bindings from ONE typed `TopologyPlan` IR.
pub(crate) fn run_rail_mounts_cli(args: &[String]) -> u8 {
    let mut topo_path: Option<String> = None;
    let mut pc_path: Option<String> = None;
    let mut out_dir = PathBuf::from(".");
    let mut target = "all".to_string();
    let mut runtime_spec = "@dotwork/pc-dom".to_string();
    let mut external_css = false;
    let mut token_prefix: Option<String> = None;
    let mut pc_dom_import: Option<String> = None;
    let mut css_import: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                if let Some(v) = args.get(i + 1) {
                    out_dir = PathBuf::from(v);
                }
                i += 2;
            }
            "--target" => {
                if let Some(v) = args.get(i + 1) {
                    target = v.clone();
                }
                i += 2;
            }
            "--pc" => {
                pc_path = args.get(i + 1).cloned();
                i += 2;
            }
            "--runtime" => {
                if let Some(v) = args.get(i + 1) {
                    runtime_spec = v.clone();
                }
                i += 2;
            }
            "--token-prefix" => {
                if let Some(v) = args.get(i + 1) {
                    token_prefix = Some(v.clone());
                }
                i += 2;
            }
            "--external-css" => {
                external_css = true;
                i += 1;
            }
            "--pc-dom-import" => {
                if let Some(v) = args.get(i + 1) {
                    pc_dom_import = Some(v.clone());
                }
                i += 2;
            }
            "--css-import" => {
                if let Some(v) = args.get(i + 1) {
                    css_import = Some(v.clone());
                }
                i += 2;
            }
            other if !other.starts_with("--") => {
                topo_path = Some(other.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(tp) = topo_path else {
        eprintln!("Usage: dotwork rail-mounts <topology.v1.json> [--pc <app.pc>] [--runtime <spec>] --out <dir> [--target dom|react|web|swiftui|all]");
        return exit::USAGE;
    };
    let plan = match load_topology_plan(&tp, "rail-mounts") {
        Ok(p) => p,
        Err(code) => return code,
    };

    // Validate taint sinks ONCE across ALL targets BEFORE creating or writing any output file!
    let taints: BTreeSet<String> = plan
        .taints
        .iter()
        .flat_map(|t| t.paths.iter().cloned())
        .collect();
    for m in &plan.mounts {
        if let Err(code) = check_tainted_raw_html_sinks(m, &taints) {
            return code;
        }
    }

    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        eprintln!(
            "dotwork rail-mounts: failed to create '{}': {e}",
            out_dir.display()
        );
        return exit::COMMAND_ERROR;
    }

    // Lower `.pc` (including every imported `.pc` module in the graph!) once upfront so
    // Direct-DOM, React, and SwiftUI share the exact same canonical signal contract index (`CompSignalIndex`).
    let lowered_graph_opt = if let Some(ref pc_file_str) = pc_path {
        let pc_file = Path::new(pc_file_str);
        let graph = match paperclip::PcGraph::load_fs(pc_file) {
            Ok(g) => g,
            Err(e) => {
                eprintln!(
                    "dotwork rail-mounts: failed to load '{}': {e}",
                    pc_file.display()
                );
                return exit::COMMAND_ERROR;
            }
        };
        let mut lowered_modules: Vec<(String, paperclip_html::HtmlCssOutput)> = Vec::new();
        // Lower imported HTML/any dependencies first (skip non-HTML engine targets like `dotwork/skin`),
        // then the entry document.
        let mut ordered_paths: Vec<String> = graph
            .documents
            .iter()
            .filter(|(k, d)| {
                *k != &graph.entry && matches!(d.effective_target(), "html" | "any")
            })
            .map(|(k, _)| k.clone())
            .collect();
        ordered_paths.push(graph.entry.clone());
        let lower_opts = paperclip_html::HtmlLowerOptions {
            token_prefix: token_prefix.as_deref(),
            emit_imported_tokens: false,
            emit_imported_component_css: false,
            ..Default::default()
        };
        for doc_path in ordered_paths {
            let mut sub_graph = graph.clone();
            sub_graph.entry = doc_path.clone();
            match paperclip_html::lower_html_css_with_options(&sub_graph, &lower_opts) {
                Ok(l) => lowered_modules.push((doc_path, l)),
                Err(e) => {
                    eprintln!("dotwork rail-mounts: failed to lower '{doc_path}': {e}");
                    return exit::COMMAND_ERROR;
                }
            }
        }
        Some((graph.entry, lowered_modules))
    } else {
        None
    };
    let mut comp_sigs = CompSignalIndex::new();
    if let Some((_, ref modules)) = lowered_graph_opt {
        for (_, l) in modules {
            for (cname, smap) in build_comp_signal_index(l) {
                comp_sigs.insert(cname, smap);
            }
        }
    }

    if target == "all" || target == "web" || target == "react" {
        if let Err(code) = emit_react_mounts_file(&plan.name, &plan.mounts, &comp_sigs, &out_dir) {
            return code;
        }
    }
    if target == "all" || target == "swiftui" {
        if let Err(code) = emit_swiftui_mounts_file(&plan.name, &plan.mounts, &comp_sigs, &out_dir) {
            return code;
        }
    }
    if target == "dom" || target == "metal" || (target == "all" && pc_path.is_some()) {
        let (Some(pc_file), Some((entry_path, modules))) = (pc_path.as_deref(), lowered_graph_opt.as_ref()) else {
            eprintln!("dotwork rail-mounts --target {target}: requires `--pc <app.pc>`");
            return exit::USAGE;
        };
        if let Err(code) = emit_compiled_dom_mounts(
            &plan.name,
            &plan.mounts,
            Path::new(pc_file),
            entry_path,
            modules,
            &comp_sigs,
            &runtime_spec,
            external_css || css_import.is_some(),
            pc_dom_import.as_deref(),
            css_import.as_deref(),
            &out_dir,
        ) {
            return code;
        }
    }

    println!(
        "dotwork rail-mounts: wrote bindings for '{}' to '{}'",
        plan.name,
        out_dir.display()
    );
    exit::DONE
}

// ── Shared Pure Helpers ──────────────────────────────────────────────────────

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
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
    if out.is_empty() { "_".to_string() } else { out }
}

fn view_var_ident(ctx_opt: Option<&str>, view: &str) -> String {
    match ctx_opt {
        Some(c) => format!("_v_{}__{}", sanitize_ident(c), sanitize_ident(view)),
        None => format!("_v_{}", sanitize_ident(view)),
    }
}

fn ctx_var_ident(ctx_opt: Option<&str>) -> String {
    match ctx_opt {
        Some(c) => format!("_ctx_{}", sanitize_ident(c)),
        None => "ctx".to_string(),
    }
}

fn direct_view_expr(path: &str, scope: &MountCtxScope) -> String {
    let (ctx_opt, view, tail) = scope.split_view_path(path);
    if view.is_empty() {
        return "undefined".to_string();
    }
    let mut expr = view_var_ident(ctx_opt, view);
    if let Some(rest) = tail {
        for seg in rest.split('.') {
            expr.push_str("?.");
            expr.push_str(seg);
        }
    }
    expr
}

fn direct_item_expr(path: &str, scope: &MountCtxScope) -> String {
    if let Some(rest) = path.strip_prefix("row.").or_else(|| path.strip_prefix("item.")) {
        format!("row?.{rest}")
    } else {
        direct_view_expr(path, scope)
    }
}

fn collect_direct_view_keys(m: &MountPlan, scope: &MountCtxScope) -> BTreeSet<(Option<String>, String)> {
    let mut views = BTreeSet::new();
    let mut add_path = |p: &str| {
        if !p.starts_with("row.") && !p.starts_with("item.") {
            let (ctx_opt, vn, _) = scope.split_view_path(p);
            if !vn.is_empty() {
                views.insert((ctx_opt.map(String::from), vn.to_string()));
            }
        }
    };
    for b in &m.bindings {
        add_path(&b.from);
    }
    for s in &m.signals {
        for a in &s.args {
            if let Some(p) = a.path_ref() {
                add_path(p);
            }
        }
    }
    for e in &m.each {
        add_path(&e.from);
        for arm in &e.arms {
            for b in &arm.bindings {
                add_path(&b.from);
            }
        }
    }
    for sub in &m.submounts {
        if let Some(ref f) = sub.from {
            add_path(f);
        }
    }
    views
}

fn adjust_relative_spec(spec: &str, depth: usize) -> String {
    if depth == 0 {
        return spec.to_string();
    }
    if let Some(rest) = spec.strip_prefix("./") {
        format!("{}{rest}", "../".repeat(depth))
    } else if spec.starts_with("../") {
        format!("{}{spec}", "../".repeat(depth))
    } else {
        spec.to_string()
    }
}

fn collect_subtree_view_keys(
    m: &MountPlan,
    parent_scope: &MountCtxScope,
    out: &mut BTreeSet<(Option<String>, String)>,
) {
    let scope = parent_scope.resolve_for_mount(m);
    for vk in collect_direct_view_keys(m, &scope) {
        out.insert(vk);
    }
    for sub in &m.submounts {
        for c in &sub.cases {
            // Stop at submounts that declare their own `to <source>` context boundary!
            if c.mount.effective_machines().is_empty() {
                collect_subtree_view_keys(&c.mount, &scope, out);
            }
        }
    }
}

fn common_parent_dir(paths: &[&Path]) -> PathBuf {
    let Some(first) = paths.first().and_then(|p| p.parent()) else {
        return PathBuf::new();
    };
    let mut common: Vec<_> = first.components().collect();
    for p in paths.iter().skip(1) {
        let comps: Vec<_> = p.parent().map(|d| d.components().collect()).unwrap_or_default();
        let shared = common
            .iter()
            .zip(comps.iter())
            .take_while(|(a, b)| a == b)
            .count();
        common.truncate(shared);
    }
    common.into_iter().collect()
}

fn is_url_like_port(port: &str) -> bool {
    let p = port.to_ascii_lowercase();
    p == "href" || p == "src" || p.ends_with("url") || p.ends_with("href") || p.ends_with("link")
}

fn is_raw_html_port(port: &str) -> bool {
    matches!(
        port.to_ascii_lowercase().as_str(),
        "innerhtml" | "outerhtml" | "srcdoc" | "dangerouslysetinnerhtml"
    )
}

fn is_path_tainted(path: &str, taints: &BTreeSet<String>) -> bool {
    let leaf = path.rsplit('.').next().unwrap_or(path);
    taints.iter().any(|t| {
        let t_leaf = t.rsplit('.').next().unwrap_or(t);
        t == path || t_leaf == leaf
    })
}

fn check_tainted_raw_html_sinks(m: &MountPlan, taints: &BTreeSet<String>) -> Result<(), u8> {
    for b in &m.bindings {
        if is_raw_html_port(&b.port) && is_path_tainted(&b.from, taints) {
            eprintln!(
                "dotwork rail-mounts: tainted path '{}' cannot bind to raw HTML sink port '{}'",
                b.from, b.port
            );
            return Err(exit::COMMAND_ERROR);
        }
    }
    for e in &m.each {
        for arm in &e.arms {
            for b in &arm.bindings {
                if is_raw_html_port(&b.port) && is_path_tainted(&b.from, taints) {
                    eprintln!(
                        "dotwork rail-mounts: tainted path '{}' cannot bind to raw HTML sink port '{}'",
                        b.from, b.port
                    );
                    return Err(exit::COMMAND_ERROR);
                }
            }
        }
    }
    for sub in &m.submounts {
        for c in &sub.cases {
            check_tainted_raw_html_sinks(&c.mount, taints)?;
        }
    }
    Ok(())
}

fn collect_each_row_components(m: &MountPlan, out: &mut BTreeSet<String>) {
    for e in &m.each {
        for a in &e.arms {
            out.insert(a.target.clone());
        }
    }
    for s in &m.submounts {
        for c in &s.cases {
            collect_each_row_components(&c.mount, out);
        }
    }
}

fn collect_mount_components(m: &MountPlan, out: &mut BTreeSet<String>) {
    out.insert(m.component.clone());
    for e in &m.each {
        for arm in &e.arms {
            out.insert(arm.target.clone());
        }
    }
    for sub in &m.submounts {
        for c in &sub.cases {
            collect_mount_components(&c.mount, out);
        }
    }
}

// ── Backend 1: Compiled Fused Direct-DOM (`--target dom|metal`) ──────────────

#[allow(clippy::too_many_arguments)]
fn emit_compiled_dom_mounts(
    rail_name: &str,
    mounts: &[MountPlan],
    pc_file: &Path,
    entry_path: &str,
    modules: &[(String, paperclip_html::HtmlCssOutput)],
    comp_sigs: &CompSignalIndex,
    runtime_spec: &str,
    external_css: bool,
    pc_dom_import: Option<&str>,
    css_import: Option<&str>,
    out_dir: &Path,
) -> Result<(), u8> {
    let mut row_comps = BTreeSet::new();
    for m in mounts {
        collect_each_row_components(m, &mut row_comps);
    }

    let doc_paths: Vec<&Path> = modules.iter().map(|(p, _)| Path::new(p.as_str())).collect();
    let common_root = common_parent_dir(&doc_paths);

    let mut css = String::new();
    let mut comp_setters: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut comp_to_dom_spec: BTreeMap<String, String> = BTreeMap::new();

    for (doc_path, lowered) in modules {
        let is_entry = doc_path == entry_path;
        if !external_css {
            let mod_css = paperclip_html::render_output_css(lowered);
            if !mod_css.is_empty() {
                if !css.is_empty() {
                    css.push('\n');
                }
                css.push_str(&mod_css);
            }
            for comp in &lowered.components {
                if row_comps.contains(&comp.name) && !comp.root_class.is_empty() {
                    css.push_str(&format!("\n.{} {{ contain: layout style; }}\n", comp.root_class));
                }
            }
        }
        for comp in &lowered.components {
            comp_setters.insert(comp.name.clone(), paperclip_html::dom_direct_setters(lowered, comp));
        }

        if let Some(shared_spec) = pc_dom_import {
            if is_entry {
                for comp in &lowered.components {
                    comp_to_dom_spec.insert(comp.name.clone(), shared_spec.to_string());
                }
            }
            continue;
        }

        let p = Path::new(doc_path.as_str());
        let rel = p
            .strip_prefix(&common_root)
            .unwrap_or_else(|_| Path::new(p.file_name().unwrap_or_default()));
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let dom_rel = rel_str
            .strip_suffix(".pc")
            .map(|stem| format!("{stem}.pc.dom.mjs"))
            .unwrap_or_else(|| format!("{rel_str}.dom.mjs"));
        let subdir_depth = dom_rel.matches('/').count();
        let dom_opts = paperclip_html::DomCodegenOptions {
            css_import_path: None,
            runtime_import: adjust_relative_spec(runtime_spec, subdir_depth),
            emit_types: false,
            import_ext: ".pc.dom.mjs".to_string(),
        };
        let dom_dest = out_dir.join(&dom_rel);
        if let Some(parent) = dom_dest.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "dotwork rail-mounts: failed creating '{}': {e}",
                    parent.display()
                );
                return Err(exit::COMMAND_ERROR);
            }
        }
        let dom_js = paperclip_html::emit_dom_js(lowered, &dom_opts);
        std::fs::write(&dom_dest, dom_js).map_err(|e| {
            eprintln!("dotwork rail-mounts: failed writing {}: {e}", dom_dest.display());
            exit::COMMAND_ERROR
        })?;
        let import_spec = format!("./{dom_rel}");
        for comp in &lowered.components {
            if is_entry || comp.is_public {
                comp_to_dom_spec.insert(comp.name.clone(), import_spec.clone());
            }
        }
    }

    if pc_dom_import.is_none() {
        let pc_stem = pc_file.file_stem().and_then(|s| s.to_str()).unwrap_or(rail_name);
        let css_filename = format!("{pc_stem}.pc.css");
        std::fs::write(out_dir.join(&css_filename), &css).map_err(|e| {
            eprintln!("dotwork rail-mounts: failed writing {css_filename}: {e}");
            exit::COMMAND_ERROR
        })?;
    }

    let mut used_comps = BTreeSet::new();
    for m in mounts {
        collect_mount_components(m, &mut used_comps);
    }
    let mut imports_by_spec: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in &used_comps {
        if let Some(spec) = comp_to_dom_spec.get(c) {
            imports_by_spec
                .entry(spec.clone())
                .or_default()
                .push(format!("create{c}"));
        }
    }

    let mut mjs = String::with_capacity(4096);
    mjs.push_str("// Auto-generated by `dotwork rail-mounts --target dom` (Paperclip Direct-DOM v0.2).\n");
    mjs.push_str("// Compiled fused Direct-DOM wiring: ZERO React, ZERO VDOM, ZERO DOM selector lookups, ZERO JSON interpreter.\n\n");
    if let Some(css_spec) = css_import {
        mjs.push_str(&format!("import {};\n", js_str(css_spec)));
    }
    mjs.push_str(&format!(
        "import {{ createScheduler, faultBoundary, focusAutofocus, reconcileKeyed, reconcileVirtual, safeUrl, unmountWithExit }} from {};\n",
        js_str(runtime_spec)
    ));
    for (spec, factories) in imports_by_spec {
        mjs.push_str(&format!(
            "import {{ {} }} from {};\n",
            factories.join(", "),
            js_str(&spec)
        ));
    }
    mjs.push('\n');
    mjs.push_str(&format!("export const RAIL_NAME = {};\n", js_str(rail_name)));
    if external_css {
        mjs.push_str("export const METAL_CSS = \"\";\nfunction _injectCss() {}\n\n");
    } else {
        mjs.push_str(&format!("export const METAL_CSS = {};\n\n", js_str(&css)));
        mjs.push_str(
            "function _injectCss(rootEl) {\n\
             \x20 const doc = rootEl?.ownerDocument ?? document;\n\
             \x20 const rootNode = typeof rootEl?.getRootNode === \"function\" ? rootEl.getRootNode() : doc;\n\
             \x20 const target = rootNode && rootNode.host ? rootNode : doc.head;\n\
             \x20 if (!target) return;\n\
             \x20 const id = \"pc-dom-css-\" + RAIL_NAME;\n\
             \x20 for (let c = target.firstChild; c; c = c.nextSibling) {\n\
             \x20   if (c.nodeType === 1 && c.getAttribute(\"data-pc-dom\") === id) return;\n\
             \x20 }\n\
             \x20 const st = doc.createElement(\"style\");\n\
             \x20 st.setAttribute(\"data-pc-dom\", id);\n\
             \x20 st.textContent = METAL_CSS;\n\
             \x20 target.appendChild(st);\n\
             }\n\n",
        );
    }

    mjs.push_str(
        "function _resolveCtx(ctxMap, machinePath, fallback) {\n\
         \x20 if (!machinePath) return fallback;\n\
         \x20 if (!ctxMap) return fallback;\n\
         \x20 if (ctxMap.in || typeof ctxMap.dispatch === \"function\" || typeof ctxMap.send === \"function\") return ctxMap;\n\
         \x20 const ctxName = machinePath.split(\".\")[0];\n\
         \x20 return ctxMap[machinePath] ?? ctxMap[ctxName] ?? fallback;\n\
         }\n\n\
         function _readView(ctx, name) {\n\
         \x20 if (!ctx) return undefined;\n\
         \x20 if (ctx.views && typeof ctx.views[name] === \"function\") return ctx.views[name]();\n\
         \x20 if (typeof ctx.evalView === \"function\") return ctx.evalView(name);\n\
         \x20 if (typeof ctx.getView === \"function\") return ctx.getView(name);\n\
         \x20 if (typeof ctx.view === \"function\") return ctx.view(name);\n\
         \x20 return ctx[name];\n\
         }\n\n\
         function _subView(ctx, name, cb) {\n\
         \x20 if (!ctx) return () => {};\n\
         \x20 if (typeof ctx.subscribeView === \"function\") return ctx.subscribeView(name, cb);\n\
         \x20 if (typeof ctx.subscribe === \"function\") return ctx.subscribe(cb);\n\
         \x20 return () => {};\n\
         }\n\n\
         function _dispatch(ctx, fact, payload) {\n\
         \x20 if (!ctx) return;\n\
         \x20 const p = payload && typeof payload === \"object\" ? payload : (payload !== undefined ? { value: payload } : {});\n\
         \x20 const inObj = ctx.in as Readonly<Record<string, unknown>> | undefined;\n\
         \x20 if (inObj && typeof inObj[fact] === \"function\") { (inObj[fact] as (payload: Record<string, unknown>) => void)(p); return; }\n\
         \x20 if (typeof ctx.dispatch === \"function\") { ctx.dispatch(fact, p); return; }\n\
         \x20 if (typeof ctx.send === \"function\") { ctx.send(fact, p); }\n\
         }\n\n\
         function _tagOf(v) {\n\
         \x20 return v && typeof v === \"object\" && \"kind\" in v ? String(v.kind) : String(v ?? \"\");\n\
         }\n\n",
    );

    let mut fn_counter = 0usize;
    let mut root_fns = Vec::new();
    let root_scope = MountCtxScope::default();
    for m in mounts {
        let fn_name = emit_compiled_mount_fn(
            m,
            &root_scope,
            &comp_setters,
            comp_sigs,
            &mut fn_counter,
            &mut mjs,
        );
        root_fns.push((m.component.clone(), fn_name));
    }

    for (comp, fn_name) in &root_fns {
        mjs.push_str(&format!(
            "export function mount{comp}(rootEl, ctxOrMap, opts) {{\n\
             \x20 if (!opts || opts.injectCss !== false) _injectCss(rootEl);\n\
             \x20 const scheduler = opts?.scheduler ?? createScheduler();\n\
             \x20 const handle = {fn_name}(ctxOrMap, null, scheduler, 0, opts);\n\
             \x20 rootEl.appendChild(handle.root);\n\
             \x20 focusAutofocus(handle.root);\n\
             \x20 return {{\n\
             \x20   root: handle.root,\n\
             \x20   nodes: handle.nodes,\n\
             \x20   flushSync: scheduler.flushSync,\n\
             \x20   destroy() {{ handle.destroy(); }},\n\
             \x20 }};\n\
             }}\n\n"
        ));
    }

    mjs.push_str(
        "export function mountApp(rootEl, ctxOrMap, opts) {\n\
         \x20 if (!opts || opts.injectCss !== false) _injectCss(rootEl);\n\
         \x20 const scheduler = opts?.scheduler ?? createScheduler();\n\
         \x20 const handles = [];\n",
    );
    for (_, fn_name) in &root_fns {
        mjs.push_str(&format!(
            "  {{\n\
             \x20   const _h = {fn_name}(ctxOrMap, null, scheduler, 0, opts);\n\
             \x20   rootEl.appendChild(_h.root);\n\
             \x20   focusAutofocus(_h.root);\n\
             \x20   handles.push(_h);\n\
             \x20 }}\n"
        ));
    }
    mjs.push_str(
        "  return {\n\
         \x20   root: handles[0]?.root ?? null,\n\
         \x20   nodes: handles[0]?.nodes ?? {},\n\
         \x20   handles,\n\
         \x20   flushSync: scheduler.flushSync,\n\
         \x20   destroy() { for (const h of handles) h.destroy(); handles.length = 0; },\n\
         \x20 };\n\
         }\n",
    );

    let dest = out_dir.join(format!("{rail_name}.metal.mjs"));
    std::fs::write(&dest, mjs).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })?;

    // Emit companion TypeScript declaration file so strict `tsc` apps can import compiled Metal mounts cleanly.
    let mut dts = String::from(
        "// Auto-generated by `dotwork rail-mounts --target dom`.\n\
         export interface MetalMountOptions {\n\
           injectCss?: boolean;\n\
           scheduler?: unknown;\n\
           virtual?: Record<string, unknown>;\n\
           [key: string]: unknown;\n\
         }\n\
         export interface MountedMetalHandle {\n\
           root: Element | null;\n\
           nodes: Record<string, Element>;\n\
           flushSync(): void;\n\
           destroy(): void;\n\
         }\n\
         export declare const RAIL_NAME: string;\n\
         export declare const METAL_CSS: string;\n",
    );
    for (comp, _) in &root_fns {
        dts.push_str(&format!(
            "export declare function mount{comp}(rootEl: Element, ctxOrMap: unknown, opts?: MetalMountOptions): MountedMetalHandle;\n"
        ));
    }
    dts.push_str(
        "export declare function mountApp(rootEl: Element, ctxOrMap: unknown, opts?: MetalMountOptions): MountedMetalHandle & { handles: unknown[] };\n",
    );
    let dts_dest = out_dir.join(format!("{rail_name}.metal.d.mts"));
    std::fs::write(&dts_dest, dts).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dts_dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_compiled_mount_fn(
    m: &MountPlan,
    parent_scope: &MountCtxScope,
    comp_setters: &BTreeMap<String, BTreeMap<String, String>>,
    comp_sigs: &CompSignalIndex,
    fn_counter: &mut usize,
    out: &mut String,
) -> String {
    let comp = m.component.as_str();
    let idx = *fn_counter;
    *fn_counter += 1;
    let fn_name = format!("_mount_{}_{idx}", sanitize_ident(comp));
    let scope = parent_scope.resolve_for_mount(m);

    let mut sub_case_fns: Vec<Vec<(Option<String>, String)>> = Vec::new();
    for sub in &m.submounts {
        let mut case_list = Vec::new();
        for c in &sub.cases {
            let child_fn = emit_compiled_mount_fn(
                &c.mount,
                &scope,
                comp_setters,
                comp_sigs,
                fn_counter,
                out,
            );
            case_list.push((c.tag.clone(), child_fn));
        }
        sub_case_fns.push(case_list);
    }

    let eff_machines = m.effective_machines();
    let single_machine_lit = if eff_machines.len() == 1 {
        js_str(&eff_machines[0])
    } else {
        "null".to_string()
    };

    let own_sig_map = comp_sigs.get(comp);

    let view_keys = collect_direct_view_keys(m, &scope);
    let view_bits: BTreeMap<(Option<String>, String), u32> =
        if view_keys.len() > 1 && view_keys.len() <= 30 {
            view_keys
                .iter()
                .enumerate()
                .map(|(i, vk)| (vk.clone(), 1u32 << i))
                .collect()
        } else {
            BTreeMap::new()
        };
    let use_dirty_mask = !view_bits.is_empty();
    let view_bit_for = |path: &str| -> Option<u32> {
        if !use_dirty_mask {
            return None;
        }
        let (ctx_opt, vn, _) = scope.split_view_path(path);
        view_bits
            .get(&(ctx_opt.map(String::from), vn.to_string()))
            .copied()
    };

    out.push_str(&format!(
        "function {fn_name}(ctxMap, parentCtx, scheduler, depth, opts) {{\n"
    ));
    if scope.is_multi() {
        out.push_str("  const ctx = parentCtx;\n");
        for (cname, mp) in &scope.multi {
            let cv = ctx_var_ident(Some(cname));
            out.push_str(&format!(
                "  const {cv} = _resolveCtx(ctxMap, {}, null);\n",
                js_str(mp)
            ));
            out.push_str(&format!("  let _lastEpoch_{} = -1;\n", sanitize_ident(cname)));
        }
    } else {
        out.push_str(&format!(
            "  const ctx = _resolveCtx(ctxMap, {single_machine_lit}, parentCtx);\n"
        ));
        out.push_str("  let _lastEpoch = -1;\n");
    }
    out.push_str(&format!("  const _h = create{comp}(undefined, undefined, opts);\n"));
    out.push_str("  const _cleanups = [];\n");
    if use_dirty_mask {
        out.push_str("  let _dirtyViews = -1;\n");
    }

    // Uniform `ComponentHandle.onSignal` binding (Paperclip owns DOM click/input/IME/submit/dismiss & widget signals!)
    for s in &m.signals {
        let (fctx, ffact) = scope.split_fact(&s.send);
        let cv = ctx_var_ident(fctx);
        let dispatch_expr = if s.args.is_empty() {
            format!("_dispatch({cv}, {}, payload)", js_str(ffact))
        } else {
            let fields: Vec<String> = s
                .args
                .iter()
                .map(|a| format!("{}: {}", js_str(&a.field_name()), a.to_js_view_expr(&scope)))
                .collect();
            format!(
                "_dispatch({cv}, {}, Object.assign({{}}, payload && typeof payload === \"object\" ? payload : {{}}, {{ {} }}))",
                js_str(ffact),
                fields.join(", ")
            )
        };
        out.push_str(&format!(
            "  if (typeof _h.onSignal === \"function\") {{\n\
             \x20   _cleanups.push(_h.onSignal({}, (payload) => {{ {dispatch_expr}; scheduler.flushSync(); }}));\n\
             \x20 }}\n",
            js_str(&s.signal)
        ));
    }

    // Keyed LIS / pooled virtual `each` lists with 1 Shadow-DOM-safe delegated listener per event
    for (ei, e) in m.each.iter().enumerate() {
        out.push_str(&format!(
            "  const _vcfg_{ei} = opts?.virtual?.[{}];\n  const _lopts_{ei} = {{\n",
            js_str(&e.port)
        ));
        out.push_str(&format!("    key: (row) => row.{},\n", e.key));
        if let Some(ref mf) = e.match_field {
            out.push_str(&format!("    tag: (row) => _tagOf(row.{mf}),\n"));
        }
        if e.arms.len() == 1 && e.arms[0].tag.is_none() {
            out.push_str(&format!("    create: () => create{}(),\n", e.arms[0].target));
        } else {
            out.push_str("    create: (_item, tag) => {\n      switch (tag) {\n");
            for arm in &e.arms {
                let tag = arm.tag.as_deref().unwrap_or("");
                out.push_str(&format!("        case {}: return create{}();\n", js_str(tag), arm.target));
            }
            let fallback = e.arms.first().map(|a| a.target.as_str()).unwrap_or("Row");
            out.push_str(&format!("        default: return create{fallback}();\n      }}\n    }},\n"));
        }

        out.push_str("    update: (rh, row) => {\n");
        if e.arms.len() == 1 && e.arms[0].tag.is_none() {
            emit_arm_update_body(&e.arms[0], &scope, comp_setters, "      ", out);
        } else if let Some(ref mf) = e.match_field {
            out.push_str(&format!("      switch (_tagOf(row.{mf})) {{\n"));
            for arm in &e.arms {
                let tag = arm.tag.as_deref().unwrap_or("");
                out.push_str(&format!("        case {}: {{\n", js_str(tag)));
                emit_arm_update_body(arm, &scope, comp_setters, "          ", out);
                out.push_str("          break;\n        }\n");
            }
            out.push_str("      }\n");
        }
        out.push_str("    },\n");

        let mut by_ev: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut row_signals: Vec<String> = Vec::new();
        for arm in &e.arms {
            let arm_sig_map = comp_sigs.get(&arm.target);
            let arm_tag_part = arm
                .tag
                .as_deref()
                .map(|t| format!("tag: {}, ", js_str(t)))
                .unwrap_or_default();
            for s in &arm.signals {
                let (fctx, ffact) = scope.split_fact(&s.send);
                let cv = ctx_var_ident(fctx);
                let meta_opt = arm_sig_map.and_then(|mm| mm.get(&s.signal));
                let prim_ev = meta_opt.map(|m| m.event.as_str()).unwrap_or("click");
                let is_dom_control = meta_opt.map(|m| m.is_dom_control).unwrap_or(true);

                if is_dom_control {
                    // O(1) list-container DOM delegation (zero per-row listeners, zero double-firing!)
                    let delegate_ev = match prim_ev {
                        "press" | "click" => "click",
                        "dblclick" | "doublePress" => "dblclick",
                        "hover" | "pointerenter" => "pointerover",
                        other => other,
                    };
                    let takes_val = matches!(prim_ev, "commit" | "input" | "change");
                    let payload = if s.args.is_empty() && !takes_val {
                        String::new()
                    } else {
                        let mut fields: Vec<String> = s
                            .args
                            .iter()
                            .map(|a| format!("{}: {}", js_str(&a.field_name()), a.to_js_item_expr(&scope)))
                            .collect();
                        if takes_val {
                            let pname = meta_opt
                                .and_then(|m| m.params.first())
                                .map(String::as_str)
                                .unwrap_or("value");
                            fields.push(format!("{}: ev?.target?.value ?? \"\"", js_str(pname)));
                        }
                        format!(", {{ {} }}", fields.join(", "))
                    };
                    by_ev.entry(delegate_ev.to_string()).or_default().push(format!(
                        "{{ {arm_tag_part}port: {}, handler: (row, ev) => {{ _dispatch({cv}, {}{payload}); scheduler.flushSync(); }} }}",
                        js_str(&s.signal),
                        js_str(ffact)
                    ));
                } else {
                    // Host-widget / transitive child-component `onSignal` routing inside rows (zero double-firing!)
                    let sig_payload_expr = if s.args.is_empty() {
                        "payload".to_string()
                    } else {
                        let fields: Vec<String> = s
                            .args
                            .iter()
                            .map(|a| format!("{}: {}", js_str(&a.field_name()), a.to_js_item_expr(&scope)))
                            .collect();
                        format!(
                            "Object.assign({{ {} }}, payload && typeof payload === \"object\" ? payload : (payload !== undefined ? {{ value: payload }} : {{}}))",
                            fields.join(", ")
                        )
                    };
                    row_signals.push(format!(
                        "{{ {arm_tag_part}signal: {}, handler: (row, payload) => {{ _dispatch({cv}, {}, {sig_payload_expr}); scheduler.flushSync(); }} }}",
                        js_str(&s.signal),
                        js_str(ffact)
                    ));
                }
            }
        }
        if !by_ev.is_empty() {
            out.push_str("    delegates: {\n");
            for (ev, hs) in by_ev {
                out.push_str(&format!("      {}: [{}],\n", js_str(&ev), hs.join(", ")));
            }
            out.push_str("    },\n");
        }
        if !row_signals.is_empty() {
            out.push_str(&format!("    signals: [{}],\n", row_signals.join(", ")));
        }
        out.push_str("  };\n");
        out.push_str(&format!(
            "  const _list_{ei} = _h.slots[{}] ? (_vcfg_{ei} ? reconcileVirtual(_h.slots[{}], {{ ..._lopts_{ei}, scrollContainer: _vcfg_{ei}.scrollContainer ?? _h.nodes[_vcfg_{ei}.scrollPort] ?? _h.slots[{}].parent, itemHeight: _vcfg_{ei}.itemHeight, overscan: _vcfg_{ei}.overscan, window: _vcfg_{ei}.window }}) : reconcileKeyed(_h.slots[{}], _lopts_{ei})) : null;\n",
            js_str(&e.port),
            js_str(&e.port),
            js_str(&e.port),
            js_str(&e.port)
        ));
        out.push_str(&format!("  if (_list_{ei}) _cleanups.push(() => _list_{ei}.destroy());\n"));
    }

    // Submount slots (`always`, `when` with exit transition, `match`)
    for (si, sub) in m.submounts.iter().enumerate() {
        match sub.kind.as_str() {
            "always" => {
                if let (Some((_, child_fn)), Some(p)) = (sub_case_fns[si].first(), sub.port.as_deref()) {
                    out.push_str(&format!(
                        "  const _sub_{si} = _h.slots[{}] ? faultBoundary(_h.slots[{}], () => {{\n\
                         \x20   const _c = {child_fn}(ctxMap, ctx, scheduler, depth + 1, opts);\n\
                         \x20   _h.slots[{}].clearRaw();\n\
                         \x20   _h.slots[{}].insertBeforeEnd(_c.root);\n\
                         \x20   return _c;\n\
                         \x20 }}) : null;\n\
                         \x20 if (_sub_{si}) _cleanups.push(() => _sub_{si}.destroy());\n",
                        js_str(p), js_str(p), js_str(p), js_str(p)
                    ));
                }
            }
            "when" => {
                out.push_str(&format!("  let _when_{si} = null;\n"));
                out.push_str(&format!("  let _whenExit_{si} = null;\n"));
                out.push_str(&format!(
                    "  _cleanups.push(() => {{ if (_whenExit_{si}) _whenExit_{si}.cancel(); if (_when_{si}) {{ _when_{si}.destroy(); _when_{si} = null; }} }});\n"
                ));
            }
            "match" => {
                out.push_str(&format!("  let _matchTag_{si} = undefined;\n"));
                out.push_str(&format!("  let _matchCur_{si} = null;\n"));
                out.push_str(&format!(
                    "  _cleanups.push(() => {{ if (_matchCur_{si}) {{ _matchCur_{si}.destroy(); _matchCur_{si} = null; }} }});\n"
                ));
            }
            _ => {}
        }
    }

    // Compiled top-down `flush()`
    out.push_str("  const _task = {\n    depth,\n    alive: true,\n    flush() {\n      if (!_task.alive) return;\n");
    if use_dirty_mask {
        out.push_str("      const _dv = _dirtyViews;\n      _dirtyViews = 0;\n");
    }
    for vk @ (ctx_opt, vn) in &view_keys {
        let vvar = view_var_ident(ctx_opt.as_deref(), vn);
        let cv = ctx_var_ident(ctx_opt.as_deref());
        if let Some(&bit) = view_bits.get(vk) {
            out.push_str(&format!(
                "      const {vvar} = (_dv & {bit}) ? _readView({cv}, {}) : null;\n",
                js_str(vn)
            ));
        } else {
            out.push_str(&format!(
                "      const {vvar} = _readView({cv}, {});\n",
                js_str(vn)
            ));
        }
    }

    // 1. Reconcile `when` / `match` submounts FIRST (zero zombie children)
    for (si, sub) in m.submounts.iter().enumerate() {
        let port = sub.port.as_deref().unwrap_or("");
        let from = sub.from.as_deref().unwrap_or("");
        let cond_expr = direct_view_expr(from, &scope);
        let guard_open = view_bit_for(from)
            .map(|b| format!("      if (_dv & {b}) {{\n"))
            .unwrap_or_else(|| "      {\n".to_string());
        if sub.kind == "when" {
            if let Some((_, child_fn)) = sub_case_fns[si].first() {
                out.push_str(&format!(
                    "{guard_open}\
                     \x20       const _show = Boolean({cond_expr});\n\
                     \x20       const _slot = _h.slots[{}];\n\
                     \x20       if (_show && _slot) {{\n\
                     \x20         if (_whenExit_{si}) {{ _whenExit_{si}.cancel(); _whenExit_{si} = null; if (_when_{si}) _when_{si}.reactivate(); }}\n\
                     \x20         if (!_when_{si}) {{\n\
                     \x20           _when_{si} = faultBoundary(_slot, () => {{\n\
                     \x20             const _c = {child_fn}(ctxMap, ctx, scheduler, depth + 1, opts);\n\
                     \x20             _slot.clearRaw();\n\
                     \x20             _slot.insertBeforeEnd(_c.root);\n\
                     \x20             focusAutofocus(_c.root);\n\
                     \x20             return _c;\n\
                     \x20           }});\n\
                     \x20         }}\n\
                     \x20       }} else if (!_show && _when_{si} && !_whenExit_{si}) {{\n\
                     \x20         const _closing = _when_{si};\n\
                     \x20         _closing.deactivate();\n\
                     \x20         _whenExit_{si} = unmountWithExit(_closing, () => {{\n\
                     \x20           if (_when_{si} === _closing) _when_{si} = null;\n\
                     \x20           _whenExit_{si} = null;\n\
                     \x20           if (_slot) _slot.clear();\n\
                     \x20         }});\n\
                     \x20       }}\n\
                     \x20     }}\n",
                    js_str(port)
                ));
            }
        } else if sub.kind == "match" {
            out.push_str(&format!(
                "{guard_open}\
                 \x20       const _tag = _tagOf({cond_expr});\n\
                 \x20       if (_tag !== _matchTag_{si}) {{\n\
                 \x20         _matchTag_{si} = _tag;\n\
                 \x20         if (_matchCur_{si}) {{ _matchCur_{si}.destroy(); _matchCur_{si} = null; }}\n\
                 \x20         const _slot = _h.slots[{}];\n\
                 \x20         if (_slot) {{\n\
                 \x20           switch (_tag) {{\n",
                js_str(port)
            ));
            for (tag_opt, child_fn) in &sub_case_fns[si] {
                if let Some(tag) = tag_opt {
                    out.push_str(&format!(
                        "              case {}: {{\n\
                         \x20               _matchCur_{si} = faultBoundary(_slot, () => {{\n\
                         \x20                 const _c = {child_fn}(ctxMap, ctx, scheduler, depth + 1, opts);\n\
                         \x20                 _slot.clearRaw();\n\
                         \x20                 _slot.insertBeforeEnd(_c.root);\n\
                         \x20                 focusAutofocus(_c.root);\n\
                         \x20                 return _c;\n\
                         \x20               }});\n\
                         \x20               break;\n\
                         \x20             }}\n",
                        js_str(tag)
                    ));
                }
            }
            out.push_str(
                "              default: _slot.clear(); break;\n\
                 \x20           }\n\
                 \x20         }\n\
                 \x20       }\n\
                 \x20     }\n",
            );
        }
    }

    // 2. Zero-alloc direct setters & patches (guarded by per-view dirty mask)
    let mut direct_calls = Vec::new();
    let mut patch_fields: Vec<(Option<u32>, String)> = Vec::new();
    let own_setters = comp_setters.get(comp);
    for b in &m.bindings {
        let raw_expr = direct_view_expr(&b.from, &scope);
        let safe_expr = if is_url_like_port(&b.port) {
            format!("safeUrl({raw_expr})")
        } else {
            raw_expr.clone()
        };
        let bit = view_bit_for(&b.from);
        let guard = bit.map(|bt| format!("if (_dv & {bt}) ")).unwrap_or_default();
        if let Some(setter) = own_setters.and_then(|mm| mm.get(&b.port)) {
            direct_calls.push(format!("      {guard}_h.{setter}({safe_expr});\n"));
        } else {
            patch_fields.push((bit, format!("{}: {safe_expr}", js_str(&b.port))));
        }
    }
    for call in direct_calls {
        out.push_str(&call);
    }
    if !patch_fields.is_empty() {
        if use_dirty_mask {
            for (bit, field) in patch_fields {
                let guard = bit.map(|bt| format!("if (_dv & {bt}) ")).unwrap_or_default();
                out.push_str(&format!("      {guard}_h.update({{ {field} }});\n"));
            }
        } else {
            let fields: Vec<String> = patch_fields.into_iter().map(|(_, f)| f).collect();
            out.push_str(&format!("      _h.update({{ {} }});\n", fields.join(", ")));
        }
    }

    // 3. Reconcile keyed / virtual `each` lists
    for (ei, e) in m.each.iter().enumerate() {
        let expr = direct_view_expr(&e.from, &scope);
        let guard = view_bit_for(&e.from)
            .map(|bt| format!("if (_dv & {bt}) "))
            .unwrap_or_default();
        out.push_str(&format!(
            "      {guard}if (_list_{ei}) _list_{ei}.reconcile(_vcfg_{ei}?.window ? undefined : ({expr} ?? []));\n"
        ));
    }

    // 4. `stateEpoch`-gated `canAccept` auto-disable via `ComponentHandle.setSignalDisabled`!
    type AutoDisableTargets = Vec<(Option<String>, String)>;
    let mut auto_disable_by_group: BTreeMap<String, (String, AutoDisableTargets)> = BTreeMap::new();
    for s in &m.signals {
        if !s.auto_disable {
            continue;
        }
        let gk = own_sig_map
            .and_then(|mm| mm.get(&s.signal))
            .map(|meta| format!("src:{}", meta.source_id))
            .unwrap_or_else(|| format!("sig:{}", s.signal));
        let (fctx, ffact) = scope.split_fact(&s.send);
        let entry = auto_disable_by_group
            .entry(gk)
            .or_insert_with(|| (s.signal.clone(), Vec::new()));
        let key_pair = (fctx.map(String::from), ffact.to_string());
        if !entry.1.contains(&key_pair) {
            entry.1.push(key_pair);
        }
    }
    if !auto_disable_by_group.is_empty() {
        if !scope.is_multi() {
            out.push_str(
                "      if (ctx && typeof ctx.canAccept === \"function\") {\n\
                 \x20       const _ep = typeof ctx.getStateEpoch === \"function\" ? ctx.getStateEpoch() : -2;\n\
                 \x20       if (_ep !== _lastEpoch || _ep === -2) {\n\
                 \x20         _lastEpoch = _ep;\n",
            );
            for (node_key, sends) in auto_disable_by_group.into_values() {
                let cond = if sends.len() == 1 {
                    format!("!ctx.canAccept({})", js_str(&sends[0].1))
                } else {
                    let ors: Vec<String> = sends
                        .iter()
                        .map(|(_, f)| format!("ctx.canAccept({})", js_str(f)))
                        .collect();
                    format!("!({})", ors.join(" || "))
                };
                out.push_str(&format!(
                    "          if (typeof _h.setSignalDisabled === \"function\") _h.setSignalDisabled({}, {cond}); else if (_h.nodes[{}]) _h.nodes[{}].disabled = {cond};\n",
                    js_str(&node_key),
                    js_str(&node_key),
                    js_str(&node_key)
                ));
            }
            out.push_str("        }\n      }\n");
        } else {
            // Check per-context epochs in multi-context mounts!
            let mut ep_checks = Vec::new();
            for cname in scope.multi.keys() {
                let cv = ctx_var_ident(Some(cname));
                let sid = sanitize_ident(cname);
                out.push_str(&format!(
                    "      const _ep_{sid} = ({cv} && typeof {cv}.getStateEpoch === \"function\") ? {cv}.getStateEpoch() : -2;\n"
                ));
                ep_checks.push(format!("_ep_{sid} !== _lastEpoch_{sid} || _ep_{sid} === -2"));
            }
            out.push_str(&format!("      if ({}) {{\n", ep_checks.join(" || ")));
            for cname in scope.multi.keys() {
                let sid = sanitize_ident(cname);
                out.push_str(&format!("        _lastEpoch_{sid} = _ep_{sid};\n"));
            }
            for (node_key, sends) in auto_disable_by_group.into_values() {
                let ors: Vec<String> = sends
                    .iter()
                    .map(|(c, f)| {
                        let cv = ctx_var_ident(c.as_deref());
                        format!(
                            "({cv} && typeof {cv}.canAccept === \"function\" ? {cv}.canAccept({}) : true)",
                            js_str(f)
                        )
                    })
                    .collect();
                let cond = format!("!({})", ors.join(" || "));
                out.push_str(&format!(
                    "        if (typeof _h.setSignalDisabled === \"function\") _h.setSignalDisabled({}, {cond}); else if (_h.nodes[{}]) _h.nodes[{}].disabled = {cond};\n",
                    js_str(&node_key),
                    js_str(&node_key),
                    js_str(&node_key)
                ));
            }
            out.push_str("      }\n");
        }
    }

    out.push_str("    },\n  };\n");

    if view_keys.is_empty() {
        if scope.is_multi() {
            for cname in scope.multi.keys() {
                let cv = ctx_var_ident(Some(cname));
                out.push_str(&format!(
                    "  if ({cv} && typeof {cv}.subscribe === \"function\") _cleanups.push({cv}.subscribe(() => scheduler.schedule(_task)));\n"
                ));
            }
        } else {
            out.push_str("  if (ctx && typeof ctx.subscribe === \"function\") _cleanups.push(ctx.subscribe(() => scheduler.schedule(_task)));\n");
        }
    } else {
        for vk @ (ctx_opt, vn) in &view_keys {
            let cv = ctx_var_ident(ctx_opt.as_deref());
            if let Some(&bit) = view_bits.get(vk) {
                out.push_str(&format!(
                    "  _cleanups.push(_subView({cv}, {}, () => {{ _dirtyViews |= {bit}; scheduler.schedule(_task); }}));\n",
                    js_str(vn)
                ));
            } else {
                out.push_str(&format!(
                    "  _cleanups.push(_subView({cv}, {}, () => scheduler.schedule(_task)));\n",
                    js_str(vn)
                ));
            }
        }
    }

    out.push_str("  _task.flush();\n");
    let reactivate_body = if use_dirty_mask {
        "_task.alive = true; _dirtyViews = -1; _task.flush();"
    } else {
        "_task.alive = true; _task.flush();"
    };
    out.push_str(&format!(
        "  return {{\n\
         \x20   root: _h.root,\n\
         \x20   nodes: _h.nodes,\n\
         \x20   hasExitAnimation: _h.hasExitAnimation,\n\
         \x20   deactivate() {{ _task.alive = false; }},\n\
         \x20   reactivate() {{ {reactivate_body} }},\n\
         \x20   destroy() {{\n\
         \x20     _task.alive = false;\n\
         \x20     for (let i = _cleanups.length - 1; i >= 0; i--) _cleanups[i]();\n\
         \x20     _cleanups.length = 0;\n\
         \x20     _h.destroy();\n\
         \x20   }},\n\
         \x20 }};\n\
         }}\n\n"
    ));

    fn_name
}

fn emit_arm_update_body(
    arm: &EachArmPlan,
    scope: &MountCtxScope,
    comp_setters: &BTreeMap<String, BTreeMap<String, String>>,
    pad: &str,
    out: &mut String,
) {
    let setters = comp_setters.get(&arm.target);
    if arm.bindings.is_empty() {
        out.push_str(&format!("{pad}rh.update(row);\n"));
        return;
    }
    let mut fields = Vec::new();
    for b in &arm.bindings {
        let raw = direct_item_expr(&b.from, scope);
        let expr = if is_url_like_port(&b.port) {
            format!("safeUrl({raw})")
        } else {
            raw
        };
        if let Some(setter) = setters.and_then(|mm| mm.get(&b.port)) {
            out.push_str(&format!("{pad}rh.{setter}({expr});\n"));
        } else {
            fields.push(format!("{}: {expr}", js_str(&b.port)));
        }
    }
    if !fields.is_empty() {
        out.push_str(&format!("{pad}rh.update({{ {} }});\n", fields.join(", ")));
    }
}

// ── Backend 2: Typed React (`--target react|web`) ────────────────────────────

fn react_path_args(path: &str) -> String {
    path.split('.')
        .filter(|seg| !seg.is_empty())
        .map(js_str)
        .collect::<Vec<_>>()
        .join(", ")
}

fn react_view_expr(path: &str) -> String {
    let args = react_path_args(path);
    if args.is_empty() {
        "undefined".to_string()
    } else {
        format!("_get(views, {args})")
    }
}

fn react_item_expr(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("row.").or_else(|| path.strip_prefix("item.")) {
        let args = react_path_args(rest);
        if args.is_empty() {
            "row".to_string()
        } else {
            format!("_get(row, {args})")
        }
    } else {
        react_view_expr(path)
    }
}

fn emit_react_arm_props(arm: &EachArmPlan, key_field: &str, comp_sigs: &CompSignalIndex) -> String {
    let sig_map = comp_sigs.get(&arm.target);
    let mut disabled_by_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in &arm.signals {
        if s.auto_disable {
            let entry = disabled_by_prop.entry(s.signal.clone()).or_default();
            if !entry.iter().any(|x| x == &s.send) {
                entry.push(s.send.clone());
            }
        }
    }
    let disabled_cond = |sends: &[String]| -> String {
        if sends.len() == 1 {
            format!("!canAccept(\"{}\")", sends[0])
        } else {
            let ors: Vec<String> = sends.iter().map(|s| format!("canAccept(\"{s}\")")).collect();
            format!("!({})", ors.join(" || "))
        }
    };
    let mut merged_disabled = BTreeSet::new();
    let key_args = react_path_args(key_field);
    let mut parts = vec![format!("key: String(_get(row, {key_args}) ?? \"\")")];
    for b in &arm.bindings {
        let raw_expr = react_item_expr(&b.from);
        let expr = if is_url_like_port(&b.port) {
            format!("_safeUrl({raw_expr})")
        } else {
            raw_expr
        };
        if let Some(prop_base) = b.port.strip_suffix("Disabled") {
            if let Some(sends) = disabled_by_prop.get(prop_base) {
                merged_disabled.insert(prop_base.to_string());
                let cond = disabled_cond(sends);
                parts.push(format!("{}: Boolean({expr}) || ({cond})", b.port));
                continue;
            }
        }
        parts.push(format!("{}: {expr}", b.port));
    }
    for s in &arm.signals {
        let sig_params: Vec<String> = sig_map
            .and_then(|mm| mm.get(&s.signal))
            .map(|meta| meta.params.clone())
            .unwrap_or_default();
        let mut fields: Vec<String> = s
            .args
            .iter()
            .map(|a| format!("{}: {}", a.field_name(), a.to_react_item_expr()))
            .collect();
        for p in &sig_params {
            fields.push(p.clone());
        }
        let fn_params: Vec<String> = sig_params.iter().map(|p| format!("{p}?: unknown")).collect();
        let handler = if fields.is_empty() {
            format!("({}) => send(\"{}\")", fn_params.join(", "), s.send)
        } else {
            format!(
                "({}) => send(\"{}\", {{ {} }})",
                fn_params.join(", "),
                s.send,
                fields.join(", ")
            )
        };
        parts.push(format!("on{}: {handler}", cap_first(&s.signal)));
    }
    for (prop_base, sends) in &disabled_by_prop {
        if merged_disabled.contains(prop_base) {
            continue;
        }
        let cond = disabled_cond(sends);
        parts.push(format!("{prop_base}Disabled: {cond}"));
    }
    parts.join(", ")
}

#[derive(Default)]
struct ReactHelperUsage {
    uses_safe_url: bool,
    uses_list: bool,
    uses_get: bool,
    uses_sub_views: bool,
}

fn subtree_needs_ctx(m: &MountPlan) -> bool {
    m.submounts.iter().any(|sub| {
        sub.cases.iter().any(|c| {
            !c.mount.effective_machines().is_empty() || subtree_needs_ctx(&c.mount)
        })
    })
}

fn collect_react_helper_usage(
    m: &MountPlan,
    parent_scope: &MountCtxScope,
    is_root: bool,
    usage: &mut ReactHelperUsage,
) {
    let scope = parent_scope.resolve_for_mount(m);
    if is_root || !m.effective_machines().is_empty() {
        let mut sub_keys = BTreeSet::new();
        collect_subtree_view_keys(m, parent_scope, &mut sub_keys);
        if !sub_keys.is_empty() {
            usage.uses_sub_views = true;
        }
    }
    for b in &m.bindings {
        usage.uses_get = true;
        if is_url_like_port(&b.port) {
            usage.uses_safe_url = true;
        }
    }
    for e in &m.each {
        usage.uses_list = true;
        usage.uses_get = true;
        for arm in &e.arms {
            for b in &arm.bindings {
                if is_url_like_port(&b.port) {
                    usage.uses_safe_url = true;
                }
            }
        }
    }
    for s in &m.signals {
        if s.args.iter().any(|a| a.path_ref().is_some()) {
            usage.uses_get = true;
        }
    }
    for sub in &m.submounts {
        if sub.from.is_some() {
            usage.uses_get = true;
        }
        for c in &sub.cases {
            collect_react_helper_usage(&c.mount, &scope, false, usage);
        }
    }
}

fn emit_react_mounts_file(
    rail_name: &str,
    mounts: &[MountPlan],
    comp_sigs: &CompSignalIndex,
    out_dir: &Path,
) -> Result<(), u8> {
    let root_scope = MountCtxScope::default();
    let mut usage = ReactHelperUsage::default();
    for m in mounts {
        collect_react_helper_usage(m, &root_scope, true, &mut usage);
    }

    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target react` from topology.v1.json.\n");
    out.push_str("import React from \"react\";\n\n");
    out.push_str(
        "export interface RailMachineContext {\n\
         \x20 readonly in?: object;\n\
         \x20 readonly views?: object;\n\
         \x20 readonly dispatch?: (event: string, payload?: unknown) => void;\n\
         \x20 readonly send?: (event: string, payload?: unknown) => void;\n\
         \x20 readonly evalView?: (name: string) => unknown;\n\
         \x20 readonly getView?: (name: string) => unknown;\n\
         \x20 readonly view?: (name: string) => unknown;\n\
         \x20 readonly subscribeView?: (name: never, listener: () => void) => () => void;\n\
         \x20 readonly subscribe?: (listener: () => void) => () => void;\n\
         \x20 readonly canAccept?: (event: string) => boolean;\n\
         }\n\n\
         export type RailContextMap = Readonly<Record<string, RailMachineContext | undefined>>;\n\
         export type RailContextInput = RailMachineContext | RailContextMap | null | undefined;\n\
         export type RailComponent = React.ComponentType<never>;\n\
         export type RailComponentRegistry = Readonly<Record<string, RailComponent>>;\n\
         export type RailViews = Readonly<Record<string, unknown>>;\n\n",
    );
    if usage.uses_get {
        out.push_str(
            "function _get(root: unknown, ...keys: readonly string[]): unknown {\n\
             \x20 let cur: unknown = root;\n\
             \x20 for (const k of keys) {\n\
             \x20   if (cur == null || typeof cur !== \"object\") return undefined;\n\
             \x20   cur = (cur as Record<string, unknown>)[k];\n\
             \x20 }\n\
             \x20 return cur;\n\
             }\n\n",
        );
    }
    if usage.uses_list {
        out.push_str(
            "function _list(val: unknown): readonly unknown[] {\n\
             \x20 return Array.isArray(val) ? val : [];\n\
             }\n\n",
        );
    }
    if usage.uses_safe_url {
        out.push_str(
            "function _safeUrl(raw: unknown): string {\n\
             \x20 if (raw == null) return \"about:blank\";\n\
             \x20 const s = String(raw).replace(/[\\u0000-\\u001F\\u007F]+/g, \"\").trim();\n\
             \x20 if (!s) return \"about:blank\";\n\
             \x20 if (/^(https?:|mailto:|tel:|\\/|#|\\.\\.?\\/)/i.test(s)) return s;\n\
             \x20 const c = s.indexOf(\":\"), sl = s.indexOf(\"/\");\n\
             \x20 return (c === -1 || (sl !== -1 && sl < c)) ? s : \"about:blank\";\n\
             }\n\n",
        );
    }
    out.push_str(
        "function _render(\n\
         \x20 comp: RailComponent | undefined,\n\
         \x20 props: Record<string, unknown>,\n\
         ): React.ReactElement | null {\n\
         \x20 if (!comp) return null;\n\
         \x20 return React.createElement(comp as React.ComponentType<Record<string, unknown>>, props);\n\
         }\n\n\
         function _isMachineContext(v: RailContextInput): v is RailMachineContext {\n\
         \x20 if (!v || typeof v !== \"object\") return false;\n\
         \x20 const c = v as RailMachineContext;\n\
         \x20 return (\n\
         \x20   \"in\" in c ||\n\
         \x20   typeof c.dispatch === \"function\" ||\n\
         \x20   typeof c.send === \"function\" ||\n\
         \x20   typeof c.subscribe === \"function\" ||\n\
         \x20   typeof c.subscribeView === \"function\"\n\
         \x20 );\n\
         }\n\n\
         function _resolveCtx(\n\
         \x20 ctxInput: RailContextInput,\n\
         \x20 machinePath: string | null,\n\
         \x20 fallback: RailMachineContext | null,\n\
         ): RailMachineContext | null {\n\
         \x20 if (!ctxInput) return fallback;\n\
         \x20 if (_isMachineContext(ctxInput)) return ctxInput;\n\
         \x20 if (!machinePath) return fallback;\n\
         \x20 const ctxName = machinePath.split(\".\")[0];\n\
         \x20 const map = ctxInput as RailContextMap;\n\
         \x20 return map[machinePath] ?? (ctxName ? map[ctxName] : undefined) ?? fallback;\n\
         }\n\n",
    );
    if usage.uses_sub_views {
        out.push_str(
            "function _readView(ctx: RailMachineContext | null, name: string): unknown {\n\
             \x20 if (!ctx) return undefined;\n\
             \x20 const viewsObj = ctx.views as Readonly<Record<string, unknown>> | undefined;\n\
             \x20 if (viewsObj && typeof viewsObj[name] === \"function\") return (viewsObj[name] as () => unknown)();\n\
             \x20 if (typeof ctx.evalView === \"function\") return ctx.evalView(name);\n\
             \x20 if (typeof ctx.getView === \"function\") return ctx.getView(name);\n\
             \x20 if (typeof ctx.view === \"function\") return ctx.view(name);\n\
             \x20 return (ctx as unknown as Readonly<Record<string, unknown>>)[name];\n\
             }\n\n\
             function _subView(ctx: RailMachineContext | null, name: string, cb: () => void): () => void {\n\
             \x20 if (!ctx) return () => {};\n\
             \x20 if (typeof ctx.subscribeView === \"function\") return (ctx.subscribeView as (n: string, l: () => void) => () => void)(name, cb);\n\
             \x20 if (typeof ctx.subscribe === \"function\") return ctx.subscribe(cb);\n\
             \x20 return () => {};\n\
             }\n\n",
        );
    }
    out.push_str(
        "function _dispatch(ctx: RailMachineContext | null, fact: string, payload?: unknown): void {\n\
         \x20 if (!ctx) return;\n\
         \x20 const p: Record<string, unknown> =\n\
         \x20   payload && typeof payload === \"object\"\n\
         \x20     ? (payload as Record<string, unknown>)\n\
         \x20     : payload !== undefined\n\
         \x20       ? { value: payload }\n\
         \x20       : {};\n\
         \x20 const inObj = ctx.in as Readonly<Record<string, unknown>> | undefined;\n\
         \x20 if (inObj && typeof inObj[fact] === \"function\") { (inObj[fact] as (payload: Record<string, unknown>) => void)(p); return; }\n\
         \x20 if (typeof ctx.dispatch === \"function\") { ctx.dispatch(fact, p); return; }\n\
         \x20 if (typeof ctx.send === \"function\") { ctx.send(fact, p); }\n\
         }\n\n",
    );
    for m in mounts {
        emit_react_mount_screen(rail_name, m, &root_scope, true, comp_sigs, &mut out);
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.tsx"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_react_mount_screen(
    rail_name: &str,
    m: &MountPlan,
    parent_scope: &MountCtxScope,
    is_root: bool,
    comp_sigs: &CompSignalIndex,
    out: &mut String,
) {
    let scope = parent_scope.resolve_for_mount(m);
    for sub in &m.submounts {
        for c in &sub.cases {
            emit_react_mount_screen(rail_name, &c.mount, &scope, false, comp_sigs, out);
        }
    }
    let emit_ctx_mount = is_root || !m.effective_machines().is_empty();
    let comp = m.component.as_str();
    let own_sig_map = comp_sigs.get(comp);
    let screen = format!("{comp}Screen");
    let needs_ctx = subtree_needs_ctx(m);
    let passes_views_to_child = m.submounts.iter().any(|sub| {
        sub.cases
            .iter()
            .any(|c| c.mount.effective_machines().is_empty())
    });
    let uses_views = !m.bindings.is_empty()
        || !m.each.is_empty()
        || m.signals.iter().any(|s| s.args.iter().any(|a| a.path_ref().is_some()))
        || m.submounts.iter().any(|sub| sub.from.is_some())
        || passes_views_to_child;
    let uses_send = !m.signals.is_empty()
        || m.each.iter().any(|e| e.arms.iter().any(|a| !a.signals.is_empty()))
        || passes_views_to_child;
    let uses_can_accept = m.signals.iter().any(|s| s.auto_disable) || passes_views_to_child;

    let mut destructured: Vec<&str> = Vec::new();
    if uses_views {
        destructured.push("views");
    }
    if uses_send {
        destructured.push("send");
    }
    if uses_can_accept {
        destructured.push("canAccept");
    }
    destructured.push("Components");
    if needs_ctx {
        destructured.push("ctx");
    }
    let ctx_type_line = if needs_ctx {
        "\n  ctx?: RailContextInput;"
    } else {
        ""
    };
    out.push_str(&format!(
        "export function {screen}({{ {} }}: {{\n  views: RailViews;\n  send: (event: string, payload?: unknown) => void;\n  canAccept: (event: string) => boolean;\n  Components: RailComponentRegistry;{ctx_type_line}\n}}): React.ReactElement | null {{\n",
        destructured.join(", ")
    ));
    out.push_str(&format!(
        "  const Root = Components[\"{comp}\"];\n  const props: Record<string, unknown> = {{\n    \"data-rail-mount\": \"{rail_name}.{comp}\",\n"
    ));
    // Pre-collect auto-disable signal gates so explicit `<signal>Disabled` bindings are OR-merged
    // instead of emitting duplicate JS object literal keys (Omono Prism UI fix).
    let mut disabled_by_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in &m.signals {
        if s.auto_disable {
            let entry = disabled_by_prop.entry(s.signal.clone()).or_default();
            if !entry.iter().any(|x| x == &s.send) {
                entry.push(s.send.clone());
            }
        }
    }
    let disabled_cond_for = |sends: &[String]| -> String {
        if sends.len() == 1 {
            format!("!canAccept(\"{}\")", sends[0])
        } else {
            let ors: Vec<String> = sends.iter().map(|s| format!("canAccept(\"{s}\")")).collect();
            format!("!({})", ors.join(" || "))
        }
    };
    let mut merged_disabled_props: BTreeSet<String> = BTreeSet::new();
    for b in &m.bindings {
        let safe_from = react_view_expr(&b.from);
        let expr = if is_url_like_port(&b.port) {
            format!("_safeUrl({safe_from})")
        } else {
            safe_from
        };
        if let Some(prop_base) = b.port.strip_suffix("Disabled") {
            if let Some(sends) = disabled_by_prop.get(prop_base) {
                merged_disabled_props.insert(prop_base.to_string());
                let cond = disabled_cond_for(sends);
                out.push_str(&format!("    {}: Boolean({expr}) || ({cond}),\n", b.port));
                continue;
            }
        }
        out.push_str(&format!("    {}: {expr},\n", b.port));
    }
    for e in &m.each {
        let list_expr = react_view_expr(&e.from);
        if let Some(ref mf) = e.match_field {
            let mf_args = react_path_args(mf);
            out.push_str(&format!(
                "    {}: _list({list_expr}).map((row) => {{\n      switch (_get(row, {mf_args})) {{\n",
                e.port
            ));
            for arm in &e.arms {
                let tag = arm.tag.as_deref().unwrap_or("");
                let arm_props = emit_react_arm_props(arm, &e.key, comp_sigs);
                out.push_str(&format!(
                    "        case {}: return _render(Components[{}], {{ {arm_props} }});\n",
                    js_str(tag),
                    js_str(&arm.target)
                ));
            }
            out.push_str("        default: return null;\n      }\n    }),\n");
        } else if let Some(arm) = e.arms.first() {
            let arm_props = emit_react_arm_props(arm, &e.key, comp_sigs);
            out.push_str(&format!(
                "    {}: _list({list_expr}).map((row) => _render(Components[\"{}\"], {{ {arm_props} }})),\n",
                e.port, arm.target
            ));
        }
    }
    let render_child_el = |child: &MountPlan| -> String {
        if !child.effective_machines().is_empty() {
            format!("React.createElement({}Mount, {{ ctx, Components }})", child.component)
        } else if subtree_needs_ctx(child) {
            format!("React.createElement({}Screen, {{ views, send, canAccept, Components, ctx }})", child.component)
        } else {
            format!("React.createElement({}Screen, {{ views, send, canAccept, Components }})", child.component)
        }
    };
    for sub in &m.submounts {
        let port = sub.port.as_deref().unwrap_or("children");
        let cond_expr = sub
            .from
            .as_deref()
            .map(react_view_expr)
            .unwrap_or_else(|| "true".to_string());
        match sub.kind.as_str() {
            "when" => {
                if let Some(c) = sub.cases.first() {
                    let el = render_child_el(&c.mount);
                    out.push_str(&format!("    {port}: Boolean({cond_expr}) ? {el} : undefined,\n"));
                }
            }
            "match" => {
                out.push_str(&format!("    {port}: (() => {{ switch ({cond_expr}) {{\n"));
                for c in &sub.cases {
                    let tag = c.tag.as_deref().unwrap_or("");
                    let el = render_child_el(&c.mount);
                    out.push_str(&format!("      case {}: return {el};\n", js_str(tag)));
                }
                out.push_str("      default: return undefined;\n    } })(),\n");
            }
            _ => {
                if let Some(c) = sub.cases.first() {
                    let el = render_child_el(&c.mount);
                    out.push_str(&format!("    {port}: {el},\n"));
                }
            }
        }
    }
    for s in &m.signals {
        let sig_params: Vec<String> = own_sig_map
            .and_then(|mm| mm.get(&s.signal))
            .map(|meta| meta.params.clone())
            .unwrap_or_default();
        let fn_params: Vec<String> = sig_params.iter().map(|p| format!("{p}?: unknown")).collect();
        let mut fields: Vec<String> = s
            .args
            .iter()
            .map(|a| format!("{}: {}", a.field_name(), a.to_react_view_expr()))
            .collect();
        for p in &sig_params {
            fields.push(p.clone());
        }
        let handler = if fields.is_empty() {
            format!("({}) => send(\"{}\")", fn_params.join(", "), s.send)
        } else {
            format!(
                "({}) => send(\"{}\", {{ {} }})",
                fn_params.join(", "),
                s.send,
                fields.join(", ")
            )
        };
        out.push_str(&format!("    on{}: {handler},\n", cap_first(&s.signal)));
    }
    for (prop_base, sends) in &disabled_by_prop {
        if merged_disabled_props.contains(prop_base) {
            continue;
        }
        let cond = disabled_cond_for(sends);
        out.push_str(&format!("    {prop_base}Disabled: {cond},\n"));
    }
    out.push_str("  };\n  return _render(Root, props);\n}\n\n");

    // Emit thin Tinkertank-connected `<Comp>Mount({ ctx, Components })` via `React.useSyncExternalStore`
    // matching `--target dom`'s exact `ctxOrMap` contract for a 1-flag React <-> Direct-DOM switch!
    if emit_ctx_mount {
        let mut sub_keys = BTreeSet::new();
        collect_subtree_view_keys(m, parent_scope, &mut sub_keys);
        let eff_machines = m.effective_machines();
        out.push_str(&format!(
            "export function {comp}Mount({{ ctx, Components }}: {{\n  ctx: RailContextInput;\n  Components: RailComponentRegistry;\n}}): React.ReactElement | null {{\n"
        ));
        out.push_str("  const verRef = React.useRef(0);\n");
        out.push_str("  const snapRef = React.useRef<{ ctx: RailContextInput; ver: number; views: RailViews }>({ ctx: null, ver: -1, views: {} });\n");
        if scope.is_multi() {
            for (cname, mp) in &scope.multi {
                let cv = ctx_var_ident(Some(cname));
                out.push_str(&format!(
                    "  const {cv} = _resolveCtx(ctx, {}, null);\n",
                    js_str(mp)
                ));
            }
            let dep_vars: Vec<String> = scope
                .multi
                .keys()
                .map(|c| ctx_var_ident(Some(c)))
                .collect();
            out.push_str("  const subscribe = React.useCallback((onStoreChange: () => void) => {\n    const bump = () => { verRef.current += 1; onStoreChange(); };\n    const unsubs = [\n");
            if sub_keys.is_empty() {
                for cv in &dep_vars {
                    out.push_str(&format!(
                        "      {cv} && typeof {cv}.subscribe === \"function\" ? {cv}.subscribe(bump) : () => {{}},\n"
                    ));
                }
            } else {
                let mut subscribed_ctxs: BTreeSet<&str> = BTreeSet::new();
                for (copt, vn) in &sub_keys {
                    if let Some(c) = copt.as_deref() {
                        subscribed_ctxs.insert(c);
                    }
                    let cv = ctx_var_ident(copt.as_deref());
                    out.push_str(&format!("      _subView({cv}, {}, bump),\n", js_str(vn)));
                }
                for cname in scope.multi.keys() {
                    if !subscribed_ctxs.contains(cname.as_str()) {
                        let cv = ctx_var_ident(Some(cname));
                        out.push_str(&format!(
                            "      {cv} && typeof {cv}.subscribe === \"function\" ? {cv}.subscribe(bump) : () => {{}},\n"
                        ));
                    }
                }
            }
            out.push_str(&format!(
                "    ];\n    return () => {{ for (const u of unsubs) u(); }};\n  }}, [{}]);\n",
                dep_vars.join(", ")
            ));
            let mut by_ctx: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (copt, vn) in &sub_keys {
                if let Some(c) = copt {
                    by_ctx.entry(c.clone()).or_default().push(vn.clone());
                }
            }
            out.push_str("  const getSnapshot = (): RailViews => {\n    if (snapRef.current.ctx !== ctx || snapRef.current.ver !== verRef.current) {\n      snapRef.current = {\n        ctx,\n        ver: verRef.current,\n        views: {\n");
            for (cname, vns) in &by_ctx {
                let cv = ctx_var_ident(Some(cname));
                let entries: Vec<String> = vns
                    .iter()
                    .map(|vn| format!("{}: _readView({cv}, {})", vn, js_str(vn)))
                    .collect();
                out.push_str(&format!("          {cname}: {{ {} }},\n", entries.join(", ")));
            }
            out.push_str("        },\n      };\n    }\n    return snapRef.current.views;\n  };\n");
            out.push_str("  const views = React.useSyncExternalStore(subscribe, getSnapshot, getSnapshot);\n");
            out.push_str(
                "  const send = React.useCallback((event: string, payload?: unknown) => {\n\
                 \x20   const dot = event.indexOf(\".\");\n\
                 \x20   if (dot > 0) {\n\
                 \x20     _dispatch(_resolveCtx(ctx, event.slice(0, dot), null), event.slice(dot + 1), payload);\n\
                 \x20   } else {\n\
                 \x20     _dispatch(_resolveCtx(ctx, null, null), event, payload);\n\
                 \x20   }\n\
                 \x20 }, [ctx]);\n\
                 \x20 const canAccept = React.useCallback((event: string) => {\n\
                 \x20   const dot = event.indexOf(\".\");\n\
                 \x20   const target = dot > 0 ? _resolveCtx(ctx, event.slice(0, dot), null) : _resolveCtx(ctx, null, null);\n\
                 \x20   const fact = dot > 0 ? event.slice(dot + 1) : event;\n\
                 \x20   return target && typeof target.canAccept === \"function\" ? Boolean(target.canAccept(fact)) : true;\n\
                 \x20 }, [ctx]);\n",
            );
        } else {
            let machine_lit = eff_machines
                .first()
                .map(|mp| js_str(mp))
                .unwrap_or_else(|| "null".to_string());
            out.push_str(&format!(
                "  const _c = _resolveCtx(ctx, {machine_lit}, null);\n"
            ));
            out.push_str("  const subscribe = React.useCallback((onStoreChange: () => void) => {\n    const bump = () => { verRef.current += 1; onStoreChange(); };\n    const unsubs = [\n");
            if sub_keys.is_empty() {
                out.push_str("      _c && typeof _c.subscribe === \"function\" ? _c.subscribe(bump) : () => {},\n");
            } else {
                for (_, vn) in &sub_keys {
                    out.push_str(&format!("      _subView(_c, {}, bump),\n", js_str(vn)));
                }
            }
            out.push_str("    ];\n    return () => { for (const u of unsubs) u(); };\n  }, [_c]);\n");
            out.push_str("  const getSnapshot = (): RailViews => {\n    if (snapRef.current.ctx !== _c || snapRef.current.ver !== verRef.current) {\n      snapRef.current = {\n        ctx: _c,\n        ver: verRef.current,\n        views: {\n");
            for (_, vn) in &sub_keys {
                out.push_str(&format!("          {vn}: _readView(_c, {}),\n", js_str(vn)));
            }
            out.push_str("        },\n      };\n    }\n    return snapRef.current.views;\n  };\n");
            out.push_str("  const views = React.useSyncExternalStore(subscribe, getSnapshot, getSnapshot);\n");
            out.push_str(
                "  const send = React.useCallback((event: string, payload?: unknown) => {\n\
                 \x20   _dispatch(_c, event, payload);\n\
                 \x20 }, [_c]);\n\
                 \x20 const canAccept = React.useCallback((event: string) => {\n\
                 \x20   return _c && typeof _c.canAccept === \"function\" ? Boolean(_c.canAccept(event)) : true;\n\
                 \x20 }, [_c]);\n",
            );
        }
        let pass_ctx = if needs_ctx { ", ctx" } else { "" };
        out.push_str(&format!(
            "  return React.createElement({screen}, {{ views, send, canAccept, Components{pass_ctx} }});\n}}\n\n"
        ));
    }
}

// ── Backend 3: Typed SwiftUI (`--target swiftui`) ────────────────────────────

fn swift_view_expr(path: &str, scope: &MountCtxScope) -> String {
    if scope.is_multi() {
        path.to_string()
    } else {
        format!("store.{path}")
    }
}

fn swift_store_and_fact<'a>(send: &'a str, scope: &MountCtxScope) -> (&'a str, &'a str) {
    let (copt, fact) = scope.split_fact(send);
    (copt.unwrap_or("store"), fact)
}

fn emit_swiftui_arm_call(
    arm: &EachArmPlan,
    scope: &MountCtxScope,
    comp_sigs: &CompSignalIndex,
) -> String {
    let sig_map = comp_sigs.get(&arm.target);
    let mut args = vec!["row: row".to_string()];
    for s in &arm.signals {
        let (store_var, fact) = swift_store_and_fact(&s.send, scope);
        let sig_params: Vec<String> = sig_map
            .and_then(|mm| mm.get(&s.signal))
            .map(|meta| meta.params.clone())
            .unwrap_or_default();
        let mut payload_parts: Vec<String> = s
            .args
            .iter()
            .map(|a| format!("{}: {}", a.field_name(), a.to_swift_expr(scope, true)))
            .collect();
        for p in &sig_params {
            payload_parts.push(format!("{p}: {p}"));
        }
        let call = if payload_parts.is_empty() {
            format!("{store_var}.send(.{fact})")
        } else {
            format!("{store_var}.send(.{fact}({}))", payload_parts.join(", "))
        };
        let closure = if sig_params.is_empty() {
            format!("{{ {call} }}")
        } else {
            format!("{{ {} in {call} }}", sig_params.join(", "))
        };
        args.push(format!("on{}: {closure}", cap_first(&s.signal)));
    }
    format!("{}View({})", arm.target, args.join(", "))
}

fn mount_tree_has_multiple_contexts(mounts: &[MountPlan]) -> bool {
    fn collect_ctxs(m: &MountPlan, out: &mut BTreeSet<String>) {
        for mp in m.effective_machines() {
            if let Some(c) = mp.split('.').next() {
                if !c.is_empty() {
                    out.insert(c.to_string());
                }
            }
        }
        for sub in &m.submounts {
            for c in &sub.cases {
                collect_ctxs(&c.mount, out);
            }
        }
    }
    let mut ctxs = BTreeSet::new();
    for m in mounts {
        collect_ctxs(m, &mut ctxs);
    }
    ctxs.len() > 1
}

fn emit_swiftui_mounts_file(
    rail_name: &str,
    mounts: &[MountPlan],
    comp_sigs: &CompSignalIndex,
    out_dir: &Path,
) -> Result<(), u8> {
    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target swiftui` from topology.v1.json.\n");
    out.push_str("import SwiftUI\n\n");
    let root_scope = MountCtxScope::default();
    let use_per_ctx_protocols = mount_tree_has_multiple_contexts(mounts);
    for m in mounts {
        emit_swiftui_mount_screen(m, &root_scope, use_per_ctx_protocols, comp_sigs, &mut out);
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.swift"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn collect_swift_extra_submount_ctxs(m: &MountPlan, own_ctxs: &BTreeSet<String>, out: &mut BTreeSet<String>) {
    for sub in &m.submounts {
        for c in &sub.cases {
            for mp in c.mount.effective_machines() {
                let cn = mp.split('.').next().unwrap_or(mp.as_str()).to_string();
                if !own_ctxs.contains(&cn) {
                    out.insert(cn);
                }
            }
            collect_swift_extra_submount_ctxs(&c.mount, own_ctxs, out);
        }
    }
}

fn emit_swiftui_mount_screen(
    m: &MountPlan,
    parent_scope: &MountCtxScope,
    use_per_ctx_protocols: bool,
    comp_sigs: &CompSignalIndex,
    out: &mut String,
) {
    let scope = parent_scope.resolve_for_mount(m);
    for sub in &m.submounts {
        for c in &sub.cases {
            emit_swiftui_mount_screen(&c.mount, &scope, use_per_ctx_protocols, comp_sigs, out);
        }
    }
    let comp = m.component.as_str();
    let own_sig_map = comp_sigs.get(comp);
    let screen = format!("{comp}Screen");
    let view_name = format!("{comp}View");

    let proto_for_ctx = |ctx_name: &str| -> String {
        if use_per_ctx_protocols {
            format!("{}MachineStore", cap_first(ctx_name))
        } else {
            "RailMachineStore".to_string()
        }
    };

    let single_ctx_name = m
        .effective_machines()
        .first()
        .and_then(|mp| mp.split('.').next())
        .map(String::from);
    let own_ctxs: BTreeSet<String> = if scope.is_multi() {
        scope.multi.keys().cloned().collect()
    } else {
        single_ctx_name.iter().cloned().collect()
    };
    let mut extra_ctxs = BTreeSet::new();
    collect_swift_extra_submount_ctxs(m, &own_ctxs, &mut extra_ctxs);

    let swift_child_call = |child: &MountPlan| -> String {
        let cms = child.effective_machines();
        let child_scope = scope.resolve_for_mount(child);
        let child_own: BTreeSet<String> = if child_scope.is_multi() {
            child_scope.multi.keys().cloned().collect()
        } else {
            cms.first()
                .map(|mp| mp.split('.').next().unwrap_or(mp.as_str()).to_string())
                .into_iter()
                .collect()
        };
        let mut child_extras = BTreeSet::new();
        collect_swift_extra_submount_ctxs(child, &child_own, &mut child_extras);

        let mut parts: Vec<String> = Vec::new();
        if cms.is_empty() {
            if scope.is_multi() {
                for c in scope.multi.keys() {
                    parts.push(format!("{c}: {c}"));
                }
            } else {
                parts.push("store: store".to_string());
            }
        } else if cms.len() == 1 {
            let cn = cms[0].split('.').next().unwrap_or(cms[0].as_str());
            let arg_var = if !scope.is_multi() && own_ctxs.contains(cn) {
                "store"
            } else {
                cn
            };
            parts.push(format!("store: {arg_var}"));
        } else {
            for mp in &cms {
                let cn = mp.split('.').next().unwrap_or(mp.as_str());
                let arg_var = if !scope.is_multi() && own_ctxs.contains(cn) {
                    "store"
                } else {
                    cn
                };
                parts.push(format!("{cn}: {arg_var}"));
            }
        }
        for ec in &child_extras {
            parts.push(format!("{ec}: {ec}"));
        }
        format!("{}Screen({})", child.component, parts.join(", "))
    };

    if scope.is_multi() {
        let mut generics: Vec<String> = scope
            .multi
            .keys()
            .map(|c| format!("{}Store: {}", cap_first(c), proto_for_ctx(c)))
            .collect();
        for ec in &extra_ctxs {
            generics.push(format!("{}Store: {}", cap_first(ec), proto_for_ctx(ec)));
        }
        out.push_str(&format!(
            "public struct {screen}<{}>: View {{\n",
            generics.join(", ")
        ));
        for c in scope.multi.keys() {
            out.push_str(&format!("  @Bindable var {c}: {}Store\n", cap_first(c)));
        }
        for ec in &extra_ctxs {
            out.push_str(&format!("  @Bindable var {ec}: {}Store\n", cap_first(ec)));
        }
        out.push_str(&format!("\n  public var body: some View {{\n    {view_name}(\n"));
    } else {
        let store_proto = single_ctx_name
            .as_deref()
            .map(proto_for_ctx)
            .unwrap_or_else(|| "RailMachineStore".to_string());
        let mut generics = vec![format!("Store: {store_proto}")];
        for ec in &extra_ctxs {
            generics.push(format!("{}Store: {}", cap_first(ec), proto_for_ctx(ec)));
        }
        out.push_str(&format!(
            "public struct {screen}<{}>: View {{\n  @Bindable var store: Store\n",
            generics.join(", ")
        ));
        for ec in &extra_ctxs {
            out.push_str(&format!("  @Bindable var {ec}: {}Store\n", cap_first(ec)));
        }
        out.push_str(&format!("\n  public var body: some View {{\n    {view_name}(\n"));
    }

    let mut arg_lines = Vec::new();
    for b in &m.bindings {
        arg_lines.push(format!("      {}: {}", b.port, swift_view_expr(&b.from, &scope)));
    }
    for e in &m.each {
        let list_expr = swift_view_expr(&e.from, &scope);
        if let Some(ref mf) = e.match_field {
            let mut cases_s = String::new();
            for arm in &e.arms {
                let tag = arm.tag.as_deref().unwrap_or("");
                let arm_call = emit_swiftui_arm_call(arm, &scope, comp_sigs);
                cases_s.push_str(&format!("        case \"{tag}\": {arm_call}\n"));
            }
            arg_lines.push(format!(
                "      {}: {{\n        ForEach({list_expr}, id: \\.{}) {{ row in\n          switch row.{mf} {{\n{cases_s}        default: EmptyView()\n          }}\n        }}\n      }}",
                e.port, e.key
            ));
        } else if let Some(arm) = e.arms.first() {
            let arm_call = emit_swiftui_arm_call(arm, &scope, comp_sigs);
            arg_lines.push(format!(
                "      {}: {{ ForEach({list_expr}, id: \\.{}) {{ row in {arm_call} }} }}",
                e.port, e.key
            ));
        }
    }
    for sub in &m.submounts {
        let port = sub.port.as_deref().unwrap_or("content");
        let from = sub.from.as_deref().unwrap_or("true");
        let cond_expr = swift_view_expr(from, &scope);
        match sub.kind.as_str() {
            "when" => {
                if let Some(c) = sub.cases.first() {
                    arg_lines.push(format!(
                        "      {port}: {{ if {cond_expr} {{ {} }} }}",
                        swift_child_call(&c.mount)
                    ));
                }
            }
            "match" => {
                let mut cs = String::new();
                for c in &sub.cases {
                    let tag = c.tag.as_deref().unwrap_or("");
                    cs.push_str(&format!(
                        "        case \"{tag}\": {}\n",
                        swift_child_call(&c.mount)
                    ));
                }
                arg_lines.push(format!(
                    "      {port}: {{\n        switch {cond_expr} {{\n{cs}        default: EmptyView()\n        }}\n      }}"
                ));
            }
            _ => {
                if let Some(c) = sub.cases.first() {
                    arg_lines.push(format!(
                        "      {port}: {{ {} }}",
                        swift_child_call(&c.mount)
                    ));
                }
            }
        }
    }
    let mut disabled_by_prop: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for s in &m.signals {
        let (store_var, fact) = swift_store_and_fact(&s.send, &scope);
        let sig_params: Vec<String> = own_sig_map
            .and_then(|mm| mm.get(&s.signal))
            .map(|meta| meta.params.clone())
            .unwrap_or_default();
        let mut payload_parts: Vec<String> = s
            .args
            .iter()
            .map(|a| format!("{}: {}", a.field_name(), a.to_swift_expr(&scope, false)))
            .collect();
        for p in &sig_params {
            payload_parts.push(format!("{p}: {p}"));
        }
        let call = if payload_parts.is_empty() {
            format!("{store_var}.send(.{fact})")
        } else {
            format!("{store_var}.send(.{fact}({}))", payload_parts.join(", "))
        };
        let closure = if sig_params.is_empty() {
            format!("{{ {call} }}")
        } else {
            format!("{{ {} in {call} }}", sig_params.join(", "))
        };
        arg_lines.push(format!("      on{}: {closure}", cap_first(&s.signal)));
        if s.auto_disable {
            let entry = disabled_by_prop.entry(s.signal.clone()).or_default();
            let pair = (store_var.to_string(), fact.to_string());
            if !entry.contains(&pair) {
                entry.push(pair);
            }
        }
    }
    for (prop_base, sends) in disabled_by_prop {
        let cond = if sends.len() == 1 {
            format!("!{}.canAccept(.{})", sends[0].0, sends[0].1)
        } else {
            let ors: Vec<String> = sends
                .iter()
                .map(|(sv, f)| format!("{sv}.canAccept(.{f})"))
                .collect();
            format!("!({})", ors.join(" || "))
        };
        arg_lines.push(format!("      {prop_base}Disabled: {cond}"));
    }
    out.push_str(&arg_lines.join(",\n"));
    out.push_str("\n    )\n  }\n}\n\n");
}

#[cfg(test)]
mod react_mount_tests {
    use super::*;

    #[test]
    fn react_mounts_emit_zero_any_and_support_multi_machine_scopes() {
        let dir = std::env::temp_dir().join(format!(
            "dotwork-react-mounts-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let plan_json = r#"{
          "schema": "topology.v1",
          "name": "settings",
          "mounts": [
            {
              "component": "SettingsShell",
              "machines": ["auth.flow", "keys.flow"],
              "bindings": [
                { "port": "title", "from": "auth.ui.title" },
                { "port": "docsHref", "from": "keys.ui.docsUrl" }
              ],
              "signals": [
                { "signal": "createKey", "send": "keys.create", "args": [], "autoDisable": true },
                { "signal": "accessChanged", "send": "keys.setAccess", "args": [], "autoDisable": false }
              ],
              "each": [
                {
                  "port": "rows",
                  "from": "keys.ui.items",
                  "key": "id",
                  "arms": [
                    {
                      "target": "KeyRow",
                      "bindings": [{ "port": "label", "from": "row.name" }],
                      "signals": [{ "signal": "revoke", "send": "keys.revoke", "args": [{ "name": "id", "kind": "path", "value": "row.id" }] }]
                    }
                  ]
                }
              ],
              "submounts": []
            }
          ]
        }"#;
        let plan: TopologyPlan = serde_json::from_str(plan_json).expect("parse topology plan");
        let mut comp_sigs: CompSignalIndex = BTreeMap::new();
        let mut shell_sigs = BTreeMap::new();
        shell_sigs.insert(
            "accessChanged".to_string(),
            SignalTargetMeta {
                source_id: String::new(),
                event: "selectionChange".to_string(),
                params: vec!["key".to_string()],
                is_dom_control: false,
            },
        );
        comp_sigs.insert("SettingsShell".to_string(), shell_sigs);

        emit_react_mounts_file(&plan.name, &plan.mounts, &comp_sigs, &dir)
            .expect("emit react mounts");
        let tsx = std::fs::read_to_string(dir.join("settings.mounts.tsx"))
            .expect("read generated settings.mounts.tsx");
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            !tsx.contains(": any") && !tsx.contains("<any>") && !tsx.contains("as any"),
            "generated React mounts must contain zero `any` types:\n{tsx}"
        );
        assert!(
            tsx.contains("_get(views, \"auth\", \"ui\", \"title\")"),
            "multi-machine view binding must read nested ctx/view path:\n{tsx}"
        );
        assert!(
            tsx.contains("_safeUrl(_get(views, \"keys\", \"ui\", \"docsUrl\"))"),
            "URL-like port must wrap with _safeUrl:\n{tsx}"
        );
        assert!(
            tsx.contains("onAccessChanged: (key?: unknown) => send(\"keys.setAccess\", { key })"),
            "signal param must be typed as unknown, never any:\n{tsx}"
        );
        assert!(
            tsx.contains("createKeyDisabled: !canAccept(\"keys.create\")"),
            "auto-disable must wire through canAccept:\n{tsx}"
        );
        assert!(
            tsx.contains("auth: { ui: _readView(_ctx_auth, \"ui\") }")
                && tsx.contains("keys: { ui: _readView(_ctx_keys, \"ui\") }"),
            "multi-machine snapshot must preserve per-context view namespaces:\n{tsx}"
        );
    }

    #[test]
    fn react_mounts_omit_unused_helpers_and_ctx_and_subscribe_viewless_multi_machine() {
        let dir = std::env::temp_dir().join(format!(
            "dotwork-react-mounts-edge-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        // Case 1: Viewless literal-arg-only mount must omit _get/_list/_safeUrl/_readView/_subView
        let viewless_json = r#"{
          "schema": "topology.v1",
          "name": "actionbar",
          "mounts": [
            {
              "component": "ActionBar",
              "machines": ["actions.flow"],
              "bindings": [],
              "signals": [
                { "signal": "reset", "send": "reset", "args": [{ "name": "scope", "kind": "str", "value": "all" }], "autoDisable": true }
              ],
              "each": [],
              "submounts": []
            }
          ]
        }"#;
        let viewless: TopologyPlan = serde_json::from_str(viewless_json).expect("parse viewless");
        emit_react_mounts_file(&viewless.name, &viewless.mounts, &BTreeMap::new(), &dir)
            .expect("emit viewless");
        let v_tsx = std::fs::read_to_string(dir.join("actionbar.mounts.tsx"))
            .expect("read actionbar.mounts.tsx");
        assert!(
            !v_tsx.contains("function _get(")
                && !v_tsx.contains("function _list(")
                && !v_tsx.contains("function _safeUrl(")
                && !v_tsx.contains("function _readView(")
                && !v_tsx.contains("function _subView("),
            "viewless literal-arg mount must emit zero unused helpers:\n{v_tsx}"
        );
        assert!(
            v_tsx.contains("export function ActionBarScreen({ send, canAccept, Components }:"),
            "viewless mount must not destructure unused `views` or `ctx`:\n{v_tsx}"
        );

        // Case 2: Multi-machine where `keys` has no bound views (only canAccept) + 2-level nested `when` without nested machine
        let nested_json = r#"{
          "schema": "topology.v1",
          "name": "nested",
          "mounts": [
            {
              "component": "Shell",
              "machines": ["auth.flow", "keys.flow"],
              "bindings": [{ "port": "title", "from": "auth.ui.title" }],
              "signals": [{ "signal": "createKey", "send": "keys.create", "args": [], "autoDisable": true }],
              "each": [],
              "submounts": [
                {
                  "port": "body",
                  "kind": "when",
                  "from": "auth.ui.signedIn",
                  "cases": [
                    {
                      "tag": null,
                      "mount": {
                        "component": "Inner",
                        "machines": [],
                        "bindings": [],
                        "signals": [],
                        "each": [],
                        "submounts": [
                          {
                            "port": "badge",
                            "kind": "when",
                            "from": "auth.ui.verified",
                            "cases": [
                              {
                                "tag": null,
                                "mount": {
                                  "component": "VerifiedBadge",
                                  "machines": [],
                                  "bindings": [],
                                  "signals": [],
                                  "each": [],
                                  "submounts": []
                                }
                              }
                            ]
                          }
                        ]
                      }
                    }
                  ]
                }
              ]
            }
          ]
        }"#;
        let nested: TopologyPlan = serde_json::from_str(nested_json).expect("parse nested");
        emit_react_mounts_file(&nested.name, &nested.mounts, &BTreeMap::new(), &dir)
            .expect("emit nested");
        let n_tsx = std::fs::read_to_string(dir.join("nested.mounts.tsx"))
            .expect("read nested.mounts.tsx");
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            !n_tsx.contains("ctx?: RailContextInput"),
            "nested when-submounts with zero nested machines must not accept or pass unused ctx:\n{n_tsx}"
        );
        assert!(
            n_tsx.contains("_ctx_keys && typeof _ctx_keys.subscribe === \"function\" ? _ctx_keys.subscribe(bump) : () => {}"),
            "multi-machine mount must subscribe to viewless machine (`keys`) so canAccept stays reactive:\n{n_tsx}"
        );
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn react_mount_or_merges_explicit_disabled_prop_on_root_and_each_arm() {
        let mount = MountPlan {
            component: "ApprovalCard".into(),
            machine: Some("review.flow".into()),
            machines: vec!["review.flow".into()],
            bindings: vec![
                BindingSpec {
                    port: "title".into(),
                    from: "ui.title".into(),
                },
                BindingSpec {
                    port: "approveDisabled".into(),
                    from: "ui.isLocked".into(),
                },
            ],
            signals: vec![SignalSpec {
                signal: "approve".into(),
                send: "approveRequested".into(),
                args: vec![],
                auto_disable: true,
            }],
            each: vec![EachPlan {
                port: "items".into(),
                from: "ui.items".into(),
                key: "id".into(),
                match_field: None,
                arms: vec![EachArmPlan {
                    tag: None,
                    target: "ApprovalRow".into(),
                    bindings: vec![BindingSpec {
                        port: "deleteDisabled".into(),
                        from: "row.isProtected".into(),
                    }],
                    signals: vec![SignalSpec {
                        signal: "delete".into(),
                        send: "deleteRow".into(),
                        args: vec![],
                        auto_disable: true,
                    }],
                }],
            }],
            submounts: vec![],
        };
        let mut out = String::new();
        let scope = MountCtxScope::default();
        let comp_sigs = CompSignalIndex::new();
        emit_react_mount_screen("review", &mount, &scope, true, &comp_sigs, &mut out);

        assert_eq!(
            out.matches("approveDisabled:").count(),
            1,
            "root approveDisabled must appear exactly once:\n{out}"
        );
        assert!(
            out.contains("approveDisabled: Boolean(_get(views, \"ui\", \"isLocked\")) || (!canAccept(\"approveRequested\")),"),
            "root approveDisabled should OR-merge explicit binding and machine gate:\n{out}"
        );
        assert_eq!(
            out.matches("deleteDisabled:").count(),
            1,
            "each-arm deleteDisabled must appear exactly once:\n{out}"
        );
        assert!(
            out.contains("deleteDisabled: Boolean(_get(row, \"isProtected\")) || (!canAccept(\"deleteRow\"))"),
            "each-arm deleteDisabled should OR-merge explicit binding and machine gate:\n{out}"
        );
    }
}

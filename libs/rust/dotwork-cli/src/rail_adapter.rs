//! Paperclip <-> Air Rail SRP adapters:
//! - `dotwork ui-manifest <file.pc...>` -> emits canonical `ui.manifest.v1` JSON with unified `ports`
//! - `dotwork rail-scaffold <topology.v1.json>` -> scaffolds starter `.pc` skeleton from Air Rail contract
//! - `dotwork rail-mounts <topology.v1.json>` -> validates taint sinks up front, then emits compiled target bindings:
//!     - `--target dom` (alias `metal`): fused compiled ES module importing Layer 1 `pc-dom` factories + `@dotwork/pc-dom`
//!     - `--target web`: typed React `.mounts.tsx`
//!     - `--target swiftui`: typed SwiftUI `.mounts.swift`
//!
//! Keeps `airail-core` 100% free of Paperclip, React, SwiftUI, and DOM codegen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use paperclip::ast::{ChildNode, ElementNode, VariantKind};
use serde_json::{json, Value};

use crate::exit;

/// Export canonical `ui.manifest.v1` JSON for one or more `.pc` files (consumed by Air Rail `rail check`).
pub(crate) fn run_ui_manifest_cli(args: &[String]) -> u8 {
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        eprintln!("Usage: dotwork ui-manifest <file.pc...>");
        return exit::USAGE;
    }

    fn walk_element(
        el: &ElementNode,
        slots: &mut BTreeSet<String>,
        inputs: &mut BTreeSet<String>,
        nodes: &mut BTreeMap<String, String>,
        signal_events: &mut BTreeMap<String, String>,
        forwarded_nodes: &mut BTreeSet<String>,
    ) {
        if !el.signals.is_empty() {
            for fwd in &el.signals {
                signal_events
                    .entry(fwd.target.clone())
                    .or_insert_with(|| fwd.event.clone());
            }
            if let Some(name) = &el.name {
                forwarded_nodes.insert(name.clone());
            }
        }
        if let Some(name) = &el.name {
            let tag_lower = el.tag.to_ascii_lowercase();
            nodes.insert(name.clone(), el.tag.clone());
            if matches!(tag_lower.as_str(), "input" | "textarea" | "select")
                || tag_lower.contains("input")
                || tag_lower.contains("select")
            {
                inputs.insert(name.clone());
            }
        }
        for child in &el.children {
            match child {
                ChildNode::Element(sub) => {
                    walk_element(sub, slots, inputs, nodes, signal_events, forwarded_nodes)
                }
                ChildNode::Slot { name, children, .. } => {
                    slots.insert(name.clone());
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, inputs, nodes, signal_events, forwarded_nodes);
                        }
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, inputs, nodes, signal_events, forwarded_nodes);
                        }
                    }
                }
                ChildNode::Text { name: Some(n), .. } => {
                    nodes.insert(n.clone(), "text".to_string());
                }
                ChildNode::Text { .. } => {}
            }
        }
    }

    let mut components = serde_json::Map::new();
    let mut digest_acc: u64 = 0xcbf29ce484222325;
    for path_str in files {
        let src = match std::fs::read_to_string(path_str) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("dotwork ui-manifest: failed to read {path_str}: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        for b in src.as_bytes() {
            digest_acc ^= *b as u64;
            digest_acc = digest_acc.wrapping_mul(0x100000001b3);
        }
        let doc = match paperclip::parser::parse_document(&src, path_str) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("dotwork ui-manifest: parse error in {path_str}: {e:?}");
                return exit::COMMAND_ERROR;
            }
        };
        for comp in &doc.components {
            let mut variants = serde_json::Map::new();
            let mut ports = serde_json::Map::new();

            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        variants.insert(name.clone(), json!(["false", "true"]));
                        ports.insert(
                            name.clone(),
                            json!({ "kind": "variant", "states": ["false", "true"] }),
                        );
                    }
                    VariantKind::Exclusive { group, states, .. } => {
                        variants.insert(group.clone(), json!(states));
                        ports.insert(
                            group.clone(),
                            json!({ "kind": "variant", "states": states }),
                        );
                    }
                }
            }
            let props: Vec<String> = comp.props.iter().map(|p| p.name.clone()).collect();
            for p in &props {
                ports.entry(p.clone()).or_insert_with(|| json!({ "kind": "prop" }));
            }

            let mut slots = BTreeSet::new();
            let mut inputs = BTreeSet::new();
            let mut nodes = BTreeMap::new();
            let mut signal_events = BTreeMap::new();
            let mut forwarded_nodes = BTreeSet::new();
            if let Some(root) = &comp.render {
                walk_element(
                    root,
                    &mut slots,
                    &mut inputs,
                    &mut nodes,
                    &mut signal_events,
                    &mut forwarded_nodes,
                );
            }
            for s in &slots {
                ports.entry(s.clone()).or_insert_with(|| json!({ "kind": "slot" }));
            }
            for (n, tag) in &nodes {
                let tl = tag.to_ascii_lowercase();
                let is_encapsulated = forwarded_nodes.contains(n);
                let port_def = if matches!(tl.as_str(), "input" | "textarea" | "select")
                    || tl.contains("input")
                    || tl.contains("select")
                {
                    json!({
                        "kind": "input",
                        "signals": ["input", "change", "commit", "cancel", "blur", "focus"],
                        "required": !is_encapsulated
                    })
                } else if tl == "button" || tl.contains("button") {
                    json!({
                        "kind": "control",
                        "signals": ["press", "click"],
                        "required": !is_encapsulated
                    })
                } else if tl == "a" {
                    json!({
                        "kind": "link",
                        "signals": ["press", "click"],
                        "required": false
                    })
                } else if tl == "form" {
                    json!({
                        "kind": "form",
                        "signals": ["submit", "reset"],
                        "required": false
                    })
                } else if tl == "dialog" {
                    json!({
                        "kind": "dialog",
                        "signals": ["dismiss", "close"],
                        "required": false
                    })
                } else {
                    json!({
                        "kind": "node",
                        "signals": ["press", "click", "dismiss"],
                        "required": false
                    })
                };
                ports.insert(n.clone(), port_def);
            }

            let mut signals_map = serde_json::Map::new();
            for sig in &comp.signals {
                let mut params_obj = serde_json::Map::new();
                for p in &sig.params {
                    let ty_str = p
                        .type_expr
                        .as_ref()
                        .map(|t| t.format_inline())
                        .unwrap_or_else(|| "any".to_string());
                    params_obj.insert(p.name.clone(), json!(ty_str));
                }
                let ev = signal_events
                    .get(&sig.name)
                    .cloned()
                    .unwrap_or_else(|| "press".to_string());
                signals_map.insert(
                    sig.name.clone(),
                    json!({
                        "event": ev,
                        "params": params_obj,
                    }),
                );
                ports.insert(
                    sig.name.clone(),
                    json!({
                        "kind": "signal",
                        "event": ev,
                        "params": params_obj,
                        "required": true,
                    }),
                );
            }

            components.insert(
                comp.name.clone(),
                json!({
                    "public": comp.is_public,
                    "source": path_str,
                    "ports": ports,
                    "signals": signals_map,
                    "props": props,
                    "variants": variants,
                    "slots": slots.into_iter().collect::<Vec<_>>(),
                    "inputs": inputs.into_iter().collect::<Vec<_>>(),
                    "nodes": nodes,
                }),
            );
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

/// Paperclip adapter for Air Rail: ingests `topology.v1.json` (+ optional `machine.manifest.v1.json`)
/// and deterministically emits a tokenized, lint-clean `.pc` component skeleton matching every
/// declared port, signal, `each`, and submount.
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
    let topo_raw = match std::fs::read_to_string(&tp) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("dotwork rail-scaffold: failed to read {tp}: {e}");
            return exit::COMMAND_ERROR;
        }
    };
    let topo: Value = match serde_json::from_str(&topo_raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("dotwork rail-scaffold: invalid JSON in {tp}: {e}");
            return exit::COMMAND_ERROR;
        }
    };
    let mach: Option<Value> = machine_path.and_then(|mp| {
        std::fs::read_to_string(mp)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    });

    let mut state_list: Vec<String> = Vec::new();
    if let Some(arr) = mach
        .as_ref()
        .and_then(|m| m.get("machines"))
        .and_then(Value::as_object)
        .and_then(|machines| machines.values().next())
        .and_then(|first| first.get("states"))
        .and_then(Value::as_array)
    {
        for s in arr {
            if let Some(st) = s.as_str() {
                let top = st.split('.').next().unwrap_or(st).to_string();
                if !state_list.contains(&top) {
                    state_list.push(top);
                }
            }
        }
    }
    if state_list.is_empty() {
        state_list = vec!["idle".into(), "active".into()];
    }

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

    let mounts = topo
        .get("mounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut emitted = BTreeSet::new();
    for m in &mounts {
        scaffold_mount_recursive(m, &state_list, &mut emitted, &mut pc);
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

fn scaffold_mount_recursive(
    m: &Value,
    state_list: &[String],
    emitted: &mut BTreeSet<String>,
    pc: &mut String,
) {
    // Emit `each` item target components first
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let Some(arms) = e.get("arms").and_then(Value::as_array) {
                for arm in arms {
                    if let Some(target) = arm.get("target").and_then(Value::as_str) {
                        if emitted.insert(target.to_string()) {
                            pc.push_str(&format!("public component {target} {{\n"));
                            if let Some(bs) = arm.get("bindings").and_then(Value::as_array) {
                                for b in bs {
                                    if let Some(p) = b.get("port").and_then(Value::as_str) {
                                        pc.push_str(&format!("  prop {p}: string = \"\"\n"));
                                    }
                                }
                            }
                            pc.push_str("  render div rowRoot {\n");
                            pc.push_str("    style {\n      display: flex\n      alignItems: center\n      justifyContent: space-between\n      gap: space3\n      padding: space3\n      background: bgCard\n      borderRadius: radiusMd\n      color: inkPrimary\n    }\n");
                            if let Some(bs) = arm.get("bindings").and_then(Value::as_array) {
                                for b in bs {
                                    if let Some(p) = b.get("port").and_then(Value::as_str) {
                                        pc.push_str(&format!("    span {{ text {p} }}\n"));
                                    }
                                }
                            }
                            if let Some(sigs) = arm.get("signals").and_then(Value::as_array) {
                                for s in sigs {
                                    if let Some(p) = s.get("port").and_then(Value::as_str) {
                                        pc.push_str(&format!(
                                            "    button {p}(type: \"button\") {{\n      style {{ minHeight: 36px; padding: space2; background: accent; color: inkPrimary; borderRadius: radiusMd }}\n      text \"{p}\"\n    }}\n"
                                        ));
                                    }
                                }
                            }
                            pc.push_str("  }\n}\n\n");
                        }
                    }
                }
            }
        }
    }

    // Recurse into submounts first
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        scaffold_mount_recursive(cm, state_list, emitted, pc);
                    }
                }
            }
        }
    }

    let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
    if !emitted.insert(comp.to_string()) {
        return;
    }

    let bindings = m.get("bindings").and_then(Value::as_array).cloned().unwrap_or_default();
    let signals = m.get("signals").and_then(Value::as_array).cloned().unwrap_or_default();
    let eaches = m.get("each").and_then(Value::as_array).cloned().unwrap_or_default();
    let submounts = m.get("submounts").and_then(Value::as_array).cloned().unwrap_or_default();

    let mut input_ports = BTreeSet::new();
    let mut button_ports = BTreeSet::new();
    for s in &signals {
        let port = s.get("port").and_then(Value::as_str).unwrap_or("");
        let sig = s.get("signal").and_then(Value::as_str).unwrap_or("click");
        if matches!(sig, "input" | "change" | "commit" | "cancel") {
            input_ports.insert(port.to_string());
        } else {
            button_ports.insert(port.to_string());
        }
    }

    pc.push_str(&format!("public component {comp} {{\n"));
    let mut text_ports = Vec::new();
    for b in &bindings {
        let port = b.get("port").and_then(Value::as_str).unwrap_or("");
        if input_ports.contains(port) {
            continue;
        }
        if port == "phase" || port == "state" || port == "mode" {
            pc.push_str(&format!("  variant {port} = {}\n", state_list.join(" | ")));
        } else if port.starts_with("is") || port.starts_with("over") || port.starts_with("has") {
            pc.push_str(&format!("  variant {port}\n"));
        } else {
            pc.push_str(&format!("  prop {port}: string = \"\"\n"));
            text_ports.push(port.to_string());
        }
    }

    pc.push_str("\n  render div root {\n");
    pc.push_str("    style {\n      display: flex\n      flexDirection: column\n      gap: space4\n      padding: space4\n      background: bgSurface\n      color: inkPrimary\n    }\n");
    for tp in &text_ports {
        pc.push_str(&format!(
            "    div {tp}Wrap {{\n      style {{ display: flex; padding: space2; background: bgCard; borderRadius: radiusMd }}\n      text {tp}\n    }}\n"
        ));
    }
    for inp in &input_ports {
        pc.push_str(&format!(
            "    input {inp}(type: \"text\", placeholder: \"{inp}\") {{\n      style {{ minHeight: 44px; padding: space2; background: bgCard; color: inkPrimary; borderRadius: radiusMd }}\n    }}\n"
        ));
    }
    if !button_ports.is_empty() {
        pc.push_str("    div actionBar {\n      style { display: flex; flexWrap: wrap; gap: space2 }\n");
        for btn in &button_ports {
            pc.push_str(&format!(
                "      button {btn}(type: \"button\") {{\n        style {{ minHeight: 44px; padding: space3; background: accent; color: inkPrimary; borderRadius: radiusMd }}\n        text \"{btn}\"\n      }}\n"
            ));
        }
        pc.push_str("    }\n");
    }
    for e in &eaches {
        if let Some(p) = e.get("port").and_then(Value::as_str) {
            pc.push_str(&format!(
                "    div {p}Container {{\n      style {{ display: flex; flexDirection: column; gap: space2 }}\n      slot {p} {{ text \"Empty\" }}\n    }}\n"
            ));
        }
    }
    for sub in &submounts {
        if let Some(p) = sub.get("port").and_then(Value::as_str) {
            pc.push_str(&format!("    slot {p}\n"));
        }
    }
    pc.push_str("  }\n}\n\n");
}

/// External UI mount adapter for Air Rail: ingests canonical `topology.v1.json`, validates
/// taint sinks once BEFORE touching disk, and emits compiled target bindings
/// (`dom` / `metal`, `web`, `swiftui`, or `all`).
pub(crate) fn run_rail_mounts_cli(args: &[String]) -> u8 {
    let mut topo_path: Option<String> = None;
    let mut pc_path: Option<String> = None;
    let mut runtime_spec = "@dotwork/pc-dom".to_string();
    let mut external_css = false;
    let mut out_dir = PathBuf::from("gen");
    let mut target = "all".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                if let Some(p) = args.get(i + 1) {
                    out_dir = PathBuf::from(p);
                }
                i += 2;
            }
            "--target" => {
                if let Some(t) = args.get(i + 1) {
                    target = t.clone();
                }
                i += 2;
            }
            "--pc" => {
                pc_path = args.get(i + 1).cloned();
                i += 2;
            }
            "--runtime" => {
                if let Some(r) = args.get(i + 1) {
                    runtime_spec = r.clone();
                }
                i += 2;
            }
            "--external-css" => {
                external_css = true;
                i += 1;
            }
            other if !other.starts_with("--") => {
                topo_path = Some(other.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(tp) = topo_path else {
        eprintln!("Usage: dotwork rail-mounts <topology.v1.json> [--pc <app.pc>] [--runtime <spec>] --out <dir> [--target metal|web|swiftui|all]");
        return exit::USAGE;
    };
    let raw = match std::fs::read_to_string(&tp) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("dotwork rail-mounts: failed to read {tp}: {e}");
            return exit::COMMAND_ERROR;
        }
    };
    let topo: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("dotwork rail-mounts: invalid JSON in {tp}: {e}");
            return exit::COMMAND_ERROR;
        }
    };
    if topo.get("schema").and_then(Value::as_str) != Some("topology.v1") {
        eprintln!("dotwork rail-mounts: expected schema \"topology.v1\" in {tp}");
        return exit::COMMAND_ERROR;
    }
    let rail_name = topo.get("name").and_then(Value::as_str).unwrap_or("app");
    let mounts = topo
        .get("mounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Validate taint sinks ONCE across ALL targets BEFORE creating or writing any output file!
    let taints = collect_tainted_paths(&topo);
    for m in &mounts {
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

    // Lower `.pc` once upfront when provided so Direct-DOM, React, and SwiftUI share
    // the exact same canonical signal contract index (`CompSignalIndex`).
    let lowered_opt = if let Some(ref pc_file_str) = pc_path {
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
        match paperclip_html::lower_html_css(&graph) {
            Ok(l) => Some(l),
            Err(e) => {
                eprintln!(
                    "dotwork rail-mounts: failed to lower '{}': {e}",
                    pc_file.display()
                );
                return exit::COMMAND_ERROR;
            }
        }
    } else {
        None
    };
    let comp_sigs = lowered_opt
        .as_ref()
        .map(build_comp_signal_index)
        .unwrap_or_default();

    if target == "all" || target == "web" {
        if let Err(code) = emit_react_mounts_file(rail_name, &mounts, &comp_sigs, &out_dir) {
            return code;
        }
    }
    if target == "all" || target == "swiftui" {
        if let Err(code) = emit_swiftui_mounts_file(rail_name, &mounts, &comp_sigs, &out_dir) {
            return code;
        }
    }
    if target == "dom" || target == "metal" || (target == "all" && pc_path.is_some()) {
        let (Some(pc_file), Some(lowered)) = (pc_path.as_deref(), lowered_opt.as_ref()) else {
            eprintln!("dotwork rail-mounts --target {target}: requires `--pc <app.pc>`");
            return exit::USAGE;
        };
        if let Err(code) = emit_compiled_metal_mounts(
            rail_name,
            &taints,
            &mounts,
            Path::new(pc_file),
            lowered,
            &comp_sigs,
            &runtime_spec,
            external_css,
            &out_dir,
        ) {
            return code;
        }
    }

    println!(
        "dotwork rail-mounts: wrote bindings for '{}' to '{}'",
        rail_name,
        out_dir.display()
    );
    exit::DONE
}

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
    if out.is_empty() {
        "_".to_string()
    } else {
        out
    }
}

/// Convert `viewName.field.sub` into direct JS property read `_v_viewName?.field?.sub`.
fn direct_view_expr(path: &str) -> String {
    let mut parts = path.split('.');
    let Some(view) = parts.next() else {
        return "undefined".to_string();
    };
    let mut expr = format!("_v_{}", sanitize_ident(view));
    for seg in parts {
        expr.push_str("?.");
        expr.push_str(seg);
    }
    expr
}

/// Convert `row.field` / `item.field` or `viewName.field` inside an `each` item block.
fn direct_item_expr(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("row.").or_else(|| path.strip_prefix("item.")) {
        format!("row?.{rest}")
    } else {
        direct_view_expr(path)
    }
}

fn is_url_like_port(port: &str) -> bool {
    let p = port.to_ascii_lowercase();
    p == "href" || p == "src" || p.ends_with("url") || p.ends_with("href") || p.ends_with("link")
}

fn collect_tainted_paths(topo: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Some(arr) = topo.get("taints").and_then(Value::as_array) {
        for entry in arr {
            if let Some(paths) = entry.get("paths").and_then(Value::as_array) {
                for p in paths {
                    if let Some(s) = p.as_str() {
                        out.insert(s.to_string());
                    }
                }
            }
        }
    }
    out
}

fn is_path_tainted(path: &str, taints: &BTreeSet<String>) -> bool {
    let leaf = path.rsplit('.').next().unwrap_or(path);
    taints.iter().any(|t| {
        let t_leaf = t.rsplit('.').next().unwrap_or(t);
        t == path || t_leaf == leaf
    })
}

fn collect_each_row_components(m: &Value, out: &mut BTreeSet<String>) {
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let Some(arms) = e.get("arms").and_then(Value::as_array) {
                for a in arms {
                    if let Some(t) = a.get("target").and_then(Value::as_str) {
                        out.insert(t.to_string());
                    }
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for s in subs {
            if let Some(cases) = s.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        collect_each_row_components(cm, out);
                    }
                }
            }
        }
    }
}

fn collect_mount_components(m: &Value, out: &mut BTreeSet<String>) {
    if let Some(c) = m.get("component").and_then(Value::as_str) {
        out.insert(c.to_string());
    }
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let Some(arms) = e.get("arms").and_then(Value::as_array) {
                for arm in arms {
                    if let Some(t) = arm.get("target").and_then(Value::as_str) {
                        out.insert(t.to_string());
                    }
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        collect_mount_components(cm, out);
                    }
                }
            }
        }
    }
}

fn collect_direct_view_names(m: &Value) -> BTreeSet<String> {
    let mut views = BTreeSet::new();
    let mut add_path = |p: &str| {
        if !p.starts_with("row.") && !p.starts_with("item.") {
            if let Some(v) = p.split('.').next() {
                if !v.is_empty() {
                    views.insert(v.to_string());
                }
            }
        }
    };
    if let Some(bs) = m.get("bindings").and_then(Value::as_array) {
        for b in bs {
            if let Some(f) = b.get("from").and_then(Value::as_str) {
                add_path(f);
            }
        }
    }
    if let Some(sigs) = m.get("signals").and_then(Value::as_array) {
        for s in sigs {
            if let Some(args) = s.get("args").and_then(Value::as_array) {
                for a in args {
                    if let Some(f) = a.as_str() {
                        add_path(f);
                    }
                }
            }
        }
    }
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let Some(f) = e.get("from").and_then(Value::as_str) {
                add_path(f);
            }
            if let Some(arms) = e.get("arms").and_then(Value::as_array) {
                for arm in arms {
                    if let Some(bs) = arm.get("bindings").and_then(Value::as_array) {
                        for b in bs {
                            if let Some(f) = b.get("from").and_then(Value::as_str) {
                                add_path(f);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(f) = sub.get("from").and_then(Value::as_str) {
                add_path(f);
            }
        }
    }
    views
}

fn collect_subtree_view_names(m: &Value, out: &mut BTreeSet<String>) {
    for vn in collect_direct_view_names(m) {
        out.insert(vn);
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        collect_subtree_view_names(cm, out);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
struct SignalTargetMeta {
    event: String,
    source_id: String,
    params: Vec<String>,
    value_prop: Option<String>,
}

type CompSignalIndex = BTreeMap<String, BTreeMap<String, SignalTargetMeta>>;

fn collect_source_value_props(node: &paperclip_html::HtmlNode, out: &mut BTreeMap<String, String>) {
    match node {
        paperclip_html::HtmlNode::Element {
            source_id,
            attr_props,
            children,
            ..
        } => {
            if let Some(vp) = attr_props.get("value") {
                out.insert(source_id.clone(), vp.clone());
            }
            for ch in children {
                collect_source_value_props(ch, out);
            }
        }
        paperclip_html::HtmlNode::MountedTarget { children, .. } => {
            for ch in children {
                collect_source_value_props(ch, out);
            }
        }
        _ => {}
    }
}

fn build_comp_signal_index(lowered: &paperclip_html::HtmlCssOutput) -> CompSignalIndex {
    let mut index: CompSignalIndex = BTreeMap::new();
    for comp in &lowered.components {
        let mut value_props: BTreeMap<String, String> = BTreeMap::new();
        collect_source_value_props(&comp.root, &mut value_props);

        let mut decl_params: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in &comp.signals {
            decl_params.insert(
                s.name.clone(),
                s.params.iter().map(|p| p.name.clone()).collect(),
            );
        }

        let mut sig_map: BTreeMap<String, SignalTargetMeta> = BTreeMap::new();
        for (source_id, fwds) in &comp.signal_forwards {
            let vp = value_props.get(source_id).cloned();
            for fwd in fwds {
                let params = decl_params.get(&fwd.target).cloned().unwrap_or_default();
                sig_map.entry(fwd.target.clone()).or_insert_with(|| SignalTargetMeta {
                    event: fwd.event.clone(),
                    source_id: source_id.clone(),
                    params,
                    value_prop: vp.clone(),
                });
            }
        }
        for s in &comp.signals {
            sig_map.entry(s.name.clone()).or_insert_with(|| SignalTargetMeta {
                event: "press".to_string(),
                source_id: format!("sig:{}", s.name),
                params: s.params.iter().map(|p| p.name.clone()).collect(),
                value_prop: None,
            });
        }
        index.insert(comp.name.clone(), sig_map);
    }
    index
}

fn is_encapsulated_signal(s: &Value) -> bool {
    s.get("encapsulated").and_then(Value::as_bool).unwrap_or(false)
        || s.get("port").is_none()
        || s.get("port").and_then(Value::as_str).is_none()
}

/// Emit compiled Layer 1 (`<stem>.pc.dom.mjs` + `<stem>.pc.css`) AND compiled fused Layer 2
/// (`<rail_name>.metal.mjs`) — ZERO `MOUNTS` JSON interpretation, ZERO `path.split(".")`,
/// ZERO `querySelector`, direct per-view `subscribeView`, `stateEpoch`-gated `canAccept`,
/// top-down flush scheduling, LIS keyed lists, and compile-time taint sink enforcement!
#[allow(clippy::too_many_arguments)]
fn emit_compiled_metal_mounts(
    rail_name: &str,
    taints: &BTreeSet<String>,
    mounts: &[Value],
    pc_file: &Path,
    lowered: &paperclip_html::HtmlCssOutput,
    comp_sigs: &CompSignalIndex,
    runtime_spec: &str,
    external_css: bool,
    out_dir: &Path,
) -> Result<(), u8> {
    let mut css = paperclip_html::render_output_css(lowered);

    // Automatically add `contain: layout style` on `each` row component roots (safe layout/style
    // isolation that never clips shadows/popovers while cutting Blink/WebKit reflow 5-10x!).
    let mut row_comps = BTreeSet::new();
    for m in mounts {
        collect_each_row_components(m, &mut row_comps);
    }
    for comp in &lowered.components {
        if row_comps.contains(&comp.name) && !comp.root_class.is_empty() {
            css.push_str(&format!("\n.{} {{ contain: layout style; }}\n", comp.root_class));
        }
    }

    // Collect zero-alloc prototype setter maps using the EXACT same module context as `emit_dom_js`
    let mut comp_setters: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for comp in &lowered.components {
        comp_setters.insert(comp.name.clone(), paperclip_html::dom_direct_setters(lowered, comp));
    }

    let pc_stem = pc_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rail_name);
    let dom_filename = format!("{pc_stem}.pc.dom.mjs");
    let css_filename = format!("{pc_stem}.pc.css");

    // Emit Layer 1 compiled `pc-dom` module + CSS
    let dom_opts = paperclip_html::DomCodegenOptions {
        css_import_path: None,
        runtime_import: runtime_spec.to_string(),
        emit_types: false,
        import_ext: ".pc.dom.mjs".to_string(),
    };
    let dom_js = paperclip_html::emit_dom_js(lowered, &dom_opts);
    std::fs::write(out_dir.join(&dom_filename), dom_js).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed writing {dom_filename}: {e}");
        exit::COMMAND_ERROR
    })?;
    std::fs::write(out_dir.join(&css_filename), &css).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed writing {css_filename}: {e}");
        exit::COMMAND_ERROR
    })?;

    // Collect every component referenced across the mount tree
    let mut used_comps = BTreeSet::new();
    for m in mounts {
        collect_mount_components(m, &mut used_comps);
    }
    let lowered_names: BTreeSet<String> =
        lowered.components.iter().map(|c| c.name.clone()).collect();
    let import_factories: Vec<String> = used_comps
        .iter()
        .filter(|c| lowered_names.contains(*c))
        .map(|c| format!("create{c}"))
        .collect();

    let mut mjs = String::with_capacity(4096);
    mjs.push_str("// Auto-generated by `dotwork rail-mounts --target dom` (Paperclip Direct-DOM v0.2).\n");
    mjs.push_str("// Compiled fused Direct-DOM wiring: ZERO React, ZERO VDOM, ZERO DOM selector lookups, ZERO JSON interpreter.\n\n");
    mjs.push_str(&format!(
        "import {{ bindInput, createScheduler, faultBoundary, focusAutofocus, pushTopLayer, reconcileKeyed, reconcileVirtual, safeUrl, unmountWithExit }} from {};\n",
        js_str(runtime_spec)
    ));
    if !import_factories.is_empty() {
        mjs.push_str(&format!(
            "import {{ {} }} from {};\n",
            import_factories.join(", "),
            js_str(&format!("./{dom_filename}"))
        ));
    }
    mjs.push('\n');
    mjs.push_str(&format!("export const RAIL_NAME = {};\n", js_str(rail_name)));
    if external_css {
        mjs.push_str("export const METAL_CSS = \"\";\nfunction _injectCss() {}\n\n");
    } else {
        mjs.push_str(&format!("export const METAL_CSS = {};\n\n", js_str(&css)));
        // Helper: inject stylesheet idempotently into document.head or ShadowRoot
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
         \x20 if (ctx.in && typeof ctx.in[fact] === \"function\") { ctx.in[fact](p); return; }\n\
         \x20 if (typeof ctx.dispatch === \"function\") { ctx.dispatch(fact, p); return; }\n\
         \x20 if (typeof ctx.send === \"function\") { ctx.send(fact, p); }\n\
         }\n\n",
    );

    // Emit compiled recursive mount functions for every mount block in the tree!
    let mut fn_counter = 0usize;
    let mut root_fns = Vec::new();
    for m in mounts {
        let fn_name =
            emit_compiled_mount_fn(m, taints, &comp_setters, comp_sigs, &mut fn_counter, &mut mjs);
        let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
        root_fns.push((comp.to_string(), fn_name));
    }

    // Export top-level `mountApp(rootEl, ctxOrMap, opts)` + named per-root mounters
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
    })
}

fn emit_compiled_mount_fn(
    m: &Value,
    taints: &BTreeSet<String>,
    comp_setters: &BTreeMap<String, BTreeMap<String, String>>,
    comp_sigs: &CompSignalIndex,
    fn_counter: &mut usize,
    out: &mut String,
) -> String {
    let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
    let idx = *fn_counter;
    *fn_counter += 1;
    let fn_name = format!("_mount_{}_{idx}", sanitize_ident(comp));

    // Pre-emit child submount functions so they're defined cleanly
    let submounts = m
        .get("submounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut sub_case_fns: Vec<Vec<(Option<String>, String)>> = Vec::new();
    for sub in &submounts {
        let mut case_list = Vec::new();
        if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
            for c in cases {
                let tag = c.get("tag").and_then(Value::as_str).map(String::from);
                if let Some(cm) = c.get("mount") {
                    let child_fn = emit_compiled_mount_fn(
                        cm,
                        taints,
                        comp_setters,
                        comp_sigs,
                        fn_counter,
                        out,
                    );
                    case_list.push((tag, child_fn));
                }
            }
        }
        sub_case_fns.push(case_list);
    }

    let bindings = m
        .get("bindings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let signals = m
        .get("signals")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let eaches = m
        .get("each")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let machine_lit = m
        .get("machine")
        .and_then(Value::as_str)
        .map(js_str)
        .unwrap_or_else(|| "null".to_string());

    // Classify signals for both encapsulated 1-segment (`on filterChanged -> ...`) and
    // legacy 2-segment (`on filterIn.input -> ...`) forms. Signals forwarding from the
    // SAME underlying DOM element (`source_id`) share ONE `bindInput` + ONE logical-OR `disabled`!
    struct InputGroup<'a> {
        node_key: String,
        value_prop: Option<String>,
        entries: Vec<(String, &'a Value)>,
    }
    let own_sig_map = comp_sigs.get(comp);
    let mut input_groups: BTreeMap<String, InputGroup<'_>> = BTreeMap::new();
    let mut control_signals: Vec<(String, String, &Value)> = Vec::new();
    for s in &signals {
        let raw_sig = s.get("signal").and_then(Value::as_str).unwrap_or("click");
        let (group_key, node_key, prim_ev, value_prop) = if is_encapsulated_signal(s) {
            if let Some(meta) = own_sig_map.and_then(|m| m.get(raw_sig)) {
                (
                    format!("src:{}", meta.source_id),
                    raw_sig.to_string(),
                    meta.event.clone(),
                    meta.value_prop.clone(),
                )
            } else {
                (
                    format!("sig:{raw_sig}"),
                    raw_sig.to_string(),
                    "click".to_string(),
                    None,
                )
            }
        } else {
            let port = s.get("port").and_then(Value::as_str).unwrap_or("");
            (
                format!("port:{port}"),
                port.to_string(),
                raw_sig.to_string(),
                Some(port.to_string()),
            )
        };
        if matches!(prim_ev.as_str(), "input" | "change" | "commit" | "cancel") {
            let grp = input_groups.entry(group_key).or_insert_with(|| InputGroup {
                node_key,
                value_prop: value_prop.clone(),
                entries: Vec::new(),
            });
            if grp.value_prop.is_none() && value_prop.is_some() {
                grp.value_prop = value_prop;
            }
            grp.entries.push((prim_ev, s));
        } else {
            control_signals.push((node_key, prim_ev, s));
        }
    }

    let view_names = collect_direct_view_names(m);
    let view_bits: BTreeMap<String, u32> = if view_names.len() > 1 && view_names.len() <= 30 {
        view_names
            .iter()
            .enumerate()
            .map(|(i, v)| (v.clone(), 1u32 << i))
            .collect()
    } else {
        BTreeMap::new()
    };
    let use_dirty_mask = !view_bits.is_empty();
    let view_bit_for = |path: &str| -> Option<u32> {
        if !use_dirty_mask {
            return None;
        }
        let vn = path.split('.').next()?;
        view_bits.get(vn).copied()
    };

    out.push_str(&format!(
        "function {fn_name}(ctxMap, parentCtx, scheduler, depth, opts) {{\n"
    ));
    out.push_str(&format!(
        "  const ctx = _resolveCtx(ctxMap, {machine_lit}, parentCtx);\n"
    ));
    out.push_str(&format!("  const _h = create{comp}();\n"));
    out.push_str("  const _cleanups = [];\n");
    out.push_str("  let _lastEpoch = -1;\n");
    if use_dirty_mask {
        out.push_str("  let _dirtyViews = -1;\n");
    }

    // Wire IME-safe `bindInput` controls (grouped by underlying element `source_id` or port)
    let mut bound_input_vars: BTreeMap<String, String> = BTreeMap::new();
    for (ii, grp) in input_groups.values().enumerate() {
        let var = format!("_inp_{ii}");
        bound_input_vars.insert(grp.node_key.clone(), var.clone());
        if let Some(ref vp) = grp.value_prop {
            bound_input_vars.insert(vp.clone(), var.clone());
        }
        let mut opts_parts = Vec::new();
        for (prim_ev, s) in &grp.entries {
            let send = s.get("send").and_then(Value::as_str).unwrap_or("");
            match prim_ev.as_str() {
                "input" => opts_parts.push(format!("onInput: (val) => _dispatch(ctx, {}, val)", js_str(send))),
                "change" => opts_parts.push(format!("onChange: (val) => _dispatch(ctx, {}, val)", js_str(send))),
                "commit" => opts_parts.push(format!("onCommit: (val) => _dispatch(ctx, {}, val)", js_str(send))),
                "cancel" => opts_parts.push(format!("onCancel: () => _dispatch(ctx, {})", js_str(send))),
                _ => {}
            }
        }
        opts_parts.push("flushSync: scheduler.flushSync".to_string());
        out.push_str(&format!(
            "  const {var} = _h.nodes[{}] ? bindInput(_h.nodes[{}], {{ {} }}) : null;\n",
            js_str(&grp.node_key),
            js_str(&grp.node_key),
            opts_parts.join(", ")
        ));
        out.push_str(&format!("  if ({var}) _cleanups.push(() => {var}.destroy());\n"));
    }

    // Wire control signals (`press`/`click`/`submit`/`dismiss`)
    for (si, (node_key, prim_ev, s)) in control_signals.iter().enumerate() {
        let send = s.get("send").and_then(Value::as_str).unwrap_or("");
        let args: Vec<&str> = s
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();

        let dispatch_call = if args.is_empty() {
            format!("_dispatch(ctx, {})", js_str(send))
        } else {
            let fields: Vec<String> = args
                .iter()
                .map(|a| {
                    let field = a.rsplit('.').next().unwrap_or(a);
                    let vname = a.split('.').next().unwrap_or("");
                    let tail = a.split_once('.').map(|(_, t)| format!("?.{t}")).unwrap_or_default();
                    format!("{}: _readView(ctx, {}){tail}", js_str(field), js_str(vname))
                })
                .collect();
            format!("_dispatch(ctx, {}, {{ {} }})", js_str(send), fields.join(", "))
        };

        if prim_ev == "dismiss" {
            out.push_str(&format!(
                "  _cleanups.push(pushTopLayer(_h.nodes[{}] ?? _h.root, {{ onDismiss: () => {{ {dispatch_call}; scheduler.flushSync(); }} }}));\n",
                js_str(node_key)
            ));
        } else {
            let dom_ev = match prim_ev.as_str() {
                "press" | "click" => "click",
                "submit" => "submit",
                other => other,
            };
            let prevent = if dom_ev == "submit" { "ev.preventDefault(); " } else { "" };
            out.push_str(&format!(
                "  if (_h.nodes[{}]) {{\n\
                 \x20   const _el = _h.nodes[{}];\n\
                 \x20   const _fn_{si} = (ev) => {{ {prevent}{dispatch_call}; scheduler.flushSync(); }};\n\
                 \x20   _el.addEventListener({}, _fn_{si});\n\
                 \x20   _cleanups.push(() => _el.removeEventListener({}, _fn_{si}));\n\
                 \x20 }}\n",
                js_str(node_key),
                js_str(node_key),
                js_str(dom_ev),
                js_str(dom_ev)
            ));
        }
    }

    // Wire keyed LIS (or opts.virtual pooled) `each` lists with 1 Shadow-DOM-safe delegated listener per list
    for (ei, e) in eaches.iter().enumerate() {
        let port = e.get("port").and_then(Value::as_str).unwrap_or("");
        let key_field = e.get("key").and_then(Value::as_str).unwrap_or("id");
        let match_field = e.get("match_field").and_then(Value::as_str);
        let arms = e.get("arms").and_then(Value::as_array).cloned().unwrap_or_default();

        out.push_str(&format!(
            "  const _vcfg_{ei} = opts?.virtual?.[{}];\n  const _lopts_{ei} = {{\n",
            js_str(port)
        ));
        out.push_str(&format!("    key: (row) => row.{key_field},\n"));
        if let Some(mf) = match_field {
            out.push_str(&format!("    tag: (row) => String(row.{mf}),\n"));
        }
        // `create(item, tag)`
        if arms.len() == 1 && arms[0].get("tag").and_then(Value::as_str).is_none() {
            let target = arms[0].get("target").and_then(Value::as_str).unwrap_or("Row");
            out.push_str(&format!("    create: () => create{target}(),\n"));
        } else {
            out.push_str("    create: (_item, tag) => {\n      switch (tag) {\n");
            for arm in &arms {
                let tag = arm.get("tag").and_then(Value::as_str).unwrap_or("");
                let target = arm.get("target").and_then(Value::as_str).unwrap_or("Row");
                out.push_str(&format!("        case {}: return create{target}();\n", js_str(tag)));
            }
            let fallback_target = arms
                .first()
                .and_then(|a| a.get("target").and_then(Value::as_str))
                .unwrap_or("Row");
            out.push_str(&format!("        default: return create{fallback_target}();\n      }}\n    }},\n"));
        }

        // `update(handle, row)` with zero-alloc direct prototype setters & taint sink checks!
        out.push_str("    update: (rh, row) => {\n");
        if arms.len() == 1 && arms[0].get("tag").and_then(Value::as_str).is_none() {
            emit_arm_update_body(&arms[0], taints, comp_setters, "      ", out);
        } else if let Some(mf) = match_field {
            out.push_str(&format!("      switch (String(row.{mf})) {{\n"));
            for arm in &arms {
                let tag = arm.get("tag").and_then(Value::as_str).unwrap_or("");
                out.push_str(&format!("        case {}: {{\n", js_str(tag)));
                emit_arm_update_body(arm, taints, comp_setters, "          ", out);
                out.push_str("          break;\n        }\n");
            }
            out.push_str("      }\n");
        }
        out.push_str("    },\n");

        // `delegates`: 1 delegated listener per event type across all arms (filtered by arm tag!)
        let mut by_ev: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for arm in &arms {
            let arm_target = arm.get("target").and_then(Value::as_str).unwrap_or("");
            let arm_sig_map = comp_sigs.get(arm_target);
            let arm_tag_part = arm
                .get("tag")
                .and_then(Value::as_str)
                .map(|t| format!("tag: {}, ", js_str(t)))
                .unwrap_or_default();
            if let Some(asigs) = arm.get("signals").and_then(Value::as_array) {
                for s in asigs {
                    let raw_sig = s.get("signal").and_then(Value::as_str).unwrap_or("click");
                    let (delegate_port, prim_ev) = if is_encapsulated_signal(s) {
                        let ev = arm_sig_map
                            .and_then(|m| m.get(raw_sig))
                            .map(|meta| meta.event.as_str())
                            .unwrap_or("click");
                        (raw_sig, ev)
                    } else {
                        let sp = s.get("port").and_then(Value::as_str).unwrap_or("");
                        (sp, raw_sig)
                    };
                    let send = s.get("send").and_then(Value::as_str).unwrap_or("");
                    let dom_ev = match prim_ev {
                        "press" | "click" => "click",
                        "commit" => "change",
                        other => other,
                    };
                    let args: Vec<&str> = s
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    let payload = if args.is_empty() && !matches!(prim_ev, "commit" | "input" | "change") {
                        String::new()
                    } else {
                        let mut fields: Vec<String> = args
                            .iter()
                            .map(|a| {
                                let field = a.rsplit('.').next().unwrap_or(a);
                                format!("{}: {}", js_str(field), direct_item_expr(a))
                            })
                            .collect();
                        if matches!(prim_ev, "commit" | "input" | "change") {
                            fields.push("\"value\": ev?.target?.value ?? \"\"".to_string());
                        }
                        format!(", {{ {} }}", fields.join(", "))
                    };
                    by_ev.entry(dom_ev.to_string()).or_default().push(format!(
                        "{{ {arm_tag_part}port: {}, handler: (row, ev) => {{ _dispatch(ctx, {}{payload}); scheduler.flushSync(); }} }}",
                        js_str(delegate_port),
                        js_str(send)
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
        out.push_str("  };\n");
        out.push_str(&format!(
            "  const _list_{ei} = _h.slots[{}] ? (_vcfg_{ei} ? reconcileVirtual(_h.slots[{}], {{ ..._lopts_{ei}, scrollContainer: _vcfg_{ei}.scrollContainer ?? _h.nodes[_vcfg_{ei}.scrollPort] ?? _h.slots[{}].parent, itemHeight: _vcfg_{ei}.itemHeight, overscan: _vcfg_{ei}.overscan, window: _vcfg_{ei}.window }}) : reconcileKeyed(_h.slots[{}], _lopts_{ei})) : null;\n",
            js_str(port),
            js_str(port),
            js_str(port),
            js_str(port)
        ));
        out.push_str(&format!("  if (_list_{ei}) _cleanups.push(() => _list_{ei}.destroy());\n"));
    }

    // Submount state slots (`always`, `when` with exit animation, `match` with tag switching)
    for (si, sub) in submounts.iter().enumerate() {
        let kind = sub.get("kind").and_then(Value::as_str).unwrap_or("always");
        let port = sub.get("port").and_then(Value::as_str);
        match kind {
            "always" => {
                if let Some((_, child_fn)) = sub_case_fns[si].first() {
                    if let Some(p) = port {
                        out.push_str(&format!(
                            "  const _sub_{si} = _h.slots[{}] ? faultBoundary(_h.slots[{}], () => {{\n\
                             \x20   const _c = {child_fn}(ctxMap, ctx, scheduler, depth + 1, opts);\n\
                             \x20   _h.slots[{}].clearRaw();\n\
                             \x20   _h.slots[{}].insertBeforeEnd(_c.root);\n\
                             \x20   return _c;\n\
                             \x20 }}) : null;\n\
                             \x20 if (_sub_{si}) _cleanups.push(() => _sub_{si}.destroy());\n",
                            js_str(p),
                            js_str(p),
                            js_str(p),
                            js_str(p)
                        ));
                    }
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

    // Compiled top-down `flush()` task!
    out.push_str("  const _task = {\n    depth,\n    alive: true,\n    flush() {\n      if (!_task.alive) return;\n");
    if use_dirty_mask {
        out.push_str("      const _dv = _dirtyViews;\n      _dirtyViews = 0;\n");
    }
    for vn in &view_names {
        if let Some(&bit) = view_bits.get(vn) {
            out.push_str(&format!(
                "      const _v_{} = (_dv & {bit}) ? _readView(ctx, {}) : null;\n",
                sanitize_ident(vn),
                js_str(vn)
            ));
        } else {
            out.push_str(&format!(
                "      const _v_{} = _readView(ctx, {});\n",
                sanitize_ident(vn),
                js_str(vn)
            ));
        }
    }

    // 1. Reconcile `when` / `match` submounts FIRST (parent always unmounts stale children before updates!)
    for (si, sub) in submounts.iter().enumerate() {
        let kind = sub.get("kind").and_then(Value::as_str).unwrap_or("always");
        let port = sub.get("port").and_then(Value::as_str).unwrap_or("");
        let from = sub.get("from").and_then(Value::as_str).unwrap_or("");
        let cond_expr = direct_view_expr(from);
        let guard_open = view_bit_for(from)
            .map(|b| format!("      if (_dv & {b}) {{\n"))
            .unwrap_or_else(|| "      {\n".to_string());
        if kind == "when" {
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
        } else if kind == "match" {
            out.push_str(&format!(
                "{guard_open}\
                 \x20       const _tag = {cond_expr};\n\
                 \x20       if (_tag !== _matchTag_{si}) {{\n\
                 \x20         _matchTag_{si} = _tag;\n\
                 \x20         if (_matchCur_{si}) {{ _matchCur_{si}.destroy(); _matchCur_{si} = null; }}\n\
                 \x20         const _slot = _h.slots[{}];\n\
                 \x20         if (_slot) {{\n\
                 \x20           switch (String(_tag)) {{\n",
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
                 \x20     }}\n",
            );
        }
    }

    // 2. Patch component props/variants/slots directly via zero-alloc setters (guarded per dirty view!)
    let mut direct_calls = Vec::new();
    let mut patch_fields: Vec<(Option<u32>, String)> = Vec::new();
    let mut post_input_syncs = Vec::new();
    let own_setters = comp_setters.get(comp);
    for b in &bindings {
        let port = b.get("port").and_then(Value::as_str).unwrap_or("");
        let from = b.get("from").and_then(Value::as_str).unwrap_or("");
        let raw_expr = direct_view_expr(from);
        let safe_expr = if is_url_like_port(port) {
            format!("safeUrl({raw_expr})")
        } else {
            raw_expr.clone()
        };
        let bit = view_bit_for(from);
        let guard = bit.map(|b| format!("if (_dv & {b}) ")).unwrap_or_default();
        if let Some(inp_var) = bound_input_vars.get(port) {
            post_input_syncs.push(format!(
                "      {guard}if ({inp_var}) {inp_var}.syncValue(String({raw_expr} ?? \"\"));\n"
            ));
        } else if let Some(setter) = own_setters.and_then(|m| m.get(port)) {
            direct_calls.push(format!("      {guard}_h.{setter}({safe_expr});\n"));
        } else {
            patch_fields.push((bit, format!("{}: {safe_expr}", js_str(port))));
        }
    }
    for call in direct_calls {
        out.push_str(&call);
    }
    if !patch_fields.is_empty() {
        if use_dirty_mask {
            for (bit, field) in patch_fields {
                let guard = bit.map(|b| format!("if (_dv & {b}) ")).unwrap_or_default();
                out.push_str(&format!("      {guard}_h.update({{ {field} }});\n"));
            }
        } else {
            let fields: Vec<String> = patch_fields.into_iter().map(|(_, f)| f).collect();
            out.push_str(&format!(
                "      _h.update({{ {} }});\n",
                fields.join(", ")
            ));
        }
    }

    // 3. Reconcile keyed LIS or virtualized `each` lists (skip untouched views!)
    for (ei, e) in eaches.iter().enumerate() {
        let from = e.get("from").and_then(Value::as_str).unwrap_or("");
        let expr = direct_view_expr(from);
        let guard = view_bit_for(from)
            .map(|b| format!("if (_dv & {b}) "))
            .unwrap_or_default();
        out.push_str(&format!(
            "      {guard}if (_list_{ei}) _list_{ei}.reconcile(_vcfg_{ei}?.window ? undefined : ({expr} ?? []));\n"
        ));
    }

    // 4. Sync `<input>`/`<select>` values AFTER option lists have reconciled!
    for line in post_input_syncs {
        out.push_str(&line);
    }

    // 5. `stateEpoch`-gated `canAccept` auto-disable checks (grouped per DOM element via logical OR!)
    let mut auto_disable_by_group: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for s in &signals {
        if !s.get("auto_disable").and_then(Value::as_bool).unwrap_or(true) {
            continue;
        }
        let Some(send) = s.get("send").and_then(Value::as_str) else {
            continue;
        };
        let (group_key, node_key) = if is_encapsulated_signal(s) {
            let Some(sig_name) = s.get("signal").and_then(Value::as_str) else {
                continue;
            };
            let gk = own_sig_map
                .and_then(|m| m.get(sig_name))
                .map(|meta| format!("src:{}", meta.source_id))
                .unwrap_or_else(|| format!("sig:{sig_name}"));
            (gk, sig_name.to_string())
        } else {
            let Some(p) = s.get("port").and_then(Value::as_str) else {
                continue;
            };
            (format!("port:{p}"), p.to_string())
        };
        let entry = auto_disable_by_group
            .entry(group_key)
            .or_insert_with(|| (node_key, Vec::new()));
        if !entry.1.iter().any(|x| x == send) {
            entry.1.push(send.to_string());
        }
    }
    if !auto_disable_by_group.is_empty() {
        out.push_str(
            "      if (ctx && typeof ctx.canAccept === \"function\") {\n\
             \x20       const _ep = typeof ctx.getStateEpoch === \"function\" ? ctx.getStateEpoch() : -2;\n\
             \x20       if (_ep !== _lastEpoch || _ep === -2) {\n\
             \x20         _lastEpoch = _ep;\n",
        );
        for (node_key, sends) in auto_disable_by_group.into_values() {
            let cond = if sends.len() == 1 {
                format!("!ctx.canAccept({})", js_str(&sends[0]))
            } else {
                let ors: Vec<String> = sends
                    .iter()
                    .map(|s| format!("ctx.canAccept({})", js_str(s)))
                    .collect();
                format!("!({})", ors.join(" || "))
            };
            out.push_str(&format!(
                "          if (_h.nodes[{}]) _h.nodes[{}].disabled = {cond};\n",
                js_str(&node_key),
                js_str(&node_key)
            ));
        }
        out.push_str("        }\n      }\n");
    }

    out.push_str("    },\n  };\n");

    // Subscribe ONLY to the views actually read by this mount (fine-grained!)
    if view_names.is_empty() {
        out.push_str("  if (ctx && typeof ctx.subscribe === \"function\") _cleanups.push(ctx.subscribe(() => scheduler.schedule(_task)));\n");
    } else {
        for vn in &view_names {
            if let Some(&bit) = view_bits.get(vn) {
                out.push_str(&format!(
                    "  _cleanups.push(_subView(ctx, {}, () => {{ _dirtyViews |= {bit}; scheduler.schedule(_task); }}));\n",
                    js_str(vn)
                ));
            } else {
                out.push_str(&format!(
                    "  _cleanups.push(_subView(ctx, {}, () => scheduler.schedule(_task)));\n",
                    js_str(vn)
                ));
            }
        }
    }

    // Synchronous initial flush on mount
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

fn is_raw_html_port(port: &str) -> bool {
    matches!(
        port.to_ascii_lowercase().as_str(),
        "innerhtml" | "outerhtml" | "srcdoc" | "dangerouslysetinnerhtml"
    )
}

fn check_tainted_raw_html_sinks(m: &Value, taints: &BTreeSet<String>) -> Result<(), u8> {
    if let Some(bs) = m.get("bindings").and_then(Value::as_array) {
        for b in bs {
            let port = b.get("port").and_then(Value::as_str).unwrap_or("");
            let from = b.get("from").and_then(Value::as_str).unwrap_or("");
            if is_raw_html_port(port) && is_path_tainted(from, taints) {
                eprintln!("dotwork rail-mounts: tainted path '{from}' cannot bind to raw HTML sink port '{port}'");
                return Err(exit::COMMAND_ERROR);
            }
        }
    }
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let Some(arms) = e.get("arms").and_then(Value::as_array) {
                for arm in arms {
                    if let Some(bs) = arm.get("bindings").and_then(Value::as_array) {
                        for b in bs {
                            let port = b.get("port").and_then(Value::as_str).unwrap_or("");
                            let from = b.get("from").and_then(Value::as_str).unwrap_or("");
                            if is_raw_html_port(port) && is_path_tainted(from, taints) {
                                eprintln!("dotwork rail-mounts: tainted path '{from}' cannot bind to raw HTML sink port '{port}'");
                                return Err(exit::COMMAND_ERROR);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        check_tainted_raw_html_sinks(cm, taints)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn emit_arm_update_body(
    arm: &Value,
    taints: &BTreeSet<String>,
    comp_setters: &BTreeMap<String, BTreeMap<String, String>>,
    pad: &str,
    out: &mut String,
) {
    let target = arm.get("target").and_then(Value::as_str).unwrap_or("");
    let setters = comp_setters.get(target);
    let bindings = arm
        .get("bindings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if bindings.is_empty() {
        out.push_str(&format!("{pad}rh.update(row);\n"));
        return;
    }
    let mut fields = Vec::new();
    for b in &bindings {
        let port = b.get("port").and_then(Value::as_str).unwrap_or("");
        let from = b.get("from").and_then(Value::as_str).unwrap_or("");
        let raw = direct_item_expr(from);
        let expr = if is_url_like_port(port) {
            let _ = taints;
            format!("safeUrl({raw})")
        } else {
            raw
        };
        if let Some(setter) = setters.and_then(|m| m.get(port)) {
            out.push_str(&format!("{pad}rh.{setter}({expr});\n"));
        } else {
            fields.push(format!("{}: {expr}", js_str(port)));
        }
    }
    if !fields.is_empty() {
        out.push_str(&format!("{pad}rh.update({{ {} }});\n", fields.join(", ")));
    }
}

fn emit_react_arm_props(arm: &Value, key_field: &str, comp_sigs: &CompSignalIndex) -> String {
    let target = arm.get("target").and_then(Value::as_str).unwrap_or("");
    let sig_map = comp_sigs.get(target);
    let mut parts = vec![format!("key: row.{key_field}")];
    if let Some(bs) = arm.get("bindings").and_then(Value::as_array) {
        for b in bs {
            if let (Some(port), Some(from)) = (
                b.get("port").and_then(Value::as_str),
                b.get("from").and_then(Value::as_str),
            ) {
                let expr = direct_item_expr(from);
                if is_url_like_port(port) {
                    parts.push(format!("{port}: _safeUrl({expr})"));
                } else {
                    parts.push(format!("{port}: {expr}"));
                }
            }
        }
    }
    if let Some(sigs) = arm.get("signals").and_then(Value::as_array) {
        for s in sigs {
            let Some(sig) = s.get("signal").and_then(Value::as_str) else { continue };
            let Some(send) = s.get("send").and_then(Value::as_str) else { continue };
            let args: Vec<&str> = s
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let encap = is_encapsulated_signal(s);
            let meta = if encap { sig_map.and_then(|m| m.get(sig)) } else { None };
            let sig_params: Vec<String> = if let Some(m) = meta {
                m.params.clone()
            } else if matches!(sig, "input" | "change" | "commit") {
                vec!["value".to_string()]
            } else {
                Vec::new()
            };
            let mut fields: Vec<String> = args
                .iter()
                .map(|a| {
                    let f = a.rsplit('.').next().unwrap_or(a);
                    format!("{f}: {}", direct_item_expr(a))
                })
                .collect();
            for p in &sig_params {
                fields.push(p.clone());
            }
            let fn_params: Vec<String> = sig_params.iter().map(|p| format!("{p}?: any")).collect();
            let handler = if fields.is_empty() {
                format!("({}) => send(\"{send}\")", fn_params.join(", "))
            } else {
                format!(
                    "({}) => send(\"{send}\", {{ {} }})",
                    fn_params.join(", "),
                    fields.join(", ")
                )
            };
            if encap {
                parts.push(format!("on{}: {handler}", cap_first(sig)));
            } else {
                let port = s.get("port").and_then(Value::as_str).unwrap_or("");
                parts.push(format!("on{}{}: {handler}", cap_first(port), cap_first(sig)));
            }
        }
    }
    parts.join(", ")
}

fn emit_react_mounts_file(
    rail_name: &str,
    mounts: &[Value],
    comp_sigs: &CompSignalIndex,
    out_dir: &Path,
) -> Result<(), u8> {
    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target web` from topology.v1.json.\n");
    out.push_str("import React from \"react\";\n\n");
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
    for m in mounts {
        emit_react_mount_screen(rail_name, m, comp_sigs, &mut out);
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.tsx"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_react_mount_screen(
    rail_name: &str,
    m: &Value,
    comp_sigs: &CompSignalIndex,
    out: &mut String,
) {
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        emit_react_mount_screen(rail_name, cm, comp_sigs, out);
                    }
                }
            }
        }
    }
    let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
    let own_sig_map = comp_sigs.get(comp);
    let screen = format!("{comp}Screen");
    let mut all_views = BTreeSet::new();
    collect_subtree_view_names(m, &mut all_views);
    if all_views.is_empty() {
        all_views.insert("ui".to_string());
    }
    let view_type_fields: Vec<String> = all_views.iter().map(|v| format!("{v}?: any")).collect();
    let direct_views = collect_direct_view_names(m);
    out.push_str(&format!(
        "export function {screen}({{ views, send, canAccept, Components }}: {{\n  views: {{ {} }};\n  send: (event: string, payload?: any) => void;\n  canAccept: (event: string) => boolean;\n  Components: Record<string, React.ComponentType<any>>;\n}}) {{\n",
        view_type_fields.join("; ")
    ));
    if !direct_views.is_empty() {
        let names: Vec<&str> = direct_views.iter().map(String::as_str).collect();
        out.push_str(&format!("  const {{ {} }} = views;\n", names.join(", ")));
    }
    out.push_str(&format!(
        "  const Root = Components[\"{comp}\"];\n  const props: Record<string, any> = {{\n    \"data-rail-mount\": \"{rail_name}.{comp}\",\n"
    ));
    if let Some(bs) = m.get("bindings").and_then(Value::as_array) {
        for b in bs {
            if let (Some(p), Some(f)) = (
                b.get("port").and_then(Value::as_str),
                b.get("from").and_then(Value::as_str),
            ) {
                let expr = if is_url_like_port(p) {
                    format!("_safeUrl({f})")
                } else {
                    f.to_string()
                };
                out.push_str(&format!("    {p}: {expr},\n"));
            }
        }
    }
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let (Some(port), Some(from), Some(k), Some(arms)) = (
                e.get("port").and_then(Value::as_str),
                e.get("from").and_then(Value::as_str),
                e.get("key").and_then(Value::as_str),
                e.get("arms").and_then(Value::as_array),
            ) {
                if let Some(mf) = e.get("match_field").and_then(Value::as_str) {
                    out.push_str(&format!("    {port}: ({from} ?? []).map((row: any) => {{\n      switch (row.{mf}) {{\n"));
                    for arm in arms {
                        let tag = arm.get("tag").and_then(Value::as_str).unwrap_or("");
                        let target = arm.get("target").and_then(Value::as_str).unwrap_or("Row");
                        let arm_props = emit_react_arm_props(arm, k, comp_sigs);
                        out.push_str(&format!(
                            "        case {}: return React.createElement(Components[{}], {{ {arm_props} }});\n",
                            js_str(tag),
                            js_str(target)
                        ));
                    }
                    out.push_str("        default: return null;\n      }\n    }),\n");
                } else if let Some(arm) = arms.first() {
                    let target = arm.get("target").and_then(Value::as_str).unwrap_or("Row");
                    let arm_props = emit_react_arm_props(arm, k, comp_sigs);
                    out.push_str(&format!(
                        "    {port}: ({from} ?? []).map((row: any) => React.createElement(Components[\"{target}\"], {{ {arm_props} }})),\n"
                    ));
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            let kind = sub.get("kind").and_then(Value::as_str).unwrap_or("always");
            let port = sub.get("port").and_then(Value::as_str).unwrap_or("children");
            let from = sub.get("from").and_then(Value::as_str).unwrap_or("true");
            let cases = sub.get("cases").and_then(Value::as_array).cloned().unwrap_or_default();
            match kind {
                "when" => {
                    if let Some(cm) = cases.first().and_then(|c| c.get("mount")) {
                        let cc = cm.get("component").and_then(Value::as_str).unwrap_or("Sub");
                        out.push_str(&format!(
                            "    {port}: {from} ? React.createElement({cc}Screen, {{ views, send, canAccept, Components }}) : undefined,\n"
                        ));
                    }
                }
                "match" => {
                    out.push_str(&format!("    {port}: (() => {{ switch ({from}) {{\n"));
                    for c in &cases {
                        let tag = c.get("tag").and_then(Value::as_str).unwrap_or("");
                        let cc = c
                            .get("mount")
                            .and_then(|cm| cm.get("component"))
                            .and_then(Value::as_str)
                            .unwrap_or("Sub");
                        out.push_str(&format!(
                            "      case {}: return React.createElement({cc}Screen, {{ views, send, canAccept, Components }});\n",
                            js_str(tag)
                        ));
                    }
                    out.push_str("      default: return undefined;\n    } })(),\n");
                }
                _ => {
                    if let Some(cm) = cases.first().and_then(|c| c.get("mount")) {
                        let cc = cm.get("component").and_then(Value::as_str).unwrap_or("Sub");
                        out.push_str(&format!(
                            "    {port}: React.createElement({cc}Screen, {{ views, send, canAccept, Components }}),\n"
                        ));
                    }
                }
            }
        }
    }
    if let Some(sigs) = m.get("signals").and_then(Value::as_array) {
        let mut disabled_by_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in sigs {
            let Some(sig) = s.get("signal").and_then(Value::as_str) else { continue };
            let Some(send) = s.get("send").and_then(Value::as_str) else { continue };
            let auto_disable = s.get("auto_disable").and_then(Value::as_bool).unwrap_or(true);
            let encap = is_encapsulated_signal(s);
            let meta = if encap { own_sig_map.and_then(|m| m.get(sig)) } else { None };
            let sig_params: Vec<String> = if let Some(meta) = meta {
                meta.params.clone()
            } else if matches!(sig, "input" | "change" | "commit") {
                vec!["value".to_string()]
            } else {
                Vec::new()
            };
            let fn_params: Vec<String> = sig_params.iter().map(|p| format!("{p}?: any")).collect();
            let handler = if sig_params.is_empty() {
                format!("() => send(\"{send}\")")
            } else {
                format!(
                    "({}) => send(\"{send}\", {{ {} }})",
                    fn_params.join(", "),
                    sig_params.join(", ")
                )
            };
            if encap {
                out.push_str(&format!("    on{}: {handler},\n", cap_first(sig)));
                if auto_disable {
                    let entry = disabled_by_prop.entry(sig.to_string()).or_default();
                    if !entry.iter().any(|x| x == send) {
                        entry.push(send.to_string());
                    }
                }
            } else {
                let port = s.get("port").and_then(Value::as_str).unwrap_or("");
                out.push_str(&format!(
                    "    on{}{}: {handler},\n",
                    cap_first(port),
                    cap_first(sig)
                ));
                if auto_disable {
                    let entry = disabled_by_prop.entry(port.to_string()).or_default();
                    if !entry.iter().any(|x| x == send) {
                        entry.push(send.to_string());
                    }
                }
            }
        }
        for (prop_base, sends) in disabled_by_prop {
            let cond = if sends.len() == 1 {
                format!("!canAccept(\"{}\")", sends[0])
            } else {
                let ors: Vec<String> = sends.iter().map(|s| format!("canAccept(\"{s}\")")).collect();
                format!("!({})", ors.join(" || "))
            };
            out.push_str(&format!("    {prop_base}Disabled: {cond},\n"));
        }
    }
    out.push_str("  };\n  return React.createElement(Root, props);\n}\n\n");
}

fn emit_swiftui_arm_call(arm: &Value, comp_sigs: &CompSignalIndex) -> String {
    let target = arm.get("target").and_then(Value::as_str).unwrap_or("Row");
    let sig_map = comp_sigs.get(target);
    let mut args = vec!["row: row".to_string()];
    if let Some(sigs) = arm.get("signals").and_then(Value::as_array) {
        for s in sigs {
            let Some(sig) = s.get("signal").and_then(Value::as_str) else { continue };
            let Some(send) = s.get("send").and_then(Value::as_str) else { continue };
            let raw_args: Vec<&str> = s
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let encap = is_encapsulated_signal(s);
            let meta = if encap { sig_map.and_then(|m| m.get(sig)) } else { None };
            let sig_params: Vec<String> = if let Some(meta) = meta {
                meta.params.clone()
            } else if matches!(sig, "input" | "change" | "commit") {
                vec!["value".to_string()]
            } else {
                Vec::new()
            };
            let mut payload_parts: Vec<String> = raw_args
                .iter()
                .map(|a| {
                    let field = a.rsplit('.').next().unwrap_or(a);
                    let expr = if let Some(rest) =
                        a.strip_prefix("row.").or_else(|| a.strip_prefix("item."))
                    {
                        format!("row.{rest}")
                    } else {
                        format!("store.{a}")
                    };
                    format!("{field}: {expr}")
                })
                .collect();
            for p in &sig_params {
                payload_parts.push(format!("{p}: {p}"));
            }
            let call = if payload_parts.is_empty() {
                format!("store.send(.{send})")
            } else {
                format!("store.send(.{send}({}))", payload_parts.join(", "))
            };
            let closure = if sig_params.is_empty() {
                format!("{{ {call} }}")
            } else {
                format!("{{ {} in {call} }}", sig_params.join(", "))
            };
            if encap {
                args.push(format!("on{}: {closure}", cap_first(sig)));
            } else {
                let port = s.get("port").and_then(Value::as_str).unwrap_or("");
                args.push(format!("on{}{}: {closure}", cap_first(port), cap_first(sig)));
            }
        }
    }
    format!("{target}View({})", args.join(", "))
}

fn emit_swiftui_mounts_file(
    rail_name: &str,
    mounts: &[Value],
    comp_sigs: &CompSignalIndex,
    out_dir: &Path,
) -> Result<(), u8> {
    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target swiftui` from topology.v1.json.\n");
    out.push_str("import SwiftUI\n\n");
    for m in mounts {
        emit_swiftui_mount_screen(m, comp_sigs, &mut out);
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.swift"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_swiftui_mount_screen(m: &Value, comp_sigs: &CompSignalIndex, out: &mut String) {
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            if let Some(cases) = sub.get("cases").and_then(Value::as_array) {
                for c in cases {
                    if let Some(cm) = c.get("mount") {
                        emit_swiftui_mount_screen(cm, comp_sigs, out);
                    }
                }
            }
        }
    }
    let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
    let own_sig_map = comp_sigs.get(comp);
    let screen = format!("{comp}Screen");
    let view_name = format!("{comp}View");
    out.push_str(&format!(
        "public struct {screen}<Store: RailMachineStore>: View {{\n  @Bindable var store: Store\n\n  public var body: some View {{\n    {view_name}(\n"
    ));
    let mut arg_lines = Vec::new();
    if let Some(bs) = m.get("bindings").and_then(Value::as_array) {
        for b in bs {
            if let (Some(p), Some(f)) = (
                b.get("port").and_then(Value::as_str),
                b.get("from").and_then(Value::as_str),
            ) {
                arg_lines.push(format!("      {p}: store.{f}"));
            }
        }
    }
    if let Some(eaches) = m.get("each").and_then(Value::as_array) {
        for e in eaches {
            if let (Some(port), Some(from), Some(k), Some(arms)) = (
                e.get("port").and_then(Value::as_str),
                e.get("from").and_then(Value::as_str),
                e.get("key").and_then(Value::as_str),
                e.get("arms").and_then(Value::as_array),
            ) {
                if let Some(mf) = e.get("match_field").and_then(Value::as_str) {
                    let mut cases_s = String::new();
                    for arm in arms {
                        let tag = arm.get("tag").and_then(Value::as_str).unwrap_or("");
                        let arm_call = emit_swiftui_arm_call(arm, comp_sigs);
                        cases_s.push_str(&format!("        case \"{tag}\": {arm_call}\n"));
                    }
                    arg_lines.push(format!(
                        "      {port}: {{\n        ForEach(store.{from}, id: \\.{k}) {{ row in\n          switch row.{mf} {{\n{cases_s}        default: EmptyView()\n          }}\n        }}\n      }}"
                    ));
                } else if let Some(arm) = arms.first() {
                    let arm_call = emit_swiftui_arm_call(arm, comp_sigs);
                    arg_lines.push(format!(
                        "      {port}: {{ ForEach(store.{from}, id: \\.{k}) {{ row in {arm_call} }} }}"
                    ));
                }
            }
        }
    }
    if let Some(subs) = m.get("submounts").and_then(Value::as_array) {
        for sub in subs {
            let kind = sub.get("kind").and_then(Value::as_str).unwrap_or("always");
            let port = sub.get("port").and_then(Value::as_str).unwrap_or("content");
            let from = sub.get("from").and_then(Value::as_str).unwrap_or("true");
            let cases = sub.get("cases").and_then(Value::as_array).cloned().unwrap_or_default();
            match kind {
                "when" => {
                    if let Some(cm) = cases.first().and_then(|c| c.get("mount")) {
                        let cc = cm.get("component").and_then(Value::as_str).unwrap_or("Sub");
                        arg_lines.push(format!(
                            "      {port}: {{ if store.{from} {{ {cc}Screen(store: store) }} }}"
                        ));
                    }
                }
                "match" => {
                    let mut cs = String::new();
                    for c in &cases {
                        let tag = c.get("tag").and_then(Value::as_str).unwrap_or("");
                        let cc = c
                            .get("mount")
                            .and_then(|cm| cm.get("component"))
                            .and_then(Value::as_str)
                            .unwrap_or("Sub");
                        cs.push_str(&format!("        case \"{tag}\": {cc}Screen(store: store)\n"));
                    }
                    arg_lines.push(format!(
                        "      {port}: {{\n        switch store.{from} {{\n{cs}        default: EmptyView()\n        }}\n      }}"
                    ));
                }
                _ => {
                    if let Some(cm) = cases.first().and_then(|c| c.get("mount")) {
                        let cc = cm.get("component").and_then(Value::as_str).unwrap_or("Sub");
                        arg_lines.push(format!("      {port}: {{ {cc}Screen(store: store) }}"));
                    }
                }
            }
        }
    }
    if let Some(sigs) = m.get("signals").and_then(Value::as_array) {
        let mut disabled_by_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in sigs {
            let Some(sig) = s.get("signal").and_then(Value::as_str) else { continue };
            let Some(send) = s.get("send").and_then(Value::as_str) else { continue };
            let auto_disable = s.get("auto_disable").and_then(Value::as_bool).unwrap_or(true);
            let encap = is_encapsulated_signal(s);
            let meta = if encap { own_sig_map.and_then(|m| m.get(sig)) } else { None };
            let sig_params: Vec<String> = if let Some(meta) = meta {
                meta.params.clone()
            } else if matches!(sig, "input" | "change" | "commit") {
                vec!["value".to_string()]
            } else {
                Vec::new()
            };
            let closure = if sig_params.is_empty() {
                format!("{{ store.send(.{send}) }}")
            } else {
                let p_args: Vec<String> = sig_params.iter().map(|p| format!("{p}: {p}")).collect();
                format!(
                    "{{ {} in store.send(.{send}({})) }}",
                    sig_params.join(", "),
                    p_args.join(", ")
                )
            };
            if encap {
                arg_lines.push(format!("      on{}: {closure}", cap_first(sig)));
                if auto_disable {
                    let entry = disabled_by_prop.entry(sig.to_string()).or_default();
                    if !entry.iter().any(|x| x == send) {
                        entry.push(send.to_string());
                    }
                }
            } else {
                let port = s.get("port").and_then(Value::as_str).unwrap_or("");
                arg_lines.push(format!(
                    "      on{}{}: {closure}",
                    cap_first(port),
                    cap_first(sig)
                ));
                if auto_disable {
                    let entry = disabled_by_prop.entry(port.to_string()).or_default();
                    if !entry.iter().any(|x| x == send) {
                        entry.push(send.to_string());
                    }
                }
            }
        }
        for (prop_base, sends) in disabled_by_prop {
            let cond = if sends.len() == 1 {
                format!("!store.canAccept(.{})", sends[0])
            } else {
                let ors: Vec<String> = sends
                    .iter()
                    .map(|s| format!("store.canAccept(.{s})"))
                    .collect();
                format!("!({})", ors.join(" || "))
            };
            arg_lines.push(format!("      {prop_base}Disabled: {cond}"));
        }
    }
    out.push_str(&arg_lines.join(",\n"));
    out.push_str("\n    )\n  }\n}\n\n");
}

//! Paperclip <-> Air Rail SRP adapters:
//! - `dotwork ui-manifest <file.pc...>` -> emits canonical `ui.manifest.v1` JSON with provenance
//! - `dotwork rail-scaffold <topology.v1.json>` -> scaffolds starter `.pc` skeleton from Air Rail contract
//! - `dotwork rail-mounts <topology.v1.json>` -> emits target bindings (`metal`, `web`, `swiftui`, `all`)
//!
//! Keeps `airail-core` 100% free of Paperclip, React, SwiftUI, and DOM codegen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use paperclip::ast::{ChildNode, ElementNode, VariantKind};
use serde_json::{json, Value};

use crate::exit;

const METAL_RUNTIME_JS: &str = include_str!("metal_runtime.mjs");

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
    ) {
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
                ChildNode::Element(sub) => walk_element(sub, slots, inputs, nodes),
                ChildNode::Slot { name, children, .. } => {
                    slots.insert(name.clone());
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, inputs, nodes);
                        }
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let ChildNode::Element(e) = sub {
                            walk_element(e, slots, inputs, nodes);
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
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => {
                        variants.insert(name.clone(), json!(["false", "true"]));
                    }
                    VariantKind::Exclusive { group, states, .. } => {
                        variants.insert(group.clone(), json!(states));
                    }
                }
            }
            let props: Vec<String> = comp.props.iter().map(|p| p.name.clone()).collect();
            let mut slots = BTreeSet::new();
            let mut inputs = BTreeSet::new();
            let mut nodes = BTreeMap::new();
            if let Some(root) = &comp.render {
                walk_element(root, &mut slots, &mut inputs, &mut nodes);
            }
            components.insert(
                comp.name.clone(),
                json!({
                    "public": comp.is_public,
                    "source": path_str,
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
/// declared variant, slot, list, input, and button in `mount`.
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
        std::fs::read_to_string(mp).ok().and_then(|s| serde_json::from_str(&s).ok())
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

    let mounts = topo.get("mounts").and_then(Value::as_array).cloned().unwrap_or_default();

    let mut emitted_rows = BTreeSet::new();
    for m in &mounts {
        if let Some(lists) = m.get("lists").and_then(Value::as_array) {
            for l in lists {
                if let Some(row_comp) = l.get("component").and_then(Value::as_str) {
                    if emitted_rows.insert(row_comp.to_string()) {
                        pc.push_str(&format!(
                            "public component {row_comp} {{\n  render div rowRoot {{\n    style {{\n      display: flex\n      alignItems: center\n      justifyContent: space-between\n      gap: space3\n      padding: space3\n      background: bgCard\n      borderRadius: radiusMd\n      color: inkPrimary\n    }}\n    slot label {{ text \"{row_comp}\" }}\n    slot meta {{ text \"\" }}\n  }}\n}}\n\n"
                        ));
                    }
                }
            }
        }
    }

    for m in &mounts {
        let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
        pc.push_str(&format!("public component {comp} {{\n"));
        if let Some(vars) = m.get("variants").and_then(Value::as_array) {
            for v in vars {
                let vname = v.get("name").and_then(Value::as_str).unwrap_or("phase");
                if vname == "phase" || vname == "state" || vname == "mode" {
                    pc.push_str(&format!("  variant {vname} = {}\n", state_list.join(" | ")));
                } else {
                    pc.push_str(&format!("  variant {vname} = false | true\n"));
                }
            }
        }
        pc.push_str("\n  render div root {\n");
        pc.push_str("    style {\n      display: flex\n      flexDirection: column\n      gap: space4\n      padding: space4\n      background: bgSurface\n      color: inkPrimary\n    }\n");

        if let Some(slots) = m.get("slots").and_then(Value::as_array) {
            for s in slots {
                if let Some(sname) = s.get("name").and_then(Value::as_str) {
                    pc.push_str(&format!(
                        "    div {sname}Wrap {{\n      style {{ display: flex; padding: space2; background: bgCard; borderRadius: radiusMd }}\n      slot {sname} {{ text \"{sname}\" }}\n    }}\n"
                    ));
                }
            }
        }
        if let Some(surfaces) = m.get("surfaces").and_then(Value::as_array) {
            for s in surfaces {
                if let Some(sname) = s.get("name").and_then(Value::as_str) {
                    pc.push_str(&format!(
                        "    div {sname} {{\n      style {{ display: flex; minHeight: 240px; background: bgCard; borderRadius: radiusMd }}\n      slot {sname}Slot {{ text \"{sname}\" }}\n    }}\n"
                    ));
                }
            }
        }
        if let Some(inputs) = m.get("inputs").and_then(Value::as_array) {
            for inp in inputs {
                if let Some(n) = inp.get("node").and_then(Value::as_str) {
                    pc.push_str(&format!(
                        "    input {n}(type: \"text\", placeholder: \"{n}\") {{\n      style {{\n        minHeight: 44px\n        padding: space2\n        background: bgCard\n        color: inkPrimary\n        borderRadius: radiusMd\n      }}\n    }}\n"
                    ));
                }
            }
        }
        if let Some(events) = m.get("events").and_then(Value::as_array) {
            if !events.is_empty() {
                pc.push_str("    div actionBar {\n      style { display: flex; flexWrap: wrap; gap: space2 }\n");
                for ev in events {
                    if let Some(n) = ev.get("node").and_then(Value::as_str) {
                        pc.push_str(&format!(
                            "      button {n}(type: \"button\") {{\n        style {{\n          minHeight: 44px\n          padding: space3\n          background: accent\n          color: inkPrimary\n          borderRadius: radiusMd\n        }}\n        text \"{n}\"\n      }}\n"
                        ));
                    }
                }
                pc.push_str("    }\n");
            }
        }
        if let Some(lists) = m.get("lists").and_then(Value::as_array) {
            for l in lists {
                if let Some(sname) = l.get("slot").and_then(Value::as_str) {
                    pc.push_str(&format!(
                        "    div {sname}Container {{\n      style {{ display: flex; flexDirection: column; gap: space2 }}\n      slot {sname} {{ text \"Empty\" }}\n    }}\n"
                    ));
                }
            }
        }
        pc.push_str("  }\n}\n\n");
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

/// External UI mount adapter for Air Rail: ingests canonical `topology.v1.json` and emits
/// target-specific mount bindings (`metal` zero-React DOM `.metal.mjs`, `web` React `.mounts.tsx`,
/// `swiftui` `.mounts.swift`, or `all`).
pub(crate) fn run_rail_mounts_cli(args: &[String]) -> u8 {
    let mut topo_path: Option<String> = None;
    let mut pc_path: Option<String> = None;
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
            other if !other.starts_with("--") => {
                topo_path = Some(other.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(tp) = topo_path else {
        eprintln!("Usage: dotwork rail-mounts <topology.v1.json> [--pc <app.pc>] --out <dir> [--target metal|web|swiftui|all]");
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
    let mounts = topo.get("mounts").and_then(Value::as_array).cloned().unwrap_or_default();

    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        eprintln!("dotwork rail-mounts: failed to create '{}': {e}", out_dir.display());
        return exit::COMMAND_ERROR;
    }

    if target == "all" || target == "web" {
        if let Err(code) = emit_react_mounts_file(rail_name, &mounts, &out_dir) {
            return code;
        }
    }
    if target == "all" || target == "swiftui" {
        if let Err(code) = emit_swiftui_mounts_file(rail_name, &mounts, &out_dir) {
            return code;
        }
    }
    if target == "metal" || (target == "all" && pc_path.is_some()) {
        let Some(pc_file) = pc_path else {
            eprintln!("dotwork rail-mounts --target metal: requires `--pc <app.pc>`");
            return exit::USAGE;
        };
        if let Err(code) = emit_metal_mounts_file(rail_name, &mounts, Path::new(&pc_file), &out_dir) {
            return code;
        }
    }

    println!("dotwork rail-mounts: wrote bindings for '{}' to '{}'", rail_name, out_dir.display());
    exit::DONE
}

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn emit_react_mounts_file(rail_name: &str, mounts: &[Value], out_dir: &Path) -> Result<(), u8> {
    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target web` from topology.v1.json.\n");
    out.push_str("import React from \"react\";\n\n");
    for m in mounts {
        let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
        let screen = format!("{comp}Screen");
        out.push_str(&format!(
            "export function {screen}({{ ui, send, canAccept, Components }}: {{\n  ui: any;\n  send: (event: string, payload?: any) => void;\n  canAccept: (event: string) => boolean;\n  Components: Record<string, React.ComponentType<any>>;\n}}) {{\n  const Root = Components[\"{comp}\"];\n  const props: Record<string, any> = {{\n    \"data-rail-mount\": \"{rail_name}.{comp}\",\n"
        ));
        if let Some(vars) = m.get("variants").and_then(Value::as_array) {
            for v in vars {
                if let (Some(n), Some(f)) = (v.get("name").and_then(Value::as_str), v.get("from").and_then(Value::as_str)) {
                    out.push_str(&format!("    {n}: {f},\n"));
                }
            }
        }
        for key in ["slots", "surfaces"] {
            if let Some(arr) = m.get(key).and_then(Value::as_array) {
                for s in arr {
                    if let (Some(n), Some(f)) = (s.get("name").and_then(Value::as_str), s.get("from").and_then(Value::as_str)) {
                        out.push_str(&format!("    {n}: {f},\n"));
                    }
                }
            }
        }
        if let Some(lists) = m.get("lists").and_then(Value::as_array) {
            for l in lists {
                if let (Some(slot), Some(from), Some(k), Some(rc)) = (
                    l.get("slot").and_then(Value::as_str),
                    l.get("from").and_then(Value::as_str),
                    l.get("key").and_then(Value::as_str),
                    l.get("component").and_then(Value::as_str),
                ) {
                    out.push_str(&format!(
                        "    {slot}: ({from} ?? []).map((row: any) => React.createElement(Components[\"{rc}\"], {{ key: row.{k}, ...row }})),\n"
                    ));
                }
            }
        }
        if let Some(inputs) = m.get("inputs").and_then(Value::as_array) {
            for inp in inputs {
                if let (Some(node), Some(from), Some(ev), Some(send)) = (
                    inp.get("node").and_then(Value::as_str),
                    inp.get("from").and_then(Value::as_str),
                    inp.get("event").and_then(Value::as_str),
                    inp.get("send").and_then(Value::as_str),
                ) {
                    out.push_str(&format!(
                        "    {node}Value: {from},\n    on{}{}: (v: any) => send(\"{send}\", v),\n    {node}Disabled: !canAccept(\"{send}\"),\n",
                        cap_first(node),
                        cap_first(ev)
                    ));
                }
            }
        }
        if let Some(events) = m.get("events").and_then(Value::as_array) {
            for ev in events {
                if let (Some(node), Some(e), Some(send)) = (
                    ev.get("node").and_then(Value::as_str),
                    ev.get("event").and_then(Value::as_str),
                    ev.get("send").and_then(Value::as_str),
                ) {
                    let auto_disable = ev.get("auto_disable").and_then(Value::as_bool).unwrap_or(true);
                    out.push_str(&format!(
                        "    on{}{}: () => send(\"{send}\"),\n",
                        cap_first(node),
                        cap_first(e)
                    ));
                    if auto_disable {
                        out.push_str(&format!("    {node}Disabled: !canAccept(\"{send}\"),\n"));
                    }
                }
            }
        }
        out.push_str("  };\n  return React.createElement(Root, props);\n}\n\n");
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.tsx"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_swiftui_mounts_file(rail_name: &str, mounts: &[Value], out_dir: &Path) -> Result<(), u8> {
    let mut out = String::new();
    out.push_str("// Auto-generated by `dotwork rail-mounts --target swiftui` from topology.v1.json.\n");
    out.push_str("import SwiftUI\n\n");
    for m in mounts {
        let comp = m.get("component").and_then(Value::as_str).unwrap_or("App");
        let screen = format!("{comp}Screen");
        let view_name = format!("{comp}View");
        out.push_str(&format!(
            "public struct {screen}<Store: RailMachineStore>: View {{\n  @Bindable var store: Store\n\n  public var body: some View {{\n    {view_name}(\n"
        ));
        let mut arg_lines = Vec::new();
        if let Some(vars) = m.get("variants").and_then(Value::as_array) {
            for v in vars {
                if let (Some(n), Some(f)) = (v.get("name").and_then(Value::as_str), v.get("from").and_then(Value::as_str)) {
                    arg_lines.push(format!("      {n}: store.{f}"));
                }
            }
        }
        if let Some(slots) = m.get("slots").and_then(Value::as_array) {
            for s in slots {
                if let (Some(n), Some(f)) = (s.get("name").and_then(Value::as_str), s.get("from").and_then(Value::as_str)) {
                    arg_lines.push(format!("      {n}: {{ Text(String(describing: store.{f})) }}"));
                }
            }
        }
        if let Some(surfaces) = m.get("surfaces").and_then(Value::as_array) {
            for s in surfaces {
                if let (Some(n), Some(f)) = (s.get("name").and_then(Value::as_str), s.get("from").and_then(Value::as_str)) {
                    arg_lines.push(format!("      {n}: store.{f}"));
                }
            }
        }
        if let Some(lists) = m.get("lists").and_then(Value::as_array) {
            for l in lists {
                if let (Some(slot), Some(from), Some(k), Some(rc)) = (
                    l.get("slot").and_then(Value::as_str),
                    l.get("from").and_then(Value::as_str),
                    l.get("key").and_then(Value::as_str),
                    l.get("component").and_then(Value::as_str),
                ) {
                    arg_lines.push(format!(
                        "      {slot}: {{ ForEach(store.{from}, id: \\.{k}) {{ row in {rc}View(row: row) }} }}"
                    ));
                }
            }
        }
        if let Some(inputs) = m.get("inputs").and_then(Value::as_array) {
            for inp in inputs {
                if let (Some(node), Some(from), Some(send)) = (
                    inp.get("node").and_then(Value::as_str),
                    inp.get("from").and_then(Value::as_str),
                    inp.get("send").and_then(Value::as_str),
                ) {
                    arg_lines.push(format!(
                        "      {node}: Binding(get: {{ store.{from} }}, set: {{ store.send(.{send}($0)) }})"
                    ));
                }
            }
        }
        if let Some(events) = m.get("events").and_then(Value::as_array) {
            for ev in events {
                if let (Some(node), Some(e), Some(send)) = (
                    ev.get("node").and_then(Value::as_str),
                    ev.get("event").and_then(Value::as_str),
                    ev.get("send").and_then(Value::as_str),
                ) {
                    let auto_disable = ev.get("auto_disable").and_then(Value::as_bool).unwrap_or(true);
                    arg_lines.push(format!(
                        "      on{}{}: {{ store.send(.{send}) }}",
                        cap_first(node),
                        cap_first(e)
                    ));
                    if auto_disable {
                        arg_lines.push(format!("      {node}Disabled: !store.canAccept(.{send})"));
                    }
                }
            }
        }
        out.push_str(&arg_lines.join(",\n"));
        out.push_str("\n    )\n  }\n}\n\n");
    }
    let dest = out_dir.join(format!("{rail_name}.mounts.swift"));
    std::fs::write(&dest, out).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn emit_metal_mounts_file(
    rail_name: &str,
    mounts: &[Value],
    pc_file: &Path,
    out_dir: &Path,
) -> Result<(), u8> {
    let graph = paperclip::PcGraph::load_fs(pc_file).map_err(|e| {
        eprintln!("dotwork rail-mounts --target metal: failed to load '{}': {e}", pc_file.display());
        exit::COMMAND_ERROR
    })?;
    let lowered = paperclip_html::lower_html_css(&graph).map_err(|e| {
        eprintln!("dotwork rail-mounts --target metal: failed to lower '{}': {e}", pc_file.display());
        exit::COMMAND_ERROR
    })?;
    let css = paperclip_html::render_output_css(&lowered);

    let mut comp_templates = serde_json::Map::new();
    let mut comp_dynamic_vars = serde_json::Map::new();
    for comp in &lowered.components {
        let mut html = String::new();
        render_nodes_to_metal_html(std::slice::from_ref(&comp.root), &mut html);
        comp_templates.insert(comp.name.clone(), Value::String(html));
        let vars: Vec<Value> = comp
            .dynamic_css_vars
            .iter()
            .map(|(p, v)| json!([p, v]))
            .collect();
        comp_dynamic_vars.insert(comp.name.clone(), Value::Array(vars));
    }

    let css_json = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".into());
    let templates_json =
        serde_json::to_string_pretty(&Value::Object(comp_templates)).unwrap_or_else(|_| "{}".into());
    let dyn_vars_json =
        serde_json::to_string_pretty(&Value::Object(comp_dynamic_vars)).unwrap_or_else(|_| "{}".into());
    let mounts_json =
        serde_json::to_string_pretty(&Value::Array(mounts.to_vec())).unwrap_or_else(|_| "[]".into());
    let rail_name_json = serde_json::to_string(rail_name).unwrap_or_else(|_| "\"app\"".into());

    let mut mjs = String::new();
    mjs.push_str("// Auto-generated by `dotwork rail-mounts --target metal` from topology.v1.json + Paperclip .pc.\n");
    mjs.push_str("// ZERO React. ZERO VDOM. ZERO third-party dependencies. Straight to browser DOM metal.\n\n");
    mjs.push_str(&format!("export const RAIL_NAME = {rail_name_json};\n"));
    mjs.push_str(&format!("export const METAL_CSS = {css_json};\n"));
    mjs.push_str(&format!("export const TEMPLATES = {templates_json};\n"));
    mjs.push_str(&format!("export const DYNAMIC_CSS_VARS = {dyn_vars_json};\n"));
    mjs.push_str(&format!("export const MOUNTS = {mounts_json};\n\n"));
    mjs.push_str(METAL_RUNTIME_JS);

    let dest = out_dir.join(format!("{rail_name}.metal.mjs"));
    std::fs::write(&dest, mjs).map_err(|e| {
        eprintln!("dotwork rail-mounts: failed to write {}: {e}", dest.display());
        exit::COMMAND_ERROR
    })
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_nodes_to_metal_html(nodes: &[paperclip_html::HtmlNode], out: &mut String) {
    let mut idx = 0usize;
    while idx < nodes.len() {
        match &nodes[idx] {
            paperclip_html::HtmlNode::Element {
                tag,
                class_name,
                name,
                attrs,
                children,
                ..
            } => {
                out.push('<');
                out.push_str(tag);
                if !class_name.is_empty() {
                    out.push_str(&format!(" class=\"{}\"", esc_html(class_name)));
                }
                if let Some(n) = name {
                    out.push_str(&format!(" data-pc-node=\"{}\"", esc_html(n)));
                }
                for (k, v) in attrs {
                    if k != "class" {
                        out.push_str(&format!(" {}=\"{}\"", k, esc_html(v)));
                    }
                }
                let is_void = matches!(
                    tag.as_str(),
                    "input" | "img" | "br" | "hr" | "meta" | "link" | "source"
                );
                if is_void {
                    out.push_str(" />");
                } else {
                    out.push('>');
                    render_nodes_to_metal_html(children, out);
                    out.push_str(&format!("</{tag}>"));
                }
                idx += 1;
            }
            paperclip_html::HtmlNode::Text { value, .. } => {
                out.push_str(&esc_html(value));
                idx += 1;
            }
            paperclip_html::HtmlNode::SlotStart { name, .. } => {
                out.push_str(&format!("<span data-pc-slot=\"{}\">", esc_html(name)));
                idx += 1;
                while idx < nodes.len() {
                    if matches!(&nodes[idx], paperclip_html::HtmlNode::SlotEnd { name: end_name, .. } if end_name == name) {
                        idx += 1;
                        break;
                    }
                    render_nodes_to_metal_html(&nodes[idx..idx + 1], out);
                    idx += 1;
                }
                out.push_str("</span>");
            }
            paperclip_html::HtmlNode::SlotEnd { .. } => {
                idx += 1;
            }
            paperclip_html::HtmlNode::MountedTarget { component_name, class_name, .. } => {
                out.push_str(&format!(
                    "<div class=\"{}\" data-pc-surface=\"{}\"></div>",
                    esc_html(class_name),
                    esc_html(component_name)
                ));
                idx += 1;
            }
        }
    }
}

//! Zero-Rust generic JSON target lowerer for custom / third-party rendering engines.
//!
//! Any renderer that registers a JSON [`crate::TargetSchema`] (e.g. `three/scene`,
//! `rive/artboard`, `custom/canvas`) automatically gets a clean, token-resolved JSON IR +
//! [`RenderedNode`] provenance tree without writing a single line of Rust.

use crate::{
    ast::{expr_to_json_value, ChildNode, ElementNode, Expr},
    PcGraph,
};
use serde_json::{json, Map, Value};

use crate::engine::protocol::{EngineCapabilities, EngineCompileOutput, RenderedNode};

/// Lower any custom-target `.pc` graph into a clean, token-resolved JSON IR and
/// [`RenderedNode`] provenance tree.
pub fn lower_generic_json(graph: &PcGraph) -> Result<EngineCompileOutput, String> {
    let doc = graph.entry_doc()?;
    let target_id = doc.effective_target().to_string();

    // Resolved visible tokens
    let mut tokens = Map::new();
    for (name, expr) in graph.collect_visible_tokens(&graph.entry) {
        tokens.insert(name, resolve_expr_to_json(graph, &graph.entry, &expr));
    }

    let mut nodes = Vec::new();
    let mut components_json = Vec::new();
    for (ci, comp) in doc.components.iter().enumerate() {
        let mut props_json = Map::new();
        for (ns, p) in comp.all_props() {
            let key = match ns {
                Some(ns_name) => format!("{ns_name}.{}", p.name),
                None => p.name.clone(),
            };
            let val = p
                .default
                .as_ref()
                .map(|e| resolve_expr_to_json(graph, &graph.entry, e))
                .unwrap_or(Value::Null);
            props_json.insert(key, val);
        }
        let root_json = comp
            .render
            .as_ref()
            .map(|el| lower_element_json(graph, &graph.entry, el));
        if let Some(ref el) = comp.render {
            nodes.push(build_generic_node(&format!("comp:{ci}"), el));
        }
        let scripts_json: Vec<Value> = comp
            .scripts
            .iter()
            .map(|sc| {
                let mut args = Map::new();
                for (k, v) in &sc.args {
                    args.insert(k.clone(), resolve_expr_to_json(graph, &graph.entry, v));
                }
                json!({
                    "src": args.get("src").cloned().unwrap_or(Value::Null),
                    "target": args.get("target").cloned().unwrap_or(Value::Null),
                    "name": args.get("name").cloned().unwrap_or(Value::Null),
                    "args": args,
                })
            })
            .collect();
        components_json.push(json!({
            "name": comp.name,
            "isPublic": comp.is_public,
            "props": props_json,
            "scripts": scripts_json,
            "root": root_json,
        }));
    }

    let mut frames_json = Vec::new();
    for (fi, frame) in doc.frames.iter().enumerate() {
        frames_json.push(lower_element_json(graph, &graph.entry, frame));
        nodes.push(build_generic_node(&format!("frame:{fi}"), frame));
    }

    let iface = crate::infer_graph_interface(graph)?;
    let has_drivers = iface.components.iter().any(|c| !c.drivers.is_empty());

    let capabilities = EngineCapabilities {
        target_id: target_id.clone(),
        label: target_id.clone(),
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_drivers: has_drivers,
        supports_multi_surface: true,
        ..EngineCapabilities::default()
    };

    Ok(EngineCompileOutput {
        target_id: target_id.clone(),
        capabilities,
        nodes,
        payload: json!({
            "target": target_id,
            "entry": graph.entry,
            "tokens": tokens,
            "components": components_json,
            "frames": frames_json,
            "interface": iface,
        }),
        mounted_artifacts: std::collections::BTreeMap::new(),
        typed_payload: Default::default(),
    })
}

fn resolve_expr_to_json(graph: &PcGraph, file: &str, expr: &Expr) -> Value {
    match expr {
        Expr::Var(path) => {
            if let Some((owner_file, resolved)) = graph.resolve_token(file, path) {
                resolve_expr_to_json(graph, &owner_file, &resolved.value)
            } else {
                expr_to_json_value(expr)
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => Value::Array(
            items
                .iter()
                .map(|i| resolve_expr_to_json(graph, file, i))
                .collect(),
        ),
        Expr::Map(entries) => {
            let mut m = Map::new();
            for (k, v) in entries {
                m.insert(k.clone(), resolve_expr_to_json(graph, file, v));
            }
            Value::Object(m)
        }
        Expr::FunctionCall { name, args } => {
            let mut m = Map::new();
            m.insert("kind".to_string(), Value::String(name.clone()));
            for (i, a) in args.iter().enumerate() {
                let key = a.name.clone().unwrap_or_else(|| format!("arg{i}"));
                m.insert(key, resolve_expr_to_json(graph, file, &a.value));
            }
            Value::Object(m)
        }
        other => expr_to_json_value(other),
    }
}

fn lower_element_json(graph: &PcGraph, file: &str, el: &ElementNode) -> Value {
    let mut args = Map::new();
    for (k, v) in &el.args {
        args.insert(k.clone(), resolve_expr_to_json(graph, file, v));
    }
    let mut styles = Map::new();
    for st in &el.styles {
        if st.variant_combos.is_empty() {
            for decl in &st.declarations {
                styles.insert(
                    decl.name.clone(),
                    resolve_expr_to_json(graph, file, &decl.value),
                );
            }
        }
    }
    let children: Vec<Value> = el
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(ce) => Some(lower_element_json(graph, file, ce)),
            ChildNode::Text { id, value, .. } => Some(json!({
                "kind": "text",
                "sourceId": id,
                "value": resolve_expr_to_json(graph, file, value),
            })),
            _ => None,
        })
        .collect();
    json!({
        "kind": "element",
        "sourceId": el.id,
        "tag": el.tag,
        "namespace": el.namespace,
        "name": el.name,
        "args": args,
        "styles": styles,
        "children": children,
    })
}

fn build_generic_node(id: &str, el: &ElementNode) -> RenderedNode {
    let label = match &el.name {
        Some(n) => format!("{} {n}", el.tag),
        None => el.tag.clone(),
    };
    let children = el
        .children
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            ChildNode::Element(ce) => Some(build_generic_node(&format!("{id}/{i}"), ce)),
            ChildNode::Text {
                id: sid, value, ..
            } => {
                let preview: String = value
                    .as_str_like()
                    .unwrap_or("text")
                    .chars()
                    .take(24)
                    .collect();
                Some(RenderedNode {
                    id: format!("{id}/{i}"),
                    source_id: sid.clone(),
                    instance_id: None,
                    label: format!("\"{preview}\""),
                    kind: "text".to_string(),
                    mount_target: None,
                    children: Vec::new(),
                })
            }
            _ => None,
        })
        .collect();
    RenderedNode {
        id: id.to_string(),
        source_id: el.id.clone(),
        instance_id: None,
        label,
        kind: el.tag.clone(),
        mount_target: None,
        children,
    }
}

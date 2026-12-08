//! GraphTests.swift, ported: `graph.json`, the fallback view and the layout.

mod common;

use std::collections::BTreeMap;

use dotwork_runtime::schema::{DialSpec, DialType, GraphNode, GraphSpec, GraphWire, LayoutMetrics, Look, GRAPH_FORMAT};
use serde_json::json;

/// A node view shaped like a real look's: four groups feeding a print step, with notes.
const PRINT_GRAPH: &str = r#"{
  "nodes": [
    { "id": "path", "title": "Path", "note": "One winding line.", "dials": ["seed", "swings", "width", "across", "warp"] },
    { "id": "moves", "title": "Moves", "note": "Breaks and hills.", "dials": ["breaks", "hills"] },
    { "id": "inks", "title": "Inks", "note": "Four inks.", "dials": ["paper", "dark", "main", "accent", "warm"] },
    { "id": "print", "title": "Riso print", "note": "Grain and register.", "dials": ["grain", "gain", "misreg", "tooth"] },
    { "id": "canvas", "title": "Canvas", "dials": [] }
  ],
  "wires": [
    { "from": "path", "to": "moves", "label": "stripes" },
    { "from": "moves", "to": "print", "label": "bands" },
    { "from": "inks", "to": "print", "label": "inks" },
    { "from": "print", "to": "canvas" }
  ]
}"#;

fn ids(graph: &GraphSpec) -> Vec<&str> {
    graph.nodes.iter().map(|node| node.id.as_str()).collect()
}

fn depths(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs.iter().map(|(id, depth)| (id.to_string(), *depth)).collect()
}

#[test]
fn graph_decodes_the_contract_example() {
    let graph = GraphSpec::from_json(
        r#"{
      "format": "dotwork.graph",
      "version": 1,
      "nodes": [
        { "id": "path", "title": "Path", "note": "One winding line; stripes are offset copies.",
          "dials": ["seed", "swings", "wobble"], "position": [0, 0] },
        { "id": "inks", "title": "Inks", "dials": ["paper", "main", "accent"] },
        { "id": "print", "title": "Riso print", "dials": ["grain", "misregister"] },
        { "id": "canvas", "title": "Canvas", "dials": [] }
      ],
      "wires": [
        { "from": "path", "to": "print" },
        { "from": "inks", "to": "print", "label": "inks" },
        { "from": "print", "to": "canvas" }
      ]
    }"#,
    )
    .unwrap();
    assert_eq!(ids(&graph), ["path", "inks", "print", "canvas"]);
    assert_eq!(graph.node("path").unwrap().position, Some(vec![0.0, 0.0]));
    assert_eq!(graph.node("inks").unwrap().position, None);
    let mut wire = GraphWire::new("inks", "print");
    wire.label = Some("inks".to_string());
    assert_eq!(graph.wires[1], wire);

    // Hand-written graphs may skip the header, titles and empty dial lists.
    let bare = GraphSpec::from_json(r#"{"nodes": [{"id": "canvas"}], "wires": []}"#).unwrap();
    assert_eq!(bare.format, GRAPH_FORMAT);
    assert_eq!(bare.version, 1);
    assert_eq!(bare.nodes, vec![GraphNode::new("canvas", "canvas")]);
}

#[test]
fn graphs_keep_unknown_keys_and_write_back() {
    let text = r#"{
      "nodes": [{ "id": "a", "colour": "red", "dials": ["x"] }],
      "wires": [{ "from": "a", "to": "a", "weight": 2 }],
      "camera": { "zoom": 1.5 }
    }"#;
    let graph = GraphSpec::from_json(text).unwrap();
    assert_eq!(graph.unknown.get("camera"), Some(&json!({ "zoom": 1.5 })));
    assert_eq!(graph.nodes[0].unknown.get("colour"), Some(&json!("red")));
    assert_eq!(graph.wires[0].unknown.get("weight"), Some(&json!(2)));
    let written = serde_json::to_value(&graph).unwrap();
    assert_eq!(
        written,
        json!({
            "format": "dotwork.graph",
            "version": 1,
            "nodes": [{ "id": "a", "title": "a", "colour": "red", "dials": ["x"] }],
            "wires": [{ "from": "a", "to": "a", "weight": 2 }],
            "camera": { "zoom": 1.5 }
        })
    );
    assert_eq!(GraphSpec::from_value(written).unwrap(), graph);
}

#[test]
fn load_graph_is_none_without_a_file() {
    // pop has no graph.json; screen and tide have one.
    assert_eq!(common::load_graph(&common::examples().join("pop")).unwrap(), None);
    let screen = common::load_graph(&common::examples().join("screen")).unwrap().expect("screen/graph.json");
    assert!(!screen.nodes.is_empty());
    assert!(common::load_graph(&common::examples().join("tide")).unwrap().is_some());
    assert!(GraphSpec::from_json("{ nope").is_err());
    assert_eq!(ids(&GraphSpec::from_json(PRINT_GRAPH).unwrap()), ["path", "moves", "inks", "print", "canvas"]);
}

#[test]
fn fallback_is_one_node_per_group_without_hidden_dials() {
    fn dial(id: &str, group: &str, hidden: Option<bool>) -> DialSpec {
        let mut dial = DialSpec::new(id, DialType::Number, json!(0));
        dial.group = Some(group.to_string());
        dial.hidden = hidden;
        dial
    }
    let look = Look::new(
        "Print",
        vec![],
        vec![
            dial("paper", "Inks", None),
            dial("main", "Inks", None),
            dial("seed", "Path", None),
            dial("swings", "Path", None),
            dial("width", "Path", None),
            dial("across", "Path", None),
            dial("warp", "Path", None),
            dial("breaks", "Moves", None),
            dial("grain", "Print", None),
            dial("spread", "Motion", Some(true)),
        ],
    );
    let graph = GraphSpec::fallback(&look);
    let titles: Vec<&str> = graph.nodes.iter().map(|node| node.title.as_str()).collect();
    assert_eq!(titles, ["Inks", "Path", "Moves", "Print"]); // Motion holds only a hidden dial
    assert_eq!(ids(&graph), ["inks", "path", "moves", "print"]);
    assert_eq!(graph.node("path").unwrap().dials, ["seed", "swings", "width", "across", "warp"]);
    assert!(graph.wires.is_empty());
    assert!(!graph.nodes.iter().flat_map(|node| node.dials.iter()).any(|id| id == "spread"));

    let mut b = DialSpec::new("b", DialType::Bool, json!(true));
    b.group = Some("Riso print".to_string());
    let mut c = DialSpec::new("c", DialType::Bool, json!(true));
    c.group = Some("riso  PRINT".to_string());
    let mixed = Look::new(
        "Mixed",
        vec![],
        vec![DialSpec::new("a", DialType::Bool, json!(true)), b, c, DialSpec::new("d", DialType::Bool, json!(true))],
    );
    let nodes = GraphSpec::fallback(&mixed).nodes;
    let node_ids: Vec<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(node_ids, ["dials", "riso-print", "riso-print-2"]);
    let titles: Vec<&str> = nodes.iter().map(|node| node.title.as_str()).collect();
    assert_eq!(titles, ["Dials", "Riso print", "riso  PRINT"]);
    assert_eq!(nodes[0].dials, ["a", "d"]);
}

#[test]
fn layout_goes_left_to_right_by_wire_depth() {
    let flux = GraphSpec::from_json(PRINT_GRAPH).unwrap();
    // path -> moves -> print -> canvas, inks -> print
    assert_eq!(flux.depths(), depths(&[("path", 0), ("moves", 1), ("inks", 0), ("print", 2), ("canvas", 3)]));

    let metrics = LayoutMetrics::default();
    let laid = flux.laid_out(&metrics);
    let column = metrics.node_width + metrics.column_gap;
    assert_eq!(laid.node("path").unwrap().position, Some(vec![0.0, 0.0]));
    // inks stacks under path: path has a note and five dials.
    assert_eq!(laid.node("inks").unwrap().position, Some(vec![0.0, (40 + 36 + 5 * 28 + 40) as f64]));
    assert_eq!(laid.node("moves").unwrap().position, Some(vec![column, 0.0]));
    assert_eq!(laid.node("print").unwrap().position, Some(vec![2.0 * column, 0.0]));
    assert_eq!(laid.node("canvas").unwrap().position, Some(vec![3.0 * column, 0.0]));
    // Stable: laying out again changes nothing.
    assert_eq!(laid.laid_out(&metrics), laid);
    assert_eq!(flux.laid_out(&metrics), laid);
}

#[test]
fn layout_keeps_given_positions_and_survives_loops() {
    let mut b = GraphNode::new("b", "B");
    b.position = Some(vec![500.0, 500.0]);
    let graph = GraphSpec::new(
        vec![GraphNode::new("a", "A"), b, GraphNode::new("c", "C"), GraphNode::new("d", "D")],
        vec![
            GraphWire::new("a", "b"),
            GraphWire::new("b", "c"),
            GraphWire::new("c", "a"), // a loop
            GraphWire::new("a", "ghost"),
            GraphWire::new("d", "d"),
        ],
    );
    assert_eq!(graph.depths(), depths(&[("a", 0), ("b", 1), ("c", 2), ("d", 0)]));
    let laid = graph.laid_out(&LayoutMetrics::default());
    assert_eq!(laid.node("b").unwrap().position, Some(vec![500.0, 500.0]));
    assert_eq!(laid.node("a").unwrap().position, Some(vec![0.0, 0.0]));
    assert_eq!(laid.node("c").unwrap().position, Some(vec![640.0, 0.0]));
    assert_eq!(laid.node("d").unwrap().position, Some(vec![0.0, 80.0])); // under a: title only, then the gap
}

//! `graph.json`: the node view of a look, nodes holding dials and wires between them (`Graph.swift`).
//! A view only: nothing runs it, and it needn't match the code.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::decode::{self, SchemaError};
use crate::look::Look;

pub const GRAPH_FORMAT: &str = "layerthing.graph";
pub const GRAPH_FILE: &str = "graph.json";

fn graph_format() -> String {
    GRAPH_FORMAT.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphSpec {
    #[serde(default = "graph_format")]
    pub format: String,
    #[serde(default = "decode::first_version")]
    pub version: i64,
    pub nodes: Vec<GraphNode>,
    pub wires: Vec<GraphWire>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "GraphNodeFile")]
pub struct GraphNode {
    pub id: String,
    /// Defaults to the id.
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Dial ids, in the order the node shows them. Defaults to none.
    pub dials: Vec<String>,
    /// Top-left corner, `[x, y]`, in node-view points (1 unit = 1 point at zoom 1, y down).
    /// `None` means "lay it out for me"; see [`GraphSpec::laid_out`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Vec<f64>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A node as a hand-written file may write it: `title` and `dials` can be left out.
#[derive(Deserialize)]
struct GraphNodeFile {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    dials: Option<Vec<String>>,
    #[serde(default)]
    position: Option<Vec<f64>>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl From<GraphNodeFile> for GraphNode {
    fn from(file: GraphNodeFile) -> GraphNode {
        let title = file.title.unwrap_or_else(|| file.id.clone());
        GraphNode {
            id: file.id,
            title,
            note: file.note,
            dials: file.dials.unwrap_or_default(),
            position: file.position,
            unknown: file.unknown,
        }
    }
}

impl GraphNode {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> GraphNode {
        GraphNode { id: id.into(), title: title.into(), note: None, dials: Vec::new(), position: None, unknown: Map::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphWire {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl GraphWire {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> GraphWire {
        GraphWire { from: from.into(), to: to.into(), label: None, unknown: Map::new() }
    }
}

impl GraphSpec {
    pub fn new(nodes: Vec<GraphNode>, wires: Vec<GraphWire>) -> GraphSpec {
        GraphSpec { format: graph_format(), version: decode::first_version(), nodes, wires, unknown: Map::new() }
    }

    /// `LookFile.decodeGraph`: hand-written files may leave out `format` and `version`.
    pub fn from_json(text: &str) -> Result<GraphSpec, SchemaError> {
        GraphSpec::from_value(decode::parse(text)?)
    }

    pub fn from_value(mut value: Value) -> Result<GraphSpec, SchemaError> {
        decode::with_header(&mut value, GRAPH_FORMAT);
        decode::typed(value)
    }

    /// The look's node view, or `None` when the folder has no `graph.json`. An error when the file is
    /// there but can't be read (`LookFile.loadGraph`).
    pub fn load(folder: &Path) -> Result<Option<GraphSpec>, SchemaError> {
        let path = folder.join(GRAPH_FILE);
        if !path.exists() {
            return Ok(None);
        }
        GraphSpec::from_json(&decode::read_text(&path)?).map(Some)
    }

    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The view for a look with no `graph.json`: one node per dial group, in the order groups first
    /// appear, unwired. Hidden dials are left out, and a group with only hidden dials gets no node.
    /// Dials with no group go on a "Dials" node, as in the panel.
    pub fn fallback(look: &Look) -> GraphSpec {
        let mut order: Vec<&str> = Vec::new();
        let mut dials: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for dial in look.dials.iter().filter(|dial| dial.hidden != Some(true)) {
            let group = dial.group.as_deref().unwrap_or("Dials");
            if !dials.contains_key(group) {
                order.push(group);
            }
            dials.entry(group).or_default().push(dial.id.clone());
        }
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut nodes = Vec::with_capacity(order.len());
        for group in order {
            let mut id = slug(group);
            if used.contains(&id) {
                let mut n = 2;
                while used.contains(&format!("{id}-{n}")) {
                    n += 1;
                }
                id = format!("{id}-{n}");
            }
            used.insert(id.clone());
            let mut node = GraphNode::new(id, group);
            node.dials = dials.remove(group).unwrap_or_default();
            nodes.push(node);
        }
        GraphSpec::new(nodes, Vec::new())
    }

    /// The graph with every missing position filled in; nodes that have one keep it. Columns go left
    /// to right by wire depth (sources sit in column 0); within a column, nodes stack top to bottom in
    /// file order. Column x is `depth * (node_width + column_gap)`; the first node in each column sits
    /// at y = 0. Placement counts nodes that already have positions, so a mix may overlap.
    pub fn laid_out(&self, metrics: &LayoutMetrics) -> GraphSpec {
        let depth = self.depths();
        let mut next_y: BTreeMap<usize, f64> = BTreeMap::new();
        let mut out = self.clone();
        for node in &mut out.nodes {
            let column = depth.get(&node.id).copied().unwrap_or(0);
            let y = next_y.get(&column).copied().unwrap_or(0.0);
            next_y.insert(column, y + metrics.height(node) + metrics.row_gap);
            if node.position.is_none() {
                node.position = Some(vec![column as f64 * (metrics.node_width + metrics.column_gap), y]);
            }
        }
        out
    }

    /// Each node's column: the longest chain of wires leading into it. Wires that close a loop (found
    /// walking nodes and wires in file order) and wires to unknown nodes are ignored.
    pub fn depths(&self) -> BTreeMap<String, usize> {
        let mut ids: Vec<&str> = Vec::new();
        for node in &self.nodes {
            if !ids.contains(&node.id.as_str()) {
                ids.push(&node.id);
            }
        }
        let known: BTreeSet<&str> = ids.iter().copied().collect();
        let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for wire in &self.wires {
            if known.contains(wire.from.as_str()) && known.contains(wire.to.as_str()) && wire.from != wire.to {
                outgoing.entry(wire.from.as_str()).or_default().push(wire.to.as_str());
            }
        }

        // Depth-first in file order: drop wires back into the current path, and collect a finishing
        // order whose reverse is a topological order of what's left.
        let mut walk = Walk { outgoing: &outgoing, marks: BTreeMap::new(), finished: Vec::new(), kept: BTreeMap::new() };
        for id in ids.iter().copied() {
            if !walk.marks.contains_key(id) {
                walk.visit(id);
            }
        }

        let mut depth: BTreeMap<&str, usize> = ids.iter().map(|id| (*id, 0)).collect();
        for id in walk.finished.iter().rev().copied() {
            let here = depth.get(id).copied().unwrap_or(0);
            for next in walk.kept.get(id).map(Vec::as_slice).unwrap_or(&[]).iter().copied() {
                let entry = depth.entry(next).or_insert(0);
                *entry = (*entry).max(here + 1);
            }
        }
        depth.into_iter().map(|(id, n)| (id.to_string(), n)).collect()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Active,
    Done,
}

struct Walk<'g, 'a> {
    outgoing: &'g BTreeMap<&'a str, Vec<&'a str>>,
    marks: BTreeMap<&'a str, Mark>,
    finished: Vec<&'a str>,
    kept: BTreeMap<&'a str, Vec<&'a str>>,
}

impl<'g, 'a> Walk<'g, 'a> {
    fn visit(&mut self, id: &'a str) {
        self.marks.insert(id, Mark::Active);
        let outgoing = self.outgoing;
        for next in outgoing.get(id).map(Vec::as_slice).unwrap_or(&[]).iter().copied() {
            match self.marks.get(next).copied() {
                Some(Mark::Active) => continue,
                Some(Mark::Done) => self.kept.entry(id).or_default().push(next),
                None => {
                    self.kept.entry(id).or_default().push(next);
                    self.visit(next);
                }
            }
        }
        self.marks.insert(id, Mark::Done);
        self.finished.push(id);
    }
}

/// `"Riso print"` → `"riso-print"`: lowercase runs of letters and digits joined by `-`; `"group"`
/// when there are none.
pub(crate) fn slug(text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> =
        lower.split(|c: char| !(c.is_alphabetic() || c.is_numeric())).filter(|word| !word.is_empty()).collect();
    if words.is_empty() {
        "group".to_string()
    } else {
        words.join("-")
    }
}

/// Sizes the layout assumes, in node-view points: a 240-point-wide node with a title row and one row
/// per dial. Pass the view's real sizes if they differ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutMetrics {
    pub node_width: f64,
    pub column_gap: f64,
    pub row_gap: f64,
    pub title_height: f64,
    pub note_height: f64,
    pub dial_height: f64,
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        LayoutMetrics {
            node_width: 240.0,
            column_gap: 80.0,
            row_gap: 40.0,
            title_height: 40.0,
            note_height: 36.0,
            dial_height: 28.0,
        }
    }
}

impl LayoutMetrics {
    /// How tall a node is expected to be.
    pub fn height(&self, node: &GraphNode) -> f64 {
        self.title_height
            + if node.note.is_none() { 0.0 } else { self.note_height }
            + node.dials.len() as f64 * self.dial_height
    }
}

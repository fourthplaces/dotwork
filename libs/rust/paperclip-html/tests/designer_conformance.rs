//! Conformance suite asserting 1:1 `virt_id` & comment-anchor parity between
//! `paperclip::tree::project_layer_tree` and `paperclip_html::css::lower_html_css`
//! across every `.pc` fixture in `libs/ui/src/studio-ui.dotproj/pc/`.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use paperclip::{
    inspect_node, project_layer_tree, FsFileLoader, PcGraph, PcLayerKind, PcLayerNode, SlotState,
};
use paperclip_html::css::{lower_html_css, HtmlNode};
use paperclip_html::diff::{diff_html, HtmlPatch};

fn collect_html_virt_ids(node: &HtmlNode, out: &mut BTreeSet<String>) {
    match node {
        HtmlNode::Element {
            virt_id,
            source_id,
            children,
            ..
        } => {
            if !virt_id.is_empty() {
                out.insert(virt_id.clone());
            } else {
                out.insert(source_id.clone());
            }
            for ch in children {
                collect_html_virt_ids(ch, out);
            }
        }
        HtmlNode::Text {
            virt_id, source_id, ..
        } => {
            if !virt_id.is_empty() {
                out.insert(virt_id.clone());
            } else {
                out.insert(source_id.clone());
            }
        }
        HtmlNode::SlotStart { virt_id, .. } => {
            out.insert(virt_id.clone());
        }
        HtmlNode::SlotEnd { .. } => {}
        HtmlNode::MountedTarget { source_id, .. } => {
            out.insert(source_id.clone());
        }
    }
}

fn assert_balanced_slot_anchors_and_clean_selects(node: &HtmlNode) {
    if let HtmlNode::Element { tag, children, .. } = node {
        let mut stack: Vec<(String, String)> = Vec::new();
        for ch in children {
            match ch {
                HtmlNode::SlotStart { virt_id, name, .. } => {
                    stack.push((virt_id.clone(), name.clone()));
                }
                HtmlNode::SlotEnd { virt_id, name } => {
                    let top = stack
                        .pop()
                        .unwrap_or_else(|| panic!("unmatched SlotEnd({virt_id}, {name})"));
                    assert_eq!(
                        top,
                        (virt_id.clone(), name.clone()),
                        "mismatched SlotStart/SlotEnd pair"
                    );
                }
                HtmlNode::Element { tag: child_tag, .. } if tag == "select" => {
                    assert_ne!(
                        child_tag, "div",
                        "<select> must never contain synthetic <div> slot wrappers"
                    );
                }
                _ => {}
            }
            assert_balanced_slot_anchors_and_clean_selects(ch);
        }
        assert!(
            stack.is_empty(),
            "unclosed SlotStart anchor(s) inside <{tag}>: {stack:?}"
        );
    }
}

fn assert_tree_virt_ids_in_html(
    file: &str,
    node: &PcLayerNode,
    html_ids: &BTreeSet<String>,
) {
    // Unrendered slots (declared inside a filled enclosing slot or unknown inserts) are intentionally absent from DOM.
    if node.slot_state == Some(SlotState::Unrendered) {
        return;
    }
    assert!(
        html_ids.contains(&node.virt_id),
        "[{file}] DesignerTree node `{}` ({:?}, slot_state={:?}) has virt_id `{}` missing from lower_html_css!",
        node.label,
        node.kind,
        node.slot_state,
        node.virt_id
    );
    // Unfilled slots must NEVER steal their owning instance's AST source_id!
    if node.kind == PcLayerKind::Insert && node.slot_state != Some(SlotState::Filled) {
        assert!(
            node.source_id.is_none(),
            "[{file}] Unfilled slot `{}` ({}) leaked source_id={:?}",
            node.label,
            node.virt_id,
            node.source_id
        );
    }
    for ch in &node.children {
        assert_tree_virt_ids_in_html(file, ch, html_ids);
    }
}

#[test]
fn studio_ui_designer_tree_virt_ids_match_html_lowering_1_to_1() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let studio_pc_root = manifest_dir
        .join("../../ui/src/studio-ui.dotproj")
        .canonicalize()
        .expect("studio-ui.dotproj exists");
    let pc_dir = studio_pc_root.join("pc");
    let loader = FsFileLoader;

    let mut checked_files = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(&pc_dir)
        .expect("read pc dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("pc"))
        .collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let rel = entry.path().to_string_lossy().to_string();
        let graph = PcGraph::load(&rel, &loader)
            .unwrap_or_else(|e| panic!("failed to load {rel}: {e}"));
        let doc = graph.entry_doc().expect("entry doc");
        if doc.effective_target() != "html" {
            continue;
        }
        let tree = project_layer_tree(&graph);
        let html = lower_html_css(&graph)
            .unwrap_or_else(|e| panic!("failed to lower {rel}: {e}"));

        let mut html_ids = BTreeSet::new();
        for comp in &html.components {
            assert_balanced_slot_anchors_and_clean_selects(&comp.root);
            collect_html_virt_ids(&comp.root, &mut html_ids);
        }
        for (_, frame) in &html.frames {
            assert_balanced_slot_anchors_and_clean_selects(frame);
            collect_html_virt_ids(frame, &mut html_ids);
        }

        // Verify unique virt_ids across the entire DesignerTree (no sibling collisions)
        let mut seen: HashMap<String, String> = HashMap::new();
        fn check_unique(node: &PcLayerNode, seen: &mut HashMap<String, String>, rel: &str) {
            if let Some(prev) = seen.insert(node.virt_id.clone(), node.label.clone()) {
                panic!(
                    "[{rel}] duplicate virt_id `{}` on `{}` and `{}`",
                    node.virt_id, prev, node.label
                );
            }
            for ch in &node.children {
                check_unique(ch, seen, rel);
            }
        }
        for root in &tree.nodes {
            check_unique(root, &mut seen, &rel);
            assert_tree_virt_ids_in_html(&rel, root, &html_ids);
        }
        checked_files += 1;
    }

    assert!(
        checked_files >= 5,
        "expected to verify all studio-ui.dotproj html .pc files, checked {checked_files}"
    );
}

#[test]
fn text_diff_emits_replace_node_when_text_gains_style_or_changes_virt_id() {
    let before = r#"
target html
public component Card {
  render div root {
    text "Hello"
  }
}
"#;
    let after = r#"
target html
public component Card {
  render div root {
    text "Hello" {
      style { color: #fff }
    }
  }
}
"#;
    let g1 = PcGraph::load(
        "a.pc",
        &paperclip::MemoryFileLoader::default().with_file("a.pc", before),
    )
    .unwrap();
    let g2 = PcGraph::load(
        "a.pc",
        &paperclip::MemoryFileLoader::default().with_file("a.pc", after),
    )
    .unwrap();
    let h1 = lower_html_css(&g1).unwrap();
    let h2 = lower_html_css(&g2).unwrap();
    let patches = diff_html(&h1, &h2);
    assert!(
        patches
            .iter()
            .any(|p| matches!(p, HtmlPatch::ReplaceNode { .. })),
        "switching bare Text -> styled <span> must emit ReplaceNode (not ignored SetClass): {patches:?}"
    );
}

#[test]
fn studio_ui_every_designer_tree_virt_id_is_inspectable() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let studio_pc_root = manifest_dir
        .join("../../ui/src/studio-ui.dotproj")
        .canonicalize()
        .expect("studio-ui.dotproj exists");
    let pc_dir = studio_pc_root.join("pc");
    let loader = FsFileLoader;
    let empty_variants = BTreeSet::new();

    let mut entries: Vec<_> = std::fs::read_dir(&pc_dir)
        .expect("read pc dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("pc"))
        .collect();
    entries.sort_by_key(|e| e.file_name());

    let mut total_nodes = 0usize;
    let mut checked_files = 0usize;

    fn verify_node(
        file: &str,
        graph: &PcGraph,
        node: &PcLayerNode,
        variants: &BTreeSet<String>,
        total_nodes: &mut usize,
    ) {
        let insp = inspect_node(graph, &node.virt_id, variants).unwrap_or_else(|e| {
            panic!(
                "[{file}] inspect_node failed for `{}` ({:?}, slot_state={:?}, virt_id={}): {e}",
                node.label, node.kind, node.slot_state, node.virt_id
            )
        });
        assert_eq!(
            insp.virt_id, node.virt_id,
            "[{file}] inspect_node returned mismatched virt_id for `{}`",
            node.label
        );
        assert_eq!(
            insp.is_fallback_preview, node.is_fallback_preview,
            "[{file}] inspect_node fallback preview flag mismatch for `{}` ({})",
            node.label, node.virt_id
        );
        *total_nodes += 1;
        for ch in &node.children {
            verify_node(file, graph, ch, variants, total_nodes);
        }
    }

    for entry in entries {
        let rel = entry.path().to_string_lossy().to_string();
        let graph = PcGraph::load(&rel, &loader)
            .unwrap_or_else(|e| panic!("failed to load {rel}: {e}"));
        let doc = graph.entry_doc().expect("entry doc");
        if doc.effective_target() != "html" {
            continue;
        }
        let tree = project_layer_tree(&graph);
        for root in &tree.nodes {
            verify_node(&rel, &graph, root, &empty_variants, &mut total_nodes);
        }
        checked_files += 1;
    }

    assert!(checked_files >= 5, "expected >= 5 studio-ui html files, got {checked_files}");
    assert!(
        total_nodes >= 200,
        "expected >= 200 inspected nodes across studio-ui.dotproj, got {total_nodes}"
    );
}

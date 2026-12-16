use paperclip::{
    apply_mutation_with_inverse, parse_document, project_layer_tree, serialize_document,
    MemoryFileLoader, MovePosition, MutationOp, PcGraph, PcLayerKind, SlotFillWarning, SlotState,
};

const SAMPLE_PC: &str = r#"
target dotwork/brushwork

public component Lantern {
  render Entity lantern_root {
    slot header {
      Entity cap
    }
    slot children {
      Entity flame
    }
  }
}

public component Main {
  render Book {
    Scene dusk(title: "Dusk") {
      Lantern hero_lantern {
        insert header {
          Entity brass_crown
        }
      }
      Entity hill
    }
    Scene dawn(title: "Dawn") {
      Entity sun
    }
  }
}
"#;

#[test]
fn projects_components_scenes_instances_slots_and_empty_insert_rows() {
    let loader = MemoryFileLoader::default().with_file("main.pc", SAMPLE_PC);
    let graph = PcGraph::load("main.pc", &loader).expect("load graph");
    let tree = project_layer_tree(&graph);

    assert_eq!(tree.nodes.len(), 2);
    let lantern_comp = &tree.nodes[0];
    assert_eq!(lantern_comp.kind, PcLayerKind::Component);
    assert_eq!(lantern_comp.label, "Lantern");
    assert_eq!(lantern_comp.tag_type.as_deref(), Some("Entity"));
    assert_eq!(lantern_comp.children.len(), 2);
    assert_eq!(lantern_comp.children[0].kind, PcLayerKind::Slot);
    assert_eq!(lantern_comp.children[0].label, "header");
    assert_eq!(lantern_comp.children[0].children[0].label, "cap");
    assert_eq!(lantern_comp.children[1].kind, PcLayerKind::Slot);
    assert_eq!(lantern_comp.children[1].label, "children");

    let main_comp = &tree.nodes[1];
    assert_eq!(main_comp.kind, PcLayerKind::Component);
    assert_eq!(main_comp.children.len(), 2);

    // Scenes are first-class AST layers with scene_index 0 and 1!
    let dusk = &main_comp.children[0];
    assert_eq!(dusk.kind, PcLayerKind::Scene);
    assert_eq!(dusk.label, "Dusk");
    assert_eq!(dusk.scene_index, Some(0));

    let dawn = &main_comp.children[1];
    assert_eq!(dawn.kind, PcLayerKind::Scene);
    assert_eq!(dawn.label, "Dawn");
    assert_eq!(dawn.scene_index, Some(1));

    // Instance projects declared Slots as Insert rows (including empty `children` slot!)
    let inst = &dusk.children[0];
    assert_eq!(inst.kind, PcLayerKind::Instance);
    assert_eq!(inst.label, "hero_lantern");
    assert_eq!(inst.component_ref.as_deref(), Some("Lantern"));
    assert_eq!(inst.component_source_id.as_deref(), lantern_comp.source_id.as_deref());
    assert_eq!(inst.children.len(), 2);

    let header_ins = &inst.children[0];
    assert_eq!(header_ins.kind, PcLayerKind::Insert);
    assert_eq!(header_ins.slot_name.as_deref(), Some("header"));
    assert_eq!(header_ins.slot_state, Some(SlotState::Filled));
    assert!(header_ins.source_id.is_some(), "explicit insert has its own AST source_id");
    assert_eq!(header_ins.children.len(), 1);
    assert_eq!(header_ins.children[0].label, "brass_crown");
    assert!(!header_ins.children[0].is_fallback_preview);

    let children_ins = &inst.children[1];
    assert_eq!(children_ins.kind, PcLayerKind::Insert);
    assert_eq!(children_ins.slot_name.as_deref(), Some("children"));
    assert_eq!(children_ins.slot_state, Some(SlotState::Fallback));
    assert!(
        children_ins.source_id.is_none(),
        "unfilled slot must NOT steal instance.id as source_id"
    );
    assert_eq!(children_ins.instance_id.as_deref(), Some(inst.virt_id.as_str()));
    assert_eq!(children_ins.children.len(), 1, "unfilled slot with fallback exposes rendered preview");
    assert_eq!(children_ins.children[0].label, "flame");
    assert!(children_ins.children[0].is_fallback_preview);
    assert!(
        children_ins.children[0].virt_id.starts_with(&format!("{}.", inst.virt_id)),
        "fallback preview child carries canonical {{inst_virt}}.{{child_id}}"
    );
    assert!(children_ins.virt_id.contains('.'), "virtual id joins instance.slot");
}

#[test]
fn phantom_slots_never_leak_from_nested_or_fallback_instances() {
    let pc = r#"
target html

public component RowHeader {
  render div root {
    slot left { text "L" }
    slot right { text "R" }
  }
}

public component Section {
  render div root {
    slot chevron { text "▾" }
    slot title { text "Section" }
    slot children {
      RowHeader default_row
    }
    slot empty_badge {}
  }
}

public component Screen {
  render div screen_root {
    Section sec_a {
      insert title { text "Look" }
    }
    Section sec_b {
      insert title { text "Brush" }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("ui.pc", pc);
    let graph = PcGraph::load("ui.pc", &loader).expect("load graph");
    let tree = project_layer_tree(&graph);

    let screen = tree.nodes.iter().find(|n| n.label == "Screen").unwrap();
    // Component virt_id matches its render root id (NOT comp.id), while source_id keeps comp.id
    let doc = graph.entry_doc().unwrap();
    let screen_comp = doc.components.iter().find(|c| c.name == "Screen").unwrap();
    assert_eq!(screen.virt_id, screen_comp.render.as_ref().unwrap().id);
    assert_eq!(screen.source_id.as_deref(), Some(screen_comp.id.as_str()));

    assert_eq!(screen.children.len(), 2);
    let sec_a = &screen.children[0];
    let sec_b = &screen.children[1];

    let slot_names_a: Vec<&str> = sec_a.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        slot_names_a,
        vec!["chevron", "title", "children", "empty_badge"],
        "RowHeader's left/right slots MUST NOT leak onto Section"
    );

    // Sibling instances both expand cleanly (per-branch cycle stack, not shared visited set!)
    let slot_names_b: Vec<&str> = sec_b.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(slot_names_b, vec!["chevron", "title", "children", "empty_badge"]);

    // Verify states & unique fallback virt_ids across sibling instances
    assert_eq!(sec_a.children[0].slot_state, Some(SlotState::Fallback));
    assert_eq!(sec_a.children[0].children.len(), 1);
    assert_eq!(sec_a.children[0].children[0].label, "▾");
    assert_ne!(
        sec_a.children[0].children[0].virt_id,
        sec_b.children[0].children[0].virt_id,
        "sibling fallback previews must have distinct virt_ids"
    );
    assert_eq!(sec_a.children[1].slot_state, Some(SlotState::Filled));
    assert_eq!(sec_a.children[2].slot_state, Some(SlotState::Fallback));
    assert_eq!(sec_a.children[3].slot_state, Some(SlotState::Empty));
    assert!(sec_a.children[3].children.is_empty());
}

#[test]
fn emits_diagnostics_for_ambiguous_or_unknown_slot_fills_and_guards_cycles() {
    let pc = r#"
target html

public component Card {
  render div root {
    slot children { text "default" }
  }
}

public component Loop {
  render div root {
    slot children {
      Loop nested
    }
  }
}

public component Page {
  render div root {
    Card c {
      insert children { text "explicit" }
      text "shadowed direct"
      insert children { text "second explicit" }
      insert ghost { text "unknown" }
    }
    Loop l
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("diag.pc", pc);
    let graph = PcGraph::load("diag.pc", &loader).expect("load graph");
    let tree = project_layer_tree(&graph);

    let page = tree.nodes.iter().find(|n| n.label == "Page").unwrap();
    let card_inst = &page.children[0];
    assert!(card_inst
        .warnings
        .iter()
        .any(|w| matches!(w, SlotFillWarning::DuplicateInsert { slot_name, .. } if slot_name == "children")));
    assert!(card_inst
        .warnings
        .iter()
        .any(|w| matches!(w, SlotFillWarning::ShadowedDirectChildren { .. })));
    assert!(card_inst
        .warnings
        .iter()
        .any(|w| matches!(w, SlotFillWarning::UnknownSlot { slot_name, .. } if slot_name == "ghost")));
    // Explicit last-wins matches css.rs
    let ch_slot = card_inst
        .children
        .iter()
        .find(|c| c.slot_name.as_deref() == Some("children"))
        .unwrap();
    assert_eq!(ch_slot.children.len(), 1);
    assert_eq!(ch_slot.children[0].label, "second explicit");

    // Cycle terminates cleanly with is_cycle = true
    let loop_inst = &page.children[1];
    let loop_fallback_child = &loop_inst.children[0].children[0];
    assert!(loop_fallback_child.is_cycle);
}

#[test]
fn convert_to_component_slot_detach_move_and_rename_are_invertible_and_roundtrip() {
    let mut doc = parse_document(SAMPLE_PC, "main.pc").expect("parse");
    let before = doc.clone();

    // 1. Convert `hill` to a reusable Component and verify exact inverse
    let inv = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::ConvertToComponent {
            element_id: "hill".into(),
            name: "RollingHill".into(),
        },
    )
    .expect("convert to component");
    assert!(doc.components.iter().any(|c| c.name == "RollingHill"));
    // Round-trip through serializer & parser
    let src = serialize_document(&doc);
    let reparsed = parse_document(&src, "main.pc").expect("reparse converted");
    assert!(reparsed.components.iter().any(|c| c.name == "RollingHill"));
    // Undo via inverse restores exact original AST
    apply_mutation_with_inverse(&mut doc, &inv).expect("undo convert");
    assert_eq!(doc, before);

    // 2. Convert `sun` inside Dawn into a Slot and undo cleanly
    let inv_slot = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::ConvertToSlot {
            element_id: "sun".into(),
            name: "sky".into(),
        },
    )
    .expect("convert to slot");
    let src_slot = serialize_document(&doc);
    assert!(src_slot.contains("slot sky"), "{src_slot}");
    let _ = parse_document(&src_slot, "main.pc").expect("reparse slot");
    apply_mutation_with_inverse(&mut doc, &inv_slot).expect("undo slot");
    assert_eq!(doc, before);

    // 3. Detach `hero_lantern` instance -> substitutes `brass_crown` into header slot and `flame` fallback
    let inv_detach = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::DetachInstance {
            instance_id: "hero_lantern".into(),
        },
    )
    .expect("detach instance");
    let detached_src = serialize_document(&doc);
    assert!(detached_src.contains("brass_crown"), "{detached_src}");
    assert!(detached_src.contains("flame"), "{detached_src}");
    apply_mutation_with_inverse(&mut doc, &inv_detach).expect("undo detach");
    assert_eq!(doc, before);

    // 4. Move `hill` directly into `hero_lantern`'s virtual empty `children` slot via `{instance_id}.{slot_id}`!
    let loader = MemoryFileLoader::default().with_file("main.pc", SAMPLE_PC);
    let graph = PcGraph::load("main.pc", &loader).expect("graph");
    let tree = project_layer_tree(&graph);
    let children_slot_virt_id = tree.nodes[1].children[0].children[0].children[1]
        .virt_id
        .clone();
    let inv_move = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::MoveNode {
            node_id: "hill".into(),
            target_id: children_slot_virt_id,
            position: MovePosition::Inside,
        },
    )
    .expect("move hill into virtual slot");
    let moved_src = serialize_document(&doc);
    assert!(moved_src.contains("Entity hill"), "{moved_src}");
    apply_mutation_with_inverse(&mut doc, &inv_move).expect("undo move");
    assert_eq!(doc, before);

    // 5. Rename `Lantern` -> `Beacon` updates instance references & undoes cleanly
    let inv_rename = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::RenameNode {
            node_id: "Lantern".into(),
            name: "Beacon".into(),
        },
    )
    .expect("rename component");
    let renamed_src = serialize_document(&doc);
    assert!(renamed_src.contains("public component Beacon"), "{renamed_src}");
    assert!(renamed_src.contains("Beacon hero_lantern"), "{renamed_src}");
    apply_mutation_with_inverse(&mut doc, &inv_rename).expect("undo rename");
    assert_eq!(doc, before);
}

#[test]
fn parse_document_streaming_recovers_mid_token_edits_cleanly() {
    let partial = r#"
target html
public component LayerRow {
  prop depth = 0
  render div root {
    style {
      display: flex
      padding: 4px
      color: #ff"#;
    let (doc, recovered) =
        paperclip::parse_document_streaming(partial, "left-sidebar.pc").expect("tolerant parse");
    assert!(recovered);
    assert_eq!(doc.components.len(), 1);
    assert_eq!(doc.components[0].name, "LayerRow");

    let complete = r#"
target html
public component LayerRow {
  render div root {
    text "Done"
  }
}
"#;
    let (doc2, recovered2) =
        paperclip::parse_document_streaming(complete, "left-sidebar.pc").expect("complete parse");
    assert!(!recovered2);
    assert_eq!(doc2.components[0].name, "LayerRow");
}

#[test]
fn nested_same_component_caller_children_not_truncated_and_external_metadata_preserved() {
    let mut loader = MemoryFileLoader::default();
    loader.files.insert(
        "prism.pc".to_string(),
        r#"
target html
/** Flex layout @editableStyleGroups("layout", "spacing", "sizing") */
public component Stack {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Stack", styleMode: "wrapper")
  prop direction?: "row" | "column" = "column"
  prop children?: slot
}
/** Surface card @editableStyleGroups("layout", "spacing", "sizing") */
public component Card {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Card", styleMode: "wrapper")
  prop children?: slot
}
/** Action button @editableStyleGroups("layout", "spacing", "sizing") */
public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button", styleMode: "wrapper")
  prop label: string
}
"#
        .to_string(),
    );
    loader.files.insert(
        "KitchenSink.pc".to_string(),
        r#"
target html
import "./prism.pc" as prism

public component KitchenSink {
  render div root {
    prism.Stack outerStack(direction: "column") {
      prism.Card card {
        prism.Stack innerStack(direction: "row") {
          prism.Button btnPrimary(label: "Primary")
        }
      }
    }
  }
}

public component ExternalRootScreen {
  render prism.Stack shellRoot(direction: "column") {
    prism.Button shellBtn(label: "Shell")
  }
}
"#
        .to_string(),
    );

    let graph = PcGraph::load("KitchenSink.pc", &loader).expect("load graph");
    let tree = project_layer_tree(&graph);

    fn find_by_label<'a>(nodes: &'a [paperclip::PcLayerNode], label: &str) -> Option<&'a paperclip::PcLayerNode> {
        for n in nodes {
            if n.label == label {
                return Some(n);
            }
            if let Some(hit) = find_by_label(&n.children, label) {
                return Some(hit);
            }
        }
        None
    }

    let inner_stack = find_by_label(&tree.nodes, "innerStack").expect("innerStack in pcTree");
    assert!(!inner_stack.is_cycle, "caller-nested Stack must not trip CycleStack");
    assert!(inner_stack.is_external);

    let btn = find_by_label(&tree.nodes, "btnPrimary").expect("btnPrimary inside nested Stack must be in pcTree");
    assert!(btn.is_external);
    assert!(!btn.is_cycle);

    let inspected =
        paperclip::inspect_node(&graph, &btn.virt_id, &std::collections::BTreeSet::new())
            .expect("inspect btnPrimary");
    assert!(inspected.is_external);
    assert_eq!(inspected.external_source.as_deref(), Some("@fourthplaces/prism-ui"));
    assert_eq!(
        inspected.editable_style_groups,
        vec!["layout".to_string(), "spacing".to_string(), "sizing".to_string()]
    );
    assert!(!inspected.is_read_only);

    // Root-level external component (`public component ExternalRootScreen { render prism.Stack { ... } }`)
    // MUST also preserve is_external, external_source, component_ref, and editable_style_groups!
    let ext_screen = tree
        .nodes
        .iter()
        .find(|n| n.label == "ExternalRootScreen")
        .expect("ExternalRootScreen root component in pcTree");
    assert!(ext_screen.is_external, "component rendering external root must mark is_external=true");
    let ext_inspected =
        paperclip::inspect_node(&graph, &ext_screen.virt_id, &std::collections::BTreeSet::new())
            .expect("inspect ExternalRootScreen root");
    assert!(ext_inspected.is_external);
    assert_eq!(
        ext_inspected.external_source.as_deref(),
        Some("@fourthplaces/prism-ui")
    );
    assert_eq!(ext_inspected.component_ref.as_deref(), Some("Stack"));
    assert_eq!(
        ext_inspected.editable_style_groups,
        vec!["layout".to_string(), "spacing".to_string(), "sizing".to_string()]
    );
}

#[test]
fn duplicate_delete_duplicate_produces_disjoint_ast_ids() {
    use paperclip::mutate::{apply_mutation, MutationOp};
    use paperclip::parser::parse_document;

    let src = r#"
public component List {
  render div root {
    div itemA {
      style {
        padding: 4px
        style ":hover" {
          color: #ff0000
        }
      }
      slot body {
        style {
          gap: 2px
        }
        text "hello"
      }
    }
    div itemB
  }
}
"#;
    let mut doc = parse_document(src, "list.pc").expect("parse");
    let item_a_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
        paperclip::ast::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected element"),
    };
    let item_b_id = match &doc.components[0].render.as_ref().unwrap().children[1] {
        paperclip::ast::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected element"),
    };

    // Duplicate itemA -> Delete itemB (returning children.len() to 2) -> Duplicate itemA again.
    assert!(apply_mutation(&mut doc, &MutationOp::DuplicateNode { node_id: item_a_id.clone() }));
    let dup1_id = match &doc.components[0].render.as_ref().unwrap().children[1] {
        paperclip::ast::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected duplicated element at index 1"),
    };
    assert!(apply_mutation(&mut doc, &MutationOp::DeleteNode { node_id: item_b_id }));
    assert!(apply_mutation(&mut doc, &MutationOp::DuplicateNode { node_id: item_a_id.clone() }));
    let dup2_id = match &doc.components[0].render.as_ref().unwrap().children[1] {
        paperclip::ast::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected second duplicated element at index 1"),
    };
    assert_ne!(dup1_id, dup2_id, "duplicate -> delete -> duplicate must allocate distinct AST IDs");
    assert_ne!(dup1_id, item_a_id);
    assert_ne!(dup2_id, item_a_id);

    // Verify zero duplicate IDs across all 3 sibling subtrees (including nested_styles & Slot.styles).
    let mut seen = std::collections::HashSet::new();
    let root = doc.components[0].render.as_ref().unwrap();
    for ch in &root.children {
        if let paperclip::ast::ChildNode::Element(el) = ch {
            let mut sub_ids = std::collections::HashSet::new();
            paperclip::ast::collect_element_ids(el, &mut sub_ids);
            for id in sub_ids {
                assert!(seen.insert(id.clone()), "collision on AST ID `{id}` across duplicates");
            }
        }
    }
}

use paperclip::{
    apply_mutation_with_inverse, parse_document, project_layer_tree, serialize_document,
    MemoryFileLoader, MovePosition, MutationOp, PcGraph, PcLayerKind,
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
    assert_eq!(inst.component_source_id.as_deref(), Some(lantern_comp.source_id.as_str()));
    assert_eq!(inst.children.len(), 2);

    let header_ins = &inst.children[0];
    assert_eq!(header_ins.kind, PcLayerKind::Insert);
    assert_eq!(header_ins.slot_name.as_deref(), Some("header"));
    assert_eq!(header_ins.children.len(), 1);
    assert_eq!(header_ins.children[0].label, "brass_crown");

    let children_ins = &inst.children[1];
    assert_eq!(children_ins.kind, PcLayerKind::Insert);
    assert_eq!(children_ins.slot_name.as_deref(), Some("children"));
    assert!(children_ins.children.is_empty(), "empty slot stays visible as drop target");
    assert!(children_ins.virt_id.contains('.'), "virtual id joins instance.slot");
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

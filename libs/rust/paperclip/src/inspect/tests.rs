use super::*;
use super::materialize::build_permissive_registry;
use crate::eval::PropertyOrigin;
use crate::schema::validate_graph;
use crate::semantic::MemoryFileLoader;
use crate::tree::project_layer_tree;

#[test]
fn inspects_instance_per_instance_variants_and_merged_root_styles() {
    let src = r#"
target html

public component Pill {
  variant active
  variant size = sm | lg
  render button root {
    style {
      padding: 6px
      background: #222
    }
    style variant active {
      background: #4f46e5
    }
    style variant lg {
      padding: 14px
    }
    slot label {
      text "Default"
    }
  }
}

public component Demo {
  render div host {
    Pill offPill {
      text "Off"
    }
    Pill onPill(active: true, size: "lg") {
      style {
        borderRadius: 99px
      }
      insert label {
        text "Active!"
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("demo.pc", src);
    let graph = PcGraph::load("demo.pc", &loader).expect("graph loads");
    let tree = project_layer_tree(&graph);
    let demo = &tree.nodes[1];
    let off_pill = &demo.children[0];
    let on_pill = &demo.children[1];

    let off_insp = inspect_node(&graph, &off_pill.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(off_insp.kind, PcLayerKind::Instance);
    assert_eq!(off_insp.styles["background"].value, serde_json::json!("#222"));
    assert_eq!(off_insp.styles["padding"].value, serde_json::json!(6));

    let on_insp = inspect_node(&graph, &on_pill.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(on_insp.kind, PcLayerKind::Instance);
    assert!(on_insp.active_variants.contains(&"active".to_string()));
    assert!(on_insp.active_variants.contains(&"lg".to_string()));
    assert_eq!(on_insp.styles["background"].value, serde_json::json!("#4f46e5"));
    assert!(matches!(
        on_insp.styles["background"].origin,
        PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Pill"
    ));
    assert_eq!(on_insp.styles["padding"].value, serde_json::json!(14));
    assert!(matches!(
        on_insp.styles["padding"].origin,
        PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Pill"
    ));
    assert_eq!(on_insp.styles["borderRadius"].value, serde_json::json!(99));
    assert!(matches!(
        on_insp.styles["borderRadius"].origin,
        PropertyOrigin::BaseStyle { .. }
    ));
    // Wire JSON contract: struct-variant fields serialize in camelCase (`styleId`, not `style_id`)!
    let wire_json = serde_json::to_value(&on_insp).unwrap();
    assert!(wire_json["styles"]["background"]["origin"]["styleId"].is_string());
    assert!(wire_json["styles"]["background"]["origin"]["style_id"].is_null());
    assert_eq!(wire_json["styles"]["background"]["origin"]["component"], "Pill");

    // Inspect unfilled fallback slot on offPill (`label`) and its fallback text child!
    let off_label_slot = off_pill
        .children
        .iter()
        .find(|c| c.slot_name.as_deref() == Some("label"))
        .unwrap();
    let slot_insp = inspect_node(&graph, &off_label_slot.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(slot_insp.kind, PcLayerKind::Insert);
    assert!(slot_insp.is_read_only);
    let sinfo = slot_insp.slot_info.as_ref().unwrap();
    assert_eq!(sinfo.state, SlotState::Fallback);
    assert!(sinfo.can_override_in_instance);
    assert!(!sinfo.can_clear_slot);

    let fb_text = &off_label_slot.children[0];
    let fb_insp = inspect_node(&graph, &fb_text.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(fb_insp.kind, PcLayerKind::Text);
    assert!(fb_insp.is_read_only);
    assert!(fb_insp.is_fallback_preview);
    assert_eq!(fb_insp.text.unwrap().value, serde_json::json!("Default"));
    assert!(fb_insp.slot_info.as_ref().unwrap().can_override_in_instance);

    // Inspect filled slot + caller-inserted text on onPill!
    let on_label_slot = on_pill
        .children
        .iter()
        .find(|c| c.slot_name.as_deref() == Some("label"))
        .unwrap();
    let filled_slot_insp =
        inspect_node(&graph, &on_label_slot.virt_id, &BTreeSet::new()).unwrap();
    assert!(!filled_slot_insp.is_read_only);
    assert_eq!(
        filled_slot_insp.slot_info.as_ref().unwrap().state,
        SlotState::Filled
    );
    assert!(filled_slot_insp.slot_info.as_ref().unwrap().can_clear_slot);

    let caller_text = &on_label_slot.children[0];
    let caller_text_insp =
        inspect_node(&graph, &caller_text.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(caller_text_insp.kind, PcLayerKind::Text);
    assert!(!caller_text_insp.is_read_only);
    assert!(!caller_text_insp.is_fallback_preview);
    assert_eq!(
        caller_text_insp.text.unwrap().value,
        serde_json::json!("Active!")
    );
}

#[test]
fn inspects_frame_index_shorthand_and_component_root() {
    let src = r#"
target html

public component Card {
  render div cardRoot {
    style { display: flex }
    text "Hello"
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("card.pc", src);
    let graph = PcGraph::load("card.pc", &loader).unwrap();
    let insp = inspect_node(&graph, "frame:0", &BTreeSet::new()).unwrap();
    assert_eq!(insp.kind, PcLayerKind::Component);
    assert_eq!(insp.name.as_deref(), Some("Card"));
    assert_eq!(insp.styles["display"].value, serde_json::json!("flex"));
}

#[test]
fn inspects_pseudo_styles_and_node_scoped_diagnostics() {
    let src = r#"
target html

public component InputField {
  render div wrap {
    input field {
      style {
        color: #fff
      }
      style "::placeholder" {
        color: #888
      }
      style ":hover" {
        borderColor: #4f46e5
      }
    }
    div brokenSibling {
      style {
        background: var(doesNotExistToken)
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("input.pc", src);
    let graph = PcGraph::load("input.pc", &loader).unwrap();
    let tree = project_layer_tree(&graph);
    let wrap = &tree.nodes[0];
    let field = &wrap.children[0];
    let broken = &wrap.children[1];

    let field_insp = inspect_node(&graph, &field.virt_id, &BTreeSet::new()).unwrap();
    assert_eq!(
        field_insp.pseudo_styles["::placeholder"]["color"].value,
        serde_json::json!("#888")
    );
    assert_eq!(
        field_insp.pseudo_styles[":hover"]["borderColor"].value,
        serde_json::json!("#4f46e5")
    );
    assert!(
        field_insp.diagnostics.is_empty(),
        "healthy sibling must not receive diagnostics from brokenSibling: {:?}",
        field_insp.diagnostics
    );

    let broken_insp = inspect_node(&graph, &broken.virt_id, &BTreeSet::new()).unwrap();
    assert!(
        !broken_insp.diagnostics.is_empty(),
        "brokenSibling must surface its own unresolved token diagnostic"
    );
}

#[test]
fn materialize_slot_fallback_substitutes_props_cross_file_tokens_and_components_and_roundtrips_undo() {
    use crate::mutate::{apply_mutation_with_inverse, MutationOp};
    use crate::serialize::serialize_document;

    let tokens_src = r#"
target html
public token accent #4f46e5
"#;
    let private_tokens_src = r#"
target html
public token secretTint #ff00aa
public style secretPill {
  borderRadius: 12px
}
"#;
    let card_src = r#"
target html
import "./tokens.pc" as tok
import "./private-tokens.pc" as priv

public component Badge {
  render span badgeRoot {
    text "B"
  }
}

public component Card {
  prop heading = "Fallback Heading"
  render div root {
    slot header {
      div headerBox {
        style extends priv.secretPill {
          color: var(tok.accent)
          background: var(priv.secretTint)
        }
        Badge icon {}
        text heading
      }
    }
  }
}
"#;
    let page_src = r#"
target html
import "./tokens.pc" as theme
import "./card.pc" as ui

public component Page {
  render div host {
    ui.Card hero(heading: "Custom Title") {}
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_src)
        .with_file("private-tokens.pc", private_tokens_src)
        .with_file("card.pc", card_src)
        .with_file("page.pc", page_src);
    let graph = PcGraph::load("page.pc", &loader).unwrap();
    let page_doc = graph.documents.get("page.pc").unwrap().clone();
    let card_doc = graph.documents.get("card.pc").unwrap();
    let card_comp = &card_doc.components[1];
    let hero_el = match &page_doc.components[0].render.as_ref().unwrap().children[0] {
        ChildNode::Element(el) => el,
        _ => panic!("expected hero element"),
    };

    let materialized = materialize_slot_fallback(
        &graph,
        "page.pc",
        hero_el,
        "card.pc",
        card_comp,
        "header",
    )
    .expect("materialize succeeds");

    // Apply MutationOp::OverrideSlot and verify serialized output + zero validation errors + algebraic undo!
    let mut mutated = (*page_doc).clone();
    let inverse = apply_mutation_with_inverse(
        &mut mutated,
        &MutationOp::OverrideSlot {
            instance_id: hero_el.id.clone(),
            slot_name: "header".to_string(),
            children: materialized,
        },
    )
    .expect("OverrideSlot succeeds");

    let serialized = serialize_document(&mutated);
    assert!(
        serialized.contains("insert header"),
        "must emit insert header: {serialized}"
    );
    assert!(
        serialized.contains("\"Custom Title\""),
        "must substitute instance prop `heading`: {serialized}"
    );
    assert!(
        serialized.contains("var(theme.accent)"),
        "must rewrite imported token to caller alias `theme.accent`: {serialized}"
    );
    assert!(
        serialized.contains("#ff00aa"),
        "must inline unimported token `priv.secretTint` as literal: {serialized}"
    );
    assert!(
        serialized.contains("borderRadius: 12px"),
        "must flatten unimported mixin `priv.secretPill`: {serialized}"
    );
    assert!(
        serialized.contains("ui.Badge"),
        "must qualify cross-file component `Badge` as `ui.Badge`: {serialized}"
    );

    // Reload full graph with mutated page.pc and verify ZERO validation diagnostics!
    let updated_loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_src)
        .with_file("private-tokens.pc", private_tokens_src)
        .with_file("card.pc", card_src)
        .with_file("page.pc", &serialized);
    let updated_graph = PcGraph::load("page.pc", &updated_loader).expect("updated graph parses");
    let reg = build_permissive_registry(&updated_graph);
    let diags = validate_graph(&updated_graph, &reg);
    assert!(
        diags.is_empty(),
        "materialized page.pc must have 0 diagnostics, got: {diags:?}"
    );

    // Apply algebraic inverse (undo) and confirm page.pc returns to its exact original serialized form!
    apply_mutation_with_inverse(&mut mutated, &inverse).expect("inverse undo succeeds");
    assert_eq!(
        serialize_document(&mutated),
        serialize_document(&page_doc),
        "undoing OverrideSlot must restore exact original document"
    );
}

#[test]
fn inspects_and_validates_nested_override_paths_target_variants_and_override_variants() {
    let src = r##"
target html

public component Badge {
variant active
render span badgeRoot {
    style {
        color: #999999
    }
    style variant active {
        color: #00ffaa
    }
    text "New"
}
}

public component HeroCard {
variant hovered
render article root {
    div body {
        h2 heading {
            style {
                color: #ffffff
            }
            text "Title"
        }
        Badge tag
    }
}
}

HeroCard() {
override body.heading {
    style {
        color: #ff4488
    }
    style variant hovered {
        opacity: 0.7
    }
}
override body.tag {
    variant active
}
}
"##;
    let loader = MemoryFileLoader::default().with_file("card.pc", src);
    let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");
    let reg = build_permissive_registry(&graph);

    // 1. Validation: `style variant hovered` inside `override body.heading` must validate against HeroCard's variants (0 errors!)
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == crate::DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected 0 schema errors, got: {errors:?}");

    // 2. Inspect `body.heading` inside the top-level `HeroCard()` instance -> must see `PropertyOrigin::Override`!
    let doc = graph.documents.get("card.pc").unwrap();
    let inst_id = &doc.frames[0].id;
    let hero_body = match &doc.components[1].render.as_ref().unwrap().children[0] {
        ChildNode::Element(el) => el,
        _ => panic!("expected body div"),
    };
    let heading_id = match &hero_body.children[0] {
        ChildNode::Element(el) => &el.id,
        _ => panic!("expected heading h2"),
    };
    let tag_id = match &hero_body.children[1] {
        ChildNode::Element(el) => &el.id,
        _ => panic!("expected Badge tag"),
    };

    let heading_virt = format!("{inst_id}.{heading_id}");
    let mut hovered_set = BTreeSet::new();
    hovered_set.insert("hovered".to_string());
    let inspected_heading = inspect_node(&graph, &heading_virt, &hovered_set)
        .expect("inspect overridden heading");
    let color = inspected_heading.styles.get("color").expect("color style");
    assert_eq!(color.value, serde_json::json!("#ff4488"));
    assert!(
        matches!(color.origin, PropertyOrigin::Override { ref path, .. } if path == &vec!["body".to_string(), "heading".to_string()]),
        "expected Override origin on body.heading, got {:?}",
        color.origin
    );
    let opacity = inspected_heading.styles.get("opacity").expect("variant override opacity");
    assert_eq!(opacity.value, serde_json::json!(0.7));

    // 3. Inspect `Badge tag` inside `HeroCard()` -> `override body.tag { variant active }` activates `active`!
    let tag_virt = format!("{inst_id}.{tag_id}");
    let empty_variants = BTreeSet::new();
    let inspected_tag = inspect_node(&graph, &tag_virt, &empty_variants)
        .expect("inspect overridden Badge tag");
    assert!(
        inspected_tag.active_variants.iter().any(|v| v == "active"),
        "override variant `active` should activate on Badge tag, got {:?}",
        inspected_tag.active_variants
    );
    let tag_color = inspected_tag.styles.get("color").expect("tag color");
    assert_eq!(tag_color.value, serde_json::json!("#00ffaa"));
}

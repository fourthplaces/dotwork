use super::*;
use crate::ast::*;
use crate::parser::parse_document;
use crate::serialize::serialize_document;

#[test]
fn pseudo_style_duplicate_and_prop_variant_token_ops_roundtrip_algebraic_undo() {
    let src = r#"
target html

public token ink #ffffff

public component Card {
  render div cardRoot {
    button cta {
      style {
        color: var(ink)
      }
      text "Save"
    }
  }
}
"#;
    let mut doc = parse_document(src, "card.pc").expect("parse");
    let original = serialize_document(&doc);
    let cta_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
        ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected button cta"),
    };

    // 1. Pseudo-style set & invalid-cascade rejection
    assert!(
        apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetElementPseudoStyleDecl {
                element_id: cta_id.clone(),
                variant_combo: Vec::new(),
                pseudo: ".evil > span".to_string(),
                property: "color".to_string(),
                value: Expr::HexColor("#ff0000".to_string()),
            },
        )
        .is_none(),
        "cascade pseudo selector must be rejected"
    );
    let inv_pseudo = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetElementPseudoStyleDecl {
            element_id: cta_id.clone(),
            variant_combo: Vec::new(),
            pseudo: ":hover".to_string(),
            property: "background".to_string(),
            value: Expr::HexColor("#4f46e5".to_string()),
        },
    )
    .expect("set :hover");
    assert!(serialize_document(&doc).contains("style \":hover\""));

    // 2. DuplicateNode on child element
    let inv_dup = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::DuplicateNode {
            node_id: cta_id.clone(),
        },
    )
    .expect("duplicate cta");
    assert!(serialize_document(&doc).contains("ctaCopy"));

    // 3. AddProp, AddVariant (boolean + exclusive), AddToken
    let inv_prop = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::AddProp {
            component: "Card".to_string(),
            name: "title".to_string(),
            prop_type: None,
            default: Some(Expr::Str("Hello".to_string())),
        },
    )
    .expect("AddProp");
    let inv_var = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::AddVariant {
            component: "Card".to_string(),
            name: "tone".to_string(),
            states: vec!["neutral".to_string(), "accent".to_string()],
        },
    )
    .expect("AddVariant");
    let inv_tok = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::AddToken {
            name: "accent".to_string(),
            is_public: true,
            value: Expr::HexColor("#6366f1".to_string()),
        },
    )
    .expect("AddToken");

    let mid = serialize_document(&doc);
    assert!(mid.contains("prop title = \"Hello\""), "{mid}");
    assert!(mid.contains("variant tone = neutral | accent"), "{mid}");
    assert!(mid.contains("public token accent = #6366f1"), "{mid}");

    // Undo everything in reverse order -> byte-identical original!
    apply_mutation_with_inverse(&mut doc, &inv_tok).expect("undo token");
    apply_mutation_with_inverse(&mut doc, &inv_var).expect("undo variant");
    apply_mutation_with_inverse(&mut doc, &inv_prop).expect("undo prop");
    apply_mutation_with_inverse(&mut doc, &inv_dup).expect("undo dup");
    apply_mutation_with_inverse(&mut doc, &inv_pseudo).expect("undo pseudo");
    assert_eq!(serialize_document(&doc), original);
}

#[test]
fn text_node_style_mutation_and_style_extends_round_trip() {
    let src = r#"target html

public style HeadingH2 {
    font-family: "Inter"
    font-size: 24px
    font-weight: 700
    line-height: 1.2
}

public component Hero {
    render div {
        text headline "Hello World"
    }
}
"#;
    let mut doc = parse_document(src, "hero.pc").expect("parse");
    let original = serialize_document(&doc);

    let text_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
        ChildNode::Text { id, .. } => id.clone(),
        other => panic!("expected text node, got {other:?}"),
    };

    // 1. Apply a reusable Text Style mixin directly onto the `text` node
    let inv_ext = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetStyleExtends {
            element_id: text_id.clone(),
            variant_combo: Vec::new(),
            mixins: vec!["HeadingH2".to_string()],
        },
    )
    .expect("set style extends on text node");

    // 2. Add a local override declaration (`line-clamp: 2`) on the `text` node
    let inv_decl = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetElementStyleDecl {
            element_id: text_id.clone(),
            variant_combo: Vec::new(),
            property: "line-clamp".to_string(),
            value: Expr::Number(2.0),
        },
    )
    .expect("set style decl on text node");

    let mid = serialize_document(&doc);
    assert!(mid.contains("style extends HeadingH2"), "{mid}");
    assert!(mid.contains("line-clamp: 2"), "{mid}");

    // 3. Undo both mutations -> returns cleanly to original AST without empty style block
    apply_mutation_with_inverse(&mut doc, &inv_decl).expect("undo decl");
    apply_mutation_with_inverse(&mut doc, &inv_ext).expect("undo extends");
    assert_eq!(serialize_document(&doc), original);

    // 4. Create a brand-new reusable Text Style mixin + apply it, then undo both!
    let inv_new_style = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::AddStyleMixin {
            name: "CaptionSmall".to_string(),
            is_public: true,
            declarations: vec![
                (
                    "font-size".to_string(),
                    Expr::Measurement {
                        value: 12.0,
                        unit: "px".to_string(),
                    },
                ),
                ("font-weight".to_string(), Expr::Number(500.0)),
            ],
        },
    )
    .expect("AddStyleMixin");
    let inv_apply_new = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetStyleExtends {
            element_id: text_id,
            variant_combo: Vec::new(),
            mixins: vec!["CaptionSmall".to_string()],
        },
    )
    .expect("apply new style mixin");
    let with_new = serialize_document(&doc);
    assert!(with_new.contains("public style CaptionSmall"), "{with_new}");
    assert!(with_new.contains("style extends CaptionSmall"), "{with_new}");

    apply_mutation_with_inverse(&mut doc, &inv_apply_new).expect("undo apply new");
    apply_mutation_with_inverse(&mut doc, &inv_new_style).expect("undo add style mixin");
    assert_eq!(serialize_document(&doc), original);
}

#[test]
fn override_mutation_ops_roundtrip_algebraic_undo_and_prune_empty_blocks() {
    let src = r##"
target html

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
    }
}
}

HeroCard()
"##;
    let mut doc = parse_document(src, "card.pc").expect("parse");
    let original = serialize_document(&doc);
    let inst_id = doc.frames[0].id.clone();

    // 1. Set base override style on `body.heading`
    let inv_style = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetOverrideStyleDecl {
            instance_id: inst_id.clone(),
            path: vec!["body".into(), "heading".into()],
            variant_combo: Vec::new(),
            property: "color".into(),
            value: Expr::HexColor("#ff4488".into()),
        },
    )
    .expect("SetOverrideStyleDecl");

    // 2. Set variant-scoped override style + override attr + override variants
    let inv_var_style = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetOverrideStyleDecl {
            instance_id: inst_id.clone(),
            path: vec!["body".into(), "heading".into()],
            variant_combo: vec!["hovered".into()],
            property: "opacity".into(),
            value: Expr::Number(0.8),
        },
    )
    .expect("SetOverrideStyleDecl variant");
    let inv_attr = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetOverrideAttr {
            instance_id: inst_id.clone(),
            path: vec!["body".into(), "heading".into()],
            attr: "data-role".into(),
            value: Expr::Str("featured".into()),
        },
    )
    .expect("SetOverrideAttr");
    let inv_variants = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetOverrideVariants {
            instance_id: inst_id.clone(),
            path: vec!["body".into(), "heading".into()],
            variants: vec!["hovered".into()],
        },
    )
    .expect("SetOverrideVariants");

    let mid = serialize_document(&doc);
    assert!(mid.contains("override body.heading"), "{mid}");
    assert!(mid.contains("#ff4488"), "{mid}");
    assert!(mid.contains("style variant hovered"), "{mid}");
    assert!(mid.contains("variant hovered"), "{mid}");

    // 3. Undo all 4 ops in reverse -> exact original document with zero empty override shells!
    apply_mutation_with_inverse(&mut doc, &inv_variants).expect("undo variants");
    apply_mutation_with_inverse(&mut doc, &inv_attr).expect("undo attr");
    apply_mutation_with_inverse(&mut doc, &inv_var_style).expect("undo var style");
    apply_mutation_with_inverse(&mut doc, &inv_style).expect("undo style");
    assert!(doc.frames[0].overrides.is_empty(), "empty override must be pruned");
    assert_eq!(serialize_document(&doc), original);
}

#[test]
fn set_element_tag_swaps_container_layout_and_roundtrips_inverse() {
    let src = r#"target swiftui

public component Card {
  render VStack {
    style {
      padding: 16px
      gap: 8px
    }
    Text {
      text "Hello"
    }
  }
}
"#;
    let mut doc = parse_document(src, "card.pc").expect("parse");
    let original = serialize_document(&doc);
    let root_id = doc.components[0].render.as_ref().unwrap().id.clone();
    let inv = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetElementTag {
            element_id: root_id.clone(),
            tag: "HStack".to_string(),
        },
    )
    .expect("setElementTag");
    let swapped = serialize_document(&doc);
    assert!(swapped.contains("render HStack {"), "{swapped}");
    assert!(swapped.contains("padding: 16px"), "{swapped}");
    assert!(swapped.contains("text \"Hello\""), "{swapped}");

    // Reject invalid / empty tag identifiers cleanly.
    assert!(apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetElementTag {
            element_id: root_id,
            tag: "bad tag!".to_string(),
        },
    )
    .is_none());

    apply_mutation_with_inverse(&mut doc, &inv).expect("undo setElementTag");
    assert_eq!(serialize_document(&doc), original);
}

#[test]
fn blend_prop_and_stop_mutations_roundtrip_algebraic_inverse() {
    let src = r#"
target html

public component PulseCard {
  variant peak

  blend time pulse {
    duration: 2s
    loop: infinite
    0% -> *
    50% -> peak with easeOut
    100% -> *
  }

  render div root {
    style { opacity: 0.5 }
    style variant peak { opacity: 1 }
  }
}
"#;
    let mut doc = parse_document(src, "pulse.pc").expect("parse");
    let original = serialize_document(&doc);

    // 1. SetBlendProp (`loop: pingpong`) + inverse undo
    let inv_loop = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetBlendProp {
            component: "PulseCard".to_string(),
            blend_index: 0,
            property: "loop".to_string(),
            value: Some(Expr::Keyword("pingpong".to_string())),
        },
    )
    .expect("setBlendProp");
    assert!(serialize_document(&doc).contains("loop: pingpong"));
    apply_mutation_with_inverse(&mut doc, &inv_loop).expect("undo setBlendProp");
    assert_eq!(serialize_document(&doc), original);

    // 2. RetimeBlendStop (`50% -> 72%`) preserves `with easeOut` + exact inverse undo!
    let inv_retime = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::RetimeBlendStop {
            component: "PulseCard".to_string(),
            blend_index: 0,
            stop_index: 1,
            at: Expr::Measurement {
                value: 72.0,
                unit: "%".to_string(),
            },
        },
    )
    .expect("retime stop");
    assert!(
        serialize_document(&doc).contains("72% -> peak with easeOut"),
        "RetimeBlendStop must preserve inline easing"
    );
    apply_mutation_with_inverse(&mut doc, &inv_retime).expect("undo retime");
    assert_eq!(serialize_document(&doc), original);

    // 2b. RemoveBlendStop + exact-index restore inverse!
    let inv_rm = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::RemoveBlendStop {
            component: "PulseCard".to_string(),
            blend_index: 0,
            stop_index: 1,
        },
    )
    .expect("remove stop");
    assert!(!serialize_document(&doc).contains("50% -> peak"));
    apply_mutation_with_inverse(&mut doc, &inv_rm).expect("undo remove at exact index");
    assert_eq!(serialize_document(&doc), original);

    // 3. Insert new stop (`30% -> beat30`) + inverse remove
    let inv_add = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::UpsertBlendStop {
            component: "PulseCard".to_string(),
            blend_index: 0,
            stop_index: None,
            insert_at: None,
            at: Expr::Measurement {
                value: 30.0,
                unit: "%".to_string(),
            },
            state: "beat30".to_string(),
            easing: None,
        },
    )
    .expect("insert stop");
    let added = serialize_document(&doc);
    assert!(added.contains("variant beat30"));
    assert!(added.contains("30% -> beat30"));
    apply_mutation_with_inverse(&mut doc, &inv_add).expect("undo insert");
    assert!(!serialize_document(&doc).contains("30% -> beat30"));
}

#[test]
fn upsert_component_source_has_disjoint_field_paths_and_algebraic_undo() {
    let initial = r#"target html
public component Shell {
  render div root { text "Shell" }
}
"#;
    let mut doc = parse_document(initial, "playground.pc").expect("parse");

    let op_a = MutationOp::UpsertComponentSource {
        name: "CardA".to_string(),
        source: "public component CardA { prop title: string = \"A\" render div root { text title } }".to_string(),
    };
    let op_b = MutationOp::UpsertComponentSource {
        name: "CardB".to_string(),
        source: "public component CardB { prop title: string = \"B\" render div root { text title } }".to_string(),
    };

    // Disjoint FieldPath segments -> commutative merge inside the exact same .pc file!
    assert_eq!(op_a.address_segments(), vec!["component", "CardA"]);
    assert_eq!(op_b.address_segments(), vec!["component", "CardB"]);
    assert_ne!(op_a.address_segments(), op_b.address_segments());

    let inv_a = apply_mutation_with_inverse(&mut doc, &op_a).expect("upsert A");
    let inv_b = apply_mutation_with_inverse(&mut doc, &op_b).expect("upsert B");
    assert_eq!(doc.components.len(), 3);
    assert!(serialize_document(&doc).contains("component CardA"));
    assert!(serialize_document(&doc).contains("component CardB"));

    // Replace CardA in-place and undo/redo cleanly without disturbing Shell or CardB!
    let op_a2 = MutationOp::UpsertComponentSource {
        name: "CardA".to_string(),
        source: "public component CardA { prop title: string = \"A2\" render div root { text title } }".to_string(),
    };
    let inv_a2 = apply_mutation_with_inverse(&mut doc, &op_a2).expect("replace A");
    assert!(serialize_document(&doc).contains("\"A2\""));
    let redo_a2 = apply_mutation_with_inverse(&mut doc, &inv_a2).expect("undo replace A");
    assert!(serialize_document(&doc).contains("\"A\""));
    assert!(!serialize_document(&doc).contains("\"A2\""));
    apply_mutation_with_inverse(&mut doc, &redo_a2).expect("redo replace A");
    assert!(serialize_document(&doc).contains("\"A2\""));

    // Undo original inserts of CardB and CardA -> back to original Shell only!
    apply_mutation_with_inverse(&mut doc, &inv_b).expect("undo B");
    apply_mutation_with_inverse(&mut doc, &inv_a).expect("undo A");
    assert_eq!(doc.components.len(), 1);
    assert_eq!(doc.components[0].name, "Shell");
}

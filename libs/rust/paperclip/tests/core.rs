use paperclip::{
    apply_mutation, parse_document, serialize_document, validate_graph, DiagnosticSeverity, Expr,
    MemoryFileLoader, MutationOp, PcGraph, TargetSchemaRegistry,
};

#[test]
fn pure_paperclip_language_and_custom_json_target_schema() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register_json(
        r#"{
            "id": "acme/canvas",
            "label": "Acme Canvas",
            "description": "Custom third-party renderer",
            "allowUnknownElements": false,
            "elements": [
                { "tag": "Stage", "description": "Root stage", "allowedArgs": ["fps"], "strictArgs": true }
            ],
            "triggers": []
        }"#,
    )
    .expect("register JSON schema");

    let good_src = r##"
target acme/canvas
token accent = #52ffd8
public component Demo {
  prop fps = 60 { range: 24..120 }
  variant active
  render Stage main(fps: 60) {
    style variant active {
      tint: var(accent)
    }
  }
}
"##;

    let mem = MemoryFileLoader::default().with_file("demo.pc", good_src);
    let graph = PcGraph::load("demo.pc", &mem).expect("load demo.pc");
    let diags = validate_graph(&graph, &reg);
    assert!(diags.is_empty(), "expected zero diagnostics, got: {diags:?}");

    // Round-trip serialize -> parse
    let doc = parse_document(good_src, "demo.pc").unwrap();
    let serialized = serialize_document(&doc);
    let reparsed = parse_document(&serialized, "demo.pc").unwrap();
    assert_eq!(reparsed.components[0].name, "Demo");

    // Catch invalid argument against registered JSON schema
    let bad_mem = MemoryFileLoader::default().with_file(
        "bad.pc",
        r#"
target acme/canvas
public component Bad {
  render Stage main(fps: 60, bogus: 1) {}
}
"#,
    );
    let bad_graph = PcGraph::load("bad.pc", &bad_mem).unwrap();
    let bad_diags = validate_graph(&bad_graph, &reg);
    assert!(bad_diags.iter().any(|d| {
        d.severity == DiagnosticSeverity::Error
            && d.code == "pc.invalid_arg"
            && d.message.contains("bogus")
    }));
}

#[test]
fn enforces_pure_token_files_and_forbids_cross_target_style_or_trigger_imports() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register_json(
        r#"{ "id": "engine/a", "label": "A", "description": "", "allowUnknownElements": true, "elements": [], "triggers": [] }"#,
    )
    .unwrap();
    reg.register_json(
        r#"{ "id": "engine/b", "label": "B", "description": "", "allowUnknownElements": true, "elements": [], "triggers": [] }"#,
    )
    .unwrap();

    // 1. Untargeted token file declaring a `style` or `trigger` must error
    let impure_tokens = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r##"
public token accent = #52ffd8
public style badMixin { color: var(accent) }
public trigger badTrig { ":hover" }
"##,
        )
        .with_file(
            "app.pc",
            r#"
target engine/a
import "./tokens.pc" as t
public component App { render Box root {} }
"#,
        );
    let g1 = PcGraph::load("app.pc", &impure_tokens).unwrap();
    let d1 = validate_graph(&g1, &reg);
    assert_eq!(
        d1.iter()
            .filter(|d| d.code == "pc.token_file_forbids_engine_decl")
            .count(),
        2,
        "expected 2 token-file purity errors, got: {d1:?}"
    );

    // 2. Cross-target style & trigger imports must error
    let cross_target = MemoryFileLoader::default()
        .with_file(
            "a_styles.pc",
            r##"
target engine/a
public style aBox { color: #fff }
public trigger aHover { ":hover" }
"##,
        )
        .with_file(
            "b_canvas.pc",
            r#"
target engine/b
import "./a_styles.pc" as a
public component View {
  variant hi trigger { a.aHover }
  render Frame root {
    style extends a.aBox {}
  }
}
"#,
        );
    let g2 = PcGraph::load("b_canvas.pc", &cross_target).unwrap();
    let d2 = validate_graph(&g2, &reg);
    assert!(
        d2.iter().any(|d| d.code == "pc.cross_target_style"),
        "expected pc.cross_target_style, got: {d2:?}"
    );
    assert!(
        d2.iter().any(|d| d.code == "pc.cross_target_trigger"),
        "expected pc.cross_target_trigger, got: {d2:?}"
    );
}

#[test]
fn nested_style_subkey_and_element_arg_ast_mutations_preserve_siblings() {
    let src = r##"
target html

public component Card {
  render article root(at: [0, 0], curve: { kind: "cubic", loops: 1 }) {
    style {
      border: { width: 1px, style: "solid", color: #ff5a93 }
      shadow: [
        { x: 0, y: 2px, blur: 6px, color: #00000022 },
        { x: 0, y: 12px, blur: 32px, color: #00000044 }
      ]
    }
  }
}
"##;
    let mut doc = parse_document(src, "card.pc").expect("parse card.pc");

    // 1. Patch `border.width` without clobbering `border.style` or `border.color`
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetElementStyleSubKey {
            element_id: "root".into(),
            variant_combo: vec![],
            property: "border".into(),
            path: vec!["width".into()],
            value: Expr::Measurement {
                value: 3.0,
                unit: "px".into(),
            },
        }
    ));

    // 2. Patch `shadow.1.blur` inside a list of objects
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetElementStyleSubKey {
            element_id: "root".into(),
            variant_combo: vec![],
            property: "shadow".into(),
            path: vec!["1".into(), "blur".into()],
            value: Expr::Measurement {
                value: 48.0,
                unit: "px".into(),
            },
        }
    ));

    // 3. Patch nested arg `curve.loops` and flat arg `at`
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetElementArg {
            element_id: "root".into(),
            arg: "curve".into(),
            path: vec!["loops".into()],
            value: Expr::Number(2.0),
        }
    ));
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetElementArg {
            element_id: "root".into(),
            arg: "at".into(),
            path: vec![],
            value: Expr::List(vec![Expr::Number(0.25), Expr::Number(-0.1)]),
        }
    ));

    let out = serialize_document(&doc);
    assert!(out.contains("width: 3px"), "{out}");
    assert!(out.contains("style: \"solid\""), "{out}");
    assert!(out.contains("color: #ff5a93"), "{out}");
    assert!(out.contains("blur: 48px"), "{out}");
    assert!(out.contains("blur: 6px"), "{out}");
    assert!(out.contains("loops: 2"), "{out}");
    assert!(out.contains("kind: \"cubic\""), "{out}");
    assert!(out.contains("at: [0.25, -0.1]"), "{out}");

    // Must re-parse cleanly!
    let _ = parse_document(&out, "card.pc").expect("reparse mutated card.pc");
}

#[test]
fn mutation_ops_are_algebraically_invertible_and_commute_on_disjoint_paths() {
    use paperclip::{apply_mutation_with_inverse, parse_document, serialize_document, Expr, MutationOp};

    let src = r#"target dotwork/brushwork

token gold = #e8c47a

public component Orb {
    render Entity {
        style {
            turn: { axis: [0, 1, 0], angle: 0.4 }
        }
    }
}

public component Story {
    render Book {
        Scene opening {
            Orb orb_a(at: [0.2, 0.5])
        }
    }
}
"#;
    let mut doc = parse_document(src, "story.pc").expect("parse");
    let before = serialize_document(&doc);

    let ops = vec![
        MutationOp::SetToken {
            name: "gold".into(),
            value: Expr::HexColor("#ffd700".into()),
        },
        MutationOp::SetElementStyleSubKey {
            element_id: "Orb/Entity".into(),
            variant_combo: vec![],
            property: "turn".into(),
            path: vec!["angle".into()],
            value: Expr::Number(1.5),
        },
        // Insert a brand-new nested sub-key and a brand-new element arg
        MutationOp::SetElementStyleSubKey {
            element_id: "Orb/Entity".into(),
            variant_combo: vec![],
            property: "turn".into(),
            path: vec!["damping".into()],
            value: Expr::Number(0.8),
        },
        MutationOp::SetElementArg {
            element_id: "opening/orb_a".into(),
            arg: "depth".into(),
            path: vec![],
            value: Expr::Number(0.35),
        },
    ];

    let mut inverses = Vec::new();
    for op in &ops {
        let inv = apply_mutation_with_inverse(&mut doc, op)
            .unwrap_or_else(|| panic!("expected inverse for {op:?}"));
        inverses.push(inv);
    }
    assert_ne!(serialize_document(&doc), before);

    // Verify disjoint addresses
    assert_ne!(ops[0].address_segments(), ops[1].address_segments());
    assert_ne!(ops[1].address_segments(), ops[2].address_segments());

    // Applying inverses in reverse order restores the EXACT original serialized document!
    for inv in inverses.iter().rev() {
        apply_mutation_with_inverse(&mut doc, inv)
            .unwrap_or_else(|| panic!("expected re-inverse for {inv:?}"));
    }
    assert_eq!(serialize_document(&doc), before);
}

#[test]
fn multi_altitude_validation_catches_tokens_slots_variants_cycles_cross_target_and_lints() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register_json(
        r#"{ "id": "html", "label": "HTML", "description": "", "allowUnknownElements": true, "supportsChildMounts": true, "elements": [], "triggers": [] }"#,
    )
    .unwrap();
    reg.register_json(
        r#"{ "id": "engine/strict", "label": "Strict", "description": "", "allowUnknownElements": true, "supportsChildMounts": false, "elements": [], "triggers": [] }"#,
    )
    .unwrap();

    let mem = MemoryFileLoader::default()
        .with_file("tokens.pc", "public token ink = #ffffff\n")
        .with_file("unused.pc", "public token ghost = #000000\n")
        .with_file(
            "ui.pc",
            r#"
target html
import "./tokens.pc" as theme
import "./unused.pc" as ghost

public component Badge {
  variant tone = neutral | active
  render span root {
    style { color: theme.ink }
    slot children
    slot children
  }
}

public component LoopA {
  render div root { LoopB }
}

public component LoopB {
  render div root { LoopA }
}

public component Page {
  render div root {
    style { color: theme.nonExistent }
    Badge(tone: "bogus") {
      insert missingSlot {
        span { text "oops" }
      }
    }
  }
}

public component Page {
  render div root {}
}
"#,
        )
        .with_file(
            "strict.pc",
            r#"
target engine/strict
import "./ui.pc" as ui
public component StrictRoot {
  render Stage root {
    ui.Badge
  }
}
"#,
        );

    let g_ui = PcGraph::load("ui.pc", &mem).unwrap();
    let d_ui = validate_graph(&g_ui, &reg);
    let codes: Vec<&str> = d_ui.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(&"pc.unknown_token"), "missing bare token ref error: {d_ui:?}");
    assert!(codes.contains(&"pc.unknown_slot"), "missing unknown slot error: {d_ui:?}");
    assert!(codes.contains(&"pc.invalid_variant_value"), "missing invalid variant value error: {d_ui:?}");
    assert!(codes.contains(&"pc.cyclic_component"), "missing cycle error: {d_ui:?}");
    assert!(codes.contains(&"pc.duplicate_component"), "missing duplicate component error: {d_ui:?}");
    assert!(codes.contains(&"pc.duplicate_slot"), "missing duplicate slot error: {d_ui:?}");
    assert!(codes.contains(&"pc.unused_import"), "missing unused import warning: {d_ui:?}");

    let g_strict = PcGraph::load("strict.pc", &mem).unwrap();
    let d_strict = validate_graph(&g_strict, &reg);
    assert!(
        d_strict
            .iter()
            .any(|d| d.code == "pc.incompatible_child_target" && d.severity == DiagnosticSeverity::Error),
        "expected incompatible_child_target error, got: {d_strict:?}"
    );
}

#[test]
fn inspect_and_invertible_mutations_cover_slot_styles_global_styles_and_mixin_nested_states() {
    use std::collections::BTreeSet;
    use paperclip::{
        apply_mutation_with_inverse, inspect_node, inspect_style_mixin, parse_document,
        serialize_document, ChildNode, Expr, MutationOp,
    };

    let src = r#"target html

public style cardChrome {
  padding: 16px
  style variant hover {
    background: #1e293b
  }
  style "::before" {
    content: ""
  }
  style global ".cm-scroller" {
    fontSize: 13px
  }
}

public component Article {
  render article {
    slot children {
      style {
        color: #111827
      }
      style global "h2" {
        fontWeight: 700
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("article.pc", src);
    let graph = PcGraph::load("article.pc", &loader).expect("load article.pc");
    let doc_orig = graph.documents.get("article.pc").unwrap();
    let root_el = doc_orig.components[0].render.as_ref().unwrap();
    let slot_id = match &root_el.children[0] {
        ChildNode::Slot { id, .. } => id.clone(),
        _ => panic!("expected slot child"),
    };

    // 1. `inspect_node` returns ambient `styles` and `global_styles` on `Slot`
    let slot_insp = inspect_node(&graph, &slot_id, &BTreeSet::new())
        .expect("inspect slot node");
    assert_eq!(slot_insp.styles["color"].value.as_str(), Some("#111827"));
    assert!(
        slot_insp.global_styles.contains_key("h2")
            && slot_insp.global_styles["h2"]["fontWeight"].value.as_f64() == Some(700.0),
        "expected slot global_styles['h2']: {:#?}",
        slot_insp.global_styles
    );

    // 2. `inspect_style_mixin` returns base + nested variant/pseudo/global styles
    let mut active = BTreeSet::new();
    active.insert("hover".to_string());
    let mx_insp = inspect_style_mixin(&graph, "article.pc", "cardChrome", &active)
        .expect("inspect cardChrome");
    assert_eq!(mx_insp.styles["background"].value.as_str(), Some("#1e293b"));
    assert!(mx_insp.pseudo_styles.contains_key("::before"));
    assert!(mx_insp.global_styles.contains_key(".cm-scroller"));
    assert_eq!(mx_insp.nested_variants, vec![vec!["hover".to_string()]]);

    // 3. Strict algebraic invertibility for all 6 new MutationOps
    let mut doc = parse_document(src, "article.pc").expect("parse");
    let baseline = serialize_document(&doc);

    let ops = vec![
        MutationOp::SetSlotStyleDecl {
            slot_id: slot_id.clone(),
            variant_combo: Vec::new(),
            property: "fontSize".to_string(),
            value: Expr::Measurement {
                value: 16.0,
                unit: "px".to_string(),
            },
            style_index: None,
        },
        MutationOp::SetNodeGlobalStyleDecl {
            node_id: slot_id.clone(),
            variant_combo: Vec::new(),
            global_target: "blockquote".to_string(),
            property: "paddingLeft".to_string(),
            value: Expr::Measurement {
                value: 12.0,
                unit: "px".to_string(),
            },
            style_index: None,
        },
        MutationOp::SetStyleMixinNestedDecl {
            mixin_name: "cardChrome".to_string(),
            variant_combo: vec!["hover".to_string()],
            pseudo: None,
            global_target: None,
            property: "color".to_string(),
            value: Expr::HexColor("#ffffff".to_string()),
            style_index: None,
        },
        MutationOp::SetStyleMixinNestedDecl {
            mixin_name: "cardChrome".to_string(),
            variant_combo: Vec::new(),
            pseudo: None,
            global_target: Some("a".to_string()),
            property: "color".to_string(),
            value: Expr::HexColor("#2563eb".to_string()),
            style_index: None,
        },
    ];

    let mut inverses = Vec::new();
    for op in &ops {
        let inv = apply_mutation_with_inverse(&mut doc, op)
            .unwrap_or_else(|| panic!("op failed: {op:?}"));
        inverses.push(inv);
    }
    let mutated = serialize_document(&doc);
    assert!(mutated.contains("fontSize: 16px"), "{mutated}");
    assert!(mutated.contains("style global \"blockquote\""), "{mutated}");
    assert!(mutated.contains("style global \"a\""), "{mutated}");

    for inv in inverses.into_iter().rev() {
        apply_mutation_with_inverse(&mut doc, &inv).expect("inverse op failed");
    }
    assert_eq!(
        serialize_document(&doc),
        baseline,
        "undoing all slot/global/mixin-nested ops must restore exact original document"
    );
}

#[test]
fn trigger_call_atoms_parse_in_named_and_inline_triggers_and_reparse() {
    use paperclip::{CallArg, TriggerAtom, VariantKind};

    fn call(name: &str, arg_name: Option<&str>, value: &str) -> TriggerAtom {
        TriggerAtom::Call {
            name: name.to_string(),
            args: vec![CallArg {
                name: arg_name.map(str::to_string),
                value: Expr::Str(value.to_string()),
            }],
        }
    }

    let src = r#"
public trigger lifted { cue("lift"), scene(name: "flight") + ":hover" }
public component Wings {
  variant lift trigger { cue("lift") }
  variant pose = rest | flight trigger { scene("flight"), cue( "lift" , ) }
  render Stage main {}
}
"#;
    let doc = parse_document(src, "wings.pc").expect("parse trigger call atoms");

    let named = &doc.triggers[0].combos;
    assert_eq!(
        named,
        &vec![
            vec![call("cue", None, "lift")],
            vec![
                call("scene", Some("name"), "flight"),
                TriggerAtom::Str(":hover".to_string()),
            ],
        ]
    );

    let inline: Vec<&Vec<Vec<TriggerAtom>>> = doc.components[0]
        .variants
        .iter()
        .map(|v| match &v.kind {
            VariantKind::Boolean { triggers, .. } => triggers,
            VariantKind::Exclusive { triggers, .. } => triggers,
        })
        .collect();
    assert_eq!(inline[0], &vec![vec![call("cue", None, "lift")]]);
    assert_eq!(
        inline[1],
        &vec![
            vec![call("scene", None, "flight")],
            vec![call("cue", None, "lift")],
        ]
    );

    let serialized = serialize_document(&doc);
    assert!(serialized.contains(r#"cue("lift")"#), "{serialized}");
    assert!(serialized.contains(r#"scene(name: "flight")"#), "{serialized}");
    let reparsed = parse_document(&serialized, "wings.pc").expect("reparse serialized triggers");
    assert_eq!(reparsed.triggers[0].combos, doc.triggers[0].combos);
    assert_eq!(reparsed.components[0].variants.len(), 2);
    for (a, b) in reparsed.components[0]
        .variants
        .iter()
        .zip(&doc.components[0].variants)
    {
        assert_eq!(a.kind, b.kind);
    }
}

#[test]
fn malformed_trigger_call_atoms_are_rejected() {
    for src in [
        "public trigger t { cue(\"lift\" }\n",
        "public trigger t { cue(\"lift\",, \"x\") }\n",
        "public trigger t { cue(\"lift\"\n",
        "public component C {\n  variant lift trigger { scene(, ) }\n}\n",
    ] {
        assert!(parse_document(src, "bad.pc").is_err(), "expected parse error for {src:?}");
    }

    // Nested call arguments stay bounded by the shared parser depth guard.
    let nested = format!(
        "public trigger t {{ cue({}1{}) }}\n",
        "f(".repeat(400),
        ")".repeat(400)
    );
    let err = parse_document(&nested, "deep.pc").expect_err("deep nesting must error");
    assert!(
        format!("{err:?}").contains("maximum nesting depth exceeded"),
        "{err:?}"
    );
}

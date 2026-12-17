use std::collections::{BTreeMap, BTreeSet};

use paperclip::{
    apply_mutation_with_inverse, evaluate_component, infer_graph_interface,
    infer_workspace_graph_interface, outline_graph, parse_document, serialize_document,
    ElementNode, EvalContext, Expr, InferredType, MemoryFileLoader, MutationOp, OutlineOptions,
    PcGraph, PropertyOrigin, Span, TokenCategory, TypeOrigin,
};

#[test]
fn infer_extracts_usage_types_tokens_variants_slots_and_dependents() {
    let loader = MemoryFileLoader::default()
        .with_file(
            "theme.pc",
            r#"
target any
public namespace palette {
  token ink = #1e1d1b
  token accent = #e8c45a
  token spacing = 16px
}
"#,
        )
        .with_file(
            "card.pc",
            r#"
target html
import "./theme.pc" as theme

public component Card {
  prop tint = var(theme.palette.accent)
  prop fade
  prop label
  prop pad {
    min: 4
    max: 48
    step: 2
    sweet: 12..24
  }
  prop mood {
    options: ["calm", "storm"]
  }
  variant dark
  variant hover trigger { ":hover" }
  blend scroll { 0 -> calm, 1 -> storm }

  render div root {
    style {
      background: tint
      opacity: fade
      padding: pad
    }
    style variant dark {
      background: var(theme.palette.ink)
    }
    style variant dark + hover {
      opacity: 0.95
    }
    span heading {
      text label
    }
    slot body {
      text "Empty"
    }
  }
}
"#,
        );

    let graph = PcGraph::load("card.pc", &loader).expect("graph loads");
    let iface = infer_graph_interface(&graph).expect("infer succeeds");

    assert_eq!(iface.target, "html");
    assert!(iface.tokens.iter().any(|t| {
        t.name == "theme-palette-accent"
            && t.type_name == "color"
            && t.category == TokenCategory::Color
    }));
    assert!(iface.tokens.iter().any(|t| {
        t.name == "theme-palette-spacing"
            && t.type_name == "number"
            && t.category == TokenCategory::Spacing
    }));

    let card = iface.components.iter().find(|c| c.name == "Card").expect("Card present");

    // 1. Default token -> Color + default_token recorded
    let tint = card.props.iter().find(|p| p.name == "tint").expect("tint");
    assert_eq!(tint.inferred_type, InferredType::Color);
    assert_eq!(tint.type_origin, TypeOrigin::DefaultValue);
    assert_eq!(tint.default_token.as_deref(), Some("theme.palette.accent"));

    // 2. Usage-based inference: `opacity: fade` -> Number with auto [0, 1] bounds!
    let fade = card.props.iter().find(|p| p.name == "fade").expect("fade");
    assert_eq!(fade.type_name, "number");
    assert_eq!(fade.type_origin, TypeOrigin::UsageSite);
    assert_eq!(fade.constraints.min, Some(0.0));
    assert_eq!(fade.constraints.max, Some(1.0));
    assert!(fade.required);

    // 3. Usage-based inference: `text label` -> String!
    let label = card.props.iter().find(|p| p.name == "label").expect("label");
    assert_eq!(label.inferred_type, InferredType::String);
    assert_eq!(label.type_origin, TypeOrigin::UsageSite);

    // 4. Constraints extracted cleanly
    let pad = card.props.iter().find(|p| p.name == "pad").expect("pad");
    assert_eq!(pad.type_name, "number");
    assert_eq!(pad.constraints.min, Some(4.0));
    assert_eq!(pad.constraints.max, Some(48.0));
    assert_eq!(pad.constraints.sweet, Some([12.0, 24.0]));

    // 5. Enum options + TS union
    let mood = card.props.iter().find(|p| p.name == "mood").expect("mood");
    assert_eq!(mood.type_name, "enum");
    assert_eq!(mood.ts_type, "\"calm\" | \"storm\"");

    // 6. Slots, named nodes, variants, drivers, and token dependents
    assert_eq!(card.variants.len(), 2);
    assert!(card.slots.iter().any(|s| s.name == "body" && s.has_fallback));
    assert!(card.named_nodes.iter().any(|n| n.name == "heading" && n.tag == "span"));
    assert!(card.drivers.iter().any(|d| d.id == "scroll"));
    assert!(iface.token_dependents.contains_key("accent"));
    assert!(iface.token_dependents.contains_key("ink"));
}

#[test]
fn eval_computes_styles_variants_instance_args_mixins_and_math_with_provenance() {
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r#"
target any
public token gold = #e8c45a
public token slate = #2b2a29
"#,
        )
        .with_file(
            "orb.pc",
            r#"
target dotwork/brushwork
import "./tokens.pc" as tokens

style baseOrb {
  brush: 0.2
  opacity: 0.85
}

public component Orb {
  prop tint = var(tokens.gold)
  prop energy = 0.5
  variant dark
  variant hover

  render Entity core(label: "orb", dots: 1200) {
    style extends baseOrb {
      color: tint
      size: clamp(energy, 0.1, 1.0)
      radius: lerp(10, 30, energy)
      width: calc(100px - 16px)
      fluid: calc(100% - 16px)
    }
    style variant dark {
      color: var(tokens.slate)
      opacity: 0.65
    }
    style variant dark + hover {
      opacity: 0.98
    }
  }
}
"#,
        );

    let graph = PcGraph::load("orb.pc", &loader).expect("loads");

    // Base evaluation with overridden instance_args (`energy: 1.5` clamped to 1.0!)
    let mut args = BTreeMap::new();
    args.insert("energy".to_string(), Expr::Number(1.5));
    let ctx_base = EvalContext {
        active_variants: BTreeSet::new(),
        instance_args: args.clone(),
        overrides: Vec::new(),
    };
    let base = evaluate_component(&graph, None, "Orb", &ctx_base).expect("eval base");

    // Mixin provenance
    assert_eq!(base.styles["brush"].value, serde_json::json!(0.2));
    assert!(matches!(base.styles["brush"].origin, PropertyOrigin::Mixin { .. }));

    // Token + prop provenance
    assert_eq!(base.styles["color"].value, serde_json::json!("#e8c45a"));
    assert_eq!(base.styles["color"].prop_ref.as_deref(), Some("tint"));
    assert_eq!(base.styles["color"].token_ref.as_deref(), Some("tokens.gold"));

    // Math evaluation: clamp(1.5, 0.1, 1.0) -> 1, lerp(10, 30, 1.5) -> 40, calc(100px - 16px) -> 84
    assert_eq!(base.styles["size"].value, serde_json::json!(1));
    assert_eq!(base.styles["radius"].value, serde_json::json!(40));
    assert_eq!(base.styles["width"].value, serde_json::json!(84));
    // Mixed units stay symbolic!
    assert_eq!(base.styles["fluid"].value, serde_json::json!("calc(100% - 16px)"));

    // Active combo evaluation: `dark + hover` beats single `dark` beats base mixin!
    let mut variants = BTreeSet::new();
    variants.insert("dark".to_string());
    variants.insert("hover".to_string());
    let ctx_combo = EvalContext {
        active_variants: variants,
        instance_args: args,
        overrides: Vec::new(),
    };
    let combo = evaluate_component(&graph, None, "Orb", &ctx_combo).expect("eval combo");
    assert_eq!(combo.styles["color"].value, serde_json::json!("#2b2a29"));
    assert_eq!(combo.styles["color"].token_ref.as_deref(), Some("tokens.slate"));
    assert_eq!(combo.styles["opacity"].value, serde_json::json!(0.98));
    match &combo.styles["opacity"].origin {
        PropertyOrigin::VariantStyle { combo: c, .. } => {
            assert_eq!(c, &vec!["dark".to_string(), "hover".to_string()]);
        }
        other => panic!("expected VariantStyle origin, got {other:?}"),
    }
}

#[test]
fn outline_compresses_ast_zooms_on_focus_and_supports_invertible_structural_mutations() {
    let pc_src = r#"
target dotwork/brushwork

public component Stillness {
  render Entity(label: "stillness", dots: 4000) {
    style { brush: 0.2 }
  }
}

public component Butterfly {
  render Entity(label: "butterfly", dots: 5400) {
    style { brush: 0.22 }
    Bone(part: "left_wing", angle: 0.26, duration: 2.6)
    Bone(part: "right_wing", angle: -0.26, duration: 2.6)
  }
}

public component Book {
  render Book(title: "Finding Light") {
    Scene act1(name: "Zero") {
      Stillness bg(at: [0, 0], size: 1)
    }
    Scene act2(name: "Butterfly") {
      Butterfly hero(at: [0, 0], size: 0.54)
      text caption "A ripple across space"
    }
  }
}
"#;

    let loader = MemoryFileLoader::default().with_file("book.pc", pc_src);
    let graph = PcGraph::load("book.pc", &loader).expect("loads");

    // 1. Progressive zoom onto "butterfly" collapses unrelated `Stillness` & `act1`
    let focused = outline_graph(
        &graph,
        &OutlineOptions {
            focus: Some("butterfly".to_string()),
            ..OutlineOptions::default()
        },
    )
    .expect("outline succeeds");
    assert!(focused.text.contains("Stillness ->"), "collapsed 1-liner for unrelated component");
    assert!(focused.text.contains("[collapsed]"));
    assert!(focused.text.contains("Bone#"), "expanded Butterfly bones with #source_id handles");
    assert!(focused.text.contains("act1#"), "collapsed non-matching sibling scene");

    // 2. Direct invertible structural AST mutations: InsertChildElement + SetTextValue -> exact undo!
    let mut doc = parse_document(pc_src, "book.pc").expect("parse");
    let before = serialize_document(&doc);

    let new_flow = ElementNode {
        id: String::new(),
        namespace: None,
        tag: "Flow".to_string(),
        name: None,
        extends: None,
        args: vec![
            ("kind".to_string(), Expr::Str("pulse".to_string())),
            ("far".to_string(), Expr::Number(0.05)),
        ],
        styles: Vec::new(),
        signals: Vec::new(),
        overrides: Vec::new(),
        children: Vec::new(),
        doc: None,
        span: Span::default(),
    };
    let inv_insert = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::InsertChildElement {
            parent_id: "Butterfly/Entity".to_string(),
            index: None,
            element: Box::new(new_flow),
        },
    )
    .expect("insert child");
    assert!(serialize_document(&doc).contains("Flow(kind: \"pulse\", far: 0.05)"));

    let inv_text = apply_mutation_with_inverse(
        &mut doc,
        &MutationOp::SetTextValue {
            text_id: "caption".to_string(),
            value: Expr::Str("One small step".to_string()),
        },
    )
    .expect("set text");
    assert!(serialize_document(&doc).contains("One small step"));

    // Undo in reverse order -> exact original serialized `.pc` restored!
    apply_mutation_with_inverse(&mut doc, &inv_text).expect("undo text");
    apply_mutation_with_inverse(&mut doc, &inv_insert).expect("undo insert");
    assert_eq!(serialize_document(&doc), before);
}

#[test]
fn eval_color_helpers_shade_tint_darken_and_mix() {
    let pc = r#"
target any

public token coral #e8846b
public token sky #7eb4e8

public component Swatch {
  prop base = var(coral)
  render Box {
    style {
      ramp: shade(var(base))
      light: tint(var(base), 0.5)
      deep: darken(var(base), 0.5)
      blend: mix(var(base), var(sky), 0.5)
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("swatch.pc", pc);
    let graph = PcGraph::load("swatch.pc", &loader).expect("load");
    let evaluated = evaluate_component(&graph, None, "Swatch", &EvalContext::default()).expect("eval");

    let ramp = evaluated.styles.get("ramp").expect("ramp").value.as_array().expect("5-step ramp");
    assert_eq!(ramp.len(), 5);
    assert_eq!(ramp[2], serde_json::json!("#e8846b"));

    let light = evaluated.styles.get("light").expect("light").value.as_str().unwrap();
    assert!(light.starts_with('#') && light.len() == 7 && light != "#e8846b");

    let deep = evaluated.styles.get("deep").expect("deep").value.as_str().unwrap();
    assert!(deep.starts_with('#') && deep.len() == 7 && deep != "#e8846b");

    let blend = evaluated.styles.get("blend").expect("blend").value.as_str().unwrap();
    assert_eq!(blend, "#b39caa");
}

#[test]
fn infer_collects_component_doc_comments_and_where_used_references() {
    let prims = r#"
target html

/** Compact status pill shared across Studio headers and cards. */
public component Badge {
  render span root { text "ok" }
}
"#;
    let page = r#"
target html
import "./prims.pc" as ui

public component Header {
  render div root {
    ui.Badge
    ui.Badge
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("prims.pc", prims)
        .with_file("page.pc", page);
    let graph = PcGraph::load("page.pc", &loader).expect("load");
    let iface = infer_graph_interface(&graph).expect("infer");
    let badge = iface
        .components
        .iter()
        .find(|c| c.name == "Badge")
        .expect("Badge interface");
    assert_eq!(
        badge.doc_text.as_deref(),
        Some("Compact status pill shared across Studio headers and cards.")
    );
    let usages = iface
        .component_usages
        .get("Badge")
        .expect("Badge component_usages");
    assert_eq!(usages.len(), 2);
    assert_eq!(usages[0].file, "page.pc");
    assert_eq!(usages[0].in_component.as_deref(), Some("Header"));
}

#[test]
fn infer_workspace_graph_interface_discovers_unimported_global_components_and_filters_by_target() {
    let page_src = r#"
target html

public component HomePage {
  render div pageRoot {
    text "Home"
  }
}
"#;
    let buttons_src = r#"
target html

public component PrimaryButton {
  prop label = "Save"
  render button btnRoot {
    text label
  }
}

component InternalHelper {
  render span helperRoot {
    text "private"
  }
}
"#;
    let scene_src = r#"
target dotwork/brushwork

public component Fireflies {
  render Entity firefliesRoot
}
"#;
    let shared_src = r#"
target any

public component SharedMeta {
  render div metaRoot
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("page.pc", page_src)
        .with_file("ui/buttons.pc", buttons_src)
        .with_file("scene.pc", scene_src)
        .with_file("shared.pc", shared_src);

    let mut workspace_docs = BTreeMap::new();
    for (p, s) in [
        ("page.pc", page_src),
        ("ui/buttons.pc", buttons_src),
        ("scene.pc", scene_src),
        ("shared.pc", shared_src),
    ] {
        workspace_docs.insert(p.to_string(), parse_document(s, p).expect("parse"));
    }

    // 1. HTML entry sees local HomePage + unimported HTML PrimaryButton + target-any SharedMeta,
    //    and strictly EXCLUDES private InternalHelper and dotwork/brushwork Fireflies!
    let html_graph = PcGraph::load("page.pc", &loader).expect("load html");
    let html_iface = infer_workspace_graph_interface(&html_graph, &workspace_docs).expect("infer");
    let names: Vec<&str> = html_iface.components.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"HomePage"), "missing local component: {names:?}");
    assert!(names.contains(&"PrimaryButton"), "missing unimported html component: {names:?}");
    assert!(names.contains(&"SharedMeta"), "missing target-any component: {names:?}");
    assert!(!names.contains(&"InternalHelper"), "must exclude private component: {names:?}");
    assert!(!names.contains(&"Fireflies"), "must exclude incompatible brushwork target: {names:?}");

    let btn = html_iface.components.iter().find(|c| c.name == "PrimaryButton").unwrap();
    assert_eq!(btn.import_alias, None);
    assert_eq!(btn.suggested_import_path.as_deref(), Some("./ui/buttons.pc"));
    assert_eq!(btn.suggested_import_alias.as_deref(), Some("buttons"));

    // 2. Brushwork entry sees Fireflies + SharedMeta and strictly EXCLUDES HTML PrimaryButton & HomePage!
    let bw_graph = PcGraph::load("scene.pc", &loader).expect("load brushwork");
    let bw_iface = infer_workspace_graph_interface(&bw_graph, &workspace_docs).expect("infer bw");
    let bw_names: Vec<&str> = bw_iface.components.iter().map(|c| c.name.as_str()).collect();
    assert!(bw_names.contains(&"Fireflies"));
    assert!(bw_names.contains(&"SharedMeta"));
    assert!(!bw_names.contains(&"PrimaryButton"));
    assert!(!bw_names.contains(&"HomePage"));

    // 3. Auto-import (`EnsureImport`) + namespaced `InsertChildElement` round-trips cleanly on Undo!
    let mut page_doc = parse_document(page_src, "page.pc").expect("parse");
    let original = serialize_document(&page_doc);
    let root_id = page_doc.components[0].render.as_ref().unwrap().id.clone();

    let inv_imp = apply_mutation_with_inverse(
        &mut page_doc,
        &MutationOp::EnsureImport {
            path: btn.suggested_import_path.clone().unwrap(),
            namespace: btn.suggested_import_alias.clone().unwrap(),
        },
    )
    .expect("EnsureImport");
    let inv_ins = apply_mutation_with_inverse(
        &mut page_doc,
        &MutationOp::InsertChildElement {
            parent_id: root_id,
            index: None,
            element: Box::new(ElementNode {
                id: "inst-btn".to_string(),
                namespace: btn.suggested_import_alias.clone(),
                tag: "PrimaryButton".to_string(),
                name: None,
                extends: None,
                args: Vec::new(),
                styles: Vec::new(),
                signals: Vec::new(),
                overrides: Vec::new(),
                children: Vec::new(),
                doc: None,
                span: Span::default(),
            }),
        },
    )
    .expect("InsertChildElement");

    let mutated_src = serialize_document(&page_doc);
    assert!(mutated_src.contains("import \"./ui/buttons.pc\" as buttons"), "{mutated_src}");
    assert!(mutated_src.contains("buttons.PrimaryButton"), "{mutated_src}");

    // Undo in reverse restores exact original page.pc
    apply_mutation_with_inverse(&mut page_doc, &inv_ins).expect("undo insert");
    apply_mutation_with_inverse(&mut page_doc, &inv_imp).expect("undo import");
    assert_eq!(serialize_document(&page_doc), original);
}


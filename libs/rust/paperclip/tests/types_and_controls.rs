use paperclip::{
    apply_graph_inverse, apply_graph_op, apply_mutation_with_inverse, format_source,
    infer_graph_interface, parse_document, parse_document_streaming, validate_graph, DeletePolicy,
    DiagnosticSeverity, ElementSchema, Expr, GraphMutationOp, InferredTypeSchema, InferredVariant,
    MemoryFileLoader, MutationOp, PcGraph, PrimitiveType, TargetSchema, TargetSchemaRegistry,
    TriggerSchema,
};

fn test_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(TargetSchema {
        id: "html".to_string(),
        label: "HTML".to_string(),
        description: "Test HTML schema".to_string(),
        allow_unknown_elements: true,
        supports_child_mounts: true,
        elements: vec![
            ElementSchema::new("div", "Container", &[], false),
            ElementSchema::new("button", "Button", &["type", "disabled"], false),
            ElementSchema::new("span", "Inline", &[], false),
        ],
        triggers: vec![TriggerSchema::new("css-pseudo", "\":hover\"", "Hover")],
        reserved_props: vec![
            "className".to_string(),
            "style".to_string(),
            "children".to_string(),
            "ref".to_string(),
            "key".to_string(),
        ],
        ..Default::default()
    });
    reg
}

#[test]
fn parses_formats_idempotently_and_streams_every_utf8_prefix_for_typed_pc() {
    let src = r#"target html

import "./types.pc" as t

public type Direction = "row" | "column"

public type Border = {
  /** @control("slider") @min(0) @max(12) @step(1) @unit("px") */
  width: length
  /** @control("segmented") */
  style: "solid" | "dashed" | "dotted"
  color: color
}

public type Layout =
  | { display: "block", gap?: length }
  | { display: "flex", direction: Direction, gap?: length }
  | { display: "grid", columns: int, gap?: length }

public namespace ui {
  public type Tone = "neutral" | "accent" | "danger"
  public token gap: length = 8px
  public token ink: #111111
}

public component Stack {
  /** @control("slider") @min(0) @max(1) @step(0.05) @sweet(0.3..1.0) @group("Effects") */
  prop opacity: number = 1
  /** @label("Width") @row("size") @group("Size") */
  prop width: length = 240px
  /** @label("Height") @row("size") @group("Size") */
  prop height: length = 160px
  prop padding: insets = 8px 12px
  prop layout: Layout = { display: "flex", direction: "column", gap: 8px }
  prop border?: Border
  prop enabled: boolean = true
  prop density: number = 1 where { range: 0..2, step: 0.1 }

  variant isFlex trigger { layout.display == "flex" }
  variant hasBorder trigger { border }

  render button root(type: "button") {
    style {
      display: layout.display
      gap: layout.gap
      padding: padding
      opacity: opacity
    }
    style variant isFlex {
      flexDirection: layout.direction
    }
    style variant hasBorder {
      borderWidth: border.width
      borderColor: border.color
    }
  }
}
"#;

    let doc = parse_document(src, "stack.pc").expect("parse typed document");
    assert_eq!(doc.types.len(), 3);
    assert_eq!(doc.namespaces[0].types.len(), 1);
    assert_eq!(doc.namespaces[0].tokens.len(), 2);
    assert!(doc.namespaces[0].tokens[0].type_expr.is_some());
    assert!(doc.namespaces[0].tokens[1].type_expr.is_none());

    // Strict format idempotency
    let f1 = format_source(src, "stack.pc").expect("format pass 1");
    let f2 = format_source(&f1, "stack.pc").expect("format pass 2");
    assert_eq!(f1, f2, "formatter must be strictly idempotent on typed .pc");
    assert!(f1.contains("prop enabled: bool = true"), "boolean formats canonically to bool");
    assert!(f1.contains("prop border?: Border"), "optional `?` preserved");

    // Streaming fuzz: every UTF-8 prefix must parse without panicking or hanging
    for (idx, _) in src.char_indices() {
        let _ = parse_document_streaming(&src[..idx], "stack.pc");
    }
}

#[test]
fn validates_cross_file_types_tokens_and_variant_trigger_narrowing() {
    let reg = test_registry();
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r#"target any

public namespace theme {
  public token surface: color = #141419
  public token space03: length = 8px
}
"#,
        )
        .with_file(
            "types.pc",
            r#"target any

public type Direction = "row" | "column"

public type Border = {
  /** @control("slider") @min(0) @max(12) @step(1) */
  width: length
  color: color
}

public type Layout =
  | { display: "block", gap?: length }
  | { display: "flex", direction: Direction, gap?: length }
  | { display: "grid", columns: int, gap?: length }
"#,
        )
        .with_file(
            "card.pc",
            r#"target html

import "./tokens.pc" as tok
import "./types.pc" as t

public component Card {
  prop fill: color = var(tok.theme.surface)
  prop gap: length = var(tok.theme.space03)
  prop layout: t.Layout = { display: "flex", direction: "column", gap: var(tok.theme.space03) }
  prop border?: t.Border

  variant hover trigger { ":hover" }
  variant isFlex trigger { layout.display == "flex" }
  variant hasBorder trigger { border }

  render div root {
    style {
      background: fill
      display: layout.display
      gap: layout.gap
    }
    style variant isFlex {
      flexDirection: layout.direction
    }
    style variant hasBorder {
      borderWidth: border.width
      borderColor: border.color
    }
  }
}

public component Page {
  render div root {
    Card(gap: var(tok.theme.space03), layout: { display: "grid", columns: 3, gap: 12px })
  }
}
"#,
        );

    let graph = PcGraph::load("card.pc", &loader).expect("load typed graph");
    let diags = validate_graph(&graph, &reg);
    assert!(
        diags.is_empty(),
        "expected zero diagnostics for valid cross-file typed graph, got: {diags:#?}"
    );

    // Verify `infer_graph_interface` exposes full schemas, docco controls, and derived variants
    let iface = infer_graph_interface(&graph).expect("infer graph interface");
    assert!(
        iface.types.iter().any(|t| t.qualified_name == "t.Layout"),
        "expected imported t.Layout in GraphInterface.types"
    );
    let card = iface
        .components
        .iter()
        .find(|c| c.name == "Card")
        .expect("Card interface");
    let layout_prop = card.props.iter().find(|p| p.name == "layout").expect("layout prop");
    assert!(matches!(
        layout_prop.type_schema,
        Some(InferredTypeSchema::DiscriminatedUnion { ref discriminator, ref branches, .. })
            if discriminator == "display" && branches.len() == 3
    ));
    let border_prop = card.props.iter().find(|p| p.name == "border").expect("border prop");
    assert!(border_prop.optional);
    assert!(!border_prop.required);
    if let Some(InferredTypeSchema::Optional { ref inner }) = border_prop.type_schema {
        if let InferredTypeSchema::Record { ref fields, .. } = inner.as_ref() {
            let width_field = fields.iter().find(|f| f.name == "width").expect("width field");
            assert_eq!(width_field.constraints.control.as_deref(), Some("slider"));
            assert_eq!(width_field.constraints.min, Some(0.0));
            assert_eq!(width_field.constraints.max, Some(12.0));
            assert_eq!(width_field.constraints.step, Some(1.0));
            assert_eq!(
                width_field.schema,
                InferredTypeSchema::Primitive {
                    primitive: PrimitiveType::Length
                }
            );
        } else {
            panic!("expected Border inner schema to be Record");
        }
    } else {
        panic!("expected optional border prop schema to be Optional(Record)");
    }

    // Check derived vs CSS/manual variant flags
    let hover_v = card
        .variants
        .iter()
        .find(|v| matches!(v, InferredVariant::Boolean { name, .. } if name == "hover"))
        .expect("hover variant");
    assert!(matches!(hover_v, InferredVariant::Boolean { derived: false, .. }));
    let is_flex_v = card
        .variants
        .iter()
        .find(|v| matches!(v, InferredVariant::Boolean { name, .. } if name == "isFlex"))
        .expect("isFlex variant");
    assert!(matches!(is_flex_v, InferredVariant::Boolean { derived: true, .. }));
}

#[test]
fn catches_type_errors_cycles_non_portable_unions_collisions_and_unnarrowed_access() {
    let reg = test_registry();
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r#"target any
public token ink: color = #111111
"#,
        )
        .with_file(
            "bad.pc",
            r#"target html

import "./tokens.pc" as tok

type LoopA = LoopB
type LoopB = LoopA
type NonPortable = string | bool | { a: number }

type Layout =
  | { display: "flex", direction: "row" | "column", gap?: length }
  | { display: "grid", columns: int, gap?: length }

type Border = { width: length, color: color }

component Broken {
  /** @control("frobulator") */
  prop badControl: number = 1
  prop style: string = "nope"
  prop root: string = "collides"
  prop inlineCfg: { width: length } = { width: 10px }
  prop badInt: int = 1.5
  prop badTokenLen: length = var(tok.ink)
  prop missingType: Bordr
  prop layout: Layout = { display: "flex", direction: "diagonal" }
  prop border?: Border

  variant hybrid trigger { ":hover", layout.display == "flex" }

  render div root {
    style {
      flexDirection: layout.direction
      borderWidth: border.width
    }
    style variant hybrid {
      flexDirection: layout.direction
    }
  }
}
"#,
        );

    let graph = PcGraph::load("bad.pc", &loader).expect("load bad.pc");
    let diags = validate_graph(&graph, &reg);
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();

    for expected in [
        "pc.cyclic_type",
        "pc.non_portable_union",
        "pc.unknown_designer_control",
        "pc.reserved_target_prop",
        "pc.duplicate_component_member",
        "pc.inline_record_type",
        "pc.type_mismatch",
        "pc.unknown_type",
        "pc.unnarrowed_member_access",
    ] {
        assert!(
            codes.contains(&expected),
            "expected diagnostic `{expected}`, got codes: {codes:#?}\nfull: {diags:#?}"
        );
    }

    // Verify unknown_type includes "Did you mean `Border`?"
    let unk = diags.iter().find(|d| d.code == "pc.unknown_type").unwrap();
    assert!(
        unk.message.contains("Did you mean `Border`?"),
        "expected suggestion in unknown_type message, got: {}",
        unk.message
    );
    // Verify hybrid `:hover` + `layout.display == "flex"` did NOT unsafely narrow `layout.direction`
    let unnarrowed_count = diags
        .iter()
        .filter(|d| d.code == "pc.unnarrowed_member_access" && d.severity == DiagnosticSeverity::Error)
        .count();
    assert!(
        unnarrowed_count >= 3,
        "expected >= 3 unnarrowed member accesses (base layout.direction, base border.width, hybrid layout.direction), got {unnarrowed_count}"
    );
}

#[test]
fn graph_mutate_handles_type_only_imports_rename_type_delete_type_and_subkey_undo() {
    let loader = MemoryFileLoader::default()
        .with_file(
            "types.pc",
            r#"target any

public type Border = {
  width: length
  color: color
}
"#,
        )
        .with_file(
            "card.pc",
            r#"target html

import "./types.pc" as t

public component Card {
  prop border: t.Border = { width: 1px, color: #333333 }

  render div root {
    style {
      borderWidth: border.width
    }
  }
}
"#,
        );

    let mut graph = PcGraph::load("card.pc", &loader).expect("load graph");
    let orig_card = graph.documents.get("card.pc").unwrap().clone();

    // 1. PruneUnusedImports MUST preserve type-only import `t`!
    let prune = apply_graph_op(
        &mut graph,
        &GraphMutationOp::PruneUnusedImports {
            file: "card.pc".to_string(),
        },
    )
    .expect("prune unused imports");
    assert!(
        prune.impact.sites.is_empty(),
        "type-only import `t` must NOT be pruned as unused"
    );
    assert_eq!(graph.documents["card.pc"].imports.len(), 1);

    // 2. RenameImportAlias rewrites `t.Border` -> `defs.Border`
    let alias_out = apply_graph_op(
        &mut graph,
        &GraphMutationOp::RenameImportAlias {
            file: "card.pc".to_string(),
            old_alias: "t".to_string(),
            new_alias: "defs".to_string(),
        },
    )
    .expect("rename alias");
    assert_eq!(
        graph.documents["card.pc"].components[0].props[0]
            .prop_type
            .as_deref(),
        Some("defs.Border")
    );
    apply_graph_inverse(&mut graph, &alias_out.inverse);
    assert_eq!(graph.documents["card.pc"], orig_card);

    // 3. RenameType rewrites cross-file `t.Border` -> `t.Stroke` and records ExternalApiImpact
    let ren = apply_graph_op(
        &mut graph,
        &GraphMutationOp::RenameType {
            file: "types.pc".to_string(),
            namespace_path: vec![],
            old_name: "Border".to_string(),
            new_name: "Stroke".to_string(),
        },
    )
    .expect("rename type");
    assert_eq!(graph.documents["types.pc"].types[0].name, "Stroke");
    assert_eq!(
        graph.documents["card.pc"].components[0].props[0]
            .prop_type
            .as_deref(),
        Some("t.Stroke")
    );
    assert_eq!(ren.external_api_impacts.len(), 1);
    assert_eq!(ren.external_api_impacts[0].symbol_kind, "type");

    // Undo restores exact prior AST
    apply_graph_inverse(&mut graph, &ren.inverse);
    assert_eq!(graph.documents["card.pc"], orig_card);

    // 4. DeleteType with RefuseIfUsed fails cleanly
    let err = apply_graph_op(
        &mut graph,
        &GraphMutationOp::DeleteType {
            file: "types.pc".to_string(),
            namespace_path: vec![],
            name: "Border".to_string(),
            policy: DeletePolicy::RefuseIfUsed,
        },
    )
    .expect_err("expected RefuseIfUsed error");
    assert_eq!(err.code, "pc.type_in_use");

    // 5. SetPropDefaultSubKey patches `border.width` while keeping `border.color` and round-trips undo
    let mut card_doc = (*graph.documents["card.pc"]).clone();
    let inv = apply_mutation_with_inverse(
        &mut card_doc,
        &MutationOp::SetPropDefaultSubKey {
            component: "Card".to_string(),
            prop: "border".to_string(),
            path: vec!["width".to_string()],
            value: Expr::Measurement {
                value: 2.0,
                unit: "px".to_string(),
            },
        },
    )
    .expect("patch border.width");
    let after_src = paperclip::serialize_document(&card_doc);
    assert!(after_src.contains("width: 2px"), "updated width in: {after_src}");
    assert!(after_src.contains("color: #333333"), "preserved sibling color in: {after_src}");
    apply_mutation_with_inverse(&mut card_doc, &inv).expect("undo subkey patch");
    assert_eq!(card_doc, *orig_card);
}

#[test]
fn inspect_and_eval_share_derived_variant_parity_and_validate_deep_nested_member_paths() {
    use std::collections::BTreeSet;
    let reg = test_registry();
    let loader = MemoryFileLoader::default().with_file(
        "nested.pc",
        r#"target html

public type Stroke = { width: length, color: color }
public type CardBox = { border: Stroke, optStroke?: Stroke }
public type ThemeCfg = { card: CardBox }

public type Layout =
  | { display: "flex", direction: "row" | "column", gap?: length }
  | { display: "grid", columns: int, gap?: length }

public component DeepCard {
  prop theme: ThemeCfg = { card: { border: { width: 2px, color: #223344 } } }
  prop layout: Layout = { display: "flex", direction: "column", gap: 8px }

  variant isFlex trigger { layout.display == "flex" }
  variant isGrid trigger { layout.display == "grid" }

  render div root {
    style {
      borderWidth: theme.card.border.width
      borderColor: theme.card.border.color
      display: layout.display
    }
    style variant isFlex {
      flexDirection: layout.direction
    }
    style variant isGrid {
      gridTemplateColumns: repeat(layout.columns, 1fr)
    }
  }
}

public component Page {
  render div root {
    DeepCard(layout: { display: "grid", columns: 4 })
  }
}
"#,
    );

    let graph = PcGraph::load("nested.pc", &loader).expect("load nested.pc");
    let diags = validate_graph(&graph, &reg);
    assert!(
        diags.is_empty(),
        "expected zero diagnostics on valid 3-level nested member paths, got: {diags:#?}"
    );

    // 1. `evaluate_component` activates derived `isFlex` and resolves 3-level `theme.card.border.width`!
    let ev = paperclip::evaluate_component(&graph, None, "DeepCard", &paperclip::EvalContext::default())
        .expect("eval DeepCard");
    assert!(ev.active_variants.contains(&"isFlex".to_string()));
    assert!(!ev.active_variants.contains(&"isGrid".to_string()));
    assert_eq!(ev.styles["flexDirection"].value, serde_json::json!("column"));
    assert_eq!(ev.styles["borderWidth"].value, serde_json::json!(2));

    // 2. `inspect_node` on DeepCard definition sees exact same derived `isFlex` + `flexDirection`!
    let def_insp =
        paperclip::inspect_node(&graph, "DeepCard", &BTreeSet::new()).expect("inspect DeepCard");
    assert!(def_insp.active_variants.contains(&"isFlex".to_string()));
    assert!(!def_insp.active_variants.contains(&"isGrid".to_string()));
    assert_eq!(def_insp.styles["flexDirection"].value, serde_json::json!("column"));
    assert_eq!(def_insp.styles["borderColor"].value, serde_json::json!("#223344"));

    // 3. `inspect_node` on `<DeepCard layout={{ display: "grid", columns: 4 }} />` switches to `isGrid`!
    let page_doc = &graph.documents["nested.pc"];
    let page_comp = page_doc.components.iter().find(|c| c.name == "Page").unwrap();
    let inst_id = match &page_comp.render.as_ref().unwrap().children[0] {
        paperclip::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected DeepCard instance"),
    };
    let inst_insp =
        paperclip::inspect_node(&graph, &inst_id, &BTreeSet::new()).expect("inspect DeepCard instance");
    assert!(
        inst_insp.active_variants.contains(&"isGrid".to_string()),
        "expected isGrid on grid instance, got: {:?}",
        inst_insp.active_variants
    );
    assert!(
        !inst_insp.active_variants.contains(&"isFlex".to_string()),
        "isFlex must NOT be active on grid instance: {:?}",
        inst_insp.active_variants
    );
    assert!(inst_insp.styles.contains_key("gridTemplateColumns"));

    // 4. Deep 3-level unknown field & unnarrowed intermediate optional field are both caught!
    let bad_loader = MemoryFileLoader::default().with_file(
        "bad_nested.pc",
        r#"target html

type Stroke = { width: length, color: color }
type CardBox = { border: Stroke, optStroke?: Stroke }
type ThemeCfg = { card: CardBox }

component BadDeep {
  prop theme: ThemeCfg = { card: { border: { width: 2px, color: #223344 } } }
  render div root {
    style {
      borderWidth: theme.card.border.widht
      borderColor: theme.card.optStroke.color
    }
  }
}
"#,
    );
    let bad_graph = PcGraph::load("bad_nested.pc", &bad_loader).expect("load bad_nested.pc");
    let bad_diags = validate_graph(&bad_graph, &reg);
    assert!(
        bad_diags
            .iter()
            .any(|d| d.code == "pc.unknown_type_field" && d.message.contains("Did you mean `width`?")),
        "expected deep 3-level unknown_type_field with suggestion, got: {bad_diags:#?}"
    );
    assert!(
        bad_diags
            .iter()
            .any(|d| d.code == "pc.unnarrowed_member_access" && d.message.contains("theme.card.optStroke")),
        "expected unnarrowed_member_access on optional intermediate field, got: {bad_diags:#?}"
    );
}

#[test]
fn insets_and_vec2_accept_token_references_inside_records_and_lists() {
    let reg = TargetSchemaRegistry::default();

    let tokens_pc = r#"
target any
public token {
  space05: 16px
  offsetX: 4
}
"#;
    let card_pc = r#"
target html
import "./tokens.pc" as theme

public component Box {
  prop padding: insets = {
    top: var(theme.space05),
    right: var(theme.space05),
    bottom: var(theme.space05),
    left: var(theme.space05)
  }
  prop offset: vec2 = [var(theme.offsetX), 8]

  render div root {
    style {
      padding: padding
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("card.pc", card_pc);
    let graph = PcGraph::load("card.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(
        errors.is_empty(),
        "expected zero errors for token refs inside insets/vec2, got: {errors:#?}"
    );
}

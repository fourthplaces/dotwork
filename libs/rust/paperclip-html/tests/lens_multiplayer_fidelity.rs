//! Multiplayer & Multi-Editor Lens Fidelity Regression Suite (M1-M8, M10-M11, M15).
//! Proves zero silent data loss, zero false conflicts on disjoint edits, zero variant CSS/prop
//! attrition, and lossless cross-file token-rename reconciliation across concurrent editors.

use std::collections::BTreeSet;

use paperclip::graft::merge_pc_documents;
use paperclip::{
    apply_graph_op, apply_mutation, apply_mutation_with_inverse, parse_document,
    serialize_document, validate_graph, ChildNode, Document, ElementNode, Expr, GraphMutationOp,
    MemoryFileLoader, MutationOp, PcGraph, TargetSchemaRegistry,
};
use paperclip_html::{
    apply_html_lens_three_way, apply_html_lens_to_pc, diff_html_lens_to_ops,
    extract_lens_base_hash, html_target_schema, project_pc_to_html_lens, ImportOptions,
    TokenCatalog,
};

fn collect_all_ids(el: &ElementNode, out: &mut Vec<String>) {
    out.push(el.id.clone());
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => collect_all_ids(c, out),
            ChildNode::Text { id, .. } => out.push(id.clone()),
            ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                out.push(id.clone());
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        collect_all_ids(c, out);
                    }
                }
            }
        }
    }
}

fn duplicate_ids(doc: &Document) -> Vec<String> {
    let mut all = Vec::new();
    for c in &doc.components {
        if let Some(ref r) = c.render {
            collect_all_ids(r, &mut all);
        }
    }
    let mut seen = BTreeSet::new();
    all.into_iter()
        .filter(|id| !seen.insert(id.clone()))
        .collect()
}

fn find_el_id_by_name(el: &ElementNode, name: &str) -> Option<String> {
    if el.name.as_deref() == Some(name) {
        return Some(el.id.clone());
    }
    for ch in &el.children {
        if let ChildNode::Element(c) = ch {
            if let Some(found) = find_el_id_by_name(c, name) {
                return Some(found);
            }
        }
    }
    None
}

fn px(v: f64) -> Expr {
    Expr::Measurement {
        value: v,
        unit: "px".into(),
    }
}

fn opts_with_tokens(tokens_pc: &str) -> ImportOptions {
    ImportOptions {
        token_import: Some("./tokens.pc".to_string()),
        token_alias: "t".to_string(),
        tokens: TokenCatalog::from_tokens_pc(tokens_pc),
        ..Default::default()
    }
}

const BASE_TOKENS_PC: &str = r#"public token accent = #6366f1
public token surface = #0f172a
public token ink = #f8fafc
"#;

const BASE_HERO_PC: &str = r#"target html
import "./tokens.pc" as t

public component HeroCard {
  prop heading: string = "Build at light speed"
  prop ctaLabel: string = "Get Started"

  render div root {
    style {
      display: flex
      flexDirection: column
      gap: 16px
      padding: 24px
      background: #0f172a
      borderRadius: 16px
    }
    h1 title {
      style {
        fontSize: 28px
        fontWeight: 700
        color: #f8fafc
      }
      text heading
    }
    button cta(type: "button") {
      style {
        padding: 12px 20px
        background: #334155
        color: #ffffff
        borderRadius: 10px
      }
      text ctaLabel
    }
  }
}
"#;

#[test]
fn m1_stale_lens_three_way_merge_preserves_concurrent_studio_node_and_style_edits() {
    let base_doc = parse_document(BASE_HERO_PC, "hero.pc").unwrap();
    let proj_v0 = project_pc_to_html_lens(BASE_HERO_PC, Some("HeroCard")).unwrap();
    assert_eq!(
        extract_lens_base_hash(&proj_v0.html).as_deref(),
        Some(proj_v0.base_hash.as_str())
    );

    // Concurrent Designer A in Studio adds a `badge` span and recolors `title` -> `#38bdf8`
    let mut v1_doc = base_doc;
    let title_id =
        find_el_id_by_name(v1_doc.components[0].render.as_ref().unwrap(), "title").unwrap();
    let root_id = v1_doc.components[0].render.as_ref().unwrap().id.clone();
    assert!(apply_mutation(
        &mut v1_doc,
        &MutationOp::SetElementStyleDecl {
            element_id: title_id,
            variant_combo: vec![],
            property: "color".into(),
            value: Expr::HexColor("#38bdf8".into()),
        }
    ));
    assert!(apply_mutation(
        &mut v1_doc,
        &MutationOp::InsertChildElement {
            parent_id: root_id,
            index: Some(0),
            element: Box::new(ElementNode {
                id: "studio_badge_1".into(),
                namespace: None,
                tag: "span".into(),
                name: Some("badge".into()),
                extends: None,
                args: vec![],
                styles: vec![],
                signals: vec![],
                overrides: vec![],
                children: vec![ChildNode::Text {
                    id: "studio_badge_txt".into(),
                    name: None,
                    value: Expr::Str("NEW".into()),
                    styles: vec![],
                    span: Default::default(),
                }],
                doc: None,
                span: Default::default(),
            }),
        }
    ));
    let v1_pc = serialize_document(&v1_doc);

    // External Claude Code edits ONLY the CTA button bg in its V0 HTML snapshot
    let claude_html = proj_v0.html.replace("bg-[#334155]", "bg-[#6366f1]");
    let merged = apply_html_lens_three_way(
        BASE_HERO_PC,
        &v1_pc,
        &claude_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();

    assert!(merged.merged_three_way);
    assert!(merged.conflicts.is_empty(), "unexpected conflicts: {:?}", merged.conflicts);
    assert!(!merged.used_component_fallback);
    assert_eq!(merged.mutation_ops.len(), 1, "expected single granular style op: {:?}", merged.mutation_ops);
    assert!(merged.pc_source.contains("NEW"), "Maya's badge must survive:\n{}", merged.pc_source);
    assert!(merged.pc_source.contains("#38bdf8"), "Maya's title color must survive:\n{}", merged.pc_source);
    assert!(merged.pc_source.contains("#6366f1"), "Claude's CTA color must apply:\n{}", merged.pc_source);
}

#[test]
fn m2_m3_m4_m5_element_and_property_granular_three_way_merge_and_true_conflict_detection() {
    let base_doc = parse_document(BASE_HERO_PC, "hero.pc").unwrap();
    let root_id = base_doc.components[0].render.as_ref().unwrap().id.clone();
    let title_id =
        find_el_id_by_name(base_doc.components[0].render.as_ref().unwrap(), "title").unwrap();
    let cta_id =
        find_el_id_by_name(base_doc.components[0].render.as_ref().unwrap(), "cta").unwrap();

    // M2: Same-component disjoint nodes (title fontSize vs cta background)
    let mut left_m2 = base_doc.clone();
    assert!(apply_mutation(
        &mut left_m2,
        &MutationOp::SetElementStyleDecl {
            element_id: title_id,
            variant_combo: vec![],
            property: "fontSize".into(),
            value: px(36.0),
        }
    ));
    let proj = project_pc_to_html_lens(BASE_HERO_PC, Some("HeroCard")).unwrap();
    let right_html = proj.html.replace("bg-[#334155]", "bg-[#6366f1]");
    let right_res = apply_html_lens_to_pc(
        BASE_HERO_PC,
        &right_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();
    let right_m2 = parse_document(&right_res.pc_source, "hero.pc").unwrap();
    let merged_m2 = merge_pc_documents(&base_doc, &left_m2, &right_m2);
    let m2_src = serialize_document(&merged_m2.merged);
    assert!(merged_m2.conflicts.is_empty(), "M2 false conflict: {:?}", merged_m2.conflicts);
    assert!(m2_src.contains("36px") && m2_src.contains("#6366f1"), "{m2_src}");

    // M3: Same-element disjoint CSS properties (padding vs background)
    let mut left_m3 = base_doc.clone();
    let op_l = MutationOp::SetElementStyleDecl {
        element_id: root_id.clone(),
        variant_combo: vec![],
        property: "padding".into(),
        value: px(40.0),
    };
    assert!(apply_mutation(&mut left_m3, &op_l));
    let mut right_m3 = base_doc.clone();
    let op_r = MutationOp::SetElementStyleDecl {
        element_id: root_id,
        variant_combo: vec![],
        property: "background".into(),
        value: Expr::HexColor("#1e293b".into()),
    };
    assert!(apply_mutation(&mut right_m3, &op_r));
    let merged_m3 = merge_pc_documents(&base_doc, &left_m3, &right_m3);
    let m3_src = serialize_document(&merged_m3.merged);
    assert!(merged_m3.conflicts.is_empty(), "M3 false conflict: {:?}", merged_m3.conflicts);
    assert!(m3_src.contains("40px") && m3_src.contains("#1e293b"), "{m3_src}");

    // Also verify granular per-actor Undo on M3
    let mut granular = base_doc.clone();
    let inv_l = apply_mutation_with_inverse(&mut granular, &op_l).unwrap();
    let _inv_r = apply_mutation_with_inverse(&mut granular, &op_r).unwrap();
    assert!(apply_mutation(&mut granular, &inv_l));
    let after_undo = serialize_document(&granular);
    assert!(after_undo.contains("padding: 24px") && after_undo.contains("#1e293b"));

    // M4: Same-element conflicting CSS property (#ef4444 vs #10b981) -> MUST report conflict!
    let mut left_m4 = base_doc.clone();
    assert!(apply_mutation(
        &mut left_m4,
        &MutationOp::SetElementStyleDecl {
            element_id: cta_id.clone(),
            variant_combo: vec![],
            property: "background".into(),
            value: Expr::HexColor("#ef4444".into()),
        }
    ));
    let mut right_m4 = base_doc.clone();
    assert!(apply_mutation(
        &mut right_m4,
        &MutationOp::SetElementStyleDecl {
            element_id: cta_id,
            variant_combo: vec![],
            property: "background".into(),
            value: Expr::HexColor("#10b981".into()),
        }
    ));
    let merged_m4 = merge_pc_documents(&base_doc, &left_m4, &right_m4);
    assert_eq!(merged_m4.conflicts.len(), 1, "M4 must surface exact conflict");

    // M5: Concurrent sibling component + token creation
    let base5 = "target html\npublic token ink = #f8fafc\npublic component A { render div { text \"A\" } }\n";
    let left5 = "target html\npublic token ink = #f8fafc\npublic token brandBlue = #3b82f6\npublic component A { render div { text \"A\" } }\npublic component PricingCard { render div { text \"Pro\" } }\n";
    let right5 = "target html\npublic token ink = #f8fafc\npublic token surfaceGlass = rgba(15, 23, 42, 0.72)\npublic component A { render div { text \"A\" } }\npublic component FaqItem { render div { text \"FAQ\" } }\n";
    let merged5 = merge_pc_documents(
        &parse_document(base5, "m5.pc").unwrap(),
        &parse_document(left5, "m5.pc").unwrap(),
        &parse_document(right5, "m5.pc").unwrap(),
    );
    let out5 = serialize_document(&merged5.merged);
    assert!(merged5.conflicts.is_empty());
    assert!(out5.contains("brandBlue") && out5.contains("surfaceGlass") && out5.contains("PricingCard") && out5.contains("FaqItem"));
}

#[test]
fn m6_m7_m8_m10_m11_m15_zero_attrition_lens_token_rename_and_20_step_chaos_storm() {
    // M6: Sequential Lens inserts never collide on IDs or names
    let p1 = project_pc_to_html_lens(BASE_HERO_PC, Some("HeroCard")).unwrap();
    let h1 = p1.html.replace(
        "</button>",
        "</button>\n  <span class=\"text-xs text-[#94a3b8]\">First</span>",
    );
    let r1 = apply_html_lens_to_pc(BASE_HERO_PC, &h1, Some("HeroCard"), &ImportOptions::default()).unwrap();
    let p2 = project_pc_to_html_lens(&r1.pc_source, Some("HeroCard")).unwrap();
    let h2 = p2.html.replace(
        "First</span>",
        "First</span>\n  <span class=\"text-xs text-[#38bdf8]\">Second</span>",
    );
    let r2 = apply_html_lens_to_pc(&r1.pc_source, &h2, Some("HeroCard"), &ImportOptions::default()).unwrap();
    let doc2 = parse_document(&r2.pc_source, "m6.pc").unwrap();
    assert!(duplicate_ids(&doc2).is_empty());
    let names: Vec<String> = doc2.components[0]
        .render
        .as_ref()
        .unwrap()
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(e) => e.name.clone(),
            _ => None,
        })
        .collect();
    let unique_names: BTreeSet<&String> = names.iter().collect();
    assert_eq!(names.len(), unique_names.len(), "duplicate names: {names:?}");

    // M7: Production Solstice-grade multi-hop attrition (ALL 20 features must survive!)
    let rich_pc = r#"target html
import "./tokens.pc" as t

public style glassSurface {
  background: rgba(15, 23, 42, 0.72)
  backdropFilter: blur(20px)
  border: 1px solid rgba(255, 255, 255, 0.14)
}

/** @frame(x: 0, y: 0, width: 390, height: 844) */
public component SolsticeCard {
  prop title: string = "Solstice"
  prop subtitle: string = "Unwired studio draft prop"
  prop temperature: number = 72
  variant tier = free | pro | enterprise
  variant compact trigger { viewport.width < 640px }

  render div shell {
    style extends glassSurface {
      display: flex
      flexDirection: column
      gap: 16px
      padding: 24px
      borderRadius: 24px
    }
    style "::before" {
      content: ""
      position: absolute
      inset: 0px
      pointerEvents: none
    }
    style variant pro {
      boxShadow: 0 12px 32px rgba(99, 102, 241, 0.35)
      background: linear-gradient(135deg, #6366f1, #ec4899)
      transform: translateY(-2px)
    }
    style variant compact + pro {
      borderColor: #ffffff
    }
    slot header
    h1 heading {
      style {
        fontSize: 28px
        fontWeight: 700
        color: t.ink
        letterSpacing: -0.02em
        lineHeight: 1.15
      }
      text title
    }
    button action(type: "button") {
      style {
        padding: 12px 20px
        background: t.accent
        color: #ffffff
        borderRadius: 12px
      }
      style ":hover" {
        opacity: 0.9
      }
      text "Explore"
    }
    slot children
  }
}
"#;
    let opts = opts_with_tokens(BASE_TOKENS_PC);
    let lp1 = project_pc_to_html_lens(rich_pc, Some("SolsticeCard")).unwrap();
    let lr1 = apply_html_lens_to_pc(rich_pc, &lp1.html, Some("SolsticeCard"), &opts).unwrap();
    let mut d2 = parse_document(&lr1.pc_source, "solstice.pc").unwrap();
    let heading_id =
        find_el_id_by_name(d2.components[0].render.as_ref().unwrap(), "heading").unwrap();
    assert!(apply_mutation(
        &mut d2,
        &MutationOp::SetElementStyleDecl {
            element_id: heading_id,
            variant_combo: vec![],
            property: "fontSize".into(),
            value: px(32.0),
        }
    ));
    let s2 = serialize_document(&d2);
    let lp3 = project_pc_to_html_lens(&s2, Some("SolsticeCard")).unwrap();
    let lh3 = lp3.html.replace("Explore", "Launch Now");
    let lr3 = apply_html_lens_to_pc(&s2, &lh3, Some("SolsticeCard"), &opts).unwrap();
    let out = &lr3.pc_source;
    for (label, ok) in [
        ("@frame", out.contains("@frame")),
        ("public style glassSurface", out.contains("public style glassSurface")),
        ("style extends glassSurface", out.contains("extends glassSurface")),
        ("style \"::before\"", out.contains("::before")),
        ("style \":hover\"", out.contains(":hover")),
        ("variant compact trigger", out.contains("viewport.width < 640px")),
        ("variant pro boxShadow", out.contains("0 12px 32px")),
        ("variant pro linear-gradient", out.contains("linear-gradient")),
        ("variant pro transform", out.contains("translateY(-2px)")),
        ("composite variant compact+pro", out.contains("compact") && out.contains("#ffffff")),
        ("prop temperature: number", out.contains("temperature")),
        ("unwired prop subtitle: string", out.contains("subtitle")),
        ("slot header", out.contains("slot header")),
        ("slot children", out.contains("slot children")),
        ("letterSpacing", out.contains("letterSpacing")),
        ("lineHeight", out.contains("lineHeight")),
        ("token ref t.ink", out.contains("t.ink")),
        ("token ref t.accent", out.contains("t.accent")),
        ("studio 32px edit", out.contains("32px")),
        ("lens Launch Now edit", out.contains("Launch Now")),
    ] {
        assert!(ok, "M7 lost `{label}`:\n{out}");
    }

    // M8: Cross-file token rename (`t.accent` -> `t.brandPrimary`) + in-flight external Lens
    let tokens_v0 = "public token accent = #6366f1\npublic token ink = #f8fafc\n";
    let card_v0 = "target html\nimport \"./tokens.pc\" as t\npublic component C {\n  render div box {\n    style {\n      background: t.accent\n      color: t.ink\n      padding: 16px\n    }\n    text \"Hi\"\n  }\n}\n";
    let proj_m8 = project_pc_to_html_lens(card_v0, Some("C")).unwrap();
    let loader_m8 = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_v0)
        .with_file("card.pc", card_v0);
    let mut graph_m8 = PcGraph::load("card.pc", &loader_m8).unwrap();
    apply_graph_op(
        &mut graph_m8,
        &GraphMutationOp::RenameToken {
            file: "tokens.pc".into(),
            namespace_path: vec![],
            old_name: "accent".into(),
            new_name: "brandPrimary".into(),
        },
    )
    .unwrap();
    let tokens_v1 = serialize_document(&graph_m8.documents["tokens.pc"]);
    let card_v1 = serialize_document(&graph_m8.documents["card.pc"]);
    let claude_html_m8 = proj_m8.html.replace("p-[16px]", "p-[24px]");
    let opts_v1 = opts_with_tokens(&tokens_v1);
    let m8_res =
        apply_html_lens_three_way(card_v0, &card_v1, &claude_html_m8, Some("C"), &opts_v1).unwrap();
    assert!(m8_res.conflicts.is_empty(), "M8 conflicts: {:?}", m8_res.conflicts);
    assert!(m8_res.unmapped_classes.is_empty(), "M8 unmapped: {:?}", m8_res.unmapped_classes);
    assert!(m8_res.pc_source.contains("t.brandPrimary"), "M8 lost renamed token:\n{}", m8_res.pc_source);
    assert!(m8_res.pc_source.contains("24px"), "M8 lost padding edit:\n{}", m8_res.pc_source);
    let mut reg = TargetSchemaRegistry::default();
    reg.register(html_target_schema());
    let g_after = PcGraph::load(
        "card.pc",
        &MemoryFileLoader::default()
            .with_file("tokens.pc", &tokens_v1)
            .with_file("card.pc", &m8_res.pc_source),
    )
    .unwrap();
    let diags = validate_graph(&g_after, &reg);
    assert!(diags.is_empty(), "M8 validate_graph failed: {diags:?}");

    // M15: Deep Lens (`blend time`, `variant pulse` transform, SVG, rgba, 2-val padding)
    let deep_pc = r##"target html

public component AnimatedHero {
  variant tier = free | pro | enterprise
  variant pulse
  blend time {
    duration: 1200ms
    direction: alternate
    0% -> base
    50% -> pulse
    100% -> base
  }
  render div shell {
    style {
      display: flex
      flexDirection: column
      padding: 16px 24px
      background: rgba(15, 23, 42, 0.8)
    }
    style variant pulse {
      opacity: 0.7
      transform: scale(1.03)
    }
    svg icon(viewBox: "0 0 24 24", width: "24", height: "24") {
      path arc(d: "M4 12 L20 12", stroke: "#ffffff", strokeWidth: "2")
    }
    h2 heading {
      text "Motion"
    }
  }
}
"##;
    let dp = project_pc_to_html_lens(deep_pc, Some("AnimatedHero")).unwrap();
    let dh = dp.html.replace("Motion", "Motion Live");
    let dr = apply_html_lens_to_pc(deep_pc, &dh, Some("AnimatedHero"), &ImportOptions::default()).unwrap();
    for (label, ok) in [
        ("blend time", dr.pc_source.contains("blend time")),
        ("variant pulse", dr.pc_source.contains("variant pulse")),
        ("pulse transform scale(1.03)", dr.pc_source.contains("scale(1.03)")),
        ("svg path d=", dr.pc_source.contains("M4 12 L20 12")),
        ("svg viewBox", dr.pc_source.contains("0 0 24 24")),
        ("rgba bg", dr.pc_source.contains("rgba(15, 23, 42, 0.8)")),
        ("2-value padding", dr.pc_source.contains("16px 24px")),
        ("text edit", dr.pc_source.contains("Motion Live")),
    ] {
        assert!(ok, "M15 lost `{label}`:\n{}", dr.pc_source);
    }

    // Also verify `diff_html_lens_to_ops` produces pure granular `SetTextValue` on M15!
    let dops = diff_html_lens_to_ops(deep_pc, &dh, Some("AnimatedHero"), &ImportOptions::default()).unwrap();
    assert!(!dops.used_component_fallback, "expected granular op, got fallback: {:?}", dops.ops);
    assert!(
        dops.ops.iter().any(|op| matches!(op, MutationOp::SetTextValue { .. })),
        "expected SetTextValue op: {:?}",
        dops.ops
    );
}

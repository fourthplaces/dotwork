//! Kitchen-Sink Multiplayer & Concurrent Agent Stress Suite for Paperclip 3-Way AST Merge
//! & `UpsertComponentSource` Algebraic Undo/Redo.
//!
//! Tests 12 real-world collaborative scenarios (Studio Designer + Claude Code + Shotgun Workers
//! + Peer Designers) plus a 100-run randomized chaos fuzz simulation verifying:
//! - Reorder + concurrent child style edit preservation
//! - Dual conflicting reorder conflict reporting (Designer wins)
//! - `tokens.pc` concurrent `token variant dark` override merging
//! - `contracts.pc` concurrent `public type`, `trigger`, `transition`, & recursive `namespace` merging
//! - `styles.pc` concurrent `public style` declaration + `nested_styles` merging
//! - Component instance `override` 3-way merging (same override path: text vs. style!)
//! - `ChildNode::Text` concurrent value vs. style merging
//! - `ChildNode::Slot` fallback children 3-way merging
//! - 4-way swarm convergence & arrival-order commutativity (`[1,2,3,4] == [4,3,2,1] == [2,4,1,3]`)
//! - Delete vs. deep-nested-edit zero-silent-loss safety
//! - Interleaved multi-session `UpsertComponentSource` + algebraic undo/redo
//! - 100-run randomized chaos fuzz checking Identity, Idempotence, and serialize→re-parse validity

use paperclip::graft::merge_pc_documents;
use paperclip::mutate::{apply_mutation_with_inverse, MutationOp};
use paperclip::parser::parse_document;
use paperclip::serialize::serialize_document;

fn assert_valid_pc(doc: &paperclip::Document, label: &str) -> String {
    let serialized = serialize_document(doc);
    let reparsed = parse_document(&serialized, "merged.pc");
    assert!(
        reparsed.is_ok(),
        "[{label}] Merged AST failed to re-parse!\nErr: {:?}\nSource:\n{serialized}",
        reparsed.err()
    );
    serialized
}

#[test]
fn scenario_01_designer_reorder_plus_concurrent_agent_style_and_child_edit() {
    let base = parse_document(
        r#"
target html
public component ArticleCard {
  render section root {
    header top {
      style { padding: 8px }
      text "Top"
    }
    div body {
      style { padding: 12px }
      text "Body"
    }
    footer actions {
      style { padding: 8px; color: #141210 }
      text "Actions"
    }
  }
}
"#,
        "card.pc",
    )
    .unwrap();

    // Designer drags `footer actions` ABOVE `div body` (new order: top, actions, body)
    let designer = parse_document(
        r#"
target html
public component ArticleCard {
  render section root {
    header top {
      style { padding: 8px }
      text "Top"
    }
    footer actions {
      style { padding: 8px; color: #141210 }
      text "Actions"
    }
    div body {
      style { padding: 12px }
      text "Body"
    }
  }
}
"#,
        "card.pc",
    )
    .unwrap();

    // Claude Code concurrently edits `footer actions` borderColor + adds a badge inside `actions`
    let claude = parse_document(
        r#"
target html
public component ArticleCard {
  render section root {
    header top {
      style { padding: 8px }
      text "Top"
    }
    div body {
      style { padding: 12px }
      text "Body"
    }
    footer actions {
      style { padding: 8px; color: #141210; borderColor: #b83724 }
      text "Actions"
      span badge {
        style { color: #b83724 }
        text "LIVE"
      }
    }
  }
}
"#,
        "card.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_01");

    // Designer's reorder MUST survive (`actions` appears BEFORE `body`)!
    let pos_actions = out.find("footer actions").expect("actions present");
    let pos_body = out.find("div body").expect("body present");
    assert!(pos_actions < pos_body, "Designer reorder was reverted!\n{out}");
    // AND Claude's edits inside `actions` MUST survive!
    assert!(out.contains("borderColor: #b83724"), "lost Claude borderColor:\n{out}");
    assert!(out.contains("span badge"), "lost Claude badge child:\n{out}");
}

#[test]
fn scenario_02_dual_conflicting_reorders_keep_designer_order_and_emit_reorder_conflict() {
    let base = parse_document(
        r#"
target html
public component Stack {
  render div root {
    div a { text "A" }
    div b { text "B" }
    div c { text "C" }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    // Designer moves `c` first: c, a, b
    let designer = parse_document(
        r#"
target html
public component Stack {
  render div root {
    div c { text "C" }
    div a { text "A" }
    div b { text "B" }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    // Peer moves `b` first: b, c, a
    let peer = parse_document(
        r#"
target html
public component Stack {
  render div root {
    div b { text "B" }
    div c { text "C" }
    div a { text "A" }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &peer);
    assert!(
        res.conflicts.iter().any(|c| c.symbol_kind == "reorder"),
        "expected reorder conflict, got {:?}",
        res.conflicts
    );
    let out = assert_valid_pc(&res.merged, "scenario_02");
    assert!(out.find("div c").unwrap() < out.find("div a").unwrap(), "{out}");
    assert!(out.find("div a").unwrap() < out.find("div b").unwrap(), "{out}");
}

#[test]
fn scenario_03_tokens_file_concurrent_dark_theme_overrides_and_new_tokens() {
    let base = parse_document(
        r#"
public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724

public variant dark
token variant dark {
  surface: #11100e
  ink: #f3eee6
  accent: #ef5a42
}
"#,
        "tokens.pc",
    )
    .unwrap();

    // Designer darkens `dark.surface` and adds `public token paper = #faf7f0`
    let designer = parse_document(
        r#"
public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724
public token paper = #faf7f0

public variant dark
token variant dark {
  surface: #090807
  ink: #f3eee6
  accent: #ef5a42
}
"#,
        "tokens.pc",
    )
    .unwrap();

    // Claude Code tweaks `dark.accent`, adds `public token bronze = #7d6240` + `dark.bronze`
    let claude = parse_document(
        r#"
public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724
public token bronze = #7d6240

public variant dark
token variant dark {
  surface: #11100e
  ink: #f3eee6
  accent: #ff6b4a
  bronze: #c6a57a
}
"#,
        "tokens.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_03");
    assert!(out.contains("public token paper = #faf7f0"), "{out}");
    assert!(out.contains("public token bronze = #7d6240"), "{out}");
    assert!(out.contains("surface: #090807"), "lost designer dark.surface:\n{out}");
    assert!(out.contains("accent: #ff6b4a"), "lost claude dark.accent:\n{out}");
    assert!(out.contains("bronze: #c6a57a"), "lost claude dark.bronze:\n{out}");
}

#[test]
fn scenario_04_contracts_triggers_named_transitions_and_recursive_namespaces() {
    let base = parse_document(
        r#"
public type HeroProps = {
  title: string
}

public namespace brand {
  public token primary = #141210
}

trigger sm { "@media (min-width: 640px)" }

public transition fade {
  duration: 240ms
}
"#,
        "contracts.pc",
    )
    .unwrap();

    // Agent A adds `BadgeProps`, `brand.secondary`, `trigger md`
    let agent_a = parse_document(
        r#"
public type HeroProps = {
  title: string
}

public type BadgeProps = {
  label: string
}

public namespace brand {
  public token primary = #141210
  public token secondary = #7d6240
}

trigger sm { "@media (min-width: 640px)" }
trigger md { "@media (min-width: 768px)" }

public transition fade {
  duration: 240ms
}
"#,
        "contracts.pc",
    )
    .unwrap();

    // Agent B adds `ModalProps`, `brand.accent`, `trigger lg`, `public transition spring`
    let agent_b = parse_document(
        r#"
public type HeroProps = {
  title: string
}

public type ModalProps = {
  heading: string
}

public namespace brand {
  public token primary = #141210
  public token accent = #b83724
}

trigger sm { "@media (min-width: 640px)" }
trigger lg { "@media (min-width: 1024px)" }

public transition fade {
  duration: 240ms
}

public transition spring {
  duration: 380ms
}
"#,
        "contracts.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &agent_a, &agent_b);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_04");
    assert!(out.contains("public type BadgeProps"), "{out}");
    assert!(out.contains("public type ModalProps"), "{out}");
    assert!(out.contains("token secondary = #7d6240"), "{out}");
    assert!(out.contains("token accent = #b83724"), "{out}");
    assert!(out.contains("trigger md"), "{out}");
    assert!(out.contains("trigger lg"), "{out}");
    assert!(out.contains("public transition spring"), "{out}");
}

#[test]
fn scenario_05_public_style_mixin_concurrent_decls_and_nested_styles() {
    let base = parse_document(
        r#"
target html

public style cardShell {
  padding: 16px
  borderRadius: 8px
  background: #f6f2ea
}
"#,
        "styles.pc",
    )
    .unwrap();

    // Designer adjusts `padding: 24px` + adds nested `style variant hover`
    let designer = parse_document(
        r#"
target html

public style cardShell {
  padding: 24px
  borderRadius: 8px
  background: #f6f2ea
  style variant hover {
    opacity: 0.92
  }
}
"#,
        "styles.pc",
    )
    .unwrap();

    // AI adjusts `borderRadius: 0px` + adds `borderWidth: 1px` + nested `style "::before"`
    let ai = parse_document(
        r#"
target html

public style cardShell {
  padding: 16px
  borderRadius: 0px
  background: #f6f2ea
  borderWidth: 1px
  style "::before" {
    opacity: 0.5
  }
}
"#,
        "styles.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &ai);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_05");
    assert!(out.contains("padding: 24px"), "{out}");
    assert!(out.contains("borderRadius: 0px"), "{out}");
    assert!(out.contains("borderWidth: 1px"), "{out}");
    assert!(out.contains("style variant hover"), "{out}");
    assert!(out.contains("style \"::before\""), "{out}");
}

#[test]
fn scenario_06_component_instance_overrides_merge_text_vs_style_and_disjoint_paths() {
    let base = parse_document(
        r#"
target html

public component Card {
  render div root {
    h2 title { text "Default" }
    span badge { text "New" }
  }
}

public component Dashboard {
  render main root {
    Card heroCard {
      override title {
        text "Original Title"
      }
    }
  }
}
"#,
        "dash.pc",
    )
    .unwrap();

    // Designer styles `override title` color AND adds `override badge`
    let designer = parse_document(
        r#"
target html

public component Card {
  render div root {
    h2 title { text "Default" }
    span badge { text "New" }
  }
}

public component Dashboard {
  render main root {
    Card heroCard {
      override title {
        style {
          color: #b83724
        }
        text "Original Title"
      }
      override badge {
        style {
          background: #141210
        }
      }
    }
  }
}
"#,
        "dash.pc",
    )
    .unwrap();

    // Claude Code concurrently updates the text copy inside `override title`!
    let claude = parse_document(
        r#"
target html

public component Card {
  render div root {
    h2 title { text "Default" }
    span badge { text "New" }
  }
}

public component Dashboard {
  render main root {
    Card heroCard {
      override title {
        text "Atelier Exhibition 04"
      }
    }
  }
}
"#,
        "dash.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_06");
    assert!(out.contains("color: #b83724"), "lost designer override style:\n{out}");
    assert!(out.contains("Atelier Exhibition 04"), "lost claude override text:\n{out}");
    assert!(out.contains("override badge"), "lost designer override badge:\n{out}");
}

#[test]
fn scenario_07_text_child_concurrent_value_and_style_merge() {
    let base = parse_document(
        r#"
target html
public component Banner {
  render div root {
    text heading "Hello Wrold" {
      style {
        fontSize: 18px
      }
    }
  }
}
"#,
        "banner.pc",
    )
    .unwrap();

    // Designer changes text color to vermilion
    let designer = parse_document(
        r#"
target html
public component Banner {
  render div root {
    text heading "Hello Wrold" {
      style {
        fontSize: 18px
        color: #b83724
      }
    }
  }
}
"#,
        "banner.pc",
    )
    .unwrap();

    // External agent fixes typo in the exact same text node
    let claude = parse_document(
        r#"
target html
public component Banner {
  render div root {
    text heading "Hello World" {
      style {
        fontSize: 18px
      }
    }
  }
}
"#,
        "banner.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_07");
    assert!(out.contains("Hello World"), "lost typo fix:\n{out}");
    assert!(out.contains("color: #b83724"), "lost designer text color:\n{out}");
}

#[test]
fn scenario_08_slot_fallback_children_merge_concurrently() {
    let base = parse_document(
        r#"
target html
public component Shell {
  render div root {
    slot header {
      span brand {
        style { color: #141210 }
        text "Atelier"
      }
    }
  }
}
"#,
        "shell.pc",
    )
    .unwrap();

    // Designer styles `brand` inside `slot header`
    let designer = parse_document(
        r#"
target html
public component Shell {
  render div root {
    slot header {
      span brand {
        style { color: #b83724 }
        text "Atelier"
      }
    }
  }
}
"#,
        "shell.pc",
    )
    .unwrap();

    // AI appends `span status` inside `slot header`
    let ai = parse_document(
        r#"
target html
public component Shell {
  render div root {
    slot header {
      span brand {
        style { color: #141210 }
        text "Atelier"
      }
      span status {
        text "Open"
      }
    }
  }
}
"#,
        "shell.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &ai);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_08");
    assert!(out.contains("color: #b83724"), "{out}");
    assert!(out.contains("span status"), "{out}");
}

#[test]
fn scenario_09_four_way_swarm_convergence_is_order_independent() {
    let base = parse_document(
        r#"
target html
public token bg = #f6f2ea

public component Hero {
  prop title: string = "Atelier"
  render section root {
    h1 heading {
      style { fontSize: 36px; color: #141210 }
      text title
    }
    footer meta {
      style { padding: 8px }
      text "Issue 04"
    }
  }
}

public component Card {
  render div root {
    style { padding: 12px }
    text "Card"
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    // Actor 1 (Studio Designer): nudges Hero heading fontSize
    let e1 = parse_document(
        r#"
target html
public token bg = #f6f2ea

public component Hero {
  prop title: string = "Atelier"
  render section root {
    h1 heading {
      style { fontSize: 64px; color: #141210 }
      text title
    }
    footer meta {
      style { padding: 8px }
      text "Issue 04"
    }
  }
}

public component Card {
  render div root {
    style { padding: 12px }
    text "Card"
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    // Actor 2 (Claude Code on disk): adds token `gold`, adds `prop subtitle`, edits `Hero.meta`
    let e2 = parse_document(
        r#"
target html
public token bg = #f6f2ea
public token gold = #c6a57a

public component Hero {
  prop title: string = "Atelier"
  prop subtitle: string = "Light & Form"
  render section root {
    h1 heading {
      style { fontSize: 36px; color: #141210 }
      text title
    }
    footer meta {
      style { padding: 16px; color: #7d6240 }
      text "Issue 04"
    }
  }
}

public component Card {
  render div root {
    style { padding: 12px }
    text "Card"
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    // Actor 3 (Shotgun Worker A): adds brand-new sibling component `Badge`
    let e3 = parse_document(
        r#"
target html
public token bg = #f6f2ea

public component Hero {
  prop title: string = "Atelier"
  render section root {
    h1 heading {
      style { fontSize: 36px; color: #141210 }
      text title
    }
    footer meta {
      style { padding: 8px }
      text "Issue 04"
    }
  }
}

public component Card {
  render div root {
    style { padding: 12px }
    text "Card"
  }
}

public component Badge {
  render span root {
    style { padding: 4px }
    text "ARCHIVE"
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    // Actor 4 (Shotgun Worker B): modifies `Card` background & padding
    let e4 = parse_document(
        r#"
target html
public token bg = #f6f2ea

public component Hero {
  prop title: string = "Atelier"
  render section root {
    h1 heading {
      style { fontSize: 36px; color: #141210 }
      text title
    }
    footer meta {
      style { padding: 8px }
      text "Issue 04"
    }
  }
}

public component Card {
  render div root {
    style { padding: 20px; background: #ece6da }
    text "Card"
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    let fold_all = |edits: [&paperclip::Document; 4]| -> String {
        let mut acc = base.clone();
        for ed in edits {
            let r = merge_pc_documents(&base, &acc, ed);
            assert!(r.conflicts.is_empty(), "unexpected conflict: {:?}", r.conflicts);
            acc = r.merged;
        }
        assert_valid_pc(&acc, "scenario_09")
    };

    let order_1234 = fold_all([&e1, &e2, &e3, &e4]);
    let order_4321 = fold_all([&e4, &e3, &e2, &e1]);
    let order_2413 = fold_all([&e2, &e4, &e1, &e3]);

    // All 4 actors' edits present!
    for out in [&order_1234, &order_4321, &order_2413] {
        assert!(out.contains("public token gold = #c6a57a"), "{out}");
        assert!(out.contains("fontSize: 64px"), "{out}");
        assert!(out.contains("prop subtitle: string = \"Light & Form\""), "{out}");
        assert!(out.contains("color: #7d6240"), "{out}");
        assert!(out.contains("public component Badge"), "{out}");
        assert!(out.contains("background: #ece6da"), "{out}");
    }
    // Strict byte-identical commutativity across all 3 arrival permutations!
    assert_eq!(order_1234, order_4321, "4-way merge not commutative!");
    assert_eq!(order_1234, order_2413, "4-way merge not associative!");
}

#[test]
fn scenario_10_delete_vs_deep_nested_edit_never_silently_drops_human_work() {
    let base = parse_document(
        r#"
target html
public component Layout {
  render div root {
    aside sidebar {
      nav links {
        button cta {
          style { padding: 8px }
          text "Save"
        }
      }
    }
    main content { text "Main" }
  }
}
"#,
        "layout.pc",
    )
    .unwrap();

    // Designer tweaks deeply nested `cta.padding` inside `sidebar`
    let designer = parse_document(
        r#"
target html
public component Layout {
  render div root {
    aside sidebar {
      nav links {
        button cta {
          style { padding: 24px }
          text "Save"
        }
      }
    }
    main content { text "Main" }
  }
}
"#,
        "layout.pc",
    )
    .unwrap();

    // External agent deletes `aside sidebar` entirely!
    let claude = parse_document(
        r#"
target html
public component Layout {
  render div root {
    main content { text "Main" }
  }
}
"#,
        "layout.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert_eq!(res.conflicts.len(), 1, "expected delete-vs-modify conflict: {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_10");
    // Designer's modified subtree MUST NOT be silently destroyed!
    assert!(out.contains("aside sidebar"), "silently deleted Designer's edited subtree!\n{out}");
    assert!(out.contains("padding: 24px"), "lost Designer's nested edit!\n{out}");
}

#[test]
fn scenario_11_interleaved_multi_session_upsert_component_and_algebraic_undo() {
    let initial = r#"
target html

public component Header {
  render header root {
    text "V1 Header"
  }
}

public component Card {
  render div root {
    text "V1 Card"
  }
}
"#;
    let mut doc = parse_document(initial, "app.pc").unwrap();

    // Session A updates `Card`
    let op_a = MutationOp::UpsertComponentSource {
        name: "Card".into(),
        source: "public component Card {\n  render div root {\n    style { padding: 24px }\n    text \"V2 Card\"\n  }\n}".into(),
    };
    let inv_a = apply_mutation_with_inverse(&mut doc, &op_a).expect("Session A upsert");

    // Session B concurrently inserts brand-new `Badge` AND updates `Header`
    let op_b1 = MutationOp::UpsertComponentSource {
        name: "Badge".into(),
        source: "public component Badge {\n  render span root {\n    text \"NEW\"\n  }\n}".into(),
    };
    let inv_b1 = apply_mutation_with_inverse(&mut doc, &op_b1).expect("Session B insert Badge");

    let op_b2 = MutationOp::UpsertComponentSource {
        name: "Header".into(),
        source: "public component Header {\n  render header root {\n    text \"V2 Header\"\n  }\n}".into(),
    };
    let _inv_b2 = apply_mutation_with_inverse(&mut doc, &op_b2).expect("Session B update Header");

    // Session A hits UNDO -> ONLY `Card` reverts to V1; Session B's `Badge` and `V2 Header` survive untouched!
    let redo_a = apply_mutation_with_inverse(&mut doc, &inv_a).expect("Session A undo");
    let after_undo_a = assert_valid_pc(&doc, "scenario_11_undo_a");
    assert!(after_undo_a.contains("V1 Card"), "{after_undo_a}");
    assert!(after_undo_a.contains("public component Badge"), "Session A undo clobbered Badge!\n{after_undo_a}");
    assert!(after_undo_a.contains("V2 Header"), "Session A undo clobbered Header!\n{after_undo_a}");

    // Session B hits UNDO on `Badge` -> ONLY `Badge` is removed; `V1 Card` & `V2 Header` survive!
    apply_mutation_with_inverse(&mut doc, &inv_b1).expect("Session B undo Badge");
    let after_undo_b1 = assert_valid_pc(&doc, "scenario_11_undo_b1");
    assert!(!after_undo_b1.contains("public component Badge"), "{after_undo_b1}");
    assert!(after_undo_b1.contains("V1 Card"), "{after_undo_b1}");
    assert!(after_undo_b1.contains("V2 Header"), "{after_undo_b1}");

    // Session A hits REDO -> `V2 Card` returns cleanly!
    apply_mutation_with_inverse(&mut doc, &redo_a).expect("Session A redo");
    let after_redo_a = assert_valid_pc(&doc, "scenario_11_redo_a");
    assert!(after_redo_a.contains("V2 Card"), "{after_redo_a}");
    assert!(after_redo_a.contains("V2 Header"), "{after_redo_a}");
}

#[test]
fn scenario_12_hundred_run_randomized_multiplayer_chaos_fuzz_invariants() {
    let base_src = r#"
target html

public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724

public variant dark
token variant dark {
  surface: #11100e
  ink: #f3eee6
  accent: #ef5a42
}

public style cardBase {
  padding: 16px
  borderRadius: 8px
}

public component Panel {
  prop title: string = "Atelier"
  variant mood = daylight | nocturne
  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 16px
      gap: 12px
    }
    header top {
      style {
        padding: 12px
        color: #141210
      }
      text titleText title
    }
    div body {
      style {
        padding: 16px
        background: #f6f2ea
      }
      text copy "Editorial monograph"
    }
    footer foot {
      style {
        padding: 8px
        color: #665f56
      }
      text meta "Plate 01"
    }
  }
}
"#;
    let base = parse_document(base_src, "chaos.pc").unwrap();

    // Deterministic LCG PRNG so CI is 100% reproducible.
    let mut seed: u64 = 0x5EED_CAFE_2026_1110;
    let mut next_u32 = || -> u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 32) as u32
    };

    let build_variant = |rng: &mut dyn FnMut() -> u32, tag: &str| -> paperclip::Document {
        let dark_surf = if rng() % 2 == 0 { "#11100e" } else if tag == "L" { "#0b0a09" } else { "#181614" };
        let dark_acc = if rng() % 2 == 0 { "#ef5a42" } else if tag == "L" { "#ff5533" } else { "#d9482e" };
        let extra_tok = if rng() % 3 == 0 {
            format!("public token extra{tag} = #7d6240\n")
        } else {
            String::new()
        };
        let card_pad = if rng() % 2 == 0 { "16px" } else if tag == "L" { "24px" } else { "20px" };
        let top_pad = if rng() % 2 == 0 { "12px" } else if tag == "L" { "18px" } else { "14px" };
        let top_col = if rng() % 2 == 0 { "#141210" } else if tag == "L" { "#b83724" } else { "#7d6240" };
        let body_bg = if rng() % 2 == 0 { "#f6f2ea" } else if tag == "L" { "#ece6da" } else { "#fbf8f3" };
        let swap_body_foot = rng() % 4 == 0;
        let extra_child = if rng() % 3 == 0 {
            format!("    aside note{tag} {{ style {{ padding: 6px }} text \"Note {tag}\" }}\n")
        } else {
            String::new()
        };
        let extra_comp = if rng() % 3 == 0 {
            format!("\npublic component Widget{tag} {{\n  render div root {{ text \"{tag}\" }}\n}}\n")
        } else {
            String::new()
        };

        let body_block = format!(
            "    div body {{\n      style {{\n        padding: 16px\n        background: {body_bg}\n      }}\n      text copy \"Editorial monograph\"\n    }}\n"
        );
        let foot_block = "    footer foot {\n      style {\n        padding: 8px\n        color: #665f56\n      }\n      text meta \"Plate 01\"\n    }\n";
        let (first, second) = if swap_body_foot {
            (foot_block, body_block.as_str())
        } else {
            (body_block.as_str(), foot_block)
        };

        let src = format!(
            r#"target html

public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724
{extra_tok}
public variant dark
token variant dark {{
  surface: {dark_surf}
  ink: #f3eee6
  accent: {dark_acc}
}}

public style cardBase {{
  padding: {card_pad}
  borderRadius: 8px
}}

public component Panel {{
  prop title: string = "Atelier"
  variant mood = daylight | nocturne
  render section root {{
    style {{
      display: flex
      flexDirection: column
      padding: 16px
      gap: 12px
    }}
    header top {{
      style {{
        padding: {top_pad}
        color: {top_col}
      }}
      text titleText title
    }}
{first}{second}{extra_child}  }}
}}
{extra_comp}"#
        );
        parse_document(&src, "chaos_var.pc").expect("generated chaos variant must parse")
    };

    for run in 0..100 {
        let left = build_variant(&mut next_u32, "L");
        let right = build_variant(&mut next_u32, "R");

        // Law 1: Idempotence `merge(base, left, left) == left` with 0 conflicts
        let idem = merge_pc_documents(&base, &left, &left);
        assert!(idem.conflicts.is_empty(), "run {run}: idempotence conflict {:?}", idem.conflicts);
        assert_eq!(
            assert_valid_pc(&idem.merged, "idem"),
            assert_valid_pc(&left, "left"),
            "run {run}: idempotence failed"
        );

        // Law 2: Identity `merge(base, base, right) == right` and `merge(base, left, base) == left`
        let id_r = merge_pc_documents(&base, &base, &right);
        assert!(id_r.conflicts.is_empty(), "run {run}: right-identity conflict {:?}", id_r.conflicts);
        assert_eq!(
            assert_valid_pc(&id_r.merged, "id_r"),
            assert_valid_pc(&right, "right"),
            "run {run}: right-identity failed"
        );

        let id_l = merge_pc_documents(&base, &left, &base);
        assert!(id_l.conflicts.is_empty(), "run {run}: left-identity conflict {:?}", id_l.conflicts);
        assert_eq!(
            assert_valid_pc(&id_l.merged, "id_l"),
            assert_valid_pc(&left, "left"),
            "run {run}: left-identity failed"
        );

        // Law 3: Every arbitrary concurrent (left, right) merge ALWAYS produces 100% parseable `.pc`!
        let merged = merge_pc_documents(&base, &left, &right);
        let serialized = assert_valid_pc(&merged.merged, &format!("chaos_run_{run}"));

        // Law 4: Disjoint additions from BOTH editors NEVER disappear!
        if left.tokens.iter().any(|t| t.name == "extraL") {
            assert!(serialized.contains("extraL"), "run {run}: lost left token extraL");
        }
        if right.tokens.iter().any(|t| t.name == "extraR") {
            assert!(serialized.contains("extraR"), "run {run}: lost right token extraR");
        }
        if left.components.iter().any(|c| c.name == "WidgetL") {
            assert!(serialized.contains("WidgetL"), "run {run}: lost left component WidgetL");
        }
        if right.components.iter().any(|c| c.name == "WidgetR") {
            assert!(serialized.contains("WidgetR"), "run {run}: lost right component WidgetR");
        }
        let has_note_l = serialize_document(&left).contains("aside noteL");
        let has_note_r = serialize_document(&right).contains("aside noteR");
        if has_note_l {
            assert!(serialized.contains("aside noteL"), "run {run}: lost left child noteL");
        }
        if has_note_r {
            assert!(serialized.contains("aside noteR"), "run {run}: lost right child noteR");
        }
    }
}

#[test]
fn scenario_13_line_number_shift_immunity_zero_spurious_span_conflicts() {
    let base = parse_document(
        r#"
target html

public font display {
  family: "Cormorant Garamond"
  weight: 500
}

public namespace brand {
  public token ink = #141210
}

public transition fade {
  duration: 240ms
}

public component Card {
  render div root {
    style { padding: 16px }
    text "Atelier"
  }
}
"#,
        "shift.pc",
    )
    .unwrap();

    // Actor A inserts 15+ lines of comments, imports, and new tokens at the VERY TOP of the file,
    // shifting every byte offset and line number of `display`, `brand`, `fade`, and `Card`.
    let shifted_top = parse_document(
        r#"
target html
import "./theme.pc" as theme
import "./icons.pc" as icons

public token a1 = #111111
public token a2 = #222222
public token a3 = #333333
public token a4 = #444444
public token a5 = #555555
public token a6 = #666666
public token a7 = #777777
public token a8 = #888888
public token a9 = #999999
public token a10 = #aaaaaa

public font display {
  family: "Cormorant Garamond"
  weight: 500
}

public namespace brand {
  public token ink = #141210
}

public transition fade {
  duration: 240ms
}

public component Card {
  render div root {
    style { padding: 16px }
    text "Atelier"
  }
}
"#,
        "shift.pc",
    )
    .unwrap();

    // Actor B edits `display`, `brand`, `fade`, and `Card` at their original line numbers.
    let edited_bottom = parse_document(
        r#"
target html

public font display {
  family: "Cormorant Garamond"
  weight: 600
}

public namespace brand {
  public token ink = #141210
  public token accent = #b83724
}

public transition fade {
  duration: 360ms
}

public component Card {
  render div root {
    style { padding: 24px }
    text "Atelier"
  }
}
"#,
        "shift.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &shifted_top, &edited_bottom);
    assert!(
        res.conflicts.is_empty(),
        "line-number shift MUST produce 0 conflicts, got {:?}",
        res.conflicts
    );
    let out = assert_valid_pc(&res.merged, "scenario_13");
    assert!(out.contains("public token a10 = #aaaaaa"), "{out}");
    assert!(out.contains("weight: 600"), "{out}");
    assert!(out.contains("token accent = #b83724"), "{out}");
    assert!(out.contains("duration: 360ms"), "{out}");
    assert!(out.contains("padding: 24px"), "{out}");
}

#[test]
fn scenario_14_canvas_frame_drag_concurrent_resize_doc_text_body_and_artboard() {
    let base = parse_document(
        r#"
target html

/**
 * Primary hero section
 * @frame(x: 40, y: 40, width: 640, height: 480)
 */
public component Hero {
  render section root {
    style { padding: 24px }
    h1 title {
      text "Atelier"
    }
  }
}

/**
 * @frame(x: 800, y: 40, width: 390, height: 844)
 */
div artboard {
  style { background: #f6f2ea; padding: 16px }
  span badge {
    text "Draft"
  }
}
"#,
        "canvas.pc",
    )
    .unwrap();

    // Studio Designer drags Hero's @frame(x: 40->320, y: 40->180) AND changes artboard background
    let designer = parse_document(
        r#"
target html

/**
 * Primary hero section
 * @frame(x: 320, y: 180, width: 640, height: 480)
 */
public component Hero {
  render section root {
    style { padding: 24px }
    h1 title {
      text "Atelier"
    }
  }
}

/**
 * @frame(x: 800, y: 40, width: 390, height: 844)
 */
div artboard {
  style { background: #141210; padding: 16px }
  span badge {
    text "Draft"
  }
}
"#,
        "canvas.pc",
    )
    .unwrap();

    // External Claude Code updates Hero doc text, resizes @frame width->960, adds Hero subtitle,
    // AND updates artboard padding + badge text!
    let claude = parse_document(
        r#"
target html

/**
 * Editorial exhibition hero
 * @frame(x: 40, y: 40, width: 960, height: 480)
 */
public component Hero {
  render section root {
    style { padding: 24px }
    h1 title {
      text "Atelier"
    }
    p subtitle {
      text "Light and Shadow"
    }
  }
}

/**
 * @frame(x: 800, y: 40, width: 390, height: 844)
 */
div artboard {
  style { background: #f6f2ea; padding: 32px }
  span badge {
    text "Published"
  }
}
"#,
        "canvas.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &designer, &claude);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_14");
    assert!(out.contains("Editorial exhibition hero"), "{out}");
    assert!(out.contains("x: 320"), "{out}");
    assert!(out.contains("y: 180"), "{out}");
    assert!(out.contains("width: 960"), "{out}");
    assert!(out.contains("p subtitle"), "{out}");
    assert!(out.contains("background: #141210"), "{out}");
    assert!(out.contains("padding: 32px"), "{out}");
    assert!(out.contains("\"Published\""), "{out}");
}

#[test]
fn scenario_15_unnamed_text_and_unnamed_div_insertion_shift_immunity() {
    // Part A: Cross-branch parser `alloc_id` shift on unnamed `text` nodes!
    // Claude inserts a new `span badge { text "NEW" }` inside `header` (which shifts parser
    // sequential IDs for every subsequent unnamed `text` in the component), while Designer edits
    // the unnamed `text` inside `footer`.
    let base_a = parse_document(
        r#"
target html
public component Masthead {
  render section root {
    header top {
      text "Atelier"
    }
    footer meta {
      text "Issue 04"
    }
  }
}
"#,
        "masthead.pc",
    )
    .unwrap();

    let designer_a = parse_document(
        r#"
target html
public component Masthead {
  render section root {
    header top {
      text "Atelier"
    }
    footer meta {
      text "Issue 05"
    }
  }
}
"#,
        "masthead.pc",
    )
    .unwrap();

    let claude_a = parse_document(
        r#"
target html
public component Masthead {
  render section root {
    header top {
      text "Atelier"
      span badge {
        text "NEW"
      }
    }
    footer meta {
      text "Issue 04"
    }
  }
}
"#,
        "masthead.pc",
    )
    .unwrap();

    let res_a = merge_pc_documents(&base_a, &designer_a, &claude_a);
    assert!(
        res_a.conflicts.is_empty(),
        "unnamed text cross-branch shift MUST produce 0 conflicts, got {:?}",
        res_a.conflicts
    );
    let out_a = assert_valid_pc(&res_a.merged, "scenario_15a");
    assert!(out_a.contains("\"NEW\""), "{out_a}");
    assert!(out_a.contains("\"Issue 05\""), "{out_a}");
    assert!(
        !out_a.contains("\"Issue 04\""),
        "old text must NOT be duplicated alongside edited text:\n{out_a}"
    );

    // Part B: Intra-parent unnamed `div` prepend shift!
    // Component has 3 unnamed `div` siblings; Designer edits padding on the 2nd unnamed `div`
    // while Claude prepends a 4th unnamed `div` at index 0.
    let base_b = parse_document(
        r#"
target html
public component Stack {
  render section root {
    div {
      style { padding: 8px }
      text "Alpha"
    }
    div {
      style { padding: 12px; color: #141210 }
      text "Beta"
    }
    div {
      style { padding: 16px }
      text "Gamma"
    }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    let designer_b = parse_document(
        r#"
target html
public component Stack {
  render section root {
    div {
      style { padding: 8px }
      text "Alpha"
    }
    div {
      style { padding: 28px; color: #141210 }
      text "Beta"
    }
    div {
      style { padding: 16px }
      text "Gamma"
    }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    let claude_b = parse_document(
        r#"
target html
public component Stack {
  render section root {
    div {
      style { padding: 4px }
      text "Zero"
    }
    div {
      style { padding: 8px }
      text "Alpha"
    }
    div {
      style { padding: 12px; color: #141210 }
      text "Beta"
    }
    div {
      style { padding: 16px }
      text "Gamma"
    }
  }
}
"#,
        "stack.pc",
    )
    .unwrap();

    let res_b = merge_pc_documents(&base_b, &designer_b, &claude_b);
    assert!(
        res_b.conflicts.is_empty(),
        "unnamed div prepend shift MUST produce 0 conflicts, got {:?}",
        res_b.conflicts
    );
    let out_b = assert_valid_pc(&res_b.merged, "scenario_15b");
    let p_zero = out_b.find("\"Zero\"").expect("Zero missing");
    let p_alpha = out_b.find("\"Alpha\"").expect("Alpha missing");
    let p_beta = out_b.find("\"Beta\"").expect("Beta missing");
    let p_gamma = out_b.find("\"Gamma\"").expect("Gamma missing");
    assert!(p_zero < p_alpha && p_alpha < p_beta && p_beta < p_gamma, "order drifted:\n{out_b}");
    assert!(out_b.contains("padding: 28px"), "Designer edit to Beta lost:\n{out_b}");
    assert!(!out_b.contains("padding: 12px"), "Old Beta padding duplicated:\n{out_b}");
}

#[test]
fn scenario_16_multi_stage_app_lifecycle_day0_to_day90() {
    // Stage 0 (Day 0): Minimal stub
    let v0 = parse_document(
        r#"
target html
public token surface = #f6f2ea
public token ink = #141210

public component App {
  render main root {
    style { background: var(surface); color: var(ink); padding: 24px }
    h1 heading {
      text "Untitled"
    }
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    // Stage 1 (Day 10): Designer adds dark theme + polishes heading while Shotgun Worker adds `Card`
    let v1_designer = parse_document(
        r#"
target html
public token surface = #f6f2ea
public token ink = #141210
public variant dark
token variant dark {
  surface: #141210
  ink: #f3eee6
}

public component App {
  render main root {
    style { background: var(surface); color: var(ink); padding: 32px }
    h1 heading {
      style { fontSize: 48px }
      text "Atelier"
    }
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    let v1_worker = parse_document(
        r#"
target html
public token surface = #f6f2ea
public token ink = #141210
public token accent = #b83724

public component Card {
  prop title: string = "Plate 01"
  render article root {
    style { padding: 16px; borderRadius: 8px }
    h2 titleNode {
      text title
    }
  }
}

public component App {
  render main root {
    style { background: var(surface); color: var(ink); padding: 24px }
    h1 heading {
      text "Untitled"
    }
    Card featured {
      override titleNode {
        text "Featured Plate"
      }
    }
  }
}
"#,
        "app.pc",
    )
    .unwrap();

    let m1 = merge_pc_documents(&v0, &v1_designer, &v1_worker);
    assert!(m1.conflicts.is_empty(), "Stage 1 conflicts: {:?}", m1.conflicts);
    let s1 = assert_valid_pc(&m1.merged, "lifecycle_v1");
    let v1 = parse_document(&s1, "app.pc").unwrap();

    // Stage 2 (Day 30): Designer adds `accent` dark override & styles `featured` override while
    // External Claude Code adds `variant compact` on `Card` and adds `prop subtitle` on `App`.
    let mut v2_designer_src = s1.clone();
    v2_designer_src = v2_designer_src.replace(
        "  ink: #f3eee6",
        "  ink: #f3eee6\n  accent: #e05a47",
    );
    v2_designer_src = v2_designer_src.replace(
        "padding: 32px",
        "padding: 40px",
    );
    let v2_designer = parse_document(&v2_designer_src, "app.pc").unwrap();

    let mut v2_claude_src = s1.clone();
    v2_claude_src = v2_claude_src.replace(
        "prop title: string = \"Plate 01\"",
        "prop title: string = \"Plate 01\"\n  variant compact",
    );
    v2_claude_src = v2_claude_src.replace(
        "borderRadius: 8px",
        "borderRadius: 12px",
    );
    let v2_claude = parse_document(&v2_claude_src, "app.pc").unwrap();

    let m2 = merge_pc_documents(&v1, &v2_designer, &v2_claude);
    assert!(m2.conflicts.is_empty(), "Stage 2 conflicts: {:?}", m2.conflicts);
    let s2 = assert_valid_pc(&m2.merged, "lifecycle_v2");
    let v2 = parse_document(&s2, "app.pc").unwrap();

    // Stage 3 (Day 90): Designer reorders `featured` above `heading` AND updates dark ink, while
    // Claude adds `Footer` component and edits `Card`'s `titleNode` style!
    let v3_designer = {
        let mut d = v2.clone();
        let app = d.components.iter_mut().find(|c| c.name == "App").unwrap();
        let root = app.render.as_mut().unwrap();
        root.children.reverse(); // reorder children!
        d
    };
    let v3_claude = parse_document(
        &format!(
            "{}\n\npublic component Footer {{\n  render footer root {{\n    text \"© 2026 Atelier\"\n  }}\n}}\n",
            s2.replace("fontSize: 48px", "fontSize: 56px")
        ),
        "app.pc",
    )
    .unwrap();

    let m3 = merge_pc_documents(&v2, &v3_designer, &v3_claude);
    assert!(m3.conflicts.is_empty(), "Stage 3 conflicts: {:?}", m3.conflicts);
    let s3 = assert_valid_pc(&m3.merged, "lifecycle_v3");

    assert!(s3.contains("accent: #e05a47"), "{s3}");
    assert!(s3.contains("variant compact"), "{s3}");
    assert!(s3.contains("borderRadius: 12px"), "{s3}");
    assert!(s3.contains("padding: 40px"), "{s3}");
    assert!(s3.contains("fontSize: 56px"), "{s3}");
    assert!(s3.contains("public component Footer"), "{s3}");
    let p_feat = s3.find("Card featured").expect("featured missing");
    let p_head = s3.find("h1 heading").expect("heading missing");
    assert!(p_feat < p_head, "Day-90 designer reorder must survive Claude's edits:\n{s3}");
}

#[test]
fn scenario_17_dual_added_namespace_merges_all_collections() {
    let base = parse_document("target html\n", "ns.pc").unwrap();

    let agent_a = parse_document(
        r#"
target html
public namespace motion {
  token fast = 120ms
  public transition hover {
    duration: 150ms
  }
}
"#,
        "ns.pc",
    )
    .unwrap();

    let agent_b = parse_document(
        r#"
target html
public namespace motion {
  token slow = 480ms
  public style easeOut {
    transition: all 240ms
  }
}
"#,
        "ns.pc",
    )
    .unwrap();

    let res = merge_pc_documents(&base, &agent_a, &agent_b);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got {:?}", res.conflicts);
    let out = assert_valid_pc(&res.merged, "scenario_17");
    assert!(out.contains("token fast = 120ms"), "{out}");
    assert!(out.contains("token slow = 480ms"), "{out}");
    assert!(out.contains("transition hover"), "{out}");
    assert!(out.contains("style easeOut"), "{out}");
}

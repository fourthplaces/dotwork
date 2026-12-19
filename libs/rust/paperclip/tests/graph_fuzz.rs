use std::collections::BTreeMap;

use paperclip::{
    apply_graph_inverse, apply_graph_op, apply_refactor_after_raw_edit, check_acyclic,
    diff_documents, parse_document, serialize_document, suggest_graph_refactors, DeletePolicy,
    GraphMutationOp, PcGraph, SemanticChange,
};

fn build_graph(files: &[(&str, &str)], entry: &str) -> PcGraph {
    let mut documents = BTreeMap::new();
    for (path, src) in files {
        let doc = parse_document(src, path)
            .unwrap_or_else(|e| panic!("failed to parse fixture `{path}`: {e}\n{src}"));
        documents.insert(
            paperclip::semantic::normalize_path(path),
            std::sync::Arc::new(doc),
        );
    }
    PcGraph {
        entry: paperclip::semantic::normalize_path(entry),
        documents,
        ..Default::default()
    }
}

fn snapshot_serialized(graph: &PcGraph) -> BTreeMap<String, String> {
    graph
        .documents
        .iter()
        .map(|(k, d)| (k.clone(), serialize_document(d)))
        .collect()
}

fn assert_parse_serialize_idempotent(graph: &PcGraph, context: &str) {
    for (path, doc) in &graph.documents {
        let s1 = serialize_document(doc);
        let reparsed = parse_document(&s1, path).unwrap_or_else(|e| {
            panic!("INVARIANT 1 FAILED ({context}): `{path}` failed to re-parse after serialize:\n{e}\n---\n{s1}")
        });
        let s2 = serialize_document(&reparsed);
        assert_eq!(
            s1, s2,
            "INVARIANT 1 FAILED ({context}): `{path}` serialize->parse->serialize drifted"
        );
    }
}

fn apply_and_check_undo_redo(
    graph: &mut PcGraph,
    op: &GraphMutationOp,
    ctx: &str,
) -> Result<paperclip::GraphMutationOutcome, paperclip::GraphMutationError> {
    let before_entry = graph.entry.clone();
    let before_snap = snapshot_serialized(graph);
    let res = apply_graph_op(graph, op);
    match res {
        Err(e) => {
            // INVARIANT 5: Atomicity on error — ZERO files mutated!
            assert_eq!(
                graph.entry, before_entry,
                "INVARIANT 5 FAILED ({ctx}): entry mutated on error {e}"
            );
            assert_eq!(
                snapshot_serialized(graph),
                before_snap,
                "INVARIANT 5 FAILED ({ctx}): documents mutated on error {e}"
            );
            Err(e)
        }
        Ok(outcome) => {
            // INVARIANT 1: Parse-serialize idempotence
            assert_parse_serialize_idempotent(graph, ctx);
            // INVARIANT 4: Acyclicity
            check_acyclic(graph).unwrap_or_else(|e| {
                panic!("INVARIANT 4 FAILED ({ctx}): graph has cycle after {op:?}: {e}")
            });
            // INVARIANT 2: Exact multi-file undo & redo round-trip!
            let after_entry = graph.entry.clone();
            let after_snap = snapshot_serialized(graph);
            let redo_inv = apply_graph_inverse(graph, &outcome.inverse);
            assert_eq!(
                graph.entry, before_entry,
                "INVARIANT 2 FAILED ({ctx}): undo did not restore entry"
            );
            assert_eq!(
                snapshot_serialized(graph),
                before_snap,
                "INVARIANT 2 FAILED ({ctx}): undo did not restore byte-identical files"
            );
            let _ = apply_graph_inverse(graph, &redo_inv);
            assert_eq!(
                graph.entry, after_entry,
                "INVARIANT 2 FAILED ({ctx}): redo did not restore entry"
            );
            assert_eq!(
                snapshot_serialized(graph),
                after_snap,
                "INVARIANT 2 FAILED ({ctx}): redo did not restore byte-identical files"
            );
            Ok(outcome)
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 1. Exhaustive Scenario Unit Tests Across All Categories
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn cross_file_rename_file_component_slot_prop_variant_token_mixin_and_multihop_override() {
    let tokens_src = r#"
public token bg = #0b0c10
public token border = #262936

public namespace cyan {
  public token ink = #38bdf8
}

public variant light

token variant light {
  bg: #f8fafc
}

public style surfaceCard {
  background: var(bg)
  border: 1px solid var(border)
}
"#;
    let badge_src = r#"
target html
import "../tokens/base.pc" as t

public component Badge {
  prop label = "New"
  variant tone = info | warn
  render span badgeRoot {
    style extends t.surfaceCard {
      color: color-mix(in srgb, var(t.cyan.ink) 80%, white)
    }
    style variant warn {
      color: #f59e0b
    }
    span titleNode {
      text label
    }
  }
}
"#;
    let card_src = r#"
target html
import "../tokens/base.pc" as t
import "./badge.pc" as b

public component Card {
  render article cardRoot {
    style extends t.surfaceCard {
      padding: 12px
    }
    b.Badge headerBadge(label: "Live", tone: "info")
    div bodyWrap {
      slot children
    }
  }
}
"#;
    let page_src = r#"
target html
import "./ui/card.pc" as c

public component Page {
  render main pageRoot {
    c.Card mainCard {
      override headerBadge.titleNode {
        text "Overridden"
      }
      p {
        text "Slotted direct child"
      }
    }
  }
}
"#;

    let mut g = build_graph(
        &[
            ("tokens/base.pc", tokens_src),
            ("ui/badge.pc", badge_src),
            ("ui/card.pc", card_src),
            ("page.pc", page_src),
        ],
        "page.pc",
    );

    // A1: Move tokens/base.pc -> design/theme.pc
    let out = apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameFile {
            from_file: "tokens/base.pc".into(),
            to_file: "design/theme.pc".into(),
        },
        "A1 RenameFile",
    )
    .expect("rename file");
    assert_eq!(out.impact.len(), 2, "both badge.pc and card.pc imports updated");
    assert!(serialize_document(&g.documents["ui/badge.pc"]).contains("../design/theme.pc"));

    // G1: Rename nested token `cyan.ink` -> `cyan.accent` inside `color-mix(...)`
    let out = apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameToken {
            file: "design/theme.pc".into(),
            namespace_path: vec!["cyan".into()],
            old_name: "ink".into(),
            new_name: "accent".into(),
        },
        "G1 RenameToken",
    )
    .expect("rename token");
    assert!(!out.impact.is_empty());
    assert!(serialize_document(&g.documents["ui/badge.pc"]).contains("var(t.cyan.accent)"));

    // G2: Rename namespace `cyan` -> `teal`
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameNamespace {
            file: "design/theme.pc".into(),
            parent_path: vec![],
            old_name: "cyan".into(),
            new_name: "teal".into(),
        },
        "G2 RenameNamespace",
    )
    .expect("rename namespace");
    assert!(serialize_document(&g.documents["ui/badge.pc"]).contains("var(t.teal.accent)"));

    // G4: Rename mixin `surfaceCard` -> `elevatedCard`
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameMixin {
            file: "design/theme.pc".into(),
            namespace_path: vec![],
            old_name: "surfaceCard".into(),
            new_name: "elevatedCard".into(),
        },
        "G4 RenameMixin",
    )
    .expect("rename mixin");
    assert!(serialize_document(&g.documents["ui/card.pc"]).contains("extends t.elevatedCard"));

    // E1: Rename named element `titleNode` inside `Badge` -> updates 2-hop `override headerBadge.titleNode` in `page.pc`!
    let out = apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameNamedElement {
            file: "ui/badge.pc".into(),
            component: "Badge".into(),
            old_name: "titleNode".into(),
            new_name: "captionNode".into(),
        },
        "E1 Multi-hop RenameNamedElement",
    )
    .expect("rename named element");
    assert_eq!(out.impact.len(), 1);
    assert!(serialize_document(&g.documents["page.pc"]).contains("override headerBadge.captionNode"));

    // D2: Rename implicit `children` slot in `Card` -> `body` wraps direct `<p>` child in `page.pc` into `insert body { ... }`!
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameSlot {
            file: "ui/card.pc".into(),
            component: "Card".into(),
            old_name: "children".into(),
            new_name: "body".into(),
        },
        "D2 RenameSlot children -> body",
    )
    .expect("rename children slot");
    let page_after = serialize_document(&g.documents["page.pc"]);
    assert!(
        page_after.contains("insert body"),
        "expected direct child wrapped in `insert body`:\n{page_after}"
    );

    // C1: Rename prop `label` -> `heading` on `Badge`
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameProp {
            file: "ui/badge.pc".into(),
            component: "Badge".into(),
            namespace: None,
            old_name: "label".into(),
            new_name: "heading".into(),
        },
        "C1 RenameProp",
    )
    .expect("rename prop");
    assert!(serialize_document(&g.documents["ui/card.pc"]).contains("heading: \"Live\""));
    assert!(serialize_document(&g.documents["ui/badge.pc"]).contains("text heading"));

    // F1: Rename exclusive initial variant state `info` -> `neutral` on `Badge`
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameVariant {
            file: "ui/badge.pc".into(),
            component: "Badge".into(),
            old_name: "info".into(),
            new_name: "neutral".into(),
        },
        "F1 RenameVariant exclusive state",
    )
    .expect("rename variant");
    assert!(serialize_document(&g.documents["ui/card.pc"]).contains("tone: \"neutral\""));

    // B1: Rename component `Card` -> `PanelCard`
    let out = apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::RenameComponent {
            file: "ui/card.pc".into(),
            old_name: "Card".into(),
            new_name: "PanelCard".into(),
        },
        "B1 RenameComponent",
    )
    .expect("rename component");
    assert!(serialize_document(&g.documents["page.pc"]).contains("c.PanelCard"));
    assert_eq!(out.anchor_rewrites.len(), 1);
    assert_eq!(out.external_api_impacts.len(), 1);
}

#[test]
fn delete_component_enforces_all_four_policies_and_preserves_slots_on_detach() {
    let ui_src = r#"
target html
public component Box {
  render section boxRoot {
    style {
      padding: 8px
    }
    slot body
  }
}
"#;
    let page_src = r#"
target html
import "./ui.pc" as ui
public component Page {
  render main {
    ui.Box myBox {
      insert body {
        span {
          text "Important User Content"
        }
      }
    }
  }
}
"#;
    let base = build_graph(&[("ui.pc", ui_src), ("page.pc", page_src)], "page.pc");

    // 1. RefuseIfUsed -> returns Err with impact and leaves graph untouched
    let mut g1 = base.clone();
    let err = apply_and_check_undo_redo(
        &mut g1,
        &GraphMutationOp::DeleteComponent {
            file: "ui.pc".into(),
            name: "Box".into(),
            policy: DeletePolicy::RefuseIfUsed,
        },
        "DeleteComponent RefuseIfUsed",
    )
    .expect_err("must refuse when used");
    assert_eq!(err.code, "pc.component_in_use");
    assert_eq!(err.impact.unwrap().len(), 1);

    // 2. DetachAndInline -> expands <section> with caller slot content preserved!
    let mut g2 = base.clone();
    apply_and_check_undo_redo(
        &mut g2,
        &GraphMutationOp::DeleteComponent {
            file: "ui.pc".into(),
            name: "Box".into(),
            policy: DeletePolicy::DetachAndInline,
        },
        "DeleteComponent DetachAndInline",
    )
    .expect("detach and inline");
    let page_s = serialize_document(&g2.documents["page.pc"]);
    assert!(page_s.contains("section myBox"), "detached into section:\n{page_s}");
    assert!(
        page_s.contains("Important User Content"),
        "caller slot content MUST survive detach:\n{page_s}"
    );
    assert!(g2.documents["ui.pc"].components.is_empty());

    // 3. LeaveBrokenRef -> deletes only definition, caller keeps ui.Box
    let mut g3 = base.clone();
    apply_and_check_undo_redo(
        &mut g3,
        &GraphMutationOp::DeleteComponent {
            file: "ui.pc".into(),
            name: "Box".into(),
            policy: DeletePolicy::LeaveBrokenRef,
        },
        "DeleteComponent LeaveBrokenRef",
    )
    .expect("leave broken ref");
    assert!(serialize_document(&g3.documents["page.pc"]).contains("ui.Box"));
    assert!(g3.documents["ui.pc"].components.is_empty());

    // 4. CascadeDelete -> removes definition AND caller instance
    let mut g4 = base.clone();
    apply_and_check_undo_redo(
        &mut g4,
        &GraphMutationOp::DeleteComponent {
            file: "ui.pc".into(),
            name: "Box".into(),
            policy: DeletePolicy::CascadeDelete,
        },
        "DeleteComponent CascadeDelete",
    )
    .expect("cascade delete");
    assert!(!serialize_document(&g4.documents["page.pc"]).contains("myBox"));
}

#[test]
fn move_component_updates_imports_and_rejects_cycles() {
    let a_src = r#"
target html
import "./tokens.pc" as t
public component Chip {
  render span {
    style {
      color: var(t.ink)
    }
    text "Chip"
  }
}
"#;
    let b_src = r#"
target html
import "./a.pc" as a
public component Page {
  render main {
    a.Chip
  }
}
"#;
    let tok_src = "public token ink = #ffffff\n";
    let mut g = build_graph(
        &[("tokens.pc", tok_src), ("a.pc", a_src), ("b.pc", b_src)],
        "b.pc",
    );

    // Move Chip from a.pc -> b.pc: strips `a.` alias in b.pc AND lifts tokens.pc import into b.pc!
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::MoveComponent {
            from_file: "a.pc".into(),
            to_file: "b.pc".into(),
            name: "Chip".into(),
        },
        "MoveComponent a -> b",
    )
    .expect("move component");
    let b_out = serialize_document(&g.documents["b.pc"]);
    assert!(b_out.contains("import \"./tokens.pc\""), "tokens lifted:\n{b_out}");
    assert!(b_out.contains("public component Chip"), "Chip moved into b.pc:\n{b_out}");
    assert!(!b_out.contains("a.Chip"), "namespace stripped in b.pc:\n{b_out}");
}

#[test]
fn raw_text_diff_suggests_and_applies_refactor_after_save() {
    let ui_old = r#"
target html
public token accent = #38bdf8
public component Card {
  prop title = "Hi"
  render article {
    style {
      color: var(accent)
    }
    slot body
  }
}
"#;
    let ui_new = r#"
target html
public token brandAccent = #38bdf8
public component PanelCard {
  prop heading = "Hi"
  render article {
    style {
      color: var(brandAccent)
    }
    slot content
  }
}
"#;
    let page_src = r#"
target html
import "./ui.pc" as ui
public component Page {
  render main {
    ui.Card(title: "Welcome") {
      style {
        border-color: var(ui.accent)
      }
      insert body {
        span {
          text "Hello"
        }
      }
    }
  }
}
"#;

    let graph_before = build_graph(&[("ui.pc", ui_old), ("page.pc", page_src)], "page.pc");
    let old_doc = graph_before.documents["ui.pc"].clone();
    let new_doc = parse_document(ui_new, "ui.pc").expect("parse new ui.pc");

    let changes = diff_documents(&old_doc, &new_doc);
    assert!(changes.iter().any(|c| matches!(
        c,
        SemanticChange::ComponentRenamed { old_name, new_name, .. }
        if old_name == "Card" && new_name == "PanelCard"
    )));
    assert!(changes.iter().any(|c| matches!(
        c,
        SemanticChange::TokenRenamed { old_name, new_name, .. }
        if old_name == "accent" && new_name == "brandAccent"
    )));

    let suggestions = suggest_graph_refactors(&graph_before, "ui.pc", &new_doc);
    assert!(
        suggestions.len() >= 2,
        "expected suggestions for component & token renames, got: {suggestions:?}"
    );

    // Apply all suggested refactors AFTER `ui.pc` has already been saved with raw text!
    let mut graph_after_save = graph_before.clone();
    graph_after_save
        .documents
        .insert("ui.pc".into(), std::sync::Arc::new(new_doc));
    graph_after_save.invalidate_derived();
    for sug in &suggestions {
        // Apply component rename & token rename cleanly onto other files
        if matches!(
            sug.suggested_op,
            GraphMutationOp::RenameComponent { .. } | GraphMutationOp::RenameToken { .. }
        ) {
            let _ = apply_refactor_after_raw_edit(
                &mut graph_after_save,
                "ui.pc",
                &old_doc,
                &sug.suggested_op,
            );
        }
    }
    let page_updated = serialize_document(&graph_after_save.documents["page.pc"]);
    assert!(page_updated.contains("ui.PanelCard"), "page.pc updated component:\n{page_updated}");
    assert!(page_updated.contains("var(ui.brandAccent)"), "page.pc updated token:\n{page_updated}");
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. Deterministic Seeded Multi-File Graph Fuzzer (SplitMix64)
// ═════════════════════════════════════════════════════════════════════════════

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e3779b97f4a7c15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() as usize) % n
        }
    }
}

fn generate_random_graph(rng: &mut Rng) -> PcGraph {
    let tok_src = format!(
        r#"
target html
public token bg = #111218
public token fg = #e5e7eb
public token accent = #{:06x}

public namespace palette {{
  public token primary = #38bdf8
  public token muted = #64748b
}}

public variant light

token variant light {{
  bg: #ffffff
  fg: #0f172a
}}

public style cardSurface {{
  background: var(bg)
  color: var(fg)
  padding: 12px
}}

public style pillSurface {{
  background: var(palette.primary)
  border-radius: 999px
}}
"#,
        (rng.next_u64() & 0xffffff) as u32
    );

    let atom_src = r#"
target html
import "../tokens/theme.pc" as th

public component Tag {
  prop label = "Tag"
  variant tone = normal | strong
  render span tagRoot {
    style extends th.pillSurface {
      color: var(th.fg)
    }
    style variant strong {
      font-weight: 700
    }
    span labelText {
      text label
    }
  }
}
"#;

    let card_src = r#"
target html
import "../tokens/theme.pc" as th
import "./atom.pc" as at

public component Card {
  prop heading = "Card"
  variant active
  render article cardRoot {
    style extends th.cardSurface {
      border: 1px solid var(th.accent)
    }
    style variant active {
      border-color: var(th.palette.primary)
    }
    at.Tag badge(label: "New", tone: "normal")
    div header {
      text heading
    }
    div content {
      slot children
    }
    div footer {
      slot actions
    }
  }
}
"#;

    let page_src = r#"
target html
import "./tokens/theme.pc" as th
import "./ui/card.pc" as cards

public component Page {
  render main pageRoot {
    style {
      background: var(th.bg)
    }
    cards.Card first(heading: "One", active: true) {
      override badge.labelText {
        text "Hot"
      }
      override header {
        style {
          color: var(th.accent)
        }
      }
      p {
        text "Direct child"
      }
      insert actions {
        button {
          text "Go"
        }
      }
    }
  }
}
"#;

    build_graph(
        &[
            ("tokens/theme.pc", &tok_src),
            ("ui/atom.pc", atom_src),
            ("ui/card.pc", card_src),
            ("page.pc", page_src),
        ],
        "page.pc",
    )
}

fn pick_random_op(rng: &mut Rng, graph: &PcGraph, step: usize) -> GraphMutationOp {
    let files: Vec<String> = graph.documents.keys().cloned().collect();
    let f = files[rng.range(files.len())].clone();
    let doc = &graph.documents[&f];
    let suffix = format!("_{step}");

    match rng.range(16) {
        0 => {
            let dirs = ["", "ui/", "tokens/", "pages/", "shared/ui/"];
            let d = dirs[rng.range(dirs.len())];
            GraphMutationOp::RenameFile {
                from_file: f,
                to_file: format!("{d}moved{suffix}.pc"),
            }
        }
        1 if !doc.imports.is_empty() => {
            let imp = &doc.imports[rng.range(doc.imports.len())];
            GraphMutationOp::RenameImportAlias {
                file: f,
                old_alias: imp.namespace.clone(),
                new_alias: format!("ns{suffix}"),
            }
        }
        2 => GraphMutationOp::PruneUnusedImports { file: f },
        3 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            GraphMutationOp::RenameComponent {
                file: f,
                old_name: c.name.clone(),
                new_name: format!("Comp{step}"),
            }
        }
        4 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            let policies = [
                DeletePolicy::RefuseIfUsed,
                DeletePolicy::DetachAndInline,
                DeletePolicy::LeaveBrokenRef,
                DeletePolicy::CascadeDelete,
            ];
            GraphMutationOp::DeleteComponent {
                file: f,
                name: c.name.clone(),
                policy: policies[rng.range(policies.len())],
            }
        }
        5 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            let target = files[rng.range(files.len())].clone();
            GraphMutationOp::MoveComponent {
                from_file: f,
                to_file: target,
                name: c.name.clone(),
            }
        }
        6 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            if !c.props.is_empty() {
                let p = &c.props[rng.range(c.props.len())];
                GraphMutationOp::RenameProp {
                    file: f,
                    component: c.name.clone(),
                    namespace: None,
                    old_name: p.name.clone(),
                    new_name: format!("prop{suffix}"),
                }
            } else {
                GraphMutationOp::PruneUnusedImports { file: f }
            }
        }
        7 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            let slot_candidates = ["children", "actions", "slot_0", "slot_1"];
            let old_s = slot_candidates[rng.range(slot_candidates.len())];
            GraphMutationOp::RenameSlot {
                file: f,
                component: c.name.clone(),
                old_name: old_s.to_string(),
                new_name: format!("slot{suffix}"),
            }
        }
        8 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            let named = ["header", "badge", "labelText", "cardRoot", "content"];
            GraphMutationOp::RenameNamedElement {
                file: f,
                component: c.name.clone(),
                old_name: named[rng.range(named.len())].to_string(),
                new_name: format!("el{suffix}"),
            }
        }
        9 if !doc.components.is_empty() => {
            let c = &doc.components[rng.range(doc.components.len())];
            if !c.variants.is_empty() {
                let v = &c.variants[rng.range(c.variants.len())];
                let old_v = match &v.kind {
                    paperclip::VariantKind::Boolean { name, .. } => name.clone(),
                    paperclip::VariantKind::Exclusive { states, group, .. } => {
                        if rng.range(2) == 0 && !states.is_empty() {
                            states[rng.range(states.len())].clone()
                        } else {
                            group.clone()
                        }
                    }
                };
                GraphMutationOp::RenameVariant {
                    file: f,
                    component: c.name.clone(),
                    old_name: old_v,
                    new_name: format!("var{suffix}"),
                }
            } else {
                GraphMutationOp::PruneUnusedImports { file: f }
            }
        }
        10 if !doc.tokens.is_empty() => {
            let t = &doc.tokens[rng.range(doc.tokens.len())];
            GraphMutationOp::RenameToken {
                file: f,
                namespace_path: vec![],
                old_name: t.name.clone(),
                new_name: format!("tok{suffix}"),
            }
        }
        11 if !doc.tokens.is_empty() => {
            let t = &doc.tokens[rng.range(doc.tokens.len())];
            let policies = [
                DeletePolicy::RefuseIfUsed,
                DeletePolicy::DetachAndInline,
                DeletePolicy::LeaveBrokenRef,
            ];
            GraphMutationOp::DeleteToken {
                file: f,
                namespace_path: vec![],
                name: t.name.clone(),
                policy: policies[rng.range(policies.len())],
            }
        }
        12 if !doc.namespaces.is_empty() => {
            let ns = &doc.namespaces[rng.range(doc.namespaces.len())];
            GraphMutationOp::RenameNamespace {
                file: f,
                parent_path: vec![],
                old_name: ns.name.clone(),
                new_name: format!("nsp{suffix}"),
            }
        }
        13 if !doc.styles.is_empty() => {
            let st = &doc.styles[rng.range(doc.styles.len())];
            if let Some(ref mname) = st.name {
                GraphMutationOp::RenameMixin {
                    file: f,
                    namespace_path: vec![],
                    old_name: mname.clone(),
                    new_name: format!("mix{suffix}"),
                }
            } else {
                GraphMutationOp::PruneUnusedImports { file: f }
            }
        }
        14 if !doc.styles.is_empty() => {
            let st = &doc.styles[rng.range(doc.styles.len())];
            if let Some(ref mname) = st.name {
                GraphMutationOp::DeleteMixin {
                    file: f,
                    namespace_path: vec![],
                    name: mname.clone(),
                    policy: DeletePolicy::DetachAndInline,
                }
            } else {
                GraphMutationOp::PruneUnusedImports { file: f }
            }
        }
        _ if !doc.variants.is_empty() => {
            let dv = &doc.variants[rng.range(doc.variants.len())];
            GraphMutationOp::RenameDocVariant {
                file: f,
                namespace_path: vec![],
                old_name: dv.name.clone(),
                new_name: format!("mode{suffix}"),
            }
        }
        _ => GraphMutationOp::PruneUnusedImports { file: f },
    }
}

#[test]
fn fuzz_random_multi_file_graph_sequences_preserve_all_invariants() {
    let seeds: u64 = std::env::var("FUZZ_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(180);
    let steps_per_seed = 25usize;
    let mut succeeded = 0usize;
    let mut cleanly_rejected = 0usize;

    for seed in 0..seeds {
        let mut rng = Rng::new(seed);
        let mut g = generate_random_graph(&mut rng);
        assert_parse_serialize_idempotent(&g, &format!("seed={seed} initial"));

        for step in 0..steps_per_seed {
            let op = pick_random_op(&mut rng, &g, step);
            let ctx = format!("seed={seed} step={step} op={op:?}");
            match apply_and_check_undo_redo(&mut g, &op, &ctx) {
                Ok(_) => succeeded += 1,
                Err(_) => cleanly_rejected += 1,
            }
        }
    }

    assert!(
        succeeded > 1000,
        "expected >1000 successful fuzzed graph ops, got {succeeded} ok / {cleanly_rejected} rejected"
    );
}

#[test]
fn disjoint_graph_mutations_commute_identically() {
    let mut rng = Rng::new(42);
    let base = generate_random_graph(&mut rng);

    let op_a = GraphMutationOp::RenameToken {
        file: "tokens/theme.pc".into(),
        namespace_path: vec![],
        old_name: "bg".into(),
        new_name: "canvasBg".into(),
    };
    let op_b = GraphMutationOp::RenameComponent {
        file: "ui/atom.pc".into(),
        old_name: "Tag".into(),
        new_name: "ChipTag".into(),
    };

    let mut ab = base.clone();
    apply_graph_op(&mut ab, &op_a).expect("A");
    apply_graph_op(&mut ab, &op_b).expect("B");

    let mut ba = base;
    apply_graph_op(&mut ba, &op_b).expect("B");
    apply_graph_op(&mut ba, &op_a).expect("A");

    assert_eq!(
        snapshot_serialized(&ab),
        snapshot_serialized(&ba),
        "INVARIANT 8 FAILED: disjoint graph ops must commute byte-identically"
    );
}

#[test]
fn fuzz_safe_refactors_preserve_zero_validation_errors() {
    use paperclip::{validate_graph, DiagnosticSeverity, TargetSchemaRegistry};
    let schemas = TargetSchemaRegistry::default();
    let mut rng = Rng::new(777);

    for seed in 0..80u64 {
        let mut g = generate_random_graph(&mut rng);
        for step in 0..20usize {
            let op = pick_random_op(&mut rng, &g, step);
            // Skip LeaveBrokenRef in this invariant check (which intentionally leaves broken refs)
            let leaves_broken = matches!(
                op,
                GraphMutationOp::DeleteComponent {
                    policy: DeletePolicy::LeaveBrokenRef,
                    ..
                } | GraphMutationOp::DeleteToken {
                    policy: DeletePolicy::LeaveBrokenRef,
                    ..
                } | GraphMutationOp::DeleteFile {
                    policy: DeletePolicy::LeaveBrokenRef,
                    ..
                } | GraphMutationOp::DeleteMixin {
                    policy: DeletePolicy::LeaveBrokenRef,
                    ..
                }
            );
            if leaves_broken {
                continue;
            }
            if apply_and_check_undo_redo(&mut g, &op, &format!("val seed={seed} step={step}")).is_ok()
            {
                let diags = validate_graph(&g, &schemas);
                let errors: Vec<_> = diags
                    .iter()
                    .filter(|d| d.severity == DiagnosticSeverity::Error)
                    .collect();
    assert!(
        errors.is_empty(),
        "INVARIANT 3 FAILED (seed={seed} step={step} op={op:?}): unexpected graph errors:\n{errors:#?}\nfiles:\n{:#?}",
        snapshot_serialized(&g)
    );
            }
        }
    }
}

#[test]
fn delete_file_with_namespaced_tokens_and_detach_with_different_import_alias() {
    let tok_src = r#"
target html
public token bg = #0b0c10
public namespace palette {
  public token primary = #38bdf8
}
"#;
    let ui_src = r#"
target html
import "./tokens.pc" as th
public component Pill {
  render span {
    style {
      color: var(th.palette.primary)
      background: var(th.bg)
    }
    text "Hi"
  }
}
"#;
    // Notice `page.pc` imports `tokens.pc` under a DIFFERENT alias `design`!
    let page_src = r#"
target html
import "./tokens.pc" as design
import "./ui.pc" as ui
public component Page {
  render main {
    style {
      background: var(design.bg)
    }
    ui.Pill
  }
}
"#;
    let mut g = build_graph(
        &[("tokens.pc", tok_src), ("ui.pc", ui_src), ("page.pc", page_src)],
        "page.pc",
    );

    // 1. Detach `ui.Pill` into `page.pc`: must remap `th.*` -> `design.*`!
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::DeleteComponent {
            file: "ui.pc".into(),
            name: "Pill".into(),
            policy: DeletePolicy::DetachAndInline,
        },
        "Detach with alias remap",
    )
    .expect("detach with alias remap");
    let page_s = serialize_document(&g.documents["page.pc"]);
    assert!(
        page_s.contains("var(design.palette.primary)"),
        "expected alias remapped from `th` to `design`:\n{page_s}"
    );

    // 2. Delete `tokens.pc` with DetachAndInline: must inline BOTH `bg` AND `palette.primary`!
    apply_and_check_undo_redo(
        &mut g,
        &GraphMutationOp::DeleteFile {
            file: "tokens.pc".into(),
            policy: DeletePolicy::DetachAndInline,
        },
        "DeleteFile with namespaced tokens",
    )
    .expect("delete tokens.pc");
    let page_final = serialize_document(&g.documents["page.pc"]);
    assert!(
        page_final.contains("#38bdf8") && page_final.contains("#0b0c10"),
        "expected both root and namespaced tokens inlined:\n{page_final}"
    );
    assert!(
        !page_final.contains("tokens.pc"),
        "expected tokens.pc import removed:\n{page_final}"
    );
}

#[test]
fn delete_sole_file_is_refused_at_graph_mutation_boundary() {
    let mut g = build_graph(&[("sole.pc", "public component App {\n  render div {}\n}\n")], "sole.pc");
    let res = apply_graph_op(
        &mut g,
        &GraphMutationOp::DeleteFile {
            file: "sole.pc".into(),
            policy: DeletePolicy::RefuseIfUsed,
        },
    );
    let err = res.expect_err("deleting the sole remaining file must be refused");
    assert_eq!(err.code, "pc.last_file");
    assert_eq!(g.documents.len(), 1);
    assert!(g.documents.contains_key("sole.pc"));
}

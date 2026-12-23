//! Live Multiplayer Lens-to-Reconciler Gauntlet (`M9`, `M13`, `M14`).
//! Proves that external HTML+Tailwind Lens edits (`diff_html_lens_to_ops`) plug directly into
//! `dotwork-server`'s `SessionReconciler` (FieldLocks, drag FieldLeases with DeferOnLease,
//! stale `base_rev` commutative auto-merge, and 3-actor per-actor Cmd+Z selective Undo) AND
//! that `GraphHistoryStore::prepare_composition` cleanly merges parallel Takes touching disjoint
//! elements inside the SAME component!

use dotwork_server::history_engine::{
    prepare_composition, BeatKind, CommitCompatibility, CommitScope, DraftPick, GraphHistoryStore,
    MAIN_REF,
};
use dotwork_server::reconciler::{
    Actor, ConflictPolicy, ReconcileDecision, SessionReconciler, StateOp,
};
use dotwork_server::workspace_store::{DocOp, ProjectMetaState, RetentionPolicy, WorkspaceTransaction};
use paperclip::{
    apply_mutation, apply_mutation_with_inverse, parse_document, serialize_document, ChildNode,
    ElementNode, Expr, MutationOp,
};
use paperclip_html::{
    diff_html_lens_to_ops_for_path, project_pc_to_html_lens_for_path, ImportOptions,
};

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

fn pc_tx(author: &str, by: &str, label: &str, path: &str, content: String) -> WorkspaceTransaction {
    let mut tx = WorkspaceTransaction::new(author, by, label);
    tx.ops.push(DocOp::PutText {
        path: path.into(),
        content,
        media_type: Some("text/x-paperclip".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    tx
}

const MULTI_COMP_PC: &str = r##"target html

public component HeroCard {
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
        color: #f8fafc
      }
      text "Hello"
    }
    button cta(type: "button") {
      style {
        padding: 12px 20px
        background: #334155
        color: #ffffff
      }
      text "Go"
    }
  }
}

public component PricingCard {
  render div card {
    style {
      padding: 20px
      background: #1e293b
    }
    span price {
      text "$29"
    }
  }
}
"##;

#[test]
fn m9_m14_lens_ops_plug_into_session_reconciler_locks_leases_stale_merge_and_per_actor_undo() {
    let base_doc = parse_document(MULTI_COMP_PC, "screens.pc").unwrap();
    let root_id = base_doc.components[0].render.as_ref().unwrap().id.clone();
    let title_id =
        find_el_id_by_name(base_doc.components[0].render.as_ref().unwrap(), "title").unwrap();

    let maya = Actor::from_origin("human:maya");
    let claude = Actor::from_origin("agent:claude");
    let alex = Actor::from_origin("human:alex");
    let mut rec = SessionReconciler::new();

    // Claude projects HTML Lens from Rev 1 using the real workspace path `"screens.pc"`
    let proj_v1 = project_pc_to_html_lens_for_path(MULTI_COMP_PC, "screens.pc", Some("HeroCard")).unwrap();

    // Rev 1: Maya styles & locks `title.color`
    let op_maya_title = StateOp::Pc {
        path: "screens.pc".into(),
        op: MutationOp::SetElementStyleDecl {
            element_id: title_id,
            variant_combo: vec![],
            property: "color".into(),
            value: Expr::HexColor("#38bdf8".into()),
        },
    };
    rec.set_lock(op_maya_title.field_path(), Some(maya.id.clone()));
    rec.record_committed(
        1,
        1000,
        maya.clone(),
        "Maya styles title",
        vec![op_maya_title],
        vec![],
        None,
    );

    // Maya holds a live drag lease on `root.padding`
    let op_pad_lock_path = StateOp::Pc {
        path: "screens.pc".into(),
        op: MutationOp::SetElementStyleDecl {
            element_id: root_id.clone(),
            variant_combo: vec![],
            property: "padding".into(),
            value: px(36.0),
        },
    }
    .field_path();
    let lease = rec
        .acquire_lease(maya.id.clone(), op_pad_lock_path, 5000, 1100)
        .expect("maya acquires drag lease");

    // 9A: Claude edits Maya's LOCKED title color via HTML Lens -> diff_html_lens_to_ops -> BLOCKED!
    let claude_locked_html = proj_v1.html.replace("text-[#f8fafc]", "text-[#ef4444]");
    let locked_ops = diff_html_lens_to_ops_for_path(
        MULTI_COMP_PC,
        "screens.pc",
        &claude_locked_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();
    assert!(!locked_ops.used_component_fallback);
    let locked_state_ops: Vec<StateOp> = locked_ops
        .ops
        .into_iter()
        .map(|op| StateOp::Pc {
            path: "screens.pc".into(),
            op,
        })
        .collect();
    let dec_locked = rec.prepare_batch(
        &claude,
        "Claude Lens locked title",
        Some(1),
        1,
        &locked_state_ops,
        ConflictPolicy::RejectOnConflict,
        1200,
    );
    assert!(
        matches!(dec_locked, ReconcileDecision::Blocked { .. }),
        "Lens edit to locked title must be blocked: {dec_locked:?}"
    );

    // 9B: Claude edits Maya's LEASED root padding via HTML Lens -> DEFERRED & FLUSHED on release!
    let claude_leased_html = proj_v1.html.replace("p-[24px]", "p-[40px]");
    let leased_ops = diff_html_lens_to_ops_for_path(
        MULTI_COMP_PC,
        "screens.pc",
        &claude_leased_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();
    assert!(!leased_ops.used_component_fallback);
    let leased_state_ops: Vec<StateOp> = leased_ops
        .ops
        .into_iter()
        .map(|op| StateOp::Pc {
            path: "screens.pc".into(),
            op,
        })
        .collect();
    let dec_leased = rec.prepare_batch(
        &claude,
        "Claude Lens leased padding",
        Some(1),
        1,
        &leased_state_ops,
        ConflictPolicy::DeferOnLease,
        1250,
    );
    assert!(
        matches!(dec_leased, ReconcileDecision::Deferred { .. }),
        "Lens edit to leased padding must defer: {dec_leased:?}"
    );
    let (_, flushed) = rec.release_lease(&lease.id).unwrap();
    assert_eq!(flushed.len(), 1);

    // 9C: Maya commits rev 2 (`root.gap: 24px`) while Claude edits `cta.background` in STALE Lens V1
    let op_maya_gap = StateOp::Pc {
        path: "screens.pc".into(),
        op: MutationOp::SetElementStyleDecl {
            element_id: root_id.clone(),
            variant_combo: vec![],
            property: "gap".into(),
            value: px(24.0),
        },
    };
    rec.record_committed(
        2,
        1300,
        maya.clone(),
        "Maya adjusts gap",
        vec![op_maya_gap],
        vec![],
        None,
    );
    let claude_cta_html = proj_v1.html.replace("bg-[#334155]", "bg-[#6366f1]");
    let cta_ops = diff_html_lens_to_ops_for_path(
        MULTI_COMP_PC,
        "screens.pc",
        &claude_cta_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();
    assert!(!cta_ops.used_component_fallback);
    let cta_state_ops: Vec<StateOp> = cta_ops
        .ops
        .iter()
        .cloned()
        .map(|op| StateOp::Pc {
            path: "screens.pc".into(),
            op,
        })
        .collect();
    let dec_stale = rec.prepare_batch(
        &claude,
        "Claude Lens CTA from stale base_rev=1",
        Some(1),
        2,
        &cta_state_ops,
        ConflictPolicy::RejectOnConflict,
        1400,
    );
    assert!(
        matches!(
            dec_stale,
            ReconcileDecision::Apply {
                merged_over_revs: 1,
                ..
            }
        ),
        "Stale Lens CTA edit MUST commutatively auto-merge over rev 2: {dec_stale:?}"
    );

    // M14: 3-Actor Interleaved Selective Undo (Maya Studio + Claude HTML Lens + Alex Studio on SAME root!)
    let mut live_doc = base_doc;
    let op_maya_pad = MutationOp::SetElementStyleDecl {
        element_id: root_id.clone(),
        variant_combo: vec![],
        property: "padding".into(),
        value: px(32.0),
    };
    let inv_maya = apply_mutation_with_inverse(&mut live_doc, &op_maya_pad).unwrap();

    // Claude edits root background via HTML Lens!
    let claude_root_bg_html = proj_v1.html.replace("bg-[#0f172a]", "bg-[#6366f1]");
    let claude_bg_ops = diff_html_lens_to_ops_for_path(
        MULTI_COMP_PC,
        "screens.pc",
        &claude_root_bg_html,
        Some("HeroCard"),
        &ImportOptions::default(),
    )
    .unwrap();
    assert_eq!(claude_bg_ops.ops.len(), 1);
    let _inv_claude = apply_mutation_with_inverse(&mut live_doc, &claude_bg_ops.ops[0]).unwrap();

    // Alex changes borderRadius via Studio!
    let op_alex_rad = MutationOp::SetElementStyleDecl {
        element_id: root_id,
        variant_combo: vec![],
        property: "borderRadius".into(),
        value: px(28.0),
    };
    let _inv_alex = apply_mutation_with_inverse(&mut live_doc, &op_alex_rad).unwrap();
    let _ = alex;

    // Maya hits Cmd+Z -> ONLY Maya's padding reverts to 24px; Claude's Lens #6366f1 & Alex's 28px remain!
    assert!(apply_mutation(&mut live_doc, &inv_maya));
    let after = serialize_document(&live_doc);
    assert!(after.contains("padding: 24px"), "Maya undo failed:\n{after}");
    assert!(after.contains("#6366f1"), "Claude Lens edit lost on Maya undo:\n{after}");
    assert!(after.contains("28px"), "Alex edit lost on Maya undo:\n{after}");
}

#[test]
fn m13_multi_take_parallel_agents_compose_cleanly_even_within_same_component() {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    let base_beat = store
        .commit_tx(
            pc_tx(
                "human:maya",
                "user",
                "Initial screens.pc",
                "pc/screens.pc",
                MULTI_COMP_PC.into(),
            ),
            BeatKind::Edit,
            true,
            None,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Take A: Agent A resizes HeroCard.title
    store.create_take("take-hero-title", Some(&base_beat)).unwrap();
    let mut doc_a = parse_document(MULTI_COMP_PC, "screens.pc").unwrap();
    let title_id =
        find_el_id_by_name(doc_a.components[0].render.as_ref().unwrap(), "title").unwrap();
    apply_mutation(
        &mut doc_a,
        &MutationOp::SetElementStyleDecl {
            element_id: title_id,
            variant_combo: vec![],
            property: "fontSize".into(),
            value: px(36.0),
        },
    );
    let beat_a = store
        .commit_tx_on(
            "take-hero-title",
            pc_tx(
                "agent:a",
                "ai",
                "Resize Hero title",
                "pc/screens.pc",
                serialize_document(&doc_a),
            ),
            BeatKind::Edit,
            true,
            None,
            vec![],
            None,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Take C: Agent C recolors HeroCard.cta (SAME component, DIFFERENT element!)
    store.create_take("take-hero-cta", Some(&base_beat)).unwrap();
    let mut doc_c = parse_document(MULTI_COMP_PC, "screens.pc").unwrap();
    let cta_id = find_el_id_by_name(doc_c.components[0].render.as_ref().unwrap(), "cta").unwrap();
    apply_mutation(
        &mut doc_c,
        &MutationOp::SetElementStyleDecl {
            element_id: cta_id,
            variant_combo: vec![],
            property: "background".into(),
            value: Expr::HexColor("#6366f1".into()),
        },
    );
    let beat_c = store
        .commit_tx_on(
            "take-hero-cta",
            pc_tx(
                "agent:c",
                "ai",
                "Recolor Hero CTA",
                "pc/screens.pc",
                serialize_document(&doc_c),
            ),
            BeatKind::Edit,
            true,
            None,
            vec![],
            None,
        )
        .unwrap()
        .beat_id
        .unwrap();

    let comp_ac = prepare_composition(
        &store,
        MAIN_REF,
        &[
            DraftPick {
                beat_id: beat_a,
                scope: CommitScope::View {
                    path: "pc/screens.pc".into(),
                    include_dependencies: false,
                },
            source_ref: None,
        },
            DraftPick {
                beat_id: beat_c,
                scope: CommitScope::View {
                    path: "pc/screens.pc".into(),
                    include_dependencies: false,
                },
            source_ref: None,
        },
        ],
        &[],
        None,
    )
    .unwrap();

    assert_eq!(
        comp_ac.compatibility,
        CommitCompatibility::Clean,
        "Same-component disjoint-element parallel Takes MUST compose Clean! conflicts={:?}",
        comp_ac.composition_conflicts
    );
    assert!(comp_ac.composition_conflicts.is_empty());
}

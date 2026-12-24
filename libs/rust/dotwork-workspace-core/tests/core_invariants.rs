//! Exhaustive architectural & M35 invariant suite for `dotwork-workspace-core`.

use std::collections::{BTreeMap, BTreeSet};

use dotwork_workspace_core::machines::staged_draft_gen::{
    bfs_verify as bfs_verify_staged_draft, StagedDraftEvent, StagedDraftMachine, StagedDraftState,
};
use dotwork_workspace_core::machines::take_lifecycle_gen::{
    bfs_verify as bfs_verify_take_lifecycle, TakeLifecycleEvent, TakeLifecycleMachine,
    TakeLifecycleState,
};
use dotwork_workspace_core::{
    issue_confirm_metadata_receipt, issue_prepared_keep_receipt, issue_staged_draft_receipt,
    resolve_stale_pc_replace, verify_confirm_metadata_receipt, verify_prepared_keep_receipt,
    verify_staged_draft_receipt, Actor, BeatKind, BeatProvenance, ConfirmMetadataBasis,
    ConflictPolicy, ConflictProvenance, DocOp, EffectiveTakeIntent, FieldPath, HistoryGraph,
    HostDiskState, IncarnationId, MetaConflict, PcPathConfig, PcRelPath, PreparedKeepBasis,
    ProjectMetaState, Reconciler, StagedDraftBasis, StagedDraftRules, StalePcReplaceOutcome,
    TakeLifecycleRules, WorkspacePath, WorkspaceTx, MAIN_REF,
};

fn ws(s: &str) -> WorkspacePath {
    WorkspacePath::parse(s).expect("valid workspace path")
}

fn pc_rel(s: &str) -> PcRelPath {
    PcRelPath::from_canonical(s).expect("valid pc rel path")
}

fn put_text_tx(author: &str, label: &str, path: &str, content: &str, media: &str) -> WorkspaceTx {
    let mut tx = WorkspaceTx::new(author, label);
    tx.ops.push(DocOp::PutText {
        path: ws(path),
        content: content.to_string(),
        media_type: Some(media.to_string()),
        retention: None,
    });
    tx
}

#[test]
fn tinkertank_bfs_verify_proves_take_lifecycle_and_staged_draft_machines() {
    let take_report = bfs_verify_take_lifecycle(&TakeLifecycleRules, 12, 4096)
        .expect("takeLifecycle BFS verification must pass with zero counterexamples");
    assert!(
        !take_report.truncated,
        "takeLifecycle BFS should explore full reachable graph without truncation"
    );
    assert!(
        take_report.explored_states >= 7,
        "expected >= 7 reachable states, got {}",
        take_report.explored_states
    );
    assert!(take_report.visited_paths.contains(&"active"));
    assert!(take_report.visited_paths.contains(&"prepared"));
    assert!(take_report.visited_paths.contains(&"conflicted"));
    assert!(take_report.visited_paths.contains(&"confirming"));
    assert!(take_report.visited_paths.contains(&"keeping"));
    assert!(take_report.visited_paths.contains(&"retired"));
    assert!(take_report.visited_paths.contains(&"discarded"));

    // Exercise every TakeLifecycleEvent transition cleanly
    let (mut tm, _) = TakeLifecycleMachine::new_with_pure(&TakeLifecycleRules);
    let _ = tm
        .step_checked(
            TakeLifecycleEvent::PrepareConflicted {
                beat_id: "b1".into(),
                review_sha: "sha1".into(),
                unresolved_conflicts: 2,
            },
            &TakeLifecycleRules,
        )
        .unwrap();
    assert_eq!(tm.state, TakeLifecycleState::Conflicted);
    // Conflicted Take MUST reject BeginKeep!
    let _ = tm
        .step_checked(TakeLifecycleEvent::BeginKeep, &TakeLifecycleRules)
        .unwrap();
    assert_eq!(tm.state, TakeLifecycleState::Conflicted);
    let _ = tm
        .step_checked(TakeLifecycleEvent::BeginConfirm, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::ConfirmFailed, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::BeginConfirm, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(
            TakeLifecycleEvent::ConfirmCommitted {
                new_beat_id: "b2".into(),
                new_review_sha: "sha2".into(),
            },
            &TakeLifecycleRules,
        )
        .unwrap();
    let _ = tm
        .step_checked(
            TakeLifecycleEvent::PrepareReady {
                beat_id: "b2".into(),
                review_sha: "sha2".into(),
            },
            &TakeLifecycleRules,
        )
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::InvalidateOnEdit, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(
            TakeLifecycleEvent::PrepareReady {
                beat_id: "b3".into(),
                review_sha: "sha3".into(),
            },
            &TakeLifecycleRules,
        )
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::BeginKeep, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::KeepFailed, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(
            TakeLifecycleEvent::PrepareReady {
                beat_id: "b3".into(),
                review_sha: "sha3".into(),
            },
            &TakeLifecycleRules,
        )
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::BeginKeep, &TakeLifecycleRules)
        .unwrap();
    let _ = tm
        .step_checked(TakeLifecycleEvent::KeepCommitted, &TakeLifecycleRules)
        .unwrap();
    assert_eq!(tm.state, TakeLifecycleState::Retired);

    let (mut tm_disc, _) = TakeLifecycleMachine::new_with_pure(&TakeLifecycleRules);
    let _ = tm_disc
        .step_checked(TakeLifecycleEvent::Discard, &TakeLifecycleRules)
        .unwrap();
    assert_eq!(tm_disc.state, TakeLifecycleState::Discarded);

    // Exhaustive BFS verification of StagedDraftMachine
    let draft_report = bfs_verify_staged_draft(&StagedDraftRules, 10, 4096)
        .expect("stagedDraft BFS verification must pass with zero counterexamples");
    assert!(
        !draft_report.truncated,
        "stagedDraft BFS should explore full reachable graph without truncation"
    );
    assert!(draft_report.visited_paths.contains(&"staged"));
    assert!(draft_report.visited_paths.contains(&"verified"));
    assert!(draft_report.visited_paths.contains(&"applying"));
    assert!(draft_report.visited_paths.contains(&"committed"));
    assert!(draft_report.visited_paths.contains(&"rejected"));
    assert!(draft_report.visited_paths.contains(&"invalidated"));

    // Exercise every StagedDraftEvent transition cleanly
    let (mut dm, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
    let _ = dm
        .step_checked(StagedDraftEvent::BeginApply, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm.state, StagedDraftState::Staged);
    let _ = dm
        .step_checked(
            StagedDraftEvent::VerifyPass {
                base_rev: 2,
                incarnation_digest: "inc".into(),
            },
            &StagedDraftRules,
        )
        .unwrap();
    let _ = dm
        .step_checked(StagedDraftEvent::BeginApply, &StagedDraftRules)
        .unwrap();
    let _ = dm
        .step_checked(StagedDraftEvent::ApplyCommitted, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm.state, StagedDraftState::Committed);

    let (mut dm2, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
    let _ = dm2
        .step_checked(StagedDraftEvent::VerifyDrift, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm2.state, StagedDraftState::Invalidated);

    let (mut dm3, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
    let _ = dm3
        .step_checked(StagedDraftEvent::InvalidateOnExternalChange, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm3.state, StagedDraftState::Invalidated);

    let (mut dm4, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
    let _ = dm4
        .step_checked(StagedDraftEvent::Reject, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm4.state, StagedDraftState::Rejected);

    let (mut dm5, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
    let _ = dm5
        .step_checked(
            StagedDraftEvent::VerifyPass {
                base_rev: 3,
                incarnation_digest: "inc2".into(),
            },
            &StagedDraftRules,
        )
        .unwrap();
    let _ = dm5
        .step_checked(StagedDraftEvent::BeginApply, &StagedDraftRules)
        .unwrap();
    let _ = dm5
        .step_checked(StagedDraftEvent::ApplyFailed, &StagedDraftRules)
        .unwrap();
    assert_eq!(dm5.state, StagedDraftState::Invalidated);
}

#[test]
fn typed_pc_paths_never_misstrip_nested_pc_directories() {
    let single = PcPathConfig::SingleDir;
    let nested_ws = ws("pc/pc/card.pc");
    assert_eq!(nested_ws.to_pc_rel().unwrap().as_str(), "pc/card.pc");

    // When `pc/pc/card.pc` exists, client passing `"pc/card.pc"` resolves to `"pc/card.pc"` (not `"card.pc"`!)
    let resolved = PcRelPath::parse_client_input("pc/card.pc", &single, |p| p == &nested_ws)
        .expect("parse client input");
    assert_eq!(resolved.as_str(), "pc/card.pc");
    assert_eq!(resolved.to_workspace_path(), nested_ws);

    // When `pc/pc/card.pc` does NOT exist, client passing `"pc/card.pc"` strips workspace prefix once -> `"card.pc"`.
    let resolved_top =
        PcRelPath::parse_client_input("pc/card.pc", &single, |_| false).expect("parse top");
    assert_eq!(resolved_top.as_str(), "card.pc");
    assert_eq!(resolved_top.to_workspace_path(), ws("pc/card.pc"));
}

#[test]
fn stale_pc_replace_merges_same_incarnation_and_rejects_delete_recreate_interval() {
    let mut rec = Reconciler::new();
    let card = pc_rel("card.pc");
    let v1 = r#"public token accent #111111
public token surface #ffffff
public component Card {
  render div {
    text "v1"
  }
}
"#;
    let v2_head = r#"public token accent #222222
public token surface #ffffff
public component Card {
  render div {
    text "v1"
  }
}
"#;
    let incoming_disjoint = r#"public token accent #111111
public token surface #eeeeee
public component Card {
  render div {
    text "v1"
  }
}
"#;

    // Rev 1: initial creation (incarnation 1)
    rec.record_publication(
        1,
        100,
        Actor::from_origin("studio"),
        None,
        None,
        "init",
        vec![FieldPath::parse("pc/card.pc")],
        &[(card.clone(), Some(v1.to_string()))],
    );
    // Rev 2: concurrent disjoint edit in SAME incarnation
    rec.record_publication(
        2,
        200,
        Actor::from_origin("studio"),
        None,
        None,
        "edit accent",
        vec![FieldPath::parse("pc/card.pc")],
        &[(card.clone(), Some(v2_head.to_string()))],
    );

    // Disjoint edit based at rev 1 merges cleanly with rev 2 in same incarnation!
    let merged = resolve_stale_pc_replace(
        &rec,
        &card,
        1,
        2,
        Some(v2_head),
        incoming_disjoint,
        ConflictPolicy::RejectOnConflict,
    );
    match merged {
        StalePcReplaceOutcome::Merged {
            content,
            merged_any,
        } => {
            assert!(merged_any);
            assert!(content.contains("#222222"), "must preserve head accent edit");
            assert!(
                content.contains("#eeeeee"),
                "must preserve incoming surface edit"
            );
        }
        other => panic!("expected clean same-incarnation merge, got {other:?}"),
    }

    // Rev 3: delete card.pc (explicit tombstone!)
    rec.record_publication(
        3,
        300,
        Actor::from_origin("studio"),
        None,
        None,
        "delete card",
        vec![FieldPath::parse("pc/card.pc")],
        &[(card.clone(), None)],
    );
    // Rev 4: recreate card.pc (incarnation 2!)
    rec.record_publication(
        4,
        400,
        Actor::from_origin("studio"),
        None,
        None,
        "recreate card",
        vec![FieldPath::parse("pc/card.pc")],
        &[(card.clone(), Some(v2_head.to_string()))],
    );

    assert_ne!(
        rec.incarnations().current_incarnation(&card),
        Some(IncarnationId(1)),
        "recreation must advance incarnation ID"
    );
    assert!(
        rec.incarnations().had_absence_between(&card, 1, 4),
        "must detect intervening deletion between rev 1 and rev 4"
    );

    // Even a syntactically disjoint edit based at rev 1 MUST BE REJECTED across delete+recreate!
    let rejected = resolve_stale_pc_replace(
        &rec,
        &card,
        1,
        4,
        Some(v2_head),
        incoming_disjoint,
        ConflictPolicy::RejectOnConflict,
    );
    assert!(
        matches!(rejected, StalePcReplaceOutcome::Rejected { .. }),
        "disjoint edit across delete+recreate MUST reject, got {rejected:?}"
    );
}

#[test]
fn beat_owned_host_disk_state_survives_adjacent_keep_and_compaction_behind_memory_only() {
    let mut g = HistoryGraph::new(ProjectMetaState::default(), 100);
    let app = ws("code/app.ts");

    // Beat 2: Initial published V1 on host disk
    let mut p_v1 = BeatProvenance::default();
    p_v1.host_disk
        .insert(app.clone(), HostDiskState::published("/host/app.ts", b"v1".as_slice()));
    let b_v1 = g
        .commit_on(
            MAIN_REF,
            put_text_tx("studio", "publish v1", "code/app.ts", "v1", "text/typescript"),
            p_v1,
            BeatKind::Edit,
            200,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Beat 3: Memory-only mutation V2 (NOT published to host disk!)
    let b_mem = g
        .commit_on(
            MAIN_REF,
            put_text_tx(
                "studio",
                "mem-only v2",
                "code/app.ts",
                "v2-mem",
                "text/typescript",
            ),
            BeatProvenance::default(),
            BeatKind::Edit,
            300,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Beat 4: Adjacent Keep writes V3 to host disk and calls `record_published_host_disk_batch`
    let b_keep = g
        .commit_on(
            MAIN_REF,
            put_text_tx(
                "studio",
                "keep v3",
                "code/app.ts",
                "v3-kept",
                "text/typescript",
            ),
            BeatProvenance::default(),
            BeatKind::Edit,
            400,
        )
        .unwrap()
        .beat_id
        .unwrap();

    let mut prev_imgs = BTreeMap::new();
    prev_imgs.insert(
        app.clone(),
        HostDiskState::published("/host/app.ts", b"v1".as_slice()),
    );
    let mut written = BTreeMap::new();
    written.insert(
        app.clone(),
        HostDiskState::published("/host/app.ts", b"v3-kept".as_slice()),
    );
    g.record_published_host_disk_batch(&b_mem, &b_keep, &prev_imgs, &written);

    // M35 P1-03 invariant: `b_mem` MUST resolve as `MemoryOnly`, NEVER overwritten with `Published(V1)`!
    assert_eq!(
        g.resolve_host_disk_state(&b_mem, &app),
        Some(HostDiskState::MemoryOnly),
        "adjacent Keep must NEVER clobber prior MemoryOnly beat!"
    );
    assert_eq!(
        g.resolve_host_disk_state(&b_v1, &app),
        Some(HostDiskState::published("/host/app.ts", b"v1".as_slice()))
    );
    assert_eq!(
        g.resolve_host_disk_state(&b_keep, &app),
        Some(HostDiskState::published("/host/app.ts", b"v3-kept".as_slice()))
    );

    // M35 P1-04 invariant: Compaction behind a bookmarked `MemoryOnly` beat MUST preserve
    // exact pre-compaction HostDiskState on EVERY surviving beat!
    let mut g2 = HistoryGraph::new(ProjectMetaState::default(), 100);
    let shared = ws("code/shared.ts");
    let mut p_s1 = BeatProvenance::default();
    p_s1.host_disk.insert(
        shared.clone(),
        HostDiskState::published("/host/shared.ts", b"S1".as_slice()),
    );
    let gb1 = g2
        .commit_on(
            MAIN_REF,
            put_text_tx("studio", "pub S1", "code/shared.ts", "S1", "text/typescript"),
            p_s1,
            BeatKind::Edit,
            200,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Unprotected beat gb2 (edits unrelated file -> inherits S1 for shared.ts)
    let gb2 = g2
        .commit_on(
            MAIN_REF,
            put_text_tx("studio", "other 1", "code/a.ts", "1", "text/typescript"),
            BeatProvenance::default(),
            BeatKind::Edit,
            250,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Bookmarked MemoryOnly beat gb3 on `shared.ts`
    let mut p_mem = BeatProvenance::default();
    p_mem.host_disk.insert(shared.clone(), HostDiskState::MemoryOnly);
    let gb3 = g2
        .commit_on(
            MAIN_REF,
            put_text_tx(
                "studio",
                "mem shared",
                "code/shared.ts",
                "S-mem",
                "text/typescript",
            ),
            p_mem,
            BeatKind::Edit,
            300,
        )
        .unwrap()
        .beat_id
        .unwrap();
    g2.bookmark_beat(&gb3, true).unwrap();

    // Later beat gb4 after gb3 (edits unrelated file -> inherits S1 via non-MemoryOnly walk!)
    let mut last_id = gb3.clone();
    for i in 0..4 {
        last_id = g2
            .commit_on(
                MAIN_REF,
                put_text_tx(
                    "studio",
                    &format!("step {i}"),
                    "code/a.ts",
                    &format!("v{i}"),
                    "text/typescript",
                ),
                BeatProvenance::default(),
                BeatKind::Edit,
                400 + i * 10,
            )
            .unwrap()
            .beat_id
            .unwrap();
    }

    let pre_gb3 = g2.resolve_host_disk_state(&gb3, &shared);
    let pre_last = g2.resolve_host_disk_state(&last_id, &shared);
    assert_eq!(pre_gb3, Some(HostDiskState::MemoryOnly));
    assert_eq!(
        pre_last,
        Some(HostDiskState::published("/host/shared.ts", b"S1".as_slice()))
    );

    let pruned = g2.compact(1);
    assert!(pruned >= 1, "expected compaction to prune old beats");
    assert!(g2.get_beat(&gb1).is_none(), "gb1 should be pruned");
    assert!(g2.get_beat(&gb2).is_none(), "gb2 should be pruned");

    // Surviving bookmarked MemoryOnly beat AND downstream beat MUST match pre-compact states!
    assert_eq!(g2.resolve_host_disk_state(&gb3, &shared), pre_gb3);
    assert_eq!(
        g2.resolve_host_disk_state(&last_id, &shared),
        pre_last,
        "beat after bookmarked MemoryOnly beat MUST preserve inherited S1 across compaction!"
    );
}

#[test]
fn compaction_preserves_unresolved_conflicts_and_resolved_tombstones() {
    let mut g = HistoryGraph::new(ProjectMetaState::default(), 100);
    let root = g.live_beat_id().to_string();
    g.create_take("take/a", Some(&root)).unwrap();

    // Beat 1 on take/a records unresolved conflict
    let p1 = BeatProvenance {
        meta_conflicts: ConflictProvenance::Unresolved {
            conflicts: vec![MetaConflict {
                path: "design/meta/engine".into(),
                reason: "conflict".into(),
            }],
        },
        ..BeatProvenance::default()
    };
    let ta1 = g
        .commit_on(
            "take/a",
            put_text_tx("studio", "hydrate", "pc/a.pc", "v1", "text/x-paperclip"),
            p1,
            BeatKind::Edit,
            200,
        )
        .unwrap()
        .beat_id
        .unwrap();

    let ta2 = g
        .commit_on(
            "take/a",
            put_text_tx("studio", "edit 1", "pc/a.pc", "v2", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            300,
        )
        .unwrap()
        .beat_id
        .unwrap();
    let ta3 = g
        .commit_on(
            "take/a",
            put_text_tx("studio", "edit 2", "pc/a.pc", "v3", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            400,
        )
        .unwrap()
        .beat_id
        .unwrap();

    assert!(matches!(
        g.resolve_conflict_provenance(&ta3),
        ConflictProvenance::Unresolved { ref conflicts } if conflicts.len() == 1
    ));

    let _ = g.compact(0);
    assert!(g.get_beat(&ta1).is_none());
    assert!(g.get_beat(&ta2).is_none());
    assert!(
        matches!(
            g.resolve_conflict_provenance(&ta3),
            ConflictProvenance::Unresolved { ref conflicts } if conflicts.len() == 1
        ),
        "compaction MUST transfer unresolved conflict provenance onto surviving Take head!"
    );

    // Confirm resolution -> ResolvedTombstone -> 2 edits -> compact(0)
    let ta4 = g
        .record_metadata_resolution_beat("take/a", "studio", "confirm", vec![], 500)
        .unwrap()
        .beat_id
        .unwrap();
    let _ta5 = g
        .commit_on(
            "take/a",
            put_text_tx("studio", "post 1", "pc/a.pc", "v4", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            600,
        )
        .unwrap();
    let ta6 = g
        .commit_on(
            "take/a",
            put_text_tx("studio", "post 2", "pc/a.pc", "v5", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            700,
        )
        .unwrap()
        .beat_id
        .unwrap();

    assert!(matches!(
        g.resolve_conflict_provenance(&ta6),
        ConflictProvenance::ResolvedTombstone { .. }
    ));
    let _ = g.compact(0);
    assert!(g.get_beat(&ta4).is_none());
    assert!(
        matches!(
            g.resolve_conflict_provenance(&ta6),
            ConflictProvenance::ResolvedTombstone { .. }
        ),
        "compaction MUST preserve ResolvedTombstone on surviving Take head!"
    );

    // C5 P1-15: Compaction MUST rebuild reparented beat `ops` so replaying `ops` on `parent_id`
    // reproduces the exact retained tree (including dropped intermediate additions)!
    let mut g_ops = HistoryGraph::new(ProjectMetaState::default(), 100);
    let _b1 = g_ops
        .commit_on(
            MAIN_REF,
            put_text_tx("studio", "add A", "code/a.ts", "A", "text/typescript"),
            BeatProvenance::default(),
            BeatKind::Edit,
            200,
        )
        .unwrap()
        .beat_id
        .unwrap();
    let b2 = g_ops
        .commit_on(
            MAIN_REF,
            put_text_tx("studio", "add B", "code/b.ts", "B", "text/typescript"),
            BeatProvenance::default(),
            BeatKind::Edit,
            300,
        )
        .unwrap()
        .beat_id
        .unwrap();
    let pruned_ops = g_ops.compact(0);
    assert_eq!(pruned_ops, 1);
    let b2_after = g_ops.get_beat(&b2).unwrap();
    let parent_tree = g_ops
        .tree_for_beat(b2_after.parent_id.as_deref().unwrap())
        .unwrap();
    let mut replayed = parent_tree.docs.clone();
    for op in &b2_after.ops {
        match op {
            dotwork_workspace_core::HistoryOp::Add { path, after }
            | dotwork_workspace_core::HistoryOp::Edit { path, after, .. } => {
                replayed.insert(path.clone(), after.clone());
            }
            dotwork_workspace_core::HistoryOp::Delete { path, .. } => {
                replayed.remove(path);
            }
            dotwork_workspace_core::HistoryOp::Move { from, to, doc } => {
                replayed.remove(from);
                replayed.insert(to.clone(), doc.clone());
            }
        }
    }
    assert_eq!(
        replayed,
        g_ops.tree_for_beat(&b2).unwrap().docs,
        "replaying compacted beat ops against new parent MUST equal retained tree!"
    );
}

#[test]
fn attest_receipts_reject_incarnation_drift_beat_drift_and_unresolved_conflicts() {
    let card = pc_rel("card.pc");
    let mut inc_v1 = BTreeMap::new();
    inc_v1.insert(card.clone(), Some(IncarnationId(1)));

    let basis1 = StagedDraftBasis::new("ws-1", "prop-1", 5, vec![ws("pc/card.pc")], inc_v1).unwrap();
    let receipt = issue_staged_draft_receipt(&basis1).unwrap();
    assert!(verify_staged_draft_receipt(&receipt, &basis1).is_ok());

    // Target deleted on main -> incarnation becomes None -> MUST REJECT!
    let mut inc_deleted = BTreeMap::new();
    inc_deleted.insert(card.clone(), None);
    let basis_del =
        StagedDraftBasis::new("ws-1", "prop-1", 5, vec![ws("pc/card.pc")], inc_deleted).unwrap();
    assert!(
        verify_staged_draft_receipt(&receipt, &basis_del).is_err(),
        "receipt MUST reject target deletion"
    );

    // Target deleted AND recreated on main -> incarnation becomes 2 -> MUST REJECT!
    let mut inc_v2 = BTreeMap::new();
    inc_v2.insert(card.clone(), Some(IncarnationId(2)));
    let basis_recreated =
        StagedDraftBasis::new("ws-1", "prop-1", 5, vec![ws("pc/card.pc")], inc_v2).unwrap();
    assert!(
        verify_staged_draft_receipt(&receipt, &basis_recreated).is_err(),
        "receipt MUST reject delete+recreate incarnation drift"
    );

    // PreparedKeepBasis rejects empty beat ID and unresolved conflicts!
    assert!(
        PreparedKeepBasis::new("ws-1", "take/a", "", "eff", "main", 0, BTreeSet::new()).is_err()
    );

    let conflicted_basis = PreparedKeepBasis::new(
        "ws-1",
        "take/a",
        "beat-1",
        "eff-1",
        "main-1",
        1,
        BTreeSet::new(),
    )
    .unwrap();
    let declined_receipt = issue_prepared_keep_receipt(&conflicted_basis).unwrap();
    assert!(
        verify_prepared_keep_receipt(&declined_receipt, &conflicted_basis).is_err(),
        "declined keep receipt with unresolved conflicts MUST reject Keep!"
    );

    let clean_basis = PreparedKeepBasis::new(
        "ws-1",
        "take/a",
        "beat-1",
        "eff-1",
        "main-1",
        0,
        BTreeSet::new(),
    )
    .unwrap();
    let keep_receipt = issue_prepared_keep_receipt(&clean_basis).unwrap();
    assert!(verify_prepared_keep_receipt(&keep_receipt, &clean_basis).is_ok());

    // Effective review SHA drift MUST reject!
    let moved_eff = PreparedKeepBasis::new(
        "ws-1",
        "take/a",
        "beat-1",
        "eff-2",
        "main-1",
        0,
        BTreeSet::new(),
    )
    .unwrap();
    assert!(verify_prepared_keep_receipt(&keep_receipt, &moved_eff).is_err());

    // ConfirmMetadataBasis roundtrip & drift rejection
    let paths: BTreeSet<String> = ["design/meta/engine".to_string()].into_iter().collect();
    let c_basis =
        ConfirmMetadataBasis::new("ws-1", "take/a", "beat-1", "eff-1", paths.clone()).unwrap();
    let c_receipt = issue_confirm_metadata_receipt(&c_basis).unwrap();
    assert!(verify_confirm_metadata_receipt(&c_receipt, &c_basis).is_ok());
    let c_moved = ConfirmMetadataBasis::new("ws-1", "take/a", "beat-2", "eff-1", paths).unwrap();
    assert!(verify_confirm_metadata_receipt(&c_receipt, &c_moved).is_err());
}

#[test]
fn unified_effective_take_intent_matches_across_forked_conflicted_ancestor_take() {
    let m0 = ProjectMetaState {
        engine: Some("html".into()),
        active_design_id: "d1".into(),
        ..ProjectMetaState::default()
    };
    let mut g = HistoryGraph::new(m0.clone(), 100);
    let b0 = g.live_beat_id().to_string();

    // Main changes engine -> "shader"
    let mut m_main = m0.clone();
    m_main.engine = Some("shader".into());
    let mut tx_main = WorkspaceTx::new("studio", "main engine");
    tx_main.next_meta = Some(m_main);
    let _ = g
        .commit_on(MAIN_REF, tx_main, BeatProvenance::default(), BeatKind::Edit, 200)
        .unwrap();

    // Parent Take forked from b0 changes engine -> "brushwork" (conflicts with main!)
    g.create_take("take/parent", Some(&b0)).unwrap();
    let mut m_parent = m0.clone();
    m_parent.engine = Some("brushwork".into());
    let mut tx_parent = WorkspaceTx::new("studio", "parent engine");
    tx_parent.next_meta = Some(m_parent);
    let b_parent = g
        .commit_on(
            "take/parent",
            tx_parent,
            BeatProvenance::default(),
            BeatKind::Edit,
            300,
        )
        .unwrap()
        .beat_id
        .unwrap();

    // Child Take forked from conflicted parent Take adds a file without changing meta
    g.create_take("take/child", Some(&b_parent)).unwrap();
    let _ = g
        .commit_on(
            "take/child",
            put_text_tx(
                "studio",
                "child hero",
                "pc/hero.pc",
                "public component Hero {}",
                "text/x-paperclip",
            ),
            BeatProvenance::default(),
            BeatKind::Edit,
            400,
        )
        .unwrap();

    let intent = EffectiveTakeIntent::compute(&g, "take/child").unwrap();
    assert_eq!(intent.effective_meta.engine.as_deref(), Some("brushwork"));
    assert_eq!(
        intent.unresolved_meta_conflicts.len(),
        1,
        "child Take forked from conflicted ancestor MUST surface the inherited engine conflict"
    );
    assert_eq!(intent.unresolved_meta_conflicts[0].path, "design/meta/engine");
    assert!(intent.changed_files.contains(&ws("pc/hero.pc")));
    assert!(!intent.effective_review_sha256.is_empty());
}

#[test]
fn non_main_take_commits_never_bump_main_rev_and_abort_snapshots_restore_atomically() {
    let mut g = HistoryGraph::new(ProjectMetaState::default(), 100);
    let b0 = g.live_beat_id().to_string();
    assert_eq!(g.rev(), 1);

    g.create_take("take/iso", Some(&b0)).unwrap();
    let snap = g.take_abort_snapshot("take/iso");

    let _ = g
        .commit_on(
            "take/iso",
            put_text_tx("studio", "take edit", "pc/x.pc", "v1", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            200,
        )
        .unwrap();
    assert_eq!(
        g.rev(),
        1,
        "non-main Take commits must NEVER bump main's monotonic rev"
    );

    g.rollback_take(snap);
    assert_eq!(g.resolve_ref("take/iso"), Some(b0.as_str()));
}

#[test]
fn c6_p1_05_p1_06_p1_09_p2_03_merge_compaction_meta_parity_base_rev_and_blob_gc() {
    use dotwork_workspace_core::{
        three_way_merge_project_meta, validate_base_rev, Actor, ConflictPolicy, DesignMetaState,
        FieldPath, PcEntrypoint, Reconciler,
    };

    // 1. P1-05: Compaction dropping an intermediate beat with `merge_parents` MUST preserve
    //    `lca_beat` reachability to the surviving merge ancestor!
    let mut g = HistoryGraph::new(ProjectMetaState::default(), 100);
    let b0 = g.live_beat_id().to_string();
    g.create_take("take/feat", Some(&b0)).unwrap();
    let b_shared = g
        .commit_on(
            "take/feat",
            put_text_tx("alice", "feat v1", "pc/feat.pc", "v1", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            110,
        )
        .unwrap()
        .beat_id
        .unwrap();
    // Bookmark `b_shared` so it survives compaction, and fork a surviving Take from it.
    g.bookmark_beat(&b_shared, true).unwrap();
    g.create_take("take/child", Some(&b_shared)).unwrap();
    let _ = g
        .commit_on(
            "take/child",
            put_text_tx("alice", "child v1", "pc/child.pc", "c1", "text/x-paperclip"),
            BeatProvenance::default(),
            BeatKind::Edit,
            115,
        )
        .unwrap();
    // Merge `b_shared` into `main` on an unprotected intermediate beat, then advance `main`
    // enough times to trigger compaction that drops the intermediate merge beat!
    let mut merge_tx = put_text_tx("bob", "merge feat", "pc/feat.pc", "v1", "text/x-paperclip");
    merge_tx.merge_parents = vec![b_shared.clone()];
    let _ = g
        .commit_on(MAIN_REF, merge_tx, BeatProvenance::default(), BeatKind::Edit, 120)
        .unwrap();
    for i in 0..8 {
        let _ = g
            .commit_on(
                MAIN_REF,
                put_text_tx(
                    "bob",
                    &format!("main-{i}"),
                    "pc/main.pc",
                    &format!("payload-blob-unique-{i}"),
                    "text/x-paperclip",
                ),
                BeatProvenance::default(),
                BeatKind::Edit,
                130 + i * 10,
            )
            .unwrap();
    }
    let pre_blobs = g.blobs_iter().count();
    let dropped = g.compact(2);
    assert!(dropped > 0, "compaction must drop intermediate unprotected beats");
    let child_tip = g.resolve_ref("take/child").unwrap().to_string();
    assert_eq!(
        g.lca_beat(g.live_beat_id(), &child_tip).as_deref(),
        Some(b_shared.as_str()),
        "C6 P1-05: compaction MUST preserve surviving merge ancestor reachability for LCA!"
    );

    // 2. P2-03: Compaction MUST garbage-collect obsolete blobs unreachable from surviving trees/beats!
    let post_blobs = g.blobs_iter().count();
    assert!(
        post_blobs < pre_blobs,
        "C6 P2-03: compaction MUST reclaim unreachable blobs ({pre_blobs} -> {post_blobs})"
    );

    // 3. P1-06: Intentionally empty `design_states` membership survives 3-way merge, AND
    //    activating a `.pc` entry deleted by the other branch reports `design/meta/activePcEntry`!
    let mut lca_meta = ProjectMetaState {
        pc_entries: vec![
            PcEntrypoint {
                id: "a".into(),
                path: "a.pc".into(),
                target: "html".into(),
                label: "A".into(),
                active: true,
            },
            PcEntrypoint {
                id: "b".into(),
                path: "b.pc".into(),
                target: "html".into(),
                label: "B".into(),
                active: false,
            },
        ],
        ..ProjectMetaState::default()
    };
    lca_meta
        .design_states
        .insert("empty_design".into(), DesignMetaState::default());

    let mut head_meta = lca_meta.clone();
    head_meta.pc_entries[0].active = false;
    head_meta.pc_entries[1].active = true; // main explicitly activates b.pc!
    let mut take_meta = lca_meta.clone();
    take_meta.pc_entries.retain(|e| e.path != "b.pc"); // Take deletes b.pc!

    let (merged, conflicts) =
        three_way_merge_project_meta(&lca_meta, &head_meta, &take_meta, "take-1", "main-1", false);
    assert!(
        merged.design_states.contains_key("empty_design"),
        "C6 P1-06: intentionally empty design_states entry MUST survive 3-way merge!"
    );
    assert!(
        conflicts.iter().any(|c| c.path == "design/meta/activePcEntry"),
        "C6 P1-06: activating an entry deleted by Take MUST report design/meta/activePcEntry conflict: {conflicts:?}"
    );
    assert!(
        merged.pc_entries.iter().any(|e| e.active),
        "C6 P1-06: remaining entry MUST stay active after deleted-active fallback"
    );

    // 4. P1-09: `validate_base_rev` and `Reconciler::authorize_commit` uniformly reject 0 and future revs!
    assert!(validate_base_rev(Some(0), 5).is_err());
    assert!(validate_base_rev(Some(6), 5).is_err());
    assert_eq!(validate_base_rev(Some(5), 5).unwrap(), Some(5));
    let mut rec = Reconciler::new();
    let actor = Actor::from_origin("human:alice");
    let fp = vec![FieldPath::parse("pc/card.pc")];
    assert!(
        rec.authorize_commit(
            &actor,
            None,
            &fp,
            &[],
            Some(0),
            5,
            ConflictPolicy::RejectOnConflict,
            1000,
        )
        .is_err(),
        "C6 P1-09: baseRev=0 MUST be rejected"
    );
    assert!(
        rec.authorize_commit(
            &actor,
            None,
            &fp,
            &[],
            Some(9),
            5,
            ConflictPolicy::RejectOnConflict,
            1000,
        )
        .is_err(),
        "C6 P1-09: future baseRev > current_rev MUST be rejected"
    );
}

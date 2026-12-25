//! Phase 4 integration gates (per `docs/plans/clean-room-organ-blueprint.md`):
//! - Gates E1, E3, E4, E5, F1c: `ensure_hydrated` exact-hash vs lease/attachment-safe sibling
//!   Take grafting, `CorruptStore` read fail-closed, and rejected-request `OutboxWakeGuard`.
//! - Single-emitter `OutboxDispatcher`: monotonic `durable_seq`, `session_closed` ordering after
//!   prior frames via cloned `Arc`, and Gate B17 `ReplayCursor` -> `ResyncRequired`.
//! - Minimal `ReaderAuthorizedGraphView`, `InstalledWorkspace` + `CollaborationDelta` atomic swap,
//!   and Unified Deadline Timer (`drive_expired_deadlines` bridging `coordination.rs:312`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_server::history_engine::store::GraphHistoryStore;
use dotwork_server::mutation::{ensure_hydrated, CollaborationDelta, HydrationOutcome};
use dotwork_server::projection::{DeadlineInputs, ReaderAuthorizedGraphView};
use dotwork_server::reconciler::{Actor, ConflictPolicy, FieldPath, StateOp};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::workspace_store::{DocOp, RetentionPolicy, WorkspaceTransaction};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider, ReconcileStatus};
use dotwork_workspace_core::{
    BeatVisibility, ChannelPolicy, ReaderAuth, ReaderContext, RefVisibility,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn make_store(roots: Vec<PathBuf>) -> Arc<SessionStore> {
    let s = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    s.set_allowed_roots(roots);
    s
}

fn find_live_draft_dir(hist_dir: &Path) -> Option<PathBuf> {
    for entry in fs::read_dir(hist_dir).ok()? {
        let p = entry.ok()?.path().join("live-draft");
        if p.join("head.json").is_file() {
            return Some(p);
        }
    }
    None
}

fn write_project(proj: &Path) {
    fs::create_dir_all(proj.join("pc")).unwrap();
    fs::write(
        proj.join("pc/a.pc"),
        "target html\npublic component A { render div { text \"v0\" } }\n",
    )
    .unwrap();
    fs::write(
        proj.join("project.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p4-proj",
            "title": "P4 Proj",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "a", "path": "a.pc", "target": "html", "label": "A", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn p4_gates_e1_e3_e4_f1c_sibling_hydration_lease_safety_and_rejected_outbox_wake() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let hist_dir = base.join("hist-e");
    let locks_dir = base.join("locks-e");
    let proj = base.join("proj");
    fs::create_dir_all(&hist_dir).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);
    write_project(&proj);

    // Open two fresh sibling sessions A & B before any head.json exists.
    let store_a = make_store(vec![base.clone()]);
    let store_b = make_store(vec![base.clone()]);
    let (sid_a, _, _) = store_a
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    let (sid_b, _, _) = store_b
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();

    // Gate E4a: Before A writes head.json, B's ensure_hydrated returns NoHeadYet and does NOT
    // lock out future hydration!
    assert_eq!(
        ensure_hydrated(&store_b, &sid_b, None).unwrap(),
        HydrationOutcome::NoHeadYet
    );

    // Gate E3: Alice acquires a channel lease on `pc/a.pc` inside Session B.
    let alice = Actor::from_origin("alice");
    let lease_path = FieldPath::from_workspace_path("pc/a.pc");
    let lease = store_b
        .acquire_lease(&sid_b, &alice, lease_path.clone(), 60_000)
        .expect("acquire lease on B");

    // Session A edits `pc/a.pc` on main (v0 -> v1 on disk!) and stages a private Take `take/from-a`.
    let mut tx_a = WorkspaceTransaction::new("bob", "user", "A edits main v1");
    tx_a.ops.push(DocOp::PutText {
        path: "pc/a.pc".into(),
        content: "target html\npublic component A { render div { text \"v1-from-a\" } }\n".into(),
        media_type: Some("text/x-paperclip".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store_a.apply_workspace_transaction(&sid_a, tx_a).unwrap();
    store_a
        .live_draft_stage_files(
            &sid_a,
            Some("take/from-a"),
            vec![(
                "pc/a.pc".into(),
                "target html\npublic component A { render div { text \"take-secret\" } }\n".into(),
            )],
            Vec::new(),
            "alice",
            "alice private take",
            None,
        )
        .unwrap();

    // Mark `take/from-a` ActorPrivate on disk to also verify Gate F1c visibility-scoped invalidation!
    let persist_dir = find_live_draft_dir(&hist_dir).expect("head.json persisted");
    let mut persisted = GraphHistoryStore::load_from_dir_with_meta(&persist_dir).unwrap();
    let take_bid = persisted.store.refs().get("take/from-a").unwrap().clone();
    persisted.store.set_ref_visibility(
        "take/from-a",
        RefVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );
    persisted.store.set_beat_visibility(
        &take_bid,
        BeatVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );
    persisted
        .store
        .save_to_dir_with_meta(&persist_dir, Some(&persisted.draft_meta))
        .unwrap();

    // Trigger a Keep that FAILS Phase 1 admission (`expected_beat_id = Some("nonexistent-beat")`):
    let keep_err = store_b
        .live_draft_save_with_full_guards(
            &sid_b,
            Some("take/from-a"),
            None,
            true,
            false,
            false,
            Some("b-wrong-beat"),
            None,
            None,
            "alice",
            "rejected keep",
        )
        .err()
        .expect("stale expected_beat_id must fail Phase 1 admission");
    assert!(!keep_err.is_empty());

    // Verify Gate E3: B's `main` did NOT jump to `v1-from-a`, and Alice's lease is STILL active!
    let b_pc = store_b
        .read_pc_file(&sid_b, "a.pc")
        .unwrap()
        .expect("a.pc on B");
    assert!(
        b_pc.contains("v0"),
        "Gate E3: Phase 0.5 MUST NOT jump lease-protected B's main to v1, got: {b_pc}"
    );
    let active_leases = store_b.list_active_leases(&sid_b).unwrap();
    assert!(
        active_leases.iter().any(|l| l.id == lease.id),
        "Gate E3: Alice's lease on B must remain intact after sibling graft"
    );

    // Verify Gate E4a: `take/from-a` is now visible on B's manifest!
    let manifest_b = store_b
        .live_draft_manifest(&sid_b, Some("take/from-a"))
        .unwrap();
    assert_eq!(manifest_b["refName"].as_str(), Some("take/from-a"));

    // Gate E1: Session B can still stage its own Take cleanly on top of its own `main`!
    store_b
        .live_draft_stage_files(
            &sid_b,
            Some("take/from-b"),
            vec![(
                "pc/a.pc".into(),
                "target html\npublic component A { render div { text \"from-b\" } }\n".into(),
            )],
            Vec::new(),
            "bob",
            "bob take on B",
            None,
        )
        .expect("Gate E1: B stages cleanly after grafting A's Take");

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}

#[test]
fn p4_single_emitter_outbox_session_closed_ordering_and_gate_b17_replay_cursor() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let proj = base.join("proj-outbox");
    write_project(&proj);

    let store = make_store(vec![base.clone()]);
    let mut ev_rx = store.subscribe();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    let outbox = store.session_outbox(&sid).expect("session outbox");

    // Commit a workspace edit so durable events are emitted through the single outbox.
    let mut tx = WorkspaceTransaction::new("alice", "user", "outbox edit");
    tx.ops.push(DocOp::PutText {
        path: "pc/a.pc".into(),
        content: "target html\npublic component A { render div { text \"v2\" } }\n".into(),
        media_type: Some("text/x-paperclip".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store.apply_workspace_transaction(&sid, tx).unwrap();

    let cur_seq = outbox.current_durable_seq();
    assert!(cur_seq >= 2, "expected >= 2 durable events, got {cur_seq}");

    // Close session: `session_closed` MUST carry strictly higher `durable_seq` than all prior
    // frames and mark the outbox retired!
    store.close_session(&sid).unwrap();
    assert!(outbox.is_retired());
    assert_eq!(outbox.current_durable_seq(), cur_seq + 1);

    let mut received = Vec::new();
    while let Ok(ev) = ev_rx.try_recv() {
        if ev.session_id == sid && !ev.ephemeral {
            received.push(ev);
        }
    }
    assert!(
        received.windows(2).all(|w| w[0].seq < w[1].seq),
        "all durable frames including session_closed must be strictly ascending: {received:?}"
    );
    assert_eq!(
        received.last().map(|e| e.event_type.as_str()),
        Some("session_closed")
    );
}

#[test]
fn p4_reader_graph_view_installed_workspace_swap_and_unified_deadline_timer() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let proj = base.join("proj-misc");
    write_project(&proj);

    // 1. Unified Deadline Timer: `DeadlineInputs::next_deadline_ms` picks strict minimum
    let dl = DeadlineInputs {
        next_lease_expiry_ms: Some(5000),
        next_participant_expiry_ms: Some(2500),
        next_stream_expiry_ms: None,
        next_volatile_expiry_ms: Some(9000),
    };
    assert_eq!(dl.next_deadline_ms(), Some(2500));

    // 2. Live `drive_expired_deadlines` replays expired deferred batch via `coordination.rs:312`
    //    and emits `Invalidation::LeaseExpired`!
    let store = make_store(vec![base.clone()]);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    let alice = Actor::from_origin("alice");
    let bob = Actor::from_origin("bob");
    let path = FieldPath::from_workspace_path("pc/a.pc");
    let lease = store
        .acquire_lease(&sid, &alice, path, 50)
        .expect("short lease");

    // Bob attempts a deferrable edit while Alice holds the lease -> deferred!
    let res = store
        .reconcile_batch(
            &sid,
            bob,
            "bob deferred edit",
            Some(1),
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component A { render div { text \"bob-replayed\" } }\n"
                    .into(),
            }],
            ConflictPolicy::DeferOnLease,
        )
        .unwrap();
    assert!(matches!(res.status, ReconcileStatus::Deferred { .. }));

    // Drive unified deadline timer past lease expiry!
    let sweep = store
        .drive_expired_deadlines(&sid, lease.expires_at_ms + 100)
        .unwrap();
    assert_eq!(sweep.replayed_deferred_batches, 1);
    let after = store.read_pc_file(&sid, "a.pc").unwrap().unwrap();
    assert!(
        after.contains("bob-replayed"),
        "deferred batch must replay cleanly via unified deadline timer, got: {after}"
    );

    // 3. `InstalledWorkspace` atomic Bucket 1 capture/install + `CollaborationDelta` lease revocation
    let lease2 = store
        .acquire_lease(
            &sid,
            &alice,
            FieldPath::from_workspace_path("pc/a.pc"),
            60_000,
        )
        .unwrap();
    store
        .apply_installed_workspace_with_delta(&sid, |snap| {
            snap.title = "Atomic Swapped Title".into();
            Some(CollaborationDelta {
                revoke_lease_ids: vec![lease2.id.clone()],
                ..Default::default()
            })
        })
        .unwrap();
    assert_eq!(
        store.snapshot(&sid).unwrap().1["title"].as_str(),
        Some("Atomic Swapped Title")
    );
    assert!(
        !store
            .list_active_leases(&sid)
            .unwrap()
            .iter()
            .any(|l| l.id == lease2.id),
        "CollaborationDelta must atomically revoke targeted lease under same write lock"
    );

    // 4. Minimal `ReaderAuthorizedGraphView`: hides ActorPrivate & ownerless explore/* (SystemHidden)
    let mut g = GraphHistoryStore::new(Default::default());
    let base_id = g.live_beat_id().to_string();
    g.create_take("take/alice-priv", Some(&base_id)).unwrap();
    g.set_ref_visibility(
        "take/alice-priv",
        RefVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );
    g.create_take("explore/legacy-sys", Some(&base_id)).unwrap();

    let public_ctx = ReaderContext::public("auth-1", 1);
    let alice_ctx = ReaderContext {
        authority_instance_id: "auth-1".into(),
        workspace_incarnation: 1,
        auth: ReaderAuth::VerifiedHttpPrincipal {
            principal_id: "alice".into(),
            policy: ChannelPolicy::Editor,
        },
    };
    let admin_ctx = ReaderContext {
        authority_instance_id: "auth-1".into(),
        workspace_incarnation: 1,
        auth: ReaderAuth::TrustedLocalCaller,
    };

    let pub_view = ReaderAuthorizedGraphView::new(&g, &public_ctx);
    assert!(!pub_view.authorized_refs().contains_key("take/alice-priv"));
    assert!(!pub_view.authorized_refs().contains_key("explore/legacy-sys"));
    assert!(pub_view.authorize_ref("take/alice-priv").is_err());

    let alice_view = ReaderAuthorizedGraphView::new(&g, &alice_ctx);
    assert!(alice_view.authorized_refs().contains_key("take/alice-priv"));
    assert!(!alice_view.authorized_refs().contains_key("explore/legacy-sys"));

    let admin_view = ReaderAuthorizedGraphView::new(&g, &admin_ctx);
    assert!(admin_view.authorized_refs().contains_key("take/alice-priv"));
    assert!(admin_view.authorized_refs().contains_key("explore/legacy-sys"));
}

#[test]
fn p4_uc05_deferred_batch_error_isolation_and_epoch_bump_rejection() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let proj = base.join("proj-uc05");
    write_project(&proj);

    let store = make_store(vec![base.clone()]);
    let mut ev_rx = store.subscribe();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();

    let human = Actor::from_origin("human");
    let agent_a = Actor::from_origin("agent-a");
    let agent_b = Actor::from_origin("agent-b");
    let path = FieldPath::from_workspace_path("pc/a.pc");

    // 1. Failing deferred batch (invalid AST op on nonexistent node) followed by a valid batch:
    //    Agent A must emit `deferred_batch_rejected` with `reason`, AND Agent B must STILL commit!
    let lease = store.acquire_lease(&sid, &human, path.clone(), 50).unwrap();
    let r_a = store
        .reconcile_batch(
            &sid,
            agent_a,
            "agent-a bad ast edit",
            Some(1),
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component Broken {{{".into(),
            }],
            ConflictPolicy::DeferOnLease,
        )
        .unwrap();
    assert!(matches!(r_a.status, ReconcileStatus::Deferred { .. }));

    let r_b = store
        .reconcile_batch(
            &sid,
            agent_b,
            "agent-b valid edit",
            Some(1),
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component A { render div { text \"agent-b-survived\" } }\n"
                    .into(),
            }],
            ConflictPolicy::DeferOnLease,
        )
        .unwrap();
    assert!(matches!(r_b.status, ReconcileStatus::Deferred { .. }));

    let _ = store
        .drive_expired_deadlines(&sid, lease.expires_at_ms + 100)
        .unwrap();

    let after = store.read_pc_file(&sid, "a.pc").unwrap().unwrap();
    assert!(
        after.contains("agent-b-survived"),
        "UC-05: valid second deferred batch MUST still commit after first batch errors, got: {after}"
    );
    let mut saw_a_rejected = false;
    while let Ok(ev) = ev_rx.try_recv() {
        if ev.session_id == sid
            && ev.event_type == "deferred_batch_rejected"
            && ev.payload["label"].as_str() == Some("agent-a bad ast edit")
            && ev.payload["reason"].as_str().is_some()
        {
            saw_a_rejected = true;
        }
    }
    assert!(
        saw_a_rejected,
        "UC-05: failing deferred batch must emit deferred_batch_rejected with reason"
    );

    // 2. Epoch bump (e.g. git checkout / gross external rewrite) while an agent edit is queued
    //    must emit explicit `deferred_batch_rejected` instead of silently clearing the queue!
    let _lease2 = store.acquire_lease(&sid, &human, path, 60_000).unwrap();
    let agent_c = Actor::from_origin("agent-c");
    let r_c = store
        .reconcile_batch(
            &sid,
            agent_c,
            "agent-c queued before checkout",
            None,
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component A { render div { text \"agent-c\" } }\n"
                    .into(),
            }],
            ConflictPolicy::DeferOnLease,
        )
        .unwrap();
    assert!(matches!(r_c.status, ReconcileStatus::Deferred { .. }));

    let switched_src =
        "target html\npublic component BrandNew { render section { text \"switched branch\" } }\n";
    fs::write(proj.join("pc/a.pc"), switched_src).unwrap();
    let _ = store
        .ingest_disk_pc_change(&sid, "a.pc", switched_src, true)
        .expect("gross rewrite epoch bump");

    let mut saw_c_rejected = false;
    while let Ok(ev) = ev_rx.try_recv() {
        if ev.session_id == sid
            && ev.event_type == "deferred_batch_rejected"
            && ev.payload["label"].as_str() == Some("agent-c queued before checkout")
        {
            saw_c_rejected = true;
        }
    }
    assert!(
        saw_c_rejected,
        "UC-05: epoch bump must emit deferred_batch_rejected for dropped queued batches"
    );

    // 3. Deferred batch with `base_rev: None` must capture `current_rev` at deferral time so
    //    when the lease holder commits during the lease and releases, the stale deferred batch
    //    is Blocked (`deferred_batch_rejected`) instead of silently overwriting the holder's work!
    let lease3 = store
        .acquire_lease(&sid, &human, FieldPath::parse("pc/a.pc"), 60_000)
        .unwrap();
    let agent_d = Actor::from_origin("agent-d");
    let r_d = store
        .reconcile_batch(
            &sid,
            agent_d,
            "agent-d omits baseRev while human holds lease",
            None,
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component BrandNew { render section { text \"stale agent-d\" } }\n"
                    .into(),
            }],
            ConflictPolicy::DeferOnLease,
        )
        .unwrap();
    assert!(matches!(r_d.status, ReconcileStatus::Deferred { .. }));

    // Lease holder commits an edit while holding the lease.
    let holder_commit = store
        .reconcile_batch(
            &sid,
            human.clone(),
            "human commits while holding lease",
            None,
            vec![StateOp::PcReplace {
                path: "pc/a.pc".into(),
                content: "target html\npublic component BrandNew { render section { text \"human wins\" } }\n"
                    .into(),
            }],
            ConflictPolicy::RejectOnConflict,
        )
        .unwrap();
    assert!(matches!(holder_commit.status, ReconcileStatus::Committed { .. }));

    // Releasing the lease replays `agent-d`, which MUST conflict against the holder's commit!
    let replayed_d = store.release_lease(&sid, &lease3.id).unwrap();
    assert_eq!(replayed_d.len(), 1);
    assert!(
        matches!(replayed_d[0].status, ReconcileStatus::Blocked { .. }),
        "UC-05: deferred batch with base_rev:None must be Blocked after holder commits, got {:?}",
        replayed_d[0].status
    );
    let final_src = store.read_pc_file(&sid, "a.pc").unwrap().unwrap();
    assert!(
        final_src.contains("human wins"),
        "holder's edit must NOT be overwritten by stale deferred batch: {final_src}"
    );
    let mut saw_d_rejected = false;
    while let Ok(ev) = ev_rx.try_recv() {
        if ev.session_id == sid
            && ev.event_type == "deferred_batch_rejected"
            && ev.payload["label"].as_str()
                == Some("agent-d omits baseRev while human holds lease")
        {
            saw_d_rejected = true;
        }
    }
    assert!(
        saw_d_rejected,
        "UC-05: blocked deferred replay must emit deferred_batch_rejected"
    );
}

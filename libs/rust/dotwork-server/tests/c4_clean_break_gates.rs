//! Clean-break Milestone C4 discriminating release-gate invariants covering ALL remaining M35
//! findings across `dotwork-server`, `dotwork-workspace-core`, and `dotwork-workspace-store`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dotwork_server::dotproj::PcEntrypoint;
use dotwork_server::reconciler::{Actor, ConflictPolicy, FieldPath, StateOp};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::workspace_store::{
    DocOp, ProjectMetaState, RetentionPolicy, WorkspaceTransaction,
};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider, ReconcileStatus};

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

fn make_entry(path: &str, label: &str, active: bool) -> PcEntrypoint {
    PcEntrypoint {
        id: label.to_lowercase(),
        path: path.to_string(),
        target: "html".to_string(),
        label: label.to_string(),
        active,
    }
}

#[tokio::test]
async fn c4_clean_break_release_gate_invariants() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    let prev_locks = std::env::var("DOTWORK_DEST_LOCKS_DIR").ok();
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    std::env::set_var("DOTWORK_HISTORY_DIR", base.join("hist-c4"));
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", base.join("locks-c4"));

    // =========================================================================
    // 1. P0-01: Post-sync same-field authored edit (M1 -> M2 AND M1 -> M0!)
    //    MUST restore peer's M1 on Undo (never M0 and never misclassified as neutral)!
    // =========================================================================
    {
        let proj = base.join("c4-p0-01-meta");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::write(
            proj.join("project.json"),
            serde_json::json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "c4-meta",
                "title": "C4Meta",
                "engine": "html",
                "renderModuleId": "M0",
                "activeDesignId": "d1",
                "designs": [],
                "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            proj.join("pc/card.pc"),
            "target html\npublic component Card { render div { text \"v0\" } }\n",
        )
        .unwrap();

        let sa = make_store(vec![base.clone()]);
        let (sid_a, _, _) = sa
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();

        // Author a doc edit on A (checkpoint C1, renderModuleId = M0)
        let mut tx1 = WorkspaceTransaction::new("u:alice", "user", "Edit doc 1");
        tx1.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content: "target html\npublic component Card { render div { text \"v1\" } }\n".into(),
            media_type: Some("text/x-paperclip".into()),
            retention: None,
        });
        sa.apply_workspace_transaction(&sid_a, tx1).unwrap();

        // Cooperating peer B sets `renderModuleId = "M1"` on disk `project.json`!
        let mut disk_val: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        disk_val["renderModuleId"] = serde_json::json!("M1");
        fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&disk_val).unwrap(),
        )
        .unwrap();

        // Session A navigates Undo -> Redo to absorb peer B's M1 onto C1
        sa.undo(&sid_a).unwrap();
        let (_, snap_c1) = sa.redo(&sid_a).unwrap();
        assert_eq!(snap_c1["renderModuleId"].as_str(), Some("M1"));

        let meta_with = |rmid: &str| ProjectMetaState {
            engine: Some("html".into()),
            render_module_id: Some(rmid.into()),
            active_design_id: "d1".into(),
            pc_entries: vec![make_entry("card.pc", "Card", true)],
            design_states: BTreeMap::new(),
            last_style_id: None,
            design_membership: Default::default(),
        };

        // Variant A: A deliberately edits M1 -> M2, then Undo MUST restore M1 (NOT M0!)
        let mut tx_m2 = WorkspaceTransaction::new("u:alice", "user", "Change M1 -> M2");
        tx_m2.next_meta = Some(meta_with("M2"));
        sa.apply_workspace_transaction(&sid_a, tx_m2).unwrap();
        disk_val["renderModuleId"] = serde_json::json!("M2");
        fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&disk_val).unwrap(),
        )
        .unwrap();

        sa.undo(&sid_a).unwrap();
        let after_undo_m2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        assert_eq!(
            after_undo_m2["renderModuleId"].as_str(),
            Some("M1"),
            "C4 P0-01 Variant A: Undo of M1 -> M2 MUST restore peer's M1, NOT M0!"
        );

        // Redo restores M2 cleanly!
        sa.redo(&sid_a).unwrap();
        let after_redo_m2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        assert_eq!(after_redo_m2["renderModuleId"].as_str(), Some("M2"));

        // Variant B: Undo back to M1, A edits M1 -> M0 (back to original value!), then Undo MUST STILL restore M1!
        sa.undo(&sid_a).unwrap();
        let mut tx_m0 = WorkspaceTransaction::new("u:alice", "user", "Change M1 -> M0");
        tx_m0.next_meta = Some(meta_with("M0"));
        sa.apply_workspace_transaction(&sid_a, tx_m0).unwrap();
        disk_val["renderModuleId"] = serde_json::json!("M0");
        fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&disk_val).unwrap(),
        )
        .unwrap();

        sa.undo(&sid_a).unwrap();
        let after_undo_m0: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        assert_eq!(
            after_undo_m0["renderModuleId"].as_str(),
            Some("M1"),
            "C4 P0-01 Variant B: Undo of M1 -> M0 MUST NOT be misclassified as neutral — MUST restore M1!"
        );
    }

    // =========================================================================
    // 2. P0-02 + P1-05 + P1-06 + P1-07 + C3 `/draft/live-manifest`
    // =========================================================================
    {
        let proj = base.join("c4-pub");
        let pc_dir = proj.join("pc");
        fs::create_dir_all(&pc_dir).unwrap();
        let v1_src = "target html\npublic token accent #111111\npublic token surface #ffffff\npublic component Card { render div { style { color: #111111 } text \"v1\" } }\n";
        fs::write(pc_dir.join("card.pc"), v1_src).unwrap();

        let store = make_store(vec![base.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();

        let rev_before_keep = store.snapshot(&sid).unwrap().0;

        // Alice creates a Take changing Card and Keeps it!
        store.history_create_take(&sid, "take/alice", None).unwrap();
        let kept_src = "target html\npublic token accent #222222\npublic token surface #ffffff\npublic component Card { render div { style { color: #222222 } text \"alice-kept\" } }\n";
        let mut tx_take = WorkspaceTransaction::new("u:alice", "user", "Alice card edit");
        tx_take.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content: kept_src.into(),
            media_type: Some("text/x-paperclip".into()),
            retention: None,
        });
        store
            .history_commit_on_take(&sid, "take/alice", tx_take, None)
            .unwrap();
        store
            .live_draft_save(&sid, Some("take/alice"), None, true, true, "Keep Alice", "u:alice")
            .unwrap();

        // P0-02: Stale Bob `StateOp::Pc` AST mutation based at `rev_before_keep` MUST be BLOCKED!
        let stale_ast = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("u:bob"),
                "Bob stale AST after Keep",
                Some(rev_before_keep),
                vec![StateOp::Pc {
                    path: "card.pc".into(),
                    op: paperclip::MutationOp::SetElementStyleDecl {
                        element_id: "Card/div".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: paperclip::Expr::HexColor("#444444".into()),
                    },
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(stale_ast.status, ReconcileStatus::Blocked { .. }),
            "C4 P0-02: stale StateOp::Pc after Keep MUST be blocked by single publication finalizer! got: {:?}",
            stale_ast.status
        );

        // P1-06: Discriminating interval test — base_rev BEFORE deletion, then delete + recreate,
        // then submit AST-disjoint PcReplace based at `rev_pre_del` -> MUST BE BLOCKED!
        let rev_pre_del = store.snapshot(&sid).unwrap().0;
        let pre_del_lens_hash = paperclip_html::lens::compute_lens_base_hash(kept_src);

        let mut tx_del = WorkspaceTransaction::new("u:alice", "user", "Delete card");
        tx_del.ops.push(DocOp::Delete {
            path: "pc/card.pc".into(),
        });
        store.apply_workspace_transaction(&sid, tx_del).unwrap();

        let mut tx_recreate = WorkspaceTransaction::new("u:alice", "user", "Recreate card");
        tx_recreate.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content: "target html\npublic token accent #333333\npublic token surface #ffffff\npublic component Card { render div { style { color: #333333 } text \"recreated\" } }\n".into(),
            media_type: Some("text/x-paperclip".into()),
            retention: None,
        });
        store.apply_workspace_transaction(&sid, tx_recreate).unwrap();

        // HTML lens ancestor lookup MUST stop at deletion tombstone!
        assert_eq!(
            store
                .find_pc_snapshot_by_lens_hash(&sid, "card.pc", &pre_del_lens_hash)
                .unwrap(),
            None,
            "C4 P1-06: HTML lens lookup MUST stop at deletion tombstone and return None!"
        );

        // Disjoint AST edit (changes ONLY `surface`, never touches `accent`) based at `rev_pre_del` MUST REJECT!
        let disjoint_incoming = "target html\npublic token accent #222222\npublic token surface #eeeeee\npublic component Card { render div { style { color: #222222 } text \"alice-kept\" } }\n";
        let cross_inc_res = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("u:bob"),
                "Disjoint across delete+recreate",
                Some(rev_pre_del),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: disjoint_incoming.into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(cross_inc_res.status, ReconcileStatus::Blocked { .. }),
            "C4 P1-06: AST-disjoint PcReplace based BEFORE deletion MUST be blocked after delete+recreate!"
        );

        // P1-05: Lock `design/meta/activePcEntry` and attempt external disk deletion of active `card.pc` -> BLOCKED!
        store
            .set_field_lock(
                &sid,
                FieldPath::parse("design/meta/activePcEntry"),
                Some("u:alice".into()),
                true,
            )
            .unwrap();
        let _ = fs::remove_file(pc_dir.join("card.pc"));
        let del_blocked = store.ingest_external_pc_deletion(&sid, "card.pc");
        assert!(
            del_blocked.is_err(),
            "C4 P1-05: external disk deletion of active .pc MUST be blocked by design/meta/activePcEntry lock!"
        );
        store
            .set_field_lock(
                &sid,
                FieldPath::parse("design/meta/activePcEntry"),
                Some("u:alice".into()),
                false,
            )
            .unwrap();

        // C3 + P1-07: Verify `/draft/live-manifest` returns live-view `{ cursor, value }` AND
        // `/confirm-metadata` rejects blank / non-string `expectedBeatId`!
        let app = dotwork_server::session_routes::standalone_session_router(store.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::new();

        let lv_res = client
            .get(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/draft/live-manifest"
            ))
            .header("accept", "application/json")
            .send()
            .await
            .unwrap();
        assert_eq!(lv_res.status(), reqwest::StatusCode::OK);
        let lv_body: serde_json::Value = lv_res.json().await.unwrap();
        assert!(
            lv_body["cursor"].as_str().is_some_and(|c| !c.is_empty()),
            "C3 live-manifest must return signed live-view cursor: {lv_body}"
        );
        assert_eq!(lv_body["value"]["sessionId"], sid);

        let blank_res = client
            .post(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/history/takes/confirm-metadata"
            ))
            .json(&serde_json::json!({
                "refName": "take/any",
                "expectedBeatId": "   "
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(blank_res.status(), reqwest::StatusCode::BAD_REQUEST);
        let non_str_res = client
            .post(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/history/takes/confirm-metadata"
            ))
            .json(&serde_json::json!({
                "refName": "take/any",
                "expectedBeatId": 12345
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(non_str_res.status(), reqwest::StatusCode::BAD_REQUEST);
    }

    // =========================================================================
    // 3. P1-03 + P1-04: Adjacent unrelated Keep preserves MemoryOnly AND
    //    compaction behind bookmarked MemoryOnly preserves inherited V1 on P!
    // =========================================================================
    {
        let proj = base.join("c4-host-prov");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::create_dir_all(proj.join("code")).unwrap();
        fs::write(proj.join("pc/a.pc"), "target html\npublic component A {}\n").unwrap();
        fs::write(proj.join("code/a.ts"), "export const a = 0;\n").unwrap();
        fs::write(proj.join("code/b.ts"), "export const b = 0;\n").unwrap();

        let store = make_store(vec![base.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();

        // Keep 1: Publish code/a.ts = V1
        store.history_create_take(&sid, "take/k1", None).unwrap();
        let mut tx_k1 = WorkspaceTransaction::new("u:alice", "user", "Keep a.ts V1");
        tx_k1.ops.push(DocOp::PutText {
            path: "code/a.ts".into(),
            content: "export const a = 1;\n".into(),
            media_type: Some("text/typescript".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        store.history_commit_on_take(&sid, "take/k1", tx_k1, None).unwrap();
        store
            .live_draft_save(&sid, Some("take/k1"), None, true, true, "Keep a V1", "u:alice")
            .unwrap();
        assert_eq!(fs::read_to_string(proj.join("code/a.ts")).unwrap(), "export const a = 1;\n");

        // M2: Memory-only edit on a.ts (NOT published to host disk!) + bookmark it!
        store.write_code_file(&sid, "a.ts", "export const a = 200; // mem-only\n").unwrap();
        let m2_beat_id = store.history_beats(&sid).unwrap()["liveBeatId"]
            .as_str()
            .unwrap()
            .to_string();
        store
            .history_bookmark_beat(&sid, &m2_beat_id, true, Some("mem-only-m2".into()))
            .unwrap();

        // Adjacent unrelated Keep on b.ts (immediately after M2!) -> M2 MUST STAY MemoryOnly!
        store.history_create_take(&sid, "take/k2", None).unwrap();
        let mut tx_k2 = WorkspaceTransaction::new("u:alice", "user", "Keep b.ts V1");
        tx_k2.ops.push(DocOp::PutText {
            path: "code/b.ts".into(),
            content: "export const b = 1;\n".into(),
            media_type: Some("text/typescript".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        store.history_commit_on_take(&sid, "take/k2", tx_k2, None).unwrap();
        store
            .live_draft_save(&sid, Some("take/k2"), None, true, true, "Keep b V1", "u:alice")
            .unwrap();

        // Downstream doc-only beat P after M2 (inherits V1 for a.ts!)
        let mut tx_p = WorkspaceTransaction::new("u:alice", "user", "Doc edit P");
        tx_p.ops.push(DocOp::PutText {
            path: "pc/a.pc".into(),
            content: "target html\npublic component A { render div { text \"P\" } }\n".into(),
            media_type: Some("text/x-paperclip".into()),
            retention: None,
        });
        store.apply_workspace_transaction(&sid, tx_p).unwrap();
        let p_beat_id = store.history_beats(&sid).unwrap()["liveBeatId"]
            .as_str()
            .unwrap()
            .to_string();

        // Keep 3: Publish code/a.ts = V3 cleanly so disk has tracked V3!
        store.history_create_take(&sid, "take/k3", None).unwrap();
        let mut tx_k3 = WorkspaceTransaction::new("u:alice", "user", "Keep a.ts V3");
        tx_k3.ops.push(DocOp::PutText {
            path: "code/a.ts".into(),
            content: "export const a = 3;\n".into(),
            media_type: Some("text/typescript".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        store.history_commit_on_take(&sid, "take/k3", tx_k3, None).unwrap();
        store
            .live_draft_save(&sid, Some("take/k3"), None, true, true, "Keep a V3", "u:alice")
            .unwrap();
        assert_eq!(fs::read_to_string(proj.join("code/a.ts")).unwrap(), "export const a = 3;\n");

        // Bookmark P so P survives compact(0) alongside bookmarked M2, while Keep 1 (V1) is dropped!
        store
            .history_bookmark_beat(&sid, &p_beat_id, true, Some("keep-p".into()))
            .unwrap();

        // P1-04: Compact with 0 unprotected beats -> drops Keep1 (V1) while keeping bookmarked M2 and P!
        let _ = store.history_compact_session(&sid, 0).unwrap();

        // Restore M2 (MemoryOnly) -> MUST NOT overwrite tracked disk V3!
        store.restore_history(&sid, Some(&m2_beat_id), None).unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/a.ts")).unwrap(),
            "export const a = 3;\n",
            "C4 P1-03: Adjacent Keep MUST NEVER clobber prior MemoryOnly checkpoint M2!"
        );

        // Now Restore P (downstream of bookmarked M2 after compaction dropped Keep1!) -> MUST restore V1 (NOT V0)!
        store.restore_history(&sid, Some(&p_beat_id), None).unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/a.ts")).unwrap(),
            "export const a = 1;\n",
            "C4 P1-04: Compaction behind bookmarked MemoryOnly beat MUST preserve inherited V1 on P!"
        );
    }

    if let Some(prev) = prev_locks {
        std::env::set_var("DOTWORK_DEST_LOCKS_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
    }
    if let Some(prev) = prev_hist {
        std::env::set_var("DOTWORK_HISTORY_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_HISTORY_DIR");
    }
}

#[tokio::test]
async fn c6_server_audit_p0_and_p1_regression_gates() {
    use dotwork_server::channel::{HelloRequest, Principal};
    use dotwork_server::ChannelBatchOutcome;
    use serde_json::json;

    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    let prev_locks = std::env::var("DOTWORK_DEST_LOCKS_DIR").ok();
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    std::env::set_var("DOTWORK_HISTORY_DIR", base.join("hist-c6"));
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", base.join("locks-c6"));

    // -----------------------------------------------------------------------
    // 1. C6 P0-01: Second Undo MUST NOT clobber peer's absorbed metadata `M2`!
    //    A edits M0 -> M1, A makes doc-only commit, Peer writes disk M2,
    //    A undoes doc-only (absorbing M2), A undoes M0 -> M1 -> M2 MUST SURVIVE!
    // -----------------------------------------------------------------------
    {
        let proj = base.join("p0_01_second_undo_peer");
        let pc_dir = proj.join("pc");
        fs::create_dir_all(&pc_dir).unwrap();
        fs::write(
            pc_dir.join("card.pc"),
            "public component Card {\n  render div {\n    text \"v0\"\n  }\n}\n",
        )
        .unwrap();
        fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "p0-01",
                "title": "P0-01",
                "engine": "html",
                "renderModuleId": "M0",
                "activeDesignId": "d1",
                "designs": [],
                "pcEntries": [{ "id": "e1", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
            }))
            .unwrap(),
        )
        .unwrap();

        let store = make_store(vec![base.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..OpenSessionInput::default()
            })
            .unwrap();

        let meta_with = |rmid: &str| ProjectMetaState {
            engine: Some("html".into()),
            render_module_id: Some(rmid.into()),
            active_design_id: "d1".into(),
            pc_entries: vec![make_entry("card.pc", "Card", true)],
            design_states: BTreeMap::new(),
            last_style_id: None,
            design_membership: Default::default(),
        };

        // Step 1: A changes renderModuleId M0 -> M1
        let mut tx1 = WorkspaceTransaction::new("studio", "user", "A meta M0 -> M1");
        tx1.next_meta = Some(meta_with("M1"));
        store.apply_workspace_transaction(&sid, tx1).unwrap();

        // Step 2: A makes doc-only commit on card.pc
        let mut tx2 = WorkspaceTransaction::new("studio", "user", "A doc only");
        tx2.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content: "public component Card {\n  render div {\n    text \"v1\"\n  }\n}\n".into(),
            media_type: Some("text/x-paperclip".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        store.apply_workspace_transaction(&sid, tx2).unwrap();

        // Step 3: Peer B changes disk project.json M1 -> M2
        let mut disk_json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        disk_json["renderModuleId"] = json!("M2");
        fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&disk_json).unwrap(),
        )
        .unwrap();

        // Step 4: A undoes doc-only commit (absorbs peer's M2)
        store.undo(&sid).unwrap();
        let after_undo1: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        assert_eq!(after_undo1["renderModuleId"], json!("M2"));

        // Step 5: A undoes original M0 -> M1 commit -> Peer's M2 MUST STILL SURVIVE!
        store.undo(&sid).unwrap();
        let after_undo2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(proj.join("project.json")).unwrap()).unwrap();
        assert_eq!(
            after_undo2["renderModuleId"],
            json!("M2"),
            "C6 P0-01: second Undo MUST preserve peer's absorbed M2 instead of overwriting with M0!"
        );
    }

    // -----------------------------------------------------------------------
    // 2. C6 P0-03 (invalid external .pc save blocks stale replace) +
    //    C6 P0-04 (same-session delete+recreate blocks delayed same-session replace) +
    //    C6 P1-03 (single-tx delete+recreate bumps IncarnationId) +
    //    C6 P1-08 (future baseRev > current_rev rejected) +
    //    C6 P1-12 (nested pc/pc/card.pc deleted on Take fails closed instead of compiling pc/card.pc)
    // -----------------------------------------------------------------------
    {
        let proj = base.join("p0_03_04_p1_03_08_12");
        let pc_dir = proj.join("pc");
        fs::create_dir_all(pc_dir.join("pc")).unwrap();
        fs::write(
            pc_dir.join("card.pc"),
            "public component RootCard {\n  render div {\n    text \"root\"\n  }\n}\n",
        )
        .unwrap();
        fs::write(
            pc_dir.join("pc").join("card.pc"),
            "public component NestedCard {\n  render div {\n    text \"nested\"\n  }\n}\n",
        )
        .unwrap();

        let store = make_store(vec![base.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let hello: HelloRequest = serde_json::from_value(json!({
            "workspaceId": sid
        }))
        .unwrap();
        let ch_sess = store
            .join_channel(&sid, Principal::local_owner("p:owner"), &hello)
            .unwrap()
            .session_id;

        // C6 P1-12: Delete ONLY nested `pc/pc/card.pc` in a Take -> compiling `pc/card.pc` on
        // that Take MUST fail closed (NOT silently strip `pc/` again and compile `RootCard`!).
        store
            .live_draft_stage_files(
                &sid,
                Some("take/del-nested"),
                vec![],
                vec!["pc/pc/card.pc".into()],
                "user",
                "Delete nested pc/pc/card.pc",
                None,
            )
            .unwrap();
        let compiled_nested = store
            .live_draft_compile_pc(
                &sid,
                "pc/card.pc",
                Some("take/del-nested"),
                None,
                false,
                None,
            )
            .unwrap();
        assert_eq!(
            compiled_nested["ok"],
            json!(false),
            "C6 P1-12: deleted nested pc/pc/card.pc MUST NOT fall back to compiling pc/card.pc: {compiled_nested}"
        );

        // C6 P0-03: Ingest syntactically invalid external `.pc` save at rev R+1; stale write based
        // on R MUST be rejected (never silently overwrite the half-written external file!).
        let rev_before_invalid = store.snapshot(&sid).unwrap().0;
        let invalid_src = "public component RootCard { render div { BROKEN SYNTAX";
        fs::write(pc_dir.join("card.pc"), invalid_src).unwrap();
        let ingested = store.ingest_external_pc_path(&pc_dir.join("card.pc")).unwrap();
        assert!(ingested, "expected watcher ingest to record invalid .pc save");
        let stale_over_invalid = store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "stale overwrite invalid",
                Some(rev_before_invalid),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component RootCard { render div { text \"clobber\" } }\n".into(),
                }],
                None,
                None,
            )
            .unwrap();
        assert!(
            matches!(stale_over_invalid, ChannelBatchOutcome::Rejected { .. }),
            "C6 P0-03: stale PcReplace MUST NOT overwrite an invalid external .pc save!"
        );

        // Restore valid card.pc so we can test P0-04 + P1-03 + P1-08 cleanly.
        let valid_v1 = "public component RootCard {\n  render div {\n    text \"valid1\"\n  }\n}\n";
        store
            .write_pc_file_reconciled(
                &sid,
                "card.pc",
                valid_v1,
                Actor::from_origin("studio"),
                None,
                ConflictPolicy::LastWriteWins,
            )
            .unwrap();
        let rev_before_del = store.snapshot(&sid).unwrap().0;

        // C6 P0-04: SAME session deletes and recreates `card.pc`, then sends delayed replacement
        // based on `rev_before_del` -> MUST be Rejected even for same session!
        store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "same-session delete",
                None,
                vec![StateOp::PcRemove {
                    path: "card.pc".into(),
                }],
                None,
                None,
            )
            .unwrap();
        store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "same-session recreate",
                None,
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component RootCard {\n  render div {\n    text \"reborn\"\n  }\n}\n".into(),
                }],
                None,
                None,
            )
            .unwrap();
        let same_sess_stale = store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "delayed same-session replace across tombstone",
                Some(rev_before_del),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component RootCard {\n  render div {\n    text \"ghost\"\n  }\n}\n".into(),
                }],
                None,
                None,
            )
            .unwrap();
        assert!(
            matches!(same_sess_stale, ChannelBatchOutcome::Rejected { .. }),
            "C6 P0-04: same-session delayed replacement across delete+recreate MUST be Rejected!"
        );

        // C6 P1-03: Delete AND recreate `pc/card.pc` inside ONE generic transaction -> stale
        // replacement based on pre-tx rev MUST be Rejected!
        let rev_before_single_tx = store.snapshot(&sid).unwrap().0;
        let mut tx_del_recreate =
            WorkspaceTransaction::new("studio", "user", "Single-tx delete+recreate");
        tx_del_recreate.ops.push(DocOp::Delete {
            path: "pc/card.pc".into(),
        });
        tx_del_recreate.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content: "public component RootCard {\n  render div {\n    text \"single-tx-new\"\n  }\n}\n".into(),
            media_type: Some("text/x-paperclip".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        store
            .apply_workspace_transaction(&sid, tx_del_recreate)
            .unwrap();
        let stale_across_single_tx = store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "stale across single-tx delete+recreate",
                Some(rev_before_single_tx),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component RootCard {\n  render div {\n    text \"stale\"\n  }\n}\n".into(),
                }],
                None,
                None,
            )
            .unwrap();
        assert!(
            matches!(stale_across_single_tx, ChannelBatchOutcome::Rejected { .. }),
            "C6 P1-03: single-transaction delete+recreate MUST break incarnation and reject stale replace!"
        );

        // C6 P1-08: Future `baseRev > current_rev` MUST be Rejected under RejectOnConflict!
        let future_res = store
            .reconcile_channel_batch(
                &sid,
                &ch_sess,
                "future baseRev",
                Some(999_999),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component RootCard {\n  render div {\n    text \"future\"\n  }\n}\n".into(),
                }],
                None,
                None,
            )
            .unwrap();
        assert!(
            matches!(future_res, ChannelBatchOutcome::Rejected { .. }),
            "C6 P1-08: future baseRev > current_rev MUST be rejected instead of bypassing stale detection!"
        );
    }

    // -----------------------------------------------------------------------
    // 3. C6 P0-05 + P1-09: HTTP/Channel malformed `baseRev:"42"` rejected (400),
    //    AND `/draft/live-manifest` bumps `sessionIncarnation` on close + reopen with same ID!
    // -----------------------------------------------------------------------
    {
        let store = make_store(vec![base.clone()]);
        let app = dotwork_server::session_routes::standalone_session_router(store.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::new();

        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                session_id: Some("reused-id-c6".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let owner = store
            .issue_channel_grant(&sid, Principal::local_owner("p:owner"), None)
            .unwrap();
        // Malformed string `"baseRev": "42"` over live WS Channel `doc.mutate` MUST fail closed!
        let mut cfg = dotwork_server::channel_client::ChannelClientConfig::new(
            format!("http://{addr}"),
            &sid,
            "Owner",
        );
        cfg.grant_token = Some(owner.token.clone());
        let ch_client = dotwork_server::channel_client::ChannelClient::connect(cfg)
            .await
            .unwrap();
        let bad_base_rev = ch_client
            .command(
                "doc.mutate",
                json!({
                    "baseRev": "42",
                    "ops": []
                }),
            )
            .await;
        assert!(
            bad_base_rev.is_err(),
            "C6 P0-05: string baseRev over WS Channel MUST be rejected instead of downgrading to LastWriteWins: {bad_base_rev:?}"
        );
        ch_client.close();

        // Live-view manifest includes `sessionIncarnation` and bumps on close + reopen with same ID!
        let lv1 = client
            .get(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/draft/live-manifest"
            ))
            .header("accept", "application/json")
            .send()
            .await
            .unwrap();
        assert_eq!(lv1.status(), reqwest::StatusCode::OK);
        let lv1_body: serde_json::Value = lv1.json().await.unwrap();
        let inc1 = lv1_body["value"]["sessionIncarnation"].as_u64().unwrap();

        let _ = store.close_session(&sid);
        let (sid2, _, _) = store
            .open_session(OpenSessionInput {
                session_id: Some("reused-id-c6".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        assert_eq!(sid2, sid);

        let lv2 = client
            .get(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/draft/live-manifest"
            ))
            .header("accept", "application/json")
            .send()
            .await
            .unwrap();
        assert_eq!(lv2.status(), reqwest::StatusCode::OK);
        let lv2_body: serde_json::Value = lv2.json().await.unwrap();
        let inc2 = lv2_body["value"]["sessionIncarnation"].as_u64().unwrap();
        assert!(
            inc2 > inc1,
            "C6 P1-09: reopening same caller-chosen sessionId MUST allocate strictly higher sessionIncarnation ({inc1} -> {inc2})"
        );
    }

    // 7. C6 P1-01 + P1-03 + P1-04 + P1-09 + P1-11:
    //    - P1-01: Keep a `code/app.ts` edit, reopen session resuming persisted DAG, Undo -> host
    //      `code/app.ts` reverts to exact prior bytes!
    //    - P1-03: Generic `/tx` mutating a `.pc` token that induces a locked skin param is rejected
    //      BEFORE disk write with full rollback!
    //    - P1-09: Staging a proposal with explicit `baseRev: 0` fails closed!
    //    - P1-11: LiveView SSE (`room_threads_live_view`) revokes existing subscriber when closing
    //      and reopening the same session_id!
    {
        let p1_root = tmp.path().join("c6_p1_proj");
        std::fs::create_dir_all(p1_root.join("pc")).unwrap();
        std::fs::create_dir_all(p1_root.join("code")).unwrap();
        std::fs::write(
            p1_root.join("project.json"),
            r#"{"format":"dotwork.project","version":1,"id":"c6-p1","title":"C6P1","engine":"html","activeDesignId":"d1","designs":[],"pcDir":"pc","codeDir":"code","pcEntries":[{"id":"card","path":"card.pc","target":"html","label":"Card","active":true}]}"#,
        )
        .unwrap();
        std::fs::write(
            p1_root.join("pc/card.pc"),
            "public component Card {\n  render div { text \"v1\" }\n}\n",
        )
        .unwrap();
        std::fs::write(p1_root.join("code/app.ts"), "export const v = 1;\n").unwrap();

        let store = make_store(vec![p1_root.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(p1_root.clone()),
                session_id: Some("c6-p1-restart".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        // Stage `code/app.ts` v2 on Take and Keep it -> publishes to host disk AND persists DAG + provenance!
        store
            .live_draft_stage_files(
                &sid,
                Some("take/code"),
                vec![("code/app.ts".into(), "export const v = 2;\n".into())],
                vec![],
                "studio",
                "edit code v2",
                None,
            )
            .unwrap();
        store
            .live_draft_save(
                &sid,
                Some("take/code"),
                None,
                true,
                true,
                "studio",
                "keep code v2",
            )
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(p1_root.join("code/app.ts")).unwrap(),
            "export const v = 2;\n"
        );
        let _ = store.close_session(&sid);

        // Reopen fresh SessionStore on the same directory, hydrate persisted DAG, then Undo!
        let store2 = make_store(vec![p1_root.clone()]);
        let (sid2, _, _) = store2
            .open_session(OpenSessionInput {
                source_path: Some(p1_root.clone()),
                session_id: Some("c6-p1-restart".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let _ = store2.live_draft_manifest(&sid2, None).unwrap();
        store2.undo(&sid2).unwrap();
        assert_eq!(
            std::fs::read_to_string(p1_root.join("code/app.ts")).unwrap(),
            "export const v = 1;\n",
            "C6 P1-01: Undo after restart hydration MUST restore prior host code/app.ts bytes!"
        );

        // P1-09: Staging a variation proposal with explicit `baseRev: 0` or future `baseRev` MUST fail closed!
        let hello: dotwork_server::channel::HelloRequest = serde_json::from_value(serde_json::json!({
            "workspaceId": sid2,
        }))
        .unwrap();
        let welcome = store2
            .join_channel(
                &sid2,
                dotwork_server::channel::Principal::local_owner("human:alice"),
                &hello,
            )
            .unwrap();
        let mut zero_base_prop = dotwork_server::observe::VariationProposal {
            id: "zero-base-p1-09".into(),
            label: "zero base".into(),
            rationale: "test".into(),
            patch: Default::default(),
            pc_ops: vec![],
            pc_paths_normalized: true,
            staged_pc_target_existed: Default::default(),
            staged_pc_target_incarnations: Default::default(),
            asset_writes: Default::default(),
            code_writes: Default::default(),
            base_rev: Some(0),
            private: false,
            origin: String::new(),
            status: "pending".into(),
            target_scope: None,
            thread_id: None,
            tx_group_id: None,
            preview_data_url: None,
        };
        let stage_zero_err =
            store2.upsert_channel_draft(&sid2, &welcome.session_id, zero_base_prop.clone());
        assert!(
            stage_zero_err.is_err(),
            "C6 P1-09: staging proposal with explicit baseRev=0 MUST fail closed: {stage_zero_err:?}"
        );
        zero_base_prop.base_rev = Some(999_999);
        let stage_future_err =
            store2.upsert_channel_draft(&sid2, &welcome.session_id, zero_base_prop);
        assert!(
            stage_future_err.is_err(),
            "C6 P1-09: staging proposal with future baseRev MUST fail closed: {stage_future_err:?}"
        );

        // P1-11: Incarnation-fenced LiveView reader (`list_room_threads_for_incarnation`) rejects
        // stale incarnation after close + reopen of the same session ID!
        let old_inc = store2.session_incarnation(&sid2).unwrap();
        assert!(store2
            .list_room_threads_for_incarnation(&sid2, None, Some(old_inc))
            .is_ok());
        let _ = store2.close_session(&sid2);
        let (sid3, _, _) = store2
            .open_session(OpenSessionInput {
                source_path: Some(p1_root.clone()),
                session_id: Some("c6-p1-restart".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        assert_eq!(sid3, sid2);
        assert!(
            store2
                .list_room_threads_for_incarnation(&sid3, None, Some(old_inc))
                .is_err(),
            "C6 P1-11: room_threads LiveView MUST atomically reject stale incarnation after session close+reopen!"
        );
        assert!(
            store2
                .read_staging_for_incarnation(&sid3, Some(old_inc))
                .is_err(),
            "C6 P1-11: staging LiveView MUST atomically reject stale incarnation after session close+reopen!"
        );
        assert!(
            store2
                .live_draft_manifest_for_incarnation(&sid3, None, Some(old_inc))
                .is_err(),
            "C6 P1-11: draft_manifest LiveView MUST atomically reject stale incarnation after session close+reopen!"
        );
    }

    if let Some(prev) = prev_locks {
        std::env::set_var("DOTWORK_DEST_LOCKS_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
    }
    if let Some(prev) = prev_hist {
        std::env::set_var("DOTWORK_HISTORY_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_HISTORY_DIR");
    }
}

/// C8 live-server release gates proving real production server behavior for:
/// - `P0-05`: Legacy `variations.apply` rejects intervening peer edits on the same `.pc` file
/// - `P1-01`: Real Rust HTTP `/draft/live-manifest` SSE emits `type: "replace"` and `type: "revoke"`
/// - `P1-02`: Direct `undo()` after restart hydrates persisted history WITHOUT calling `live_draft_manifest` first
/// - `P1-03`: Restart resumption establishes a reconciler floor so pre-restart stale `baseRev` fails closed
/// - `P1-09`: Per-actor `undo_actor` carries its concurrency revision basis and rejects overwriting a peer's edit
/// - `P1-15`: Direct `pc.selectEntry` commits cleanly into workspace metadata (no silent divergence)
#[tokio::test]
async fn c8_single_authority_and_live_server_gates() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    let prev_locks = std::env::var("DOTWORK_DEST_LOCKS_DIR").ok();
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    std::env::set_var("DOTWORK_HISTORY_DIR", base.join("hist-c8"));
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", base.join("locks-c8"));

    // 1. P0-05 + P1-09 + P1-15
    {
        let proj = base.join("c8-legacy-and-undo");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::write(
            proj.join("project.json"),
            r##"{"format":"dotwork.project","version":1,"id":"c8-p0","title":"C8P0","engine":"html","activeDesignId":"d1","designs":[],"pcDir":"pc","pcEntries":[{"id":"card","path":"card.pc","target":"html","label":"Card","active":true},{"id":"other","path":"other.pc","target":"html","label":"Other","active":false}]}"##,
        )
        .unwrap();
        fs::write(
            proj.join("pc/card.pc"),
            "public component Card {\n  render div { text \"v1\" }\n}\n",
        )
        .unwrap();
        fs::write(
            proj.join("pc/other.pc"),
            "public component Other {\n  render div { text \"other\" }\n}\n",
        )
        .unwrap();

        let store = make_store(vec![proj.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..OpenSessionInput::default()
            })
            .unwrap();

        // Stage a legacy `variations.propose` replacing `card.pc` at rev 1
        let (rev_staged, _) = store
            .dispatch_command(
                &sid,
                "variations.propose",
                &serde_json::json!({
                    "variations": [{
                        "id": "v-legacy-p0-05",
                        "label": "Alice legacy replace",
                        "baseRev": 1,
                        "pcOps": [StateOp::PcReplace {
                            path: "card.pc".into(),
                            content: "public component Card {\n  render div { text \"alice-stale\" }\n}\n".into(),
                        }]
                    }]
                }),
                "human:alice",
                None,
            )
            .unwrap();
        assert!(rev_staged >= 1);

        // Bob makes a conflicting edit to `card.pc` on main
        let bob_outcome = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:bob"),
                "Bob edit",
                None,
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component Card {\n  render div { text \"bob-live\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(matches!(bob_outcome.status, ReconcileStatus::Committed { .. }));

        // Legacy `variations.apply` MUST reject Alice's stale full replacement instead of clobbering Bob!
        let apply_res = store.dispatch_command(
            &sid,
            "variations.apply",
            &serde_json::json!({ "variationId": "v-legacy-p0-05" }),
            "human:alice",
            None,
        );
        assert!(
            apply_res.is_err(),
            "C8 P0-05: legacy variations.apply MUST reject stale replacement over Bob's edit, got: {apply_res:?}"
        );
        let live_after = fs::read_to_string(proj.join("pc/card.pc")).unwrap();
        assert!(
            live_after.contains("bob-live"),
            "C8 P0-05: Bob's live card.pc MUST survive rejected legacy variations.apply, got: {live_after}"
        );

        // P1-09: Alice edits `other.pc` -> Bob overwrites `other.pc` -> Alice's `undo_actor`
        // MUST reject overwriting Bob's later edit (NOT silently reset it)!
        let alice_other = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:alice"),
                "Alice other edit",
                None,
                vec![StateOp::PcReplace {
                    path: "other.pc".into(),
                    content: "public component Other {\n  render div { text \"alice-v2\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(matches!(alice_other.status, ReconcileStatus::Committed { .. }));

        let bob_other = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:bob"),
                "Bob other edit",
                None,
                vec![StateOp::PcReplace {
                    path: "other.pc".into(),
                    content: "public component Other {\n  render div { text \"bob-v3\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(matches!(bob_other.status, ReconcileStatus::Committed { .. }));

        let undo_res = store
            .undo_actor(&sid, Actor::from_origin("human:alice"))
            .unwrap()
            .expect("alice has a prior entry");
        assert!(
            matches!(undo_res.status, ReconcileStatus::Blocked { .. }),
            "C8 P1-09: per-actor undo_actor MUST block overwriting Bob's intervening edit: {:?}",
            undo_res.status
        );
        let other_after_undo = fs::read_to_string(proj.join("pc/other.pc")).unwrap();
        assert!(
            other_after_undo.contains("bob-v3"),
            "C8 P1-09: Bob's intervening other.pc edit MUST survive blocked undo_actor, got: {other_after_undo}"
        );

        // P1-15: Direct `pc.selectEntry` commits its metadata checkpoint directly into workspace history
        let (rev_before_sel, _) = store.snapshot(&sid).unwrap();
        let (rev_after_sel, snap_after_sel) = store
            .dispatch_command(
                &sid,
                "pc.selectEntry",
                &serde_json::json!({ "path": "other.pc" }),
                "human:alice",
                None,
            )
            .unwrap();
        assert!(rev_after_sel > rev_before_sel);
        let active_entry = snap_after_sel["pcEntries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["active"].as_bool() == Some(true))
            .and_then(|e| e["path"].as_str())
            .unwrap_or("");
        assert_eq!(active_entry, "other.pc");
        let (_, snap_undone) = store.undo(&sid).unwrap();
        let active_after_undo = snap_undone["pcEntries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["active"].as_bool() == Some(true))
            .and_then(|e| e["path"].as_str())
            .unwrap_or("");
        assert_eq!(
            active_after_undo, "card.pc",
            "C8 P1-15: direct pc.selectEntry MUST commit cleanly into workspace history so Undo reverts it directly!"
        );
    }

    // 2. P1-02 + P1-03: Direct `undo()` right after reopen WITHOUT calling `live_draft_manifest`,
    //    AND resumed reconciler floor blocks pre-restart stale `baseRev`!
    {
        let proj = base.join("c8-direct-restart-undo");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::create_dir_all(proj.join("code")).unwrap();
        fs::write(
            proj.join("project.json"),
            r#"{"format":"dotwork.project","version":1,"id":"c8-r","title":"C8R","engine":"html","activeDesignId":"d1","designs":[],"pcDir":"pc","codeDir":"code","pcEntries":[{"id":"card","path":"card.pc","target":"html","label":"Card","active":true}]}"#,
        )
        .unwrap();
        fs::write(
            proj.join("pc/card.pc"),
            "public component Card {\n  render div { text \"v1\" }\n}\n",
        )
        .unwrap();
        fs::write(proj.join("code/app.ts"), "export const v = 1;\n").unwrap();

        let store = make_store(vec![proj.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                session_id: Some("c8-restart-direct".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .live_draft_stage_files(
                &sid,
                Some("take/direct"),
                vec![("code/app.ts".into(), "export const v = 2;\n".into())],
                vec![],
                "studio",
                "edit code v2",
                None,
            )
            .unwrap();
        store
            .live_draft_save(
                &sid,
                Some("take/direct"),
                None,
                true,
                true,
                "studio",
                "keep code v2",
            )
            .unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/app.ts")).unwrap(),
            "export const v = 2;\n"
        );
        let _ = store.close_session(&sid);

        // Reopen fresh SessionStore and IMMEDIATELY invoke `undo()` WITHOUT calling `live_draft_manifest`!
        let store2 = make_store(vec![proj.clone()]);
        let (sid2, _, _) = store2
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                session_id: Some("c8-restart-direct".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store2.undo(&sid2).unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/app.ts")).unwrap(),
            "export const v = 1;\n",
            "C8 P1-02: direct undo() after restart WITHOUT calling live_draft_manifest MUST restore prior host bytes!"
        );

        // P1-03: Stale pre-restart batch claiming `base_rev: Some(1)` MUST be rejected by resumed reconciler floor!
        let stale_after_restart = store2
            .reconcile_batch(
                &sid2,
                Actor::from_origin("human:stale"),
                "Stale pre-restart edit",
                Some(1),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component Card {\n  render div { text \"stale\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(stale_after_restart.status, ReconcileStatus::Blocked { .. }),
            "C8 P1-03: stale pre-restart baseRev=1 MUST be blocked by resumed reconciler floor: {:?}",
            stale_after_restart.status
        );
    }

    // 3. P1-01: Real Rust HTTP `/draft/live-manifest` SSE emits wire-tagged `type: "replace"`
    //    and `type: "revoke"` frames (NOT `kind`)!
    {
        let store = make_store(vec![base.clone()]);
        let app = dotwork_server::session_routes::standalone_session_router(store.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                session_id: Some("c8-sse-wire".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();

        let client = reqwest::Client::new();
        let mut resp = client
            .get(format!(
                "http://{addr}/api/dotwork/sessions/{sid}/draft/live-manifest"
            ))
            .header("accept", "text/event-stream")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);

        async fn read_next_sse_json(resp: &mut reqwest::Response) -> serde_json::Value {
            let mut buf = String::new();
            loop {
                let chunk = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    resp.chunk(),
                )
                .await
                .expect("timed out waiting for SSE frame")
                .expect("SSE stream error")
                .expect("SSE stream ended prematurely");
                buf.push_str(&String::from_utf8_lossy(&chunk));
                for line in buf.lines() {
                    if let Some(data) = line.strip_prefix("data:") {
                        let trimmed = data.trim();
                        if !trimmed.is_empty() {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                                return v;
                            }
                        }
                    }
                }
            }
        }

        let first_frame = read_next_sse_json(&mut resp).await;
        assert_eq!(
            first_frame["type"].as_str(),
            Some("replace"),
            "C8 P1-01: initial LiveView SSE frame MUST use serde tag `type: \"replace\"`: {first_frame}"
        );
        assert!(
            first_frame.get("kind").is_none(),
            "C8 P1-01: LiveView SSE frame must NOT emit `kind`: {first_frame}"
        );

        let _ = store.close_session(&sid);
        let _ = store
            .open_session(OpenSessionInput {
                session_id: Some("c8-sse-wire".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();

        let second_frame = read_next_sse_json(&mut resp).await;
        assert_eq!(
            second_frame["type"].as_str(),
            Some("revoke"),
            "C8 P1-01: closing + reopening same session ID MUST emit `type: \"revoke\"` on live SSE stream: {second_frame}"
        );
    }

    if let Some(prev) = prev_locks {
        std::env::set_var("DOTWORK_DEST_LOCKS_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
    }
    if let Some(prev) = prev_hist {
        std::env::set_var("DOTWORK_HISTORY_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_HISTORY_DIR");
    }
}

/// C9 adversarial release gates covering all 8 recommended Codex gates:
/// 1. Restart-first-write (`P0-01`): stale `baseRev=1` rejected immediately after `open_session`
///    WITHOUT calling `live_draft_manifest` or `undo` first
/// 2. Incarnation eviction (`P0-02`): delete + recreate + >32 same-owner edits still blocks delayed
///    same-owner `PcRemove` / `PcReplace` from the old incarnation
/// 3. Private projection (`P0-03` + `P2-03`): legacy private proposal hidden from `snapshot_json`,
///    `read_staging_for_incarnation` (staging LiveView), and `command_applied` durable replay log,
///    and cleanly cleaned up on legacy `variations.discard`
/// 4. Gross disk rewrite barrier (`P0-04`): structurally incompatible disk rewrite blocks delayed
///    legacy `baseRev`-only callers without `baseEpoch`
/// 5. History round trips (`P1-01`, `P1-02`, `P1-04`):
///    - Actor create -> `undo_actor` -> `redo_actor` succeeds cleanly
///    - `Keep V2` -> restart -> `Undo` to `V1` -> restart AGAIN -> `Redo` to `V2`
///    - `design.remove` -> `Undo` restores the full removed `SessionDesign`
#[tokio::test]
async fn c9_adversarial_release_gates() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    let prev_locks = std::env::var("DOTWORK_DEST_LOCKS_DIR").ok();
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    std::env::set_var("DOTWORK_HISTORY_DIR", base.join("hist-c9"));
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", base.join("locks-c9"));

    // Gate 1 (P0-01) + Gate 5b (P1-02):
    // Keep V2 -> close -> reopen -> IMMEDIATELY test stale `baseRev=1` BEFORE any manifest/undo
    // -> MUST be Blocked -> Undo to V1 -> close -> reopen AGAIN -> Redo to V2!
    {
        let proj = base.join("c9-restart-first-write-and-double-restart");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::create_dir_all(proj.join("code")).unwrap();
        fs::write(
            proj.join("project.json"),
            r#"{"format":"dotwork.project","version":1,"id":"c9-r1","title":"C9R1","engine":"html","activeDesignId":"d1","designs":[],"pcDir":"pc","codeDir":"code","pcEntries":[{"id":"card","path":"card.pc","target":"html","label":"Card","active":true}]}"#,
        )
        .unwrap();
        fs::write(
            proj.join("pc/card.pc"),
            "public component Card {\n  render div { text \"v1\" }\n}\n",
        )
        .unwrap();
        fs::write(proj.join("code/app.ts"), "export const v = 1;\n").unwrap();

        let store = make_store(vec![proj.clone()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                session_id: Some("c9-restart-1".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .live_draft_stage_files(
                &sid,
                Some("take/v2"),
                vec![("code/app.ts".into(), "export const v = 2;\n".into())],
                vec![],
                "studio",
                "code v2",
                None,
            )
            .unwrap();
        store
            .live_draft_save(
                &sid,
                Some("take/v2"),
                None,
                true,
                true,
                "studio",
                "keep v2",
            )
            .unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/app.ts")).unwrap(),
            "export const v = 2;\n"
        );
        let _ = store.close_session(&sid);

        // Reopen fresh store: IMMEDIATELY submit stale baseRev=1 write as the VERY FIRST call!
        let store2 = make_store(vec![proj.clone()]);
        let (sid2, open_rev, _) = store2
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                session_id: Some("c9-restart-1".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        assert!(
            open_rev > 1,
            "C9 P0-01: open_session MUST eagerly hydrate authoritative persisted rev (> 1), got {open_rev}"
        );
        let stale_first = store2
            .reconcile_batch(
                &sid2,
                Actor::from_origin("human:stale"),
                "Stale first write",
                Some(1),
                vec![StateOp::PcReplace {
                    path: "card.pc".into(),
                    content: "public component Card {\n  render div { text \"clobber\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(stale_first.status, ReconcileStatus::Blocked { .. }),
            "C9 P0-01: delayed baseRev=1 arriving as the VERY FIRST write after reopen MUST be Blocked: {:?}",
            stale_first.status
        );

        // Undo to V1, close, reopen a THIRD store, and Redo back to V2!
        store2.undo(&sid2).unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/app.ts")).unwrap(),
            "export const v = 1;\n"
        );
        let _ = store2.close_session(&sid2);

        let store3 = make_store(vec![proj.clone()]);
        let (sid3, _, _) = store3
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                session_id: Some("c9-restart-1".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store3.redo(&sid3).unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("code/app.ts")).unwrap(),
            "export const v = 2;\n",
            "C9 P1-02: Keep -> restart -> Undo -> restart -> Redo MUST restore V2 cleanly!"
        );
    }

    // Gate 2 (P0-02) + Gate 3 (P0-03, P2-03) + Gate 4 (P0-04) + Gate 5a/5c (P1-01, P1-04)
    {
        let proj = base.join("c9-incarnation-privacy-gross-roundtrips");
        fs::create_dir_all(proj.join("pc")).unwrap();
        fs::create_dir_all(proj.join("designs")).unwrap();
        let minimal_bundle = r#"{"format":"dotwork.bundle","version":1,"id":"d1","name":"D1","runtimeClass":"portable-gpu","skinHash":"sha256:952b15d27eb3e93ee56a127c2fbf500e15ccea33f7e767aaa00e53327113252c","portableGpu":{"passes":[]},"mixSpace":"srgb","scenes":[{"id":"calm","params":{}}],"passes":[],"output":"main.out"}"#;
        fs::write(proj.join("designs/d1.dotwork"), minimal_bundle).unwrap();
        fs::write(proj.join("designs/d2.dotwork"), minimal_bundle).unwrap();
        fs::write(
            proj.join("project.json"),
            r#"{"format":"dotwork.project","version":1,"id":"c9-main","title":"C9","engine":"html","activeDesignId":"d1","designs":[{"id":"d1","name":"D1","file":"designs/d1.dotwork"},{"id":"d2","name":"D2","file":"designs/d2.dotwork"}],"pcDir":"pc","pcEntries":[{"id":"card","path":"card.pc","target":"html","label":"Card","active":true}]}"#,
        )
        .unwrap();
        fs::write(
            proj.join("pc/card.pc"),
            "public component Card {\n  render div { text \"incA\" }\n}\n",
        )
        .unwrap();

        let store = make_store(vec![proj.clone()]);
        let (sid, rev_start, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..OpenSessionInput::default()
            })
            .unwrap();

        // Gate 2 (P0-02): Same owner deletes & recreates `card.pc`, then performs 35 edits (> 32 ring)
        let del = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:alice"),
                "Delete card",
                None,
                vec![StateOp::PcRemove {
                    path: "card.pc".into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(matches!(del.status, ReconcileStatus::Committed { .. }));
        for i in 0..35 {
            let ed = store
                .reconcile_batch(
                    &sid,
                    Actor::from_origin("human:alice"),
                    &format!("Recreate/edit {i}"),
                    None,
                    vec![StateOp::PcReplace {
                        path: "card.pc".into(),
                        content: format!(
                            "public component Card {{\n  render div {{ text \"incB-{i}\" }}\n}}\n"
                        ),
                    }],
                    ConflictPolicy::RejectOnConflict,
                )
                .unwrap();
            assert!(matches!(ed.status, ReconcileStatus::Committed { .. }));
        }
        // Now replay delayed SAME-OWNER `PcRemove` from old incarnation (`base_rev = rev_start`)!
        let delayed_rm = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:alice"),
                "Delayed stale remove from incA",
                Some(rev_start),
                vec![StateOp::PcRemove {
                    path: "card.pc".into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(delayed_rm.status, ReconcileStatus::Blocked { .. }),
            "C9 P0-02: delayed same-owner PcRemove from old incarnation MUST be Blocked even after >32 edits: {:?}",
            delayed_rm.status
        );
        assert!(
            proj.join("pc/card.pc").is_file(),
            "C9 P0-02: incarnation B card.pc MUST survive delayed incA remove"
        );

        // Gate 3 (P0-03): Private proposal via legacy `variations.upsert` MUST NEVER leak via
        // `snapshot_json`, `read_staging_for_incarnation` (LiveView), live event stream, or
        // channel durable replay!
        let mut live_rx = store.subscribe();
        let (_, snap_after_priv) = store
            .dispatch_command(
                &sid,
                "variations.upsert",
                &serde_json::json!({
                    "variation": {
                        "id": "priv-secret-c9",
                        "label": "TOP_SECRET_DRAFT",
                        "private": true,
                        "codeWrites": { "secret.ts": "export const SECRET = 42;" }
                    }
                }),
                "human:alice",
                None,
            )
            .unwrap();
        assert!(
            !snap_after_priv.to_string().contains("TOP_SECRET_DRAFT"),
            "C9 P0-03: snapshot_json MUST NOT expose private proposal contents!"
        );
        let lv_staging = store.read_staging_for_incarnation(&sid, None).unwrap();
        assert!(
            !lv_staging.proposals.iter().any(|p| p.id == "priv-secret-c9"),
            "C9 P0-03: staging LiveView MUST NOT expose private proposals!"
        );
        while let Ok(ev) = live_rx.try_recv() {
            assert!(
                !ev.payload.to_string().contains("TOP_SECRET_DRAFT"),
                "C9 P0-03: live event broadcast MUST NOT leak private proposal payloads: {ev:?}"
            );
        }
        let bob_hello: dotwork_server::channel::HelloRequest = serde_json::from_value(
            serde_json::json!({ "workspaceId": sid, "lastSeq": 0 }),
        )
        .unwrap();
        let bob_welcome = store
            .join_channel(
                &sid,
                dotwork_server::channel::Principal::local_owner("human:bob"),
                &bob_hello,
            )
            .unwrap();
        assert!(
            !serde_json::to_string(&bob_welcome)
                .unwrap()
                .contains("TOP_SECRET_DRAFT"),
            "C9 P0-03: channel WelcomeResponse (incl. durable replay) MUST NOT leak private proposal payloads!"
        );
        // Clean discard via legacy command
        let _ = store
            .dispatch_command(
                &sid,
                "variations.discard",
                &serde_json::json!({ "variationId": "priv-secret-c9" }),
                "human:alice",
                None,
            )
            .unwrap();

        // Gate 4 (P0-04): Gross disk rewrite MUST block delayed revision-only caller without `baseEpoch`!
        let (pre_gross_rev, _) = store.snapshot(&sid).unwrap();
        let gross_src =
            "public component BrandNewScreen {\n  render section {\n    h1 { text \"Rewritten\" }\n    p { text \"Completely different structure\" }\n  }\n}\n";
        fs::write(proj.join("pc/card.pc"), gross_src).unwrap();
        let disk_res = store
            .ingest_disk_pc_change(&sid, "card.pc", gross_src, false)
            .unwrap();
        assert!(
            disk_res.epoch_bumped,
            "Expected structurally incompatible rewrite to trigger gross rewrite epoch bump"
        );
        let stale_rev_only = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:bob"),
                "Stale rev-only remove after gross rewrite",
                Some(pre_gross_rev),
                vec![StateOp::PcRemove {
                    path: "card.pc".into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(
            matches!(stale_rev_only.status, ReconcileStatus::Blocked { .. }),
            "C9 P0-04: delayed baseRev-only op MUST be Blocked after gross disk rewrite: {:?}",
            stale_rev_only.status
        );

        // Gate 5a (P1-01): Actor creates `fresh.pc` -> `undo_actor` -> `redo_actor` MUST SUCCEED!
        let create_fresh = store
            .reconcile_batch(
                &sid,
                Actor::from_origin("human:carol"),
                "Create fresh.pc",
                None,
                vec![StateOp::PcReplace {
                    path: "fresh.pc".into(),
                    content: "public component Fresh {\n  render div { text \"fresh\" }\n}\n"
                        .into(),
                }],
                ConflictPolicy::RejectOnConflict,
            )
            .unwrap();
        assert!(matches!(create_fresh.status, ReconcileStatus::Committed { .. }));
        assert!(proj.join("pc/fresh.pc").is_file());

        let undo_fresh = store
            .undo_actor(&sid, Actor::from_origin("human:carol"))
            .unwrap()
            .expect("carol undoable");
        assert!(matches!(undo_fresh.status, ReconcileStatus::Committed { .. }));
        assert!(!proj.join("pc/fresh.pc").exists());

        let redo_fresh = store
            .redo_actor(&sid, Actor::from_origin("human:carol"))
            .unwrap()
            .expect("carol redoable");
        assert!(
            matches!(redo_fresh.status, ReconcileStatus::Committed { .. }),
            "C9 P1-01: legitimate create -> undo_actor -> redo_actor MUST succeed (not self-block!): {:?}",
            redo_fresh.status
        );
        assert!(
            proj.join("pc/fresh.pc").is_file(),
            "C9 P1-01: fresh.pc MUST exist on disk after redo_actor!"
        );

        // Gate 5c (P1-04): `design.remove` -> `Undo` MUST restore the full removed `SessionDesign`!
        let (_, snap_removed) = store
            .dispatch_command(
                &sid,
                "design.remove",
                &serde_json::json!({ "designId": "d1" }),
                "human:alice",
                None,
            )
            .unwrap();
        let ids_after_rm: Vec<&str> = snap_removed["designs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["id"].as_str())
            .collect();
        assert_eq!(ids_after_rm, vec!["d2"]);

        let (_, snap_restored) = store.undo(&sid).unwrap();
        let ids_after_undo: Vec<&str> = snap_restored["designs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["id"].as_str())
            .collect();
        assert!(
            ids_after_undo.contains(&"d1") && ids_after_undo.contains(&"d2"),
            "C9 P1-04: Undo of design.remove MUST reconstruct removed design d1, got {ids_after_undo:?}"
        );
        assert_eq!(snap_restored["activeDesignId"].as_str(), Some("d1"));
    }

    if let Some(prev) = prev_locks {
        std::env::set_var("DOTWORK_DEST_LOCKS_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
    }
    if let Some(prev) = prev_hist {
        std::env::set_var("DOTWORK_HISTORY_DIR", prev);
    } else {
        std::env::remove_var("DOTWORK_HISTORY_DIR");
    }
}

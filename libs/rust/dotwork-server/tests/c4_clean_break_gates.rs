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

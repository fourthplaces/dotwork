//! Phase 5 integration gates (per `docs/plans/clean-room-organ-blueprint.md`):
//! - Gates A5 & B7: Two-Class Preview Separation (`PreviewCache` retires Class B runtime viewport
//!   heartbeats from Merkle `live_docs` / `live_tree_sha256` / `main_rev` while preserving Class A
//!   authored `preview.png` attachments!).
//! - Gate E2: Stale-CAS `NavigateMainPlan` fails closed BEFORE mutating host files (eliminating
//!   split-brain host write + warning), paired with explicit non-clobbering
//!   `SessionStore::refresh_from_cas`.
//! - Gate B9: `RemoteArchiveExport` destination fingerprint verification under host-global leaf locks.
//! - Planner #13 (`ArtifactStorePlan`) leaf-locked persistence & complete 15-entry planner inventory.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_server::mutation::{
    planner_inventory_complete, write_artifact_files_locked, write_remote_export_checked,
    MutationPlannerKind,
};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::streaming::PreviewCache;
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider, ParticipantKind, ParticipantPresence};
use dotwork_workspace_core::Invalidation;
use dotwork_workspace_store::sha256_hex;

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
            "id": "p5-proj",
            "title": "P5 Proj",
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
fn p5_gates_a5_b7_runtime_preview_cache_never_mutates_merkle_tree_or_rev() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let proj = base.join("proj-preview");
    write_project(&proj);

    let store = make_store(vec![base.clone()]);
    let (sid, initial_rev, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    let tree_before = store.history_beats(&sid).unwrap()["liveTreeSha256"]
        .as_str()
        .unwrap()
        .to_string();

    // Class B runtime viewport heartbeat via `update_presence_with_preview`
    let png_bytes = b"\x89PNG\r\n\x1a\nFAKE_RUNTIME_VIEWPORT_FRAME_1".to_vec();
    let _ = store
        .update_presence(
            &sid,
            ParticipantPresence {
                id: "human:alice".into(),
                connection_id: None,
                kind: ParticipantKind::Human,
                name: "Alice".into(),
                focus: None,
                activity: None,
                updated_at_ms: 1700000000000,
                ttl_ms: Some(60_000),
            },
            Some(png_bytes.clone()),
        )
        .unwrap();

    // Class B runtime capture via `preview.set` room command
    let b64 = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        b"\x89PNG\r\n\x1a\nFAKE_RUNTIME_VIEWPORT_FRAME_2",
    );
    let _ = store
        .dispatch_command(
            &sid,
            "preview.set",
            &serde_json::json!({ "pngBase64": b64 }),
            "studio",
            None,
        )
        .unwrap();

    // Gate A5 & B7: `live_tree_sha256` and `main_rev` MUST NOT have mutated!
    let beats_after = store.history_beats(&sid).unwrap();
    assert_eq!(
        beats_after["liveTreeSha256"].as_str(),
        Some(tree_before.as_str()),
        "Gate A5: Class B runtime viewport captures MUST NEVER mutate live_tree_sha256!"
    );
    assert_eq!(
        store.snapshot(&sid).unwrap().0,
        initial_rev,
        "Gate A5: Class B runtime viewport captures MUST NEVER bump main_rev!"
    );

    // Audience-scoped PreviewCache isolation & eviction test
    let cache = PreviewCache::new();
    cache.put(1, "public", "main", "tree-1", b"pub-img");
    cache.put(1, "http:alice:Editor", "take/priv", "tree-2", b"alice-img");
    assert_eq!(
        cache.get(1, "public", "main", "tree-1").as_deref(),
        Some(&b"pub-img"[..])
    );
    assert!(cache.get(1, "public", "take/priv", "tree-2").is_none());
    cache.evict_audience("http:alice:Editor");
    assert!(cache
        .get(1, "http:alice:Editor", "take/priv", "tree-2")
        .is_none());
    assert_eq!(
        cache.get(1, "public", "main", "tree-1").as_deref(),
        Some(&b"pub-img"[..])
    );
}

#[test]
fn p5_gate_e2_stale_navigate_fails_closed_before_host_write_and_refresh_from_cas_recovers() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let hist_dir = base.join("hist-e2");
    let locks_dir = base.join("locks-e2");
    let proj = base.join("proj-e2");
    fs::create_dir_all(&hist_dir).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);
    write_project(&proj);

    // Session A stages & Keeps v1 onto main (CAS gen 1 -> gen 2), then Session B opens (gen 2)
    // and stages a sibling Take (advancing CAS on disk to gen 3!).
    let store_a = make_store(vec![base.clone()]);
    let (sid_a, _, _) = store_a
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    store_a
        .live_draft_stage_files(
            &sid_a,
            None,
            vec![(
                "pc/a.pc".into(),
                "target html\npublic component A { render div { text \"v1-kept\" } }\n".into(),
            )],
            Vec::new(),
            "alice",
            "stage v1",
            None,
        )
        .unwrap();
    store_a
        .live_draft_save(&sid_a, None, None, true, false, "alice", "keep v1")
        .unwrap();

    let store_b = make_store(vec![base.clone()]);
    let (sid_b, _, _) = store_b
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    store_b
        .live_draft_stage_files(
            &sid_b,
            Some("take/from-b"),
            vec![(
                "pc/a.pc".into(),
                "target html\npublic component A { render div { text \"b-take\" } }\n".into(),
            )],
            Vec::new(),
            "bob",
            "bob advances CAS gen",
            None,
        )
        .unwrap();

    // Now Session A has stale CAS gen (< B's disk CAS gen). Calling Undo MUST fail closed BEFORE
    // mutating `proj/pc/a.pc` on disk (Phase 0 Behavioral Migration Ledger ruling)!
    let undo_err = store_a
        .undo(&sid_a)
        .err()
        .expect("Gate E2: stale-CAS Undo MUST fail closed before mutating host files!");
    assert!(
        undo_err.contains("updated by another session"),
        "expected StaleCasGen error, got: {undo_err}"
    );
    let disk_after_rejected_undo = fs::read_to_string(proj.join("pc/a.pc")).unwrap();
    assert!(
        disk_after_rejected_undo.contains("v1-kept"),
        "Gate E2: rejected stale Undo MUST NOT have reverted host file `pc/a.pc`!"
    );

    // Now Session A explicitly invokes non-clobbering `refresh_from_cas`: reloads the latest
    // locked generation & `take/from-b` cleanly without closing/reopening!
    let outbox_a = store_a.session_outbox(&sid_a).unwrap();
    let mut inv_rx = outbox_a.subscribe_invalidations();
    let refreshed = store_a.refresh_from_cas(&sid_a).unwrap();
    assert_eq!(refreshed["refreshed"].as_bool(), Some(true));
    assert!(
        matches!(inv_rx.try_recv().ok(), Some(Invalidation::RefChanged { .. })),
        "refresh_from_cas must emit Invalidation::RefChanged"
    );
    // And after refresh, Session A's Undo now succeeds cleanly!
    store_a
        .undo(&sid_a)
        .expect("Undo must succeed cleanly after refresh_from_cas");
    assert!(fs::read_to_string(proj.join("pc/a.pc"))
        .unwrap()
        .contains("v0"));

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}

#[test]
fn p5_gate_b9_remote_export_checked_artifact_store_locked_and_planner_inventory() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let locks_dir = tmp.path().join("locks-b9");
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);

    // Gate B9: RemoteArchiveExport validates destination prior fingerprint under host-global locks
    let dst = tmp.path().join("exports/demo.dotproj");
    let fp1 = write_remote_export_checked(
        &dst,
        b"archive-v1",
        Some(dotwork_workspace_store::MISSING_DISK_FP),
    )
    .expect("initial export succeeds");
    assert_eq!(fp1, sha256_hex(b"archive-v1"));

    // Concurrent external modification on disk -> stale expected_prior_fp MUST fail closed!
    fs::write(&dst, b"external-v2").unwrap();
    let err = write_remote_export_checked(&dst, b"archive-v3", Some(&fp1))
        .err()
        .expect("Gate B9: stale remote export MUST fail closed");
    assert!(err.contains("changed on disk"), "got: {err}");
    assert_eq!(fs::read(&dst).unwrap(), b"external-v2");

    // Planner #13 (`ArtifactStorePlan`): leaf-locked durable write
    let art_bin = tmp.path().join("artifacts/blob.bin");
    let art_meta = tmp.path().join("artifacts/blob.meta.json");
    write_artifact_files_locked(&[
        (art_bin.clone(), b"raw-artifact-bytes".to_vec()),
        (art_meta.clone(), br#"{"digest":"abc"}"#.to_vec()),
    ])
    .expect("locked artifact persistence succeeds");
    assert_eq!(fs::read(&art_bin).unwrap(), b"raw-artifact-bytes");
    assert_eq!(fs::read(&art_meta).unwrap(), br#"{"digest":"abc"}"#);

    // Complete 13-planner + 2 save/export inventory check
    let inv = planner_inventory_complete();
    assert_eq!(inv.len(), 15);
    assert!(MutationPlannerKind::KeepTakePlan.is_cas_head_owned());
    assert!(!MutationPlannerKind::ReconcilePlan.is_cas_head_owned());
    assert!(MutationPlannerKind::ReconcilePlan.requires_persist_lock_for_host_or_cas());
    assert!(!MutationPlannerKind::ArtifactStorePlan.requires_persist_lock_for_host_or_cas());

    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}

//! Phase 3 server startup & lock gates (Contract 3.2 & Behavioral Migration Ledger):
//! - Gate A1: Stage-only 1-entry `undo_stack` exact resume at `open_session` (`ResumedExact`),
//!   plus 1-entry offline-divergence negative control (`ReconstructedOfflineDisk`).
//! - Gate F1b: Offline-disk graft at `open_session` preserves private Take `RefVisibility`,
//!   `BeatVisibility`, `author`, `label`, and `notes`.
//! - Gate B2: `open_session` fails closed (`Err`) on corrupt crash-recovery priors, while opening
//!   cleanly (`Ok` with `StartupDisposition::CorruptStore`) on corrupt `head.json` and failing
//!   closed on subsequent draft writes & non-`main` reads.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_server::history_engine::store::{BeatNote, GraphHistoryStore};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider};
use dotwork_workspace_core::{BeatVisibility, RefVisibility};
use dotwork_workspace_store::StartupDisposition;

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
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

fn write_minimal_project(proj: &Path, card_text: &str) {
    fs::create_dir_all(proj.join("pc")).unwrap();
    fs::write(
        proj.join("pc/card.pc"),
        format!("target html\npublic component Card {{ render div {{ text \"{card_text}\" }} }}\n"),
    )
    .unwrap();
    fs::write(
        proj.join("project.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p3-proj",
            "title": "P3 Proj",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn p3_gate_a1_and_f1b_stage_only_exact_resume_and_offline_private_graft() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let hist_dir = base.join("hist-a1");
    let locks_dir = base.join("locks-a1");
    let proj = base.join("proj");
    fs::create_dir_all(&hist_dir).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);

    write_minimal_project(&proj, "v0");

    // 1. Open fresh -> StartupDisposition::FreshNoHead
    let store1 = make_store(vec![base.clone()]);
    let (sid1, _, _) = store1
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        store1.session_startup_disposition(&sid1),
        Some(StartupDisposition::FreshNoHead)
    );

    // Stage a Take WITHOUT mutating main (1-entry undo_stack!) and mark it ActorPrivate.
    store1
        .live_draft_stage_files(
            &sid1,
            Some("take/private-stage"),
            vec![(
                "pc/card.pc".into(),
                "target html\npublic component Card { render div { text \"priv-v1\" } }\n".into(),
            )],
            Vec::new(),
            "alice",
            "alice-stage-only",
            None,
        )
        .unwrap();
    let persist_dir = find_live_draft_dir(&hist_dir).expect("live-draft dir");
    let mut persisted = GraphHistoryStore::load_from_dir_with_meta(&persist_dir).unwrap();
    assert_eq!(
        persisted.store.undo_stack().len(),
        1,
        "Stage-only workspace must have 1-entry undo_stack"
    );
    let take_bid = persisted
        .store
        .refs()
        .get("take/private-stage")
        .unwrap()
        .clone();
    persisted.store.set_ref_visibility(
        "take/private-stage",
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
    assert!(persisted.store.add_beat_note(
        &take_bid,
        BeatNote {
            id: "n-priv".into(),
            author: "alice".into(),
            at_ms: 1700000009999,
            text: "strictly private".into(),
            source_id: None,
            path: None,
        }
    ));
    persisted
        .store
        .save_to_dir_with_meta(&persist_dir, Some(&persisted.draft_meta))
        .unwrap();
    drop(store1);

    // 2. Gate A1 (exact resume): Reopen with matching disk -> MUST classify as `ResumedExact`!
    let store2 = make_store(vec![base.clone()]);
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    assert!(
        matches!(
            store2.session_startup_disposition(&sid2),
            Some(StartupDisposition::ResumedExact { .. })
        ),
        "Gate A1: stage-only 1-entry undo_stack with matching disk MUST classify as ResumedExact, got {:?}",
        store2.session_startup_disposition(&sid2)
    );
    drop(store2);

    // 3. Gate A1 negative control + Gate F1b (offline divergence):
    //    Mutate `pc/card.pc` offline -> reopen MUST classify as `ReconstructedOfflineDisk` AND
    //    preserve private Take's visibility, author, label, and notes immediately at open!
    fs::write(
        proj.join("pc/card.pc"),
        "target html\npublic component Card { render div { text \"offline-ide-edit\" } }\n",
    )
    .unwrap();
    let store3 = make_store(vec![base.clone()]);
    let (sid3, _, _) = store3
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    match store3.session_startup_disposition(&sid3) {
        Some(StartupDisposition::ReconstructedOfflineDisk {
            grafted_take_refs, ..
        }) => {
            assert!(
                grafted_take_refs.contains(&"take/private-stage".to_string()),
                "expected grafted private take ref, got {grafted_take_refs:?}"
            );
        }
        other => panic!(
            "Gate A1/F1b: offline divergence MUST classify as ReconstructedOfflineDisk, got {other:?}"
        ),
    }

    // Phase 6: public `history_beats` hides the grafted ActorPrivate beat; trusted-local reader sees full metadata.
    let public_beats = store3.history_beats(&sid3).unwrap();
    assert!(
        !public_beats["beats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["label"].as_str() == Some("alice-stage-only")),
        "public history_beats must hide grafted ActorPrivate beat"
    );
    let local_reader = store3.trusted_local_reader_context(&sid3).unwrap();
    let beats = store3
        .history_beats_for_reader(&sid3, &local_reader)
        .unwrap();
    let grafted = beats["beats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["label"].as_str() == Some("alice-stage-only"))
        .expect("grafted beat must preserve label");
    assert_eq!(grafted["author"].as_str(), Some("alice"));
    assert_eq!(grafted["visibility"]["kind"].as_str(), Some("actorPrivate"));
    assert_eq!(grafted["visibility"]["owner"].as_str(), Some("alice"));
    assert_eq!(grafted["notes"][0]["text"].as_str(), Some("strictly private"));

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}

#[test]
fn p3_gate_b2_recovery_failure_rejects_open_while_corrupt_head_opens_fail_closed() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let hist_dir = base.join("hist-b2");
    let locks_dir = base.join("locks-b2");
    let proj = base.join("proj");
    fs::create_dir_all(&hist_dir).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);

    write_minimal_project(&proj, "v0");

    // Open once so persist_dir exists, then close.
    let store1 = make_store(vec![base.clone()]);
    let _ = store1
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .unwrap();
    let persist_dir = find_live_draft_dir(&hist_dir).expect("persist_dir created at open");
    drop(store1);

    // 1. Corrupt `head.json` (no pending disk-tx) -> `open_session` MUST succeed with
    //    `StartupDisposition::CorruptStore`, and draft writes/reads MUST fail closed!
    fs::write(persist_dir.join("head.json"), b"{ not valid json").unwrap();
    let store2 = make_store(vec![base.clone()]);
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .expect("CorruptStore must still allow open_session");
    assert!(
        matches!(
            store2.session_startup_disposition(&sid2),
            Some(StartupDisposition::CorruptStore { .. })
        ),
        "expected CorruptStore disposition, got {:?}",
        store2.session_startup_disposition(&sid2)
    );
    assert!(
        store2.live_draft_manifest(&sid2, None).is_err(),
        "CorruptStore must fail closed on live_draft_manifest"
    );
    assert!(
        store2.history_beats(&sid2).is_err(),
        "CorruptStore must fail closed on history_beats"
    );
    drop(store2);

    // 2. Corrupt crash-recovery journal (`disk-tx/pending.json`) -> `open_session` MUST return `Err`!
    let _ = fs::remove_file(persist_dir.join("head.json"));
    let tx_dir = persist_dir.join("disk-tx");
    fs::create_dir_all(&tx_dir).unwrap();
    fs::write(tx_dir.join("pending.json"), b"{ corrupt pending journal").unwrap();
    let store3 = make_store(vec![base.clone()]);
    let err = store3
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .err()
        .expect("Gate B2: corrupt crash-recovery journal MUST reject open_session!");
    assert!(!err.is_empty());

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}

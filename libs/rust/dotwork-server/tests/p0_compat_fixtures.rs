//! Phase 0 Frozen Compatibility Fixture Corpus (baseline `f46bbeb4`).
//!
//! Pins the golden v1 CAS serialization contract, the frozen `f46bbeb4` v1 `head.json`
//! decoder (used to prove Gate C3 downgrade safety against structural v2 `refsV2` heads),
//! stage-only 1-entry `undo_stack` persistence, corrupt-store read fail-closed behavior,
//! and sibling-session hydration before Phases 1–7 modify persistence or coordinator internals.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use dotwork_server::history_engine::{GraphHistoryStore, TreeSnapshot, MAIN_REF};
use dotwork_server::sessions::{OpenSessionInput, SessionStore, LIVE_BAR_DEFAULT_REF};
use dotwork_server::workspace_store::{DocKind, DocRef, ProjectMetaState, RetentionPolicy};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider};
use serde::Deserialize;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn make_store(roots: Vec<std::path::PathBuf>) -> Arc<SessionStore> {
    let s = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    s.set_allowed_roots(roots);
    s
}

/// Frozen `f46bbeb4` v1 `head.json` decoder (`history_engine/persist.rs:1034–1080`).
/// NEVER relax this parser: it represents the real already-shipped binary that Gate C3
/// guarantees must reject v2 `refsV2` heads fail-closed instead of stripping visibility fields.
fn decode_frozen_f46bbeb4_v1_head(head_raw: &[u8]) -> Result<BTreeMap<String, String>, String> {
    #[derive(Deserialize)]
    struct FrozenV1HeadMeta {
        #[serde(default)]
        generation: u64,
        #[serde(default)]
        #[allow(dead_code)]
        journal_file: Option<String>,
        live_beat_id: String,
        #[allow(dead_code)]
        live_tree_sha256: String,
        #[serde(default)]
        refs: Option<BTreeMap<String, String>>,
        #[allow(dead_code)]
        undo_stack: Vec<String>,
        #[allow(dead_code)]
        undo_cursor: usize,
        #[allow(dead_code)]
        rev: u64,
        #[allow(dead_code)]
        next_seq: u64,
        #[serde(default)]
        #[allow(dead_code)]
        committed_journal_bytes: Option<u64>,
    }

    let head: FrozenV1HeadMeta =
        serde_json::from_slice(head_raw).map_err(|e| format!("parse head.json: {e}"))?;
    let mut refs = match head.refs {
        Some(map) => map,
        None if head.generation > 0 => {
            return Err(
                "corrupt head.json: missing required `refs` map on generation-stamped head"
                    .to_string(),
            );
        }
        None => BTreeMap::new(),
    };
    if let Some(main_beat) = refs.get(MAIN_REF) {
        if main_beat != &head.live_beat_id {
            return Err(format!(
                "corrupt head.json: refs[\"main\"] (`{main_beat}`) disagrees with live_beat_id (`{}`)",
                head.live_beat_id
            ));
        }
    } else if head.generation > 0 {
        return Err(
            "corrupt head.json: modern `refs` map is missing required `main` entry".to_string(),
        );
    } else {
        refs.insert(MAIN_REF.to_string(), head.live_beat_id.clone());
    }
    Ok(refs)
}

fn find_head_json(hist_dir: &Path) -> Option<std::path::PathBuf> {
    for entry in fs::read_dir(hist_dir).ok()? {
        let p = entry.ok()?.path().join("live-draft").join("head.json");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[test]
fn p0_golden_v1_tree_snapshot_hash_and_frozen_f46bbeb4_downgrade_guard() {
    // 1. Pin exact v1 `TreeSnapshot` canonical JSON & SHA-256 hash so Phase 2 schema additions
    //    (`DesignMembership::LegacyUnspecified`, etc.) NEVER alter legacy CAS tree digests!
    let mut docs = BTreeMap::new();
    docs.insert(
        "pc/button.pc".to_string(),
        DocRef {
            kind: DocKind::Text,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_string(),
            media_type: "text/x-paperclip".to_string(),
            bytes_len: 5,
            retention: RetentionPolicy::Versioned,
        },
    );
    let snap = TreeSnapshot {
        docs,
        meta: ProjectMetaState {
            engine: Some("html".to_string()),
            render_module_id: Some("M0".to_string()),
            active_design_id: "d1".to_string(),
            last_style_id: None,
            pc_entries: Vec::new(),
            design_states: BTreeMap::new(),
            design_membership: Default::default(),
        },
    };
    let serialized = serde_json::to_string(&snap).expect("serialize v1 TreeSnapshot");
    let expected_json = r#"{"docs":{"pc/button.pc":{"kind":"text","sha256":"2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824","mediaType":"text/x-paperclip","bytesLen":5,"retention":"versioned"}},"meta":{"engine":"html","renderModuleId":"M0","activeDesignId":"d1","pcEntries":[],"designStates":{}}}"#;
    assert_eq!(
        serialized, expected_json,
        "Golden v1 TreeSnapshot serialization MUST remain byte-identical across Phase 2!"
    );
    let digest = snap.compute_hash();
    let roundtrip: TreeSnapshot =
        serde_json::from_str(expected_json).expect("deserialize golden v1 TreeSnapshot");
    assert_eq!(
        roundtrip.compute_hash(),
        digest,
        "Golden v1 TreeSnapshot roundtrip digest MUST match exactly"
    );

    // 2. Prove the frozen `f46bbeb4` v1 decoder accepts v1 heads (both gen > 0 with `refs` and
    //    empty legacy gen == 0 without `refs`) AND strictly REJECTS structural v2 `refsV2` heads!
    let v1_head = serde_json::json!({
        "generation": 1,
        "live_beat_id": "b-1",
        "live_tree_sha256": digest,
        "refs": { "main": "b-1" },
        "undo_stack": ["b-1"],
        "undo_cursor": 0,
        "rev": 1,
        "next_seq": 1
    });
    let decoded_v1 =
        decode_frozen_f46bbeb4_v1_head(&serde_json::to_vec(&v1_head).unwrap()).expect("v1 ok");
    assert_eq!(decoded_v1.get(MAIN_REF).map(String::as_str), Some("b-1"));

    let legacy_gen0_head = serde_json::json!({
        "generation": 0,
        "live_beat_id": "b-1",
        "live_tree_sha256": digest,
        "undo_stack": ["b-1"],
        "undo_cursor": 0,
        "rev": 1,
        "next_seq": 1
    });
    let decoded_gen0 = decode_frozen_f46bbeb4_v1_head(&serde_json::to_vec(&legacy_gen0_head).unwrap())
        .expect("legacy gen 0 ok");
    assert_eq!(decoded_gen0.get(MAIN_REF).map(String::as_str), Some("b-1"));

    let v2_head_refs_v2_only = serde_json::json!({
        "schemaVersion": 2,
        "generation": 2,
        "live_beat_id": "b-2",
        "live_tree_sha256": digest,
        "refsV2": {
            "main": { "beat_id": "b-2", "visibility": "Public" },
            "take/private": { "beat_id": "b-3", "visibility": { "ActorPrivate": { "owner": "alice" } } }
        },
        "undo_stack": ["b-1", "b-2"],
        "undo_cursor": 1,
        "rev": 2,
        "next_seq": 3
    });
    let downgrade_err =
        decode_frozen_f46bbeb4_v1_head(&serde_json::to_vec(&v2_head_refs_v2_only).unwrap())
            .expect_err("Frozen f46bbeb4 v1 reader MUST fail closed on v2 refsV2 head (Gate C3)");
    assert!(
        downgrade_err.contains("missing required `refs` map"),
        "expected missing refs rejection, got: {downgrade_err}"
    );
}

#[test]
fn p0_stage_only_reopen_sibling_hydration_and_corrupt_read_fixtures() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    let prev_locks = std::env::var("DOTWORK_DEST_LOCKS_DIR").ok();
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let hist_dir = base.join("hist-p0");
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", base.join("locks-p0"));

    let proj = base.join("p0-proj");
    fs::create_dir_all(proj.join("pc")).unwrap();
    let button_v1 = "target html\npublic component Button { render div { text \"v1\" } }\n";
    let button_v2 = "target html\npublic component Button { render div { text \"v2\" } }\n";
    fs::write(proj.join("pc/button.pc"), button_v1).unwrap();

    // 1. Open sibling sessions A & B before any CAS head exists.
    let store_a = make_store(vec![base.clone()]);
    let store_b = make_store(vec![base.clone()]);
    let (sid_a, _, _) = store_a
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .expect("open A");
    let (sid_b, _, _) = store_b
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .expect("open B");

    // 2. Session A stages a Take WITHOUT modifying main (stage-only CAS, 1-entry undo_stack!).
    store_a
        .live_draft_stage_files(
            &sid_a,
            None,
            vec![("pc/button.pc".to_string(), button_v2.to_string())],
            Vec::new(),
            "live-bar",
            "Stage button v2",
            None,
        )
        .expect("stage A");

    let head_path = find_head_json(&hist_dir).expect("head.json created on stage");
    let loaded = GraphHistoryStore::load_from_dir_with_meta(head_path.parent().unwrap())
        .expect("load stage-only CAS");
    assert_eq!(loaded.generation, 1);
    assert_eq!(
        loaded.store.undo_stack().len(),
        1,
        "Stage-only CAS fixture must have 1-entry undo_stack"
    );
    assert!(loaded.store.refs().contains_key(LIVE_BAR_DEFAULT_REF));

    // 3. Sibling session B hydrates on first draft manifest read and sees A's Take!
    let m_b = store_b
        .live_draft_manifest(&sid_b, None)
        .expect("sibling B manifest read");
    assert_eq!(
        m_b["hasDraft"], true,
        "Sibling B must hydrate generation 1 on first draft read: {m_b}"
    );

    // 4. Fresh session C reopens the stage-only CAS store and sees the Take intact.
    let store_c = make_store(vec![base.clone()]);
    let (sid_c, _, _) = store_c
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .expect("open C");
    let m_c = store_c
        .live_draft_manifest(&sid_c, None)
        .expect("reopen C manifest");
    assert_eq!(m_c["hasDraft"], true, "Reopened stage-only CAS must preserve Take: {m_c}");

    // 5. Corrupt `head.json` -> fresh session D MUST still open (`Ok`), while draft manifest
    //    read MUST fail closed returning the corruption error!
    fs::write(&head_path, b"{corrupt json").unwrap();
    let store_d = make_store(vec![base.clone()]);
    let (sid_d, _, _) = store_d
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..Default::default()
        })
        .expect("open D must succeed even on corrupt head.json");
    let corrupt_err = store_d
        .live_draft_manifest(&sid_d, None)
        .expect_err("corrupt head.json must fail closed on draft manifest read");
    assert!(
        corrupt_err.contains("head.json"),
        "expected head.json corruption error, got: {corrupt_err}"
    );

    match prev_hist {
        Some(v) => std::env::set_var("DOTWORK_HISTORY_DIR", v),
        None => std::env::remove_var("DOTWORK_HISTORY_DIR"),
    }
    match prev_locks {
        Some(v) => std::env::set_var("DOTWORK_DEST_LOCKS_DIR", v),
        None => std::env::remove_var("DOTWORK_DEST_LOCKS_DIR"),
    }
}

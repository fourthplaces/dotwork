//! Phase 2 integration gates (per `docs/plans/clean-room-organ-blueprint.md`):
//! - Gates A6 & A7: Canonical reachability closure (`DesignMembership::Explicit` + nested MIME
//!   `SlotAssetRef`, `PublishedBlob`, `CompanionFileState::Generated`) across save, compaction GC,
//!   `OwnedTreeView::to_owned_view()`, and fail-closed missing-blob load.
//! - Gates C1 & F2: Public/private compaction disclosure split, `AuthorizedReachability`, and
//!   `HistoryBeat::projected_for_reader` redaction across `EdgeDisclosure::PrivateProvenance`.
//! - Gate C3: All 5 structural v2 `head.json` (`refsV2`, omitting `refs`) triggers, frozen
//!   `f46bbeb4` v1 downgrade fail-closed check, `refs` XOR `refsV2` mutual exclusion, and
//!   `CompanionFileState::Absent` staying v1.
//! - Gate B11: Durable `history_bookmark_beat` / `history_add_beat_note` via
//!   `AnnotationMutationRecord` surviving subsequent incremental appends and restart.
//! - Gate F1a: Private Take graft across restart preserving `RefVisibility`, `BeatVisibility`,
//!   `author`, `by`, `label`, and `notes`.
//! - UID-keyed 3-way catalog merge for `DesignMembership::Explicit`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_server::history_engine::compose::three_way_merge_project_meta;
use dotwork_server::history_engine::persist::{
    acquire_persist_lock, PersistedDraftMeta, PersistedHostDiskProvenance,
};
use dotwork_server::history_engine::store::{
    BeatKind, BeatNote, GraphHistoryStore, HistoryOp, MAIN_REF,
};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::workspace_store::{
    DocOp, ProjectMetaState, RetentionPolicy, WorkspaceTransaction,
};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider};
use dotwork_workspace_core::{
    AuthorizedReachability, BeatVisibility, ChannelPolicy, CompanionFileState, DesignMemberRef,
    DesignMembership, EdgeDisclosure, ReaderAuth, ReaderContext, RefVisibility, SlotAssetRef,
};
use serde::Deserialize;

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

fn actor_ctx(principal: &str) -> ReaderContext {
    ReaderContext {
        authority_instance_id: "test-auth".into(),
        workspace_incarnation: 1,
        auth: ReaderAuth::VerifiedHttpPrincipal {
            principal_id: principal.into(),
            policy: ChannelPolicy::Editor,
        },
    }
}

/// Frozen `f46bbeb4` v1 `head.json` decoder — MUST fail closed on every structural v2 `refsV2` head!
fn decode_frozen_f46bbeb4_v1_head(head_raw: &[u8]) -> Result<BTreeMap<String, String>, String> {
    #[derive(Deserialize)]
    struct FrozenV1HeadMeta {
        #[serde(default)]
        generation: u64,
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
    }
    let head: FrozenV1HeadMeta =
        serde_json::from_slice(head_raw).map_err(|e| format!("parse head.json: {e}"))?;
    let mut refs = match head.refs {
        Some(map) => map,
        None if head.generation > 0 => {
            return Err("corrupt head.json: missing required `refs` map".into());
        }
        None => BTreeMap::new(),
    };
    if let Some(main_beat) = refs.get(MAIN_REF) {
        if main_beat != &head.live_beat_id {
            return Err("main disagrees with live_beat_id".into());
        }
    } else if head.generation > 0 {
        return Err("missing required `main` entry".into());
    } else {
        refs.insert(MAIN_REF.to_string(), head.live_beat_id.clone());
    }
    Ok(refs)
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dotwork-p2-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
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

fn base_meta() -> ProjectMetaState {
    ProjectMetaState {
        engine: Some("html".into()),
        render_module_id: Some("M0".into()),
        active_design_id: "d1".into(),
        last_style_id: None,
        pc_entries: Vec::new(),
        design_states: BTreeMap::new(),
        design_membership: DesignMembership::LegacyUnspecified,
    }
}

fn new_base_store() -> GraphHistoryStore {
    let mut store = GraphHistoryStore::new(base_meta());
    let mut tx = WorkspaceTransaction::new("u:alice", "user", "init");
    tx.ops.push(DocOp::PutText {
        path: "pc/card.pc".into(),
        content: "public component Card { render div { text \"v0\" } }\n".into(),
        media_type: Some("text/x-paperclip".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
    store
}

fn assert_head_is_v2_and_blocks_v1(dir: &Path, trigger_name: &str) {
    let raw = fs::read(dir.join("head.json")).expect("read head.json");
    let v: serde_json::Value = serde_json::from_slice(&raw).expect("parse head.json");
    assert_eq!(
        v.get("schemaVersion").and_then(|x| x.as_u64()),
        Some(2),
        "[{trigger_name}] expected schemaVersion == 2"
    );
    assert!(
        v.get("refsV2").is_some(),
        "[{trigger_name}] expected `refsV2` in v2 head.json"
    );
    assert!(
        v.get("refs").is_none(),
        "[{trigger_name}] v2 head.json MUST omit legacy `refs`"
    );
    assert!(
        decode_frozen_f46bbeb4_v1_head(&raw).is_err(),
        "[{trigger_name}] frozen f46bbeb4 v1 decoder MUST fail closed on v2 head.json"
    );
}

#[test]
fn p2_gates_a6_a7_reachability_owned_view_gc_and_fail_closed_load() {
    let dir = temp_dir("a6-a7");
    let mut store = new_base_store();

    let (asset_sha, _) = store.blob_store_mut().put(b"design-asset-binary-payload-v1");
    let (slot_sha, _) = store.blob_store_mut().put(b"slot-thumbnail-png-payload-v1");
    let (pub_blob_sha, _) = store.blob_store_mut().put(b"published-host-image-bytes");
    let (comp_sha, _) = store.blob_store_mut().put(b"generated-companion-code-v1");

    let mut slot_assets = BTreeMap::new();
    slot_assets.insert(
        "thumb".into(),
        SlotAssetRef {
            media_type: "image/png".into(),
            sha256: slot_sha.clone(),
        },
    );

    let mut meta = store.live_meta().clone();
    meta.design_membership = DesignMembership::Explicit {
        members: vec![DesignMemberRef {
            uid: "uid-hero-1".into(),
            id: "hero".into(),
            name: "Hero Banner".into(),
            file: "designs/hero.dw".into(),
            asset_sha256: asset_sha.clone(),
            slot_assets,
            authored_drivers: BTreeMap::new(),
        }],
    };
    let mut tx = WorkspaceTransaction::new("u:alice", "user", "attach explicit design membership");
    tx.next_meta = Some(meta);
    let outcome = store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
    let beat_id = outcome.beat_id.expect("committed beat id");

    // Gate A6: OwnedTreeView::to_owned_view() MUST carry design & nested slot asset blobs!
    let owned = store
        .project_beat(&beat_id)
        .expect("beat view")
        .to_owned_view();
    assert_eq!(
        owned.effective_blob(&asset_sha).as_deref(),
        Some(&b"design-asset-binary-payload-v1"[..]),
        "OwnedTreeView must retain DesignMemberRef.asset_sha256"
    );
    assert_eq!(
        owned.effective_blob(&slot_sha).as_deref(),
        Some(&b"slot-thumbnail-png-payload-v1"[..]),
        "OwnedTreeView must retain nested SlotAssetRef.sha256"
    );

    // Build PersistedDraftMeta with PublishedBlob + CompanionFileState::Generated
    let mut draft_meta = PersistedDraftMeta::default();
    draft_meta
        .beat_host_disk_images
        .entry(beat_id.clone())
        .or_default()
        .insert(
            "code/app.ts".into(),
            PersistedHostDiskProvenance::PublishedBlob {
                dst: "/tmp/app.ts".into(),
                sha256: pub_blob_sha.clone(),
            },
        );
    draft_meta
        .companion_states
        .entry(beat_id.clone())
        .or_default()
        .insert(
            "pc/card.pc.tsx".into(),
            CompanionFileState::Generated {
                content_sha256: comp_sha.clone(),
                source_fingerprint: "fp-card-v1".into(),
            },
        );

    // Canonical reachability closure must contain all 4 blobs!
    let mut reachable = BTreeSet::new();
    store.collect_graph_reachable_blobs(Some(&draft_meta), &mut reachable);
    for (name, sha) in [
        ("asset_sha", &asset_sha),
        ("slot_sha", &slot_sha),
        ("pub_blob_sha", &pub_blob_sha),
        ("comp_sha", &comp_sha),
    ] {
        assert!(
            reachable.contains(sha),
            "collect_graph_reachable_blobs missing {name} ({sha})"
        );
    }

    // Save -> verify structural v2 head -> compact with GC -> verify blobs survive GC!
    store
        .save_to_dir_with_meta(&dir, Some(&draft_meta))
        .expect("save v2 store");
    assert_head_is_v2_and_blocks_v1(&dir, "explicit_design+draft_meta_blobs");

    // Put an unreachable orphan blob, then compact: orphan is GC'd, reachable design/slot blobs stay!
    let (orphan_sha, _) = store.blob_store_mut().put(b"orphan-garbage-blob");
    let _ = store.compact(100);
    assert!(
        store.blob_store().get(&orphan_sha).is_none(),
        "orphan blob should be GC'd"
    );
    assert!(
        store.blob_store().get(&asset_sha).is_some(),
        "design asset blob must survive GC"
    );
    assert!(
        store.blob_store().get(&slot_sha).is_some(),
        "nested slot blob must survive GC"
    );

    // Reload from disk -> all 4 blobs present!
    let loaded = GraphHistoryStore::load_from_dir_with_meta(&dir).expect("reload v2 store");
    assert!(loaded.store.blob_store().get(&asset_sha).is_some());
    assert!(loaded.store.blob_store().get(&slot_sha).is_some());
    assert!(loaded.store.blob_store().get(&pub_blob_sha).is_some());
    assert!(loaded.store.blob_store().get(&comp_sha).is_some());

    // Gate A7: deleting a referenced design asset blob on disk MUST fail load closed!
    let asset_path = dir.join("blobs").join(&asset_sha);
    let saved_asset = fs::read(&asset_path).unwrap();
    fs::remove_file(&asset_path).unwrap();
    let err = GraphHistoryStore::load_from_dir_with_meta(&dir)
        .err()
        .expect("missing design asset blob MUST fail load closed");
    assert!(err.contains(&asset_sha), "unexpected error: {err}");
    fs::write(&asset_path, saved_asset).unwrap();

    // Deleting a referenced companion blob on disk MUST ALSO fail load closed!
    let comp_path = dir.join("blobs").join(&comp_sha);
    let saved_comp = fs::read(&comp_path).unwrap();
    fs::remove_file(&comp_path).unwrap();
    let err2 = GraphHistoryStore::load_from_dir_with_meta(&dir)
        .err()
        .expect("missing companion blob MUST fail load closed");
    assert!(err2.contains(&comp_sha), "unexpected error: {err2}");
    fs::write(&comp_path, saved_comp).unwrap();

    // Restored -> loads cleanly again!
    GraphHistoryStore::load_from_dir_with_meta(&dir).expect("restored store loads cleanly");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p2_gates_c1_f2_private_compaction_disclosure_split_and_reader_redaction() {
    let dir = temp_dir("c1-f2");
    let mut store = new_base_store();
    let base_id = store.live_beat_id().to_string();
    // Bookmark base_id so it remains the public anchor while intermediate private beats collapse!
    assert!(store.bookmark_beat(&base_id, true, Some("public anchor".into())));

    // Create a private Take owned by Alice with 4 sequential private beats.
    store
        .create_take("take/alice-secret", Some(&base_id))
        .unwrap();
    store.set_ref_visibility(
        "take/alice-secret",
        RefVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );

    let mut private_ids = Vec::new();
    let mut private_blob_shas = Vec::new();
    for step in 1..=4 {
        let content =
            format!("public component Card {{ render div {{ text \"SECRET-{step}\" }} }}\n");
        let mut tx = WorkspaceTransaction::new("alice", "user", format!("secret step {step}"));
        tx.ops.push(DocOp::PutText {
            path: "pc/card.pc".into(),
            content,
            media_type: Some("text/x-paperclip".into()),
            retention: Some(RetentionPolicy::Versioned),
        });
        let outcome = store
            .commit_tx_on(
                "take/alice-secret",
                tx,
                BeatKind::Edit,
                true,
                None,
                Vec::new(),
                None,
            )
            .expect("commit private beat");
        let bid = outcome.beat_id.expect("private beat id");
        store.set_beat_visibility(
            &bid,
            BeatVisibility::ActorPrivate {
                owner: "alice".into(),
            },
        );
        let sha = store
            .project_beat(&bid)
            .unwrap()
            .tree_snapshot()
            .docs
            .get("pc/card.pc")
            .unwrap()
            .sha256
            .clone();
        private_blob_shas.push(sha);
        private_ids.push(bid);
    }

    // Create a public beat on `main` whose `merge_parents` & `parent_disclosure` reference
    // Alice's private branch via `EdgeDisclosure::PrivateProvenance { owner: "alice" }`.
    let mut tx_pub = WorkspaceTransaction::new("alice", "user", "promote public summary");
    tx_pub.ops.push(DocOp::PutText {
        path: "pc/card.pc".into(),
        content: "public component Card { render div { text \"public-promoted\" } }\n".into(),
        media_type: Some("text/x-paperclip".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    let mut pub_meta = store.live_meta().clone();
    pub_meta.render_module_id = Some("M-PROMOTED".into());
    tx_pub.next_meta = Some(pub_meta);
    let private_tip = private_ids.last().unwrap().clone();
    let pub_outcome = store
        .commit_tx_on(
            MAIN_REF,
            tx_pub,
            BeatKind::Edit,
            true,
            None,
            vec![private_tip.clone()],
            None,
        )
        .unwrap();
    let pub_id = pub_outcome.beat_id.expect("public beat id");

    store.set_beat_parent_disclosure(
        &pub_id,
        EdgeDisclosure::PrivateProvenance {
            owner: "alice".into(),
        },
    );
    store.set_beat_merge_disclosure(
        &pub_id,
        &private_tip,
        EdgeDisclosure::PrivateProvenance {
            owner: "alice".into(),
        },
    );

    // Compact history aggressively (`max_unprotected_beats = 0`) so unprotected intermediate
    // private beats collapse!
    let _report = store.compact(0);

    // Save to disk & reload to test full persistence round-trip of disclosure metadata.
    store.save_to_dir(&dir).expect("save private/public v2 graph");
    assert_head_is_v2_and_blocks_v1(&dir, "private_ref_and_beat_visibility");
    let reloaded = GraphHistoryStore::load_from_dir(&dir).expect("reload private/public graph");

    let alice_ctx = actor_ctx("alice");
    let bob_ctx = actor_ctx("bob");
    let public_ctx = ReaderContext::public("test-auth", 1);

    // Gate C1: Alice sees the private Take tip; Bob & Public see ZERO private beats or blobs!
    let alice_beats = reloaded.authorized_beats(&alice_ctx);
    let bob_beats = reloaded.authorized_beats(&bob_ctx);
    let public_beats = reloaded.authorized_beats(&public_ctx);

    assert!(
        alice_beats.iter().any(|b| b.id == private_tip),
        "owner Alice must see her private Take tip"
    );
    for (who, list) in [("bob", &bob_beats), ("public", &public_beats)] {
        for pid in &private_ids {
            assert!(
                !list.iter().any(|b| b.id == *pid),
                "[{who}] MUST NOT see private beat `{pid}`"
            );
            assert!(
                !list.iter().any(|b| {
                    b.compacted_ancestors.contains(pid)
                        || b.private_compacted_ancestors.contains(pid)
                }),
                "[{who}] MUST NOT see collapsed private beat `{pid}` in compacted ancestors"
            );
        }
    }

    // Check private tip compaction split: collapsed intermediate private beats MUST live in
    // `private_compacted_ancestors` / `private_compacted_parent_hops`, NOT public `compacted_*`!
    let tip_raw = reloaded.get_beat(&private_tip).expect("private tip present");
    assert!(
        !tip_raw.compacted_ancestors.contains(&private_ids[1]),
        "collapsed private beat must NEVER leak into public compacted_ancestors"
    );
    assert!(
        tip_raw.private_compacted_ancestors.contains(&private_ids[1]),
        "collapsed private beat must be preserved in private_compacted_ancestors for owner"
    );
    assert!(tip_raw.private_compacted_parent_hops >= 1);

    // Check AuthorizedReachability for private tip blob!
    let secret_tip_sha = private_blob_shas.last().unwrap();
    assert!(reloaded.is_blob_authorized(&alice_ctx, secret_tip_sha));
    assert!(!reloaded.is_blob_authorized(&bob_ctx, secret_tip_sha));
    assert!(!reloaded.is_blob_authorized(&public_ctx, secret_tip_sha));

    // Gate F2: On `pub_id` (whose parent_disclosure & merge_disclosure are PrivateProvenance),
    // Bob & Public MUST get redacted `parent_id`, `merge_parents`, `ops[].before` (rewritten to
    // Add without before-state), `meta_before == meta_after`, and `authored_meta_before == None`,
    // while Alice keeps full provenance!
    let bob_pub = bob_beats
        .iter()
        .find(|b| b.id == pub_id)
        .expect("Bob sees public beat");
    assert!(
        bob_pub.parent_id.is_none(),
        "Gate F2: unauthorized parent_id must be redacted"
    );
    assert!(
        bob_pub.merge_parents.is_empty(),
        "Gate F2: unauthorized merge_parents must be redacted"
    );
    assert_eq!(
        bob_pub.meta_before, bob_pub.meta_after,
        "Gate F2: unauthorized meta_before must be redacted to meta_after"
    );
    assert!(
        bob_pub.authored_meta_before.is_none(),
        "Gate F2: unauthorized authored_meta_before must be redacted"
    );
    assert!(
        bob_pub
            .ops
            .iter()
            .all(|op| matches!(op, HistoryOp::Add { .. })),
        "Gate F2: unauthorized ops must strip before-state (only Add allowed): {:?}",
        bob_pub.ops
    );
    assert!(
        bob_pub.private_compacted_ancestors.is_empty() && bob_pub.private_compacted_parent_hops == 0,
        "Gate F2: unauthorized private_compacted_* must be stripped"
    );

    let alice_pub = alice_beats
        .iter()
        .find(|b| b.id == pub_id)
        .expect("Alice sees public beat");
    assert!(alice_pub.parent_id.is_some(), "Owner Alice retains parent_id");
    assert!(
        !alice_pub.merge_parents.is_empty(),
        "Owner Alice retains merge_parents"
    );
    assert_ne!(
        alice_pub.meta_before.render_module_id, alice_pub.meta_after.render_module_id,
        "Owner Alice retains real meta_before"
    );
    assert!(
        alice_pub
            .ops
            .iter()
            .any(|op| matches!(op, HistoryOp::Edit { .. })),
        "Owner Alice retains Edit ops with before-state"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p2_gate_c3_all_five_v2_triggers_absent_stays_v1_and_xor_mutual_exclusion() {
    // 0. Ordinary Keep with CompanionFileState::Absent MUST stay v1!
    {
        let dir = temp_dir("c3-v1-absent");
        let store = new_base_store();
        let mut dm = PersistedDraftMeta::default();
        dm.companion_states
            .entry(store.live_beat_id().to_string())
            .or_default()
            .insert("pc/card.pc.tsx".into(), CompanionFileState::Absent);
        store.save_to_dir_with_meta(&dir, Some(&dm)).expect("save v1");
        let raw = fs::read(dir.join("head.json")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert!(
            v.get("refs").is_some(),
            "CompanionFileState::Absent MUST keep head.json v1"
        );
        assert!(v.get("refsV2").is_none());
        decode_frozen_f46bbeb4_v1_head(&raw).expect("v1 decoder must accept v1 head");
        let _ = fs::remove_dir_all(&dir);
    }

    // Trigger 1: Non-public RefVisibility / BeatVisibility / EdgeDisclosure
    {
        let dir = temp_dir("c3-t1-vis");
        let mut store = new_base_store();
        let base_id = store.live_beat_id().to_string();
    // Bookmark base_id so it remains the public anchor while intermediate private beats collapse!
    assert!(store.bookmark_beat(&base_id, true, Some("public anchor".into())));
        store.create_take("take/priv", Some(&base_id)).unwrap();
        store.set_ref_visibility(
            "take/priv",
            RefVisibility::ActorPrivate {
                owner: "alice".into(),
            },
        );
        store.save_to_dir(&dir).unwrap();
        assert_head_is_v2_and_blocks_v1(&dir, "trigger1_ref_visibility");
        let _ = fs::remove_dir_all(&dir);
    }

    // Trigger 2: DesignMembership::Explicit
    {
        let dir = temp_dir("c3-t2-design");
        let mut store = new_base_store();
        let mut meta = store.live_meta().clone();
        meta.design_membership = DesignMembership::Explicit { members: vec![] };
        let mut tx = WorkspaceTransaction::new("u:alice", "user", "explicit empty membership");
        tx.next_meta = Some(meta);
        store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
        store.save_to_dir(&dir).unwrap();
        assert_head_is_v2_and_blocks_v1(&dir, "trigger2_explicit_design_membership");
        let _ = fs::remove_dir_all(&dir);
    }

    // Trigger 3: AnnotationMutationRecord
    {
        let dir = temp_dir("c3-t3-ann");
        let mut store = new_base_store();
        store.save_to_dir(&dir).unwrap();
        let bid = store.live_beat_id().to_string();
        assert!(store.bookmark_beat(&bid, true, Some("pinned".into())));
        let lock = acquire_persist_lock(&dir).unwrap();
        store
            .append_annotation_mutation_locked(&dir, &lock, &bid, None)
            .unwrap();
        assert_head_is_v2_and_blocks_v1(&dir, "trigger3_annotation_mutation");
        let _ = fs::remove_dir_all(&dir);
    }

    // Trigger 4: PersistedHostDiskProvenance::PublishedBlob
    {
        let dir = temp_dir("c3-t4-pubblob");
        let mut store = new_base_store();
        let (sha, _) = store.blob_store_mut().put(b"host-img");
        let mut dm = PersistedDraftMeta::default();
        dm.beat_host_disk_images
            .entry(store.live_beat_id().to_string())
            .or_default()
            .insert(
                "code/x.ts".into(),
                PersistedHostDiskProvenance::PublishedBlob {
                    dst: "/tmp/x.ts".into(),
                    sha256: sha,
                },
            );
        store.save_to_dir_with_meta(&dir, Some(&dm)).unwrap();
        assert_head_is_v2_and_blocks_v1(&dir, "trigger4_published_blob");
        let _ = fs::remove_dir_all(&dir);
    }

    // Trigger 5: Non-empty non-Absent companion_states
    {
        let dir = temp_dir("c3-t5-companion");
        let store = new_base_store();
        let mut dm = PersistedDraftMeta::default();
        dm.companion_states
            .entry(store.live_beat_id().to_string())
            .or_default()
            .insert(
                "pc/card.pc.tsx".into(),
                CompanionFileState::IntentionallyRemoved,
            );
        store.save_to_dir_with_meta(&dir, Some(&dm)).unwrap();
        assert_head_is_v2_and_blocks_v1(&dir, "trigger5_companion_state");
        let _ = fs::remove_dir_all(&dir);
    }

    // Mutual exclusion: head.json with BOTH `refs` AND `refsV2`, or NEITHER (`generation > 0`),
    // MUST fail closed!
    {
        let dir = temp_dir("c3-xor");
        let store = new_base_store();
        store.save_to_dir(&dir).unwrap();
        let head_path = dir.join("head.json");
        let mut val: serde_json::Value =
            serde_json::from_slice(&fs::read(&head_path).unwrap()).unwrap();
        let live_id = val["live_beat_id"].as_str().unwrap().to_string();
        val["refsV2"] = serde_json::json!({
            "main": { "beatId": live_id, "visibility": { "kind": "public" } }
        });
        fs::write(&head_path, serde_json::to_vec_pretty(&val).unwrap()).unwrap();
        let err_both = GraphHistoryStore::load_from_dir(&dir)
            .err()
            .expect("BOTH refs and refsV2 MUST fail closed");
        assert!(err_both.contains("BOTH"), "unexpected error: {err_both}");

        val.as_object_mut().unwrap().remove("refs");
        val.as_object_mut().unwrap().remove("refsV2");
        fs::write(&head_path, serde_json::to_vec_pretty(&val).unwrap()).unwrap();
        let err_neither = GraphHistoryStore::load_from_dir(&dir)
            .err()
            .expect("NEITHER refs nor refsV2 on gen>0 MUST fail closed");
        assert!(
            err_neither.contains("missing required"),
            "unexpected error: {err_neither}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn p2_gate_b11_durable_annotations_survive_incremental_append_and_restart() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let base = temp_dir("b11");
    let hist_dir = base.join("hist");
    let proj = base.join("proj");
    fs::create_dir_all(&hist_dir).unwrap();
    fs::create_dir_all(&proj).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);

    fs::create_dir_all(proj.join("pc")).unwrap();
    fs::write(
        proj.join("pc/card.pc"),
        "target html\npublic component Card {\n  render div {\n    text \"v0\"\n  }\n}\n",
    )
    .unwrap();
    fs::write(
        proj.join("project.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p2-b11",
            "title": "P2 B11",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();

    let store1 = make_store(vec![base.clone()]);
    let (sid1, _, _) = store1
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..OpenSessionInput::default()
        })
        .unwrap();

    // Commit beat 1 on main via stage + Keep (persisted to live-draft CAS)
    store1
        .live_draft_stage_files(
            &sid1,
            None,
            vec![(
                "pc/card.pc".into(),
                "target html\npublic component Card {\n  render div {\n    text \"v1\"\n  }\n}\n"
                    .into(),
            )],
            Vec::new(),
            "alice",
            "edit 1",
            None,
        )
        .unwrap();
    store1
        .live_draft_save(&sid1, None, None, true, false, "alice", "keep edit 1")
        .unwrap();
    let beat1_id = store1.history_beats(&sid1).unwrap()["liveBeatId"]
        .as_str()
        .expect("liveBeatId after keep 1")
        .to_string();

    // Annotate beat 1 (bookmark + note -> appends AnnotationMutationRecord & upgrades head.json to v2)
    assert!(store1
        .history_bookmark_beat(&sid1, &beat1_id, true, Some("hero milestone".into()))
        .unwrap());
    assert!(store1
        .history_add_beat_note(
            &sid1,
            &beat1_id,
            BeatNote {
                id: "note-1".into(),
                author: "alice".into(),
                at_ms: 1700000000000,
                text: "keep this layout".into(),
                source_id: None,
                path: None,
            }
        )
        .unwrap());

    // Stage a Take beat AFTER annotation (incremental append MUST keep head.json v2!),
    // then Keep it onto main (beat 2) and verify annotation survives across restart!
    store1
        .live_draft_stage_files(
            &sid1,
            None,
            vec![(
                "pc/card.pc".into(),
                "target html\npublic component Card {\n  render div {\n    text \"v2\"\n  }\n}\n"
                    .into(),
            )],
            Vec::new(),
            "alice",
            "edit 2",
            None,
        )
        .unwrap();
    let live_dir = find_live_draft_dir(&hist_dir).expect("live-draft dir persisted");
    assert_head_is_v2_and_blocks_v1(&live_dir, "b11_after_subsequent_incremental_beat_append");
    store1
        .live_draft_save(&sid1, None, None, true, false, "alice", "keep edit 2")
        .unwrap();
    drop(store1);

    // Reopen fresh SessionStore on same project -> verify beat 1's bookmark & note survived!
    let store2 = make_store(vec![base.clone()]);
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..OpenSessionInput::default()
        })
        .unwrap();
    let beats_val = store2.history_beats(&sid2).unwrap();
    let beats = beats_val["beats"].as_array().expect("beats array");
    let found = beats
        .iter()
        .find(|b| b["id"].as_str() == Some(beat1_id.as_str()))
        .expect("beat 1 must exist after restart");
    assert_eq!(found["bookmarked"].as_bool(), Some(true));
    assert_eq!(found["bookmarkNote"].as_str(), Some("hero milestone"));
    let notes = found["notes"].as_array().expect("notes array");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["text"].as_str(), Some("keep this layout"));

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn p2_gate_f1a_private_take_graft_preserves_visibility_and_metadata_across_restart() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let base = temp_dir("f1a");
    let hist_dir = base.join("hist");
    let proj = base.join("proj");
    fs::create_dir_all(&hist_dir).unwrap();
    fs::create_dir_all(&proj).unwrap();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);

    fs::create_dir_all(proj.join("pc")).unwrap();
    fs::write(
        proj.join("pc/card.pc"),
        "target html\npublic component Card {\n  render div {\n    text \"v0\"\n  }\n}\n",
    )
    .unwrap();
    fs::write(
        proj.join("project.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p2-f1a",
            "title": "P2 F1a",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();

    // Open session 1, stage a Take, mark the Take ref + beat ActorPrivate with note & label,
    // and persist it to disk.
    let store1 = make_store(vec![base.clone()]);
    let (sid1, _, _) = store1
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..OpenSessionInput::default()
        })
        .unwrap();
    store1
        .live_draft_stage_files(
            &sid1,
            Some("take/secret"),
            vec![(
                "pc/card.pc".into(),
                "target html\npublic component Card {\n  render div {\n    text \"secret-draft\"\n  }\n}\n"
                    .into(),
            )],
            Vec::new(),
            "alice",
            "alice-secret-label",
            None,
        )
        .unwrap();

    let persist_dir = find_live_draft_dir(&hist_dir).expect("live-draft persist dir");
    let mut persisted = GraphHistoryStore::load_from_dir_with_meta(&persist_dir).unwrap();
    let take_beat_id = persisted
        .store
        .refs()
        .get("take/secret")
        .expect("take/secret ref persisted")
        .clone();
    persisted.store.set_ref_visibility(
        "take/secret",
        RefVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );
    persisted.store.set_beat_visibility(
        &take_beat_id,
        BeatVisibility::ActorPrivate {
            owner: "alice".into(),
        },
    );
    assert!(persisted.store.add_beat_note(
        &take_beat_id,
        BeatNote {
            id: "priv-note".into(),
            author: "alice".into(),
            at_ms: 1700000001234,
            text: "do not expose".into(),
            source_id: None,
            path: None,
        }
    ));
    persisted
        .store
        .save_to_dir_with_meta(&persist_dir, Some(&persisted.draft_meta))
        .unwrap();
    drop(store1);

    // Mutate `pc/card.pc` on disk out-of-band so reopen CANNOT resume `main` and MUST take the
    // sibling Take graft path!
    fs::write(
        proj.join("pc/card.pc"),
        "target html\npublic component Card {\n  render div {\n    text \"external-ide-edit\"\n  }\n}\n",
    )
    .unwrap();

    let store2 = make_store(vec![base.clone()]);
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(proj.clone()),
            ..OpenSessionInput::default()
        })
        .unwrap();
    // Trigger hydration via live_draft_manifest
    let _ = store2.live_draft_manifest(&sid2, Some("take/secret")).unwrap();

    // Phase 6 privacy verification: public `history_beats` MUST hide the grafted private Take beat!
    let public_beats = store2.history_beats(&sid2).unwrap();
    assert!(
        !public_beats["beats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["label"].as_str() == Some("alice-secret-label")),
        "public history_beats must hide grafted ActorPrivate beat"
    );

    // Authorized trusted-local reader sees the grafted beat with full preserved privacy metadata!
    let local_reader = store2.trusted_local_reader_context(&sid2).unwrap();
    let main_beats = store2
        .history_beats_for_reader(&sid2, &local_reader)
        .unwrap();
    let grafted_beat = main_beats["beats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["label"].as_str() == Some("alice-secret-label"))
        .expect("grafted private Take beat must preserve label");
    assert_eq!(grafted_beat["author"].as_str(), Some("alice"));
    assert_eq!(
        grafted_beat["visibility"]["kind"].as_str(),
        Some("actorPrivate"),
        "Gate F1a: grafted beat MUST preserve BeatVisibility::ActorPrivate"
    );
    assert_eq!(grafted_beat["visibility"]["owner"].as_str(), Some("alice"));
    assert_eq!(
        grafted_beat["notes"][0]["text"].as_str(),
        Some("do not expose"),
        "Gate F1a: grafted beat MUST preserve notes"
    );

    // Trigger a persist after graft (bookmark main beat) and verify `refsV2["take/secret"]`
    // kept `RefVisibility::ActorPrivate { owner: "alice" }`!
    let main_id = main_beats["liveBeatId"].as_str().unwrap().to_string();
    store2
        .history_bookmark_beat(&sid2, &main_id, true, None)
        .unwrap();
    let after_graft = GraphHistoryStore::load_from_dir(&persist_dir).unwrap();
    assert_eq!(
        after_graft.ref_visibility("take/secret"),
        RefVisibility::ActorPrivate {
            owner: "alice".into()
        },
        "Gate F1a: grafted ref MUST preserve RefVisibility::ActorPrivate"
    );

    std::env::remove_var("DOTWORK_HISTORY_DIR");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn p2_uid_keyed_three_way_design_membership_merge() {
    let m_u1 = DesignMemberRef {
        uid: "u1".into(),
        id: "hero".into(),
        name: "Hero".into(),
        file: "designs/hero.dw".into(),
        asset_sha256: "aaa".into(),
        slot_assets: BTreeMap::new(),
        authored_drivers: BTreeMap::new(),
    };
    let m_u2 = DesignMemberRef {
        uid: "u2".into(),
        id: "card".into(),
        name: "Card".into(),
        file: "designs/card.dw".into(),
        asset_sha256: "bbb".into(),
        slot_assets: BTreeMap::new(),
        authored_drivers: BTreeMap::new(),
    };

    let mut lca = base_meta();
    lca.design_membership = DesignMembership::Explicit {
        members: vec![m_u1.clone(), m_u2.clone()],
    };

    // Disjoint edits: Head renames u1; Take updates u2 asset and adds u3!
    let mut head = lca.clone();
    let mut m_u1_renamed = m_u1.clone();
    m_u1_renamed.name = "Hero V2".into();
    head.design_membership = DesignMembership::Explicit {
        members: vec![m_u1_renamed, m_u2.clone()],
    };

    let mut take = lca.clone();
    let mut m_u2_updated = m_u2.clone();
    m_u2_updated.asset_sha256 = "bbb2".into();
    let m_u3 = DesignMemberRef {
        uid: "u3".into(),
        id: "footer".into(),
        name: "Footer".into(),
        file: "designs/footer.dw".into(),
        asset_sha256: "ccc".into(),
        slot_assets: BTreeMap::new(),
        authored_drivers: BTreeMap::new(),
    };
    take.design_membership = DesignMembership::Explicit {
        members: vec![m_u1.clone(), m_u2_updated, m_u3],
    };

    let (merged, conflicts) = three_way_merge_project_meta(&lca, &head, &take, "b-take", "b-lca");
    assert!(
        conflicts.is_empty(),
        "disjoint UID edits must not conflict: {conflicts:?}"
    );
    let DesignMembership::Explicit { members } = merged.design_membership else {
        panic!("expected Explicit membership");
    };
    assert_eq!(members.len(), 3);
    assert_eq!(members[0].name, "Hero V2");
    assert_eq!(members[1].asset_sha256, "bbb2");
    assert_eq!(members[2].uid, "u3");

    // Conflicting edits on the same UID `u1`: Head renames to "Hero V2", Take renames to "Hero Alt"
    let mut take_conflict = lca.clone();
    let mut m_u1_alt = m_u1;
    m_u1_alt.name = "Hero Alt".into();
    take_conflict.design_membership = DesignMembership::Explicit {
        members: vec![m_u1_alt, m_u2],
    };
    let (_merged2, conflicts2) =
        three_way_merge_project_meta(&lca, &head, &take_conflict, "b-take", "b-lca");
    assert!(
        conflicts2.iter().any(|c| c.path == "design/member/u1"),
        "conflicting edits on same UID u1 must surface `design/member/u1` conflict: {conflicts2:?}"
    );
}

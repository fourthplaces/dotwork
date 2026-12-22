use std::fs;

use dotwork_server::history_engine::RequestedScope;
use dotwork_server::sessions::LIVE_BAR_DEFAULT_REF;
use dotwork_server::{
    AutoVisionProvider, LlmDesignerProvider, OpenSessionInput, SessionStore,
};

fn make_temp_project(tag: &str) -> std::path::PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("dotwork_live_draft_{tag}_{ts}"));
    let pc_dir = dir.join("pc");
    fs::create_dir_all(&pc_dir).unwrap();
    fs::write(
        dir.join("project.json"),
        r#"{ "format": "dotwork.project", "version": 1, "id": "live-demo", "title": "Live Demo", "engine": "html", "designs": [] }"#,
    )
    .unwrap();
    fs::write(
        pc_dir.join("button.pc"),
        r#"target html

public component Button {
  render button root {
    style {
      background: #2563eb
      color: #ffffff
      padding: 8px 16px
    }
    span label {
      text "Buy"
    }
  }
}
"#,
    )
    .unwrap();
    // Pre-existing generated paired files (like Mothership's *.pc.tsx / *.pc.css).
    fs::write(pc_dir.join("button.pc.tsx"), "// stale tsx\n").unwrap();
    fs::write(pc_dir.join("button.pc.css"), "/* stale css */\n").unwrap();

    fs::write(
        pc_dir.join("pricing.pc"),
        r#"target html
import "./button.pc" as b

public component PricingPage {
  render div page {
    b.Button primaryCta
  }
}
"#,
    )
    .unwrap();
    fs::write(
        pc_dir.join("checkout.pc"),
        r#"target html
import "./button.pc" as b

public component CheckoutPage {
  render div checkout {
    b.Button confirmCta
  }
}
"#,
    )
    .unwrap();
    dir
}

static HISTORY_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_history_dir(hist_dir: &std::path::Path) -> std::sync::MutexGuard<'static, ()> {
    let guard = HISTORY_ENV_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    std::env::set_var("DOTWORK_HISTORY_DIR", hist_dir);
    guard
}

#[test]
fn live_draft_lifecycle_zero_disk_mutation_restart_recovery_and_atomic_save() {
    let project_dir = make_temp_project("lifecycle");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open session");

    let original_disk_pc = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();

    // 1. Pre-flight validation rejects invalid .pc syntax (red-screen immunity!).
    let bad = store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), "target html\npublic component {{{".to_string())],
            Vec::new(),
            "live-bar",
            "Broken edit",
            None,
        )
        .expect("pre-flight response");
    assert_eq!(bad["ok"], false, "invalid .pc must be rejected before advancing draft");

    // 2. Stage valid draft edit strictly in memory + local CAS (disk stays 100% untouched!).
    let updated_pc = original_disk_pc.replace("#2563eb", "#ea580c").replace("Buy", "Upgrade");
    let staged = store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), updated_pc.clone())],
            Vec::new(),
            "live-bar",
            "Warm orange button",
            Some(&RequestedScope::InstanceOnly {
                file: "pricing.pc".to_string(),
                component_name: "PricingPage".to_string(),
            }),
        )
        .expect("stage valid draft");
    assert_eq!(staged["ok"], true, "valid draft should commit: {staged}");
    assert_eq!(
        fs::read_to_string(project_dir.join("pc/button.pc")).unwrap(),
        original_disk_pc,
        "disk file MUST stay untouched before explicit Save"
    );
    assert!(
        staged["liveCssPatch"]["button.pc"]
            .as_str()
            .unwrap_or("")
            .contains("#ea580c"),
        "Layer-1 instant CSS patch should include updated color"
    );

    // 3. Compile from draft vs. main (instant Compare + dev provenance).
    let draft_compiled = store
        .live_draft_compile_pc(&sid, "button.pc", Some(LIVE_BAR_DEFAULT_REF), None, true, None)
        .expect("compile draft");
    assert_eq!(draft_compiled["ok"], true);
    assert!(draft_compiled["tsx"].as_str().unwrap().contains("Upgrade"));
    assert!(draft_compiled["tsx"]
        .as_str()
        .unwrap()
        .contains("data-pc-id=\"button.pc#"));

    // 3b. Source map resolves every data-pc-id to semantic layer names, spans & exact expressions!
    let sm_resp = store
        .live_draft_source_map(&sid, Some(LIVE_BAR_DEFAULT_REF))
        .expect("source map");
    let sm_nodes = sm_resp["sourceMap"]["nodes"].as_object().expect("nodes map");
    assert!(!sm_nodes.is_empty(), "source map should index workspace .pc AST nodes");
    assert_eq!(
        sm_resp["sourceMap"]["componentReuseCounts"]["button.pc#Button"].as_u64(),
        Some(2),
        "source map should track exact repo-wide component reuse across pricing.pc + checkout.pc"
    );

    let main_compiled = store
        .live_draft_compile_pc(&sid, "button.pc", Some("main"), None, true, None)
        .expect("compile main");
    assert_eq!(main_compiled["ok"], true);
    assert!(main_compiled["tsx"].as_str().unwrap().contains("Buy"));

    // 4. Simulate browser close + full server restart: fresh SessionStore auto-restores unsaved draft!
    let store2 = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("reopen session");
    let manifest2 = store2
        .live_draft_manifest(&sid2, None)
        .expect("manifest after restart");
    assert_eq!(manifest2["hasDraft"], true, "unsaved draft MUST survive server restart");
    assert_eq!(
        fs::read_to_string(project_dir.join("pc/button.pc")).unwrap(),
        original_disk_pc,
        "disk file MUST still be untouched after restart restore"
    );

    // 5. Prepare reports shared-component blast radius across pricing.pc + checkout.pc.
    let prepared = store2
        .live_draft_prepare(
            &sid2,
            None,
            None,
            Some(&RequestedScope::InstanceOnly {
                file: "pricing.pc".to_string(),
                component_name: "PricingPage".to_string(),
            }),
        )
        .expect("prepare");
    assert!(
        prepared["affectedComponentCount"].as_u64().unwrap_or(0) >= 2,
        "shared Button edit must surface multi-screen blast radius: {prepared}"
    );

    // 6. Explicit Save flushes `.pc` AND regenerates paired `.pc.tsx`/`.pc.css` cleanly (0 dev tags!).
    let saved = store2
        .live_draft_save(&sid2, None, None, false, true, "user", "Save button polish")
        .expect("save draft");
    assert_eq!(saved["ok"], true);
    assert!(
        fs::read_to_string(project_dir.join("pc/button.pc"))
            .unwrap()
            .contains("#ea580c"),
        "Save must write .pc to disk"
    );
    let saved_tsx = fs::read_to_string(project_dir.join("pc/button.pc.tsx")).unwrap();
    assert!(saved_tsx.contains("Upgrade"), "Save must regenerate paired .pc.tsx");
    assert!(
        !saved_tsx.contains("data-pc-id"),
        "Saved on-disk .pc.tsx MUST NOT contain dev provenance attributes"
    );
    let manifest_after = store2.live_draft_manifest(&sid2, None).unwrap();
    assert_eq!(manifest_after["hasDraft"], false);

    // 6b. Immediate external disk edit on the exact same text property right after `live_draft_save`
    // MUST NOT be clobbered back to the saved value by the 15s S1 burst 3-way merge!
    let disk_edited = fs::read_to_string(project_dir.join("pc/button.pc"))
        .unwrap()
        .replace("Upgrade", "DiskEditAfterSave");
    fs::write(project_dir.join("pc/button.pc"), &disk_edited).unwrap();
    let sync_res = store2
        .live_draft_sync_disk_pc(&sid2, "button.pc")
        .expect("live_draft_sync_disk_pc succeeds");
    assert_eq!(sync_res["ok"], true);
    assert_eq!(sync_res["ingested"], true);
    let compiled_after_disk = store2
        .live_draft_compile_pc(&sid2, "button.pc", Some("main"), None, true, None)
        .expect("compile after disk sync");
    assert!(
        compiled_after_disk["tsx"]
            .as_str()
            .unwrap_or("")
            .contains("DiskEditAfterSave"),
        "post-save disk edit must take effect in main instead of reverting to saved value: {compiled_after_disk}"
    );
    // Restore `#ea580c` / `Upgrade` for subsequent discard assertion below
    fs::write(project_dir.join("pc/button.pc"), &updated_pc).unwrap();
    store2.live_draft_sync_disk_pc(&sid2, "button.pc").unwrap();

    // 7. Discard drops a new draft cleanly with zero disk writes.
    let draft2 = updated_pc.replace("#ea580c", "#16a34a");
    store2
        .live_draft_stage_files(
            &sid2,
            None,
            vec![("pc/button.pc".to_string(), draft2)],
            Vec::new(),
            "live-bar",
            "Green experiment",
            None,
        )
        .unwrap();
    store2.live_draft_discard(&sid2, None).unwrap();
    assert_eq!(store2.live_draft_manifest(&sid2, None).unwrap()["hasDraft"], false);
    assert!(
        fs::read_to_string(project_dir.join("pc/button.pc"))
            .unwrap()
            .contains("#ea580c"),
        "Discard must leave disk untouched"
    );

    // 7b. Pin turn preserves custom-engine sub-layer identity (`layerId` / `layerLabel` / `engineKind`) in Room threads.
    let first_pc_id = sm_nodes.keys().next().cloned();
    let pin_resp = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(store2.live_draft_pin_turn(
            &sid2,
            "Soften the sky wash stroke",
            dotwork_server::sessions::LivePinTarget {
                pc_id: first_pc_id,
                layer_id: Some("stroke_sky_wash".to_string()),
                layer_label: Some("Sky Wash".to_string()),
                engine_kind: Some("dotwork/brushwork".to_string()),
                file: Some("button.pc".to_string()),
                ..Default::default()
            },
            None,
            None,
            Some("user"),
        ))
        .expect("pin turn with engine layer");
    assert_eq!(pin_resp["ok"], true);
    let manifest_with_pin = store2.live_draft_manifest(&sid2, None).unwrap();
    let threads = manifest_with_pin["threads"].as_array().expect("threads array");
    assert!(
        threads.iter().any(|t| t["anchor"]["elementLabel"].as_str() == Some("Sky Wash")),
        "pin thread anchor should carry clean custom-engine layer label: {threads:?}"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

#[test]
fn p0_live_draft_keep_preserves_concurrent_main_edits_and_reloads_after_main_advance() {
    let project_dir = make_temp_project("keep_3way_merge");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let button_v1 = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    let page_v1 = r#"target html

public component HomePage {
  render div root {
    style {
      padding: 16px
    }
    text "Version 1"
  }
}
"#;
    fs::write(project_dir.join("pc/page.pc"), page_v1).unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open project");

    // 1. Fork draft and edit ONLY `button.pc`.
    let button_draft = button_v1.replace("#2563eb", "#ea580c");
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), button_draft.clone())],
            Vec::new(),
            "live-bar",
            "Draft button color",
            None,
        )
        .expect("stage draft beat 1");

    // 2. Concurrently edit `page.pc` directly on `main` (simulating another Studio collaborator).
    let page_main_v2 = page_v1.replace("Version 1", "Version 2 from main");
    let collab_actor = dotwork_server::reconciler::Actor::new(
        "u:collab",
        dotwork_server::observe::ParticipantKind::Human,
        "Collaborator",
    );
    let collab_out = store
        .reconcile_batch(
            &sid,
            collab_actor,
            "Collaborator edit on page.pc",
            None,
            vec![dotwork_server::reconciler::StateOp::PcReplace {
                path: "page.pc".to_string(),
                content: page_main_v2,
            }],
            dotwork_server::reconciler::ConflictPolicy::RejectOnConflict,
        )
        .expect("main advance on page.pc");
    assert!(matches!(
        collab_out.status,
        dotwork_server::sessions::ReconcileStatus::Committed { .. }
    ));

    // 3. Stage a second draft beat after `main` advanced, then simulate server restart!
    let button_draft_v2 = button_draft.replace("Buy", "Publish");
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), button_draft_v2)],
            Vec::new(),
            "live-bar",
            "Draft button label",
            None,
        )
        .expect("stage draft beat 2 after main advance");

    // Restart: open a fresh SessionStore and verify draft rehydrates cleanly even though `main` moved.
    let store_restarted = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid_restarted, _, _) = store_restarted
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("reopen after restart");
    let manifest = store_restarted
        .live_draft_manifest(&sid_restarted, None)
        .expect("manifest after restart");
    assert_eq!(
        manifest["hasDraft"], true,
        "Persisted draft must survive restart even when main advanced between draft beats"
    );

    // 4. Save draft with ordinary Keep (FullGraph scope) THROUGH THE RESTARTED STORE so we prove
    //    restart hydration preserves the true fork ancestor and never reverts `main`'s `page.pc` edit!
    let save_res = store_restarted
        .live_draft_save(&sid_restarted, None, None, false, true, "user", "Keep draft after restart")
        .expect("restarted live_draft_save must preserve both button.pc draft and page.pc main edit");
    assert_eq!(save_res["ok"], true);

    // Verify BOTH the draft's `button.pc` edit AND `main`'s concurrent `page.pc` edit survived!
    let disk_button = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    let disk_page = fs::read_to_string(project_dir.join("pc/page.pc")).unwrap();
    assert!(
        disk_button.contains("#ea580c") && disk_button.contains("Publish"),
        "Draft edits to button.pc must be saved: {disk_button}"
    );
    assert!(
        disk_page.contains("Version 2 from main"),
        "Concurrent main edit to page.pc must NOT be clobbered by Keep: {disk_page}"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

#[test]
fn p0_studio_undo_and_redo_persist_pc_files_to_disk() {
    let project_dir = make_temp_project("undo_disk_persist");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let v1 = r#"target html

public component Banner {
  render div root {
    text "Original Title"
  }
}
"#;
    let v2 = v1.replace("Original Title", "Updated Title");
    fs::write(project_dir.join("pc/banner.pc"), v1).unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open project");

    // Commit an edit through the reconciler (which flushes v2 to disk).
    let actor = dotwork_server::reconciler::Actor::new(
        "u:test",
        dotwork_server::observe::ParticipantKind::Human,
        "Tester",
    );
    let outcome = store
        .reconcile_batch(
            &sid,
            actor,
            "Update banner title",
            None,
            vec![dotwork_server::reconciler::StateOp::PcReplace {
                path: "banner.pc".to_string(),
                content: v2,
            }],
            dotwork_server::reconciler::ConflictPolicy::RejectOnConflict,
        )
        .expect("reconcile v2");
    assert!(matches!(
        outcome.status,
        dotwork_server::sessions::ReconcileStatus::Committed { .. }
    ));
    assert!(fs::read_to_string(project_dir.join("pc/banner.pc"))
        .unwrap()
        .contains("Updated Title"));

    // Undo via Studio route -> disk MUST revert to v1!
    let (cp, _) = store.undo(&sid).expect("undo");
    assert!(cp.is_some());
    let after_undo = fs::read_to_string(project_dir.join("pc/banner.pc")).unwrap();
    assert!(
        after_undo.contains("Original Title") && !after_undo.contains("Updated Title"),
        "Undo must flush reverted .pc content to disk: {after_undo}"
    );

    // Redo via Studio route -> disk MUST restore v2!
    let (cp_redo, _) = store.redo(&sid).expect("redo");
    assert!(cp_redo.is_some());
    let after_redo = fs::read_to_string(project_dir.join("pc/banner.pc")).unwrap();
    assert!(
        after_redo.contains("Updated Title"),
        "Redo must flush restored .pc content to disk: {after_redo}"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

#[test]
fn p0_expired_lease_preserves_and_replays_deferred_batch_with_base_rev() {
    use dotwork_server::observe::ParticipantKind;
    use dotwork_server::reconciler::{
        Actor, ConflictPolicy, FieldPath, ReconcileDecision, SessionReconciler, StateOp,
    };

    let mut rec = SessionReconciler::new();
    let human = Actor::new("u:alice", ParticipantKind::Human, "Alice");
    let agent = Actor::new("a:claude", ParticipantKind::Agent, "Claude");
    let path = FieldPath::pc_file("card.pc");

    // 1. Human acquires a short lease (reconciler enforces a minimum TTL floor).
    let lease = rec
        .acquire_lease(human.id.clone(), path.clone(), 500, 1000)
        .expect("acquire lease");
    assert_eq!(lease.expires_at_ms, 1500);

    // 2. Agent submits a batch at base_rev=5 with DeferOnLease -> queued on the lease.
    let decision = rec.prepare_batch(
        &agent,
        "Agent tweak",
        Some(5),
        5,
        &[StateOp::PcReplace {
            path: "card.pc".to_string(),
            content: "target html\n".to_string(),
        }],
        ConflictPolicy::DeferOnLease,
        1050,
    );
    assert!(matches!(decision, ReconcileDecision::Deferred { .. }));

    // 3. Lease expires at t=1600; another caller checks `active_lease_for` (which previously
    //    discarded the expired lease's deferred batches!).
    assert!(rec.active_lease_for(&path, 1600).is_none());

    // 4. `take_pending_deferred` MUST still yield the deferred batch with its original `base_rev`.
    let pending = rec.take_pending_deferred(1600);
    assert_eq!(pending.len(), 1, "expired lease must not silently drop deferred batches");
    assert_eq!(pending[0].base_rev, Some(5), "deferred batch must preserve original base_rev");
    assert_eq!(pending[0].actor.id, "a:claude");
}

#[test]
fn p0_live_draft_save_fails_closed_and_keeps_draft_if_disk_write_fails() {
    let project_dir = make_temp_project("save_fail_closed");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    // Restrict allowed roots to an unrelated directory so disk persistence MUST fail closed!
    let other_root = std::env::temp_dir().join("dotwork_unrelated_root_p0");
    let _ = fs::create_dir_all(&other_root);

    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open session");

    let button_v1 = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    let button_draft = button_v1.replace("#2563eb", "#ea580c");
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), button_draft)],
            Vec::new(),
            "live-bar",
            "Draft before read-only root",
            None,
        )
        .expect("stage draft");

    // Lock down allowed roots so `persist_pc_changes_to_disk` returns Err.
    store.set_allowed_roots(vec![other_root.clone()]);
    let save_err = store.live_draft_save(&sid, None, None, false, true, "user", "Should fail");
    assert!(
        save_err.is_err(),
        "live_draft_save must fail closed when disk persistence fails instead of returning ok: true"
    );

    // Draft Take must STILL exist and remain recoverable after failed disk write!
    let manifest = store.live_draft_manifest(&sid, None).expect("manifest");
    assert_eq!(
        manifest["hasDraft"], true,
        "Draft Take must NOT be deleted when disk persistence fails"
    );

    let _ = fs::remove_dir_all(&project_dir);
    let _ = fs::remove_dir_all(&other_root);
}

#[test]
fn p1_1_restarted_keep_refuses_to_clobber_same_file_disk_edit() {
    let project_dir = make_temp_project("restart_same_file_conflict");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let button_v1 = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open project");

    // Stage a draft editing `button.pc`.
    let button_draft = button_v1.replace("#2563eb", "#ea580c");
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), button_draft)],
            Vec::new(),
            "live-bar",
            "Draft orange button",
            None,
        )
        .expect("stage draft");

    // Simulate server stopped + user/git editing the SAME `pc/button.pc` on disk.
    let button_newer_disk = button_v1.replace("Buy", "Shipped From IDE");
    fs::write(project_dir.join("pc/button.pc"), &button_newer_disk).unwrap();

    // Restart server and try to Keep without `allow_warnings`.
    let store_restarted = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid_restarted, _, _) = store_restarted
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("reopen after restart");

    let err = store_restarted
        .live_draft_save(&sid_restarted, None, None, false, true, "user", "Keep stale draft")
        .expect_err("Keep after restart must fail closed when the same file changed on disk");
    assert!(
        err.contains("Optimistic concurrency conflict"),
        "expected optimistic concurrency conflict error, got: {err}"
    );
    let disk_after = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    assert_eq!(
        disk_after, button_newer_disk,
        "Newer disk edit must NOT be overwritten on failed Keep"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

#[test]
fn p1_3_multifile_disk_save_rolls_back_first_file_when_second_fails() {
    let project_dir = make_temp_project("multifile_atomic_rollback");
    let hist_dir = project_dir.join("_isolated_history");
    let _env_guard = lock_history_dir(&hist_dir);

    let button_v1 = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    // Pre-create a directory at the second target file path so the second write fails!
    fs::create_dir_all(project_dir.join("src/blocked.tsx")).unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open project");

    let button_draft = button_v1.replace("#2563eb", "#10b981");
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![
                ("pc/button.pc".to_string(), button_draft),
                (
                    "code/src/blocked.tsx".to_string(),
                    "export const x = 1;\n".to_string(),
                ),
            ],
            Vec::new(),
            "live-bar",
            "Two-file save where second fails",
            None,
        )
        .expect("stage two-file draft");

    let save_err = store
        .live_draft_save(&sid, None, None, false, true, "user", "Should roll back both files")
        .expect_err("save must fail when second file target is a directory");
    assert!(
        save_err.contains("Failed to persist saved draft files to disk"),
        "unexpected error: {save_err}"
    );

    // Crucial transactional invariant: file #1 (`pc/button.pc`) MUST STILL BE AT `button_v1`!
    let disk_button = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    assert_eq!(
        disk_button, button_v1,
        "First file must remain untouched / rolled back when second file write fails"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

#[test]
fn p1_5_draft_stage_fails_closed_when_cas_persistence_fails() {
    let project_dir = make_temp_project("cas_persist_failure");
    // Point DOTWORK_HISTORY_DIR at a regular file so directory creation / beat append fails.
    let blocking_file = project_dir.join("_history_is_a_file");
    fs::write(&blocking_file, b"not a dir").unwrap();
    let _env_guard = lock_history_dir(&blocking_file);

    let button_v1 = fs::read_to_string(project_dir.join("pc/button.pc")).unwrap();
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(project_dir.clone()),
            ..OpenSessionInput::default()
        })
        .expect("open project");

    let button_draft = button_v1.replace("#2563eb", "#f43f5e");
    let err = store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("pc/button.pc".to_string(), button_draft)],
            Vec::new(),
            "live-bar",
            "Draft with broken history dir",
            None,
        )
        .expect_err("live_draft_stage_files must fail closed when CAS persistence fails");
    assert!(
        err.contains("Failed to persist live draft to disk"),
        "unexpected error: {err}"
    );

    // In-memory Take ref must have been rolled back cleanly!
    let manifest = store.live_draft_manifest(&sid, None).expect("manifest");
    assert_eq!(
        manifest["hasDraft"], false,
        "Rolled-back draft must not remain active in memory when persistence fails"
    );

    let _ = fs::remove_dir_all(&project_dir);
}

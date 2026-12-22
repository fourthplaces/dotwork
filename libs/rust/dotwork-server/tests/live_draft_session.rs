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

#[test]
fn live_draft_lifecycle_zero_disk_mutation_restart_recovery_and_atomic_save() {
    let project_dir = make_temp_project("lifecycle");
    let hist_dir = project_dir.join("_isolated_history");
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);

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

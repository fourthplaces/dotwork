//! End-to-end verification of the unified `One Immutable TreeView + Pure Projection` invariants:
//! 1. Disk-spilled CAS `BlobStore` for large binaries (`>= 64 KB`)
//! 2. Dropped -> overwritten -> deleted images resolving to immutable `/history/blob/<sha256>` URLs
//! 3. Web backing scripts (`code/dropdown.ts`) bundled per-beat from `TreeView` + script-only tape steps
//!    + cross-boundary `.pc` <-> script coupling gate in `Prepare`
//! 4. Diverged binary asset 3-way conflict detection between `main` and parallel AI Takes
//! 5. Native SwiftUI `companionSources` (`*.swift`) + `assetBlobs` projected per-beat from `TreeView`

use std::sync::Arc;

use dotwork_server::code_bundler::BundleTarget;
use dotwork_server::history_engine::{
    prepare_composition, BeatKind, CommitCompatibility, CommitScope, DraftPick, GraphHistoryStore,
    MAIN_REF,
};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::workspace_store::{
    BlobStore, DocOp, ProjectMetaState, WorkspaceTransaction, BLOB_DISK_SPILL_THRESHOLD,
};

fn test_store() -> Arc<SessionStore> {
    SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    )
}

fn open_test_session(store: &SessionStore, title: &str, engine: &str) -> String {
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some(title.to_string()),
            engine: Some(engine.to_string()),
            ..Default::default()
        })
        .expect("open session");
    sid
}

#[test]
fn test_blob_store_disk_cas_spill_and_zero_copy_readback() {
    let tmp = std::env::temp_dir().join(format!(
        "dotwork-cas-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut store = BlobStore::with_cas_dir(tmp.clone());

    let small = b"small .pc text";
    let (small_sha, _) = store.put(small);
    assert_eq!(store.spilled_count(), 0);
    assert!(store.disk_path(&small_sha).is_none());
    assert_eq!(store.get(&small_sha).unwrap().as_ref(), small);

    let big: Vec<u8> = (0..(BLOB_DISK_SPILL_THRESHOLD + 4096))
        .map(|i| (i % 251) as u8)
        .collect();
    let (big_sha, big_len) = store.put(&big);
    assert_eq!(big_len as usize, big.len());
    assert_eq!(store.spilled_count(), 1, "large binary must spill to disk CAS");
    assert_eq!(store.len(), 2);
    let cas_file = store.disk_path(&big_sha).expect("spilled blob must expose CAS disk path");
    assert!(cas_file.is_file());
    assert_eq!(store.get(&big_sha).unwrap().as_ref(), big.as_slice());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_dropped_overwritten_deleted_image_immutable_blob_urls_and_diff_patch() {
    let store = test_store();
    let sid = open_test_session(&store, "Asset History Test", "html");

    let img_v1 = b"\x89PNG\r\n\x1a\nV1_HERO_BYTES".to_vec();
    let img_v2 = b"\x89PNG\r\n\x1a\nV2_UPDATED_HERO_BYTES".to_vec();
    let pc_with_img = r#"target html
public component Hero {
  render div root {
    img banner(src: "./assets/hero.png")
  }
}
"#;
    let pc_without_img = r#"target html
public component Hero {
  render div root {
    text "Image removed"
  }
}
"#;

    // Beat 1: drop hero.png v1 + reference it
    let mut tx1 = WorkspaceTransaction::new("designer", "designer", "Drop hero.png v1");
    tx1.ops = vec![
        DocOp::PutBlob {
            path: "assets/hero.png".to_string(),
            bytes: img_v1.clone(),
            media_type: Some("image/png".to_string()),
            retention: None,
        },
        DocOp::PutText {
            path: "pc/app.pc".to_string(),
            content: pc_with_img.to_string(),
            media_type: None,
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, tx1).expect("beat 1");

    // Beat 2: overwrite hero.png with v2 (same path, new bytes!)
    let mut tx2 = WorkspaceTransaction::new("designer", "designer", "Overwrite hero.png v2");
    tx2.ops = vec![DocOp::PutBlob {
        path: "assets/hero.png".to_string(),
        bytes: img_v2.clone(),
        media_type: Some("image/png".to_string()),
        retention: None,
    }];
    store.apply_workspace_transaction(&sid, tx2).expect("beat 2");

    // Beat 3: delete hero.png and remove <img>
    let mut tx3 = WorkspaceTransaction::new("designer", "designer", "Delete hero.png");
    tx3.ops = vec![
        DocOp::Delete {
            path: "assets/hero.png".to_string(),
        },
        DocOp::PutText {
            path: "pc/app.pc".to_string(),
            content: pc_without_img.to_string(),
            media_type: None,
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, tx3).expect("beat 3");

    let dag = store.history_beats(&sid).expect("beats");
    let beats = dag["beats"].as_array().unwrap();
    let b1 = beats[1]["id"].as_str().unwrap().to_string();
    let b2 = beats[2]["id"].as_str().unwrap().to_string();
    let b3 = beats[3]["id"].as_str().unwrap().to_string();

    // Direct historical asset lookup returns exact v1, v2, and None (zero live bleed!)
    assert_eq!(
        store.history_asset_at_beat(&sid, &b1, "hero.png").unwrap().as_deref(),
        Some(img_v1.as_slice())
    );
    assert_eq!(
        store.history_asset_at_beat(&sid, &b2, "hero.png").unwrap().as_deref(),
        Some(img_v2.as_slice())
    );
    assert_eq!(store.history_asset_at_beat(&sid, &b3, "hero.png").unwrap(), None);

    // PatchTape emits immutable `/history/blob/<sha>?name=hero.png` URLs and a real patch between b1 -> b2!
    let tape = store
        .history_patch_tape(&sid, "app.pc", Some(vec![b1.clone(), b2.clone(), b3.clone()]))
        .expect("patch tape");
    let initial_json = serde_json::to_string(&tape["initialOutput"]).unwrap();
    assert!(
        initial_json.contains("/history/blob/") && initial_json.contains("hero.png"),
        "expected immutable blob URL in beat 1 output: {initial_json}"
    );
    let step_1_2 = &tape["steps"][0];
    let fwd_patches = step_1_2["fwd"].as_array().unwrap();
    assert!(
        !fwd_patches.is_empty(),
        "overwriting hero.png bytes MUST emit a real HtmlPatch src swap between beat 1 and beat 2!"
    );
    let step_json = serde_json::to_string(fwd_patches).unwrap();
    assert!(
        step_json.contains("/history/blob/"),
        "patch must swap to immutable v2 blob URL: {step_json}"
    );

    // Even AFTER Beat 3 deleted `assets/hero.png`, Beat 1's compiled blob URL still serves exact v1 bytes!
    let b1_compiled = store.history_compile_beat(&sid, &b1, Some("app.pc")).unwrap();
    let b1_str = serde_json::to_string(&b1_compiled).unwrap();
    let marker = "/history/blob/";
    let idx = b1_str.find(marker).expect("blob URL in compiled b1");
    let sha_start = idx + marker.len();
    let sha_v1 = &b1_str[sha_start..sha_start + 64];
    let (served_bytes, _) = store
        .history_blob(&sid, sha_v1)
        .unwrap()
        .expect("deleted historical image blob must remain readable forever");
    assert_eq!(served_bytes, img_v1);
}

#[test]
fn test_dropdown_script_controller_treeview_bundling_and_coupling_gate() {
    let store = test_store();
    let sid = open_test_session(&store, "Dropdown Script Test", "html");

    let pc_dropdown = r#"target html
public component DropdownMenu {
  script(src: "./code/dropdown.ts", target: "web")
  render div root {
    text "Menu"
  }
}
"#;
    let script_v1 = r#"export function mount(ctx: any) {
  ctx.el.setAttribute('data-version', 'v1');
  return { unmount() {} };
}
"#;
    let script_v2 = r#"export function mount(ctx: any) {
  ctx.el.setAttribute('data-version', 'v2-polished');
  return { unmount() {} };
}
"#;

    let mut tx1 = WorkspaceTransaction::new("designer", "designer", "Add Dropdown + script v1");
    tx1.ops = vec![
        DocOp::PutText {
            path: "pc/dropdown.pc".to_string(),
            content: pc_dropdown.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutText {
            path: "code/dropdown.ts".to_string(),
            content: script_v1.to_string(),
            media_type: None,
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, tx1).expect("tx1");

    // Beat 2: edit ONLY `code/dropdown.ts` (zero .pc change!)
    let mut tx2 = WorkspaceTransaction::new("designer", "designer", "Polish dropdown controller v2");
    tx2.ops = vec![DocOp::PutText {
        path: "code/dropdown.ts".to_string(),
        content: script_v2.to_string(),
        media_type: None,
        retention: None,
    }];
    store.apply_workspace_transaction(&sid, tx2).expect("tx2");

    let dag = store.history_beats(&sid).unwrap();
    let beats = dag["beats"].as_array().unwrap();
    let b1 = beats[1]["id"].as_str().unwrap().to_string();
    let b2 = beats[2]["id"].as_str().unwrap().to_string();

    // Bundling at Beat 1 vs Beat 2 returns each beat's exact JS strictly from `TreeView`!
    let out1 = store
        .bundle_code_file_at_beat(&sid, Some(&b1), "dropdown.ts", BundleTarget::WebEsm)
        .unwrap();
    let out2 = store
        .bundle_code_file_at_beat(&sid, Some(&b2), "dropdown.ts", BundleTarget::WebEsm)
        .unwrap();
    assert!(out1.ok && out1.js.contains("v1") && !out1.js.contains("v2-polished"));
    assert!(out2.ok && out2.js.contains("v2-polished"));

    // PatchTape marks the script-only beat with `scriptHashes` + non-zero `visualMagnitude`!
    let tape = store
        .history_patch_tape(&sid, "dropdown.pc", Some(vec![b1.clone(), b2.clone()]))
        .unwrap();
    let h1 = tape["initialScriptHashes"]["dropdown.ts"].as_str().unwrap();
    let h2 = tape["steps"][0]["scriptHashes"]["dropdown.ts"].as_str().unwrap();
    assert_ne!(h1, h2, "script hash must advance on script-only beat");
    assert!(
        tape["steps"][0]["visualMagnitude"].as_u64().unwrap() >= 4,
        "script-only beat must surface non-zero visual magnitude"
    );

    // Cross-boundary `.pc` <-> script coupling gate: fork a Take that deletes `code/dropdown.ts`
    // while keeping `script(src: "./code/dropdown.ts")` in `pc/dropdown.pc` -> Prepare must catch it!
    store.history_create_take(&sid, "ai/broken-script", None).unwrap();
    let mut bad_tx = WorkspaceTransaction::new("ai", "ai", "Remove script accidentally");
    bad_tx.ops = vec![DocOp::Delete {
        path: "code/dropdown.ts".to_string(),
    }];
    let bad_commit = store
        .history_commit_on_take(&sid, "ai/broken-script", bad_tx, None)
        .unwrap();
    let bad_beat = bad_commit["beatId"].as_str().unwrap().to_string();

    let prepared = store
        .history_prepare(
            &sid,
            Some(MAIN_REF),
            &[DraftPick {
                beat_id: bad_beat,
                scope: CommitScope::FullGraph,
            }],
            None,
            false,
        )
        .unwrap();
    assert_eq!(
        prepared["compatibility"], "hasDiagnostics",
        "Prepare gate must catch missing coupled script referenced by .pc!"
    );
    let diags = serde_json::to_string(&prepared["diagnostics"]).unwrap();
    assert!(diags.contains("history.script_coupling_missing"));
}

#[test]
fn test_binary_asset_3way_conflict_detection_between_diverged_takes() {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    let mut tx0 = WorkspaceTransaction::new("designer", "designer", "Initial image");
    tx0.ops = vec![DocOp::PutBlob {
        path: "assets/hero.png".to_string(),
        bytes: b"PNG_BASE_A".to_vec(),
        media_type: Some("image/png".to_string()),
        retention: None,
    }];
    store.commit_tx(tx0, BeatKind::Edit, true, None).unwrap();

    // Fork Take off LCA
    store.create_take("ai/alt-hero", None).unwrap();

    // Main replaces hero.png with B
    let mut tx_main = WorkspaceTransaction::new("designer", "designer", "Main replaces hero.png");
    tx_main.ops = vec![DocOp::PutBlob {
        path: "assets/hero.png".to_string(),
        bytes: b"PNG_MAIN_B".to_vec(),
        media_type: Some("image/png".to_string()),
        retention: None,
    }];
    store.commit_tx(tx_main, BeatKind::Edit, true, None).unwrap();

    // Take independently replaces hero.png with C
    let mut tx_take = WorkspaceTransaction::new("ai", "ai", "Take replaces hero.png");
    tx_take.ops = vec![DocOp::PutBlob {
        path: "assets/hero.png".to_string(),
        bytes: b"PNG_TAKE_C".to_vec(),
        media_type: Some("image/png".to_string()),
        retention: None,
    }];
    let take_out = store
        .commit_tx_on(
            "ai/alt-hero",
            tx_take,
            BeatKind::AiTurn,
            true,
            None,
            Vec::new(),
            None,
        )
        .unwrap();

    let prepared = prepare_composition(
        &store,
        MAIN_REF,
        &[DraftPick {
            beat_id: take_out.beat_id.expect("take beat id"),
            scope: CommitScope::FullGraph,
        }],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(prepared.compatibility, CommitCompatibility::HasConflicts);
    assert!(
        prepared
            .composition_conflicts
            .iter()
            .any(|c| c.path == "assets/hero.png" && c.reason.contains("Binary asset 3-way conflict")),
        "expected explicit binary 3-way conflict, got {:?}",
        prepared.composition_conflicts
    );
}

#[test]
fn test_native_swiftui_companion_sources_and_assets_projected_from_treeview() {
    let store = test_store();
    let sid = open_test_session(&store, "SwiftUI Companion Test", "swiftui");

    let pc_ios = r#"target swiftui
public component MenuScreen {
  render VStack {
    Text { text "Hello iOS" }
  }
}
"#;
    let swift_v1 = "import SwiftUI\nstruct DropdownController { static let items = [\"One\", \"Two\"] }\n";
    let swift_v2 = "import SwiftUI\nstruct DropdownController { static let items = [\"Alpha\", \"Beta\", \"Gamma\"] }\n";

    let mut tx1 = WorkspaceTransaction::new("designer", "designer", "iOS v1");
    tx1.ops = vec![
        DocOp::PutText {
            path: "pc/app.pc".to_string(),
            content: pc_ios.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutText {
            path: "pc/DropdownController.swift".to_string(),
            content: swift_v1.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutBlob {
            path: "assets/badge.png".to_string(),
            bytes: b"IOS_IMG_V1".to_vec(),
            media_type: Some("image/png".to_string()),
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, tx1).unwrap();

    let mut tx2 = WorkspaceTransaction::new("designer", "designer", "iOS v2");
    tx2.ops = vec![
        DocOp::PutText {
            path: "pc/DropdownController.swift".to_string(),
            content: swift_v2.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutBlob {
            path: "assets/badge.png".to_string(),
            bytes: b"IOS_IMG_V2".to_vec(),
            media_type: Some("image/png".to_string()),
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, tx2).unwrap();

    let dag = store.history_beats(&sid).unwrap();
    let beats = dag["beats"].as_array().unwrap();
    let b1 = beats[1]["id"].as_str().unwrap();
    let b2 = beats[2]["id"].as_str().unwrap();

    let c1 = store.history_compile_beat(&sid, b1, Some("app.pc")).unwrap();
    let c2 = store.history_compile_beat(&sid, b2, Some("app.pc")).unwrap();

    assert!(
        c1["payload"]["companionSources"]["DropdownController.swift"]
            .as_str()
            .unwrap()
            .contains("\"One\""),
        "Beat 1 must project DropdownController.swift v1 from TreeView"
    );
    assert!(
        c2["payload"]["companionSources"]["DropdownController.swift"]
            .as_str()
            .unwrap()
            .contains("\"Gamma\""),
        "Beat 2 must project DropdownController.swift v2 from TreeView"
    );
    assert_ne!(
        c1["payload"]["assetBlobs"]["badge.png"],
        c2["payload"]["assetBlobs"]["badge.png"],
        "Beat 1 and Beat 2 must project distinct content-addressed assetBlobs"
    );
}

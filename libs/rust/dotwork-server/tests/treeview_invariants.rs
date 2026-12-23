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
    BlobStore, DocOp, ProjectMetaState, WorkspaceReader, WorkspaceTransaction,
    BLOB_DISK_SPILL_THRESHOLD,
};

fn test_store() -> Arc<SessionStore> {
    SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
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

    // PatchTape emits immutable `/history/blobs/<sha>?name=hero.png` URLs and a real patch between b1 -> b2!
    let tape = store
        .history_patch_tape(&sid, "app.pc", Some(vec![b1.clone(), b2.clone(), b3.clone()]))
        .expect("patch tape");
    let initial_json = serde_json::to_string(&tape["initialOutput"]).unwrap();
    assert!(
        initial_json.contains("/history/blobs/") && initial_json.contains("hero.png"),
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
        step_json.contains("/history/blobs/"),
        "patch must swap to immutable v2 blob URL: {step_json}"
    );

    // Even AFTER Beat 3 deleted `assets/hero.png`, Beat 1's compiled blob URL still serves exact v1 bytes!
    let b1_compiled = store.history_compile_beat(&sid, &b1, Some("app.pc")).unwrap();
    let b1_str = serde_json::to_string(&b1_compiled).unwrap();
    let marker = "/history/blobs/";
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
            source_ref: None,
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
            source_ref: None,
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

    // Native Element-Scoped Time Machine preview returns zero-compile `nativeCrop` descriptor
    // AND Background Truth Path compiles the real AST-spliced SwiftUI TreeView!
    let preview = store
        .history_element_preview(&sid, b1, "app.pc", "el-1", Some("app.pc"))
        .expect("native element preview");
    assert_eq!(preview["mode"], "nativeCrop");
    assert_eq!(preview["targetId"], "swiftui");
    assert_eq!(preview["output"]["historyElementCrop"]["pastBeatId"], b1);
    assert_eq!(preview["output"]["historyElementCrop"]["baseBeatId"], b2);
    assert_eq!(preview["output"]["historyElementCrop"]["elementId"], "el-1");
    assert_eq!(preview["output"]["historyElementCrop"]["file"], "app.pc");

    let root_id = c2["nodes"][0]["sourceId"].as_str().expect("root sourceId");
    let spliced_swift = store
        .history_compile_spliced_element(&sid, b1, "app.pc", root_id, Some("app.pc"))
        .expect("background truth spliced SwiftUI compile");
    assert_eq!(spliced_swift["targetId"], "swiftui");
    assert!(
        spliced_swift["payload"]["instrumentedSwift"]
            .as_str()
            .unwrap_or("")
            .contains("MenuScreen"),
        "spliced SwiftUI payload must contain valid instrumentedSwift"
    );

    // Custom vibe-coded in-process engines (`custom/*`, `dotwork/brushwork`, `dotwork/skin`)
    // automatically use `payloadSplice` in `< 5ms` with ZERO custom-engine code!
    let custom_sid = open_test_session(&store, "Custom Engine Splice Test", "custom/neon-orb");
    let schema_json = r#"{
      "targetId": "custom/neon-orb",
      "elements": {
        "Stage": { "canHaveChildren": true, "props": {} },
        "Orb": { "canHaveChildren": false, "props": { "radius": { "type": "number" }, "hue": { "type": "number" } } }
      }
    }"#;
    let pc_v1 = r#"target custom/neon-orb
public component Main {
  render Stage {
    Orb hero(radius: 24, hue: 180)
    Orb side(radius: 12, hue: 40)
  }
}
"#;
    let pc_v2 = r#"target custom/neon-orb
public component Main {
  render Stage {
    Orb hero(radius: 64, hue: 320)
    Orb side(radius: 99, hue: 12)
  }
}
"#;
    let mut ctx1 = WorkspaceTransaction::new("designer", "designer", "Custom v1");
    ctx1.ops = vec![
        DocOp::PutText {
            path: "engines/neon-orb/schema.json".to_string(),
            content: schema_json.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutText {
            path: "pc/app.pc".to_string(),
            content: pc_v1.to_string(),
            media_type: None,
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&custom_sid, ctx1).unwrap();
    let mut ctx2 = WorkspaceTransaction::new("designer", "designer", "Custom v2");
    ctx2.ops = vec![DocOp::PutText {
        path: "pc/app.pc".to_string(),
        content: pc_v2.to_string(),
        media_type: None,
        retention: None,
    }];
    store.apply_workspace_transaction(&custom_sid, ctx2).unwrap();

    let cdag = store.history_beats(&custom_sid).unwrap();
    let cbeats = cdag["beats"].as_array().unwrap();
    let cb1 = cbeats[1]["id"].as_str().unwrap();
    let cb2 = cbeats[2]["id"].as_str().unwrap();
    let cc2 = store.history_compile_beat(&custom_sid, cb2, Some("app.pc")).unwrap();
    let hero_id = cc2["nodes"][0]["children"][0]["sourceId"]
        .as_str()
        .expect("hero Orb sourceId");

    let custom_preview = store
        .history_element_preview(&custom_sid, cb1, "app.pc", hero_id, Some("app.pc"))
        .expect("custom engine payloadSplice preview");
    assert_eq!(custom_preview["mode"], "payloadSplice");
    assert_eq!(custom_preview["targetId"], "custom/neon-orb");
    let out_str = serde_json::to_string(&custom_preview["output"]).unwrap();
    assert!(
        out_str.contains("24") && out_str.contains("99"),
        "payloadSplice must splice ONLY hero Orb from v1 (radius:24) while preserving side Orb from v2 (radius:99): {out_str}"
    );

    // Brushwork single-layer stroke isolation via generic `assets/*` carryover:
    // Beat 1 seeds sky + tree paintings, Beat 2 repaints sky, Beat 3 repaints tree.
    // Isolating `sky` tracks ONLY Beat 1 & Beat 2 (skipping unrelated Beat 3!), and previewing Beat 1
    // returns sky's v1 strokes alongside tree's live v2 strokes!
    let bw_sid = open_test_session(&store, "Brushwork Stroke Isolation", "dotwork/brushwork");
    let bw_pc = r#"target dotwork/brushwork
public component Canvas {
  render Book {
    Scene main {
      Entity sky(painting: "sky", x: 0, y: 0)
      Entity tree(painting: "tree", x: 120, y: 0)
    }
  }
}
"#;
    let mut btx1 = WorkspaceTransaction::new("designer", "designer", "Paintings v1");
    btx1.ops = vec![
        DocOp::PutText {
            path: "pc/app.pc".to_string(),
            content: bw_pc.to_string(),
            media_type: None,
            retention: None,
        },
        DocOp::PutText {
            path: "assets/paintings/sky.json".to_string(),
            content: r#"{"strokes":[{"id":"sky-v1"}]}"#.to_string(),
            media_type: Some("application/json".to_string()),
            retention: None,
        },
        DocOp::PutText {
            path: "assets/paintings/tree.json".to_string(),
            content: r#"{"strokes":[{"id":"tree-v1"}]}"#.to_string(),
            media_type: Some("application/json".to_string()),
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&bw_sid, btx1).unwrap();

    let mut btx2 = WorkspaceTransaction::new("designer", "designer", "Repaint sky");
    btx2.ops = vec![DocOp::PutText {
        path: "assets/paintings/sky.json".to_string(),
        content: r#"{"strokes":[{"id":"sky-v2"}]}"#.to_string(),
        media_type: Some("application/json".to_string()),
        retention: None,
    }];
    store.apply_workspace_transaction(&bw_sid, btx2).unwrap();

    let mut btx3 = WorkspaceTransaction::new("designer", "designer", "Repaint tree");
    btx3.ops = vec![DocOp::PutText {
        path: "assets/paintings/tree.json".to_string(),
        content: r#"{"strokes":[{"id":"tree-v2"}]}"#.to_string(),
        media_type: Some("application/json".to_string()),
        retention: None,
    }];
    store.apply_workspace_transaction(&bw_sid, btx3).unwrap();

    let bdag = store.history_beats(&bw_sid).unwrap();
    let bbeats = bdag["beats"].as_array().unwrap();
    let bb1 = bbeats[1]["id"].as_str().unwrap();
    let bb2 = bbeats[2]["id"].as_str().unwrap();
    let _bb3 = bbeats[3]["id"].as_str().unwrap();
    let bw_doc = paperclip::parse_document(bw_pc, "app.pc").unwrap();
    let sky_id = match &bw_doc.components[0].render.as_ref().unwrap().children[0] {
        paperclip::ast::ChildNode::Element(scene) => match &scene.children[0] {
            paperclip::ast::ChildNode::Element(sky) => sky.id.clone(),
            _ => panic!("expected sky Entity"),
        },
        _ => panic!("expected Scene"),
    };
    let sky_beats = store
        .history_element_beats_on_ref(&bw_sid, "app.pc", &sky_id, Some("main"))
        .expect("sky element beats");
    let sky_ids: Vec<&str> = sky_beats
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["beatId"].as_str())
        .collect();
    assert_eq!(
        sky_ids,
        vec![bb1, bb2],
        "isolating sky must track sky.json changes (b1, b2) and skip unrelated tree.json edit (b3)"
    );

    let sky_preview = store
        .history_element_preview(&bw_sid, bb1, "app.pc", &sky_id, Some("app.pc"))
        .expect("brushwork payloadSplice preview");
    assert_eq!(sky_preview["mode"], "payloadSplice");
    let bw_out = serde_json::to_string(&sky_preview["output"]).unwrap();
    assert!(
        bw_out.contains("sky-v1") && bw_out.contains("tree-v2"),
        "Brushwork isolated preview must carry historical sky-v1 strokes alongside live tree-v2 strokes: {bw_out}"
    );
}

#[test]
fn test_git_history_adapter_reads_commits_renames_assets_branches_and_dirty_working_tree() {
    use std::process::Command;

    let tmp = std::env::temp_dir().join(format!(
        "dotwork-git-adapter-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let proj = tmp.join("design-app");
    std::fs::create_dir_all(proj.join("pc")).unwrap();
    std::fs::create_dir_all(proj.join("code")).unwrap();
    std::fs::create_dir_all(proj.join("assets")).unwrap();

    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&tmp)
            .env("GIT_AUTHOR_NAME", "Ada Designer")
            .env("GIT_AUTHOR_EMAIL", "ada@dotwork.test")
            .env("GIT_COMMITTER_NAME", "Ada Designer")
            .env("GIT_COMMITTER_EMAIL", "ada@dotwork.test")
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    git(&["init", "-b", "main"]);

    // Commit 1: initial tokens + app + dropdown script + hero image
    std::fs::write(
        proj.join("pc/tokens.pc"),
        "target any\npublic token accent = #3b82f6\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("pc/home.pc"),
        "target html\nimport \"./tokens.pc\" as t\npublic component Home { render div { style { color: var(t.accent) } text \"v1\" } }\n",
    )
    .unwrap();
    std::fs::write(proj.join("code/dropdown.ts"), "export const v = 1;\n").unwrap();
    std::fs::write(proj.join("assets/hero.png"), b"\x89PNG_V1").unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "feat: initial Slate Blue design"]);

    // Commit 2: shift token to Violet + rename home.pc -> app.pc
    std::fs::write(
        proj.join("pc/tokens.pc"),
        "target any\npublic token accent = #8b5cf6\n",
    )
    .unwrap();
    git(&["mv", "design-app/pc/home.pc", "design-app/pc/app.pc"]);
    git(&["add", "."]);
    git(&["commit", "-m", "refactor: shift accent to Violet and rename home -> app"]);

    // Fork side branch `feat/emerald` with a diverged Emerald theme commit
    git(&["checkout", "-b", "feat/emerald"]);
    std::fs::write(
        proj.join("pc/tokens.pc"),
        "target any\npublic token accent = #10b981\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "feat: emerald theme branch"]);

    // Return to main and make Commit 3 (Amber)
    git(&["checkout", "main"]);
    std::fs::write(
        proj.join("pc/tokens.pc"),
        "target any\npublic token accent = #f59e0b\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "feat: amber release palette"]);

    // Make an uncommitted working-tree edit on disk!
    std::fs::write(
        proj.join("pc/tokens.pc"),
        "target any\npublic token accent = #ec4899\n",
    )
    .unwrap();

    // 1. Direct pure `load_git_history_into_store` test
    let mut gstore = GraphHistoryStore::new(ProjectMetaState::default());
    let report = dotwork_server::history_engine::load_git_history_into_store(
        &proj,
        &mut gstore,
        &dotwork_server::history_engine::GitHistoryOptions::default(),
    )
    .expect("load git")
    .expect("detected git repo");

    assert_eq!(report.commits_imported, 4, "3 main commits + 1 feat/emerald branch commit");
    assert!(
        report.branches_imported.contains(&"git/feat/emerald".to_string()),
        "side branch must be imported as a DAG Take: {:?}",
        report.branches_imported
    );
    assert!(
        gstore.beats().iter().all(|b| b.external_ref.as_deref().unwrap_or("").starts_with("git:")),
        "every Git beat carries exact git:<sha> external_ref"
    );
    assert!(
        gstore.beats().iter().any(|b| b.ops.iter().any(|op| matches!(op, dotwork_server::history_engine::HistoryOp::Move { from, to, .. } if from == "pc/home.pc" && to == "pc/app.pc"))),
        "git mv must be reconstructed as HistoryOp::Move!"
    );

    // Side branch Take has Emerald token while main tip has Amber!
    let emerald_bid = gstore.refs().get("git/feat/emerald").unwrap().clone();
    assert!(gstore
        .project_beat(&emerald_bid)
        .unwrap()
        .read_text("pc/tokens.pc")
        .unwrap()
        .contains("#10b981"));
    assert!(gstore
        .live_view()
        .read_text("pc/tokens.pc")
        .unwrap()
        .contains("#f59e0b"));

    // 2. Ambient `SessionStore::open_session` auto-hydrates Git history + uncommitted working-tree beat!
    let sstore = test_store();
    let (sid, _, _) = sstore
        .open_session(OpenSessionInput {
            source_path: Some(proj.join("pc/app.pc")),
            ..Default::default()
        })
        .expect("open disk session inside git repo");
    let dag = sstore.history_beats(&sid).unwrap();
    let beats = dag["beats"].as_array().unwrap();
    assert!(
        beats.len() >= 4,
        "expected ambient Git commits + uncommitted working-tree beat, got {}",
        beats.len()
    );
    assert_eq!(
        beats.last().unwrap()["label"].as_str(),
        Some("Working tree (uncommitted)"),
        "dirty disk edit must layer cleanly on top of Git HEAD!"
    );
    assert!(
        dag["refs"].get("git/feat/emerald").is_some(),
        "local Git branch must surface immediately in session refs as a Take!"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

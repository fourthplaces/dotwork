//! Universal Multi-Engine History Mux, Cross-Target Element Time Machine, & 4-Stage
//! Prepare-Commit Pipeline Fuzz & Conformance Suite.
//!
//! Proves in total isolation (zero Studio UI):
//!   1. ONE `UniversalMux` drives ALL 5 engine families identically (HTML + `<Mount>`,
//!      `dotwork/skin` WGSL/GPU, `dotwork/brushwork`, `custom/*` Lottie/Web/GPU, and
//!      `Surface::Native` iOS SwiftUI + Android Kotlin Compose) with zero stale bleed,
//!      zero 404s on deleted assets, zero `std::fs` companion reads, zero native compile storms,
//!      and strict per-viewer isolation.
//!   2. Isolated Element Time Machine & Detach/Fork/Upstream work across EVERY hard scenario:
//!      3-hop nested deleted components, named `slot`/`insert` preservation, raw-text `sourceId`
//!      rewrites (Tier 2/3 matching), moved files, mid-history created elements, AND non-HTML
//!      targets (`target swiftui` & `target compose`)!
//!   3. Full 4-stage `prepare_commit_with_pipeline`: non-`.pc` asset/shader closure,
//!      `reconciler::FieldLock` enforcement, bounded Stage-3 `CommitRepairProvider` (max 2 passes,
//!      strict file write-scope, lock rejection, offline degradation), and single-step atomic Undo!

use std::collections::BTreeMap;

use dotwork_server::history_engine::{
    apply_prepared_commit, build_patch_tape, check_take_overlap, filter_beats_for_element,
    load_workspace_pc_graph, prepare_commit, prepare_commit_with_pipeline, prepare_composition,
    BeatKind, CommitCompatibility, CommitRepairProposal, CommitRepairProvider, CommitRepairRequest,
    CommitScope, DraftPick, GraphHistoryStore, HtmlCompileCache, PatchTapeStep, SurfaceSnap,
    MAIN_REF, MAX_AUTO_REPAIR_PASSES,
};
use dotwork_server::history_targets::{
    build_impact_gallery, build_schema_registry_for_view, build_universal_tape,
    BrushworkTargetAdapter, CustomEnginePatch, CustomEngineTargetAdapter, HtmlTargetAdapter,
    NativeStreamFrame, NativeStreamTargetAdapter, NativeViewportSpec, SkinTargetAdapter,
    TargetPatchAdapter, UniversalMux,
};
use dotwork_server::reconciler::FieldPath;
use dotwork_server::workspace_store::{
    DesignMetaState, DocOp, ProjectMetaState, RetentionPolicy, WorkspaceReader,
    WorkspaceTransaction,
};
use dotwork_paperclip::paperclip_native::{compile_compose, compile_swiftui};
use paperclip::graft::{ElementMatchKind, GraftStrategy};
use paperclip::{validate_graph, DiagnosticSeverity};
use serde_json::json;

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e3779b97f4a7c15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() as usize) % n }
    }
    fn hex(&mut self) -> String {
        format!("#{:06x}", (self.next_u64() & 0xffffff) as u32)
    }
}

fn find_named_el_id(doc: &paperclip::Document, name: &str) -> Option<String> {
    fn walk(el: &paperclip::ElementNode, name: &str) -> Option<String> {
        if el.name.as_deref() == Some(name) {
            return Some(el.id.clone());
        }
        for ch in &el.children {
            if let paperclip::ChildNode::Element(c) = ch {
                if let Some(id) = walk(c, name) {
                    return Some(id);
                }
            }
        }
        None
    }
    doc.components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .find_map(|r| walk(r, name))
}

/// Generic proof that ANY `TargetPatchAdapter` obeys 100% forward/backward tape parity AND
/// random `UniversalMux` `Committed ↔ Draft(T)` parity with zero stale state bleed!
fn assert_universal_adapter_roundtrip<A: TargetPatchAdapter>(
    store: &GraphHistoryStore,
    adapter: &mut A,
    canvas_rel: &str,
    rng: &mut Rng,
) {
    let beat_ids: Vec<String> = store.beats().iter().map(|b| b.id.clone()).collect();
    let tape = build_universal_tape(store, adapter, canvas_rel, &beat_ids)
        .unwrap_or_else(|e| panic!("build_universal_tape failed for {}: {e}", adapter.target_id()));

    // Fresh canonical states for every beat
    let head_ws = format!("pc/{}", paperclip::semantic::normalize_path(canvas_rel));
    let fresh: Vec<A::State> = beat_ids
        .iter()
        .map(|bid| {
            let b = store.get_beat(bid).unwrap();
            let v = store.project_beat(bid).unwrap();
            let hist_ws = store.trace_path_lineage(store.live_beat_id(), bid, &head_ws);
            let hist_rel = hist_ws.strip_prefix("pc/").unwrap_or(&hist_ws);
            adapter
                .project_state(store, &v, bid, &b.tree_sha256, hist_rel)
                .unwrap()
        })
        .collect();

    // 1. Forward tape pass (Beat 0 -> Beat N)
    let mut mirror = tape.initial_state.clone();
    assert_eq!(mirror, fresh[0], "{}: initial parity", adapter.target_id());
    for (i, step) in tape.steps.iter().enumerate() {
        adapter.apply_patch(&mut mirror, &step.fwd).unwrap();
        assert_eq!(
            mirror,
            fresh[i + 1],
            "{}: forward tape diverged at beat {}",
            adapter.target_id(),
            i + 1
        );
    }

    // 2. Backward tape pass (Beat N -> Beat 0) — catches any stale-param bleed immediately!
    for (i, step) in tape.steps.iter().enumerate().rev() {
        adapter.apply_patch(&mut mirror, &step.rev).unwrap();
        assert_eq!(
            mirror,
            fresh[i],
            "{}: backward tape diverged at beat {i} (stale state bleed!)",
            adapter.target_id()
        );
    }

    // 3. Random UniversalMux jumps + Committed swap-back
    let live_sha_before = store.live_tree_sha256().to_string();
    let mut mux = UniversalMux::attach_live("viewer-a", store, adapter, canvas_rel).unwrap();
    let mut mux_mirror = mux.displayed_state.clone();
    for _ in 0..16 {
        if rng.range(4) == 0 {
            let p = mux.switch_to_committed(store, adapter).unwrap();
            adapter.apply_patch(&mut mux_mirror, &p).unwrap();
            assert_eq!(mux_mirror, *fresh.last().unwrap());
        } else {
            let idx = rng.range(beat_ids.len());
            let p = mux.switch_to_draft(store, adapter, &beat_ids[idx]).unwrap();
            adapter.apply_patch(&mut mux_mirror, &p).unwrap();
            assert_eq!(mux_mirror, fresh[idx]);
        }
        assert_eq!(store.live_tree_sha256(), live_sha_before);
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 1 — ONE `UniversalMux` Across ALL 5 Rendering Engine Families
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn fuzz_universal_mux_across_all_5_engine_families() {
    let mut rng = Rng::new(7777);

    // ── 1A. HTML + `<Mount>` Adapter ─────────────────────────────────────────
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/skin.pc",
                "target dotwork/skin\npublic component Glow {\n  render Layer root {}\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/page.pc",
                "target html\nimport \"./skin.pc\" as sk\npublic component Page {\n  render div root {\n    sk.Glow bg()\n    h1 title { text \"v1\" }\n  }\n}\n",
            )
            .unwrap();
        for step in 0..10 {
            let mut tx = WorkspaceTransaction::new("user", "user", format!("HTML+Mount {step}"));
            if step % 2 == 0 {
                tx.ops.push(DocOp::PutText {
                    path: "pc/skin.pc".to_string(),
                    content: format!(
                        "target dotwork/skin\npublic token tint = {}\npublic component Glow {{\n  render Layer root {{}}\n}}\n",
                        rng.hex()
                    ),
                    media_type: None,
                    retention: None,
                });
            } else {
                tx.ops.push(DocOp::PutText {
                    path: "pc/page.pc".to_string(),
                    content: format!(
                        "target html\nimport \"./skin.pc\" as sk\npublic component Page {{\n  render div root {{\n    sk.Glow bg()\n    h1 title {{ text \"v{step}\" }}\n  }}\n}}\n"
                    ),
                    media_type: None,
                    retention: None,
                });
            }
            store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
        }
        let mut adapter = HtmlTargetAdapter::new();
        assert_universal_adapter_roundtrip(&store, &mut adapter, "page.pc", &mut rng);
    }

    // ── 1B. `dotwork/skin` (WGSL/WebGPU) Adapter — Proves ZERO Stale Param Bleed & Blob Slots ─
    {
        let mut meta0 = ProjectMetaState {
            engine: Some("skin".to_string()),
            render_module_id: Some("currents-wgsl".to_string()),
            active_design_id: "main".to_string(),
            ..ProjectMetaState::default()
        };
        let mut ds0 = DesignMetaState::default();
        ds0.params.insert("turbulence".to_string(), json!(0.8));
        ds0.params.insert("legacySparkle".to_string(), json!(1.5));
        ds0.roles.insert("primary".to_string(), "#f59e0b".to_string());
        meta0.design_states.insert("main".to_string(), ds0);

        let mut store = GraphHistoryStore::new(meta0);
        store
            .seed_text(
                "pc/skin.pc",
                "target dotwork/skin\npublic token accent = #f59e0b\npublic component Currents {\n  prop lines = 64\n  render Skin root(temporal: \"continuous\") {\n    Pass mainPass(kind: \"wgsl\", entry: \"currents.wgsl\")\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text("shaders/currents.wgsl", "@fragment fn main() -> @location(0) vec4f { return vec4f(1.0); }")
            .unwrap();
        store
            .seed_blob("assets/grain.png", &[1, 2, 3, 4])
            .unwrap();

        for step in 0..12 {
            let mut meta = store.live_view().meta().clone();
            let mut ds = DesignMetaState::default();
            ds.params.insert("turbulence".to_string(), json!(0.2 + step as f64 * 0.05));
            // Drop `legacySparkle` on odd steps, add `bloom` on even steps -> tests stale param reset!
            if step % 2 == 0 {
                ds.params.insert("bloom".to_string(), json!(0.9));
                ds.roles.insert("accent".to_string(), rng.hex());
            } else {
                ds.roles.insert("primary".to_string(), rng.hex());
            }
            meta.render_module_id = Some(if step < 6 { "currents-wgsl" } else { "tide-wgsl" }.to_string());
            meta.design_states.insert("main".to_string(), ds);

            let mut tx = WorkspaceTransaction::new("user", "user", format!("Skin {step}"));
            tx.next_meta = Some(meta);
            if step % 3 == 0 {
                tx.ops.push(DocOp::PutText {
                    path: "shaders/currents.wgsl".to_string(),
                    content: format!("// v{step}\n@fragment fn main() -> @location(0) vec4f {{ return vec4f(0.{step}); }}"),
                    media_type: None,
                    retention: None,
                });
            }
            if step == 7 {
                // Delete `assets/grain.png` in Beat #8 — historical beats MUST still have valid `/api/blobs/<sha>`!
                tx.ops.push(DocOp::Delete {
                    path: "assets/grain.png".to_string(),
                });
            }
            store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
        }
        let mut adapter = SkinTargetAdapter::new();
        assert_universal_adapter_roundtrip(&store, &mut adapter, "skin.pc", &mut rng);

        // Explicitly prove Beat #1's deleted `assets/grain.png` still resolves cleanly in BlobStore!
        let v1 = store.project_beat("b-1").unwrap();
        let st1 = adapter.project_state(&store, &v1, "b-1", &store.get_beat("b-1").unwrap().tree_sha256, "skin.pc").unwrap();
        let blob_url = st1.slot_blob_urls.get("assets/grain.png").expect("historical grain slot");
        let sha = blob_url.strip_prefix("/api/blobs/").unwrap();
        assert!(store.blob_store().get(sha).is_some(), "historical blob must exist in BlobStore!");
    }

    // ── 1C. `dotwork/brushwork` Adapter — Backplate Blob URLs & Override Reset ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState {
            engine: Some("brushwork".to_string()),
            active_design_id: "scene1".to_string(),
            ..ProjectMetaState::default()
        });
        store
            .seed_text(
                "pc/story.pc",
                r#"target dotwork/brushwork
public component BoatHero {
  render Entity(kind: "painting", painting: asset("assets/sky_v1.png", layer: "subject")) {
    Flow(kind: "wave", duration: 8.5, far: 0.008)
  }
}
public component NightCrossing {
  render Book(name: "Night Crossing") {
    Scene act1(name: "Harbor") {
      BoatHero boat(at: [0, 0], size: 0.9)
    }
  }
}
"#,
            )
            .unwrap();
        store.seed_blob("assets/sky_v1.png", &[10, 20, 30]).unwrap();
        for step in 0..8 {
            let mut tx = WorkspaceTransaction::new("Claude", "ai", format!("Brushwork {step}"));
            let mut meta = store.live_view().meta().clone();
            let mut ds = DesignMetaState::default();
            if step % 2 == 0 {
                ds.params.insert("wind".to_string(), json!(0.6));
            }
            meta.design_states.insert("scene1".to_string(), ds);
            tx.next_meta = Some(meta);
            let asset_name = if step < 4 { "assets/sky_v1.png" } else { "assets/sky_v2.png" };
            tx.ops.push(DocOp::PutText {
                path: "pc/story.pc".to_string(),
                content: format!(
                    "target dotwork/brushwork\npublic token glow = {}\npublic component BoatHero {{\n  render Entity(kind: \"painting\", painting: asset(\"{asset_name}\", layer: \"subject\")) {{\n    Flow(kind: \"wave\", duration: 8.5, far: 0.008)\n  }}\n}}\npublic component NightCrossing {{\n  render Book(name: \"Night Crossing\") {{\n    Scene act1(name: \"Harbor\") {{\n      BoatHero boat(at: [0, 0], size: 0.9)\n    }}\n  }}\n}}\n",
                    rng.hex()
                ),
                media_type: None,
                retention: None,
            });
            if step == 4 {
                tx.ops.push(DocOp::Delete {
                    path: "assets/sky_v1.png".to_string(),
                });
                tx.ops.push(DocOp::PutBlob {
                    path: "assets/sky_v2.png".to_string(),
                    bytes: vec![40, 50, 60],
                    media_type: Some("image/png".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            store.commit_tx(tx, BeatKind::AiTurn, true, None).unwrap();
        }
        let mut adapter = BrushworkTargetAdapter::new();
        assert_universal_adapter_roundtrip(&store, &mut adapter, "story.pc", &mut rng);
    }

    // ── 1D. `custom/lottie` (`defineWebEngine` / `defineGpuEngine`) — HotScene vs ReloadBundle ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "engines/lottie/engine.ts",
                "export default defineWebEngine({ targetId: 'custom/lottie', v: 1 });",
            )
            .unwrap();
        store
            .seed_text(
                "pc/anim.pc",
                "target custom/lottie\npublic component Rocket {\n  render Layer ship {}\n}\n",
            )
            .unwrap();
        store
            .seed_blob("assets/rocket.lottie", b"{\"v\":\"5.9.0\",\"fr\":60}")
            .unwrap();

        // Beat #2: Scene-only edit -> MUST produce `HotSceneSwap` (NOT `ReloadEngineBundle`!)
        let mut tx2 = WorkspaceTransaction::new("user", "user", "Tweak speed");
        tx2.ops.push(DocOp::PutText {
            path: "pc/anim.pc".to_string(),
            content: "target custom/lottie\npublic token speed = 1.5\npublic component Rocket {\n  render Layer ship {}\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b2 = store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap().beat_id.unwrap();

        // Beat #3: Engine JS code edit -> MUST produce `ReloadEngineBundle`!
        let mut tx3 = WorkspaceTransaction::new("Claude", "ai", "Upgrade lottie engine.ts");
        tx3.ops.push(DocOp::PutText {
            path: "engines/lottie/engine.ts".to_string(),
            content: "export default defineWebEngine({ targetId: 'custom/lottie', v: 2 });".to_string(),
            media_type: None,
            retention: None,
        });
        let b3 = store.commit_tx(tx3, BeatKind::AiTurn, true, None).unwrap().beat_id.unwrap();

        let mut adapter = CustomEngineTargetAdapter::new("custom/lottie");
        let tape = build_universal_tape(&store, &mut adapter, "anim.pc", &["b-1".into(), b2, b3]).unwrap();
        assert!(matches!(tape.steps[0].fwd, CustomEnginePatch::HotSceneSwap { reset_overrides: true, .. }));
        assert!(matches!(tape.steps[1].fwd, CustomEnginePatch::ReloadEngineBundle { .. }));
        assert_universal_adapter_roundtrip(&store, &mut adapter, "anim.pc", &mut rng);
    }

    // ── 1E. `Surface::Native` (iOS SwiftUI + Android Kotlin Compose) — Zero Rebuilds + Multi-Viewer ─
    for (target_id, pc_v1, pc_v2, comp_ext, comp_v1, comp_v2) in [
        (
            "swiftui",
            "target swiftui\npublic component WorkoutScreen {\n  render VStack root {\n    Text title { text \"v1\" }\n  }\n}\n",
            "target swiftui\npublic component WorkoutScreen {\n  render VStack root {\n    Text title { text \"v2\" }\n  }\n}\n",
            "pc/WorkoutController.swift",
            "struct DotworkPreviewRoot { let v = 1 }",
            "struct DotworkPreviewRoot { let v = 2 }",
        ),
        (
            "compose",
            "target compose\npublic component WorkoutScreen {\n  render Column root {\n    Text title { text \"v1\" }\n  }\n}\n",
            "target compose\npublic component WorkoutScreen {\n  render Column root {\n    Text title { text \"v2\" }\n  }\n}\n",
            "pc/WorkoutController.kt",
            "object PreviewState { val v = 1 }",
            "object PreviewState { val v = 2 }",
        ),
    ] {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store.seed_text("pc/workout.pc", pc_v1).unwrap();
        store.seed_text(comp_ext, comp_v1).unwrap();
        store.attach_surface_snap(
            "b-1",
            b"PNG_V1_IPHONE_DARK",
            Some(b"{\"title\":{\"x\":10,\"y\":20,\"width\":120,\"height\":30,\"sourceId\":\"title\"}}"),
            SurfaceSnap {
                target_id: target_id.to_string(),
                canvas_path: "pc/workout.pc".to_string(),
                component: Some("WorkoutScreen".to_string()),
                png_sha256: String::new(),
                rects_sha256: None,
                width: 393,
                height: 852,
                scale: 2.0,
                color_scheme: "dark".to_string(),
            },
        );

        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Update native screen + controller");
        tx2.ops.push(DocOp::PutText {
            path: "pc/workout.pc".to_string(),
            content: pc_v2.to_string(),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: comp_ext.to_string(),
            content: comp_v2.to_string(),
            media_type: None,
            retention: None,
        });
        let b2 = store.commit_tx(tx2, BeatKind::AiTurn, true, None).unwrap().beat_id.unwrap();
        store.attach_surface_snap(
            &b2,
            b"PNG_V2_IPHONE_DARK",
            Some(b"{\"title\":{\"x\":10,\"y\":24,\"width\":140,\"height\":32,\"sourceId\":\"title\"}}"),
            SurfaceSnap {
                target_id: target_id.to_string(),
                canvas_path: "pc/workout.pc".to_string(),
                component: Some("WorkoutScreen".to_string()),
                png_sha256: String::new(),
                rects_sha256: None,
                width: 393,
                height: 852,
                scale: 2.0,
                color_scheme: "dark".to_string(),
            },
        );

        // Two independent viewers on the SAME store!
        let mut adapter_a = NativeStreamTargetAdapter::new(NativeViewportSpec {
            target_id: target_id.to_string(),
            component: Some("WorkoutScreen".to_string()),
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
        });
        let mut adapter_b = NativeStreamTargetAdapter::new(NativeViewportSpec {
            target_id: target_id.to_string(),
            component: Some("WorkoutScreen".to_string()),
            width: 820, // iPad Light -> tests honest ClosestPreset mismatch!
            height: 1180,
            scale: 2.0,
            color_scheme: "light".to_string(),
        });

        let mut viewer_a = UniversalMux::attach_live("alice", &store, &mut adapter_a, "workout.pc").unwrap();
        let mut viewer_b = UniversalMux::attach_live("bob", &store, &mut adapter_b, "workout.pc").unwrap();

        // Viewer A scrubs to Beat #1 -> ExactSettle + zero native rebuild + companion file from TreeView!
        let p_a = viewer_a.switch_to_draft(&store, &mut adapter_a, "b-1").unwrap();
        assert!(!p_a.triggered_native_rebuild, "{target_id}: scrubbing must NEVER trigger native rebuild!");
        assert!(matches!(p_a.next_state.frame, NativeStreamFrame::ExactSettle { .. }));
        assert_ne!(
            p_a.next_state.companion_hashes.get(comp_ext),
            viewer_b.displayed_state.companion_hashes.get(comp_ext),
            "{target_id}: companion controller must come from TreeView(T), NOT disk HEAD!"
        );

        // Viewer B on iPad Light sees honest `ClosestPreset` (never distorts or compiles blindly!)
        assert!(matches!(
            viewer_b.displayed_state.frame,
            NativeStreamFrame::ClosestPreset {
                captured_width: 393,
                captured_height: 852,
                ..
            }
        ));

        // Background Beat #3 arrives (cold, no SurfaceSnap yet) -> Viewer B updates live, Viewer A stays anchored!
        let mut tx3 = WorkspaceTransaction::new("Codex", "ai", "External native edit");
        tx3.ops.push(DocOp::PutText {
            path: "pc/workout.pc".to_string(),
            content: pc_v1.replace("v1", "v3"),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx3, BeatKind::AiTurn, true, None).unwrap();

        assert!(viewer_a.on_live_advanced(&store, &mut adapter_a).unwrap().is_none());
        assert_eq!(viewer_a.live_updates_behind, 1);

        let p_b = viewer_b.on_live_advanced(&store, &mut adapter_b).unwrap().expect("Bob on Live receives update");
        assert!(matches!(
            p_b.next_state.frame,
            NativeStreamFrame::OnDemandBuildRequired { .. }
        ));
    }

    println!("[universal_targets_fuzz] ALL 5 engine families (HTML, Skin, Brushwork, Custom/Lottie, iOS SwiftUI + Android Compose) verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 2 — Isolated Element Selection & Time Machine Across EVERY Hard Scenario
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn isolated_element_selection_every_scenario_including_swiftui_and_compose() {
    // ── Scenario A & B: 3-Hop Nested Deleted Child + Named Slot Preservation ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text("pc/tokens.pc", "target html\npublic token gold = #f59e0b\npublic token keep = #111111\n")
            .unwrap();
        store
            .seed_text(
                "pc/icon.pc",
                "target html\nimport \"./tokens.pc\" as tk\npublic component Sparkle {\n  render span dot {\n    style { color: var(tk.gold) }\n    text \"*\"\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/card.pc",
                "target html\nimport \"./tokens.pc\" as tk\nimport \"./icon.pc\" as ic\npublic component PromoCard {\n  render div cardRoot {\n    style {\n      background: var(tk.keep)\n      border: 2px solid var(tk.gold)\n    }\n    ic.Sparkle icon()\n    div bodySlot {\n      slot children { text \"Fallback\" }\n    }\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/page.pc",
                "target html\nimport \"./card.pc\" as cd\npublic component Page {\n  render div root {\n    cd.PromoCard heroCard() {\n      span oldCopy { text \"Old Promo\" }\n    }\n  }\n}\n",
            )
            .unwrap();

        // Beat #2 (HEAD): Delete `icon.pc` + delete `gold` token, update `PromoCard`, and change Page's slot content to "New Launch"!
        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Simplify card & delete icon.pc");
        tx2.ops.push(DocOp::PutText {
            path: "pc/tokens.pc".to_string(),
            content: "target html\npublic token keep = #111111\n".to_string(),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::Delete {
            path: "pc/icon.pc".to_string(),
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/card.pc".to_string(),
            content: "target html\nimport \"./tokens.pc\" as tk\npublic component PromoCard {\n  render div cardRoot {\n    style { background: var(tk.keep) }\n    div bodySlot {\n      slot children { text \"Fallback\" }\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/page.pc".to_string(),
            content: "target html\nimport \"./card.pc\" as cd\npublic component Page {\n  render div root {\n    cd.PromoCard heroCard() {\n      span newCopy { text \"New Launch 2026\" }\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx2, BeatKind::AiTurn, true, None).unwrap();

        let head_g = load_workspace_pc_graph(&store.live_view(), "page.pc").unwrap();
        let hero_card_id = find_named_el_id(head_g.documents.get("page.pc").unwrap(), "heroCard").unwrap();

        // Detach Beat #1's PromoCard (which nested `Sparkle` + `gold` token!) onto HEAD:
        // MUST recursively inline deleted `Sparkle` & `#f59e0b`, KEEP unchanged `var(tk.keep)`, AND preserve HEAD's `"New Launch 2026"` slot child!
        let prep = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "page.pc".to_string(),
                element_id: hero_card_id,
                strategy: GraftStrategy::Detach {
                    preserve_head_props: true,
                },
            },
        )
        .expect("prepare nested slot detach");
        assert_eq!(prep.compatibility, CommitCompatibility::Clean, "diags: {:?}", prep.diagnostics);
        apply_prepared_commit(&mut store, prep, "user", "Detach historical PromoCard").unwrap();

        let page_after = store.live_view().read_text("pc/page.pc").unwrap();
        assert!(page_after.contains("New Launch 2026"), "HEAD slot child lost:\n{page_after}");
        assert!(page_after.contains("#f59e0b"), "Deleted gold token not inlined:\n{page_after}");
        assert!(page_after.contains("\"*\""), "Deleted nested Sparkle child not inlined:\n{page_after}");
        assert!(page_after.contains("keep"), "Unchanged `keep` token should remain a clean token ref:\n{page_after}");
    }

    // ── Scenario C & D & E: Raw Rewrite (ID shift) + Moved File + Mid-History Created Element ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/home.pc",
                "target html\npublic component Home {\n  render div root {\n    h1 title { text \"No CTA yet\" }\n  }\n}\n",
            )
            .unwrap();

        // Beat #2: Element `magicBtn` is created for the first time!
        let mut tx2 = WorkspaceTransaction::new("user", "user", "Add magicBtn");
        tx2.ops.push(DocOp::PutText {
            path: "pc/home.pc".to_string(),
            content: "target html\npublic component Home {\n  render div root {\n    h1 title { text \"With CTA\" }\n    button magicBtn {\n      style { background: #f97316 }\n      text \"Magic\"\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b_created = store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap().beat_id.unwrap();

        // Beat #3: File moved `pc/home.pc` -> `pc/screens/landing.pc` + raw rewrite inserting siblings above (shifting IDs if unstable)
        let mut tx3 = WorkspaceTransaction::new("Claude", "ai", "Move & rewrite landing");
        tx3.ops.push(DocOp::Move {
            from: "pc/home.pc".to_string(),
            to: "pc/screens/landing.pc".to_string(),
        });
        tx3.ops.push(DocOp::PutText {
            path: "pc/screens/landing.pc".to_string(),
            content: "target html\npublic component Home {\n  render div root {\n    div spacer { text \"top\" }\n    h1 title { text \"Rewritten\" }\n    button magicBtn {\n      style { background: #3b82f6 }\n      text \"Magic v2\"\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx3, BeatKind::AiTurn, true, None).unwrap();

        let head_g = load_workspace_pc_graph(&store.live_view(), "screens/landing.pc").unwrap();
        let btn_id = find_named_el_id(head_g.documents.get("screens/landing.pc").unwrap(), "magicBtn").unwrap();

        // Element timeline MUST skip Beat #1 (didn't exist yet!) and start cleanly at `b_created` across the file Move!
        let timeline = filter_beats_for_element(&store, "screens/landing.pc", &btn_id).unwrap();
        assert_eq!(timeline.len(), 2, "expected [b_created, HEAD], got {timeline:?}");
        assert_eq!(timeline[0].beat_id, b_created);
        assert_eq!(timeline[0].past_file, "home.pc");
        assert!(matches!(
            timeline[0].matched_by,
            ElementMatchKind::ExactId | ElementMatchKind::ComponentAndName
        ));
    }

    // ── Scenario F: Non-HTML Native Targets (`target swiftui` AND `target compose`)! ─────────
    for (target, stack, btn_tag, leaf_tag, emit_check) in [
        ("swiftui", "VStack", "Button", "Text", true),
        ("compose", "Column", "Box", "Text", false),
    ] {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/theme.pc",
                "public token brand = #f59e0b\npublic token ink = #ffffff\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/pill.pc",
                &format!(
                    "target {target}\nimport \"./theme.pc\" as th\npublic component ActionPill {{\n  prop title = \"Go\"\n  render {btn_tag} pillRoot {{\n    style {{ background: var(th.brand) }}\n    {leaf_tag} pillLbl {{ text title }}\n  }}\n}}\n"
                ),
            )
            .unwrap();
        store
            .seed_text(
                "pc/home.pc",
                &format!(
                    "target {target}\nimport \"./pill.pc\" as ui\npublic component HomeScreen {{\n  render {stack} root {{\n    ui.ActionPill primaryPill(title: \"Old\")\n  }}\n}}\n"
                ),
            )
            .unwrap();
        store
            .seed_text(
                "pc/profile.pc",
                &format!(
                    "target {target}\nimport \"./pill.pc\" as ui\npublic component ProfileScreen {{\n  render {stack} root {{\n    ui.ActionPill savePill(title: \"Save\")\n  }}\n}}\n"
                ),
            )
            .unwrap();

        // Beat #2: Delete `brand` token, change pill blue, update HomeScreen copy to "Start Workout"
        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Native blue pass");
        tx2.ops.push(DocOp::PutText {
            path: "pc/theme.pc".to_string(),
            content: "public token ink = #ffffff\n".to_string(),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/pill.pc".to_string(),
            content: format!(
                "target {target}\nimport \"./theme.pc\" as th\npublic component ActionPill {{\n  prop title = \"Go\"\n  render {btn_tag} pillRoot {{\n    style {{ background: #2563eb }}\n    {leaf_tag} pillLbl {{ text title }}\n  }}\n}}\n"
            ),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/home.pc".to_string(),
            content: format!(
                "target {target}\nimport \"./pill.pc\" as ui\npublic component HomeScreen {{\n  render {stack} root {{\n    ui.ActionPill primaryPill(title: \"Start Workout\")\n  }}\n}}\n"
            ),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx2, BeatKind::AiTurn, true, None).unwrap();

        let head_g = load_workspace_pc_graph(&store.live_view(), "home.pc").unwrap();
        let pill_id = find_named_el_id(head_g.documents.get("home.pc").unwrap(), "primaryPill").unwrap();
        let profile_before = store.live_view().read_text("pc/profile.pc").unwrap();

        // 1. Upstream blast radius sees BOTH `home.pc` and `profile.pc`!
        let prep_up = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "home.pc".to_string(),
                element_id: pill_id.clone(),
                strategy: GraftStrategy::Upstream {
                    include_shared_tokens: false,
                },
            },
        )
        .unwrap();
        assert!(prep_up.affected_files.contains(&"home.pc".to_string()));
        assert!(prep_up.affected_files.contains(&"profile.pc".to_string()));

        // 2. Detach on SwiftUI / Compose isolates strictly to `home.pc`, preserves "Start Workout",
        //    inlines `#f59e0b`, AND compiles cleanly through `compile_swiftui` / `compile_compose`!
        let mut store_d = store.clone();
        let prep_d = prepare_commit(
            &store_d,
            "b-1",
            &CommitScope::Element {
                file: "home.pc".to_string(),
                element_id: pill_id,
                strategy: GraftStrategy::Detach {
                    preserve_head_props: true,
                },
            },
        )
        .unwrap();
        assert_eq!(prep_d.compatibility, CommitCompatibility::Clean, "{target} detach diags: {:?}", prep_d.diagnostics);
        apply_prepared_commit(&mut store_d, prep_d, "user", "Detach native pill").unwrap();
        assert_eq!(store_d.live_view().read_text("pc/profile.pc").unwrap(), profile_before);

        let g_after = load_workspace_pc_graph(&store_d.live_view(), "home.pc").unwrap();
        if emit_check {
            let swift = compile_swiftui(&g_after).expect("compile_swiftui after Detach");
            assert!(swift.swift.contains("Start Workout"));
        } else {
            let kotlin = compile_compose(&g_after).expect("compile_compose after Detach");
            assert!(kotlin.kotlin.contains("Start Workout"));
        }
    }

    println!("[universal_targets_fuzz] ALL isolated element scenarios (3-hop nested, slots, moves, rewrites, SwiftUI, Compose) verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 3 — Full 4-Stage `PrepareCommit` Pipeline: Locks, Assets & Bounded AI Repair
// ═════════════════════════════════════════════════════════════════════════════

struct MockRepairProvider {
    mode: MockRepairMode,
    calls: usize,
}

enum MockRepairMode {
    FixCleanly,
    RogueOutOfScope,
    ViolateLock,
    AlwaysUnfixable,
    OfflineError,
}

impl CommitRepairProvider for MockRepairProvider {
    fn propose_repair(&mut self, req: &CommitRepairRequest) -> Result<CommitRepairProposal, String> {
        self.calls += 1;
        match self.mode {
            MockRepairMode::FixCleanly => {
                let mut updates = BTreeMap::new();
                // Repair unresolved `var(tk.deletedColor)` -> `#f59e0b` inside `pc/hero.pc`
                if let Some(cur) = req.candidate_files.get("pc/hero.pc") {
                    updates.insert(
                        "pc/hero.pc".to_string(),
                        cur.replace("var(tk.deletedColor)", "#f59e0b"),
                    );
                }
                Ok(CommitRepairProposal {
                    file_updates: updates,
                    summary: "Adapted 1 deleted token reference in hero.pc".to_string(),
                })
            }
            MockRepairMode::RogueOutOfScope => {
                let mut updates = BTreeMap::new();
                updates.insert(
                    "pc/unrelated.pc".to_string(),
                    "target html\npublic component Hacked { render div x {} }\n".to_string(),
                );
                Ok(CommitRepairProposal {
                    file_updates: updates,
                    summary: "Tried to touch unrelated file".to_string(),
                })
            }
            MockRepairMode::ViolateLock => {
                let mut updates = BTreeMap::new();
                updates.insert(
                    "pc/tokens.pc".to_string(),
                    "target html\npublic token deletedColor = #f59e0b\n".to_string(),
                );
                Ok(CommitRepairProposal {
                    file_updates: updates,
                    summary: "Tried to touch locked tokens.pc".to_string(),
                })
            }
            MockRepairMode::AlwaysUnfixable => {
                let mut updates = BTreeMap::new();
                updates.insert(
                    "pc/hero.pc".to_string(),
                    "target html\npublic component Hero { render div r { style { color: var(stillMissing) } } }\n".to_string(),
                );
                Ok(CommitRepairProposal {
                    file_updates: updates,
                    summary: "Still broken".to_string(),
                })
            }
            MockRepairMode::OfflineError => Err("No AI provider connected".to_string()),
        }
    }
}

#[test]
fn full_4_stage_prepare_commit_locks_assets_and_bounded_auto_repair() {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    store
        .seed_text("pc/tokens.pc", "target html\npublic token deletedColor = #f59e0b\n")
        .unwrap();
    store
        .seed_blob("assets/vintage.png", &[0x89, 0x50, 0x4e, 0x47, 7, 7])
        .unwrap();
    store
        .seed_text(
            "pc/hero.pc",
            "target html\nimport \"./tokens.pc\" as tk\npublic component Hero {\n  render div root {\n    style { color: var(tk.deletedColor) }\n    img bg(src: \"assets/vintage.png\")\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/unrelated.pc",
            "target html\npublic component Unrelated {\n  render div u { text \"Safe\" }\n}\n",
        )
        .unwrap();

    // Beat #2 (HEAD): Delete `deletedColor` token AND delete `assets/vintage.png`!
    let mut tx2 = WorkspaceTransaction::new("user", "user", "Clean up old token & image");
    tx2.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: "target html\npublic token fresh = #38bdf8\n".to_string(),
        media_type: None,
        retention: None,
    });
    tx2.ops.push(DocOp::Delete {
        path: "assets/vintage.png".to_string(),
    });
    tx2.ops.push(DocOp::PutText {
        path: "pc/hero.pc".to_string(),
        content: "target html\nimport \"./tokens.pc\" as tk\npublic component Hero {\n  render div root {\n    style { color: var(tk.fresh) }\n  }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap();

    let scope_with_assets = CommitScope::View {
        path: "pc/hero.pc".to_string(),
        include_dependencies: true,
    };

    // 1. FieldLock blocks commit when `pc/hero.pc` is locked!
    let hero_lock = vec![FieldPath::parse("pc/hero.pc")];
    let locked_prep = prepare_commit_with_pipeline(&store, "b-1", &scope_with_assets, &hero_lock, None).unwrap();
    assert_eq!(locked_prep.compatibility, CommitCompatibility::BlockedByLock);
    assert_eq!(locked_prep.locked_conflicts, vec!["pc/hero.pc"]);

    // 2. Non-`.pc` asset closure + Stage-3 Clean Auto-Repair (1 pass -> Clean, 1x Undo reverts BOTH!)
    let mut store_ok = store.clone();
    let head_sha = store_ok.live_tree_sha256().to_string();
    let mut repair_ok = MockRepairProvider {
        mode: MockRepairMode::FixCleanly,
        calls: 0,
    };
    let prep_ok = prepare_commit_with_pipeline(
        &store_ok,
        "b-1",
        &scope_with_assets,
        &[FieldPath::parse("pc/tokens.pc")],
        Some(&mut repair_ok),
    )
    .unwrap();
    assert_eq!(prep_ok.compatibility, CommitCompatibility::Clean);
    assert!(prep_ok.repaired_by_ai);
    assert_eq!(prep_ok.repair_passes_used, 1);
    assert_eq!(repair_ok.calls, 1);
    assert!(prep_ok.changed_paths.contains(&"assets/vintage.png".to_string()));
    // Live HEAD untouched before apply!
    assert_eq!(store_ok.live_tree_sha256(), head_sha);

    let beats_before = store_ok.beats().len();
    apply_prepared_commit(&mut store_ok, prep_ok, "user", "Restore Hero + auto-repair").unwrap();
    assert_eq!(store_ok.beats().len(), beats_before + 1, "Must land as ONE atomic beat!");
    assert!(store_ok.live_view().exists("assets/vintage.png"), "Deleted asset restored!");
    let g = load_workspace_pc_graph(&store_ok.live_view(), "hero.pc").unwrap();
    let schemas = dotwork_paperclip::dotwork_schema_registry();
    assert!(validate_graph(&g, &schemas)
        .iter()
        .all(|d| d.severity != DiagnosticSeverity::Error));
    // Single 1x Undo restores HEAD byte-identically (reverts BOTH graft + AI repair + asset)!
    store_ok.undo().unwrap();
    assert_eq!(store_ok.live_tree_sha256(), head_sha);

    // 3. Guardrail: Rogue AI trying to touch out-of-scope file is mechanically rejected!
    let mut rogue = MockRepairProvider {
        mode: MockRepairMode::RogueOutOfScope,
        calls: 0,
    };
    let prep_rogue = prepare_commit_with_pipeline(&store, "b-1", &scope_with_assets, &[], Some(&mut rogue)).unwrap();
    assert_eq!(prep_rogue.compatibility, CommitCompatibility::HasDiagnostics);
    assert!(prep_rogue
        .warnings
        .iter()
        .any(|w| w.code == "repair.scope_violation_rejected"));

    // 4. Guardrail: AI trying to mutate locked `pc/tokens.pc` is mechanically rejected!
    let mut lock_violator = MockRepairProvider {
        mode: MockRepairMode::ViolateLock,
        calls: 0,
    };
    let prep_lv = prepare_commit_with_pipeline(
        &store,
        "b-1",
        &scope_with_assets,
        &[FieldPath::parse("pc/tokens.pc")],
        Some(&mut lock_violator),
    )
    .unwrap();
    assert_eq!(prep_lv.compatibility, CommitCompatibility::HasDiagnostics);
    assert!(prep_lv
        .warnings
        .iter()
        .any(|w| w.code == "repair.lock_violation_rejected"));

    // 5. Guardrail: Unfixable error halts strictly at MAX_AUTO_REPAIR_PASSES (2) & Offline degrades cleanly!
    let mut unfixable = MockRepairProvider {
        mode: MockRepairMode::AlwaysUnfixable,
        calls: 0,
    };
    let prep_unfix = prepare_commit_with_pipeline(&store, "b-1", &scope_with_assets, &[], Some(&mut unfixable)).unwrap();
    assert_eq!(unfixable.calls, MAX_AUTO_REPAIR_PASSES);
    assert_eq!(prep_unfix.compatibility, CommitCompatibility::HasDiagnostics);

    let mut offline = MockRepairProvider {
        mode: MockRepairMode::OfflineError,
        calls: 0,
    };
    let prep_off = prepare_commit_with_pipeline(&store, "b-1", &scope_with_assets, &[], Some(&mut offline)).unwrap();
    assert_eq!(prep_off.compatibility, CommitCompatibility::HasDiagnostics);
    assert!(prep_off
        .warnings
        .iter()
        .any(|w| w.code == "repair.provider_unavailable"));

    println!("[universal_targets_fuzz] 4-stage PrepareCommit pipeline (locks, asset closure, bounded AI repair, guardrails) verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 4 — Nested Instance Overrides (`override child { ... }`) + O(1) Append Persistence
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn nested_instance_overrides_detach_and_incremental_append_persistence() {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    store
        .seed_text(
            "pc/btn.pc",
            r#"target html
public component FancyBtn {
  render button root {
    style {
      background: #1e293b
      padding: 10px
    }
    span lbl {
      style { color: #ffffff }
      text "Default"
    }
  }
}
"#,
        )
        .unwrap();
    store
        .seed_text(
            "pc/page.pc",
            r#"target html
import "./btn.pc" as b
public component Page {
  render div p {
    b.FancyBtn cta() {
      override lbl {
        style { color: #fde047 }
        text "Past Override"
      }
    }
  }
}
"#,
        )
        .unwrap();

    // Beat #2 (HEAD): Change HEAD's override text to "Live Override Copy" and restyle FancyBtn
    let mut tx2 = WorkspaceTransaction::new("user", "user", "Update override text");
    tx2.ops.push(DocOp::PutText {
        path: "pc/btn.pc".to_string(),
        content: "target html\npublic component FancyBtn {\n  render button root {\n    style {\n      background: #2563eb\n      padding: 6px\n    }\n    span lbl { text \"Default\" }\n  }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    tx2.ops.push(DocOp::PutText {
        path: "pc/page.pc".to_string(),
        content: "target html\nimport \"./btn.pc\" as b\npublic component Page {\n  render div p {\n    b.FancyBtn cta() {\n      override lbl {\n        text \"Live Override Copy\"\n      }\n    }\n  }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap();

    let g = load_workspace_pc_graph(&store.live_view(), "page.pc").unwrap();
    let cta_id = find_named_el_id(g.documents.get("page.pc").unwrap(), "cta").unwrap();
    let prep = prepare_commit(
        &store,
        "b-1",
        &CommitScope::Element {
            file: "page.pc".to_string(),
            element_id: cta_id,
            strategy: GraftStrategy::Detach {
                preserve_head_props: true,
            },
        },
    )
    .expect("prepare nested override detach");
    assert_eq!(prep.compatibility, CommitCompatibility::Clean, "diags: {:?}", prep.diagnostics);
    apply_prepared_commit(&mut store, prep, "user", "Detach with nested override").unwrap();

    let page_after = store.live_view().read_text("pc/page.pc").unwrap();
    assert!(
        page_after.contains("#fde047"),
        "Nested `override lbl` style color must survive Detach!\n{page_after}"
    );
    assert!(
        page_after.contains("Live Override Copy"),
        "HEAD's nested text override must be preserved on Detach!\n{page_after}"
    );

    // Test O(1) incremental `append_latest_beat_to_dir` parity over 20 appended beats
    let dir = std::env::temp_dir().join(format!(
        "dotwork-append-persist-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    store.save_to_dir(&dir).unwrap();
    for i in 0..20 {
        let mut tx = WorkspaceTransaction::new("user", "user", format!("Append {i}"));
        tx.ops.push(DocOp::PutText {
            path: "pc/btn.pc".to_string(),
            content: format!("target html\npublic component FancyBtn {{\n  render button root {{ style {{ padding: {}px }} span lbl {{ text \"v{i}\" }} }}\n}}\n", 8 + i),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
        store.append_latest_beat_to_dir(&dir).unwrap();
    }
    let reloaded = GraphHistoryStore::load_from_dir(&dir).unwrap();
    assert_eq!(reloaded.beats(), store.beats());
    assert_eq!(reloaded.live_tree_sha256(), store.live_tree_sha256());
    let _ = std::fs::remove_dir_all(&dir);
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 5 — 500-Beat, 20-File Realistic Flagship Scale Benchmark
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn benchmark_500_beat_20_file_flagship_scale() {
    use std::time::Instant;
    let mut rng = Rng::new(500_020);
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());

    store
        .seed_text(
            "pc/tokens.pc",
            "target html\npublic token accent = #f59e0b\npublic token bg = #0f172a\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/button.pc",
            "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  prop label = \"Go\"\n  render button b {\n    style { background: var(tk.accent) }\n    span t { text label }\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/home.pc",
            "target html\nimport \"./tokens.pc\" as tk\nimport \"./button.pc\" as bt\npublic component Home {\n  render div root {\n    style { background: var(tk.bg) }\n    bt.Btn primaryCta(label: \"Start\")\n  }\n}\n",
        )
        .unwrap();
    // 17 additional sibling screens (total = 20 `.pc` files!)
    for s in 0..17 {
        store
            .seed_text(
                &format!("pc/screen_{s}.pc"),
                &format!(
                    "target html\nimport \"./tokens.pc\" as tk\npublic component Screen{s} {{\n  render div sroot {{\n    style {{ background: var(tk.bg) }}\n    text \"Screen {s}\"\n  }}\n}}\n"
                ),
            )
            .unwrap();
    }

    // Generate 500 beats: ~80% touch sibling screens (realistic multi-screen project!),
    // ~20% touch home.pc / button.pc / tokens.pc!
    for step in 0..500 {
        let mut tx = WorkspaceTransaction::new("user", "user", format!("Beat {step}"));
        if step % 25 == 0 {
            tx.ops.push(DocOp::PutText {
                path: "pc/tokens.pc".to_string(),
                content: format!(
                    "target html\npublic token accent = {}\npublic token bg = #0f172a\n",
                    rng.hex()
                ),
                media_type: None,
                retention: None,
            });
        } else if step % 15 == 0 {
            tx.ops.push(DocOp::PutText {
                path: "pc/home.pc".to_string(),
                content: format!(
                    "target html\nimport \"./tokens.pc\" as tk\nimport \"./button.pc\" as bt\npublic component Home {{\n  render div root {{\n    style {{\n      background: var(tk.bg)\n      padding: {}px\n    }}\n    bt.Btn primaryCta(label: \"Start {step}\")\n  }}\n}}\n",
                    10 + (step % 20)
                ),
                media_type: None,
                retention: None,
            });
        } else {
            let s = step % 17;
            tx.ops.push(DocOp::PutText {
                path: format!("pc/screen_{s}.pc"),
                content: format!(
                    "target html\nimport \"./tokens.pc\" as tk\npublic component Screen{s} {{\n  render div sroot {{\n    style {{\n      background: var(tk.bg)\n      gap: {}px\n    }}\n    text \"Screen {s} rev {step}\"\n  }}\n}}\n",
                    4 + (step % 16)
                ),
                media_type: None,
                retention: None,
            });
        }
        store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
    }

    let all_ids: Vec<String> = store.beats().iter().map(|b| b.id.clone()).collect();
    assert_eq!(all_ids.len(), 501);

    // 1. 500-beat PatchTape on `home.pc` — dependency-closure cache skips ~450 untouched beats!
    let mut cache = dotwork_server::history_engine::HtmlCompileCache::new();
    let t_tape = Instant::now();
    let _tape = dotwork_server::history_engine::build_patch_tape(&store, &mut cache, "home.pc", &all_ids).unwrap();
    let tape_ms = t_tape.elapsed().as_secs_f64() * 1_000.0;
    assert!(
        cache.dep_closure_hits > 400,
        "Expected >400 dependency-closure cache hits on 500-beat 20-file project, got {}",
        cache.dep_closure_hits
    );

    // 2. Element Time Machine filter across ALL 500 beats × 20 files!
    let head_g = load_workspace_pc_graph(&store.live_view(), "home.pc").unwrap();
    let cta_id = find_named_el_id(head_g.documents.get("home.pc").unwrap(), "primaryCta").unwrap();
    let t_filter = Instant::now();
    let elem_beats = filter_beats_for_element(&store, "home.pc", &cta_id).unwrap();
    let filter_ms = t_filter.elapsed().as_secs_f64() * 1_000.0;
    assert!(
        elem_beats.len() < 75 && elem_beats.len() > 20,
        "Expected ~50 cone-changing beats out of 501, got {}",
        elem_beats.len()
    );

    println!(
        "[flagship_bench] 500-beat × 20-file project:\n  • 500-beat PatchTape (cold):    {tape_ms:.2} ms (dep_closure_hits={}, compiles={})\n  • 500-beat Element filter:      {filter_ms:.2} ms (501 beats -> {} relevant beats)",
        cache.dep_closure_hits,
        cache.compile_misses,
        elem_beats.len()
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 6 — Multi-Hop Transitive Blast-Radius Gallery & Cross-Target Isolation
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn multi_hop_blast_radius_gallery_token_spidering_and_native_isolation() {
    // ── Part A: 3-Hop HTML Graph + Token Spidering + Ephemeral Fork Time Machine ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text("pc/tokens.pc", "target html\npublic token accent = #f59e0b\npublic token fg = #ffffff\n")
            .unwrap();
        store
            .seed_text(
                "pc/button.pc",
                "target html\nimport \"./tokens.pc\" as tk\npublic component ActionButton {\n  prop label = \"Go\"\n  variant loading\n  render button btnRoot {\n    style {\n      background: var(tk.accent)\n      color: var(tk.fg)\n      padding: 14px\n    }\n    style variant loading {\n      opacity: 0.4\n    }\n    span btnLbl { text label }\n  }\n}\n",
            )
            .unwrap();
        // Hop 1 consumer: PricingCard wraps ActionButton (plus an unrelated sibling component in the same file!)
        store
            .seed_text(
                "pc/card.pc",
                "target html\nimport \"./button.pc\" as bt\npublic component PricingCard {\n  render div cardBox {\n    h3 tier { text \"Pro\" }\n    bt.ActionButton buyBtn(label: \"Upgrade\")\n  }\n}\npublic component UnrelatedSibling {\n  render div noop { text \"Untouched\" }\n}\n",
            )
            .unwrap();
        // Token-only consumer (does NOT use ActionButton, ONLY uses `tk.accent`!)
        store
            .seed_text(
                "pc/banner.pc",
                "target html\nimport \"./tokens.pc\" as tk\npublic component PromoBanner {\n  render div bar {\n    style { background: var(tk.accent) }\n    text \"Sale\"\n  }\n}\n",
            )
            .unwrap();
        // Hop 2 consumer: HomePage wraps PricingCard!
        store
            .seed_text(
                "pc/home.pc",
                "target html\nimport \"./card.pc\" as cd\npublic component HomePage {\n  render div homeRoot {\n    cd.PricingCard proCard()\n  }\n}\n",
            )
            .unwrap();
        // Hop 1 consumer: SettingsPage wraps ActionButton directly!
        store
            .seed_text(
                "pc/settings.pc",
                "target html\nimport \"./button.pc\" as bt\npublic component SettingsPage {\n  render div setRoot {\n    bt.ActionButton saveBtn(label: \"Save\")\n  }\n}\n",
            )
            .unwrap();

        // Beat #2 (HEAD): Change `accent` to blue `#2563eb` and restyle ActionButton padding -> 8px
        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Blue compact pass");
        tx2.ops.push(DocOp::PutText {
            path: "pc/tokens.pc".to_string(),
            content: "target html\npublic token accent = #2563eb\npublic token fg = #ffffff\n".to_string(),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/button.pc".to_string(),
            content: "target html\nimport \"./tokens.pc\" as tk\npublic component ActionButton {\n  prop label = \"Go\"\n  variant loading\n  render button btnRoot {\n    style {\n      background: var(tk.accent)\n      color: var(tk.fg)\n      padding: 8px\n    }\n    style variant loading {\n      opacity: 0.4\n    }\n    span btnLbl { text label }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx2, BeatKind::AiTurn, true, None).unwrap();

        let g = load_workspace_pc_graph(&store.live_view(), "card.pc").unwrap();
        let buy_btn_id = find_named_el_id(g.documents.get("card.pc").unwrap(), "buyBtn").unwrap();

        // 1. Ephemeral Fork Element Time Machine preserves `variant loading` live while scrubbing!
        let spliced = dotwork_server::history_engine::splice_element_time_machine_view(
            &store,
            "b-1",
            "card.pc",
            &buy_btn_id,
            true,
        )
        .unwrap();
        let spliced_card_src = spliced.read_text("pc/card.pc").unwrap();
        assert!(
            spliced_card_src.contains("variant loading"),
            "Element Time Machine preview must preserve programmatic `variant loading`!\n{spliced_card_src}"
        );

        // 2. Upstream Component-Only (`include_shared_tokens: false`) -> MUST find Hop 0, Hop 1, AND Hop 2!
        let prep_comp_only = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "card.pc".to_string(),
                element_id: buy_btn_id.clone(),
                strategy: GraftStrategy::Upstream {
                    include_shared_tokens: false,
                },
            },
        )
        .unwrap();
        let names_comp: Vec<(&str, usize)> = prep_comp_only
            .blast_radius
            .iter()
            .map(|e| (e.component_name.as_str(), e.hop_depth))
            .collect();
        assert!(names_comp.contains(&("ActionButton", 0)), "Missing Hop 0 ActionButton: {names_comp:?}");
        assert!(names_comp.contains(&("PricingCard", 1)), "Missing Hop 1 PricingCard: {names_comp:?}");
        assert!(names_comp.contains(&("SettingsPage", 1)), "Missing Hop 1 SettingsPage: {names_comp:?}");
        assert!(names_comp.contains(&("HomePage", 2)), "Missing Hop 2 transitive HomePage: {names_comp:?}");
        assert!(
            !names_comp.iter().any(|(n, _)| *n == "PromoBanner" || *n == "UnrelatedSibling"),
            "Component-only Upstream must NOT spider into PromoBanner or UnrelatedSibling: {names_comp:?}"
        );

        // Render EVERY affected component in total isolation via `build_impact_gallery`!
        let mut html_adapter = HtmlTargetAdapter::new();
        let gallery = build_impact_gallery(&store, &prep_comp_only, &mut html_adapter).unwrap();
        assert_eq!(gallery.len(), 4, "Expected 4 isolated gallery cards");
        for card in &gallery {
            let before = card.before_state.as_ref().expect("modified card has before_state");
            let after = card.after_state.as_ref().expect("modified card has after_state");
            let diff = card.diff_patch.as_ref().expect("modified card has diff_patch");
            assert_eq!(
                before.dom.frames.len(),
                1,
                "Card {} must isolate strictly 1 component frame (excluded UnrelatedSibling!)",
                card.component_name
            );
            assert_eq!(after.dom.frames.len(), 1);
            assert!(!card.affected_instance_ids.is_empty());
            assert!(card.visually_changed, "Card {} should show visual diff", card.component_name);
            // Prove patch parity on every single gallery card!
            let mut mirror = before.clone();
            html_adapter.apply_patch(&mut mirror, diff).unwrap();
            assert_eq!(&mirror, after);
        }

        // 3. Upstream WITH Shared Tokens (`include_shared_tokens: true`) -> ALSO catches PromoBanner!
        let prep_with_tokens = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "card.pc".to_string(),
                element_id: buy_btn_id.clone(),
                strategy: GraftStrategy::Upstream {
                    include_shared_tokens: true,
                },
            },
        )
        .unwrap();
        let gallery_tok = build_impact_gallery(&store, &prep_with_tokens, &mut html_adapter).unwrap();
        assert!(
            gallery_tok.iter().any(|c| c.component_name == "PromoBanner" && c.visually_changed),
            "UpstreamWithTokens MUST detect and render PromoBanner in the Blast-Radius Gallery!"
        );

        // 4. Detach Strategy -> Gallery has strictly 1 card (PricingCard only — zero spidering!)
        let prep_detach = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "card.pc".to_string(),
                element_id: buy_btn_id,
                strategy: GraftStrategy::Detach {
                    preserve_head_props: true,
                },
            },
        )
        .unwrap();
        let gallery_detach = build_impact_gallery(&store, &prep_detach, &mut html_adapter).unwrap();
        assert_eq!(gallery_detach.len(), 1);
        assert_eq!(gallery_detach[0].component_name, "PricingCard");
        assert!(gallery_detach[0].visually_changed);
    }

    // ── Part B: Multi-Hop Blast-Radius Gallery on iOS `target swiftui`! ─────────
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/pill.pc",
                "target swiftui\npublic component ActionPill {\n  prop title = \"Run\"\n  render Button p {\n    style { background: #f59e0b }\n    Text t { text title }\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/card.pc",
                "target swiftui\nimport \"./pill.pc\" as ui\npublic component WorkoutCard {\n  render VStack c {\n    ui.ActionPill go(title: \"Start\")\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/screen.pc",
                "target swiftui\nimport \"./card.pc\" as cd\npublic component WorkoutScreen {\n  render VStack s {\n    cd.WorkoutCard today()\n  }\n}\n",
            )
            .unwrap();

        let mut tx2 = WorkspaceTransaction::new("user", "user", "SwiftUI blue pill");
        tx2.ops.push(DocOp::PutText {
            path: "pc/pill.pc".to_string(),
            content: "target swiftui\npublic component ActionPill {\n  prop title = \"Run\"\n  render Button p {\n    style { background: #2563eb }\n    Text t { text title }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap();

        let g = load_workspace_pc_graph(&store.live_view(), "card.pc").unwrap();
        let go_id = find_named_el_id(g.documents.get("card.pc").unwrap(), "go").unwrap();
        let prep = prepare_commit(
            &store,
            "b-1",
            &CommitScope::Element {
                file: "card.pc".to_string(),
                element_id: go_id,
                strategy: GraftStrategy::Upstream {
                    include_shared_tokens: false,
                },
            },
        )
        .unwrap();

        let mut swift_adapter = NativeStreamTargetAdapter::new(NativeViewportSpec {
            target_id: "swiftui".to_string(),
            component: None,
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
        });
        let gallery = build_impact_gallery(&store, &prep, &mut swift_adapter).unwrap();
        let comps: Vec<(&str, usize)> = gallery
            .iter()
            .map(|c| (c.component_name.as_str(), c.hop_depth))
            .collect();
        assert_eq!(
            comps,
            vec![("ActionPill", 0), ("WorkoutCard", 1), ("WorkoutScreen", 2)],
            "SwiftUI gallery must detect full 3-hop chain!"
        );
        assert!(gallery[0].visually_changed, "SwiftUI Hop 0 compiled source must reflect visual diff");
        assert!(!gallery[0].diff_patch.as_ref().unwrap().triggered_native_rebuild);
        assert!(
            matches!(
                gallery[0].after_state.as_ref().unwrap().frame,
                NativeStreamFrame::OnDemandBuildRequired { .. }
            ),
            "Candidate merge must NEVER reuse a stale beat PNG on native!"
        );
    }

    // ── Part C: Isolated Component Gallery on `dotwork/skin`, `dotwork/brushwork`, `custom/*` ─
    {
        // C1: `dotwork/skin` multi-component isolation (`lower_skin(&graph, Some(comp))`)
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/hero_skin.pc",
                "target dotwork/skin\npublic component SkinA {\n  prop lines = 32\n  render Skin a(temporal: \"continuous\") {\n    Pass p(kind: \"wgsl\", entry: \"fx.wgsl\")\n  }\n}\npublic component SkinB {\n  prop lines = 64\n  render Skin b(temporal: \"continuous\") {\n    Pass p(kind: \"wgsl\", entry: \"fx.wgsl\")\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text("shaders/fx.wgsl", "@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }")
            .unwrap();
        store
            .seed_text("shaders/fx_v2.wgsl", "@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(0.0, 0.5, 1.0, 1.0); }")
            .unwrap();
        let mut tx2 = WorkspaceTransaction::new("user", "user", "Edit SkinA only");
        tx2.ops.push(DocOp::PutText {
            path: "pc/hero_skin.pc".to_string(),
            content: "target dotwork/skin\npublic component SkinA {\n  prop lines = 128\n  render Skin a(temporal: \"continuous\") {\n    Pass p(kind: \"wgsl\", entry: \"fx_v2.wgsl\")\n  }\n}\npublic component SkinB {\n  prop lines = 64\n  render Skin b(temporal: \"continuous\") {\n    Pass p(kind: \"wgsl\", entry: \"fx.wgsl\")\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx2, BeatKind::Edit, true, None).unwrap();

        let prep_skin = prepare_commit(
            &store,
            "b-1",
            &CommitScope::View {
                path: "hero_skin.pc".to_string(),
                include_dependencies: false,
            },
        )
        .unwrap();
        let mut skin_adapter = SkinTargetAdapter::new();
        let skin_gallery = build_impact_gallery(&store, &prep_skin, &mut skin_adapter).unwrap();
        assert_eq!(skin_gallery.len(), 1, "Only modified SkinA should appear, NOT untouched SkinB!");
        let card_a = &skin_gallery[0];
        assert_eq!(card_a.component_name, "SkinA");
        assert!(card_a.visually_changed, "SkinA isolated lowering must show diff (2 passes -> 1 pass)");
        assert_ne!(
            card_a.before_state.as_ref().unwrap().skin_ir_sha256,
            card_a.after_state.as_ref().unwrap().skin_ir_sha256
        );

        // C2: `dotwork/brushwork` isolated lowering (`lower_book(&graph, Some(comp))`)
        let mut bstore = GraphHistoryStore::new(ProjectMetaState::default());
        bstore.seed_blob("assets/sky.png", &[1, 2, 3, 4]).unwrap();
        bstore
            .seed_text(
                "pc/book.pc",
                "target dotwork/brushwork\npublic component CoverBook {\n  render Book(name: \"Cover\") {\n    Scene s1(name: \"S1\") {\n      Entity e1(kind: \"painting\", painting: asset(\"assets/sky.png\", layer: \"subject\"))\n    }\n  }\n}\n",
            )
            .unwrap();
        let mut btx2 = WorkspaceTransaction::new("user", "user", "Add entity");
        btx2.ops.push(DocOp::PutText {
            path: "pc/book.pc".to_string(),
            content: "target dotwork/brushwork\npublic component CoverBook {\n  render Book(name: \"Cover\") {\n    Scene s1(name: \"S1\") {\n      Entity e1(kind: \"painting\", painting: asset(\"assets/sky.png\", layer: \"subject\"))\n      Entity e2(kind: \"painting\", painting: asset(\"assets/sky.png\", layer: \"subject\"))\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        bstore.commit_tx(btx2, BeatKind::Edit, true, None).unwrap();
        let prep_book = prepare_commit(
            &bstore,
            "b-1",
            &CommitScope::View {
                path: "book.pc".to_string(),
                include_dependencies: false,
            },
        )
        .unwrap();
        let mut book_adapter = BrushworkTargetAdapter::new();
        let book_gallery = build_impact_gallery(&bstore, &prep_book, &mut book_adapter).unwrap();
        assert_eq!(book_gallery.len(), 1);
        assert_eq!(book_gallery[0].before_state.as_ref().unwrap().entity_count, 2);
        assert_eq!(book_gallery[0].after_state.as_ref().unwrap().entity_count, 1);
        assert!(book_gallery[0].visually_changed);

        // C3: `custom/lottie` isolated component projection
        let mut cstore = GraphHistoryStore::new(ProjectMetaState::default());
        cstore
            .seed_text("engines/lottie/engine.ts", "export default defineWebEngine({ targetId: 'custom/lottie' });")
            .unwrap();
        cstore
            .seed_text(
                "pc/anim.pc",
                "target custom/lottie\npublic component Rocket {\n  render Layer ship {}\n}\npublic component Badge {\n  render Layer star {}\n}\n",
            )
            .unwrap();
        let mut ctx2 = WorkspaceTransaction::new("user", "user", "Update Rocket only");
        ctx2.ops.push(DocOp::PutText {
            path: "pc/anim.pc".to_string(),
            content: "target custom/lottie\npublic component Rocket {\n  render Layer ship {\n    Layer flame {}\n  }\n}\npublic component Badge {\n  render Layer star {}\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        cstore.commit_tx(ctx2, BeatKind::Edit, true, None).unwrap();
        let prep_custom = prepare_commit(
            &cstore,
            "b-1",
            &CommitScope::View {
                path: "anim.pc".to_string(),
                include_dependencies: false,
            },
        )
        .unwrap();
        let mut custom_adapter = CustomEngineTargetAdapter::new("custom/lottie");
        let custom_gallery = build_impact_gallery(&cstore, &prep_custom, &mut custom_adapter).unwrap();
        assert_eq!(custom_gallery.len(), 1, "Only modified Rocket component should appear in gallery");
        assert_eq!(custom_gallery[0].component_name, "Rocket");
        assert_eq!(
            custom_gallery[0].after_state.as_ref().unwrap().isolated_component.as_deref(),
            Some("Rocket")
        );
        assert!(custom_gallery[0].visually_changed);
        assert!(matches!(
            custom_gallery[0].diff_patch,
            Some(CustomEnginePatch::HotSceneSwap { reset_overrides: true, .. })
        ));
    }

    println!("[universal_targets_fuzz] Multi-hop Blast-Radius Gallery (ALL 5 target families: HTML + Tokens + Detach + iOS SwiftUI + Skin + Brushwork + Custom) verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 7 — Playground DAG Takes, Multi-Agent Overlap Radar, Multi-Take
//          Composition, Brushwork Style Branching, User-Defined Engine & Spotlights
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn playground_dag_takes_multi_agent_overlap_composition_and_user_defined_engine() {
    // ── 7A. Parallel Multi-Agent Takes + $0 Overlap Radar + Multi-Take Composition ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/tokens.pc",
                "target html\npublic token accent = #f59e0b\npublic token surface = #0f172a\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/hero.pc",
                "target html\nimport \"./tokens.pc\" as tk\npublic component Hero {\n  render section h {\n    style { background: var(tk.accent) }\n    h1 title { text \"Original Hero\" }\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/pricing.pc",
                "target html\npublic component Pricing {\n  render section p {\n    style { background: #111827 }\n    h2 tier { text \"Pro $29\" }\n  }\n}\n",
            )
            .unwrap();
        store
            .seed_text(
                "pc/card.pc",
                "target html\npublic component Card {\n  render div c { text \"Card\" }\n}\n",
            )
            .unwrap();

        let main_rev_0 = store.rev();
        let main_sha_0 = store.live_tree_sha256().to_string();

        // Fork 3 zero-copy parallel agent Takes off `main`!
        store.create_take("ai/hero", None).unwrap();
        store.create_take("ai/pricing", None).unwrap();
        store.create_take("ai/tokens", None).unwrap();

        // Agent A (Codex) updates Hero on `ai/hero`
        let mut tx_a = WorkspaceTransaction::new("codex-a", "ai", "Editorial hero");
        tx_a.ops.push(DocOp::PutText {
            path: "pc/hero.pc".to_string(),
            content: "target html\nimport \"./tokens.pc\" as tk\npublic component Hero {\n  render section h {\n    style { background: var(tk.accent) }\n    h1 title { text \"Editorial Hero\" }\n    p sub { text \"Subhead\" }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b_hero = store
            .commit_tx_on("ai/hero", tx_a, BeatKind::AiTurn, true, None, Vec::new(), Some("git:abc123".into()))
            .unwrap()
            .beat_id
            .unwrap();

        // Agent B (Claude) updates Pricing on `ai/pricing`
        let mut tx_b = WorkspaceTransaction::new("claude-b", "ai", "Refresh pricing");
        tx_b.ops.push(DocOp::PutText {
            path: "pc/pricing.pc".to_string(),
            content: "target html\npublic component Pricing {\n  render section p {\n    style { background: #1e293b }\n    h2 tier { text \"Studio $49\" }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b_pricing = store
            .commit_tx_on("ai/pricing", tx_b, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();

        // Agent C updates `tokens.pc` on `ai/tokens` (transitively affects `Hero`!)
        let mut tx_c = WorkspaceTransaction::new("claude-c", "ai", "Blue accent token");
        tx_c.ops.push(DocOp::PutText {
            path: "pc/tokens.pc".to_string(),
            content: "target html\npublic token accent = #2563eb\npublic token surface = #0f172a\n".to_string(),
            media_type: None,
            retention: None,
        });
        let _b_tokens = store
            .commit_tx_on("ai/tokens", tx_c, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();

        // `main` MUST remain 100% untouched while 3 parallel agents work!
        assert_eq!(store.rev(), main_rev_0);
        assert_eq!(store.live_tree_sha256(), main_sha_0);

        // $0 Mechanical Overlap Radar:
        // 1. `ai/hero` vs `ai/pricing` -> strictly disjoint!
        let ov_disjoint = check_take_overlap(&store, "ai/hero", "ai/pricing").unwrap();
        assert!(ov_disjoint.disjoint, "Hero and Pricing Takes must be disjoint: {ov_disjoint:?}");
        assert_eq!(ov_disjoint.lca_beat_id.as_deref(), Some("b-1"));

        // 2. `ai/hero` vs `ai/tokens` -> transitive blast-radius overlap on `Hero`!
        let ov_hit = check_take_overlap(&store, "ai/hero", "ai/tokens").unwrap();
        assert!(!ov_hit.disjoint, "Token edit must flag transitive overlap with Hero Take!");
        assert!(
            ov_hit
                .overlapping_blast_radius
                .contains(&("hero.pc".to_string(), "Hero".to_string())),
            "Expected transitive Hero overlap, got {:?}",
            ov_hit.overlapping_blast_radius
        );

        // M28 (`P0-09`): Scoped `View` grafts MUST NOT record full-DAG `merge_parents`
        // (doing so would falsely mark unmerged files on that Take as integrated for future LCAs).
        let scoped_view = prepare_composition(
            &store,
            MAIN_REF,
            &[
                DraftPick {
                    beat_id: b_hero.clone(),
                    scope: CommitScope::View {
                        path: "hero.pc".to_string(),
                        include_dependencies: false,
                    },
                    source_ref: None,
                },
                DraftPick {
                    beat_id: b_pricing.clone(),
                    scope: CommitScope::View {
                        path: "pricing.pc".to_string(),
                        include_dependencies: false,
                    },
                    source_ref: None,
                },
            ],
            &[],
            None,
        )
        .unwrap();
        assert_eq!(scoped_view.compatibility, CommitCompatibility::Clean);
        assert!(scoped_view.composition_conflicts.is_empty());
        assert!(
            scoped_view.merge_parents.is_empty(),
            "M28 P0-09: scoped View grafts must not pollute DAG merge_parents"
        );

        // Pure Multi-Take FullGraph `prepare_composition` (Hero from `ai/hero` + Pricing from `ai/pricing` -> `main`)
        let composed = prepare_composition(
            &store,
            MAIN_REF,
            &[
                DraftPick {
                    beat_id: b_hero.clone(),
                    scope: CommitScope::FullGraph,
                    source_ref: None,
                },
                DraftPick {
                    beat_id: b_pricing.clone(),
                    scope: CommitScope::FullGraph,
                    source_ref: None,
                },
            ],
            &[],
            None,
        )
        .unwrap();
        assert_eq!(composed.compatibility, CommitCompatibility::Clean);
        assert!(composed.composition_conflicts.is_empty());
        assert_eq!(composed.merge_parents, vec![b_hero.clone(), b_pricing.clone()]);

        // Live preview of the composed result via UniversalMux BEFORE committing!
        let mut html_adapter = HtmlTargetAdapter::new();
        let mut mux = UniversalMux::attach_live("viewer-1", &store, &mut html_adapter, "hero.pc").unwrap();
        let preview_patch = mux.switch_to_prepared(&store, &mut html_adapter, &composed).unwrap();
        assert!(!preview_patch.html_patches.is_empty(), "Prepared composition preview must emit live HTML patches!");
        assert_eq!(store.live_tree_sha256(), main_sha_0, "Previewing composition must NOT mutate main!");

        // Colliding picks on the same file MUST surface structured `CompositionConflict`!
        let mut tx_a2 = WorkspaceTransaction::new("codex-a2", "ai", "Alt hero");
        tx_a2.ops.push(DocOp::PutText {
            path: "pc/hero.pc".to_string(),
            content: "target html\nimport \"./tokens.pc\" as tk\npublic component Hero {\n  render section h {\n    style { background: var(tk.accent) }\n    h1 title { text \"Bold Hero\" }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store.create_take("ai/hero-alt", Some("b-1")).unwrap();
        let b_hero_alt = store
            .commit_tx_on("ai/hero-alt", tx_a2, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();
        let colliding = prepare_composition(
            &store,
            MAIN_REF,
            &[
                DraftPick {
                    beat_id: b_hero.clone(),
                    scope: CommitScope::View {
                        path: "hero.pc".to_string(),
                        include_dependencies: false,
                    },
            source_ref: None,
        },
                DraftPick {
                    beat_id: b_hero_alt,
                    scope: CommitScope::View {
                        path: "hero.pc".to_string(),
                        include_dependencies: false,
                    },
            source_ref: None,
        },
            ],
            &[],
            None,
        )
        .unwrap();
        assert_eq!(colliding.compatibility, CommitCompatibility::HasConflicts);
        assert_eq!(colliding.composition_conflicts.len(), 1);
        assert_eq!(colliding.composition_conflicts[0].path, "pc/hero.pc");

        // Land the clean 2-Take composition as ONE atomic beat with `merge_parents` + 1x Undo!
        let landed = apply_prepared_commit(&mut store, composed, "Craig", "Land Hero + Pricing Takes").unwrap();
        let merge_beat = store.get_beat(landed.beat_id.as_deref().unwrap()).unwrap();
        assert_eq!(merge_beat.merge_parents, vec![b_hero.clone(), b_pricing.clone()]);
        assert!(store.live_view().read_text("pc/hero.pc").unwrap().contains("Editorial Hero"));
        assert!(store.live_view().read_text("pc/pricing.pc").unwrap().contains("Studio $49"));

        // LCA Cross-Take File Move Lineage!
        store.create_take("ai/rename-a", Some("b-1")).unwrap();
        store.create_take("ai/edit-b", Some("b-1")).unwrap();
        let mut tx_mv = WorkspaceTransaction::new("agent-mv", "ai", "Rename card");
        tx_mv.ops.push(DocOp::Move {
            from: "pc/card.pc".to_string(),
            to: "pc/plan_card.pc".to_string(),
        });
        let b_mv = store
            .commit_tx_on("ai/rename-a", tx_mv, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();
        let mut tx_ed = WorkspaceTransaction::new("agent-ed", "ai", "Edit card");
        tx_ed.ops.push(DocOp::PutText {
            path: "pc/card.pc".to_string(),
            content: "target html\npublic component Card {\n  render div c { text \"Card v2\" }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b_ed = store
            .commit_tx_on("ai/edit-b", tx_ed, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();
        assert_eq!(
            store.trace_path_lineage(&b_mv, &b_ed, "pc/plan_card.pc"),
            "pc/card.pc",
            "Cross-Take LCA move lineage must trace pc/plan_card.pc -> LCA -> pc/card.pc!"
        );

        // Compaction MUST protect all active Take tips + Persistence roundtrip preserves refs/merge_parents/external_ref!
        let _report = store.compact(0);
        for ref_tip in store.refs().values() {
            assert!(store.get_beat(ref_tip).is_some(), "Active Take tip `{ref_tip}` must survive compaction!");
        }
        let dir = std::env::temp_dir().join(format!("dotwork-dag-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        store.save_to_dir(&dir).unwrap();
        let reloaded = GraphHistoryStore::load_from_dir(&dir).unwrap();
        assert_eq!(reloaded.refs(), store.refs());
        assert_eq!(reloaded.get_beat(&b_hero).unwrap().external_ref.as_deref(), Some("git:abc123"));
        let _ = std::fs::remove_dir_all(&dir);

        // Single 1x Undo reverts BOTH merged Takes on `main`!
        store.undo().unwrap();
        assert_eq!(store.live_tree_sha256(), main_sha_0);
    }

    // ── 7B. Brushwork Multi-Stage Generative Pipeline (`Doodle -> Sketch -> 3 Style Takes`) ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store.seed_blob("assets/doodle.png", b"DOODLE_V1").unwrap();
        store
            .seed_text(
                "pc/story.pc",
                "target dotwork/brushwork\npublic component SceneBook {\n  render Book(name: \"Doodle\") {\n    Scene s1(name: \"S1\") {\n      Entity e1(kind: \"painting\", painting: asset(\"assets/doodle.png\", layer: \"subject\"))\n    }\n  }\n}\n",
            )
            .unwrap();

        let mut tx_sketch = WorkspaceTransaction::new("playground", "ai", "Stage 2: Sketch");
        tx_sketch.ops.push(DocOp::PutBlob {
            path: "assets/sketch.png".to_string(),
            bytes: b"SKETCH_V1".to_vec(),
            media_type: Some("image/png".to_string()),
            retention: Some(RetentionPolicy::Versioned),
        });
        tx_sketch.ops.push(DocOp::PutText {
            path: "pc/story.pc".to_string(),
            content: "target dotwork/brushwork\npublic component SceneBook {\n  render Book(name: \"Sketch\") {\n    Scene s1(name: \"S1\") {\n      Entity e1(kind: \"painting\", painting: asset(\"assets/sketch.png\", layer: \"subject\"))\n    }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b_sketch = store.commit_tx(tx_sketch, BeatKind::AiTurn, true, None).unwrap().beat_id.unwrap();

        // Fork 3 parallel style Takes off the exact same `Sketch` beat!
        for (take, asset, payload) in [
            ("take/gouache", "assets/gouache.png", b"GOUACHE_PNG".as_slice()),
            ("take/woodblock", "assets/woodblock.png", b"WOODBLOCK_PNG".as_slice()),
            ("take/ink-wash", "assets/ink.png", b"INK_PNG".as_slice()),
        ] {
            store.create_take(take, Some(&b_sketch)).unwrap();
            let mut tx = WorkspaceTransaction::new("playground", "ai", format!("Stylize {take}"));
            tx.ops.push(DocOp::PutBlob {
                path: asset.to_string(),
                bytes: payload.to_vec(),
                media_type: Some("image/png".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });
            tx.ops.push(DocOp::PutText {
                path: "pc/story.pc".to_string(),
                content: format!("target dotwork/brushwork\npublic component SceneBook {{\n  render Book(name: \"{take}\") {{\n    Scene s1(name: \"S1\") {{\n      Entity e1(kind: \"painting\", painting: asset(\"{asset}\", layer: \"subject\"))\n    }}\n  }}\n}}\n"),
                media_type: None,
                retention: None,
            });
            store.commit_tx_on(take, tx, BeatKind::AiTurn, true, None, Vec::new(), None).unwrap();
        }

        let mut bw = BrushworkTargetAdapter::new();
        let mut mux = UniversalMux::attach_live("designer", &store, &mut bw, "story.pc").unwrap();
        mux.switch_to_ref(&store, &mut bw, "take/gouache").unwrap();
        assert!(mux.displayed_state.backplate_blob_urls.contains_key("assets/gouache.png"));
        mux.switch_to_ref(&store, &mut bw, "take/woodblock").unwrap();
        assert!(mux.displayed_state.backplate_blob_urls.contains_key("assets/woodblock.png"));
        // Scrubbing back to `b-1` Doodle still resolves original doodle blob with zero re-inference!
        mux.switch_to_draft(&store, &mut bw, "b-1").unwrap();
        assert!(mux.displayed_state.backplate_blob_urls.contains_key("assets/doodle.png"));
    }

    // ── 7C. User-Defined Custom Engine Scaffolded Live Inside a Take (`custom/comic`) ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/app.pc",
                "target html\npublic component App {\n  render div root { text \"Host\" }\n}\n",
            )
            .unwrap();
        store.create_take("ai/new-engine", None).unwrap();
        let mut tx = WorkspaceTransaction::new("codex", "ai", "Scaffold user-defined custom/comic engine");
        tx.ops.push(DocOp::PutText {
            path: "engines/comic/schema.json".to_string(),
            content: r#"{
  "id": "custom/comic",
  "label": "Comic Strip Engine",
  "runtime": "web-dom",
  "elements": [
    {
      "tag": "Strip",
      "children": ["Panel"],
      "args": [
        { "name": "gutter", "type": "number", "default": 12 },
        { "name": "halftone", "type": "boolean", "default": true }
      ]
    },
    {
      "tag": "Panel",
      "args": [
        { "name": "caption", "type": "string", "default": "" },
        { "name": "inkWeight", "type": "number", "default": 2 }
      ]
    }
  ]
}"#
            .to_string(),
            media_type: None,
            retention: None,
        });
        tx.ops.push(DocOp::PutText {
            path: "engines/comic/engine.ts".to_string(),
            content: "export default defineWebEngine({ targetId: 'custom/comic' });".to_string(),
            media_type: None,
            retention: None,
        });
        tx.ops.push(DocOp::PutText {
            path: "pc/strip.pc".to_string(),
            content: "target custom/comic\npublic component Episode1 {\n  render Strip s(gutter: 16, halftone: true) {\n    Panel p1(caption: \"Meanwhile...\", inkWeight: 3)\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        store
            .commit_tx_on("ai/new-engine", tx, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap();

        // Studio hot-discovers `custom/comic` purely from Take's `TreeView` (zero Rust/Studio changes!)
        let take_view = store.project_ref("ai/new-engine").unwrap();
        let schemas = build_schema_registry_for_view(&take_view);
        let graph = load_workspace_pc_graph(&take_view, "strip.pc").unwrap();
        let diags = paperclip::validate_graph(&graph, &schemas);
        assert!(
            !diags.iter().any(|d| d.severity == paperclip::DiagnosticSeverity::Error),
            "User-defined custom/comic engine must validate cleanly from schema.json: {diags:?}"
        );
        let mut custom_adapter = CustomEngineTargetAdapter::new("custom/comic");
        let st = custom_adapter
            .project_isolated_component(
                &store,
                &take_view,
                store.resolve_ref("ai/new-engine").unwrap(),
                "take-comic",
                "strip.pc",
                "Episode1",
            )
            .unwrap();
        assert_eq!(st.isolated_component.as_deref(), Some("Episode1"));
    }

    // ── 7D. `PatchTapeStep` Change Spotlights (`changed_virt_ids`) & Timelapse Pacing ─
    {
        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        store
            .seed_text(
                "pc/page.pc",
                "target html\npublic component Page {\n  render div root {\n    h1 title { text \"Hello\" }\n  }\n}\n",
            )
            .unwrap();
        // Micro edit: 1 text tweak
        let mut tx1 = WorkspaceTransaction::new("user", "user", "Tiny copy tweak");
        tx1.ops.push(DocOp::PutText {
            path: "pc/page.pc".to_string(),
            content: "target html\npublic component Page {\n  render div root {\n    h1 title { text \"Hello!\" }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b2 = store.commit_tx(tx1, BeatKind::Edit, true, None).unwrap().beat_id.unwrap();
        // Major structural edit: add 3 new sections + styling
        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Add 3 hero blocks");
        tx2.ops.push(DocOp::PutText {
            path: "pc/page.pc".to_string(),
            content: "target html\npublic component Page {\n  render div root {\n    h1 title { text \"Hello!\" }\n    section a { text \"A\" }\n    section b { text \"B\" }\n    section c { text \"C\" }\n  }\n}\n".to_string(),
            media_type: None,
            retention: None,
        });
        let b3 = store.commit_tx(tx2, BeatKind::AiTurn, true, None).unwrap().beat_id.unwrap();

        let mut cache = HtmlCompileCache::new();
        let tape = build_patch_tape(&store, &mut cache, "page.pc", &["b-1".into(), b2, b3]).unwrap();
        let (ids_micro, mag_micro) = match &tape.steps[0] {
            PatchTapeStep::Incremental {
                changed_virt_ids,
                visual_magnitude,
                ..
            } => (changed_virt_ids.clone(), *visual_magnitude),
            _ => panic!("Expected incremental step 0"),
        };
        let (ids_major, mag_major) = match &tape.steps[1] {
            PatchTapeStep::Incremental {
                changed_virt_ids,
                visual_magnitude,
                ..
            } => (changed_virt_ids.clone(), *visual_magnitude),
            _ => panic!("Expected incremental step 1"),
        };
        assert!(!ids_micro.is_empty(), "Micro text edit must report exact changed_virt_ids!");
        assert!(ids_major.len() >= 3, "Major structural edit must report all inserted virt_ids: {ids_major:?}");
        assert!(
            mag_major > mag_micro,
            "Major structural change ({mag_major}) must outscore tiny copy tweak ({mag_micro}) for timelapse pacing!"
        );
    }

    println!("[universal_targets_fuzz] Playground DAG Takes, $0 Overlap Radar, Multi-Take Composition, Brushwork Style Branching, User-Defined Engine & Spotlights verified!");
}

#[test]
fn test_microscope_graph_diff_mixins_token_variants_and_added_removed_gallery() {
    use dotwork_server::history_targets::ImpactChangeKind;

    // 1. Transitive `style` mixin chain (`baseCard` -> `elevatedCard extends baseCard` -> `PricingCard` -> `Landing`)
    //    PLUS `token variant` dark-mode override AND untouched sibling exclusion!
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    store
        .seed_text(
            "pc/tokens.pc",
            r#"target any
public variant dark
public token surface = #ffffff
public namespace brand {
  public token accent = #2563eb
}
token variant dark {
  surface: #0f172a
}
"#,
        )
        .unwrap();
    store
        .seed_text(
            "pc/styles.pc",
            r#"target html
import "./tokens.pc" as t
public style baseCard {
  background: var(t.surface)
  borderRadius: 12px
}
public style elevatedCard extends baseCard {
  padding: 16px
}
"#,
        )
        .unwrap();
    store
        .seed_text(
            "pc/card.pc",
            r#"target html
import "./styles.pc" as st
import "./tokens.pc" as t
public component PricingCard {
  render div card {
    style extends st.elevatedCard {
      color: var(t.brand.accent)
    }
    text "Pro"
  }
}
public component UntouchedFooter {
  render div foot {
    style { padding: 8px }
    text "Footer"
  }
}
"#,
        )
        .unwrap();
    store
        .seed_text(
            "pc/landing.pc",
            r#"target html
import "./card.pc" as cd
public component LandingPage {
  render div page {
    cd.PricingCard pro()
  }
}
"#,
        )
        .unwrap();

    // Beat 2: edit `baseCard` mixin (`borderRadius: 12px -> 24px`)!
    let mut tx_mixin = WorkspaceTransaction::new("user", "user", "Round baseCard mixin");
    tx_mixin.ops.push(DocOp::PutText {
        path: "pc/styles.pc".to_string(),
        content: r#"target html
import "./tokens.pc" as t
public style baseCard {
  background: var(t.surface)
  borderRadius: 24px
}
public style elevatedCard extends baseCard {
  padding: 16px
}
"#
        .to_string(),
        media_type: None,
        retention: None,
    });
    let b_mixin = store
        .commit_tx(tx_mixin, BeatKind::Edit, true, None)
        .unwrap()
        .beat_id
        .unwrap();

    // Prepare restoring `pc/styles.pc` back to Beat 1 (initial) -> MUST extract PricingCard (Hop 1) + LandingPage (Hop 2), NOT UntouchedFooter!
    let prep_mixin = prepare_commit(
        &store,
        "b-1",
        &CommitScope::View {
            path: "styles.pc".to_string(),
            include_dependencies: false,
        },
    )
    .unwrap();
    let mixin_names: Vec<(&str, usize)> = prep_mixin
        .blast_radius
        .iter()
        .map(|e| (e.component_name.as_str(), e.hop_depth))
        .collect();
    assert_eq!(
        mixin_names,
        vec![("PricingCard", 1), ("LandingPage", 2)],
        "Transitive style mixin diff must catch PricingCard (Hop 1) + LandingPage (Hop 2) and exclude UntouchedFooter!"
    );

    // Beat 3: edit ONLY `token variant dark { surface: #020617 }` + `brand.accent` namespace token!
    let mut tx_tok = WorkspaceTransaction::new("user", "user", "Dark surface & namespace accent");
    tx_tok.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: r#"target any
public variant dark
public token surface = #ffffff
public namespace brand {
  public token accent = #7c3aed
}
token variant dark {
  surface: #020617
}
"#
        .to_string(),
        media_type: None,
        retention: None,
    });
    store.commit_tx(tx_tok, BeatKind::Edit, true, None).unwrap();

    // Prepare restoring `tokens.pc` to `b_mixin` -> MUST catch PricingCard (via transitive mixin `baseCard` using `t.surface` + `t.brand.accent`!) & LandingPage!
    let prep_tok = prepare_commit(
        &store,
        &b_mixin,
        &CommitScope::View {
            path: "tokens.pc".to_string(),
            include_dependencies: false,
        },
    )
    .unwrap();
    let tok_names: Vec<&str> = prep_tok
        .blast_radius
        .iter()
        .map(|e| e.component_name.as_str())
        .collect();
    assert!(
        tok_names.contains(&"PricingCard") && tok_names.contains(&"LandingPage"),
        "Namespace token + token variant override + transitive mixin token ref must seed PricingCard & LandingPage: {tok_names:?}"
    );
    assert!(
        !tok_names.contains(&"UntouchedFooter"),
        "UntouchedFooter must remain excluded: {tok_names:?}"
    );

    // 2. Added & Removed components in Impact Gallery (`before_state: None` / `after_state: None`)!
    store.create_take("ai/add-remove", None).unwrap();
    let mut tx_add_rm = WorkspaceTransaction::new("ai", "ai", "Add NewBanner, remove UntouchedFooter");
    tx_add_rm.ops.push(DocOp::PutText {
        path: "pc/card.pc".to_string(),
        content: r#"target html
import "./styles.pc" as st
import "./tokens.pc" as t
public component PricingCard {
  render div card {
    style extends st.elevatedCard {
      color: var(t.brand.accent)
    }
    text "Pro"
  }
}
public component NewBanner {
  render div banner {
    style { padding: 12px }
    text "Hello New World"
  }
}
"#
        .to_string(),
        media_type: None,
        retention: None,
    });
    let b_add_rm = store
        .commit_tx_on("ai/add-remove", tx_add_rm, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();

    let prep_add_rm = prepare_commit(
        &store,
        &b_add_rm,
        &CommitScope::View {
            path: "card.pc".to_string(),
            include_dependencies: false,
        },
    )
    .unwrap();
    let mut html_adapter = HtmlTargetAdapter::new();
    let cards = build_impact_gallery(&store, &prep_add_rm, &mut html_adapter).unwrap();
    let added = cards
        .iter()
        .find(|c| c.component_name == "NewBanner")
        .expect("Added component NewBanner must appear in Impact Gallery!");
    assert_eq!(added.change_kind, ImpactChangeKind::Added);
    assert!(added.before_state.is_none());
    assert!(added.after_state.is_some());
    assert!(added.visually_changed);

    let removed = cards
        .iter()
        .find(|c| c.component_name == "UntouchedFooter")
        .expect("Removed component UntouchedFooter must appear in Impact Gallery!");
    assert_eq!(removed.change_kind, ImpactChangeKind::Removed);
    assert!(removed.before_state.is_some());
    assert!(removed.after_state.is_none());
    assert!(removed.visually_changed);

    println!("[microscope] Transitive style mixins, namespace tokens, token variant overrides, and Added/Removed Impact Gallery cards verified!");
}

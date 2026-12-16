//! End-to-end WYSIWYG parity gate for the flagship multi-file `examples/paperclip/boat-voyage`
//! artwork (`pc/passage.pc` and `pc/brushwork.pc`):
//!
//!   1. Unmodified multi-file `pc/passage.pc` & `pc/brushwork.pc` (with real `assets/paintings/*.json`,
//!      tokens, variants, `Bone` hinges, `Arrow` swirls, 3D `turn`, dual `her`/`mate` gulls):
//!        - `validate_graph` (0 schema errors) + `lower_book_with_source_map`
//!        - Honest fail-closed `native_gaps()` reporting (`density`/`paint`/`arc`) → `bundle_for_book`
//!          honestly declares `capabilities == ["brushwork-js"]` (never silently lies `brushwork-gpu`)
//!        - Bit-for-bit deterministic `.dotwork` ZIP export, compact manifest (`< 512 KB`), binary `.dwpt` chunks
//!        - Re-open `PackedBundle::from_zip` + SHA-256 `check()`
//!        - Exact Studio `.pc` ↔ Exported `.dotwork` ZIP `BrushworkEngine` parity across all scenes,
//!          entity bounds, mid-transition morphs, and reversible live preview patches.
//!   2. Native 0-gap `boat-voyage` (`pc/passage.pc` stripped of JS-only `density`/`paint`/`arc` keys):
//!        - `native_gaps()` == `[]` both pre-export and post-ZIP reopen (with `.dwpt` binary chunks)
//!        - `bundle_for_book` declares `capabilities == ["brushwork-gpu"]` + all 4 compiled `portableGpu`
//!          passes (`strokes`, `bloom_h`, `bloom_v`, `present`)
//!        - Exact Studio `.pc` ↔ Exported `.dotwork` ZIP `BrushworkEngine` parity across `Boat`,
//!          `Seagull`, `Galaxy`, `Boat->Seagull@0.5`, and live look+entity preview/rollback.

#[path = "../examples/voyage_layers.rs"]
mod voyage_layers;

use dotwork_brushwork::{
    dwpt::DWPT_MIME_TYPE, native_gaps, BookDocument, BrushworkEngine, NativeGap,
    BRUSHWORK_INSTANCE_STRIDE_BYTES, BRUSHWORK_PARAMS_F32_COUNT,
};
use dotwork_compiler::export::{
    build::{bundle_for_book, BuildOptions},
    container::{PackedBundle, ReadLimits},
};
use dotwork_paperclip::paperclip::{
    validate_graph, Diagnostic, DiagnosticSeverity, MemoryFileLoader, PcGraph,
};
use dotwork_paperclip::{
    dotwork_schema_registry, load_brushwork_paintings, lower_book_with_source_map,
};
use serde_json::{json, Value};
use voyage_layers::{compile_voyage, voyage_root};

const MAX_INSTANCES: usize = 65_536;
const VIEW_W: f64 = 800.0;
const VIEW_H: f64 = 600.0;

#[derive(Debug)]
struct FrameSnapshot {
    instance_count: usize,
    params: [f32; BRUSHWORK_PARAMS_F32_COUNT],
    instance_bytes: Vec<u8>,
}

fn capture_scene(engine: &mut BrushworkEngine, scene_name: &str) -> FrameSnapshot {
    let summary = engine.step(0.0, 0.0, VIEW_W, VIEW_H, Some(scene_name), None, true);
    assert!(
        summary.instance_count > 0,
        "scene '{scene_name}' rendered 0 instances"
    );
    let byte_len = summary.instance_count * BRUSHWORK_INSTANCE_STRIDE_BYTES;
    let instance_bytes = engine.instance_bytes()[..byte_len].to_vec();
    let params = *engine.params_f32();
    for (i, p) in params.iter().enumerate() {
        assert!(p.is_finite(), "scene '{scene_name}' params[{i}] is non-finite: {p}");
    }
    FrameSnapshot {
        instance_count: summary.instance_count,
        params,
        instance_bytes,
    }
}

fn capture_transition(engine: &mut BrushworkEngine, from: usize, to: usize, progress: f64) -> FrameSnapshot {
    let summary = engine.step_between(0.0, 0.0, VIEW_W, VIEW_H, from, to, progress, true);
    assert!(
        summary.instance_count > 0,
        "transition {from}->{to}@{progress} rendered 0 instances"
    );
    let byte_len = summary.instance_count * BRUSHWORK_INSTANCE_STRIDE_BYTES;
    FrameSnapshot {
        instance_count: summary.instance_count,
        params: *engine.params_f32(),
        instance_bytes: engine.instance_bytes()[..byte_len].to_vec(),
    }
}

fn current_positions_xy(snap: &FrameSnapshot) -> Vec<[u32; 2]> {
    // Extract ONLY current rendered positions `px` (offset 8) and `py` (offset 12), excluding
    // prior-frame ribbon history `p0x/p0y` (bytes 0..8) so transition non-vacuity checks prove
    // actual geometric interpolation away from both endpoints.
    let mut out = Vec::with_capacity(snap.instance_count);
    for inst in 0..snap.instance_count {
        let base = inst * BRUSHWORK_INSTANCE_STRIDE_BYTES;
        let px = u32::from_le_bytes(snap.instance_bytes[base + 8..base + 12].try_into().unwrap());
        let py = u32::from_le_bytes(snap.instance_bytes[base + 12..base + 16].try_into().unwrap());
        out.push([px, py]);
    }
    out
}

fn assert_frames_match(label: &str, studio: &FrameSnapshot, exported: &FrameSnapshot) {
    assert_eq!(
        studio.instance_count, exported.instance_count,
        "{label}: instance_count diverged between Studio .pc and exported .dotwork ZIP"
    );
    for i in 0..BRUSHWORK_PARAMS_F32_COUNT {
        let diff = (studio.params[i] - exported.params[i]).abs();
        assert!(
            diff <= 1e-6,
            "{label}: params[{i}] diverged: studio={} vs exported={}",
            studio.params[i],
            exported.params[i]
        );
    }
    assert_eq!(studio.instance_bytes.len(), exported.instance_bytes.len());
    let mut max_float_diff: f32 = 0.0;
    let mut max_u8_diff: u8 = 0;
    for inst in 0..studio.instance_count {
        let base = inst * BRUSHWORK_INSTANCE_STRIDE_BYTES;
        // Packed 48-byte instance layout (see `dotwork-brushwork::brushwork`):
        // - bytes  0..24: 6 f32s (`p0x, p0y, px, py, radius, z`)
        // - bytes 24..32: 8 u8s  (`r, g, b, a, strong, angle, seed, flag`)
        // - bytes 32..40: 2 f32s (`curl, extra`)
        // - bytes 40..48: 8 u8s  (`material/brush packed attributes`)
        for f_off in [0usize, 4, 8, 12, 16, 20, 32, 36] {
            let a = f32::from_le_bytes(studio.instance_bytes[base + f_off..base + f_off + 4].try_into().unwrap());
            let b = f32::from_le_bytes(exported.instance_bytes[base + f_off..base + f_off + 4].try_into().unwrap());
            assert!(a.is_finite() && b.is_finite(), "{label}: non-finite instance float at inst={inst} off={f_off}");
            let d = (a - b).abs();
            if d > max_float_diff {
                max_float_diff = d;
            }
        }
        for b_off in (24..32).chain(40..48) {
            let d = studio.instance_bytes[base + b_off].abs_diff(exported.instance_bytes[base + b_off]);
            if d > max_u8_diff {
                max_u8_diff = d;
            }
        }
    }
    assert!(
        max_float_diff <= 1e-3,
        "{label}: Studio .pc vs exported .dotwork ZIP instance float drift too large: {max_float_diff}"
    );
    assert!(
        max_u8_diff <= 1,
        "{label}: Studio .pc vs exported .dotwork ZIP instance packed byte drift too large: {max_u8_diff}"
    );
}

fn verify_book_export_and_engine_parity(
    label: &str,
    book: &BookDocument,
    bundle_id: &str,
    expected_capability: &str,
) {
    let studio_book_val = serde_json::to_value(book).expect("serialize BookDocument");
    let gaps = native_gaps(&studio_book_val, |_| None);
    if expected_capability == "brushwork-gpu" {
        assert!(
            gaps.is_empty(),
            "{label}: expected ZERO native Brushwork gaps for brushwork-gpu, got: {gaps:?}"
        );
    } else {
        assert!(
            !gaps.is_empty(),
            "{label}: expected honest non-empty native_gaps for brushwork-js"
        );
        // Every gap on unmodified boat-voyage must be specifically the documented JS-only entity keys
        // (`density`, `paint`, `arc`) — never broken paintings, invalid bones, or invalid swirls!
        for gap in &gaps {
            match gap {
                NativeGap::UnsupportedEntity { reason, .. }
                    if reason.contains("`density`")
                        || reason.contains("`paint`")
                        || reason.contains("`arc`") => {}
                other => panic!("{label}: unexpected native gap beyond density/paint/arc: {other:?}"),
            }
        }
    }

    // 1. Export canonical `.dotwork` ZIP twice and prove byte-for-byte determinism.
    let packed_a = bundle_for_book(book, bundle_id, &BuildOptions::default())
        .unwrap_or_else(|e| panic!("{label}: bundle_for_book failed: {e}"));
    let packed_b = bundle_for_book(book, bundle_id, &BuildOptions::default())
        .unwrap_or_else(|e| panic!("{label}: second bundle_for_book failed: {e}"));
    assert_eq!(
        packed_a.bundle.capabilities,
        Some(json!([expected_capability])),
        "{label}: exported bundle capability mismatch"
    );

    // Verify all 4 portable-gpu passes compiled cleanly into the exported bundle.
    let passes = packed_a
        .bundle
        .unknown
        .get("portableGpu")
        .and_then(|pg| pg.get("passes"))
        .and_then(Value::as_array)
        .expect("exported bundle must carry compiled portableGpu.passes");
    let pass_ids: Vec<&str> = passes
        .iter()
        .filter_map(|p| p.get("id").and_then(Value::as_str))
        .collect();
    assert_eq!(
        pass_ids,
        [
            "brushwork-strokes",
            "brushwork-bloom-h",
            "brushwork-bloom-v",
            "brushwork-present"
        ]
    );

    // Verify paintings were extracted into compact binary `.dwpt` asset chunks (not JSON arrays).
    let dwpt_asset_keys: Vec<String> = packed_a
        .bundle
        .baked
        .assets
        .iter()
        .filter(|(_, meta)| meta.mime_type == DWPT_MIME_TYPE)
        .map(|(k, _)| k.clone())
        .collect();
    assert!(
        !dwpt_asset_keys.is_empty(),
        "{label}: exported bundle must pack paintings as binary .dwpt chunks"
    );

    let zip_a = packed_a.to_zip().expect("pack first .dotwork ZIP");
    let zip_b = packed_b.to_zip().expect("pack second .dotwork ZIP");
    assert_eq!(
        zip_a, zip_b,
        "{label}: canonical .dotwork ZIP export must be bit-for-bit deterministic"
    );

    // Re-open the exported `.dotwork` ZIP cleanly and verify SHA-256 integrity.
    let reopened = PackedBundle::from_zip(&zip_a, ReadLimits::default()).expect("reopen exported .dotwork ZIP");
    reopened.check().expect("reopened .dotwork ZIP integrity check must pass");
    let manifest_json = serde_json::to_vec(&reopened.bundle).expect("serialize reopened manifest");
    assert!(
        manifest_json.len() < 512 * 1024,
        "{label}: reopened manifest must stay compact (paintings in .dwpt chunks), got {} bytes",
        manifest_json.len()
    );

    // Extract reopened `skin.book` and `.dwpt` asset chunks for the standalone player engine.
    let exported_book_val = reopened
        .bundle
        .skin
        .book
        .as_ref()
        .expect("reopened bundle must carry skin.book");
    for key in &dwpt_asset_keys {
        assert!(
            reopened.assets.contains_key(key),
            "{label}: reopened ZIP missing .dwpt asset bytes for {key}"
        );
    }

    if expected_capability == "brushwork-gpu" {
        let reopened_gaps = native_gaps(exported_book_val, |k| reopened.assets.get(k).map(Vec::as_slice));
        assert!(
            reopened_gaps.is_empty(),
            "{label}: reopened exported .dotwork ZIP must have ZERO native gaps, got: {reopened_gaps:?}"
        );
    }

    // 2. Instantiate Studio engine (direct `.pc` JSON paintings) vs Exported Player engine (`.dotwork` ZIP `.dwpt` chunks).
    let mut studio_eng = BrushworkEngine::from_book_value(&studio_book_val, MAX_INSTANCES)
        .unwrap_or_else(|e| panic!("{label}: studio BrushworkEngine failed: {e}"));
    let mut exported_eng = BrushworkEngine::from_book_with_assets(
        exported_book_val,
        |k| reopened.assets.get(k).map(Vec::as_slice),
        MAX_INSTANCES,
    )
    .unwrap_or_else(|e| panic!("{label}: exported BrushworkEngine failed: {e}"));

    assert_eq!(
        studio_eng.entity_ids(),
        exported_eng.entity_ids(),
        "{label}: entity_ids must match identically between Studio .pc and exported ZIP"
    );

    // 3. Step every scene and assert Studio ↔ Exported Player parity + finite entity bounds!
    let entity_ids: Vec<String> = studio_eng.entity_ids().into_iter().map(str::to_string).collect();
    let mut scene_snapshots: Vec<FrameSnapshot> = Vec::with_capacity(book.scenes.len());
    for (idx, sc) in book.scenes.iter().enumerate() {
        let name = sc.name.as_deref().unwrap_or("");
        assert!(!name.is_empty(), "{label}: scene {idx} missing name");
        let studio_frame = capture_scene(&mut studio_eng, name);
        let exported_frame = capture_scene(&mut exported_eng, name);
        assert_frames_match(&format!("{label}::scene[{name}]"), &studio_frame, &exported_frame);
        scene_snapshots.push(studio_frame);

        let studio_bounds = studio_eng.entity_bounds();
        let exported_bounds = exported_eng.entity_bounds();
        assert_eq!(studio_bounds.len(), exported_bounds.len());
        let visible_count = studio_bounds.iter().filter(|b| b.visible != 0).count();
        assert!(visible_count > 0, "{label}::scene[{name}] must expose visible entity bounds");
        for (sb, eb) in studio_bounds.iter().zip(exported_bounds.iter()) {
            assert_eq!(sb.entity_index, eb.entity_index);
            assert_eq!(sb.visible, eb.visible);
            if sb.visible != 0 {
                assert!((sb.min_x - eb.min_x).abs() <= 1e-3);
                assert!((sb.min_y - eb.min_y).abs() <= 1e-3);
                assert!((sb.max_x - eb.max_x).abs() <= 1e-3);
                assert!((sb.max_y - eb.max_y).abs() <= 1e-3);
            }
        }
    }

    // 4. Non-vacuous multi-pair & multi-progress transition morph parity (`0->1` at 0.15/0.5/0.85,
    //    plus `1->2` at 0.5 when >= 3 scenes). Every midpoint's current `(px, py)` positions (excluding
    //    prior-frame ribbon history bytes `0..8`) must differ from BOTH endpoints!
    if book.scenes.len() >= 2 {
        let s0_xy = current_positions_xy(&scene_snapshots[0]);
        let s1_xy = current_positions_xy(&scene_snapshots[1]);
        for progress in [0.15, 0.5, 0.85] {
            let studio_mid = capture_transition(&mut studio_eng, 0, 1, progress);
            let exported_mid = capture_transition(&mut exported_eng, 0, 1, progress);
            assert_frames_match(
                &format!("{label}::transition[0->1@{progress}]"),
                &studio_mid,
                &exported_mid,
            );
            let mid_xy = current_positions_xy(&studio_mid);
            assert_ne!(
                mid_xy, s0_xy,
                "{label}: transition 0->1@{progress} current (px, py) must differ from scene 0 (non-vacuous)"
            );
            assert_ne!(
                mid_xy, s1_xy,
                "{label}: transition 0->1@{progress} current (px, py) must differ from scene 1 (non-vacuous)"
            );
        }
    }
    if book.scenes.len() >= 3 {
        let s1_xy = current_positions_xy(&scene_snapshots[1]);
        let s2_xy = current_positions_xy(&scene_snapshots[2]);
        let studio_mid_12 = capture_transition(&mut studio_eng, 1, 2, 0.5);
        let exported_mid_12 = capture_transition(&mut exported_eng, 1, 2, 0.5);
        assert_frames_match(&format!("{label}::transition[1->2@0.5]"), &studio_mid_12, &exported_mid_12);
        let mid12_xy = current_positions_xy(&studio_mid_12);
        assert_ne!(
            mid12_xy, s1_xy,
            "{label}: transition 1->2@0.5 current (px, py) must differ from scene 1 (non-vacuous)"
        );
        assert_ne!(
            mid12_xy, s2_xy,
            "{label}: transition 1->2@0.5 current (px, py) must differ from scene 2 (non-vacuous)"
        );
    }

    // 5. Non-vacuous live interactive preview patch (look + entity transform) and exact rollback parity.
    // Settle onto scene 0 after the mid-transition checks above so baseline `p0` isn't trailing
    // a single-frame ribbon from the transition midpoint.
    let first_scene = book.scenes[0].name.as_deref().unwrap();
    let _ = capture_scene(&mut studio_eng, first_scene);
    let _ = capture_scene(&mut exported_eng, first_scene);
    let base_studio = capture_scene(&mut studio_eng, first_scene);
    let base_exported = capture_scene(&mut exported_eng, first_scene);
    let first_visible_idx = studio_eng
        .entity_bounds()
        .iter()
        .find(|b| b.visible != 0)
        .expect("at least one visible entity in scene 0")
        .entity_index as usize;
    let first_visible_id = entity_ids[first_visible_idx].clone();
    let patch = json!({
        "look": { "grain": 0.77, "glow": 0.42 },
        "entities": { first_visible_id: { "offsetX": 0.08, "offsetY": -0.05, "scaleMul": 1.15 } }
    });
    studio_eng.apply_preview_patch(&patch).expect("studio preview patch");
    exported_eng.apply_preview_patch(&patch).expect("exported preview patch");
    let preview_studio = capture_scene(&mut studio_eng, first_scene);
    let preview_exported = capture_scene(&mut exported_eng, first_scene);
    assert_ne!(
        preview_studio.params, base_studio.params,
        "{label}: preview look patch must mutate params (non-vacuous)"
    );
    assert_ne!(
        preview_studio.instance_bytes, base_studio.instance_bytes,
        "{label}: preview entity patch must mutate instance bytes (non-vacuous)"
    );
    assert_frames_match(&format!("{label}::preview"), &preview_studio, &preview_exported);

    studio_eng.clear_preview_patch();
    exported_eng.clear_preview_patch();
    // Step one settle frame (clear_preview_patch intentionally forgets the edited entity's
    // single-frame ribbon trail `p0` so cancelling a drag never smears a streak), then assert
    // Studio ↔ Exported parity AND exact return to baseline `params` + positions (`px, py, r, z, rgba`).
    let _ = capture_scene(&mut studio_eng, first_scene);
    let _ = capture_scene(&mut exported_eng, first_scene);
    let reverted_studio = capture_scene(&mut studio_eng, first_scene);
    let reverted_exported = capture_scene(&mut exported_eng, first_scene);
    assert_eq!(reverted_studio.params, base_studio.params, "studio preview rollback must restore exact params");
    assert_eq!(reverted_exported.params, base_exported.params, "exported preview rollback must restore exact params");
    assert_frames_match(&format!("{label}::studio-rollback"), &base_studio, &reverted_studio);
    assert_frames_match(&format!("{label}::exported-rollback"), &base_exported, &reverted_exported);
    assert_frames_match(&format!("{label}::reverted"), &reverted_studio, &reverted_exported);
}

#[test]
fn boat_voyage_passage_pc_honest_capability_and_zip_parity() {
    let root = voyage_root();
    let (_, lowered) = compile_voyage(&root, &root.join("pc/passage.pc")).expect("compile pc/passage.pc");
    assert_eq!(lowered.book.scenes.len(), 3);
    verify_book_export_and_engine_parity("pc/passage.pc", &lowered.book, "boat-voyage-passage", "brushwork-js");
}

#[test]
fn boat_voyage_brushwork_pc_honest_capability_and_zip_parity() {
    let root = voyage_root();
    let (_, lowered) = compile_voyage(&root, &root.join("pc/brushwork.pc")).expect("compile pc/brushwork.pc");
    assert_eq!(lowered.book.scenes.len(), 6);
    verify_book_export_and_engine_parity("pc/brushwork.pc", &lowered.book, "boat-voyage-brushwork", "brushwork-js");
}

#[test]
fn boat_voyage_authored_zero_gap_pc_to_gpu_zip_parity() {
    // Real authored multi-scene Paperclip source referencing real boat-voyage paintings,
    // Bone wing hinges, Arrow spiral swirls, 3D turn, and distinct scene instances — compiled
    // directly through validate_graph + lower_book_with_source_map with ZERO post-lowering mutation!
    let pc_src = r#"
target dotwork/brushwork

public component NativeGull {
  render Entity(label: "the gull") {
    style {
      painting: asset("paintings/bird.starry.json")
    }
    Bone(about: [-0.049, 0.015], angle: 0.24, duration: 1.66667, lag: 0.25, part: "left", phase: 0)
    Bone(about: [0.049, 0.015], angle: -0.24, duration: 1.66667, lag: 0.25, part: "right", phase: 0)
  }
}

public component NativeBoat {
  render Entity(label: "the boat") {
    style {
      painting: asset("paintings/boat.v135.json")
    }
  }
}

public component NativeGalaxy {
  render Entity(label: "the galaxy") {
    style {
      painting: asset("paintings/galaxy.galaxy.json")
    }
    Arrow(reach: 0.08, speed: 0.018, swirl: { at: [0, 0], size: 0.1, turns: 1.5 })
  }
}

public component NativeVoyage {
  render Book(title: "Native Voyage") {
    Scene sea(name: "Sea") {
      NativeBoat boat(at: [-0.08, 0.02], size: 0.55)
      NativeGull her(at: [0.26, -0.24], size: 0.2, depth: 0.25)
    }
    Scene flight(name: "Flight") {
      NativeGull her(at: [0, -0.05], size: 0.8)
      NativeGull mate(at: [-0.34, -0.3], size: 0.16, depth: 0.3)
    }
    Scene cosmos(name: "Cosmos") {
      NativeGalaxy galaxy(at: [0, -0.025], size: 0.93, turn: [{ axis: "across", angle: 0.72 }, { axis: "upright", angle: 0.18 }])
      NativeBoat boat(at: [-0.19, 0.225], size: 0.29)
      NativeGull her(at: [0.3, -0.3], size: 0.12, depth: -0.05)
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("native_voyage.pc", pc_src);
    let graph = PcGraph::load("native_voyage.pc", &loader).expect("parse native_voyage.pc");
    let errors: Vec<Diagnostic> = validate_graph(&graph, &dotwork_schema_registry())
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "authored zero-gap .pc schema errors: {errors:?}");
    let paintings = load_brushwork_paintings(Some(&voyage_root()), None);
    let lowered = lower_book_with_source_map(&graph, None, &paintings).expect("lower native_voyage.pc");
    assert_eq!(lowered.book.scenes.len(), 3);
    verify_book_export_and_engine_parity(
        "native_voyage.pc(authored-0-gap)",
        &lowered.book,
        "boat-voyage-authored-gpu",
        "brushwork-gpu",
    );
}

#[test]
fn boat_voyage_brushwork_native_gpu_zero_gap_export_and_zip_parity() {
    let root = voyage_root();
    let (_, lowered) = compile_voyage(&root, &root.join("pc/brushwork.pc")).expect("compile pc/brushwork.pc");
    assert_eq!(lowered.book.scenes.len(), 6);
    let mut native_val = serde_json::to_value(&lowered.book).expect("serialize lowered brushwork book");
    if let Some(entities) = native_val.get_mut("entities").and_then(Value::as_object_mut) {
        for ent in entities.values_mut() {
            if let Some(obj) = ent.as_object_mut() {
                obj.remove("density");
                obj.remove("paint");
                obj.remove("arc");
            }
        }
    }
    let native_book: BookDocument =
        serde_json::from_value(native_val).expect("deserialize 6-scene native-gpu book");
    verify_book_export_and_engine_parity(
        "pc/brushwork.pc(6-scene-native-gpu)",
        &native_book,
        "boat-voyage-brushwork-gpu",
        "brushwork-gpu",
    );
}

#[test]
fn boat_voyage_passage_native_gpu_zero_gap_export_and_zip_parity() {
    let root = voyage_root();
    let (_, lowered) = compile_voyage(&root, &root.join("pc/passage.pc")).expect("compile pc/passage.pc");
    let mut native_val = serde_json::to_value(&lowered.book).expect("serialize lowered book");
    // Strip ONLY the 3 JS-only entity sizing/ledger keys (`density`, `paint`, `arc`) while keeping
    // ALL real sampled paintings, Bone wing hinges, Arrow spiral swirls, 3D galaxy turns,
    // multi-instance her/mate gulls, and v180 boat variant intact!
    if let Some(entities) = native_val.get_mut("entities").and_then(Value::as_object_mut) {
        for ent in entities.values_mut() {
            if let Some(obj) = ent.as_object_mut() {
                obj.remove("density");
                obj.remove("paint");
                obj.remove("arc");
            }
        }
    }
    let native_book: BookDocument =
        serde_json::from_value(native_val).expect("deserialize native-gpu book");
    verify_book_export_and_engine_parity(
        "pc/passage.pc(native-gpu)",
        &native_book,
        "boat-voyage-passage-gpu",
        "brushwork-gpu",
    );
}

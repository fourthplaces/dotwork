//! End-to-end proof for `target swiftui` mounting BOTH `dotwork/brushwork` (pure Metal)
//! and `custom/lottie` (platform-adapter `DotworkLottieView` + baked procedural Bodymovin `.json`)
//! inside `dotwork-server`:
//! 1. `SwiftUiMountReactor` automatically compiles Apple `.dotwork` bundles and bakes Bodymovin `.json`
//!    whenever the SwiftUI canvas or a mounted child `.pc` file changes.
//! 2. `compile_pc_engine("app.pc")` emits `DotworkLottieView(name: "breathing-dot", ...)` and
//!    `DotworkView("alien-orb")` in both `swift` and `instrumentedSwift`.
//! 3. On macOS, `SWIFTUI_RUNNER_BACKEND.prepare` compiles a real SwiftUI live-stream runner binary
//!    via `swiftc` and materializes `breathing-dot.json` + `alien-orb.dotwork` into
//!    `DOTWORK_PREVIEW_RESOURCES_DIR`.

use std::path::Path;

use dotwork_server::designer::LlmDesignerProvider;
use dotwork_server::runners::swiftui::SWIFTUI_RUNNER_BACKEND;
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::surface_runner::{
    RunnerClientIdentity, SurfaceRunnerBackend, SurfaceRunnerLaunch,
};
use dotwork_server::vision::AutoVisionProvider;

#[test]
fn swiftui_session_mounts_brushwork_and_procedural_lottie_live() {
    let lottie_schema = include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("SwiftUI Mixed Mounts E2E".into()),
            engine: Some("swiftui".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");

    store
        .write_engine_file(&sid, "lottie/schema.json", lottie_schema)
        .expect("install lottie schema");
    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "public token accent = #52ffd8\npublic token ground = #0b1020\n",
            "designer",
        )
        .expect("write tokens.pc");
    store
        .write_pc_file(
            &sid,
            "lottie/breathing-dot.pc",
            r#"target custom/lottie
import "../tokens.pc" as theme

public component BreathingDot {
  render Lottie comp(src: "procedural", width: 128, height: 128, fps: 60, duration: 1.6) {
    Ellipse core(x: 64, y: 64, width: 48, height: 48, fill: var(theme.accent), motion: "pulse")
  }
}
"#,
            "designer",
        )
        .expect("write breathing-dot.pc");
    store
        .write_pc_file(
            &sid,
            "brushwork/alien-orb.pc",
            r#"target dotwork/brushwork
import "../tokens.pc" as theme

public component AlienOrb {
  render Book b(ground: var(theme.ground)) {
    Entity orb(shape: "sphere", color: var(theme.accent))
    Scene main {
      Hold orb(at: 0.5 0.5, size: 0.4)
    }
  }
}
"#,
            "designer",
        )
        .expect("write alien-orb.pc");
    let app_write = store
        .write_pc_file(
            &sid,
            "app.pc",
            r##"target swiftui
import "./tokens.pc" as theme
import "./lottie/breathing-dot.pc" as spinner
import "./brushwork/alien-orb.pc" as orb

public component HomeScreen {
  render VStack {
    style { padding: 16px; gap: 12px }
    spinner.BreathingDot loader(speed: 1.25, playing: true)
    orb.AlienOrb hero(accentRole: "#52ffd8")
  }
}
"##,
            "designer",
        )
        .expect("write swiftui app.pc");

    // 1. Verify workspace reactor compiled mounted SwiftUI artifacts automatically on write!
    assert!(
        app_write.mounted_artifacts_updated.values().any(|a| {
            a.target_id == "custom/lottie"
                && a.payload["lottieBaked"]["filename"] == "breathing-dot.json"
        }),
        "SwiftUiMountReactor must bake custom/lottie JSON: {:?}",
        app_write.mounted_artifacts_updated.keys().collect::<Vec<_>>()
    );
    assert!(
        app_write.mounted_artifacts_updated.values().any(|a| {
            a.target_id == "dotwork/brushwork"
                && a.payload["appleBundle"]["filename"] == "alien-orb.dotwork"
        }),
        "SwiftUiMountReactor must compile Apple .dotwork bundle: {:?}",
        app_write.mounted_artifacts_updated.keys().collect::<Vec<_>>()
    );

    // 2. Editing a mounted child Lottie re-bakes via SwiftUiMountReactor automatically!
    let lottie_edit = store
        .write_pc_file(
            &sid,
            "lottie/breathing-dot.pc",
            r#"target custom/lottie
import "../tokens.pc" as theme

public component BreathingDot {
  render Lottie comp(src: "procedural", width: 128, height: 128, fps: 60, duration: 2.0) {
    Ellipse core(x: 64, y: 64, width: 56, height: 56, fill: var(theme.accent), motion: "pulse")
  }
}
"#,
            "designer",
        )
        .expect("update breathing-dot.pc");
    let updated_lottie = lottie_edit
        .mounted_artifacts_updated
        .values()
        .find(|a| a.target_id == "custom/lottie")
        .expect("editing child Lottie must trigger SwiftUiMountReactor rebake");
    assert_eq!(updated_lottie.payload["lottieBaked"]["json"]["op"], 120.0);

    // 3. Verify compile_pc_engine returns instrumentedSwift + enriched mountedArtifacts
    let compiled = store
        .compile_pc_engine(&sid, "app.pc")
        .expect("compile swiftui app.pc");
    let inst_swift = compiled["payload"]["instrumentedSwift"]
        .as_str()
        .unwrap_or("");
    assert!(
        inst_swift.contains("DotworkLottieView(name: \"breathing-dot\", playing: true, speed: 1.25)"),
        "instrumentedSwift must emit DotworkLottieView:\n{inst_swift}"
    );
    assert!(
        inst_swift.contains("DotworkView(\"alien-orb\")"),
        "instrumentedSwift must emit DotworkView:\n{inst_swift}"
    );

    // 4. On macOS, verify the Studio live-stream SwiftUI runner compiles cleanly via `swiftc`
    //    and materializes both `breathing-dot.json` and `alien-orb.dotwork`!
    #[cfg(target_os = "macos")]
    {
        let mut payload = compiled["payload"].clone();
        payload
            .as_object_mut()
            .unwrap()
            .insert("mountedArtifacts".to_string(), compiled["mountedArtifacts"].clone());

        let launch = SurfaceRunnerLaunch {
            session_id: sid,
            target_id: "swiftui".to_string(),
            pc_path: None,
            compiled_payload: payload,
            component: Some("HomeScreen".to_string()),
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
            client_identity: RunnerClientIdentity::default(),
        };
        let prepared = SWIFTUI_RUNNER_BACKEND
            .prepare(&launch)
            .expect("Studio SwiftUI runner with embedded Brushwork + Lottie must compile cleanly");
        assert!(prepared.program.is_file());
        let res_dir = prepared
            .env
            .get("DOTWORK_PREVIEW_RESOURCES_DIR")
            .expect("runner must receive DOTWORK_PREVIEW_RESOURCES_DIR");
        assert!(
            Path::new(res_dir).join("breathing-dot.json").is_file(),
            "baked breathing-dot.json must be materialized in {res_dir}"
        );
        assert!(
            Path::new(res_dir).join("alien-orb.dotwork").is_file(),
            "compiled alien-orb.dotwork must be materialized in {res_dir}"
        );
    }
}

#[test]
fn swiftui_session_mounts_brushwork_portable_gpu_watercolor_marker_and_lottie_together() {
    let lottie_schema = include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
    let wc_schema =
        include_str!("../../../../examples/paperclip/engines/watercolor-sim/schema.json");
    let wc_engine =
        include_str!("../../../../examples/paperclip/engines/watercolor-sim/engine.ts");
    let wc_wash =
        include_str!("../../../../examples/paperclip/engines/watercolor-sim/passes/wash.wgsl");
    let wc_present =
        include_str!("../../../../examples/paperclip/engines/watercolor-sim/passes/present.wgsl");
    let mk_schema = include_str!("../../../../examples/paperclip/engines/marker/schema.json");
    let mk_engine = include_str!("../../../../examples/paperclip/engines/marker/engine.ts");
    let mk_geom = include_str!("../../../../examples/paperclip/engines/marker/geometry.ts");
    let mk_pass = include_str!("../../../../examples/paperclip/engines/marker/passes/marker.wgsl");
    let mk_present =
        include_str!("../../../../examples/paperclip/engines/marker/passes/present.wgsl");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("SwiftUI All Engines E2E".into()),
            engine: Some("swiftui".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");

    // Register Lottie (platform-adapter), Watercolor (portable-gpu), and Marker (portable-gpu)
    store.write_engine_file(&sid, "lottie/schema.json", lottie_schema).unwrap();
    store.write_engine_file(&sid, "watercolor-sim/schema.json", wc_schema).unwrap();
    store.write_engine_file(&sid, "watercolor-sim/engine.ts", wc_engine).unwrap();
    store.write_engine_file(&sid, "watercolor-sim/passes/wash.wgsl", wc_wash).unwrap();
    store.write_engine_file(&sid, "watercolor-sim/passes/present.wgsl", wc_present).unwrap();
    store.write_engine_file(&sid, "marker/schema.json", mk_schema).unwrap();
    store.write_engine_file(&sid, "marker/engine.ts", mk_engine).unwrap();
    store.write_engine_file(&sid, "marker/geometry.ts", mk_geom).unwrap();
    store.write_engine_file(&sid, "marker/passes/marker.wgsl", mk_pass).unwrap();
    store.write_engine_file(&sid, "marker/passes/present.wgsl", mk_present).unwrap();

    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "public token accent = #52ffd8\npublic token ground = #0b1020\npublic token paper = #fbfaf8\n",
            "designer",
        )
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "lottie/pulse.pc",
            r#"target custom/lottie
import "../tokens.pc" as theme

public component PulseBadge {
  render Lottie comp(src: "procedural", width: 96, height: 96, fps: 60, duration: 1.2) {
    Ellipse core(x: 48, y: 48, width: 32, height: 32, fill: var(theme.accent), motion: "pulse")
  }
}
"#,
            "designer",
        )
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "brushwork/orb.pc",
            r#"target dotwork/brushwork
import "../tokens.pc" as theme

public component OrbStage {
  render Book b(ground: var(theme.ground)) {
    Entity orb(shape: "sphere", color: var(theme.accent))
    Scene idle {
      Hold orb(at: 0.5 0.5, size: 0.4)
    }
  }
}
"#,
            "designer",
        )
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "watercolor/lagoon.pc",
            r#"target custom/watercolor
import "../tokens.pc" as theme

public component LagoonWash {
  prop wetness = 0.78
  render Paper sheet(tint: var(theme.paper), wetness: wetness) {
    Wash bloom(color: var(theme.accent), x: 0.45, y: 0.5, radius: 0.25, opacity: 0.5)
    Wind drift(dx: 0.1, dy: -0.04, strength: 0.35)
  }
}
"#,
            "designer",
        )
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "marker/highlight.pc",
            r#"target custom/marker
import "../tokens.pc" as theme

public component AccentHighlight {
  prop progress = 1.0
  render Sheet page(paper: var(theme.paper), progress: progress) {
    Mark underline(variant: "underline", medium: "felt", color: var(theme.accent), x: 0.15, y: 0.45, w: 0.7, h: 0.12)
  }
}
"#,
            "designer",
        )
        .unwrap();

    let write_res = store
        .write_pc_file(
            &sid,
            "gallery.pc",
            r##"target swiftui
import "./tokens.pc" as theme
import "./lottie/pulse.pc" as lottie
import "./brushwork/orb.pc" as brushwork
import "./watercolor/lagoon.pc" as wc
import "./marker/highlight.pc" as mk

public component AllEnginesScreen {
  render VStack {
    style { padding: 16px; gap: 12px }
    lottie.PulseBadge badge(speed: 1.0, playing: true)
    brushwork.OrbStage orb(accentRole: var(theme.accent), groundRole: "#0b1020", scene: "idle", playing: true, storyboard: 0.5)
    wc.LagoonWash wash(accentRole: var(theme.accent), wetness: 0.8)
    mk.AccentHighlight note(progress: 0.85, calm: false)
  }
}
"##,
            "designer",
        )
        .expect("write gallery.pc");

    // 1. SwiftUiMountReactor automatically builds all 4 engine mounts!
    let mut targets_found: Vec<String> = write_res
        .mounted_artifacts_updated
        .values()
        .map(|a| a.target_id.clone())
        .collect();
    targets_found.sort();
    assert!(targets_found.contains(&"custom/lottie".to_string()), "{targets_found:?}");
    assert!(targets_found.contains(&"dotwork/brushwork".to_string()), "{targets_found:?}");
    assert!(targets_found.contains(&"custom/watercolor".to_string()), "{targets_found:?}");
    assert!(targets_found.contains(&"custom/marker".to_string()), "{targets_found:?}");

    // Verify watercolor & marker bundles contain Metal MSL + JSC script + lowered .pc scene nodes!
    for (target_id, expected_file, expected_tag) in [
        ("custom/watercolor", "lagoon.dotwork", "Paper"),
        ("custom/marker", "highlight.dotwork", "Sheet"),
    ] {
        let art = write_res
            .mounted_artifacts_updated
            .values()
            .find(|a| a.target_id == target_id)
            .unwrap_or_else(|| panic!("missing reactor artifact for {target_id}"));
        assert_eq!(art.payload["appleBundle"]["filename"], expected_file);
        assert_eq!(art.payload["appleBundle"]["runtimeClass"], "portable-gpu");
        let b64 = art.payload["appleBundle"]["bundleBase64"]
            .as_str()
            .expect("bundleBase64");
        use base64::Engine as _;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .expect("decode base64");
        let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("parse bundle json");
        assert_eq!(parsed["runtimeClass"], "portable-gpu");
        assert_eq!(parsed["portableGpu"]["scene"]["nodes"][0]["tag"], expected_tag);
        assert!(parsed["portableGpu"]["passes"][0]["metalMsl"]
            .as_str()
            .unwrap_or("")
            .contains("vs_main"));
        assert!(parsed["scripts"][0]["source"]
            .as_str()
            .unwrap_or("")
            .contains("__dotworkGpuEngine"));
    }

    // 2. Verify compile_pc_engine emits Color-token role, playing, storyboard driver, and DotworkLottieView
    let compiled = store
        .compile_pc_engine(&sid, "gallery.pc")
        .expect("compile gallery.pc");
    let inst_swift = compiled["payload"]["instrumentedSwift"].as_str().unwrap_or("");
    assert!(inst_swift.contains("DotworkLottieView(name: \"pulse\""), "{inst_swift}");
    assert!(inst_swift.contains("DotworkView(\"orb\")"), "{inst_swift}");
    assert!(inst_swift.contains(".playing(true)"), "{inst_swift}");
    assert!(inst_swift.contains(".driver(\"storyboard\", 0.5)"), "{inst_swift}");
    assert!(inst_swift.contains("DotworkView(\"lagoon\")"), "{inst_swift}");
    assert!(inst_swift.contains("DotworkView(\"highlight\")"), "{inst_swift}");

    // 3. On macOS, verify the Studio live-stream runner compiles with swiftc AND materializes ALL 4 assets!
    #[cfg(target_os = "macos")]
    {
        let mut payload = compiled["payload"].clone();
        payload
            .as_object_mut()
            .unwrap()
            .insert("mountedArtifacts".to_string(), compiled["mountedArtifacts"].clone());
        let launch = SurfaceRunnerLaunch {
            session_id: sid,
            target_id: "swiftui".to_string(),
            pc_path: None,
            compiled_payload: payload,
            component: Some("AllEnginesScreen".to_string()),
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
            client_identity: RunnerClientIdentity::default(),
        };
        let prepared = SWIFTUI_RUNNER_BACKEND
            .prepare(&launch)
            .expect("Studio SwiftUI runner with ALL 4 engine classes must compile cleanly via swiftc");
        let res_dir = prepared
            .env
            .get("DOTWORK_PREVIEW_RESOURCES_DIR")
            .expect("DOTWORK_PREVIEW_RESOURCES_DIR");
        for expected in [
            "pulse.json",
            "orb.dotwork",
            "lagoon.dotwork",
            "highlight.dotwork",
        ] {
            assert!(
                Path::new(res_dir).join(expected).is_file(),
                "expected materialized resource {expected} in {res_dir}"
            );
        }
    }
}

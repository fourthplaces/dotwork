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

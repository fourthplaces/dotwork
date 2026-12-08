//! `dotwork-wasm`: the `runtime_wasm` package libs/render-host loads, built by
//! `scripts/build-rust-wasm.sh` with wasm-pack (`--target web`) into
//! `libs/render-host/wasm/pkg-studio` (default features) and `libs/render-host/wasm/pkg-reader`
//! (`--no-default-features`).
//!
//! Both packages export the reader: [`WasmRenderPlayer`] and `seedToVec4`,
//! `upgradeLegacyModuleJson`, `upgradeProjectJson` and `evaluateProjectTimelineJson`, over
//! dotwork-schema and dotwork-eval alone (see [`reader`] for the wire it keeps). The `studio`
//! feature adds `WasmRenderStudio` and `WasmStudioProject` (the `studio` and `project` modules),
//! which evaluate live frames through the reader's shared functions so a studio frame and a
//! player tick of the same document at the same clock are the same JSON.
//!
//! Every function here only forwards to the crate that owns the behaviour. Each JS export has a
//! plain-Rust twin (`Result<String, String>`) that native tests call: wasm-bindgen's `JsError` can
//! only be made inside a wasm runtime.

mod artwork;
#[cfg(feature = "reader")]
mod reader;

// wasm-bindgen's generated glue is unsafe code (see Cargo.toml's lints).
// Each module carries its own `#![allow(unsafe_code)]` for the bindgen expansion.
#[cfg(feature = "studio")]
mod project;
#[cfg(feature = "studio")]
mod studio;

#[cfg(feature = "reader")]
pub use exports::{
    wasm_evaluate_project_timeline, wasm_seed_to_vec4, wasm_upgrade_legacy_module, wasm_upgrade_project,
};
#[cfg(feature = "studio")]
pub use project::WasmStudioProject;
pub use artwork::WasmDotworkPlayer;
#[cfg(feature = "reader")]
pub use reader::WasmRenderPlayer;
#[cfg(feature = "studio")]
pub use studio::WasmRenderStudio;

use wasm_bindgen::JsError;

/// A refusal as the JS exception wasm-bindgen throws (`Error` with this message).
pub(crate) fn js_error(message: String) -> JsError {
    JsError::new(&message)
}

/// `seedToVec4`: four floats in 0-1 from a seed string.
#[cfg(feature = "reader")]
pub fn seed_to_vec4(seed: &str) -> [f32; 4] {
    dotwork_runtime::eval::seed_to_vec4(seed)
}

/// `upgradeLegacyModuleJson`: a Dotwork `look.json` or `render-module/v1` as `render-module/v2`.
#[cfg(feature = "reader")]
pub fn upgrade_legacy_module_json(raw: &str) -> Result<String, String> {
    dotwork_runtime::schema::upgrade_legacy_module_json(raw).map_err(|error| error.to_string())
}

/// `upgradeProjectJson`: a `render-project/v2`, or a `dotwork.board` as one.
#[cfg(feature = "reader")]
pub fn upgrade_project_json(raw: &str) -> Result<String, String> {
    dotwork_runtime::schema::upgrade_project_json(raw).map_err(|error| error.to_string())
}

/// `evaluateProjectTimelineJson`: a project sequence at `t_secs` (`SequenceFrame`). The entries are
/// a JSON array of `SequenceItem`s (with an optional `title` each), or a `ProjectSequence`
/// (`{"items": [...]}`).
#[cfg(feature = "reader")]
pub fn evaluate_project_timeline_json(entries_json: &str, t_secs: f64) -> Result<String, String> {
    let entries: serde_json::Value =
        serde_json::from_str(entries_json).map_err(|e| format!("entries_json isn't JSON: {e}."))?;
    dotwork_runtime::eval::timeline::evaluate_project_timeline_json(&entries, t_secs)
        .map(|frame| frame.to_string())
        .map_err(|e| e.message)
}

/// The command catalog as the web studio lists it (`{"commands": [...]}`).
#[cfg(feature = "studio")]
pub fn catalog_json() -> String {
    let commands: Vec<serde_json::Value> =
        dotwork_studio::catalog::all().iter().map(|spec| spec.to_json()).collect();
    serde_json::json!({ "commands": commands }).to_string()
}

// The free JS exports, named as the original runtime named them. Plain `//` comments only: a doc
// comment would add JSDoc to runtime_wasm.d.ts.
#[cfg(feature = "reader")]
#[allow(unsafe_code)]
mod exports {
    use wasm_bindgen::prelude::*;

    use crate::js_error;

    #[wasm_bindgen(js_name = seedToVec4)]
    pub fn wasm_seed_to_vec4(seed: &str) -> Vec<f32> {
        crate::seed_to_vec4(seed).to_vec()
    }

    #[wasm_bindgen(js_name = upgradeLegacyModuleJson)]
    pub fn wasm_upgrade_legacy_module(raw_json: &str) -> Result<String, JsError> {
        crate::upgrade_legacy_module_json(raw_json).map_err(js_error)
    }

    #[wasm_bindgen(js_name = upgradeProjectJson)]
    pub fn wasm_upgrade_project(raw_json: &str) -> Result<String, JsError> {
        crate::upgrade_project_json(raw_json).map_err(js_error)
    }

    #[wasm_bindgen(js_name = evaluateProjectTimelineJson)]
    pub fn wasm_evaluate_project_timeline(entries_json: &str, t_secs: f64) -> Result<String, JsError> {
        crate::evaluate_project_timeline_json(entries_json, t_secs).map_err(js_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

    #[cfg(feature = "studio")]
    #[test]
    fn the_catalog_lists_dotwork_studio_and_workspace_commands() {
        let catalog: Value = serde_json::from_str(&catalog_json()).unwrap();
        let names: Vec<&str> =
            catalog["commands"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        for name in ["dials.set", "apply_mutations", "workspace.open"] {
            assert!(names.contains(&name), "{name} missing from {names:?}");
        }
    }

    #[test]
    fn seeds_hash_to_four_unit_floats() {
        let v = seed_to_vec4("press1");
        assert!(v.iter().all(|x| (0.0..=1.0).contains(x)));
        assert_eq!(v, seed_to_vec4("press1"));
        assert_eq!(wasm_seed_to_vec4("press1"), v.to_vec(), "the export is the same four floats");
    }

    #[test]
    fn legacy_modules_upgrade_to_render_module_v2() {
        let raw = std::fs::read_to_string(format!("{MODULES}/pop/module.json")).expect("pop module.json");
        let upgraded: Value = serde_json::from_str(&upgrade_legacy_module_json(&raw).expect("upgrade")).unwrap();
        assert_eq!(upgraded["schema"], json!("render-module/v2"));
        assert_eq!(upgraded["id"], json!("pop"));
        assert!(upgrade_legacy_module_json("not json").is_err());
        assert!(upgrade_project_json(r#"{"schema": "something/else"}"#).is_err());
    }

    #[test]
    fn the_timeline_holds_then_transitions_then_ends_on_the_last_canvas() {
        let entries = json!([
            {"canvas_id": "a", "title": "A", "hold_secs": 2, "transition_out": {"duration_secs": 1, "mode": "cross_dissolve", "curve": "linear"}, "parts": []},
            {"canvas_id": "b", "hold_secs": 3, "transition_out": {"duration_secs": 1, "mode": "cut"}, "parts": [{"id": "p", "label": "P", "at_fraction": 0.5}]}
        ])
        .to_string();
        let at = |t: f64| -> Value { serde_json::from_str(&evaluate_project_timeline_json(&entries, t).expect("frame")).unwrap() };
        let hold = at(1.0);
        assert_eq!(hold["active"]["phase"], json!("hold"));
        assert_eq!(hold["active"]["canvas_id"], json!("a"));
        assert_eq!(hold["segments"].as_array().map(Vec::len), Some(2));
        let crossing = at(2.5);
        assert_eq!(crossing["active"]["phase"], json!("transition"));
        assert_eq!((crossing["active"]["from_canvas_id"].clone(), crossing["active"]["to_canvas_id"].clone()), (json!("a"), json!("b")));
        let end = at(100.0);
        assert_eq!(end["t_secs"], end["total_secs"], "time is held to the sequence");
        assert_eq!(end["active"]["canvas_id"], json!("b"));
        // A ProjectSequence reads the same as its items.
        let wrapped = json!({ "items": serde_json::from_str::<Value>(&entries).unwrap() }).to_string();
        assert_eq!(evaluate_project_timeline_json(&wrapped, 1.0).unwrap(), evaluate_project_timeline_json(&entries, 1.0).unwrap());
        assert!(evaluate_project_timeline_json("{", 0.0).is_err());
        assert!(evaluate_project_timeline_json(r#"[{"hold_secs": 1}]"#, 0.0).is_err(), "an item needs a canvas_id");
    }
}

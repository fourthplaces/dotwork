//! `dotwork-wasm`: the Dotwork Web Designer's way into the Rust editor core.
//!
//! Phase 1 (this file) is workspace membership and the plain-Rust, JSON-in/JSON-out functions the
//! `wasm-bindgen` layer will export under the names `libs/render-host` already calls. The bindgen
//! exports, `WasmRenderStudio` / `WasmRenderPlayer` / `WasmStudioProject` and
//! `scripts/build-rust-wasm.sh` are Phase 2 (docs/unified-engine-and-designers-plan.md, section 7).
//! Every function here only forwards to the crate that owns the behaviour.

#![forbid(unsafe_code)]

use serde_json::Value;

/// `seedToVec4`: four floats in 0-1 from a seed string.
pub fn seed_to_vec4(seed: &str) -> [f32; 4] {
    dotwork_eval::seed_to_vec4(seed)
}

/// `upgradeLegacyModuleJson`: a LayerThing `look.json` or `render-module/v1` as `render-module/v2`.
pub fn upgrade_legacy_module_json(raw: &str) -> Result<String, String> {
    dotwork_schema::upgrade_legacy_module_json(raw).map_err(|error| error.to_string())
}

/// `upgradeProjectJson`.
pub fn upgrade_project_json(raw: &str) -> Result<String, String> {
    dotwork_schema::upgrade_project_json(raw).map_err(|error| error.to_string())
}

/// The command catalog as the web studio lists it (`{"commands": [...]}`).
pub fn catalog_json() -> String {
    let commands: Vec<Value> = dotwork_studio::catalog::all().iter().map(|spec| spec.to_json()).collect();
    serde_json::json!({ "commands": commands }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_lists_layerthing_studio_and_workspace_commands() {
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
    }
}

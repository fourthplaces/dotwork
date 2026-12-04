//! `dotwork-ffi`: LayerThing macOS's way into the Rust editor core.
//!
//! Phase 1 (this file) is workspace membership and the safe functions behind the stateless half of
//! `dotwork_ffi.h` (docs/unified-engine-and-designers-plan.md, section 4.3, Crate 7): each takes and
//! returns plain Rust strings, and always answers with JSON, an error included, so the C wrapper
//! only has to copy strings across. The `extern "C"` exports, board and canvas handles, the 60 fps
//! tick and the zero-copy dial packing are Phase 3.

#![forbid(unsafe_code)]

use std::path::Path;

use dotwork_shader::{compile_wgsl, MetalSource, WgslInput};
use serde_json::{json, Value};

/// `dotwork_look_check_json`: what `look.check` answers for a look folder.
pub fn look_check_json(folder: &str) -> String {
    dotwork_schema::look_check(Path::new(folder)).to_string()
}

/// `dotwork_metal_source_build_json`: the Metal source LayerThing compiles for a look's output, or
/// `{"error": {...}}`.
pub fn metal_source_build_json(look_json: &str, output_kind: &str, look_dir: &str, spices_dir: Option<&str>) -> String {
    let look: Value = match serde_json::from_str(look_json) {
        Ok(look) => look,
        Err(error) => return failure("input", format!("look.json isn't JSON: {error}")),
    };
    match MetalSource::build_json(&look, output_kind, Path::new(look_dir), spices_dir.map(Path::new)) {
        Ok(build) => build.to_json().to_string(),
        Err(error) => json!({ "error": error.to_json() }).to_string(),
    }
}

/// `dotwork_wgsl_compile_json`: WGSL compiled and translated to MSL and GLSL ES 300, or
/// `{"error": {...}}`. `libs_json` is a JSON list of spice names (`["lt::noise"]`).
pub fn wgsl_compile_json(wgsl_source: &str, libs_json: &str, look_dir: Option<&str>, spices_dir: Option<&str>) -> String {
    let libs: Vec<String> = match serde_json::from_str(if libs_json.trim().is_empty() { "[]" } else { libs_json }) {
        Ok(libs) => libs,
        Err(error) => return failure("input", format!("libs must be a JSON list of names: {error}")),
    };
    let mut input = WgslInput::new(wgsl_source, "shader.wgsl");
    input.libs = &libs;
    input.module_dir = look_dir.map(Path::new);
    input.spices_dir = spices_dir.map(Path::new);
    match compile_wgsl(&input) {
        Ok(compiled) => compiled.to_json().to_string(),
        Err(error) => json!({ "error": error.to_json() }).to_string(),
    }
}

fn failure(kind: &str, message: String) -> String {
    json!({ "error": { "kind": kind, "message": message } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_answers_with_json() {
        let reply: Value = serde_json::from_str(&metal_source_build_json("{", "metal", "/", None)).unwrap();
        assert_eq!(reply["error"]["kind"], "input");
        let reply: Value = serde_json::from_str(&wgsl_compile_json("fn", "{}", None, None)).unwrap();
        assert_eq!(reply["error"]["kind"], "input");
    }

    #[test]
    fn a_missing_folder_is_a_failed_check_not_a_crash() {
        let reply: Value = serde_json::from_str(&look_check_json("/nonexistent/dotwork/look")).unwrap();
        assert!(reply.is_object());
    }
}

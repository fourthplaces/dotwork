//! Package-skin `.dotwork` bundles for tests/frame_plan.rs and tests/alloc.rs, written by hand in
//! the shape the export pipeline gives them, so these tests don't build the exporter or the shader
//! compiler: the skin's `dotwork.skin/v1` recipe at `skin.recipe` (where the schema and export
//! workers persist it) and, for each compiled `wgsl` pass, the records the export's shader stage
//! writes into the shader's `unknown`:
//! - `pass`: exactly `PassPlan::to_json` (dotwork-export compile.rs): `{id, output: {id, format,
//!   scale, color_space}, feedback}`. Stage, `onResize` and `warmupFrames` stay in the recipe.
//! - `packed_layout`: the std140 `Params` of the pass's params, hidden ones included, in order
//!   (`ParamsLayout::to_json`); here the node's module's reflection, which tests/frame.rs in
//!   dotwork-eval checks member for member against the shipped tide shader.
//! - `frame_layout`: the canonical 48-byte `FrameUniforms` (`FrameLayout::to_json`).
//! - `binding_map`: the frame and params buffers, then a texture and sampler per texture input at
//!   `HostLayout::for_pass`'s slots (the first image at 0, the first mask at 1, other inputs from 2
//!   in input order, then `prev`), with the fields the player reads (`resource`, `slot`, `input`)
//!   and their neighbours; the per-target names (`msl`, `glsl`, `spirv`, ...) are left out.
//!
//! Shader targets are left empty: the frame plan reads only what the shader stage says about
//! filling them.

#![allow(dead_code)]

use std::fs;

use dotwork_runtime::eval::{FrameRecord, Look, ParamsTable};
use serde_json::{json, Value};

pub const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets");

fn read(path: &str) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn manifest(id: &str) -> Value {
    read(&format!("{ASSETS}/modules/{id}/module.json"))
}

/// A module's std140 `Params` layout as the shader stage emits it.
pub fn packed_layout(id: &str) -> Value {
    ParamsTable::reflect(&Look::from_value(&manifest(id)).expect(id)).to_value()
}

/// The canonical 48-byte `FrameUniforms` as the shader stage emits it, with each target's `y_sign`.
pub fn canonical_frame_layout() -> Value {
    let fields: Vec<Value> = FrameRecord::FIELDS
        .iter()
        .map(|(name, offset)| {
            let (ty, size) = match *name {
                "resolution" => ("vec2<f32>", 8),
                "frame_index" | "_pad0" => ("u32", 4),
                _ => ("f32", 4),
            };
            json!({"name": name, "type": ty, "offset": offset, "size": size})
        })
        .collect();
    json!({
        "layout": "canonical",
        "size": 48,
        "fields": fields,
        "y_sign": {"wgsl": -1.0, "metal_msl": -1.0, "glsl_es300": 1.0, "spirv": -1.0}
    })
}

/// The frame and params buffers, then a texture and a sampler for each `(input, role, slot k)`, at
/// `@binding(2 + 2k)` and `@binding(3 + 2k)`. The first image's are `source_tex` / `source_samp`,
/// the first mask's `mask_tex` / `mask_samp`, the rest `<input>_tex` / `<input>_samp`.
pub fn binding_map(textures: &[(&str, &str, u32)]) -> Value {
    let mut out = vec![
        json!({"group": 0, "binding": 0, "name": "frame", "resource": "frame_uniforms", "slot": null, "role": null, "input": null, "declared": true}),
        json!({"group": 0, "binding": 1, "name": "params", "resource": "params", "slot": null, "role": null, "input": null, "declared": true}),
    ];
    for &(input, role, k) in textures {
        let base = match (role, k) {
            ("image", 0) => "source",
            ("mask", 1) => "mask",
            _ => input,
        };
        out.push(json!({"group": 0, "binding": 2 + 2 * k, "name": format!("{base}_tex"), "resource": "texture",
                        "slot": k, "role": role, "input": input, "declared": true}));
        out.push(json!({"group": 0, "binding": 3 + 2 * k, "name": format!("{base}_samp"), "resource": "sampler",
                        "slot": k, "role": role, "input": input, "declared": true}));
    }
    Value::from(out)
}

/// The shader stage's `pass` record: `PassPlan::to_json`.
pub fn pass_record(id: &str, output: &str, format: &str, scale: f64, color_space: &str, feedback: bool) -> Value {
    json!({
        "id": id,
        "output": {"id": output, "format": format, "scale": scale, "color_space": color_space},
        "feedback": feedback
    })
}

// MARK: - Currents, the shipped package skin

/// The shipped Currents package skin's recipe: one `live` `wgsl` pass, `main`.
pub fn currents_recipe() -> Value {
    read(&format!("{ASSETS}/modules/currents-wgsl/skin.json"))
}

/// The Currents package as the export pipeline bakes it: the module the recipe's `main` pass
/// compiles as (`currents-wgsl`, the package's one wgsl module), drawn by node `currents`, with the
/// shader under the module's key.
pub fn currents_bundle() -> Value {
    json!({
        "format": "dotwork.bundle",
        "version": 1,
        "runtimeClass": "sandboxed-gpu",
        "skinHash": "currents-package",
        "skin": {
            "document": {
                "schema": "render-document/v2",
                "id": "currents",
                "nodes": [{"id": "currents", "module": "currents-wgsl", "preset": "cyan-wake"}],
                "edges": [],
                "output": {"node": "currents", "port": "out"}
            },
            "modules": {"currents-wgsl": manifest("currents-wgsl")},
            "slots": [],
            "stages": [],
            "recipe": currents_recipe()
        },
        "baked": {"shaders": {"currents-wgsl": {
            "targets": {}, "entry_points": ["vs_main", "fs_main"],
            "frame_layout": canonical_frame_layout(),
            "packed_layout": packed_layout("currents-wgsl"),
            "binding_map": binding_map(&[]),
            "pass": pass_record("main", "out", "rgba8_unorm", 1.0, "srgb", false)
        }}}
    })
}

// MARK: - Harbor, two live passes

/// A recipe with a prepare pass and two live ones:
/// - `cutout`, a `prepare` ml pass: baked before any frame, never drawn;
/// - `paint`, written first: full size, `rgba8_unorm`, sampling the `photo` slot, the cutout's baked
///   output and `sim`'s field;
/// - `sim`: half scale, `rgba16_float`, with feedback that resamples on a resize and 30 warm-up
///   frames.
///
/// So the drawing order is `sim`, then `paint`.
pub fn harbor_recipe() -> Value {
    json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "harbor",
        "name": "Harbor",
        "slots": [{"id": "photo", "kind": "image"}],
        "passes": [
            {"id": "cutout", "stage": "prepare", "kind": "ml", "op": "foreground-cutout"},
            {"id": "paint", "kind": "wgsl", "entry": "paint.wgsl", "output": {"id": "out", "format": "rgba8_unorm", "scale": 1.0}},
            {"id": "sim", "kind": "wgsl", "entry": "sim.wgsl", "output": {"id": "field", "format": "rgba16_float", "scale": 0.5},
             "feedback": true, "onResize": "resample", "warmupFrames": 30}
        ],
        "edges": [
            {"from": "photo", "to": "cutout.image"},
            {"from": "photo", "to": "paint.image"},
            {"from": "cutout.out", "to": "paint.mask"},
            {"from": "sim.field", "to": "paint.field"}
        ],
        "output": "paint.out"
    })
}

/// Harbor's shaders, under the pass ids (no module is named after a pass or shares its entry, so
/// the shader stage keys each by its pass). `paint`'s inputs: `image` is a slot's image (slot 0),
/// `mask` and `field` are pass outputs, so surfaces (slots 2 and 3); `sim` reads only `prev`.
pub fn harbor_shaders() -> Value {
    json!({
        "sim": {
            "targets": {}, "entry_points": ["vs_main", "fs_main"],
            "frame_layout": canonical_frame_layout(),
            "packed_layout": packed_layout("currents-wgsl"),
            "binding_map": binding_map(&[("prev", "feedback", 2)]),
            "pass": pass_record("sim", "field", "rgba16_float", 0.5, "linear", true)
        },
        "paint": {
            "targets": {}, "entry_points": ["vs_main", "fs_main"],
            "frame_layout": canonical_frame_layout(),
            "packed_layout": packed_layout("tide-wgsl"),
            "binding_map": binding_map(&[("image", "image", 0), ("mask", "surface", 2), ("field", "surface", 3)]),
            "pass": pass_record("paint", "out", "rgba8_unorm", 1.0, "srgb", false)
        }
    })
}

/// Harbor's document: node `sim` runs currents, node `paint` tide, with cues to tap each, a scene,
/// and a lag-filtered driver on paint's wobble.
pub fn harbor_document() -> Value {
    json!({
        "schema": "render-document/v2",
        "id": "harbor",
        "nodes": [
            {"id": "sim", "module": "currents-wgsl", "preset": "cyan-wake"},
            {"id": "paint", "module": "tide-wgsl", "params": {"bands": 10}}
        ],
        "edges": [{"from": {"node": "sim", "port": "out"}, "to": {"node": "paint", "port": "in"}}],
        "output": {"node": "paint", "port": "out"},
        "interface": {
            "cues": [{"id": "lift", "label": "Lift"}, {"id": "stir", "label": "Stir"}],
            "drivers": [{"id": "progress", "label": "Progress", "kind": "scalar"}]
        },
        "scenes": [{"id": "dusk", "label": "Dusk", "body": {"kind": "overrides",
            "params": {"sim": {"tilt": 70}, "paint": {"top": "#ffd1dc"}}}}],
        "cues": [
            {"id": "lift", "label": "Lift", "action": {"action": "trigger_input", "node": "paint", "input": "tap"}},
            {"id": "stir", "label": "Stir", "action": {"action": "trigger_input", "node": "sim", "input": "tap"}}
        ],
        "drivers": [
            {"id": "wobble-follows-progress", "driver": "progress", "kind": "scalar",
             "target": {"node": "paint", "param": "wobble"}, "input_range": [0, 1], "output_range": [0.2, 0.8],
             "curve": "linear", "filter": {"filter": "lag", "attack_secs": 0.5, "release_secs": 0.25}}
        ]
    })
}

pub fn harbor_bundle() -> Value {
    json!({
        "format": "dotwork.bundle",
        "version": 1,
        "runtimeClass": "sandboxed-gpu",
        "skinHash": "harbor-recipe",
        "skin": {
            "document": harbor_document(),
            "modules": {"currents-wgsl": manifest("currents-wgsl"), "tide-wgsl": manifest("tide-wgsl")},
            "slots": [],
            "stages": [],
            "recipe": harbor_recipe()
        },
        "baked": {"shaders": harbor_shaders()}
    })
}

/// Little-endian floats.
pub fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

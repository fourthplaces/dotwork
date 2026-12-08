//! Uniform packing for the two shader calling conventions.
//!
//! - **FlatDials** (Dotwork Metal, `MetalSource.pack`): one `float4` per dial in spec order;
//!   numbers `(n, 0, 0, 0)`, bools `(1|0, 0, 0, 0)`, colours RGBA, choices `(index, 0, 0, 0)`, seeds
//!   [`seed_to_vec4`]. No dials still makes one zero `float4`, to match `_unused`.
//! - **WGSL `Params`** (write-once WGSL render modules, compiled by naga to MSL and GLSL): params in
//!   manifest order, hidden ones included; numbers, bools and choices are `f32`, colours and seeds
//!   `vec4<f32>`. Before a member that needs 16-byte alignment, `_padN: f32` members (one counter for
//!   the whole struct) fill to a multiple of four floats, and the struct ends on one too. This is the
//!   layout of every bundle in libs/render-host/assets/compiled (checked by tests/pack.rs).
//!
//! The vector types no shipped module uses yet are laid out by WGSL's own rules: `vec2<f32>` (2
//! floats, 8-byte aligned), `vec3<f32>` (3 floats, 16-byte aligned, the next scalar takes its fourth
//! lane), and `camera3d` as `array<vec4<f32>, 2>`: `[yaw_deg, pitch_deg, distance, fov_deg]`,
//! `[target.x, target.y, target.z, 0]`. dotwork-shader must emit the same members.

use serde_json::{json, Map, Value};

pub use crate::eval::dials::seed_to_vec4;
use crate::eval::dials::CAMERA_FIELDS;
use crate::eval::color::HexColor;
use crate::eval::spec::{DialSpec, DialType};
use crate::eval::value::{from_f32, number};

// MARK: - FlatDials

/// `MetalSource.pack`: one `float4` per dial, `values[id] ?? default`.
pub fn pack_lt_dials(values: &Map<String, Value>, specs: &[DialSpec]) -> Vec<[f32; 4]> {
    if specs.is_empty() {
        return vec![[0.0; 4]];
    }
    specs.iter().map(|spec| lt_dial(spec, values.get(&spec.id).unwrap_or(&spec.default))).collect()
}

/// [`pack_lt_dials`] into a caller's buffer with no allocation (a per-frame upload). Writes
/// `max(1, specs.len())` entries, or as many as fit; returns how many it wrote.
pub fn pack_lt_dials_into(values: &Map<String, Value>, specs: &[DialSpec], out: &mut [[f32; 4]]) -> usize {
    if specs.is_empty() {
        if let Some(first) = out.first_mut() {
            *first = [0.0; 4];
            return 1;
        }
        return 0;
    }
    let mut written = 0;
    for (slot, spec) in out.iter_mut().zip(specs) {
        *slot = lt_dial(spec, values.get(&spec.id).unwrap_or(&spec.default));
        written += 1;
    }
    written
}

/// One dial's `float4`.
pub fn lt_dial(spec: &DialSpec, value: &Value) -> [f32; 4] {
    match spec.ty {
        DialType::Number => [number(value).unwrap_or(0.0) as f32, 0.0, 0.0, 0.0],
        DialType::Bool => [if value.as_bool() == Some(true) { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
        DialType::Color => color4(value),
        DialType::Choice => [choice_index(spec, value) as f32, 0.0, 0.0, 0.0],
        DialType::Seed => seed_to_vec4(value.as_str().unwrap_or("")),
        DialType::Vec2 | DialType::Vec3 => {
            let mut out = [0.0; 4];
            let n = if spec.ty == DialType::Vec2 { 2 } else { 3 };
            if let Some(items) = value.as_array() {
                for (lane, item) in out.iter_mut().zip(items.iter().take(n)) {
                    *lane = number(item).unwrap_or(0.0) as f32;
                }
            }
            out
        }
        // One float4 holds the camera's angles, distance and lens; FlatDials has no room for its target.
        DialType::Camera3d => {
            let mut out = [0.0; 8];
            camera8(value, &mut out);
            [out[0], out[1], out[2], out[3]]
        }
    }
}

/// `HexColor.parse(v.string ?? "") ?? (0, 0, 0, 1)` as floats.
fn color4(value: &Value) -> [f32; 4] {
    match value.as_str().and_then(HexColor::parse) {
        Some(c) => [c.r as f32, c.g as f32, c.b as f32, c.a as f32],
        None => [0.0, 0.0, 0.0, 1.0],
    }
}

/// `spec.options?.firstIndex(of: v.string ?? "") ?? 0`.
fn choice_index(spec: &DialSpec, value: &Value) -> usize {
    let s = value.as_str().unwrap_or("");
    spec.options.as_ref().and_then(|o| o.iter().position(|x| x == s)).unwrap_or(0)
}

/// A camera's eight floats: angles, distance, lens, target, 0.
fn camera8(value: &Value, out: &mut [f32; 8]) {
    let Some(o) = value.as_object() else {
        return;
    };
    for (lane, field) in out.iter_mut().zip(CAMERA_FIELDS) {
        *lane = o.get(field).and_then(number).unwrap_or(0.0) as f32;
    }
    if let Some(target) = o.get("target").and_then(Value::as_array) {
        for (lane, item) in out[4..7].iter_mut().zip(target) {
            *lane = number(item).unwrap_or(0.0) as f32;
        }
    }
}

// MARK: - WGSL Params

/// One member of the WGSL `Params` struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutMember {
    /// The param id, or `_padN` for padding.
    pub name: String,
    /// `f32`, `vec2<f32>`, `vec3<f32>`, `vec4<f32>` or `array<vec4<f32>, 2>`.
    pub wgsl_type: &'static str,
    /// Offset in floats.
    pub offset: usize,
    /// Width in floats.
    pub width: usize,
    /// The index of the param in the spec list; `None` for padding.
    pub param: Option<usize>,
}

/// Where one param sits in the packed floats (render-core's `PackedField`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedField {
    pub param: String,
    pub offset: usize,
    pub width: usize,
}

/// The `Params` struct for a list of params.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WgslLayout {
    pub members: Vec<LayoutMember>,
    /// The params alone, in order.
    pub fields: Vec<PackedField>,
    /// Total floats (a multiple of 4: the struct's size in bytes is `4 * floats`).
    pub floats: usize,
}

impl WgslLayout {
    /// The struct's WGSL source, `struct Params { ... }`, with member names as written (naga
    /// renames identifiers ending in a digit when it emits MSL/GLSL; that's its business).
    pub fn wgsl_struct(&self) -> String {
        let mut out = String::from("struct Params {\n");
        for m in &self.members {
            out.push_str("    ");
            out.push_str(&m.name);
            out.push_str(": ");
            out.push_str(m.wgsl_type);
            out.push_str(",\n");
        }
        out.push('}');
        out
    }
}

/// (width, alignment, WGSL type) of a param type.
pub fn wgsl_shape(ty: DialType) -> (usize, usize, &'static str) {
    match ty {
        DialType::Number | DialType::Bool | DialType::Choice => (1, 1, "f32"),
        DialType::Color | DialType::Seed => (4, 4, "vec4<f32>"),
        DialType::Vec2 => (2, 2, "vec2<f32>"),
        DialType::Vec3 => (3, 4, "vec3<f32>"),
        DialType::Camera3d => (8, 4, "array<vec4<f32>, 2>"),
    }
}

/// Padding state while laying out a struct: members so far, the next offset, pads so far.
struct Builder {
    members: Vec<LayoutMember>,
    offset: usize,
    pads: usize,
}

impl Builder {
    fn push_pad(&mut self) {
        self.members.push(LayoutMember {
            name: format!("_pad{}", self.pads),
            wgsl_type: "f32",
            offset: self.offset,
            width: 1,
            param: None,
        });
        self.pads += 1;
        self.offset += 1;
    }

    fn pad_to(&mut self, align: usize) {
        while self.offset % align != 0 {
            self.push_pad();
        }
    }
}

/// The `Params` layout for params in manifest order.
pub fn wgsl_params_layout(specs: &[DialSpec]) -> WgslLayout {
    let mut b = Builder { members: Vec::with_capacity(specs.len() + 4), offset: 0, pads: 0 };
    let mut fields = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let (width, align, wgsl_type) = wgsl_shape(spec.ty);
        b.pad_to(align);
        b.members.push(LayoutMember { name: spec.id.clone(), wgsl_type, offset: b.offset, width, param: Some(index) });
        fields.push(PackedField { param: spec.id.clone(), offset: b.offset, width });
        b.offset += width;
    }
    if b.offset == 0 {
        // A struct needs a member; four pads make one 16-byte row.
        for _ in 0..4 {
            b.push_pad();
        }
    }
    b.pad_to(4);
    WgslLayout { members: b.members, fields, floats: b.offset }
}

/// Packed floats and their layout (render-core's `PackedDials`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PackedDials {
    pub floats: Vec<f32>,
    pub layout: Vec<PackedField>,
}

impl PackedDials {
    pub fn to_value(&self) -> Value {
        json!({
            "floats": self.floats.iter().map(|f| from_f32(*f)).collect::<Vec<Value>>(),
            "layout": self.layout.iter().map(|f| json!({ "param": f.param, "offset": f.offset, "width": f.width })).collect::<Vec<Value>>(),
        })
    }
}

/// The WGSL `Params` uniform for these values (`values[id] ?? default`).
pub fn pack_wgsl_params(values: &Map<String, Value>, specs: &[DialSpec]) -> PackedDials {
    let layout = wgsl_params_layout(specs);
    let mut floats = vec![0.0f32; layout.floats];
    pack_wgsl_params_into(values, specs, &layout, &mut floats);
    PackedDials { floats, layout: layout.fields }
}

/// [`pack_wgsl_params`] into a caller's buffer with a precomputed layout, with no allocation.
/// Padding is left as it is in `out`; lanes past `out`'s end are skipped.
pub fn pack_wgsl_params_into(values: &Map<String, Value>, specs: &[DialSpec], layout: &WgslLayout, out: &mut [f32]) {
    for (index, offset) in layout.members.iter().filter_map(|m| m.param.map(|i| (i, m.offset))) {
        let Some(spec) = specs.get(index) else {
            continue;
        };
        let value = values.get(&spec.id).unwrap_or(&spec.default);
        let mut lanes = [0.0f32; 8];
        let width = wgsl_shape(spec.ty).0;
        if spec.ty == DialType::Camera3d {
            camera8(value, &mut lanes);
        } else {
            // Scalars, colours, seeds and vectors use the FlatDials lanes, cut to their width.
            lanes[..4].copy_from_slice(&lt_dial(spec, value));
        }
        for (i, lane) in lanes.iter().take(width).enumerate() {
            if let Some(slot) = out.get_mut(offset + i) {
                *slot = *lane;
            }
        }
    }
}

/// [`pack_wgsl_params_into`] straight into `vec4<f32>` rows (`layout.floats / 4` of them), the
/// shape a GPU uniform buffer takes, with no allocation. Padding is left as it is in `out`; rows past
/// `out`'s end are skipped.
pub fn pack_wgsl_params_rows_into(values: &Map<String, Value>, specs: &[DialSpec], layout: &WgslLayout, out: &mut [[f32; 4]]) {
    pack_wgsl_params_into(values, specs, layout, out.as_flattened_mut());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specs() -> Vec<DialSpec> {
        vec![
            DialSpec::new("n", DialType::Number, json!(24)),
            DialSpec::new("on", DialType::Bool, json!(true)),
            DialSpec::new("off", DialType::Bool, json!(false)),
            DialSpec::new("ink", DialType::Color, json!("#ff8000")),
            DialSpec::new("glass", DialType::Color, json!("#00000080")),
            DialSpec::new("mode", DialType::Choice, json!("in")).with_options(&["in", "out", "both"]),
            DialSpec::new("seed", DialType::Seed, json!("a1")),
        ]
    }

    /// MetalSourceTests.packsOneFloat4PerDial.
    #[test]
    fn lt_dials_match_metal_source_tests() {
        let specs = specs();
        let defaults = pack_lt_dials(&Map::new(), &specs);
        assert_eq!(defaults.len(), specs.len());
        assert_eq!(defaults[0], [24.0, 0.0, 0.0, 0.0]);
        assert_eq!(defaults[1], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(defaults[2], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(defaults[3], [1.0, 128.0 / 255.0, 0.0, 1.0]);
        assert_eq!(defaults[4], [0.0, 0.0, 0.0, 128.0 / 255.0]);
        assert_eq!(defaults[5], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(defaults[6], seed_to_vec4("a1"));

        let set = json!({"n": 2.5, "on": false, "ink": "#0000ff", "mode": "both", "seed": "riso"});
        let set = pack_lt_dials(set.as_object().unwrap(), &specs);
        assert_eq!(set[0], [2.5, 0.0, 0.0, 0.0]);
        assert_eq!(set[1], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(set[3], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(set[5], [2.0, 0.0, 0.0, 0.0]);
        assert_eq!(set[6], seed_to_vec4("riso"));

        assert_eq!(pack_lt_dials(&Map::new(), &[]), vec![[0.0; 4]]);
        let mut buffer = [[9.0f32; 4]; 7];
        assert_eq!(pack_lt_dials_into(&Map::new(), &specs, &mut buffer), 7);
        assert_eq!(buffer.to_vec(), defaults);
    }

    #[test]
    fn wgsl_layout_pads_before_vec4_and_at_the_end() {
        // tide-wgsl: top, bottom, shape, bands, wobble, grain, seed, phase, lift, tilt, _pad0.
        let specs: Vec<DialSpec> = [
            ("top", DialType::Color),
            ("bottom", DialType::Color),
            ("shape", DialType::Choice),
            ("bands", DialType::Number),
            ("wobble", DialType::Number),
            ("grain", DialType::Bool),
            ("seed", DialType::Seed),
            ("phase", DialType::Number),
            ("lift", DialType::Number),
            ("tilt", DialType::Number),
        ]
        .into_iter()
        .map(|(id, t)| DialSpec::new(id, t, json!(0)))
        .collect();
        let layout = wgsl_params_layout(&specs);
        let names: Vec<&str> = layout.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["top", "bottom", "shape", "bands", "wobble", "grain", "seed", "phase", "lift", "tilt", "_pad0"]);
        assert_eq!(layout.floats, 20);
        assert_eq!(layout.fields[6], PackedField { param: "seed".into(), offset: 12, width: 4 });

        // Scalars before a vec4 that don't fill a row get padding first.
        let specs = vec![
            DialSpec::new("a", DialType::Number, json!(0)),
            DialSpec::new("c", DialType::Color, json!("#000000")),
            DialSpec::new("v", DialType::Vec2, json!([0, 0])),
            DialSpec::new("b", DialType::Number, json!(0)),
            DialSpec::new("w", DialType::Vec2, json!([0, 0])),
            DialSpec::new("p", DialType::Vec3, json!([0, 0, 0])),
            DialSpec::new("q", DialType::Number, json!(0)),
        ];
        let layout = wgsl_params_layout(&specs);
        let shape: Vec<(&str, usize)> = layout.members.iter().map(|m| (m.name.as_str(), m.offset)).collect();
        assert_eq!(
            shape,
            [
                ("a", 0),
                ("_pad0", 1),
                ("_pad1", 2),
                ("_pad2", 3),
                ("c", 4),
                ("v", 8),
                ("b", 10),
                ("_pad3", 11),
                ("w", 12),
                ("_pad4", 14),
                ("_pad5", 15),
                ("p", 16),
                ("q", 19)
            ]
        );
        assert_eq!(layout.floats, 20);
    }

    #[test]
    fn wgsl_packs_values_at_their_offsets() {
        let specs = vec![
            DialSpec::new("a", DialType::Number, json!(0.5)),
            DialSpec::new("c", DialType::Color, json!("#ff0000")),
            DialSpec::new("cam", DialType::Camera3d, json!({"yaw_deg": 30, "pitch_deg": -10, "distance": 4, "fov_deg": 45, "target": [1, 2, 3]})),
        ];
        let packed = pack_wgsl_params(&Map::new(), &specs);
        assert_eq!(packed.floats.len(), 16);
        assert_eq!(packed.floats[0], 0.5);
        assert_eq!(&packed.floats[4..8], &[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(&packed.floats[8..16], &[30.0, -10.0, 4.0, 45.0, 1.0, 2.0, 3.0, 0.0]);
        assert_eq!(packed.layout.len(), 3);
        let value = packed.to_value();
        assert_eq!(value["layout"][1], json!({"param": "c", "offset": 4, "width": 4}));
        assert_eq!(pack_wgsl_params(&Map::new(), &[]).floats, vec![0.0; 4]);

        // The same floats as vec4 rows.
        let layout = wgsl_params_layout(&specs);
        let mut rows = [[0.0f32; 4]; 4];
        pack_wgsl_params_rows_into(&Map::new(), &specs, &layout, &mut rows);
        assert_eq!(rows.as_flattened(), packed.floats.as_slice());
        assert_eq!(rows[2], [30.0, -10.0, 4.0, 45.0]);
    }
}

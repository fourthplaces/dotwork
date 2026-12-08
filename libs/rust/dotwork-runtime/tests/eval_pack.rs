//! WGSL `Params` packing against the bundles naga compiled for the shipped render modules
//! (libs/render-host/assets/compiled/<id>/shader.wgsl): the struct this crate lays out for a
//! module's params must be the struct the shader was compiled with, member for member, so the
//! packed floats land where the shader reads them.

use std::fs;

use dotwork_runtime::eval::{
    pack_lt_dials, pack_wgsl_params, pack_wgsl_params_into, seed_to_vec4, wgsl_params_layout, HexColor, Look,
};
use serde_json::{json, Map, Value};

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");
const COMPILED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/compiled");

/// Every module with a compiled bundle.
const BUNDLES: [&str; 6] = ["currents-wgsl", "omono-icon-wgsl", "riso-print", "screen-wgsl", "specks-wgsl", "tide-wgsl"];

fn module(id: &str) -> Look {
    let path = format!("{MODULES}/{id}/module.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    Look::from_value(&value).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The members of `struct Params` in a compiled shader, as `(name, type)`. naga writes an
/// identifier that ends in a digit with a trailing `_` (`ink1` as `ink1_`, `_pad0` as `_pad0_`);
/// that is taken off to compare with the names as authored.
fn compiled_params(id: &str) -> Vec<(String, String)> {
    let path = format!("{COMPILED}/{id}/shader.wgsl");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let open = "struct Params {";
    let start = text.find(open).unwrap_or_else(|| panic!("{path}: no struct Params")) + open.len();
    let body = &text[start..];
    let end = body.find('}').unwrap_or_else(|| panic!("{path}: struct Params never closes"));
    body[..end]
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let member = line.strip_suffix(',').unwrap_or(line);
            let (name, ty) = member.split_once(':').unwrap_or_else(|| panic!("{path}: member {line:?}"));
            let name = name.trim();
            let name = match name.strip_suffix('_') {
                Some(stem) if stem.ends_with(|c: char| c.is_ascii_digit()) => stem,
                _ => name,
            };
            (name.to_owned(), ty.trim().to_owned())
        })
        .collect()
}

#[test]
fn layouts_match_every_compiled_bundle() {
    for id in BUNDLES {
        let look = module(id);
        let layout = wgsl_params_layout(&look.dials);
        let ours: Vec<(String, String)> =
            layout.members.iter().map(|m| (m.name.clone(), m.wgsl_type.to_owned())).collect();
        let compiled = compiled_params(id);
        assert!(!compiled.is_empty(), "{id}: an empty Params struct");
        assert_eq!(ours, compiled, "{id}: Params members");

        let mut offset = 0;
        for member in &layout.members {
            assert_eq!(member.offset, offset, "{id}: {} sits right after the member before it", member.name);
            offset += member.width;
        }
        assert_eq!(offset, layout.floats, "{id}: the struct's size");
        assert_eq!(layout.floats % 4, 0, "{id}: the struct ends on a 16-byte row");
        assert_eq!(layout.fields.len(), look.dials.len(), "{id}: every param, hidden ones too, has a field");
        for (field, spec) in layout.fields.iter().zip(&look.dials) {
            assert_eq!(field.param, spec.id);
        }
        let packed = pack_wgsl_params(&Map::new(), &look.dials);
        assert_eq!(packed.floats.len(), layout.floats, "{id}: packed size");
        assert_eq!(packed.layout, layout.fields, "{id}: packed layout");
    }
}

#[test]
fn tide_defaults_land_where_the_shader_reads_them() {
    let look = module("tide-wgsl");
    let packed = pack_wgsl_params(&Map::new(), &look.dials);
    let fields: Vec<(&str, usize, usize)> =
        packed.layout.iter().map(|f| (f.param.as_str(), f.offset, f.width)).collect();
    assert_eq!(
        fields,
        vec![
            ("top", 0, 4),
            ("bottom", 4, 4),
            ("shape", 8, 1),
            ("bands", 9, 1),
            ("wobble", 10, 1),
            ("grain", 11, 1),
            ("seed", 12, 4),
            ("phase", 16, 1),
            ("lift", 17, 1),
            ("tilt", 18, 1),
        ]
    );
    assert_eq!(packed.floats.len(), 20);
    let top = HexColor::parse("#f7c873").expect("colour");
    assert_eq!(&packed.floats[0..4], &[top.r as f32, top.g as f32, top.b as f32, 1.0f32]);
    assert_eq!(packed.floats[8], 0.0, "shape: bands is option 0");
    assert_eq!(packed.floats[9], 9.0);
    assert_eq!(packed.floats[10], 0.35f32);
    assert_eq!(packed.floats[11], 1.0, "grain: true");
    assert_eq!(&packed.floats[12..16], &seed_to_vec4("a1"));
    assert_eq!(&packed.floats[16..20], &[0.0f32; 4]);

    let values = json!({"shape": "rings", "bands": 12, "grain": false, "bottom": "#0b3d2e80"});
    let values = values.as_object().expect("values");
    let again = pack_wgsl_params(values, &look.dials);
    assert_eq!(again.floats[8], 1.0, "shape: rings is option 1");
    assert_eq!(again.floats[9], 12.0);
    assert_eq!(again.floats[11], 0.0);
    assert_eq!(again.floats[7], (128.0 / 255.0) as f32, "alpha from #rrggbbaa");

    // Into a caller's buffer: the same params, padding left as it was.
    let layout = wgsl_params_layout(&look.dials);
    let mut buffer = vec![-1.0f32; layout.floats];
    pack_wgsl_params_into(values, &look.dials, &layout, &mut buffer);
    assert_eq!(&buffer[..19], &again.floats[..19]);
    assert_eq!(buffer[19], -1.0, "_pad0 is untouched");

    // FlatDials: one float4 per param, in manifest order.
    let lt = pack_lt_dials(values, &look.dials);
    assert_eq!(lt.len(), look.dials.len());
    assert_eq!(lt[2], [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(lt[3], [12.0, 0.0, 0.0, 0.0]);
    assert_eq!(lt[6], seed_to_vec4("a1"));
}

#[test]
fn packed_dials_write_render_core_json() {
    let look = module("screen-wgsl");
    let packed = pack_wgsl_params(&Map::new(), &look.dials);
    let wire = packed.to_value();
    let floats = wire["floats"].as_array().expect("floats");
    assert_eq!(floats.len(), packed.floats.len());
    for (w, f) in floats.iter().zip(&packed.floats) {
        assert_eq!(w.as_f64(), Some(f64::from(*f)), "every f32 is written exactly");
    }
    let layout = wire["layout"].as_array().expect("layout");
    assert_eq!(layout.len(), look.dials.len());
    assert_eq!(layout[0], json!({"param": "ink1", "offset": 0, "width": 4}));
}

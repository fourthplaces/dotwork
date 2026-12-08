//! Canonical 48-byte `FrameUniforms` (with `y_sign`) and deterministic std140/Metal
//! `ParamsLayout` + zero-copy byte packer.

use serde_json::Value;
use std::collections::BTreeMap;

use crate::core::dials::{clamp_number, hex_to_rgba, seed_floats};
use crate::core::skin::{Param, ParamType};

pub const FRAME_UNIFORMS_BYTES: usize = 48;

/// Standard `FrameUniforms` shared identically across WGSL, Metal MSL, GLSL ES 3.00, and SPIR-V.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameUniforms {
    pub resolution: [f32; 2],
    pub backing_scale: f32,
    pub mm_per_px: f32,

    pub ambient_secs: f32,
    pub cue_secs: f32,
    pub transition_secs: f32,
    pub calm: f32,

    pub aspect: f32,
    /// `+1.0` on WebGL2 / GLES3 (Y-up); `-1.0` on Metal / WebGPU / Vulkan (Y-down).
    pub y_sign: f32,
    pub frame_index: u32,
    pub _pad0: u32,
}

impl FrameUniforms {
    pub fn to_le_bytes(&self) -> [u8; FRAME_UNIFORMS_BYTES] {
        let mut out = [0u8; FRAME_UNIFORMS_BYTES];
        let words: [[u8; 4]; 12] = [
            self.resolution[0].to_le_bytes(),
            self.resolution[1].to_le_bytes(),
            self.backing_scale.to_le_bytes(),
            self.mm_per_px.to_le_bytes(),
            self.ambient_secs.to_le_bytes(),
            self.cue_secs.to_le_bytes(),
            self.transition_secs.to_le_bytes(),
            self.calm.to_le_bytes(),
            self.aspect.to_le_bytes(),
            self.y_sign.to_le_bytes(),
            self.frame_index.to_le_bytes(),
            self._pad0.to_le_bytes(),
        ];
        for (i, w) in words.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(w);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackedFieldKind {
    F32,
    Vec2F32,
    Vec4F32,
}

impl PackedFieldKind {
    /// The lane a param of this type packs into: `number`, `bool` and `choice` an `f32`, `vec2` a
    /// `vec2<f32>`, `color` and `seed` a `vec4<f32>`.
    pub const fn for_param_type(param_type: ParamType) -> PackedFieldKind {
        match param_type {
            ParamType::Number | ParamType::Bool | ParamType::Choice => PackedFieldKind::F32,
            ParamType::Vec2 => PackedFieldKind::Vec2F32,
            ParamType::Color | ParamType::Seed => PackedFieldKind::Vec4F32,
        }
    }

    /// Bytes the field takes (std140, and WGSL's uniform layout).
    pub const fn size(self) -> usize {
        match self {
            PackedFieldKind::F32 => 4,
            PackedFieldKind::Vec2F32 => 8,
            PackedFieldKind::Vec4F32 => 16,
        }
    }

    /// The byte alignment of the field's offset (std140, and WGSL's uniform layout).
    pub const fn align(self) -> usize {
        match self {
            PackedFieldKind::F32 => 4,
            PackedFieldKind::Vec2F32 => 8,
            PackedFieldKind::Vec4F32 => 16,
        }
    }
}

/// What a `Params` buffer's size rounds up to, and the size of one with no fields (a uniform block
/// is never empty).
pub const PARAMS_ALIGN: usize = 16;

/// `offset` rounded up to `align`, a power of two.
pub const fn align_up(offset: usize, align: usize) -> usize {
    (offset + align - 1) & !(align - 1)
}

/// Bytes of a `Params` buffer whose last field ends at `end`: `end` rounded up to [`PARAMS_ALIGN`],
/// and [`PARAMS_ALIGN`] when it has no fields.
pub const fn params_byte_size(end: usize) -> usize {
    align_up(if end < PARAMS_ALIGN { PARAMS_ALIGN } else { end }, PARAMS_ALIGN)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedField {
    pub param_id: String,
    pub byte_offset: usize,
    pub kind: PackedFieldKind,
}

/// Compiler-generated std140/Metal-aligned `Params` buffer layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamsLayout {
    pub fields: Vec<PackedField>,
    pub byte_size: usize,
}

impl ParamsLayout {
    /// Generates a deterministic std140/Metal-compatible uniform buffer layout from `&[Param]`.
    pub fn from_params(params: &[Param]) -> Self {
        let mut fields = Vec::with_capacity(params.len());
        let mut offset = 0usize;

        for p in params {
            let kind = PackedFieldKind::for_param_type(p.param_type);
            offset = align_up(offset, kind.align());
            fields.push(PackedField {
                param_id: p.id.clone(),
                byte_offset: offset,
                kind,
            });
            offset += kind.size();
        }
        let byte_size = params_byte_size(offset);
        Self { fields, byte_size }
    }

    /// Generates WGSL `struct Params { ... };` matching this exact byte layout.
    pub fn wgsl_struct(&self) -> String {
        let mut out = String::from("struct Params {\n");
        let mut cursor = 0usize;
        let mut pad_idx = 0usize;

        for f in &self.fields {
            while cursor < f.byte_offset {
                out.push_str(&format!("  _pad{pad_idx}: f32,\n"));
                pad_idx += 1;
                cursor += 4;
            }
            let ty = match f.kind {
                PackedFieldKind::F32 => "f32",
                PackedFieldKind::Vec2F32 => "vec2<f32>",
                PackedFieldKind::Vec4F32 => "vec4<f32>",
            };
            out.push_str(&format!("  {}: {},\n", sanitize_ident(&f.param_id), ty));
            cursor += f.kind.size();
        }
        while cursor < self.byte_size {
            out.push_str(&format!("  _pad{pad_idx}: f32,\n"));
            pad_idx += 1;
            cursor += 4;
        }
        out.push_str("};\n");
        out
    }

    /// Zero-allocation pack directly into a caller-owned byte buffer (e.g. `MTLBuffer.contents()`).
    ///
    /// Each field takes the param with its id from `params`, in any order (the last one when an id
    /// repeats); a field with no param stays zero, and bytes of `out` past
    /// [`ParamsLayout::byte_size`] are left as they were.
    ///
    /// `None`, before a byte of `out` is written, when:
    /// - `out` is shorter than `byte_size`;
    /// - a field doesn't fit inside `byte_size` (its offset plus its kind's width), with or without a
    ///   param to fill it;
    /// - a field's param has a type that packs as another [`PackedFieldKind`] than the field's.
    ///
    /// Nothing is allocated: each field's param is found by a scan from the end of `params`. (Taking
    /// `params[i]` for field `i` would skip the scan in manifest order, but it would pack an earlier
    /// copy of a repeated id, and telling whether an id repeats costs the same scan.)
    pub fn pack_into(
        &self,
        params: &[Param],
        values: &BTreeMap<String, Value>,
        out: &mut [u8],
    ) -> Option<usize> {
        if out.len() < self.byte_size {
            return None;
        }
        // Every field fits and matches its param's type, so each write below stays inside
        // `out[..byte_size]` and nothing is written for a layout that doesn't fit its params.
        for f in &self.fields {
            let end = f.byte_offset.checked_add(f.kind.size())?;
            if end > self.byte_size {
                return None;
            }
            let mismatched = find_param(params, &f.param_id)
                .is_some_and(|spec| PackedFieldKind::for_param_type(spec.param_type) != f.kind);
            if mismatched {
                return None;
            }
        }
        out[..self.byte_size].fill(0);

        for f in &self.fields {
            let Some(spec) = find_param(params, &f.param_id) else {
                continue;
            };
            let val = values.get(&spec.id).unwrap_or(&spec.default);
            let at = f.byte_offset;
            match spec.param_type {
                ParamType::Number => {
                    let n = val
                        .as_f64()
                        .or_else(|| spec.default.as_f64())
                        .unwrap_or(0.0);
                    let clamped =
                        clamp_number(n, spec.min, spec.max, spec.step, spec.wrap) as f32;
                    out[at..at + 4].copy_from_slice(&clamped.to_le_bytes());
                }
                ParamType::Bool => {
                    let b = if val.as_bool().unwrap_or(false) {
                        1.0f32
                    } else {
                        0.0f32
                    };
                    out[at..at + 4].copy_from_slice(&b.to_le_bytes());
                }
                ParamType::Choice => {
                    let idx = val
                        .as_str()
                        .and_then(|s| spec.options.as_ref()?.iter().position(|o| o == s))
                        .unwrap_or(0) as f32;
                    out[at..at + 4].copy_from_slice(&idx.to_le_bytes());
                }
                ParamType::Vec2 => {
                    if let Some(arr) = val.as_array().filter(|a| a.len() == 2) {
                        let x = arr[0].as_f64().unwrap_or(0.0) as f32;
                        let y = arr[1].as_f64().unwrap_or(0.0) as f32;
                        out[at..at + 4].copy_from_slice(&x.to_le_bytes());
                        out[at + 4..at + 8].copy_from_slice(&y.to_le_bytes());
                    }
                }
                ParamType::Color => {
                    let rgba = val
                        .as_str()
                        .and_then(hex_to_rgba)
                        .or_else(|| spec.default.as_str().and_then(hex_to_rgba))
                        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    for (i, c) in rgba.iter().enumerate() {
                        out[at + i * 4..at + (i + 1) * 4].copy_from_slice(&c.to_le_bytes());
                    }
                }
                ParamType::Seed => {
                    let s = val
                        .as_str()
                        .or_else(|| spec.default.as_str())
                        .unwrap_or("");
                    let lanes = seed_floats(s);
                    for (i, c) in lanes.iter().enumerate() {
                        out[at + i * 4..at + (i + 1) * 4].copy_from_slice(&c.to_le_bytes());
                    }
                }
            }
        }
        Some(self.byte_size)
    }
}

/// The last param with `id`.
fn find_param<'a>(params: &'a [Param], id: &str) -> Option<&'a Param> {
    params.iter().rev().find(|p| p.id == id)
}

fn sanitize_ident(id: &str) -> String {
    let mut s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        s.insert(0, '_');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::skin::ParamCost;
    use serde_json::json;

    #[test]
    fn frame_uniforms_is_exact_48_bytes() {
        assert_eq!(std::mem::size_of::<FrameUniforms>(), FRAME_UNIFORMS_BYTES);
        let fu = FrameUniforms {
            resolution: [1080.0, 1080.0],
            backing_scale: 2.0,
            mm_per_px: 0.25,
            ambient_secs: 1.5,
            cue_secs: 0.25,
            transition_secs: 0.0,
            calm: 0.0,
            aspect: 1.0,
            y_sign: -1.0,
            frame_index: 42,
            _pad0: 0,
        };
        let bytes = fu.to_le_bytes();
        assert_eq!(bytes.len(), 48);
        assert_eq!(f32::from_le_bytes(bytes[36..40].try_into().unwrap()), -1.0);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 42);
    }

    #[test]
    fn params_layout_aligns_vec4_to_16_bytes_and_packs_cleanly() {
        let params = vec![
            Param {
                id: "wake".into(),
                label: None,
                group: None,
                param_type: ParamType::Number,
                min: Some(0.0),
                max: Some(1.0),
                step: Some(0.01),
                wrap: None,
                unit: None,
                options: None,
                default: serde_json::json!(0.18),
                sweet: None,
                role: None,
                cost: ParamCost::Live,
                hidden: false,
                public: true,
                extra: Default::default(),
            },
            Param {
                id: "ink".into(),
                label: None,
                group: None,
                param_type: ParamType::Color,
                min: None,
                max: None,
                step: None,
                wrap: None,
                unit: None,
                options: None,
                default: serde_json::json!("#ff8000"),
                sweet: None,
                role: Some("ink".into()),
                cost: ParamCost::Live,
                hidden: false,
                public: true,
                extra: Default::default(),
            },
        ];
        let layout = ParamsLayout::from_params(&params);
        assert_eq!(layout.fields[0].byte_offset, 0);
        assert_eq!(layout.fields[1].byte_offset, 16); // aligned to 16 bytes for vec4
        assert_eq!(layout.byte_size, 32);

        let wgsl = layout.wgsl_struct();
        assert!(wgsl.contains("wake: f32,"));
        assert!(wgsl.contains("_pad0: f32,"));
        assert!(wgsl.contains("ink: vec4<f32>,"));

        let mut buf = vec![0u8; layout.byte_size];
        let written = layout.pack_into(&params, &BTreeMap::new(), &mut buf).unwrap();
        assert_eq!(written, 32);
        let wake = f32::from_le_bytes(buf[0..4].try_into().unwrap());
        let r = f32::from_le_bytes(buf[16..20].try_into().unwrap());
        let g = f32::from_le_bytes(buf[20..24].try_into().unwrap());
        assert!((wake - 0.18).abs() < 1e-6);
        assert!((r - 1.0).abs() < 1e-6);
        assert!((g - (128.0 / 255.0)).abs() < 1e-5);
    }

    /// A param with only its id, type and default.
    fn param(id: &str, param_type: ParamType, default: Value) -> Param {
        Param {
            id: id.into(),
            label: None,
            group: None,
            param_type,
            min: None,
            max: None,
            step: None,
            wrap: None,
            unit: None,
            options: None,
            default,
            sweet: None,
            role: None,
            cost: ParamCost::Live,
            hidden: false,
            public: true,
            extra: Default::default(),
        }
    }

    /// One param of each type, in an order that pads before the vec2 and the second vec4.
    fn mixed() -> Vec<Param> {
        let mut size = param("size", ParamType::Number, json!(0.5));
        size.min = Some(0.0);
        size.max = Some(1.0);
        size.step = Some(0.01);
        let mut mode = param("mode", ParamType::Choice, json!("soft"));
        mode.options = Some(vec!["hard".into(), "soft".into(), "wild".into()]);
        vec![
            size,
            param("at", ParamType::Vec2, json!([0.25, 0.75])),
            param("ink", ParamType::Color, json!("#ff8000")),
            param("on", ParamType::Bool, json!(true)),
            param("seed", ParamType::Seed, json!("currents")),
            mode,
        ]
    }

    fn lane(buf: &[u8], at: usize) -> f32 {
        f32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
    }

    fn lanes(buf: &[u8], at: usize) -> [f32; 4] {
        [lane(buf, at), lane(buf, at + 4), lane(buf, at + 8), lane(buf, at + 12)]
    }

    fn values(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
        pairs.iter().map(|(id, value)| (id.to_string(), value.clone())).collect()
    }

    #[test]
    fn params_layout_places_each_lane_at_its_std140_offset() {
        let empty = ParamsLayout::from_params(&[]);
        assert!(empty.fields.is_empty());
        assert_eq!(empty.byte_size, PARAMS_ALIGN, "an empty Params is one 16-byte row");
        assert_eq!(params_byte_size(0), 16);
        assert_eq!(params_byte_size(4), 16);
        assert_eq!(params_byte_size(17), 32);

        let layout = ParamsLayout::from_params(&mixed());
        let placed: Vec<(&str, usize, PackedFieldKind)> =
            layout.fields.iter().map(|f| (f.param_id.as_str(), f.byte_offset, f.kind)).collect();
        assert_eq!(
            placed,
            [
                ("size", 0, PackedFieldKind::F32),
                ("at", 8, PackedFieldKind::Vec2F32),
                ("ink", 16, PackedFieldKind::Vec4F32),
                ("on", 32, PackedFieldKind::F32),
                ("seed", 48, PackedFieldKind::Vec4F32),
                ("mode", 64, PackedFieldKind::F32),
            ]
        );
        assert_eq!(layout.byte_size, 80);
    }

    #[test]
    fn pack_into_finds_params_by_id_in_any_order() {
        let params = mixed();
        let layout = ParamsLayout::from_params(&params);
        let set = values(&[
            ("size", json!(0.734)),
            ("ink", json!("#00ff00")),
            ("mode", json!("wild")),
        ]);
        let mut packed = vec![0xAAu8; layout.byte_size];
        assert_eq!(layout.pack_into(&params, &set, &mut packed), Some(80));
        assert_eq!(lane(&packed, 0), 0.73_f64 as f32, "on its step");
        assert_eq!([lane(&packed, 8), lane(&packed, 12)], [0.25, 0.75]);
        assert_eq!(lanes(&packed, 16), [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(lane(&packed, 32), 1.0);
        assert_eq!(lanes(&packed, 48), crate::core::dials::seed_floats("currents"));
        assert_eq!(lane(&packed, 64), 2.0);
        for pad in [4..8, 36..48, 68..80] {
            assert!(packed[pad.clone()].iter().all(|&b| b == 0), "padding {pad:?} is zeroed");
        }

        let mut reordered = params.clone();
        reordered.reverse();
        reordered.swap(1, 4);
        let mut again = vec![0x55u8; layout.byte_size];
        assert_eq!(layout.pack_into(&reordered, &set, &mut again), Some(80));
        assert_eq!(again, packed);
    }

    #[test]
    fn pack_into_tolerates_missing_unknown_and_mistyped_input() {
        let params = mixed();
        let layout = ParamsLayout::from_params(&params);
        let mut defaults = vec![0u8; layout.byte_size];
        layout.pack_into(&params, &BTreeMap::new(), &mut defaults).unwrap();

        // A number, colour or seed of the wrong type falls back to its default; unknown ids are
        // ignored; bytes past the layout are the caller's.
        let wrong = values(&[
            ("size", json!("big")),
            ("ink", json!("not a colour")),
            ("seed", json!(7)),
            ("ghost", json!(1)),
        ]);
        let mut out = vec![0x55u8; layout.byte_size + 8];
        assert_eq!(layout.pack_into(&params, &wrong, &mut out), Some(80));
        assert_eq!(&out[..80], &defaults[..]);
        assert_eq!(&out[80..], &[0x55u8; 8]);

        // A field whose param isn't in the list stays zero; a param the layout lacks is ignored.
        let mut partial: Vec<Param> = params.iter().filter(|p| p.id != "ink").cloned().collect();
        partial.push(param("extra", ParamType::Color, json!("#ffffff")));
        let mut out = vec![0x55u8; layout.byte_size];
        assert_eq!(layout.pack_into(&partial, &BTreeMap::new(), &mut out), Some(80));
        assert_eq!(lanes(&out, 16), [0.0; 4]);
        assert_eq!(&out[..16], &defaults[..16]);
        assert_eq!(&out[32..], &defaults[32..]);

        // An id listed twice packs the last one, as the id map this once built did.
        let mut twice = params.clone();
        twice.push(param("ink", ParamType::Color, json!("#0000ff")));
        let mut out = vec![0u8; layout.byte_size];
        assert_eq!(layout.pack_into(&twice, &BTreeMap::new(), &mut out), Some(80));
        assert_eq!(lanes(&out, 16), [0.0, 0.0, 1.0, 1.0]);

        // A buffer shorter than the layout is refused and left as it was.
        let mut short = vec![0x55u8; layout.byte_size - 1];
        assert_eq!(layout.pack_into(&params, &BTreeMap::new(), &mut short), None);
        assert!(short.iter().all(|&b| b == 0x55));
    }

    /// `len` bytes of 0x55, which neither a packed value nor the zeroing writes.
    fn sentinel(len: usize) -> Vec<u8> {
        vec![0x55u8; len]
    }

    fn untouched(buf: &[u8]) -> bool {
        buf.iter().all(|&b| b == 0x55)
    }

    #[test]
    fn pack_into_refuses_a_mismatch_before_writing() {
        let none = BTreeMap::new();

        // A colour where the layout's last field is a number: its 16 bytes at offset 8 would run
        // past the 16-byte layout, and past a buffer of exactly that size.
        let numbers: Vec<Param> = ["a", "b", "c"]
            .iter()
            .map(|id| param(id, ParamType::Number, json!(0.5)))
            .collect();
        let layout = ParamsLayout::from_params(&numbers);
        assert_eq!((layout.fields[2].byte_offset, layout.byte_size), (8, 16));
        let mut colour_last = numbers.clone();
        colour_last[2] = param("c", ParamType::Color, json!("#ffffff"));
        for len in [16, 24] {
            let mut out = sentinel(len);
            assert_eq!(layout.pack_into(&colour_last, &none, &mut out), None, "{len} bytes");
            assert!(untouched(&out), "{len} bytes");
        }
        assert_eq!(layout.pack_into(&numbers, &none, &mut sentinel(16)), Some(16));

        // A number where the layout's last field is a colour.
        let pair = vec![
            param("a", ParamType::Number, json!(0.5)),
            param("ink", ParamType::Color, json!("#ff8000")),
        ];
        let layout = ParamsLayout::from_params(&pair);
        let mut number_last = pair.clone();
        number_last[1] = param("ink", ParamType::Number, json!(1.0));
        let mut out = sentinel(layout.byte_size);
        assert_eq!(layout.pack_into(&number_last, &none, &mut out), None);
        assert!(untouched(&out));

        // A field outside the layout's bytes, after one that fits, is refused before the first is
        // written: whether or not a param fills it, and however long `out` is.
        for (id, byte_offset, kind) in [
            ("a", 16, PackedFieldKind::F32),
            ("a", usize::MAX - 1, PackedFieldKind::F32),
            ("ink", 8, PackedFieldKind::Vec4F32),
            ("ghost", 16, PackedFieldKind::F32),
        ] {
            let corrupt = ParamsLayout {
                fields: vec![
                    PackedField {
                        param_id: "a".into(),
                        byte_offset: 0,
                        kind: PackedFieldKind::F32,
                    },
                    PackedField {
                        param_id: id.into(),
                        byte_offset,
                        kind,
                    },
                ],
                byte_size: 16,
            };
            let mut out = sentinel(64);
            let what = format!("{id} at {byte_offset}");
            assert_eq!(corrupt.pack_into(&pair, &none, &mut out), None, "{what}");
            assert!(untouched(&out), "{what}");
        }

        // Valid input still packs, the same bytes in manifest order, reordered, or with an earlier
        // copy of an id that the last copy overrides; bytes past the layout stay the caller's.
        let params = mixed();
        let layout = ParamsLayout::from_params(&params);
        let mut ordered = sentinel(layout.byte_size + 8);
        assert_eq!(layout.pack_into(&params, &none, &mut ordered), Some(80));
        assert!(untouched(&ordered[80..]));
        let mut reordered = params.clone();
        reordered.rotate_left(2);
        let mut earlier_copy = params.clone();
        earlier_copy.insert(0, param("ink", ParamType::Color, json!("#0000ff")));
        for (what, list) in [("reordered", &reordered), ("an earlier copy", &earlier_copy)] {
            let mut out = sentinel(layout.byte_size + 8);
            assert_eq!(layout.pack_into(list, &none, &mut out), Some(80), "{what}");
            assert_eq!(out, ordered, "{what}");
        }

        // The last copy of a repeated id is the one packed, so a last copy of another type is a
        // mismatch.
        let mut retyped = params.clone();
        retyped.push(param("ink", ParamType::Number, json!(1.0)));
        let mut out = sentinel(layout.byte_size);
        assert_eq!(layout.pack_into(&retyped, &none, &mut out), None);
        assert!(untouched(&out));
    }

    #[test]
    fn pack_into_allocates_nothing() {
        let params = mixed();
        let layout = ParamsLayout::from_params(&params);
        let set = values(&[
            ("ink", json!("#00ff00")),
            ("seed", json!("other")),
            ("ghost", json!(1)),
        ]);
        let mut reordered = params.clone();
        reordered.reverse();
        let mut out = vec![0u8; layout.byte_size];
        let (written, allocations) = counting::allocations(|| {
            let first = layout.pack_into(&params, &set, &mut out);
            let second = layout.pack_into(&reordered, &set, &mut out);
            (first, second)
        });
        assert_eq!(written, (Some(80), Some(80)));
        assert_eq!(allocations, 0, "pack_into allocated");

        // The counter does see an allocation.
        let (_, counted) =
            counting::allocations(|| std::hint::black_box(Vec::<u8>::with_capacity(8)));
        assert!(counted >= 1);
    }

    /// Counts the heap allocations a thread makes inside [`counting::allocations`].
    mod counting {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNTING: Cell<bool> = const { Cell::new(false) };
            static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
        }

        fn note() {
            if COUNTING.try_with(Cell::get).unwrap_or(false) {
                let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
            }
        }

        pub struct Counting;

        // SAFETY: every call goes straight to `System` with the caller's pointer and layout.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                note();
                unsafe { System.alloc(layout) }
            }

            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                note();
                unsafe { System.alloc_zeroed(layout) }
            }

            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                note();
                unsafe { System.realloc(ptr, layout, new_size) }
            }

            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) }
            }
        }

        #[global_allocator]
        static ALLOCATOR: Counting = Counting;

        /// What `f` returns, and how many times it allocated on this thread.
        pub fn allocations<R>(f: impl FnOnce() -> R) -> (R, usize) {
            ALLOCATIONS.with(|count| count.set(0));
            COUNTING.with(|on| on.set(true));
            let out = f();
            COUNTING.with(|on| on.set(false));
            (out, ALLOCATIONS.with(Cell::get))
        }
    }
}

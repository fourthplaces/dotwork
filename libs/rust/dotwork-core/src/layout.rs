//! Canonical 48-byte `FrameUniforms` (with `y_sign`) and deterministic std140/Metal
//! `ParamsLayout` + zero-copy byte packer.

use serde_json::Value;
use std::collections::BTreeMap;

use crate::dials::{clamp_number, hex_to_rgba, seed_floats};
use crate::skin::{Param, ParamType};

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
            let (kind, align, size) = match p.param_type {
                ParamType::Number | ParamType::Bool | ParamType::Choice => {
                    (PackedFieldKind::F32, 4, 4)
                }
                ParamType::Vec2 => (PackedFieldKind::Vec2F32, 8, 8),
                ParamType::Color | ParamType::Seed => (PackedFieldKind::Vec4F32, 16, 16),
            };
            offset = align_up(offset, align);
            fields.push(PackedField {
                param_id: p.id.clone(),
                byte_offset: offset,
                kind,
            });
            offset += size;
        }
        let byte_size = align_up(offset.max(16), 16);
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
            let size = match f.kind {
                PackedFieldKind::F32 => 4,
                PackedFieldKind::Vec2F32 => 8,
                PackedFieldKind::Vec4F32 => 16,
            };
            out.push_str(&format!("  {}: {},\n", sanitize_ident(&f.param_id), ty));
            cursor += size;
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
    pub fn pack_into(
        &self,
        params: &[Param],
        values: &BTreeMap<String, Value>,
        out: &mut [u8],
    ) -> Option<usize> {
        if out.len() < self.byte_size {
            return None;
        }
        out[..self.byte_size].fill(0);
        let by_id: BTreeMap<&str, &Param> = params.iter().map(|p| (p.id.as_str(), p)).collect();

        for f in &self.fields {
            let Some(spec) = by_id.get(f.param_id.as_str()) else {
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

fn align_up(offset: usize, align: usize) -> usize {
    (offset + align - 1) & !(align - 1)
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
    use crate::skin::ParamCost;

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
}

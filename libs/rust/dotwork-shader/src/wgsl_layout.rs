//! The resources a write-once WGSL module shares with its host, and how a manifest lays them out.
//!
//! The host contract is `libs/render-host/src/runtime/wgsl-engine.ts` plus the starter modules
//! `rm_shader` compiled (`libs/render-host/assets/compiled/*/shader.wgsl`). Everything is in
//! `@group(0)`:
//!
//! | binding | WGSL                                 | MSL           | GLSL ES 3.00                                        |
//! |---------|--------------------------------------|---------------|-----------------------------------------------------|
//! | 0       | `var<uniform> frame: FrameUniforms`  | `[[buffer(0)]]`  | block `FrameUniforms_block_0Fragment`, point 0   |
//! | 1       | `var<uniform> params: Params`        | `[[buffer(1)]]`  | block `Params_block_1Fragment`, point 1          |
//! | 2       | `var source_tex: texture_2d<f32>`    | `[[texture(0)]]` | `uniform sampler2D _group_0_binding_2_fs`, unit 0 |
//! | 3       | `var source_samp: sampler`           | `[[sampler(0)]]` | folded into binding 2                            |
//! | 4       | `var mask_tex: texture_2d<f32>`      | `[[texture(1)]]` | `uniform sampler2D _group_0_binding_4_fs`, unit 1 |
//! | 5       | `var mask_samp: sampler`             | `[[sampler(1)]]` | folded into binding 4                            |
//!
//! `Params` holds one field per manifest param, in manifest order, hidden params included:
//! - `number`, `bool` and `choice` are `f32`.
//! - `color` and `seed` are `vec4<f32>`.
//! - `vec2` is `vec2<f32>` and `vec3` is `vec3<f32>`.
//!
//! Explicit `_pad<n>: f32` fields bring each field to its alignment. The `<n>` counts across the whole
//! struct. More pads bring the end to a multiple of 16 bytes, and an empty `Params` is four pads.
//! Every starter module's `Params` follows this rule exactly.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::error::ShaderError;
use crate::ident::wgsl_member_name;
use crate::manifest::{ModuleView, ParamView};

/// The bind group every host resource is in.
pub const HOST_GROUP: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldType {
    F32,
    Vec2,
    Vec3,
    Vec4,
}

impl FieldType {
    pub fn wgsl(self) -> &'static str {
        match self {
            FieldType::F32 => "f32",
            FieldType::Vec2 => "vec2<f32>",
            FieldType::Vec3 => "vec3<f32>",
            FieldType::Vec4 => "vec4<f32>",
        }
    }

    /// Bytes, as WGSL's uniform layout counts them.
    pub fn size(self) -> u32 {
        match self {
            FieldType::F32 => 4,
            FieldType::Vec2 => 8,
            FieldType::Vec3 => 12,
            FieldType::Vec4 => 16,
        }
    }

    pub fn align(self) -> u32 {
        match self {
            FieldType::F32 => 4,
            FieldType::Vec2 => 8,
            FieldType::Vec3 | FieldType::Vec4 => 16,
        }
    }

    /// The field a param of this `type` takes, or `None` for a type with no uniform layout yet
    /// (`camera3d`).
    pub fn for_param(kind: &str) -> Option<FieldType> {
        match kind {
            "number" | "bool" | "choice" => Some(FieldType::F32),
            "color" | "seed" => Some(FieldType::Vec4),
            "vec2" => Some(FieldType::Vec2),
            "vec3" => Some(FieldType::Vec3),
            _ => None,
        }
    }
}

/// One field of the generated `Params` struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamsField {
    /// The WGSL member name.
    pub name: String,
    /// The param it holds, or `None` for padding.
    pub param: Option<String>,
    pub ty: FieldType,
    /// Byte offset in the uniform buffer.
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamsLayout {
    pub fields: Vec<ParamsField>,
    /// Bytes, a multiple of 16.
    pub size: u32,
}

impl ParamsLayout {
    pub fn from_params(params: &[ParamView]) -> Result<ParamsLayout, ShaderError> {
        let mut fields: Vec<ParamsField> = Vec::with_capacity(params.len());
        let mut owners: HashMap<String, String> = HashMap::new();
        let mut offset = 0u32;
        let mut pads = 0u32;
        let mut pad = |fields: &mut Vec<ParamsField>, offset: &mut u32| {
            fields.push(ParamsField { name: format!("_pad{pads}"), param: None, ty: FieldType::F32, offset: *offset });
            pads += 1;
            *offset += 4;
        };

        for param in params {
            let ty = FieldType::for_param(&param.kind).ok_or_else(|| {
                ShaderError::Layout(format!(
                    "Param \"{}\" has type \"{}\", which has no place in the WGSL Params uniform.",
                    param.id, param.kind
                ))
            })?;
            let name = wgsl_member_name(&param.id).map_err(|reason| {
                ShaderError::Layout(format!("Param \"{}\" can't be a WGSL Params field: {reason}.", param.id))
            })?;
            if is_pad_name(&name) {
                return Err(ShaderError::Layout(format!(
                    "Param \"{}\" takes the name \"{name}\", which Params keeps for padding.",
                    param.id
                )));
            }
            if let Some(other) = owners.get(&name) {
                return Err(ShaderError::Layout(format!(
                    "Params \"{other}\" and \"{}\" both become the WGSL field \"{name}\".",
                    param.id
                )));
            }
            owners.insert(name.clone(), param.id.clone());
            while offset % ty.align() != 0 {
                pad(&mut fields, &mut offset);
            }
            fields.push(ParamsField { name, param: Some(param.id.clone()), ty, offset });
            offset += ty.size();
        }
        while offset % 16 != 0 || offset == 0 {
            pad(&mut fields, &mut offset);
        }
        Ok(ParamsLayout { fields, size: offset })
    }

    /// The field that holds a param.
    pub fn field(&self, param: &str) -> Option<&ParamsField> {
        self.fields.iter().find(|field| field.param.as_deref() == Some(param))
    }

    /// `struct Params { ... }`, with a trailing newline.
    pub fn wgsl_struct(&self) -> String {
        let mut text = String::from("struct Params {\n");
        for field in &self.fields {
            text.push_str(&format!("    {}: {},\n", field.name, field.ty.wgsl()));
        }
        text.push_str("}\n");
        text
    }

    pub fn to_json(&self) -> Value {
        let fields: Vec<Value> = self
            .fields
            .iter()
            .map(|field| {
                json!({
                    "name": field.name,
                    "param": field.param,
                    "type": field.ty.wgsl(),
                    "offset": field.offset,
                    "size": field.ty.size(),
                })
            })
            .collect();
        json!({ "size": self.size, "fields": fields })
    }
}

fn is_pad_name(name: &str) -> bool {
    name.strip_prefix("_pad").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// One field of `FrameUniforms`, which the host fills every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameField {
    pub name: &'static str,
    pub ty: FieldType,
    pub offset: u32,
}

pub const FRAME_FIELDS: [FrameField; 7] = [
    FrameField { name: "resolution", ty: FieldType::Vec2, offset: 0 },
    FrameField { name: "backing_scale", ty: FieldType::F32, offset: 8 },
    FrameField { name: "mm_per_px", ty: FieldType::F32, offset: 12 },
    FrameField { name: "ambient_secs", ty: FieldType::F32, offset: 16 },
    FrameField { name: "cue_secs", ty: FieldType::F32, offset: 20 },
    FrameField { name: "transition_secs", ty: FieldType::F32, offset: 24 },
    FrameField { name: "calm", ty: FieldType::F32, offset: 28 },
];

pub const FRAME_SIZE: u32 = 32;

/// What a texture slot carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotRole {
    /// An `image` input: `source_tex` and `source_samp`.
    Image,
    /// A `mask` input: `mask_tex` and `mask_samp`.
    Mask,
}

impl SlotRole {
    pub fn word(self) -> &'static str {
        match self {
            SlotRole::Image => "image",
            SlotRole::Mask => "mask",
        }
    }

    pub fn for_input(kind: &str) -> Option<SlotRole> {
        match kind {
            "image" => Some(SlotRole::Image),
            "mask" => Some(SlotRole::Mask),
            _ => None,
        }
    }
}

/// What a host binding holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostResource {
    FrameUniforms,
    Params,
    Texture(SlotRole),
    Sampler(SlotRole),
}

/// One binding of the host contract (the table in this module's docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostSlot {
    pub binding: u32,
    /// The global's name in generated WGSL.
    pub var_name: &'static str,
    pub resource: HostResource,
    /// The global's WGSL type.
    pub wgsl_type: &'static str,
    /// The MSL buffer, texture or sampler index.
    pub msl_index: u8,
    /// What the WebGL host looks the resource up by: a uniform block name or a sampler uniform name.
    /// `None` for a sampler, which GLSL folds into its texture.
    pub glsl_name: Option<&'static str>,
    /// The uniform block binding point or texture unit the WebGL host gives it.
    pub glsl_unit: u8,
}

impl HostSlot {
    /// `buffer(0)`, `texture(1)`, `sampler(0)`.
    pub fn msl_attribute(&self) -> String {
        let space = match self.resource {
            HostResource::FrameUniforms | HostResource::Params => "buffer",
            HostResource::Texture(_) => "texture",
            HostResource::Sampler(_) => "sampler",
        };
        format!("{space}({})", self.msl_index)
    }

    pub fn declaration(&self) -> String {
        match self.resource {
            HostResource::FrameUniforms | HostResource::Params => format!(
                "@group({HOST_GROUP}) @binding({}) var<uniform> {}: {};",
                self.binding, self.var_name, self.wgsl_type
            ),
            HostResource::Texture(_) | HostResource::Sampler(_) => format!(
                "@group({HOST_GROUP}) @binding({}) var {}: {};",
                self.binding, self.var_name, self.wgsl_type
            ),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "group": HOST_GROUP,
            "binding": self.binding,
            "name": self.var_name,
            "wgsl_type": self.wgsl_type,
            "msl": self.msl_attribute(),
            "glsl": self.glsl_name,
            "glsl_unit": self.glsl_unit,
        })
    }
}

pub const HOST_SLOTS: [HostSlot; 6] = [
    HostSlot {
        binding: 0,
        var_name: "frame",
        resource: HostResource::FrameUniforms,
        wgsl_type: "FrameUniforms",
        msl_index: 0,
        glsl_name: Some("FrameUniforms_block_0Fragment"),
        glsl_unit: 0,
    },
    HostSlot {
        binding: 1,
        var_name: "params",
        resource: HostResource::Params,
        wgsl_type: "Params",
        msl_index: 1,
        glsl_name: Some("Params_block_1Fragment"),
        glsl_unit: 1,
    },
    HostSlot {
        binding: 2,
        var_name: "source_tex",
        resource: HostResource::Texture(SlotRole::Image),
        wgsl_type: "texture_2d<f32>",
        msl_index: 0,
        glsl_name: Some("_group_0_binding_2_fs"),
        glsl_unit: 0,
    },
    HostSlot {
        binding: 3,
        var_name: "source_samp",
        resource: HostResource::Sampler(SlotRole::Image),
        wgsl_type: "sampler",
        msl_index: 0,
        glsl_name: None,
        glsl_unit: 0,
    },
    HostSlot {
        binding: 4,
        var_name: "mask_tex",
        resource: HostResource::Texture(SlotRole::Mask),
        wgsl_type: "texture_2d<f32>",
        msl_index: 1,
        glsl_name: Some("_group_0_binding_4_fs"),
        glsl_unit: 1,
    },
    HostSlot {
        binding: 5,
        var_name: "mask_samp",
        resource: HostResource::Sampler(SlotRole::Mask),
        wgsl_type: "sampler",
        msl_index: 1,
        glsl_name: None,
        glsl_unit: 1,
    },
];

/// The host slot at a binding of group 0.
pub fn host_slot(binding: u32) -> Option<&'static HostSlot> {
    HOST_SLOTS.iter().find(|slot| slot.binding == binding)
}

/// A texture slot a module's input fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureSlot {
    pub role: SlotRole,
    /// The manifest input that feeds it.
    pub input: String,
}

/// Everything the host binds for one module: the frame uniforms, its `Params`, and a texture and
/// sampler for each image or mask input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLayout {
    pub params: ParamsLayout,
    pub slots: Vec<TextureSlot>,
}

impl HostLayout {
    pub fn from_module(module: &ModuleView) -> Result<HostLayout, ShaderError> {
        let params = ParamsLayout::from_params(&module.params)?;
        let mut slots: Vec<TextureSlot> = Vec::new();
        for input in &module.inputs {
            let Some(role) = input.kind.as_deref().and_then(SlotRole::for_input) else { continue };
            if let Some(taken) = slots.iter().find(|slot| slot.role == role) {
                return Err(ShaderError::Layout(format!(
                    "Inputs \"{}\" and \"{}\" are both {}s; the host binds one image (source_tex) and one mask (mask_tex).",
                    taken.input,
                    input.id,
                    role.word()
                )));
            }
            slots.push(TextureSlot { role, input: input.id.clone() });
        }
        Ok(HostLayout { params, slots })
    }

    pub fn from_manifest_json(manifest: &Value) -> Result<HostLayout, ShaderError> {
        HostLayout::from_module(&ModuleView::from_json(manifest)?)
    }

    /// The layout of a typed manifest (`dotwork_schema::upgrade_legacy_module` and friends).
    pub fn from_manifest(manifest: &dotwork_schema::ModuleManifest) -> Result<HostLayout, ShaderError> {
        HostLayout::from_module(&ModuleView::from_manifest(manifest))
    }

    pub fn slot(&self, role: SlotRole) -> Option<&TextureSlot> {
        self.slots.iter().find(|slot| slot.role == role)
    }

    /// The host slots this module declares: frame and params always, then the texture and sampler of
    /// each slot, in binding order.
    pub fn bindings(&self) -> Vec<&'static HostSlot> {
        HOST_SLOTS
            .iter()
            .filter(|slot| match slot.resource {
                HostResource::FrameUniforms | HostResource::Params => true,
                HostResource::Texture(role) | HostResource::Sampler(role) => self.slot(role).is_some(),
            })
            .collect()
    }

    /// The WGSL a kernel is compiled with, before its libs: `FrameUniforms`, `Params`, `VsOut` and
    /// the bindings.
    pub fn prelude_wgsl(&self) -> String {
        let mut text = String::new();
        text.push_str("// Generated by dotwork-shader from the module manifest: what the host binds.\n");
        text.push_str("struct FrameUniforms {\n");
        for field in FRAME_FIELDS {
            text.push_str(&format!("    {}: {},\n", field.name, field.ty.wgsl()));
        }
        text.push_str("}\n\n");
        text.push_str(&self.params.wgsl_struct());
        text.push('\n');
        text.push_str("struct VsOut {\n    @builtin(position) pos: vec4<f32>,\n    @location(0) uv: vec2<f32>,\n}\n\n");
        for slot in self.bindings() {
            text.push_str(&slot.declaration());
            text.push('\n');
        }
        text
    }

    pub fn to_json(&self) -> Value {
        let frame: Vec<Value> = FRAME_FIELDS
            .iter()
            .map(|field| {
                json!({ "name": field.name, "type": field.ty.wgsl(), "offset": field.offset, "size": field.ty.size() })
            })
            .collect();
        let slots: Vec<Value> =
            self.slots.iter().map(|slot| json!({ "role": slot.role.word(), "input": slot.input })).collect();
        let bindings: Vec<Value> = self.bindings().iter().map(|slot| slot.to_json()).collect();
        json!({
            "frame": { "size": FRAME_SIZE, "fields": frame },
            "params": self.params.to_json(),
            "slots": slots,
            "bindings": bindings,
        })
    }
}

/// The host's vertex and fragment entry points around a kernel's `fn shade(uv: vec2<f32>) -> vec4<f32>`.
/// The vertex stage draws one triangle over the whole target, with the same uv as the WebGL host's
/// own vertex shader.
pub const ENTRY_POINTS_WGSL: &str = "\
// Generated by dotwork-shader: the host's entry points.
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var o: VsOut;
    let x = f32(i32(vid) & 1) * 4.0 - 1.0;
    let y = f32((i32(vid) >> 1u) & 1) * 4.0 - 1.0;
    o.pos = vec4<f32>(x, y, 0.0, 1.0);
    o.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return o;
}

@fragment
fn fs_main(v: VsOut) -> @location(0) vec4<f32> {
    return shade(v.uv);
}
";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn params(list: &[(&str, &str)]) -> Vec<ParamView> {
        list.iter().map(|(id, kind)| ParamView { id: id.to_string(), kind: kind.to_string(), hidden: false }).collect()
    }

    fn names(layout: &ParamsLayout) -> Vec<(&str, u32)> {
        layout.fields.iter().map(|field| (field.name.as_str(), field.offset)).collect()
    }

    #[test]
    fn floats_pack_and_vec4s_align() {
        let layout =
            ParamsLayout::from_params(&params(&[("a", "number"), ("ink", "color"), ("b", "bool"), ("c", "choice")]))
                .unwrap();
        assert_eq!(
            names(&layout),
            vec![("a", 0), ("_pad0", 4), ("_pad1", 8), ("_pad2", 12), ("ink", 16), ("b", 32), ("c", 36), ("_pad3", 40), ("_pad4", 44)]
        );
        assert_eq!(layout.size, 48);
    }

    #[test]
    fn empty_params_are_four_pads() {
        let layout = ParamsLayout::from_params(&[]).unwrap();
        assert_eq!(names(&layout), vec![("_pad0", 0), ("_pad1", 4), ("_pad2", 8), ("_pad3", 12)]);
        assert_eq!(layout.size, 16);
    }

    #[test]
    fn vec2_and_vec3_follow_wgsl_alignment() {
        let layout =
            ParamsLayout::from_params(&params(&[("a", "number"), ("p", "vec2"), ("q", "vec3"), ("r", "number")]))
                .unwrap();
        // q lands on 16 already; r packs into q's last four bytes, as WGSL places it.
        assert_eq!(names(&layout), vec![("a", 0), ("_pad0", 4), ("p", 8), ("q", 16), ("r", 28)]);
        assert_eq!(layout.size, 32);
        let layout = ParamsLayout::from_params(&params(&[("a", "number"), ("q", "vec3")])).unwrap();
        assert_eq!(names(&layout), vec![("a", 0), ("_pad0", 4), ("_pad1", 8), ("_pad2", 12), ("q", 16), ("_pad3", 28)]);
        assert_eq!(layout.size, 32);
    }

    #[test]
    fn unknown_types_and_clashing_names_are_errors() {
        assert!(ParamsLayout::from_params(&params(&[("cam", "camera3d")])).is_err());
        assert!(ParamsLayout::from_params(&params(&[("a-b", "number"), ("a_b", "number")])).is_err());
        assert!(ParamsLayout::from_params(&params(&[("_pad0", "number")])).is_err());
        assert!(ParamsLayout::from_params(&params(&[("loop", "number")])).is_err());
    }

    #[test]
    fn one_image_and_one_mask() {
        let manifest = json!({
            "inputs": [{ "id": "source", "kind": "image" }, { "id": "mask", "kind": "mask" }, { "id": "tap", "kind": "trigger" }],
            "params": []
        });
        let layout = HostLayout::from_manifest_json(&manifest).unwrap();
        let bindings: Vec<u32> = layout.bindings().iter().map(|slot| slot.binding).collect();
        assert_eq!(bindings, vec![0, 1, 2, 3, 4, 5]);
        let prelude = layout.prelude_wgsl();
        assert!(prelude.contains("@group(0) @binding(2) var source_tex: texture_2d<f32>;"));
        assert!(prelude.contains("@group(0) @binding(5) var mask_samp: sampler;"));

        let two = json!({ "inputs": [{ "id": "a", "kind": "image" }, { "id": "b", "type": "image" }] });
        assert!(HostLayout::from_manifest_json(&two).is_err());
    }
}

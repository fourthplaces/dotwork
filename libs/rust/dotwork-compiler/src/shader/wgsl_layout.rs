//! The resources a write-once WGSL module shares with its host, and how a manifest lays them out.
//!
//! The host contract is `libs/render-host/src/runtime/wgsl-engine.ts` plus the starter modules
//! `rm_shader` compiled (`libs/render-host/assets/compiled/*/shader.wgsl`), with the frame of
//! `docs/skin-dsl-and-springs.md` §3. Everything is in `@group(0)`, and every target binds it
//! explicitly (§3.3, [`HostBinding`]; SPIR-V keeps the WGSL group and binding as its descriptor set
//! and binding):
//!
//! | binding  | WGSL                                 | MSL              | GLSL ES 3.00                                        |
//! |----------|--------------------------------------|------------------|-----------------------------------------------------|
//! | 0        | `var<uniform> frame: FrameUniforms`  | `[[buffer(0)]]`  | block `FrameUniforms_block_0Fragment`, point 0      |
//! | 1        | `var<uniform> params: Params`        | `[[buffer(1)]]`  | block `Params_block_1Fragment`, point 1             |
//! | 2 + 2k   | slot k's `texture_2d<f32>`           | `[[texture(k)]]` | `uniform sampler2D _group_0_binding_<2+2k>_fs`, unit k |
//! | 3 + 2k   | slot k's `sampler`                   | `[[sampler(k)]]` | folded into binding 2 + 2k                          |
//!
//! A pass's slots come from its input list ([`HostLayout::for_pass`]): the first image is slot 0
//! (`source_tex`, `source_samp`) and the first mask slot 1 (`mask_tex`, `mask_samp`), as in every
//! starter module; any other texture input (surface, video, overlay, a second image) takes the next
//! slot from 2 as `<input>_tex` / `<input>_samp`, and a feedback pass's last frame the slot after
//! them as `prev_tex` / `prev_samp`.
//!
//! `FrameUniforms` is the canonical 48-byte frame ([`FRAME_FIELDS`], §3.1), which every kernel is
//! compiled with: the legacy 32-byte frame ([`LEGACY_FRAME_FIELDS`]) followed by `aspect`, `y_sign`,
//! `frame_index: u32` and a `u32` pad. A complete module saved before the canonical frame declares
//! the 32-byte one; [`FrameLayout`] says which a compiled module has, read from its reflection.
//! `uv` is `(0, 0)` at the top left and `(1, 1)` at the bottom right on every target, and kernels get
//! [`FRAME_HELPERS_WGSL`]: `lt_dpdy` and `lt_grad`, screen derivatives with y growing up the picture
//! on every target (`frame.y_sign`, [`ShaderTarget::y_sign`]).
//!
//! `Params` holds one field per manifest param, in manifest order, hidden params included:
//! - `number`, `bool` and `choice` are `f32`.
//! - `color` and `seed` are `vec4<f32>`.
//! - `vec2` is `vec2<f32>` and `vec3` is `vec3<f32>`.
//!
//! Explicit `_pad<n>: f32` fields bring each field to its alignment. The `<n>` counts across the whole
//! struct. More pads bring the end to a multiple of 16 bytes, and an empty `Params` is four pads.
//! Every starter module's `Params` follows this rule exactly. These are WGSL's uniform layout rules,
//! and for these types std140's, so one byte layout fills the WGSL, MSL and GLSL ES `Params`. The
//! [`PackedLayout`] (§3.2) is that layout as a table of param, byte offset and kind, emitted with
//! the compiled shader.
//!
//! Both layouts are the runtime's, from dotwork-core: [`FRAME_FIELDS`] are the offsets of
//! [`dotwork_runtime::core::FrameUniforms`] (a host writes its `to_le_bytes()` as they are), and `Params`
//! places its `f32`, `vec2` and `vec4` fields with core's std140 lanes
//! ([`dotwork_runtime::core::layout::PackedFieldKind`], [`dotwork_runtime::core::layout::align_up`],
//! [`dotwork_runtime::core::layout::params_byte_size`]), so they land where
//! [`dotwork_runtime::core::ParamsLayout::pack_into`] writes them. The legacy `vec3` and the WGSL names
//! (pads, collisions, reserved words) are this crate's.

use std::collections::HashMap;
use std::mem::offset_of;

use dotwork_runtime::core::layout::{align_up, params_byte_size, PackedFieldKind};
use dotwork_runtime::core::{FrameUniforms, FRAME_UNIFORMS_BYTES};
use serde_json::{json, Value};

use crate::shader::error::ShaderError;
use crate::shader::ident::wgsl_member_name;
use crate::shader::manifest::{InputView, ModuleView, ParamView};

/// The bind group every host resource is in.
pub const HOST_GROUP: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldType {
    F32,
    /// Only in `FrameUniforms` (`frame_index` and its pad); no param is a `u32`.
    U32,
    Vec2,
    Vec3,
    Vec4,
}

impl FieldType {
    pub const fn wgsl(self) -> &'static str {
        match self {
            FieldType::F32 => "f32",
            FieldType::U32 => "u32",
            FieldType::Vec2 => "vec2<f32>",
            FieldType::Vec3 => "vec3<f32>",
            FieldType::Vec4 => "vec4<f32>",
        }
    }

    /// The dotwork-core lane this field packs as, or `None` for a `u32` (the frame's) and the legacy
    /// `vec3`, which no core param type has.
    pub const fn packed_kind(self) -> Option<PackedFieldKind> {
        match self {
            FieldType::F32 => Some(PackedFieldKind::F32),
            FieldType::Vec2 => Some(PackedFieldKind::Vec2F32),
            FieldType::Vec4 => Some(PackedFieldKind::Vec4F32),
            FieldType::U32 | FieldType::Vec3 => None,
        }
    }

    /// Bytes, as WGSL's uniform layout (and std140) counts them: dotwork-core's lanes, with a `u32` as
    /// wide as an `f32` and a `vec3` three of them.
    pub const fn size(self) -> u32 {
        match self {
            FieldType::F32 | FieldType::U32 => PackedFieldKind::F32.size() as u32,
            FieldType::Vec2 => PackedFieldKind::Vec2F32.size() as u32,
            FieldType::Vec3 => 3 * PackedFieldKind::F32.size() as u32,
            FieldType::Vec4 => PackedFieldKind::Vec4F32.size() as u32,
        }
    }

    /// The field's alignment: dotwork-core's lanes, with a `u32` aligned as an `f32` and a `vec3` as a
    /// `vec4`.
    pub const fn align(self) -> u32 {
        match self {
            FieldType::F32 | FieldType::U32 => PackedFieldKind::F32.align() as u32,
            FieldType::Vec2 => PackedFieldKind::Vec2F32.align() as u32,
            FieldType::Vec3 | FieldType::Vec4 => PackedFieldKind::Vec4F32.align() as u32,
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
    /// The param's `type` (`number`, `color`, ...), which says how its value becomes floats; `None`
    /// for padding.
    pub kind: Option<String>,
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
            fields.push(ParamsField {
                name: format!("_pad{pads}"),
                param: None,
                kind: None,
                ty: FieldType::F32,
                offset: *offset,
            });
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
            let at = align_up(offset as usize, ty.align() as usize) as u32;
            while offset < at {
                pad(&mut fields, &mut offset);
            }
            fields.push(ParamsField { name, param: Some(param.id.clone()), kind: Some(param.kind.clone()), ty, offset });
            offset += ty.size();
        }
        let size = params_byte_size(offset as usize) as u32;
        while offset < size {
            pad(&mut fields, &mut offset);
        }
        Ok(ParamsLayout { fields, size })
    }

    /// The field that holds a param.
    pub fn field(&self, param: &str) -> Option<&ParamsField> {
        self.fields.iter().find(|field| field.param.as_deref() == Some(param))
    }

    /// The [`PackedLayout`] of this struct: its params alone, with byte offsets and kinds.
    pub fn packed(&self) -> PackedLayout {
        let params = self
            .fields
            .iter()
            .filter_map(|field| {
                Some(PackedParam {
                    param: field.param.clone()?,
                    kind: field.kind.clone()?,
                    ty: field.ty,
                    offset: field.offset,
                })
            })
            .collect();
        PackedLayout { params, size: self.size }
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
                    "kind": field.kind,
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

/// How a [`PackedLayout`] packs (§3.2): WGSL's uniform layout, which for the `Params` types is
/// std140's, so the same bytes fill the WGSL, MSL and GLSL ES 3.00 `Params`.
pub const PARAMS_PACKING: &str = "std140";

/// Where one param's value goes in the `Params` uniform buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedParam {
    pub param: String,
    /// The param's `type` (`number`, `bool`, `choice`, `color`, `seed`, `vec2`, `vec3`): how its
    /// value becomes the floats of `ty`.
    pub kind: String,
    pub ty: FieldType,
    /// Byte offset in the uniform buffer.
    pub offset: u32,
}

/// The `PackedLayout` of `docs/skin-dsl-and-springs.md` §3.2: every param of a module's `Params`
/// with its byte offset and kind, in [`PARAMS_PACKING`]. It comes from the same [`ParamsLayout`] as
/// the `struct Params` the shader is compiled with (a kernel's is generated from it; a complete
/// module's is checked against it), so a runtime that packs from it can't drift from the shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedLayout {
    /// The params, in `Params` order; padding isn't listed.
    pub params: Vec<PackedParam>,
    /// Bytes of the whole uniform buffer, a multiple of 16.
    pub size: u32,
}

impl PackedLayout {
    pub fn param(&self, id: &str) -> Option<&PackedParam> {
        self.params.iter().find(|param| param.param == id)
    }

    pub fn to_json(&self) -> Value {
        let params: Vec<Value> = self
            .params
            .iter()
            .map(|param| {
                json!({
                    "param": param.param,
                    "kind": param.kind,
                    "type": param.ty.wgsl(),
                    "offset": param.offset,
                    "size": param.ty.size(),
                })
            })
            .collect();
        json!({ "packing": PARAMS_PACKING, "size": self.size, "params": params })
    }
}

/// One field of `FrameUniforms`, which the host fills every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameField {
    pub name: &'static str,
    pub ty: FieldType,
    pub offset: u32,
}

/// The canonical `FrameUniforms` (`docs/skin-dsl-and-springs.md` §3.1), every kernel's frame:
/// - `resolution`: the output's size in pixels; `backing_scale`: device pixels per point;
///   `mm_per_px`: physical scale.
/// - `ambient_secs`: the continuous clock, which the host holds (never resets) while `calm`;
///   `cue_secs`: seconds since the last cue; `transition_secs`: the running transition's elapsed
///   seconds; `calm`: 0 normally, 1 for reduced motion.
/// - `aspect`: `resolution.x / resolution.y`.
/// - `y_sign`: [`ShaderTarget::y_sign`] for the target the host draws with.
/// - `frame_index`: a frame counter that only goes up, then a `u32` pad to 48 bytes.
///
/// Each offset is the field's in [`dotwork_runtime::core::FrameUniforms`] (`#[repr(C)]`), the struct a host
/// fills and writes with `to_le_bytes()`.
pub const FRAME_FIELDS: [FrameField; 11] = [
    frame_field("resolution", FieldType::Vec2, offset_of!(FrameUniforms, resolution)),
    frame_field("backing_scale", FieldType::F32, offset_of!(FrameUniforms, backing_scale)),
    frame_field("mm_per_px", FieldType::F32, offset_of!(FrameUniforms, mm_per_px)),
    frame_field("ambient_secs", FieldType::F32, offset_of!(FrameUniforms, ambient_secs)),
    frame_field("cue_secs", FieldType::F32, offset_of!(FrameUniforms, cue_secs)),
    frame_field("transition_secs", FieldType::F32, offset_of!(FrameUniforms, transition_secs)),
    frame_field("calm", FieldType::F32, offset_of!(FrameUniforms, calm)),
    frame_field("aspect", FieldType::F32, offset_of!(FrameUniforms, aspect)),
    frame_field("y_sign", FieldType::F32, offset_of!(FrameUniforms, y_sign)),
    frame_field("frame_index", FieldType::U32, offset_of!(FrameUniforms, frame_index)),
    frame_field("_pad0", FieldType::U32, offset_of!(FrameUniforms, _pad0)),
];

const fn frame_field(name: &'static str, ty: FieldType, offset: usize) -> FrameField {
    FrameField { name, ty, offset: offset as u32 }
}

/// Bytes of the canonical `FrameUniforms`: [`dotwork_runtime::core::FRAME_UNIFORMS_BYTES`].
pub const FRAME_SIZE: u32 = FRAME_UNIFORMS_BYTES as u32;

// The frame's fields tile dotwork-core's `FrameUniforms` from its first byte to its last, each as wide
// as the core field at its offset, and the legacy frame is everything before `aspect`.
const _: () = {
    assert!(std::mem::size_of::<FrameUniforms>() == FRAME_UNIFORMS_BYTES);
    let mut end = 0;
    let mut i = 0;
    while i < FRAME_FIELDS.len() {
        assert!(FRAME_FIELDS[i].offset == end);
        assert!(FRAME_FIELDS[i].offset % FRAME_FIELDS[i].ty.align() == 0);
        end += FRAME_FIELDS[i].ty.size();
        i += 1;
    }
    assert!(end == FRAME_SIZE);
    assert!(FRAME_FIELDS[LEGACY_FRAME_FIELDS.len()].offset == LEGACY_FRAME_SIZE);
};

/// The 32-byte `FrameUniforms` the starter modules were compiled with
/// (`libs/render-host/assets/compiled/*/shader.wgsl`): the canonical frame's first seven fields.
pub const LEGACY_FRAME_FIELDS: [FrameField; 7] = [
    FRAME_FIELDS[0],
    FRAME_FIELDS[1],
    FRAME_FIELDS[2],
    FRAME_FIELDS[3],
    FRAME_FIELDS[4],
    FRAME_FIELDS[5],
    FRAME_FIELDS[6],
];

/// Bytes of the legacy `FrameUniforms`: dotwork-core's `FrameUniforms` up to `aspect`.
pub const LEGACY_FRAME_SIZE: u32 = offset_of!(FrameUniforms, aspect) as u32;

/// Which `FrameUniforms` a compiled module declares, so its host fills [`FrameLayout::size`] bytes laid
/// out as [`FrameLayout::fields`]. A kernel is always compiled with [`FrameLayout::Canonical`]; a
/// complete module (a saved artifact) may declare either, and which one is read from its
/// reflection, field by field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameLayout {
    /// [`FRAME_FIELDS`], 48 bytes.
    Canonical,
    /// [`LEGACY_FRAME_FIELDS`], 32 bytes: no `aspect`, `y_sign` or `frame_index`.
    Legacy,
}

impl FrameLayout {
    pub const ALL: [FrameLayout; 2] = [FrameLayout::Canonical, FrameLayout::Legacy];

    pub fn fields(self) -> &'static [FrameField] {
        match self {
            FrameLayout::Canonical => &FRAME_FIELDS,
            FrameLayout::Legacy => &LEGACY_FRAME_FIELDS,
        }
    }

    /// Bytes the host fills.
    pub fn size(self) -> u32 {
        match self {
            FrameLayout::Canonical => FRAME_SIZE,
            FrameLayout::Legacy => LEGACY_FRAME_SIZE,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            FrameLayout::Canonical => "canonical",
            FrameLayout::Legacy => "legacy",
        }
    }

    pub fn field(self, name: &str) -> Option<&'static FrameField> {
        self.fields().iter().find(|field| field.name == name)
    }

    /// The `y_sign` the host writes for a target, for a layout that has the field.
    pub fn y_sign(self, target: ShaderTarget) -> Option<f32> {
        self.field("y_sign").map(|_| target.y_sign())
    }

    /// `struct FrameUniforms { ... }`, with a trailing newline.
    pub fn wgsl_struct(self) -> String {
        let mut text = String::from("struct FrameUniforms {\n");
        for field in self.fields() {
            text.push_str(&format!("    {}: {},\n", field.name, field.ty.wgsl()));
        }
        text.push_str("}\n");
        text
    }

    /// The layout, its fields and, when it has `y_sign`, the value for each target.
    pub fn to_json(self) -> Value {
        let fields: Vec<Value> = self
            .fields()
            .iter()
            .map(|field| {
                json!({ "name": field.name, "type": field.ty.wgsl(), "offset": field.offset, "size": field.ty.size() })
            })
            .collect();
        let y_sign = if self.field("y_sign").is_some() {
            let signs: serde_json::Map<String, Value> =
                ShaderTarget::ALL.iter().map(|target| (target.name().to_string(), json!(target.y_sign()))).collect();
            Value::Object(signs)
        } else {
            Value::Null
        };
        json!({ "layout": self.word(), "size": self.size(), "fields": fields, "y_sign": y_sign })
    }
}

/// One API a module is compiled for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShaderTarget {
    /// WGSL, for WebGPU.
    Wgsl,
    /// MSL 2.4, for Metal on iOS and macOS.
    MetalMsl,
    /// GLSL ES 3.00, for WebGL 2 and OpenGL ES 3.
    GlslEs300,
    /// SPIR-V 1.0, for Vulkan.
    Spirv,
}

impl ShaderTarget {
    pub const ALL: [ShaderTarget; 4] =
        [ShaderTarget::Wgsl, ShaderTarget::MetalMsl, ShaderTarget::GlslEs300, ShaderTarget::Spirv];

    /// The target's key in a bundle's `targets`.
    pub fn name(self) -> &'static str {
        match self {
            ShaderTarget::Wgsl => "wgsl",
            ShaderTarget::MetalMsl => "metal_msl",
            ShaderTarget::GlslEs300 => "glsl_es300",
            ShaderTarget::Spirv => "spirv",
        }
    }

    /// `frame.y_sign` on this target (§3.1): `+1` for GLSL ES, whose window y grows up (WebGL 2 and
    /// OpenGL ES draw with a lower-left origin); `-1` for WebGPU, Metal and Vulkan, whose framebuffer
    /// y grows down (naga writes the SPIR-V with `ADJUST_COORDINATE_SPACE`, so Vulkan draws the
    /// picture the way WebGPU does). Since `uv` is top-left `(0, 0)` everywhere, `dpdy(v) * y_sign`
    /// is the derivative up the picture on every target.
    pub fn y_sign(self) -> f32 {
        match self {
            ShaderTarget::GlslEs300 => 1.0,
            ShaderTarget::Wgsl | ShaderTarget::MetalMsl | ShaderTarget::Spirv => -1.0,
        }
    }
}

/// The derivative helpers every kernel gets after its host prelude (§3.1): `lt_dpdy(v)` and the
/// gradient `lt_grad(v)` measure y up the picture on every target, so screen-space lighting comes
/// out the same on Metal, WebGL 2, WebGPU and Vulkan. Like `dpdy`, call them in uniform control flow.
pub const FRAME_HELPERS_WGSL: &str = "\
fn lt_dpdy(v: f32) -> f32 {
    return dpdy(v) * frame.y_sign;
}

fn lt_grad(v: f32) -> vec2<f32> {
    return vec2<f32>(dpdx(v), dpdy(v) * frame.y_sign);
}
";

/// The group-0 binding of `FrameUniforms`.
pub const FRAME_BINDING: u32 = 0;
/// The group-0 binding of `Params`.
pub const PARAMS_BINDING: u32 = 1;
/// The most texture slots one pass binds: 16 textures and 16 samplers in a fragment stage, the
/// floor of WebGL 2 (`MAX_TEXTURE_IMAGE_UNITS`), WebGPU's default limits and Metal's samplers.
pub const MAX_TEXTURE_SLOTS: u32 = 16;
/// The input a pass with `feedback: true` reads its own last frame from (§4.3).
pub const FEEDBACK_INPUT: &str = "prev";
/// The uniform block naga's GLSL ES gives `FrameUniforms` (declared first, so block 0).
pub const GLSL_FRAME_BLOCK: &str = "FrameUniforms_block_0Fragment";
/// The uniform block naga's GLSL ES gives `Params` (declared second, so block 1).
pub const GLSL_PARAMS_BLOCK: &str = "Params_block_1Fragment";

/// What a texture slot carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotRole {
    /// An `image` input. The first is slot 0, the starter modules' `source_tex` / `source_samp`.
    Image,
    /// A `mask` input. The first is slot 1, the starter modules' `mask_tex` / `mask_samp`.
    Mask,
    /// A `surface` input: another pass's output, such as the alpha texture an `overlay` pass
    /// rasterizes (§4.1), or an input on a `surface` port with no kind.
    Surface,
    /// A `video` slot (§1): the host uploads its current frame.
    Video,
    /// The pass's own last frame (`feedback: true`, §4.3), read as [`FEEDBACK_INPUT`].
    Feedback,
}

impl SlotRole {
    pub fn word(self) -> &'static str {
        match self {
            SlotRole::Image => "image",
            SlotRole::Mask => "mask",
            SlotRole::Surface => "surface",
            SlotRole::Video => "video",
            SlotRole::Feedback => "feedback",
        }
    }

    /// The role of an input that takes a texture: by its kind (`image`, `mask`, `surface`, `video`),
    /// or, when it has no kind, by its `surface` port. Text, data and signals take none: text reaches
    /// a GPU pass as the `surface` an overlay pass draws.
    pub fn for_input(input: &InputView) -> Option<SlotRole> {
        match input.kind.as_deref() {
            Some("image") => Some(SlotRole::Image),
            Some("mask") => Some(SlotRole::Mask),
            Some("surface") => Some(SlotRole::Surface),
            Some("video") => Some(SlotRole::Video),
            Some(_) => None,
            None => (input.port.as_deref() == Some("surface")).then_some(SlotRole::Surface),
        }
    }
}

/// A texture and its sampler, filled from one input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureSlot {
    pub role: SlotRole,
    /// The input that feeds it ([`FEEDBACK_INPUT`] for feedback).
    pub input: String,
    /// The slot's k (§3.3): the texture is at `@binding(2 + 2k)`, Metal `[[texture(k)]]` and GLSL
    /// texture unit k; its sampler at `@binding(3 + 2k)` and `[[sampler(k)]]`.
    pub index: u32,
    /// The texture's WGSL name.
    pub texture: String,
    /// The sampler's WGSL name.
    pub sampler: String,
}

impl TextureSlot {
    pub fn texture_binding(&self) -> u32 {
        2 + 2 * self.index
    }

    pub fn sampler_binding(&self) -> u32 {
        3 + 2 * self.index
    }

    pub fn to_json(&self) -> Value {
        json!({
            "role": self.role.word(),
            "input": self.input,
            "index": self.index,
            "texture": { "name": self.texture, "binding": self.texture_binding() },
            "sampler": { "name": self.sampler, "binding": self.sampler_binding() },
        })
    }
}

/// What a host binding holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostResource {
    FrameUniforms,
    Params,
    Texture,
    Sampler,
}

impl HostResource {
    pub fn word(self) -> &'static str {
        match self {
            HostResource::FrameUniforms => "frame_uniforms",
            HostResource::Params => "params",
            HostResource::Texture => "texture",
            HostResource::Sampler => "sampler",
        }
    }

    pub fn wgsl_type(self) -> &'static str {
        match self {
            HostResource::FrameUniforms => "FrameUniforms",
            HostResource::Params => "Params",
            HostResource::Texture => "texture_2d<f32>",
            HostResource::Sampler => "sampler",
        }
    }

    /// What §3.3 puts at a group-0 binding: the frame at 0, the params at 1, then slot k's texture at
    /// 2 + 2k and its sampler at 3 + 2k.
    pub fn at_binding(binding: u32) -> HostResource {
        match binding {
            FRAME_BINDING => HostResource::FrameUniforms,
            PARAMS_BINDING => HostResource::Params,
            even if even % 2 == 0 => HostResource::Texture,
            _ => HostResource::Sampler,
        }
    }
}

/// One binding a pass's host fills, and where it lands on every target. Built from the pass's
/// [`HostLayout`] (its input list), so a pass binds as many texture slots as it has texture inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBinding {
    /// The `@binding` in `@group(0)`.
    pub binding: u32,
    /// The global's WGSL name.
    pub var_name: String,
    pub resource: HostResource,
    /// k for slot k's texture or sampler; the buffer index (0, 1) for the frame and params.
    pub index: u32,
    /// The slot's role, when the binding is a slot the layout made.
    pub role: Option<SlotRole>,
    /// The input that fills the slot.
    pub input: Option<String>,
}

impl HostBinding {
    pub fn frame() -> HostBinding {
        HostBinding {
            binding: FRAME_BINDING,
            var_name: "frame".to_string(),
            resource: HostResource::FrameUniforms,
            index: 0,
            role: None,
            input: None,
        }
    }

    pub fn params() -> HostBinding {
        HostBinding {
            binding: PARAMS_BINDING,
            var_name: "params".to_string(),
            resource: HostResource::Params,
            index: 1,
            role: None,
            input: None,
        }
    }

    /// A slot's texture and sampler.
    pub fn for_slot(slot: &TextureSlot) -> [HostBinding; 2] {
        let binding = |binding: u32, var_name: &str, resource: HostResource| HostBinding {
            binding,
            var_name: var_name.to_string(),
            resource,
            index: slot.index,
            role: Some(slot.role),
            input: Some(slot.input.clone()),
        };
        [
            binding(slot.texture_binding(), &slot.texture, HostResource::Texture),
            binding(slot.sampler_binding(), &slot.sampler, HostResource::Sampler),
        ]
    }

    /// The binding §3.3 makes of a group-0 resource a module declares, for a module compiled without
    /// a layout; `None` past [`MAX_TEXTURE_SLOTS`].
    pub fn by_rule(binding: u32, var_name: &str) -> Option<HostBinding> {
        let resource = HostResource::at_binding(binding);
        let index = match resource {
            HostResource::FrameUniforms | HostResource::Params => binding,
            HostResource::Texture => (binding - 2) / 2,
            HostResource::Sampler => (binding - 3) / 2,
        };
        if index >= MAX_TEXTURE_SLOTS {
            return None;
        }
        Some(HostBinding { binding, var_name: var_name.to_string(), resource, index, role: None, input: None })
    }

    pub fn wgsl_type(&self) -> &'static str {
        self.resource.wgsl_type()
    }

    /// The Metal buffer, texture or sampler index.
    pub fn msl_index(&self) -> u8 {
        // Below MAX_TEXTURE_SLOTS (16) for a slot, 0 or 1 for a buffer.
        self.index as u8
    }

    /// `buffer(0)`, `texture(2)`, `sampler(2)`.
    pub fn msl_attribute(&self) -> String {
        let space = match self.resource {
            HostResource::FrameUniforms | HostResource::Params => "buffer",
            HostResource::Texture => "texture",
            HostResource::Sampler => "sampler",
        };
        format!("{space}({})", self.index)
    }

    /// The name the WebGL host looks the binding up by in naga's GLSL ES: the frame's and the params'
    /// uniform blocks, and a texture's sampler uniform (`_group_0_binding_<b>_fs`). A sampler is
    /// folded into its texture, so it is looked up by its texture's name.
    pub fn glsl_name(&self) -> String {
        match self.resource {
            HostResource::FrameUniforms => GLSL_FRAME_BLOCK.to_string(),
            HostResource::Params => GLSL_PARAMS_BLOCK.to_string(),
            HostResource::Texture => format!("_group_{HOST_GROUP}_binding_{}_fs", self.binding),
            HostResource::Sampler => format!("_group_{HOST_GROUP}_binding_{}_fs", self.binding - 1),
        }
    }

    /// The uniform block binding point (0, 1) or texture unit (k) the WebGL host gives it.
    pub fn glsl_unit(&self) -> u8 {
        self.msl_index()
    }

    /// The SPIR-V `(DescriptorSet, Binding)`: naga keeps the WGSL group and binding.
    pub fn spirv_binding(&self) -> (u32, u32) {
        (HOST_GROUP, self.binding)
    }

    pub fn declaration(&self) -> String {
        match self.resource {
            HostResource::FrameUniforms | HostResource::Params => format!(
                "@group({HOST_GROUP}) @binding({}) var<uniform> {}: {};",
                self.binding,
                self.var_name,
                self.wgsl_type()
            ),
            HostResource::Texture | HostResource::Sampler => format!(
                "@group({HOST_GROUP}) @binding({}) var {}: {};",
                self.binding,
                self.var_name,
                self.wgsl_type()
            ),
        }
    }

    /// Where the binding lands on every target, and what fills it.
    pub fn to_json(&self) -> Value {
        let (set, binding) = self.spirv_binding();
        let slot = match self.resource {
            HostResource::Texture | HostResource::Sampler => Value::from(self.index),
            HostResource::FrameUniforms | HostResource::Params => Value::Null,
        };
        json!({
            "group": HOST_GROUP,
            "binding": self.binding,
            "name": self.var_name,
            "resource": self.resource.word(),
            "slot": slot,
            "role": self.role.map(SlotRole::word),
            "input": self.input,
            "wgsl_type": self.wgsl_type(),
            "msl": self.msl_attribute(),
            "glsl": self.glsl_name(),
            "glsl_unit": self.glsl_unit(),
            "spirv": { "descriptor_set": set, "binding": binding },
        })
    }
}

/// Everything the host binds for one pass: the frame uniforms, its `Params`, and a texture and
/// sampler for each input that takes a texture (and for its feedback).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLayout {
    pub params: ParamsLayout,
    /// The texture slots, in slot order.
    pub slots: Vec<TextureSlot>,
}

impl HostLayout {
    /// [`HostLayout::for_pass`] without feedback: a module manifest's layout.
    pub fn from_module(module: &ModuleView) -> Result<HostLayout, ShaderError> {
        HostLayout::for_pass(module, false)
    }

    /// One pass's layout from its params and its input list. Each input that takes a texture
    /// ([`SlotRole::for_input`]) gets a slot:
    /// - The first image is slot 0 (`source_tex`, `source_samp`) and the first mask slot 1
    ///   (`mask_tex`, `mask_samp`), where the starter modules bind them; neither slot moves when the
    ///   pass has no image or no mask.
    /// - Every other texture input takes the next slot from 2, in input order, named `<input>_tex`
    ///   and `<input>_samp`.
    /// - With `feedback`, the pass's own last frame takes the slot after them: `prev_tex`,
    ///   `prev_samp` ([`FEEDBACK_INPUT`]).
    pub fn for_pass(module: &ModuleView, feedback: bool) -> Result<HostLayout, ShaderError> {
        let params = ParamsLayout::from_params(&module.params)?;
        let mut slots: Vec<TextureSlot> = Vec::new();
        let mut next = 2u32;
        for input in &module.inputs {
            if feedback && input.id == FEEDBACK_INPUT {
                return Err(ShaderError::Layout(format!(
                    "Input \"{FEEDBACK_INPUT}\" clashes with the pass's feedback, which the host binds as \"{FEEDBACK_INPUT}\"."
                )));
            }
            let Some(role) = SlotRole::for_input(input) else { continue };
            let legacy = match role {
                SlotRole::Image => Some((0, "source_tex", "source_samp")),
                SlotRole::Mask => Some((1, "mask_tex", "mask_samp")),
                _ => None,
            };
            let slot = match legacy {
                Some((index, texture, sampler)) if !slots.iter().any(|slot| slot.index == index) => TextureSlot {
                    role,
                    input: input.id.clone(),
                    index,
                    texture: texture.to_string(),
                    sampler: sampler.to_string(),
                },
                _ => {
                    next += 1;
                    named_slot(role, &input.id, next - 1)?
                }
            };
            slots.push(slot);
        }
        if feedback {
            slots.push(named_slot(SlotRole::Feedback, FEEDBACK_INPUT, next)?);
        }
        slots.sort_by_key(|slot| slot.index);
        {
            let mut owners: HashMap<&str, &str> = HashMap::new();
            for slot in &slots {
                for name in [slot.texture.as_str(), slot.sampler.as_str()] {
                    if let Some(other) = owners.insert(name, slot.input.as_str()) {
                        return Err(ShaderError::Layout(format!(
                            "Inputs \"{other}\" and \"{}\" both bind as `{name}`.",
                            slot.input
                        )));
                    }
                }
            }
        }
        Ok(HostLayout { params, slots })
    }

    pub fn from_manifest_json(manifest: &Value) -> Result<HostLayout, ShaderError> {
        HostLayout::from_module(&ModuleView::from_json(manifest)?)
    }

    /// The layout of a typed manifest (`dotwork_runtime::schema::upgrade_legacy_module` and friends).
    pub fn from_manifest(manifest: &dotwork_runtime::schema::ModuleManifest) -> Result<HostLayout, ShaderError> {
        HostLayout::from_module(&ModuleView::from_manifest(manifest))
    }

    /// The first slot with a role.
    pub fn slot(&self, role: SlotRole) -> Option<&TextureSlot> {
        self.slots.iter().find(|slot| slot.role == role)
    }

    /// The slot an input fills.
    pub fn slot_for_input(&self, input: &str) -> Option<&TextureSlot> {
        self.slots.iter().find(|slot| slot.input == input)
    }

    /// Every binding the host fills for this pass, in binding order: the frame and the params, then
    /// each slot's texture and sampler.
    pub fn bindings(&self) -> Vec<HostBinding> {
        let mut bindings = vec![HostBinding::frame(), HostBinding::params()];
        for slot in &self.slots {
            bindings.extend(HostBinding::for_slot(slot));
        }
        bindings.sort_by_key(|binding| binding.binding);
        bindings
    }

    /// The binding at `@group(0) @binding(binding)`, if the host fills it for this pass.
    pub fn binding(&self, binding: u32) -> Option<HostBinding> {
        self.bindings().into_iter().find(|host| host.binding == binding)
    }

    /// The WGSL a kernel is compiled with, before its libs: the canonical `FrameUniforms`, `Params`,
    /// `VsOut`, the bindings and [`FRAME_HELPERS_WGSL`].
    pub fn prelude_wgsl(&self) -> String {
        let mut text = String::new();
        text.push_str("// Generated by dotwork-shader from the module manifest: what the host binds.\n");
        text.push_str(&FrameLayout::Canonical.wgsl_struct());
        text.push('\n');
        text.push_str(&self.params.wgsl_struct());
        text.push('\n');
        text.push_str("struct VsOut {\n    @builtin(position) pos: vec4<f32>,\n    @location(0) uv: vec2<f32>,\n}\n\n");
        for binding in self.bindings() {
            text.push_str(&binding.declaration());
            text.push('\n');
        }
        text.push('\n');
        text.push_str(FRAME_HELPERS_WGSL);
        text
    }

    /// The params and slots the pass's inputs make, and the bindings the host fills for them. The
    /// frame isn't here: it depends on the compiled module ([`FrameLayout`]).
    pub fn to_json(&self) -> Value {
        let slots: Vec<Value> = self.slots.iter().map(TextureSlot::to_json).collect();
        let bindings: Vec<Value> = self.bindings().iter().map(HostBinding::to_json).collect();
        json!({
            "params": self.params.to_json(),
            "slots": slots,
            "bindings": bindings,
        })
    }
}

/// Slot `index` for a texture input that isn't the first image or mask: `<input>_tex`, `<input>_samp`.
fn named_slot(role: SlotRole, input: &str, index: u32) -> Result<TextureSlot, ShaderError> {
    if index >= MAX_TEXTURE_SLOTS {
        return Err(ShaderError::Layout(format!(
            "Input \"{input}\" would be texture slot {index}; a pass binds at most {MAX_TEXTURE_SLOTS} (slots 0 and \
             1 are the image's and the mask's)."
        )));
    }
    let name = |suffix: &str| {
        wgsl_member_name(&format!("{input}_{suffix}")).map_err(|reason| {
            ShaderError::Layout(format!("Input \"{input}\" can't name a WGSL texture or sampler: {reason}."))
        })
    };
    Ok(TextureSlot { role, input: input.to_string(), index, texture: name("tex")?, sampler: name("samp")? })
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
    use std::collections::BTreeMap;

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
        assert_eq!(layout.size as usize, dotwork_runtime::core::ParamsLayout::from_params(&[]).byte_size);
    }

    /// dotwork-core params with the ids and types of `list`.
    fn core_params(list: &[(&str, &str)]) -> Vec<dotwork_runtime::core::Param> {
        list.iter()
            .map(|(id, kind)| {
                let default = match *kind {
                    "number" => json!(0.5),
                    "bool" => json!(true),
                    "choice" => json!("b"),
                    "vec2" => json!([0.25, 0.75]),
                    "color" => json!("#ff8000"),
                    _ => json!("seed"),
                };
                let param = json!({ "id": id, "type": kind, "default": default, "options": ["a", "b"] });
                serde_json::from_value(param).unwrap()
            })
            .collect()
    }

    #[test]
    fn params_take_dotwork_cores_lanes() {
        let lists: [&[(&str, &str)]; 4] = [
            &[],
            &[("a", "number"), ("ink", "color"), ("b", "bool"), ("c", "choice")],
            &[("a", "number"), ("p", "vec2"), ("ink", "color"), ("on", "bool"), ("seed", "seed"), ("r", "choice")],
            &[("p", "vec2"), ("q", "vec2"), ("a", "number"), ("ink", "color"), ("b", "number"), ("c", "number"), ("e", "vec2")],
        ];
        for list in lists {
            let shader = ParamsLayout::from_params(&params(list)).unwrap().packed();
            let core = dotwork_runtime::core::ParamsLayout::from_params(&core_params(list));
            let ours: Vec<(&str, u32, Option<PackedFieldKind>)> =
                shader.params.iter().map(|param| (param.param.as_str(), param.offset, param.ty.packed_kind())).collect();
            let theirs: Vec<(&str, u32, Option<PackedFieldKind>)> =
                core.fields.iter().map(|field| (field.param_id.as_str(), field.byte_offset as u32, Some(field.kind))).collect();
            assert_eq!(ours, theirs, "{list:?}");
            assert_eq!(shader.size as usize, core.byte_size, "{list:?}");
        }

        // What core's packer writes lands in the shader's fields.
        let list = [("a", "number"), ("p", "vec2"), ("ink", "color"), ("on", "bool")];
        let layout = ParamsLayout::from_params(&params(&list)).unwrap();
        let core_list = core_params(&list);
        let core = dotwork_runtime::core::ParamsLayout::from_params(&core_list);
        let mut bytes = vec![0u8; layout.size as usize];
        assert_eq!(core.pack_into(&core_list, &BTreeMap::new(), &mut bytes), Some(layout.size as usize));
        let lane = |at: u32| f32::from_le_bytes(bytes[at as usize..at as usize + 4].try_into().unwrap());
        let at = |id: &str| layout.field(id).unwrap().offset;
        assert_eq!(lane(at("a")), 0.5);
        assert_eq!([lane(at("p")), lane(at("p") + 4)], [0.25, 0.75]);
        assert_eq!([lane(at("ink")), lane(at("ink") + 8), lane(at("ink") + 12)], [1.0, 0.0, 1.0]);
        assert_eq!(lane(at("on")), 1.0);
    }

    #[test]
    fn the_frame_is_dotwork_cores_frame_uniforms() {
        let frame = FrameUniforms {
            resolution: [1080.0, 1350.0],
            backing_scale: 2.0,
            mm_per_px: 0.25,
            ambient_secs: 12.5,
            cue_secs: 0.75,
            transition_secs: 0.4,
            calm: 1.0,
            aspect: 0.8,
            y_sign: -1.0,
            frame_index: 42,
            _pad0: 7,
        };
        let bytes = frame.to_le_bytes();
        assert_eq!(bytes.len() as u32, FRAME_SIZE);
        let word = |at: u32| -> [u8; 4] { bytes[at as usize..at as usize + 4].try_into().unwrap() };
        let floats: [(&str, &[f32]); 9] = [
            ("resolution", &[1080.0, 1350.0]),
            ("backing_scale", &[2.0]),
            ("mm_per_px", &[0.25]),
            ("ambient_secs", &[12.5]),
            ("cue_secs", &[0.75]),
            ("transition_secs", &[0.4]),
            ("calm", &[1.0]),
            ("aspect", &[0.8]),
            ("y_sign", &[-1.0]),
        ];
        for (name, values) in floats {
            let field = FrameLayout::Canonical.field(name).unwrap();
            assert_eq!(field.ty.size() as usize, 4 * values.len(), "{name}");
            for (i, value) in values.iter().enumerate() {
                assert_eq!(f32::from_le_bytes(word(field.offset + 4 * i as u32)), *value, "{name}");
            }
        }
        for (name, value) in [("frame_index", 42), ("_pad0", 7)] {
            let field = FrameLayout::Canonical.field(name).unwrap();
            assert_eq!(field.ty, FieldType::U32, "{name}");
            assert_eq!(u32::from_le_bytes(word(field.offset)), value, "{name}");
        }
        assert_eq!(LEGACY_FRAME_SIZE as usize, offset_of!(FrameUniforms, aspect));
        assert_eq!(FrameLayout::Legacy.size(), 32);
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
    fn the_canonical_frame_is_the_legacy_frame_then_aspect_y_sign_and_frame_index() {
        let layout: Vec<(&str, &str, u32)> =
            FRAME_FIELDS.iter().map(|field| (field.name, field.ty.wgsl(), field.offset)).collect();
        assert_eq!(
            layout,
            [
                ("resolution", "vec2<f32>", 0),
                ("backing_scale", "f32", 8),
                ("mm_per_px", "f32", 12),
                ("ambient_secs", "f32", 16),
                ("cue_secs", "f32", 20),
                ("transition_secs", "f32", 24),
                ("calm", "f32", 28),
                ("aspect", "f32", 32),
                ("y_sign", "f32", 36),
                ("frame_index", "u32", 40),
                ("_pad0", "u32", 44),
            ]
        );
        assert_eq!(FRAME_SIZE, 48);
        assert_eq!(&FRAME_FIELDS[..7], &LEGACY_FRAME_FIELDS[..]);
        assert_eq!(LEGACY_FRAME_SIZE, 32);
        for layout in FrameLayout::ALL {
            // Each field starts where the last ended, at its own alignment, and the struct ends at its size.
            let mut end = 0;
            for field in layout.fields() {
                assert_eq!(field.offset % field.ty.align(), 0, "{}", field.name);
                assert_eq!(field.offset, end, "{}", field.name);
                end = field.offset + field.ty.size();
            }
            assert_eq!(end, layout.size());
        }
        assert!(FrameLayout::Canonical.wgsl_struct().contains("    frame_index: u32,\n    _pad0: u32,\n}"));
    }

    #[test]
    fn y_sign_is_up_on_gles_and_down_elsewhere() {
        let signs: Vec<(&str, f32)> = ShaderTarget::ALL.iter().map(|target| (target.name(), target.y_sign())).collect();
        assert_eq!(signs, [("wgsl", -1.0), ("metal_msl", -1.0), ("glsl_es300", 1.0), ("spirv", -1.0)]);
        assert_eq!(FrameLayout::Canonical.y_sign(ShaderTarget::GlslEs300), Some(1.0));
        assert_eq!(FrameLayout::Legacy.y_sign(ShaderTarget::MetalMsl), None);
        let json = FrameLayout::Canonical.to_json();
        assert_eq!(json["size"], 48);
        assert_eq!(json["y_sign"], json!({ "wgsl": -1.0, "metal_msl": -1.0, "glsl_es300": 1.0, "spirv": -1.0 }));
        assert_eq!(json["fields"][9], json!({ "name": "frame_index", "type": "u32", "offset": 40, "size": 4 }));
        assert_eq!(FrameLayout::Legacy.to_json()["y_sign"], Value::Null);
    }

    #[test]
    fn the_packed_layout_lists_params_with_offsets_and_kinds() {
        let layout = ParamsLayout::from_params(&params(&[
            ("a", "number"),
            ("p", "vec2"),
            ("ink", "color"),
            ("on", "bool"),
            ("q", "vec3"),
            ("r", "choice"),
            ("seed", "seed"),
        ]))
        .unwrap();
        let packed = layout.packed();
        let table: Vec<(&str, &str, &str, u32)> =
            packed.params.iter().map(|param| (param.param.as_str(), param.kind.as_str(), param.ty.wgsl(), param.offset)).collect();
        assert_eq!(
            table,
            [
                ("a", "number", "f32", 0),
                ("p", "vec2", "vec2<f32>", 8),
                ("ink", "color", "vec4<f32>", 16),
                ("on", "bool", "f32", 32),
                ("q", "vec3", "vec3<f32>", 48),
                ("r", "choice", "f32", 60),
                ("seed", "seed", "vec4<f32>", 64),
            ]
        );
        assert_eq!(packed.size, 80);
        assert_eq!(packed.size, layout.size);
        let json = packed.to_json();
        assert_eq!(json["packing"], "std140");
        assert_eq!(json["params"][2], json!({ "param": "ink", "kind": "color", "type": "vec4<f32>", "offset": 16, "size": 16 }));
        // Every param field is listed, at its field's offset; pads aren't.
        for field in &layout.fields {
            match &field.param {
                Some(id) => assert_eq!(packed.param(id).map(|param| param.offset), Some(field.offset)),
                None => assert!(packed.params.iter().all(|param| param.offset != field.offset)),
            }
        }
    }

    /// Source image, mask, an overlay pass's surface, a video and a second image.
    fn five_inputs() -> ModuleView {
        ModuleView::from_json(&json!({
            "inputs": [
                { "id": "overlay", "kind": "surface", "port": "surface" },
                { "id": "source", "kind": "image", "port": "surface" },
                { "id": "tap", "kind": "trigger" },
                { "id": "clip", "kind": "video" },
                { "id": "mask", "type": "mask" },
                { "id": "headline", "kind": "text", "port": "surface" },
                { "id": "paper", "kind": "image" }
            ],
            "params": [{ "id": "gain", "type": "number" }]
        }))
        .unwrap()
    }

    fn slot_table(layout: &HostLayout) -> Vec<(u32, &str, &str, &str, &str)> {
        layout
            .slots
            .iter()
            .map(|slot| (slot.index, slot.role.word(), slot.input.as_str(), slot.texture.as_str(), slot.sampler.as_str()))
            .collect()
    }

    #[test]
    fn every_texture_input_and_the_feedback_get_a_slot() {
        let layout = HostLayout::for_pass(&five_inputs(), true).unwrap();
        assert_eq!(
            slot_table(&layout),
            [
                (0, "image", "source", "source_tex", "source_samp"),
                (1, "mask", "mask", "mask_tex", "mask_samp"),
                (2, "surface", "overlay", "overlay_tex", "overlay_samp"),
                (3, "video", "clip", "clip_tex", "clip_samp"),
                (4, "image", "paper", "paper_tex", "paper_samp"),
                (5, "feedback", "prev", "prev_tex", "prev_samp"),
            ]
        );
        assert_eq!(layout.bindings().len(), 2 + 2 * 6);
        let prev = layout.slot(SlotRole::Feedback).unwrap();
        assert_eq!((prev.texture_binding(), prev.sampler_binding()), (2 + 2 * 5, 3 + 2 * 5));
        assert_eq!(layout.slot_for_input("clip").map(|slot| slot.index), Some(3));
        assert_eq!(layout.slot_for_input("headline"), None);
        assert_eq!(layout.slot_for_input("tap"), None);
        let prelude = layout.prelude_wgsl();
        assert!(prelude.contains("@group(0) @binding(8) var clip_tex: texture_2d<f32>;"));
        assert!(prelude.contains("@group(0) @binding(13) var prev_samp: sampler;"));

        // Without feedback there is no prev; the other slots stay where they were.
        let still = HostLayout::for_pass(&five_inputs(), false).unwrap();
        assert_eq!(slot_table(&still), slot_table(&layout)[..5]);
    }

    #[test]
    fn bindings_follow_the_binding_rule_on_every_target() {
        // §3.3: frame at buffer(0), params at buffer(1), slot k's texture at binding 2 + 2k is texture(k)
        // and its sampler at 3 + 2k is sampler(k); GLSL looks the texture up as
        // `_group_0_binding_<2+2k>_fs` on unit k; SPIR-V keeps the group and binding.
        let layout = HostLayout::for_pass(&five_inputs(), true).unwrap();
        let bindings = layout.bindings();
        assert_eq!(bindings.iter().map(|binding| binding.binding).collect::<Vec<_>>(), (0..14).collect::<Vec<_>>());
        for binding in &bindings {
            let b = binding.binding;
            let (msl, glsl, unit) = match binding.resource {
                HostResource::FrameUniforms => ("buffer(0)".to_string(), GLSL_FRAME_BLOCK.to_string(), 0),
                HostResource::Params => ("buffer(1)".to_string(), GLSL_PARAMS_BLOCK.to_string(), 1),
                HostResource::Texture => (format!("texture({})", (b - 2) / 2), format!("_group_0_binding_{b}_fs"), (b - 2) / 2),
                HostResource::Sampler => {
                    (format!("sampler({})", (b - 3) / 2), format!("_group_0_binding_{}_fs", b - 1), (b - 3) / 2)
                }
            };
            assert_eq!(binding.resource, HostResource::at_binding(b), "{}", binding.var_name);
            assert_eq!(binding.msl_attribute(), msl, "{}", binding.var_name);
            assert_eq!(binding.glsl_name(), glsl, "{}", binding.var_name);
            assert_eq!(u32::from(binding.glsl_unit()), unit, "{}", binding.var_name);
            assert_eq!(binding.spirv_binding(), (0, b));
            assert_eq!(HostBinding::by_rule(b, &binding.var_name).map(|rule| rule.msl_attribute()), Some(msl));
        }
        let clip = layout.binding(9).unwrap();
        assert_eq!(
            clip.to_json(),
            json!({
                "group": 0, "binding": 9, "name": "clip_samp", "resource": "sampler", "slot": 3, "role": "video",
                "input": "clip", "wgsl_type": "sampler", "msl": "sampler(3)", "glsl": "_group_0_binding_8_fs",
                "glsl_unit": 3, "spirv": { "descriptor_set": 0, "binding": 9 }
            })
        );
        assert_eq!(layout.binding(1).unwrap().to_json()["slot"], Value::Null);
        assert_eq!(layout.binding(14), None);
        assert_eq!(HostBinding::by_rule(2 + 2 * MAX_TEXTURE_SLOTS, "late"), None);
    }

    #[test]
    fn the_first_image_and_mask_keep_the_starter_bindings() {
        let manifest = json!({
            "inputs": [{ "id": "source", "kind": "image" }, { "id": "mask", "kind": "mask" }, { "id": "tap", "kind": "trigger" }],
            "params": []
        });
        let layout = HostLayout::from_manifest_json(&manifest).unwrap();
        let bindings: Vec<(u32, String)> =
            layout.bindings().into_iter().map(|binding| (binding.binding, binding.var_name)).collect();
        let names = ["frame", "params", "source_tex", "source_samp", "mask_tex", "mask_samp"];
        assert_eq!(bindings, names.iter().enumerate().map(|(b, name)| (b as u32, name.to_string())).collect::<Vec<_>>());
        let prelude = layout.prelude_wgsl();
        assert!(prelude.contains("@group(0) @binding(2) var source_tex: texture_2d<f32>;"));
        assert!(prelude.contains("@group(0) @binding(5) var mask_samp: sampler;"));

        // A mask with no image stays at 4 and 5; a surface then takes slot 2, not the image's slot 0.
        let manifest = json!({ "inputs": [{ "id": "matte", "kind": "mask" }, { "id": "under", "port": "surface" }] });
        let layout = HostLayout::from_manifest_json(&manifest).unwrap();
        assert_eq!(
            slot_table(&layout),
            [(1, "mask", "matte", "mask_tex", "mask_samp"), (2, "surface", "under", "under_tex", "under_samp")]
        );
        assert_eq!(layout.binding(2), None);
    }

    #[test]
    fn clashing_or_too_many_slots_are_errors() {
        let error = |manifest: Value, feedback: bool| {
            HostLayout::for_pass(&ModuleView::from_json(&manifest).unwrap(), feedback).unwrap_err().to_string()
        };
        assert_eq!(
            error(json!({ "inputs": [{ "id": "prev", "kind": "surface" }] }), true),
            "Input \"prev\" clashes with the pass's feedback, which the host binds as \"prev\"."
        );
        assert_eq!(
            error(json!({ "inputs": [{ "id": "source", "kind": "surface" }, { "id": "a", "kind": "image" }] }), false),
            "Inputs \"a\" and \"source\" both bind as `source_tex`."
        );
        let many: Vec<Value> = (0..14).map(|n| json!({ "id": format!("s{n}"), "kind": "surface" })).collect();
        assert!(HostLayout::for_pass(&ModuleView::from_json(&json!({ "inputs": many })).unwrap(), false).is_ok());
        assert_eq!(
            error(json!({ "inputs": many }), true),
            "Input \"prev\" would be texture slot 16; a pass binds at most 16 (slots 0 and 1 are the image's and the \
             mask's)."
        );
        assert_eq!(
            error(json!({ "inputs": [{ "id": "_", "kind": "video" }] }), false),
            "Input \"_\" can't name a WGSL texture or sampler: \"__tex\" starts with two underscores, which WGSL keeps \
             for itself."
        );
    }

    #[test]
    fn a_kernel_prelude_declares_the_canonical_frame_and_the_helpers() {
        let layout = HostLayout::from_manifest_json(&json!({ "params": [{ "id": "gain", "type": "number" }] })).unwrap();
        let prelude = layout.prelude_wgsl();
        assert!(prelude.contains(&FrameLayout::Canonical.wgsl_struct()));
        assert!(prelude.contains("    return vec2<f32>(dpdx(v), dpdy(v) * frame.y_sign);"));
        assert!(prelude.contains("    return dpdy(v) * frame.y_sign;"));
        assert!(prelude.ends_with(FRAME_HELPERS_WGSL));
    }
}

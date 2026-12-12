//! `dotwork-shader`: turns write-once WGSL modules and `dotwork.skin/v1` passes into what hosts load.
//!
//! - **Write-once WGSL modules and skin passes** (`docs/skin-dsl-and-springs.md` §3).
//!   [`compile_pass`] (one [`ShaderPass`]) and [`compile_wgsl`] take either a *kernel* (helpers plus
//!   `fn shade(uv: vec2<f32>) -> vec4<f32>`) or a *complete* module.
//!   - A kernel gets the host prelude generated from the pass's params and inputs: the canonical
//!     48-byte `FrameUniforms` ([`FrameLayout`]), a std140 `Params` struct, a texture and sampler for
//!     each texture input and for feedback (`prev`), `lt_dpdy` / `lt_grad`, and the `vs_main` /
//!     `fs_main` entry points.
//!   - The compiler links `lt::` libs from the spice drawer, then parses and validates the result
//!     with naga.
//!   - It checks the resources against the pass's [`HostLayout`] (a complete module may declare the
//!     legacy 32-byte frame), then writes the targets a [`TargetSet`] selects, bound by the pass's
//!     explicit binding map ([`HostBinding`]): WGSL (WebGPU), GLSL ES 3.00 with
//!     `precision highp float; precision highp int;` (WebGL 2 and Android's OpenGL ES fallback),
//!     MSL 2.4 (iOS and macOS) and SPIR-V 1.0 words (Vulkan on Android), the last checked with
//!     [`read_spirv`].
//!   - [`CompiledShader::to_shader_bundle_json`] is the artifact: the targets with the frame layout,
//!     the [`PackedLayout`] and the binding map, all from one compile.
//!
//! Raw JSON in and out is [`serde_json::Value`]. The typed view ([`ModuleView`]) reads
//! only the fields this crate needs. A `dotwork-schema` value serialised with `serde_json::to_value`
//! reads the same as the file on disk.


mod error;
mod ident;
mod source_text;

pub mod manifest;
pub mod portable_gpu;
pub mod reflect;
pub mod spices;
pub mod spirv;
pub mod wgsl_compiler;
pub mod wgsl_layout;

pub use error::{Diagnostic, ShaderError, SpiceNameProblem};
pub use ident::{metal_identifier, wgsl_member_name};
pub use manifest::{InputView, ModuleView, ParamView, TargetView};
pub use portable_gpu::{
    attach_portable_gpu_scene, compile_brushwork_portable_gpu, compile_instance_layout,
    compile_portable_gpu_engine_dir, compile_portable_gpu_engine_files, compile_portable_gpu_pass,
    validate_portable_gpu_wgsl,
    BRUSHWORK_MAX_INSTANCES, BRUSHWORK_PRESENT_WGSL, BRUSHWORK_STROKES_WGSL,
    CompiledInstanceAttribute, CompiledInstanceLayout, CompiledPortableGpuPass, InstanceFieldSpec,
    InstanceFormat, PortableAssetTextureSpec, PortableBlendMode, PortableGpuDiagnostic,
    PortableGpuPassRequest, PortableLoadOp, PortableTextureColorSpace, PortableTextureFilter,
    PortableTextureWrap, ReflectedUniformBlock, ReflectedUniformField, MAX_PORTABLE_TEXTURE_DIM,
    MAX_PORTABLE_VARYINGS, MAX_PORTABLE_VERTEX_ATTRIBS, METAL_INSTANCE_BUFFER_INDEX,
    PORTABLE_GPU_PROFILE_VERSION,
};
pub use reflect::{reflect_wgsl, ReflectedEntryPoint, ReflectedLocation, ReflectedMember, ReflectedResource, Reflection};
pub use spices::{ResolvedSpice, SourceFiles, SpiceLang};
pub use spirv::{
    read_spirv, spirv_bytes, SpirvBinding, SpirvEntryPoint, SpirvInfo, SPIRV_MAGIC, SPIRV_VERSION,
    VULKAN_BASELINE_CAPABILITIES,
};
pub use wgsl_compiler::{
    assemble_wgsl, compile_module_dir, compile_module_source, compile_pass, compile_wgsl, enforce_highp,
    glsl_binding_map, msl_binding_map, AssembledWgsl, CompiledShader, LibLink, LibStatus, ShaderPass, SourceSegment,
    TargetSet, WgslInput, WgslMode, GLSL_PRECISION, MSL_VERSION,
};
pub use wgsl_layout::{
    FieldType, FrameField, FrameLayout, HostBinding, HostLayout, HostResource, PackedLayout, PackedParam, ParamsField,
    ParamsLayout, ShaderTarget, SlotRole, TextureSlot, ENTRY_POINTS_WGSL, FEEDBACK_INPUT, FRAME_BINDING, FRAME_FIELDS,
    FRAME_HELPERS_WGSL, FRAME_SIZE, GLSL_FRAME_BLOCK, GLSL_PARAMS_BLOCK, HOST_GROUP, LEGACY_FRAME_FIELDS,
    LEGACY_FRAME_SIZE, MAX_TEXTURE_SLOTS, PARAMS_BINDING, PARAMS_PACKING,
};

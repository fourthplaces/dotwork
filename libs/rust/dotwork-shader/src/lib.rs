//! `dotwork-shader`: turns shader source into what the hosts load.
//!
//! - **Metal looks** (LayerThing). [`MetalSource`] builds the single Metal source string the app hands to
//!   `makeLibrary(source:options:)`. It follows the calling convention in
//!   `designers/layerthing-macos/docs/CONTRACT.md`: the prelude, the generated `struct LTDials`, the
//!   spices in order, then the look's own file, with `#line` marks. It ports `MetalSource.swift` and
//!   keeps its error sentences.
//! - **Write-once WGSL modules** (Dotwork render modules). [`compile_wgsl`] takes either a *kernel*
//!   (helpers plus `fn shade(uv: vec2<f32>) -> vec4<f32>`) or a *complete* module.
//!   - A kernel gets the host prelude generated from the module manifest: `FrameUniforms`, a `Params`
//!     struct packed from the manifest's params, texture and sampler slots for its image and mask
//!     inputs, and the `vs_main` / `fs_main` entry points.
//!   - The compiler links `lt::` libs from the spice drawer, then parses and validates the result
//!     with naga.
//!   - It checks the resources against the host contract (`libs/render-host`), then writes the
//!     targets a [`TargetSet`] selects, bound the way the hosts bind them: WGSL (WebGPU), GLSL ES 3.00
//!     with `precision highp float; precision highp int;` (WebGL 2 and Android's OpenGL ES
//!     fallback), MSL 2.4 (iOS and macOS) and SPIR-V 1.0 words (Vulkan on Android), the last checked
//!     with [`read_spirv`].
//!
//! Raw JSON in and out is [`serde_json::Value`]. The typed views ([`LookView`], [`ModuleView`]) read
//! only the fields this crate needs. A `dotwork-schema` value serialised with `serde_json::to_value`
//! reads the same as the file on disk.

#![forbid(unsafe_code)]

mod error;
mod ident;
mod source_text;

pub mod look;
pub mod manifest;
pub mod metal_source;
pub mod reflect;
pub mod spices;
pub mod spirv;
pub mod wgsl_compiler;
pub mod wgsl_layout;

pub use error::{Diagnostic, ShaderError, SpiceNameProblem};
pub use ident::{metal_identifier, wgsl_member_name};
pub use look::{DialView, LookView, OutputView};
pub use manifest::{InputView, ModuleView, ParamView, TargetView};
pub use metal_source::{LtDialSlot, MetalBuild, MetalSource};
pub use reflect::{reflect_wgsl, ReflectedEntryPoint, ReflectedLocation, ReflectedMember, ReflectedResource, Reflection};
pub use spices::{ResolvedSpice, SpiceLang};
pub use spirv::{
    read_spirv, spirv_bytes, SpirvEntryPoint, SpirvInfo, SPIRV_MAGIC, SPIRV_VERSION, VULKAN_BASELINE_CAPABILITIES,
};
pub use wgsl_compiler::{
    assemble_wgsl, compile_module_dir, compile_module_source, compile_wgsl, enforce_highp, AssembledWgsl,
    CompiledShader, LibLink, LibStatus, SourceSegment, TargetSet, WgslInput, WgslMode, GLSL_PRECISION, MSL_VERSION,
};
pub use wgsl_layout::{
    host_slot, FieldType, FrameField, HostLayout, HostResource, HostSlot, ParamsField, ParamsLayout, SlotRole,
    TextureSlot, ENTRY_POINTS_WGSL, FRAME_FIELDS, FRAME_SIZE, HOST_GROUP, HOST_SLOTS,
};

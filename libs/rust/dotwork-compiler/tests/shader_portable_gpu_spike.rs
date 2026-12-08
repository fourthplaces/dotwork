//! Wave 0 Naga v24 technical spike for `portable-gpu` instanced vertex+fragment shaders.
//!
//! Proves BEFORE freezing Wave 1's artifact schema that Naga v24 cleanly compiles a realistic
//! painterly instanced WGSL pass (vertex-index quad + per-instance f32x2/f32/vec4/u32 attributes +
//! std140 uniforms with vec3 alignment + static asset texture + rgba16float feedback texture) to:
//!   - Metal MSL 2.4 (`vs_main` + `fs_main`, `[[attribute(0..3)]]`, separate uniform bindings)
//!   - GLSL ES 3.00 Vertex & Fragment (`#version 300 es`, matching `_vs2fs_location*` varyings,
//!     `layout(location = N)` vertex inputs, `ADJUST_COORDINATE_SPACE` Y-flip, `highp` precision)
//!   - Reflected std140 uniform layout via `naga::proc::Layouter`
//!   - Exact `naga_vs_first_instance` behavior when `@builtin(instance_index)` is present vs absent

use std::collections::BTreeMap;

use naga::back::{glsl, msl};
use naga::front::wgsl;
use naga::proc::{BoundsCheckPolicies, Layouter};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Module, ResourceBinding, ShaderStage};

const INSTANCED_PAINTERLY_WGSL: &str = r#"
struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
    dpr: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

struct Params {
    tint: vec3<f32>,
    wetness: f32,
    grain_scale: f32,
    _pad0: vec3<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: Params;
@group(0) @binding(2) var brush_tex: texture_2d<f32>;
@group(0) @binding(3) var brush_sampler: sampler;
@group(0) @binding(4) var prev_tex: texture_2d<f32>;
@group(0) @binding(5) var prev_sampler: sampler;

struct InstanceIn {
    @location(0) pos: vec2<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) seed: u32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) screen_uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) seed: u32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    inst: InstanceIn,
) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let corner = corners[vid];
    let world_px = inst.pos + corner * inst.radius;
    let ndc = vec2<f32>(
        (world_px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world_px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );
    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_uv = corner * 0.5 + vec2<f32>(0.5, 0.5);
    out.screen_uv = world_px / max(frame.resolution, vec2<f32>(1.0, 1.0));
    out.color = inst.color;
    out.seed = inst.seed;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tip = textureSample(brush_tex, brush_sampler, in.local_uv * params.grain_scale);
    let prev = textureSample(prev_tex, prev_sampler, in.screen_uv);
    let seed_jitter = f32(in.seed & 255u) / 255.0;
    let dab_rgb = in.color.rgb * params.tint * (0.9 + 0.1 * seed_jitter);
    let alpha = clamp(in.color.a * tip.r, 0.0, 1.0);
    let mixed = mix(prev.rgb, dab_rgb, alpha * (1.0 - params.wetness * 0.5));
    return vec4<f32>(mixed, max(prev.a, alpha));
}
"#;

const WITH_INSTANCE_INDEX_WGSL: &str = r#"
@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
    @location(0) pos: vec2<f32>,
) -> @builtin(position) vec4<f32> {
    let offset = f32(iid) * 0.01 + f32(vid) * 0.001;
    return vec4<f32>(pos + vec2<f32>(offset, 0.0), 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.5, 0.25, 1.0);
}
"#;

fn parse_and_validate(src: &str) -> (Module, naga::valid::ModuleInfo) {
    let module = wgsl::parse_str(src).expect("WGSL parse must succeed");
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).expect("Naga validation must succeed");
    (module, info)
}

fn build_msl_resources() -> msl::BindingMap {
    let mut map = msl::BindingMap::new();
    // Uniform buffers: buffer(0), buffer(1)
    // Reserve buffer(16..31) for vertex/instance buffers so they never collide with uniforms.
    map.insert(
        ResourceBinding { group: 0, binding: 0 },
        msl::BindTarget { buffer: Some(0), ..Default::default() },
    );
    map.insert(
        ResourceBinding { group: 0, binding: 1 },
        msl::BindTarget { buffer: Some(1), ..Default::default() },
    );
    map.insert(
        ResourceBinding { group: 0, binding: 2 },
        msl::BindTarget { texture: Some(0), ..Default::default() },
    );
    map.insert(
        ResourceBinding { group: 0, binding: 3 },
        msl::BindTarget { sampler: Some(msl::BindSamplerTarget::Resource(0)), ..Default::default() },
    );
    map.insert(
        ResourceBinding { group: 0, binding: 4 },
        msl::BindTarget { texture: Some(1), ..Default::default() },
    );
    map.insert(
        ResourceBinding { group: 0, binding: 5 },
        msl::BindTarget { sampler: Some(msl::BindSamplerTarget::Resource(1)), ..Default::default() },
    );
    map
}

fn build_glsl_bindings() -> glsl::BindingMap {
    let mut map = glsl::BindingMap::new();
    for binding in 0..6 {
        map.insert(ResourceBinding { group: 0, binding }, binding as u8);
    }
    map
}

fn emit_glsl_stage(
    module: &Module,
    info: &naga::valid::ModuleInfo,
    stage: ShaderStage,
    entry: &str,
    flags: glsl::WriterFlags,
    bindings: glsl::BindingMap,
) -> (String, glsl::ReflectionInfo) {
    let options = glsl::Options {
        version: glsl::Version::Embedded { version: 300, is_webgl: true },
        writer_flags: flags,
        binding_map: bindings,
        ..Default::default()
    };
    let pipeline = glsl::PipelineOptions {
        shader_stage: stage,
        entry_point: entry.to_string(),
        multiview: None,
    };
    let mut out = String::new();
    let mut writer = glsl::Writer::new(
        &mut out,
        module,
        info,
        &options,
        &pipeline,
        BoundsCheckPolicies::default(),
    )
    .expect("GLSL writer init must succeed");
    let refl = writer.write().expect("GLSL write must succeed");
    (out, refl)
}

#[test]
fn spike_portable_gpu_instanced_msl_and_glsl_es300() {
    let (module, info) = parse_and_validate(INSTANCED_PAINTERLY_WGSL);

    // 1. Verify Naga Layouter reflects std140 uniform offsets accurately (vec3 alignment!).
    let mut layouter = Layouter::default();
    layouter.update(module.to_ctx()).expect("layouter update");
    let params_ty = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("Params"))
        .expect("Params struct type")
        .0;
    let params_layout = layouter[params_ty];
    assert_eq!(params_layout.alignment, naga::proc::Alignment::from_width(16));
    assert_eq!(params_layout.size, 48, "Params (vec3+f32+f32+vec3) must pad to 48 bytes");

    // 2. Emit Metal MSL 2.4 for both vertex & fragment stages.
    let resources = build_msl_resources();
    let per_entry_point_map: BTreeMap<String, msl::EntryPointResources> = module
        .entry_points
        .iter()
        .map(|ep| {
            (
                ep.name.clone(),
                msl::EntryPointResources { resources: resources.clone(), ..Default::default() },
            )
        })
        .collect();
    let msl_opts = msl::Options {
        lang_version: (2, 4),
        per_entry_point_map,
        fake_missing_bindings: false,
        ..Default::default()
    };
    let (msl_src, msl_info) =
        msl::write_string(&module, &info, &msl_opts, &msl::PipelineOptions::default())
            .expect("MSL write must succeed");

    // Confirm entry-point names and stage_in attributes 0..3 exist, and uniforms bind to buffer(0)/buffer(1).
    assert_eq!(msl_info.entry_point_names.len(), 2);
    assert!(msl_src.contains("[[attribute(0)]]"), "MSL missing attribute(0):\n{msl_src}");
    assert!(msl_src.contains("[[attribute(1)]]"), "MSL missing attribute(1):\n{msl_src}");
    assert!(msl_src.contains("[[attribute(2)]]"), "MSL missing attribute(2):\n{msl_src}");
    assert!(msl_src.contains("[[attribute(3)]]"), "MSL missing attribute(3):\n{msl_src}");
    assert!(msl_src.contains("[[buffer(0)]]"), "MSL missing uniform buffer(0):\n{msl_src}");
    assert!(msl_src.contains("[[buffer(1)]]"), "MSL missing uniform buffer(1):\n{msl_src}");
    assert!(msl_src.contains("[[texture(0)]]"), "MSL missing static asset texture(0):\n{msl_src}");
    assert!(msl_src.contains("[[texture(1)]]"), "MSL missing feedback texture(1):\n{msl_src}");

    // 3. Emit GLSL ES 3.00 VERTEX shader (with INCLUDE_UNUSED_ITEMS + ADJUST_COORDINATE_SPACE).
    let flags = glsl::WriterFlags::INCLUDE_UNUSED_ITEMS | glsl::WriterFlags::ADJUST_COORDINATE_SPACE;
    let (vs_glsl, vs_refl) = emit_glsl_stage(
        &module,
        &info,
        ShaderStage::Vertex,
        "vs_main",
        flags,
        build_glsl_bindings(),
    );
    let (fs_glsl, fs_refl) = emit_glsl_stage(
        &module,
        &info,
        ShaderStage::Fragment,
        "fs_main",
        flags,
        build_glsl_bindings(),
    );

    // Check GLSL ES 3.00 vertex inputs have explicit layout(location = 0..3) and uint for location 3.
    assert!(vs_glsl.starts_with("#version 300 es"), "VS must be GLSL ES 3.00:\n{vs_glsl}");
    assert!(vs_glsl.contains("layout(location = 0) in vec2"), "VS missing loc 0:\n{vs_glsl}");
    assert!(vs_glsl.contains("layout(location = 1) in float"), "VS missing loc 1:\n{vs_glsl}");
    assert!(vs_glsl.contains("layout(location = 2) in vec4"), "VS missing loc 2:\n{vs_glsl}");
    assert!(vs_glsl.contains("layout(location = 3) in uint"), "VS missing uint loc 3:\n{vs_glsl}");

    // Check ADJUST_COORDINATE_SPACE adjusts gl_Position (Y/Z mapping).
    assert!(
        vs_glsl.contains("gl_Position.yz = vec2(-gl_Position.y")
            || vs_glsl.contains("gl_Position.y = -gl_Position.y"),
        "Expected ADJUST_COORDINATE_SPACE Y-flip in VS GLSL:\n{vs_glsl}"
    );

    // Check flat uint varying contract matches verbatim between vertex out and fragment in.
    for loc in 0..=3 {
        let marker = format!("_vs2fs_location{loc}");
        assert!(vs_glsl.contains(&marker), "VS missing varying {marker}:\n{vs_glsl}");
        assert!(fs_glsl.contains(&marker), "FS missing varying {marker}:\n{fs_glsl}");
    }
    assert!(vs_glsl.contains("flat out uint _vs2fs_location3"), "VS missing flat uint out:\n{vs_glsl}");
    assert!(fs_glsl.contains("flat in uint _vs2fs_location3"), "FS missing flat uint in:\n{fs_glsl}");

    // Check fragment shader passes highp guard and reflects both textures (brush_tex + prev_tex).
    let checked_fs = dotwork_compiler::shader::enforce_highp(fs_glsl.clone()).expect("FS must pass enforce_highp");
    assert!(checked_fs.contains("precision highp float;"));
    assert_eq!(fs_refl.texture_mapping.len(), 2, "FS must reflect both static brush_tex and feedback prev_tex");
    assert!(!vs_refl.uniforms.is_empty(), "VS must reflect FrameUniforms block");
    assert!(!fs_refl.uniforms.is_empty(), "FS must reflect Params block");

    // Key Wave 0 spike discovery: Naga emits distinct GLSL UBO block names per stage
    // (`FrameUniforms_block_0Vertex` vs `FrameUniforms_block_0Fragment`). The WebGL2 host MUST
    // bind both reflected block names per (group, binding), or VS uniforms stay unbound!
    assert!(vs_glsl.contains("FrameUniforms_block_0Vertex"), "VS missing Vertex UBO block name");
    assert!(fs_glsl.contains("FrameUniforms_block_0Fragment"), "FS missing Fragment UBO block name");

    // Confirm naga_vs_first_instance is NOT emitted when @builtin(instance_index) is unused.
    assert!(
        !vs_glsl.contains("naga_vs_first_instance"),
        "VS without instance_index must not emit naga_vs_first_instance:\n{vs_glsl}"
    );

    // Print diagnostics when run with --nocapture so we can also compile the exact MSL in Metal!
    eprintln!("=== SPIKE MSL ===\n{msl_src}");
    eprintln!("=== SPIKE GLSL VS ===\n{vs_glsl}");
    eprintln!("=== SPIKE GLSL FS ===\n{fs_glsl}");
}

#[test]
fn spike_naga_instance_index_behavior_on_webgl2() {
    let (module, info) = parse_and_validate(WITH_INSTANCE_INDEX_WGSL);
    let (vs_glsl, _refl) = emit_glsl_stage(
        &module,
        &info,
        ShaderStage::Vertex,
        "vs_main",
        glsl::WriterFlags::INCLUDE_UNUSED_ITEMS,
        glsl::BindingMap::new(),
    );
    // Confirm what Naga v24 emits for @builtin(instance_index) on WebGL2 so Wave 5.5 handles it deterministically.
    assert!(
        vs_glsl.contains("gl_InstanceID"),
        "Expected gl_InstanceID in GLSL ES 3.00 vertex shader:\n{vs_glsl}"
    );
    eprintln!("=== INSTANCE_INDEX GLSL VS ===\n{vs_glsl}");
}

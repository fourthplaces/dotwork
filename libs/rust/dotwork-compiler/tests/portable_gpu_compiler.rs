use dotwork_compiler::shader::{
    compile_instance_layout, compile_portable_gpu_pass, validate_portable_gpu_wgsl,
    InstanceFieldSpec, InstanceFormat, PortableAssetTextureSpec, PortableBlendMode,
    PortableGpuPassRequest, PortableLoadOp, PortableTextureColorSpace, PortableTextureFilter,
    PortableTextureWrap, METAL_INSTANCE_BUFFER_INDEX,
};

const VALID_INSTANCED_WGSL: &str = r#"
struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct Params {
    wetness: f32,
    grain: f32,
    _pad0: vec2<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: Params;
@group(0) @binding(2) var prev_tex: texture_2d<f32>;
@group(0) @binding(3) var prev_sampler: sampler;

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
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let c = corners[vid];
    let px = inst.pos + c * inst.radius;
    let ndc = vec2<f32>(
        (px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );
    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_uv = c * 0.5 + vec2<f32>(0.5, 0.5);
    out.screen_uv = px / max(frame.resolution, vec2<f32>(1.0, 1.0));
    out.color = inst.color;
    out.seed = inst.seed;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let prev = textureSample(prev_tex, prev_sampler, in.screen_uv);
    let dist = length(in.local_uv * 2.0 - vec2<f32>(1.0, 1.0));
    let mask = smoothstep(1.0, 0.2, dist);
    let a = clamp(in.color.a * mask * (0.85 + 0.15 * params.wetness), 0.0, 1.0);
    return vec4<f32>(mix(prev.rgb, in.color.rgb, a), max(prev.a, a));
}
"#;

#[test]
fn compiles_valid_portable_gpu_pass_to_msl_glsl_vs_fs_and_wgsl() {
    let req = PortableGpuPassRequest {
        id: "wash".to_string(),
        wgsl_source: VALID_INSTANCED_WGSL.to_string(),
        file: "passes/wash.wgsl".to_string(),
        blend: PortableBlendMode::PremultipliedAlpha,
        load_op: PortableLoadOp::Load,
        is_final_present: false,
        feedback_format: Some("rgba16float".to_string()),
        instance_layout: vec![
            InstanceFieldSpec { name: "pos".to_string(), format: InstanceFormat::F32x2 },
            InstanceFieldSpec { name: "radius".to_string(), format: InstanceFormat::F32 },
            InstanceFieldSpec { name: "color".to_string(), format: InstanceFormat::Unorm8x4 },
            InstanceFieldSpec { name: "seed".to_string(), format: InstanceFormat::U32 },
        ],
        asset_textures: vec![PortableAssetTextureSpec {
            id: "paper".to_string(),
            path: "assets/cold-press.png".to_string(),
            color_space: PortableTextureColorSpace::Linear,
            filter: PortableTextureFilter::Linear,
            wrap: PortableTextureWrap::Repeat,
            width: Some(1024),
            height: Some(1024),
        }],
    };

    let compiled = compile_portable_gpu_pass(&req).expect("valid portable-gpu pass must compile");
    assert!(compiled.content_hash.starts_with("sha256:"));
    assert!(compiled.metal_msl.contains("[[attribute(0)]]"));
    assert!(compiled.metal_msl.contains("[[attribute(3)]]"));
    assert!(compiled.glsl_es300_vs.starts_with("#version 300 es"));
    assert!(compiled.glsl_es300_fs.contains("precision highp float;"));
    assert!(
        compiled.glsl_vertex_ubo_blocks.iter().any(|b| b.contains("FrameUniforms")),
        "must reflect vertex UBO blocks: {:?}",
        compiled.glsl_vertex_ubo_blocks
    );
    assert!(
        compiled.glsl_fragment_ubo_blocks.iter().any(|b| b.contains("Params")),
        "must reflect fragment UBO blocks: {:?}",
        compiled.glsl_fragment_ubo_blocks
    );
    assert!(compiled.wgsl.contains("fn vs_main"));
    assert!(compiled.wgsl.contains("fn fs_main"));
    assert_eq!(compiled.uniform_blocks.len(), 2);

    let layout = compiled.instance_layout.expect("instance_layout compiled");
    assert_eq!(layout.stride_bytes, 20);
    assert_eq!(layout.metal_buffer_index, METAL_INSTANCE_BUFFER_INDEX);
    assert!(layout.wgsl_struct.contains("@location(2) color: vec4<f32>"));
    assert!(layout.ts_writer.contains("INSTANCE_STRIDE_BYTES = 20"));
    assert!(layout.ts_writer.contains("view.setUint32(base + 16"));
}

#[test]
fn rejects_storage_buffers_compute_atomics_and_array_length_with_fix_recipes() {
    let bad_storage = r#"
@group(0) @binding(0) var<storage, read_write> buf: array<f32>;
@vertex fn vs_main() -> @builtin(position) vec4<f32> { return vec4<f32>(0.0); }
@fragment fn fs_main() -> @location(0) vec4<f32> {
    let n = arrayLength(&buf);
    return vec4<f32>(f32(n), 0.0, 0.0, 1.0);
}
"#;
    let errs = validate_portable_gpu_wgsl(bad_storage, "passes/bad.wgsl").unwrap_err();
    assert!(errs.iter().any(|d| d.code == "portable_gpu.no_storage_buffer"));
    assert!(errs.iter().any(|d| d.code == "portable_gpu.no_array_length"));
    for d in &errs {
        assert_eq!(d.file, "passes/bad.wgsl");
        assert!(d.line >= 1);
        assert!(!d.fix_recipe.is_empty());
    }

    let bad_compute = r#"
@compute @workgroup_size(8) fn main() {}
"#;
    let errs = validate_portable_gpu_wgsl(bad_compute, "passes/comp.wgsl").unwrap_err();
    assert!(errs.iter().any(|d| d.code == "portable_gpu.no_compute_stage"));
}

#[test]
fn rejects_present_load_op_oversized_textures_and_non_rgba16float_feedback() {
    let req = PortableGpuPassRequest {
        id: "present".to_string(),
        wgsl_source: VALID_INSTANCED_WGSL.to_string(),
        file: "passes/present.wgsl".to_string(),
        blend: PortableBlendMode::None,
        load_op: PortableLoadOp::Load,
        is_final_present: true,
        feedback_format: Some("rgba32float".to_string()),
        instance_layout: vec![],
        asset_textures: vec![PortableAssetTextureSpec {
            id: "huge".to_string(),
            path: "assets/huge.png".to_string(),
            color_space: PortableTextureColorSpace::Srgb,
            filter: PortableTextureFilter::Linear,
            wrap: PortableTextureWrap::Clamp,
            width: Some(4096),
            height: Some(4096),
        }],
    };
    let errs = compile_portable_gpu_pass(&req).unwrap_err();
    assert!(errs.iter().any(|d| d.code == "portable_gpu.present_load_op"));
    assert!(errs.iter().any(|d| d.code == "portable_gpu.feedback_format"));
    assert!(errs.iter().any(|d| d.code == "portable_gpu.max_texture_dim"));
}

#[test]
fn rejects_more_than_16_instance_attributes() {
    let fields: Vec<InstanceFieldSpec> = (0..17)
        .map(|i| InstanceFieldSpec {
            name: format!("a{i}"),
            format: InstanceFormat::F32,
        })
        .collect();
    let errs = compile_instance_layout(&fields, "schema.json").unwrap_err();
    assert_eq!(errs[0].code, "portable_gpu.max_vertex_attribs");
}

#[test]
fn watercolor_sim_passes_compile_cleanly_to_msl_glsl_vs_fs_and_canonical_wgsl() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let wc_dir = root.join("examples/paperclip/engines/watercolor-sim");
    let wash_src = std::fs::read_to_string(wc_dir.join("passes/wash.wgsl")).expect("read wash.wgsl");
    let present_src =
        std::fs::read_to_string(wc_dir.join("passes/present.wgsl")).expect("read present.wgsl");

    let wash = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "wash".to_string(),
        wgsl_source: wash_src,
        file: "passes/wash.wgsl".to_string(),
        blend: PortableBlendMode::PremultipliedAlpha,
        load_op: PortableLoadOp::Load,
        is_final_present: false,
        feedback_format: Some("rgba16float".to_string()),
        instance_layout: vec![
            InstanceFieldSpec { name: "pos".to_string(), format: InstanceFormat::F32x2 },
            InstanceFieldSpec { name: "radius".to_string(), format: InstanceFormat::F32 },
            InstanceFieldSpec { name: "color".to_string(), format: InstanceFormat::Unorm8x4 },
            InstanceFieldSpec { name: "seed".to_string(), format: InstanceFormat::U32 },
        ],
        asset_textures: vec![],
    })
    .expect("watercolor-sim wash.wgsl must compile under portable-gpu");

    let present = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "present".to_string(),
        wgsl_source: present_src,
        file: "passes/present.wgsl".to_string(),
        blend: PortableBlendMode::None,
        load_op: PortableLoadOp::Clear,
        is_final_present: true,
        feedback_format: None,
        instance_layout: vec![],
        asset_textures: vec![],
    })
    .expect("watercolor-sim present.wgsl must compile under portable-gpu");

    assert!(wash.metal_msl.contains("[[attribute(0)]]"));
    assert!(wash.metal_msl.contains("[[attribute(3)]]"));
    assert!(wash.glsl_es300_vs.starts_with("#version 300 es"));
    assert!(wash.glsl_es300_fs.contains("precision highp float;"));
    assert!(present.metal_msl.contains("vs_main"));
    assert!(present.metal_msl.contains("fs_main"));
    assert!(present.glsl_es300_fs.contains("precision highp float;"));
}

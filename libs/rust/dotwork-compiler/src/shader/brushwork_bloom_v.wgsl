// Canonical Brushwork half-res vertical separable bloom pass (`portable-gpu/v1`).

struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct BrushworkParams {
    ground_darker: vec4<f32>,
    depth_glow: vec4<f32>,
    paint_surface: vec4<f32>,
    bloom_grade: vec4<f32>,
    key_light: vec4<f32>,
    ambient_alpha: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: BrushworkParams;
@group(0) @binding(2) var src_tex: texture_2d<f32>;
@group(0) @binding(3) var src_sampler: sampler;

struct QuadOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> QuadOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var out: QuadOut;
    out.clip_pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

@fragment
fn fs_main(in: QuadOut) -> @location(0) vec4<f32> {
    let step_y = 2.0 / max(frame.resolution.y, 1.0);
    var acc = textureSample(src_tex, src_sampler, in.uv).rgb * 0.227027;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0, step_y * 1.3846)).rgb * 0.316216;
    acc += textureSample(src_tex, src_sampler, in.uv - vec2<f32>(0.0, step_y * 1.3846)).rgb * 0.316216;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0, step_y * 3.2308)).rgb * 0.070270;
    acc += textureSample(src_tex, src_sampler, in.uv - vec2<f32>(0.0, step_y * 3.2308)).rgb * 0.070270;
    return vec4<f32>(acc, 1.0);
}

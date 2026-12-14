// Canonical Brushwork half-res horizontal separable bloom pass (`portable-gpu/v1`).
// Extracts bright luminous pigment above `bloom_threshold` and blurs horizontally.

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

fn luma_of(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn bright_sample(uv: vec2<f32>, threshold: f32) -> vec3<f32> {
    let s = textureSample(src_tex, src_sampler, uv);
    let l = luma_of(s.rgb);
    let knee = smoothstep(threshold, threshold + 0.45, l);
    return s.rgb * knee;
}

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
    let step_x = 2.0 / max(frame.resolution.x, 1.0);
    let thr = clamp(params.bloom_grade.x, 0.05, 0.95);
    var acc = bright_sample(in.uv, thr) * 0.227027;
    acc += bright_sample(in.uv + vec2<f32>(step_x * 1.3846, 0.0), thr) * 0.316216;
    acc += bright_sample(in.uv - vec2<f32>(step_x * 1.3846, 0.0), thr) * 0.316216;
    acc += bright_sample(in.uv + vec2<f32>(step_x * 3.2308, 0.0), thr) * 0.070270;
    acc += bright_sample(in.uv - vec2<f32>(step_x * 3.2308, 0.0), thr) * 0.070270;
    return vec4<f32>(acc, 1.0);
}

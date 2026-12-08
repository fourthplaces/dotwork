struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct Params {
    paper_rgb: vec3<f32>,
    grain: f32,
    wetness: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: Params;
@group(0) @binding(2) var wash_tex: texture_2d<f32>;
@group(0) @binding(3) var wash_sampler: sampler;

struct PresentOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> PresentOut {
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
    var out: PresentOut;
    out.clip_pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

@fragment
fn fs_main(in: PresentOut) -> @location(0) vec4<f32> {
    let acc = textureSample(wash_tex, wash_sampler, in.uv);
    // Deterministic cold-press paper fiber tooth modulation.
    let tooth = sin(in.uv.x * frame.resolution.x * 0.45) * cos(in.uv.y * frame.resolution.y * 0.45);
    let paper = clamp(params.paper_rgb + vec3<f32>(tooth * 0.015 * params.grain), vec3<f32>(0.0), vec3<f32>(1.0));
    let linear_rgb = paper * (1.0 - acc.a) + acc.rgb;
    let srgb = pow(clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(srgb, 1.0);
}

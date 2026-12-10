// Portable-GPU Marker final present pass (`portable-gpu/v1`).
// Composites the linear `rgba16float` marker buffer to the sRGB swapchain with subtle
// Prism archival cold-press paper fiber tooth.

struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct MarkerParams {
    paper_rgb: vec3<f32>,
    paper_grain: f32,
    paper_opacity: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: MarkerParams;
@group(0) @binding(2) var marker_tex: texture_2d<f32>;
@group(0) @binding(3) var marker_sampler: sampler;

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
    let acc = textureSample(marker_tex, marker_sampler, in.uv);
    let px = in.uv * frame.resolution;

    // Subtle deterministic cold-press archival paper fiber tooth.
    let weave_a = sin(px.x * 0.55) * cos(px.y * 0.55);
    let weave_b = sin(px.x * 1.17 + px.y * 0.73) * 0.5;
    let paper_tooth = (weave_a * 0.65 + weave_b * 0.35) * 0.010 * clamp(params.paper_grain, 0.0, 1.0);

    let paper_lin = pow(clamp(params.paper_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    let linear_rgb = mix(paper_lin, acc.rgb, clamp(acc.a, 0.0, 1.0)) + vec3<f32>(paper_tooth);
    let srgb = pow(clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(srgb, 1.0);
}

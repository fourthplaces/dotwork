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

struct InstanceIn {
    @location(0) pos: vec2<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) seed: u32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) seed: u32,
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
    let corner = corners[vid];
    let world_px = inst.pos + corner * inst.radius;
    let ndc = vec2<f32>(
        (world_px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world_px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );
    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_uv = corner * 0.5 + vec2<f32>(0.5, 0.5);
    out.color = inst.color;
    out.seed = inst.seed;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = in.local_uv * 2.0 - vec2<f32>(1.0, 1.0);
    let dist = length(p);
    let angle = atan2(p.y, p.x);
    let seed_phase = f32(in.seed & 255u) * 0.0245436926;
    let edge_wobble = 0.08 * sin(angle * 3.0 + seed_phase) + 0.04 * cos(angle * 5.0 - seed_phase);
    let mask = smoothstep(1.0, 0.18 + edge_wobble, dist);
    // Subtle capillary backrun ring along wet pigment border.
    let rim = smoothstep(0.55, 0.88, dist) * (1.0 - smoothstep(0.88, 1.0, dist)) * 0.22 * params.wetness;
    let alpha = clamp(in.color.a * (mask + rim), 0.0, 1.0);
    return vec4<f32>(in.color.rgb * alpha, alpha);
}

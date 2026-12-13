// Canonical single-source Brushwork instanced brushstroke shader (`portable-gpu/v1`).
// Compiled at build/export time by `dotwork-compiler` (Rust + Naga) into:
//   - Apple Metal (MSL 2.4)
//   - WebGPU (WGSL)
//   - WebGL2 (GLSL ES 3.00)
// Zero runtime shader translation layer.

struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct BrushworkParams {
    ground_rgb: vec3<f32>,
    darker: f32,
    smaller: f32,
    dark_from: f32,
    dark_over: f32,
    glow: f32,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: BrushworkParams;

struct InstanceIn {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) size_depth: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) brush: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) capsule_dims: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) seed_glow: vec2<f32>,
    @location(4) bend_seg: vec2<f32>,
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

    // Depth attenuation: dots farther back shrink and sink toward ground color.
    let depth = inst.size_depth.y;
    let depth_t = clamp((depth - params.dark_from) / max(params.dark_over, 0.05), 0.0, 1.0);
    let radius = max(1.0, inst.size_depth.x * (1.0 - params.smaller * 0.22 * depth_t));

    // Oriented brushstroke capsule: follows motion ribbon (p0 -> p1) when moving,
    // or uses painted brush orientation + Van Gogh dab elongation when at rest.
    let seg = inst.p1 - inst.p0;
    let seg_len = length(seg);
    let rest_angle = inst.brush.y * 3.14159265;
    let rest_dir = vec2<f32>(cos(rest_angle), sin(rest_angle));
    let moving = step(0.35, seg_len);
    let dir = mix(rest_dir, seg / max(seg_len, 0.0001), moving);
    let perp = vec2<f32>(-dir.y, dir.x);

    let dab_half = radius * (0.28 + inst.brush.x * 1.05);
    let half_len = mix(dab_half, min(seg_len * 0.5 + radius * 0.2, radius * 4.5), moving);
    let center = mix(inst.p1, (inst.p0 + inst.p1) * 0.5, moving);

    // Moving dabs: brush.y (unused as rest angle) encodes signed tail bend in
    // units of rendered radius, neutral 128/255. At rest, no bend.
    let bend_px = moving * clamp((inst.brush.y * 255.0 - 128.0) / 127.0, -1.0, 1.0) * radius;

    let pad = 1.5;
    let extent_x = half_len + radius + pad;
    let extent_y = radius + abs(bend_px) + pad;
    let local_px = vec2<f32>(corner.x * extent_x, corner.y * extent_y);
    let world_px = center + dir * local_px.x + perp * local_px.y;

    let ndc = vec2<f32>(
        (world_px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world_px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );

    let shaded_rgb = mix(inst.color.rgb, params.ground_rgb, clamp(params.darker * depth_t, 0.0, 1.0));
    let focus_mul = mix(0.22, 1.0, inst.brush.w);
    let alpha = clamp(inst.color.a * focus_mul, 0.0, 1.0);

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_px = local_px;
    out.capsule_dims = vec2<f32>(half_len, radius);
    out.color = vec4<f32>(shaded_rgb, alpha);
    out.seed_glow = vec2<f32>(inst.brush.z, params.glow);
    out.bend_seg = vec2<f32>(bend_px, seg_len);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half_len = in.capsule_dims.x;
    let radius = in.capsule_dims.y;

    // Exact signed capsule distance in pixel space.
    let qx = max(abs(in.local_px.x) - half_len, 0.0);
    // Quadratic tail bend: zero offset and zero slope at the tip (p1, u=0),
    // full bend at the tail (p0, u=1).
    let bend_px = in.bend_seg.x;
    let u = clamp(0.5 - in.local_px.x / max(in.bend_seg.y, 0.35), 0.0, 1.0);
    let qy = in.local_px.y - bend_px * u * u;
    let dist = length(vec2<f32>(qx, qy)) - radius;

    // Subtle deterministic painterly bristle tooth along the stroke length.
    let seed = in.seed_glow.x * 6.2831853;
    let ny = qy / max(radius, 1.0);
    let nx = in.local_px.x / max(half_len + radius, 1.0);
    let bristle = 0.92 + 0.08 * sin(ny * 7.5 + seed * 3.0) * cos(nx * 3.0 - seed);

    // 1.25px anti-aliased soft brushstroke rim.
    let edge = 1.0 - smoothstep(-0.75, 0.65, dist);
    let alpha = clamp(in.color.a * edge * bristle, 0.0, 1.0);
    if (alpha < 0.004) {
        discard;
    }

    // Gentle highlight lift along the stroke spine for painterly impasto warmth.
    let ridge = (1.0 - clamp(abs(ny), 0.0, 1.0)) * 0.06;
    let rgb = clamp(in.color.rgb * (0.97 + ridge), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(rgb * alpha, alpha);
}

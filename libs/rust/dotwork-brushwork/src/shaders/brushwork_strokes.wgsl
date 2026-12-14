// Canonical single-source Brushwork instanced brushstroke shader (`portable-gpu/v1`).
// Compiled at build/export time by `dotwork-compiler` (Rust + Naga) into:
//   - Apple Metal (MSL 2.4)
//   - WebGPU (WGSL)
//   - WebGL2 / Android GLES3 (GLSL ES 3.00)
// Zero runtime shader translation layer.

struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct BrushworkParams {
    ground_darker: vec4<f32>,   // xyz = ground_rgb, w = darker
    depth_glow: vec4<f32>,      // x = smaller, y = dark_from, z = dark_over, w = glow
    paint_surface: vec4<f32>,   // x = relief, y = bristle, z = paper, w = matte
    bloom_grade: vec4<f32>,     // x = bloom_threshold, y = bloom_intensity, z = saturation, w = contrast
    key_light: vec4<f32>,       // xyz = key_light_dir, w = specular
    ambient_alpha: vec4<f32>,   // xyz = ambient_tint, w = transparent (>0.5 preserves alpha)
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: BrushworkParams;

struct InstanceIn {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) size_depth: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) brush: vec4<f32>,      // x = elong, y = rest_angle, z = seed, w = focus
    @location(5) motion: vec2<f32>,     // x = bend_px, y = motion_blend (smooth 0..1)
    @location(6) taper: vec4<f32>,      // x = tail_taper, y = softness, z = bristle, w = impasto
    @location(7) material: vec4<f32>,   // x = material_kind, y = glow_mul, z = roughness, w = reserved
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) capsule_dims: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) seed_bristle: vec4<f32>,
    @location(4) bend_seg: vec4<f32>,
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
    let depth_t = clamp((depth - params.depth_glow.y) / max(params.depth_glow.z, 0.05), 0.0, 1.0);
    let radius = max(1.0, inst.size_depth.x * (1.0 - params.depth_glow.x * 0.22 * depth_t));

    // Smooth oriented brushstroke capsule: blends seamlessly from rest angle to motion trajectory
    // using continuous `inst.motion.y` (zero `step(0.35)` pop!).
    let seg = inst.p1 - inst.p0;
    let seg_len = length(seg);
    let rest_angle = inst.brush.y * 3.14159265;
    let rest_dir = vec2<f32>(cos(rest_angle), sin(rest_angle));
    let moving = clamp(inst.motion.y, 0.0, 1.0);
    let move_dir = seg / max(seg_len, 0.0001);
    let blended_dir = mix(rest_dir, move_dir, moving);
    let dir_len = length(blended_dir);
    let dir = select(move_dir, blended_dir / max(dir_len, 0.0001), dir_len > 0.0001);
    let perp = vec2<f32>(-dir.y, dir.x);

    let dab_half = radius * (0.28 + inst.brush.x * 1.05);
    let move_half = min(seg_len * 0.5 + radius * 0.2, radius * 4.5);
    let half_len = mix(dab_half, move_half, moving);
    let center = mix(inst.p1, (inst.p0 + inst.p1) * 0.5, moving);

    // Exact signed quadratic tail bend in px from `inst.motion.x` (never quantized or aliased).
    let bend_px = moving * inst.motion.x;

    let pad = 1.5 + inst.taper.y * 1.25;
    let extent_x = half_len + radius + pad;
    let extent_y = radius + abs(bend_px) + pad;
    let local_px = vec2<f32>(corner.x * extent_x, corner.y * extent_y);
    let world_px = center + dir * local_px.x + perp * local_px.y;

    let ndc = vec2<f32>(
        (world_px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world_px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );

    let shaded_rgb = mix(
        inst.color.rgb,
        params.ground_darker.xyz,
        clamp(params.ground_darker.w * depth_t, 0.0, 1.0),
    );
    let focus_mul = mix(0.22, 1.0, inst.brush.w);
    let alpha = clamp(inst.color.a * focus_mul, 0.0, 1.0);

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_px = local_px;
    out.capsule_dims = vec2<f32>(half_len, radius);
    out.color = vec4<f32>(shaded_rgb, alpha);
    out.seed_bristle = vec4<f32>(
        inst.brush.z,
        inst.taper.z * clamp(params.paint_surface.y * 2.0, 0.0, 2.0),
        inst.taper.y,
        inst.taper.x * moving,
    );
    out.bend_seg = vec4<f32>(bend_px, seg_len, inst.taper.w, inst.material.y);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half_len = in.capsule_dims.x;
    let base_radius = in.capsule_dims.y;

    // Exact signed capsule distance in pixel space with smooth quadratic tail bend and taper.
    let qx = max(abs(in.local_px.x) - half_len, 0.0);
    let bend_px = in.bend_seg.x;
    let u = clamp(0.5 - in.local_px.x / max(in.bend_seg.y, 0.35), 0.0, 1.0);
    let qy = in.local_px.y - bend_px * u * u;
    let radius = base_radius * (1.0 - in.seed_bristle.w * 0.38 * u);
    let dist = length(vec2<f32>(qx, qy)) - max(radius, 0.4);

    // Deterministic painterly bristle tooth along the stroke length.
    let seed = in.seed_bristle.x * 6.2831853;
    let ny = qy / max(radius, 1.0);
    let nx = in.local_px.x / max(half_len + base_radius, 1.0);
    let bristle_amp = clamp(in.seed_bristle.y, 0.0, 1.5) * 0.085;
    let bristle = 1.0 - bristle_amp + bristle_amp * (0.5 + 0.5 * sin(ny * 7.5 + seed * 3.0) * cos(nx * 3.0 - seed));

    // Softness-driven anti-aliased painterly stroke edge.
    let soft_px = 0.65 + in.seed_bristle.z * 0.95;
    let edge = 1.0 - smoothstep(-0.75, soft_px, dist);
    let alpha = clamp(in.color.a * edge * bristle, 0.0, 1.0);
    if (alpha < 0.004) {
        discard;
    }

    // Gentle impasto ridge highlight along the stroke spine + material-driven HDR luminance lift
    // (`in.bend_seg.w` carries `glow_mul`: 0.50 is neutral 1x; >0.50 lifts emissive/loose strokes into rgba16float bloom).
    let ridge = (1.0 - clamp(abs(ny), 0.0, 1.0)) * 0.06 * in.bend_seg.z;
    let glow_boost = 1.0 + max(in.bend_seg.w - 0.5, 0.0) * 0.72;
    let rgb = clamp(in.color.rgb * (0.97 + ridge), vec3<f32>(0.0), vec3<f32>(1.0)) * glow_boost;
    return vec4<f32>(rgb * alpha, alpha);
}

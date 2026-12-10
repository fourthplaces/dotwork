// Portable-GPU Marker ribbon shader (`portable-gpu/v1`).
// Compiled via Naga into Apple Metal (MSL 2.4), WebGPU (WGSL), and WebGL2 (GLSL ES 3.00).
//
// Strict profile invariants:
// - Both `@vertex fn vs_main` and `@fragment fn fs_main`
// - Zero `var<storage>`, zero `@compute`, zero atomics, zero dynamic arrays
// - 8 vertex/instance attributes (<= 16 limit), 6 inter-stage varyings (<= 15 limit)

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

struct InstanceIn {
    @location(0) p0_left: vec2<f32>,
    @location(1) p0_right: vec2<f32>,
    @location(2) p1_left: vec2<f32>,
    @location(3) p1_right: vec2<f32>,
    @location(4) uv_span: vec4<f32>,   // (u0, u1, halfW0, halfW1)
    @location(5) timing: vec4<f32>,    // (s0, s1, reveal, totalLenPx)
    @location(6) color: vec4<f32>,     // unorm8x4 sRGB RGBA
    @location(7) style_meta: vec4<f32>, // unorm8x4 (mediumId, tooth, seedFrac, isBackdrop)
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv_hw: vec4<f32>,     // (u, v_signed, halfW_px, along_01)
    @location(1) timing: vec4<f32>,    // (s0, s1, reveal, totalLenPx)
    @location(2) color: vec4<f32>,     // sRGB rgba
    @location(3) style_meta: vec4<f32>, // (mediumId, tooth, seedFrac, isBackdrop)
    @location(4) world_px: vec2<f32>,  // canvas pixel coordinate
    @location(5) dir_px: vec2<f32>,    // unit tangent along stroke
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

// Deterministic paper-anchored cold-press tooth field (consistent across Metal, WebGPU, WebGL2).
fn paper_tooth(p: vec2<f32>, seed: f32) -> f32 {
    let p1 = p * 0.58 + vec2<f32>(seed * 17.3, seed * 29.1);
    let p2 = p * 1.37 - vec2<f32>(seed * 11.7, seed * 7.9);
    let w1 = sin(p1.x * 1.7 + cos(p1.y * 1.9)) * cos(p1.y * 1.5 - sin(p1.x * 1.3));
    let w2 = sin(p2.x * 2.3 - p2.y * 1.8) * cos(p2.y * 2.1 + p2.x * 1.6);
    return clamp(0.5 + 0.30 * w1 + 0.22 * w2, 0.0, 1.0);
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(0.0,  1.0),
        vec2<f32>(0.0,  1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0,  1.0),
    );
    let corner = corners[vid];
    let along = corner.x;
    let across = corner.y;

    var out: VsOut;

    // Instance 0 backdrop reset quad cleanly initializes the linear rgba16float target every frame
    // so backward progress scrubbing and variant changes never ghost on loadOp="load" targets.
    if (inst.style_meta.w > 0.5) {
        let ndc = vec2<f32>(along * 2.0 - 1.0, across);
        out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
        out.uv_hw = vec4<f32>(0.0, 0.0, 1.0, along);
        out.timing = vec4<f32>(0.0, 1.0, 1.0, 1.0);
        out.color = inst.color;
        out.style_meta = inst.style_meta;
        out.world_px = vec2<f32>(along * frame.resolution.x, (0.5 - 0.5 * across) * frame.resolution.y);
        out.dir_px = vec2<f32>(1.0, 0.0);
        return out;
    }

    let c0 = (inst.p0_left + inst.p0_right) * 0.5;
    let c1 = (inst.p1_left + inst.p1_right) * 0.5;
    let e0 = (inst.p0_right - inst.p0_left) * 0.5;
    let e1 = (inst.p1_right - inst.p1_left) * 0.5;

    let hw0 = max(inst.uv_span.z, 0.3);
    let hw1 = max(inst.uv_span.w, 0.3);
    // Expand strictly across the ribbon width by 1.5px for clean sub-pixel edge AA.
    // Interior endpoints along the stroke stay exact so adjacent quads share zero-seam joins.
    let aa_pad = 1.5;
    let scale0 = (hw0 + aa_pad) / hw0;
    let scale1 = (hw1 + aa_pad) / hw1;

    let pos0 = c0 + e0 * (across * scale0);
    let pos1 = c1 + e1 * (across * scale1);
    let world_px = mix(pos0, pos1, along);

    let ndc = vec2<f32>(
        (world_px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world_px.y / max(frame.resolution.y, 1.0)) * 2.0,
    );

    let seg = c1 - c0;
    let seg_len = length(seg);
    let dir = select(vec2<f32>(1.0, 0.0), seg / max(seg_len, 0.0001), seg_len > 0.001);

    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv_hw = vec4<f32>(
        mix(inst.uv_span.x, inst.uv_span.y, along),
        across * mix(scale0, scale1, along),
        mix(hw0, hw1, along),
        along,
    );
    out.timing = inst.timing;
    out.color = inst.color;
    out.style_meta = inst.style_meta;
    out.world_px = world_px;
    out.dir_px = dir;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let paper_lin = srgb_to_linear(params.paper_rgb);

    // Full-screen linear paper reset quad (alpha = 1.0 overwrites previous ping-pong frame).
    if (in.style_meta.w > 0.5) {
        return vec4<f32>(paper_lin, 1.0);
    }

    let u = in.uv_hw.x;
    let v = in.uv_hw.y;
    let v_abs = abs(v);
    let half_w = max(in.uv_hw.z, 0.35);

    let s0 = in.timing.x;
    let s1 = in.timing.y;
    let reveal = in.timing.z;
    let total_len_px = max(in.timing.w, 1.0);

    // Strictly respect non-overlapping ribbon timing: crossing passes NEVER appear ahead of the pen tip.
    if (reveal <= s0 + 0.00005) {
        discard;
    }

    let medium_id = in.style_meta.x;
    let tooth_amt = in.style_meta.y;
    let seed_frac = in.style_meta.z;

    // Smooth pen-tip / chisel-tip progress reveal along arc-length share `u`.
    var reveal_mask = 1.0;
    if (reveal < s1 - 0.00005) {
        let tip_px = (reveal - u) * total_len_px;
        var tip_shape = 0.0;
        if (medium_id < 0.25) {
            // Chisel-tip highlighter wipes cleanly at the pen's slanted angle.
            tip_shape = -v * half_w * 0.24;
        } else {
            // Felt-pen & graphite pencil advance with a rounded nib tip.
            let v_clamped = clamp(v_abs, 0.0, 1.0);
            tip_shape = half_w * (1.0 - sqrt(max(0.0, 1.0 - v_clamped * v_clamped))) * 0.85;
        }
        reveal_mask = smoothstep(-0.75, 0.85, tip_px - tip_shape);
    }
    if (reveal_mask <= 0.002) {
        discard;
    }

    // Crisp sub-pixel anti-aliased ribbon edges combining screen-space derivative & analytic px distance.
    let fw_px = max(fwidth(v) * half_w, 0.80);
    let edge_dist_px = (v_abs - 1.0) * half_w;
    let edge_alpha = 1.0 - smoothstep(-fw_px * 0.50, fw_px * 0.65, edge_dist_px);
    if (edge_alpha <= 0.002) {
        discard;
    }

    let ink_lin = srgb_to_linear(in.color.rgb);
    let grain = paper_tooth(in.world_px, seed_frac);

    var out_rgb = ink_lin;
    var out_alpha = in.color.a * edge_alpha * reveal_mask;

    if (medium_id < 0.25) {
        // HIGHLIGHTER: translucent chisel-tip wash with subtle edge dye pooling & optical multiply feel.
        let edge_pool = 0.91 + 0.14 * smoothstep(0.58, 0.98, v_abs);
        let paper_mod = 1.0 - tooth_amt * 0.14 * (1.0 - grain);
        let wash_rgb = mix(ink_lin, ink_lin * paper_lin, 0.58);
        out_rgb = wash_rgb;
        out_alpha = clamp(out_alpha * edge_pool * paper_mod, 0.0, 1.0);
    } else if (medium_id < 0.75) {
        // FELT PEN: crisp saturated ink with subtle paper absorption along the nib rim.
        let rim_tooth = 1.0 - tooth_amt * 0.20 * smoothstep(0.62, 1.0, v_abs) * (1.0 - grain);
        let spine_rich = mix(1.0, 0.96, smoothstep(0.0, 0.85, v_abs));
        out_rgb = ink_lin * spine_rich;
        out_alpha = clamp(out_alpha * rim_tooth, 0.0, 1.0);
    } else {
        // GRAPHITE PENCIL: directional paper-tooth grain anchored to paper + stroke fiber striations.
        let dir = in.dir_px;
        let perp = vec2<f32>(-dir.y, dir.x);
        let local_along = dot(in.world_px, dir);
        let local_across = dot(in.world_px, perp);

        // Directional graphite micro-striations along the stroke + cold-press paper valleys.
        let striation = 0.5 + 0.5 * sin(local_across * 2.15 + sin(local_along * 0.16 + seed_frac * 6.283) * 1.4);
        let fine_tooth = paper_tooth(in.world_px * 1.9 + vec2<f32>(3.1, 5.7), seed_frac + 0.37);
        let combined_tooth = grain * 0.52 + fine_tooth * 0.28 + striation * 0.20;

        // Graphite skips paper valleys more strongly near tapered edges and with higher `tooth`.
        let edge_falloff = smoothstep(0.45, 1.0, v_abs);
        let dry_threshold = mix(0.08, 0.44, tooth_amt) + edge_falloff * 0.22 * tooth_amt;
        let graphite_cov = smoothstep(dry_threshold - 0.18, dry_threshold + 0.34, combined_tooth);
        let coverage = mix(1.0, 0.28 + 0.72 * graphite_cov, clamp(tooth_amt * 1.15, 0.0, 1.0));

        // Slight warm-charcoal sheen variation across graphite peaks.
        out_rgb = mix(ink_lin, ink_lin * 1.08 + vec3<f32>(0.015), striation * 0.18 * tooth_amt);
        out_alpha = clamp(out_alpha * coverage, 0.0, 1.0);
    }

    if (out_alpha <= 0.002) {
        discard;
    }

    return vec4<f32>(out_rgb * out_alpha, out_alpha);
}

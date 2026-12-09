// Canonical single-source Brushwork painterly present pass (`portable-gpu/v1`).
// Compiled at build/export time by `dotwork-compiler` (Rust + Naga) into:
//   - Apple Metal (MSL 2.4)
//   - WebGPU (WGSL)
//   - WebGL2 / Android GLES3 (GLSL ES 3.00)
//
// Applies three studio-grade painterly finishes over the linear `rgba16float` brushstroke canvas:
//   1. Oil-paint impasto relief (finite-difference height normal lit by a warm studio key light)
//   2. Soft luminous glow bloom around bright pigment clusters (stars, golden sails, moon swirls)
//   3. Subtle woven cold-press canvas tooth modulating the midnight ground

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
@group(0) @binding(2) var strokes_tex: texture_2d<f32>;
@group(0) @binding(3) var strokes_sampler: sampler;

struct PresentOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn luma_of(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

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
    let texel = vec2<f32>(1.0 / max(frame.resolution.x, 1.0), 1.0 / max(frame.resolution.y, 1.0));
    let acc = textureSample(strokes_tex, strokes_sampler, in.uv);

    // 1. Oil-paint impasto height gradient from neighboring brushstroke paint thickness & luma.
    let s_l = textureSample(strokes_tex, strokes_sampler, in.uv - vec2<f32>(texel.x * 1.5, 0.0));
    let s_r = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(texel.x * 1.5, 0.0));
    let s_u = textureSample(strokes_tex, strokes_sampler, in.uv - vec2<f32>(0.0, texel.y * 1.5));
    let s_d = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(0.0, texel.y * 1.5));

    let h_l = luma_of(s_l.rgb) * 0.65 + s_l.a * 0.35;
    let h_r = luma_of(s_r.rgb) * 0.65 + s_r.a * 0.35;
    let h_u = luma_of(s_u.rgb) * 0.65 + s_u.a * 0.35;
    let h_d = luma_of(s_d.rgb) * 0.65 + s_d.a * 0.35;

    let normal = normalize(vec3<f32>((h_l - h_r) * 2.4, (h_u - h_d) * 2.4, 1.0));
    let key_dir = normalize(vec3<f32>(-0.42, -0.52, 0.74));
    let ndotl = max(dot(normal, key_dir), 0.0);
    let impasto_shade = mix(1.0, 0.90 + ndotl * 0.24, clamp(acc.a, 0.0, 1.0));
    let half_vec = normalize(key_dir + vec3<f32>(0.0, 0.0, 1.0));
    let spec = pow(max(dot(normal, half_vec), 0.0), 22.0) * 0.09 * clamp(acc.a, 0.0, 1.0);

    // 2. Soft luminous glow bloom around bright pigment (stars, lantern sails, sunlit foam).
    let g_off = texel * 5.5;
    let g0 = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>( g_off.x,  g_off.y));
    let g1 = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(-g_off.x,  g_off.y));
    let g2 = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>( g_off.x, -g_off.y));
    let g3 = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(-g_off.x, -g_off.y));
    let avg_bloom = (g0.rgb + g1.rgb + g2.rgb + g3.rgb) * 0.25;
    let bloom_luma = luma_of(avg_bloom);
    let bloom_mask = smoothstep(0.32, 0.85, bloom_luma);
    let glow_add = avg_bloom * bloom_mask * clamp(params.glow, 0.0, 1.0) * 0.65;

    // 3. Subtle woven linen / cold-press canvas tooth modulating the dark ground.
    let px = in.uv * frame.resolution;
    let weave_x = sin(px.x * 0.85);
    let weave_y = sin(px.y * 0.85);
    let tooth = (weave_x * weave_y) * 0.012;
    let textured_ground = clamp(params.ground_rgb + vec3<f32>(tooth), vec3<f32>(0.0), vec3<f32>(1.0));

    // Composite premultiplied impasto strokes + soft glow over canvas ground (screen-clamped glow never burns white).
    let lit_strokes = acc.rgb * impasto_shade + vec3<f32>(spec * 1.05, spec * 0.98, spec * 0.88);
    let base_rgb = textured_ground * (1.0 - acc.a) + lit_strokes;
    let out_rgb = clamp(base_rgb + glow_add * (vec3<f32>(1.0) - base_rgb * 0.55), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(out_rgb, 1.0);
}

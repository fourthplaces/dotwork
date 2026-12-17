// Canonical single-source Brushwork painterly present pass (`portable-gpu/v1`).
// Compiled at build/export time by `dotwork-compiler` (Rust + Naga) into:
//   - Apple Metal (MSL 2.4)
//   - WebGPU (WGSL)
//   - WebGL2 / Android GLES3 (GLSL ES 3.00)
//
// Applies declarative `PaintStyle` finishes over the linear `rgba16float` brushstroke canvas:
//   1. Oil-paint impasto relief lit by `params.key_light`
//   2. Separable half-res luminous glow bloom (`bloom_tex`)
//   3. Cold-press woven linen canvas tooth + matte lift + saturation/contrast grading
//   4. Transparent canvas mode (`params.ambient_alpha.w > 0.5`) preserving premultiplied alpha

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
@group(0) @binding(2) var strokes_tex: texture_2d<f32>;
@group(0) @binding(3) var strokes_sampler: sampler;
@group(0) @binding(4) var bloom_tex: texture_2d<f32>;
@group(0) @binding(5) var bloom_sampler: sampler;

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
    let bloom = textureSample(bloom_tex, bloom_sampler, in.uv).rgb;

    // 1. Oil-paint impasto height gradient scaled by declarative `relief`.
    let relief = clamp(params.paint_surface.x, 0.0, 2.0);
    let s_l = textureSample(strokes_tex, strokes_sampler, in.uv - vec2<f32>(texel.x * 1.5, 0.0));
    let s_r = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(texel.x * 1.5, 0.0));
    let s_u = textureSample(strokes_tex, strokes_sampler, in.uv - vec2<f32>(0.0, texel.y * 1.5));
    let s_d = textureSample(strokes_tex, strokes_sampler, in.uv + vec2<f32>(0.0, texel.y * 1.5));

    let h_l = luma_of(s_l.rgb) * 0.65 + s_l.a * 0.35;
    let h_r = luma_of(s_r.rgb) * 0.65 + s_r.a * 0.35;
    let h_u = luma_of(s_u.rgb) * 0.65 + s_u.a * 0.35;
    let h_d = luma_of(s_d.rgb) * 0.65 + s_d.a * 0.35;

    let normal = normalize(vec3<f32>((h_l - h_r) * 2.4 * relief, (h_u - h_d) * 2.4 * relief, 1.0));
    let key_raw = params.key_light.xyz;
    let key_dir = select(vec3<f32>(0.0, 0.0, 1.0), normalize(key_raw), length(key_raw) > 1e-5);
    let ndotl = max(dot(normal, key_dir), 0.0);
    let cov = clamp(acc.a, 0.0, 1.0);
    let impasto_shade = mix(1.0, mix(1.0, 0.90 + ndotl * 0.24, min(relief, 1.0)), cov);
    let half_raw = key_dir + vec3<f32>(0.0, 0.0, 1.0);
    let half_vec = select(vec3<f32>(0.0, 0.0, 1.0), normalize(half_raw), length(half_raw) > 1e-5);
    let spec = pow(max(dot(normal, half_vec), 0.0), 22.0) * params.key_light.w * cov * min(relief, 1.0);

    // 2. Separable half-res luminous glow bloom (screen-clamped so highlights never burn white).
    let glow_add = bloom * clamp(params.depth_glow.w, 0.0, 1.5) * clamp(params.bloom_grade.y, 0.0, 2.0);

    // 3. Cold-press woven linen canvas tooth scaled by `paper`.
    let px = in.uv * frame.resolution;
    let tooth = (sin(px.x * 0.85) * sin(px.y * 0.85)) * 0.018 * clamp(params.paint_surface.z, 0.0, 2.0);
    let textured_ground = clamp(params.ground_darker.xyz + vec3<f32>(tooth), vec3<f32>(0.0), vec3<f32>(1.0));

    let lit_strokes = acc.rgb * impasto_shade + vec3<f32>(spec * 1.05, spec * 0.98, spec * 0.88);
    let is_transparent = params.ambient_alpha.w > 0.5;
    let has_cov = cov > 1e-4;
    let straight_strokes = select(vec3<f32>(0.0), lit_strokes / max(cov, 1e-4), has_cov);
    var base_rgb = select(textured_ground * (1.0 - cov) + lit_strokes, straight_strokes, is_transparent);

    // Matte lift + saturation & contrast grading + subtle ambient tint.
    // Under transparent mode we grade straight (un-premultiplied) stroke color and re-premultiply
    // by coverage so empty pixels (`cov == 0`) never emit non-zero RGB halos.
    let matte = clamp(params.paint_surface.w, 0.0, 0.5);
    base_rgb = mix(base_rgb, base_rgb * 0.88 + vec3<f32>(0.05), matte);
    let luma = luma_of(base_rgb);
    let sat = clamp(params.bloom_grade.z, 0.0, 2.0);
    let contrast = clamp(params.bloom_grade.w, 0.5, 2.0);
    base_rgb = mix(vec3<f32>(luma), base_rgb, sat);
    base_rgb = ((base_rgb - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5)) * params.ambient_alpha.xyz;
    let graded_rgb = select(base_rgb, clamp(base_rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * select(0.0, cov, has_cov), is_transparent);

    let glow_alpha = max(glow_add.r, max(glow_add.g, glow_add.b)) * 0.6;
    let out_a = select(1.0, clamp(cov + glow_alpha, 0.0, 1.0), is_transparent);
    let composited = graded_rgb + glow_add * (vec3<f32>(1.0) - clamp(graded_rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 0.55);
    let out_rgb = clamp(composited, vec3<f32>(0.0), vec3<f32>(out_a));
    return vec4<f32>(out_rgb, out_a);
}

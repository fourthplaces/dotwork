struct FrameUniforms {
    resolution: vec2<f32>,
    backing_scale: f32,
    mm_per_px: f32,
    ambient_secs: f32,
    cue_secs: f32,
    transition_secs: f32,
    calm: f32,
}

struct Params {
    paper: vec4<f32>,
    ink: vec4<f32>,
    accent: vec4<f32>,
    outline: f32,
    posterize: f32,
    cornerRadius: f32,
    tooth: f32,
    useMask: f32,
    _pad0_: f32,
    _pad1_: f32,
    _pad2_: f32,
    seed: vec4<f32>,
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(0) @binding(0) 
var<uniform> frame: FrameUniforms;
@group(0) @binding(1) 
var<uniform> params: Params;
@group(0) @binding(2) 
var source_tex: texture_2d<f32>;
@group(0) @binding(3) 
var source_samp: sampler;
@group(0) @binding(4) 
var mask_tex: texture_2d<f32>;
@group(0) @binding(5) 
var mask_samp: sampler;

fn hash21_(p_in: vec2<f32>) -> f32 {
    var p: vec2<f32>;

    p = fract((p_in * vec2<f32>(123.34f, 456.21f)));
    let _e7 = p;
    let _e8 = p;
    let _e9 = p;
    p = (_e7 + vec2(dot(_e8, (_e9 + vec2(45.32f)))));
    let _e17 = p.x;
    let _e19 = p.y;
    return fract((_e17 * _e19));
}

fn hash22_(p_in_1: vec2<f32>) -> vec2<f32> {
    var p3_: vec3<f32>;

    p3_ = fract((vec3<f32>(p_in_1.x, p_in_1.y, p_in_1.x) * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e12 = p3_;
    let _e13 = p3_;
    let _e14 = p3_;
    p3_ = (_e12 + vec3(dot(_e13, (_e14.yzx + vec3(33.33f)))));
    let _e22 = p3_;
    let _e24 = p3_;
    let _e27 = p3_;
    return fract(((_e22.xx + _e24.yz) * _e27.zy));
}

fn rm_noise_hash(p_in_2: vec2<f32>) -> f32 {
    var p_1: vec2<f32>;

    p_1 = fract((p_in_2 * vec2<f32>(127.1f, 311.7f)));
    let _e7 = p_1;
    let _e8 = p_1;
    let _e9 = p_1;
    p_1 = (_e7 + vec2(dot(_e8, (_e9 + vec2(19.19f)))));
    let _e17 = p_1.x;
    let _e19 = p_1.y;
    return fract((_e17 * _e19));
}

fn vnoise(p_2: vec2<f32>) -> f32 {
    let i_1 = floor(p_2);
    let f = fract(p_2);
    let u = ((f * f) * (vec2(3f) - (2f * f)));
    let _e10 = rm_noise_hash(i_1);
    let _e15 = rm_noise_hash((i_1 + vec2<f32>(1f, 0f)));
    let _e20 = rm_noise_hash((i_1 + vec2<f32>(0f, 1f)));
    let _e25 = rm_noise_hash((i_1 + vec2<f32>(1f, 1f)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

fn fbm(p_in_3: vec2<f32>) -> f32 {
    var p_3: vec2<f32>;
    var val: f32 = 0f;
    var amp: f32 = 0.5f;
    var i: i32 = 0i;

    p_3 = p_in_3;
    loop {
        let _e8 = i;
        if (_e8 < 4i) {
        } else {
            break;
        }
        {
            let _e11 = val;
            let _e12 = amp;
            let _e13 = p_3;
            let _e14 = vnoise(_e13);
            val = (_e11 + (_e12 * _e14));
            let _e17 = p_3;
            p_3 = ((_e17 * 2.03f) + vec2<f32>(17.1f, 31.7f));
            let _e24 = amp;
            amp = (_e24 * 0.5f);
        }
        continuing {
            let _e27 = i;
            i = (_e27 + 1i);
        }
    }
    let _e30 = val;
    return _e30;
}

fn luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126f, 0.7152f, 0.0722f));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0f)), vec3(2.2f));
}

fn linear_to_srgb(c_1: vec3<f32>) -> vec3<f32> {
    return pow(max(c_1, vec3(0f)), vec3(0.45454547f));
}

fn rm_paper_hash(p_in_4: vec2<f32>) -> f32 {
    var p_4: vec2<f32>;

    p_4 = fract((p_in_4 * vec2<f32>(0.1031f, 0.103f)));
    let _e7 = p_4;
    let _e8 = p_4;
    let _e9 = p_4;
    p_4 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33f)))));
    let _e18 = p_4.x;
    let _e20 = p_4.y;
    let _e23 = p_4.x;
    return fract(((_e18 + _e20) * _e23));
}

fn paper_tooth(mm_pos: vec2<f32>, strength: f32, seed_offset: vec2<f32>) -> f32 {
    let _e7 = rm_paper_hash((floor((mm_pos * 18f)) + seed_offset));
    let fine = (_e7 - 0.5f);
    let fiber_a = ((sin((((mm_pos.x * 6.2f) + (mm_pos.y * 1.3f)) + seed_offset.x)) * 0.5f) + 0.5f);
    let fiber_b = ((sin((((mm_pos.y * 8.1f) - (mm_pos.x * 0.9f)) + seed_offset.y)) * 0.5f) + 0.5f);
    let tooth = ((fine * 0.12f) + (((fiber_a * fiber_b) - 0.25f) * 0.08f));
    return clamp((1f + (tooth * strength)), 0.82f, 1.12f);
}

fn sd_rounded_box(p_5: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = ((abs(p_5) - b) + vec2<f32>(r, r));
    return ((min(max(q.x, q.y), 0f) + length(max(q, vec2<f32>(0f, 0f)))) - r);
}

fn sample_luma(uv: vec2<f32>) -> f32 {
    let _e8 = textureSample(source_tex, source_samp, clamp(uv, vec2(0f), vec2(1f)));
    let s = _e8.xyz;
    let _e10 = srgb_to_linear(s);
    let _e11 = luma(_e10);
    return _e11;
}

fn shade(uv_1: vec2<f32>) -> vec4<f32> {
    var badge_col: vec3<f32>;

    let _e3 = frame.resolution;
    let px = (uv_1 * _e3);
    let _e10 = frame.resolution;
    let texel = (vec2<f32>(1f, 1f) / max(_e10, vec2<f32>(1f, 1f)));
    let p_norm = (uv_1 - vec2<f32>(0.5f, 0.5f));
    let _e25 = params.cornerRadius;
    let _e29 = sd_rounded_box(p_norm, vec2<f32>(0.44f, 0.44f), clamp(_e25, 0f, 0.43f));
    let aa = (max(texel.x, texel.y) * 1.5f);
    let in_badge = (1f - smoothstep(-(aa), aa, _e29));
    let border_ring = ((1f - smoothstep(-(aa), aa, (abs((_e29 + 0.006f)) - 0.006f))) * in_badge);
    let inner_uv = clamp(((uv_1 - vec2<f32>(0.08f, 0.08f)) / vec2(0.84f)), vec2(0f), vec2(1f));
    let _e63 = textureSample(source_tex, source_samp, inner_uv);
    let src = _e63.xyz;
    let _e67 = textureSample(mask_tex, mask_samp, inner_uv);
    let mask_raw = _e67.x;
    let _e75 = params.useMask;
    let fg = select(1f, smoothstep(0.15f, 0.85f, mask_raw), (_e75 > 0.5f));
    let _e81 = params.outline;
    let step_uv = (texel * (1.2f + (_e81 * 0.9f)));
    let _e93 = sample_luma((inner_uv + vec2<f32>(-(step_uv.x), -(step_uv.y))));
    let _e99 = sample_luma((inner_uv + vec2<f32>(0f, -(step_uv.y))));
    let _e105 = sample_luma((inner_uv + vec2<f32>(step_uv.x, -(step_uv.y))));
    let _e111 = sample_luma((inner_uv + vec2<f32>(-(step_uv.x), 0f)));
    let _e116 = sample_luma((inner_uv + vec2<f32>(step_uv.x, 0f)));
    let _e122 = sample_luma((inner_uv + vec2<f32>(-(step_uv.x), step_uv.y)));
    let _e127 = sample_luma((inner_uv + vec2<f32>(0f, step_uv.y)));
    let _e132 = sample_luma((inner_uv + vec2<f32>(step_uv.x, step_uv.y)));
    let gx = (((((-(_e93) - (2f * _e111)) - _e122) + _e105) + (2f * _e116)) + _e132);
    let gy = (((((-(_e93) - (2f * _e99)) - _e105) + _e122) + (2f * _e127)) + _e132);
    let _e159 = params.outline;
    let edge = (smoothstep(0.18f, 0.62f, (length(vec2<f32>(gx, gy)) * _e159)) * fg);
    let _e163 = srgb_to_linear(src);
    let _e164 = luma(_e163);
    let _e168 = params.posterize;
    let steps = max(2f, floor((_e168 + 0.5f)));
    let q_tone = (floor((clamp((1f - _e164), 0f, 0.999f) * steps)) / (steps - 1f));
    let sat = (max(src.x, max(src.y, src.z)) - min(src.x, min(src.y, src.z)));
    let warm = clamp((((src.x - src.z) * 0.9f) + 0.35f), 0f, 1f);
    let accent_mix = (smoothstep(0.22f, 0.65f, (sat * (0.45f + warm))) * fg);
    let _e215 = params.seed;
    let _e220 = vnoise(((px * 0.14f) + (_e215.xy * 211f)));
    let _e227 = params.tooth;
    let grain = (((_e220 - 0.5f) * 0.06f) * _e227);
    let _e231 = params.paper;
    let ground = clamp((_e231.xyz + vec3(grain)), vec3(0f), vec3(1f));
    let _e242 = params.ink;
    let _e246 = params.accent;
    let fill_col = mix(_e242.xyz, _e246.xyz, accent_mix);
    badge_col = mix(ground, fill_col, clamp(((q_tone * 0.85f) * fg), 0f, 1f));
    let _e257 = badge_col;
    let _e260 = params.ink;
    badge_col = mix(_e257, _e260.xyz, clamp((edge * 0.92f), 0f, 1f));
    let _e268 = badge_col;
    let _e271 = params.ink;
    badge_col = mix(_e268, _e271.xyz, (border_ring * 0.82f));
    let _e278 = params.paper;
    let outer = mix(_e278.xyz, vec3<f32>(0.88f, 0.86f, 0.82f), 0.35f);
    let _e286 = badge_col;
    let final_col = mix(outer, _e286, in_badge);
    return vec4<f32>(clamp(final_col, vec3(0f), vec3(1f)), 1f);
}

@vertex 
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;

    let x = ((f32((i32(vid) & 1i)) * 4f) - 1f);
    let y = ((f32(((i32(vid) >> 1u) & 1i)) * 4f) - 1f);
    out.pos = vec4<f32>(x, y, 0f, 1f);
    out.uv = vec2<f32>(((x * 0.5f) + 0.5f), (0.5f - (y * 0.5f)));
    let _e34 = out;
    return _e34;
}

@fragment 
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let _e2 = shade(in.uv);
    return _e2;
}

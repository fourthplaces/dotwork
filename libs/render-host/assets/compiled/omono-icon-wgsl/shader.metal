// language: metal2.4
#include <metal_stdlib>
#include <simd/simd.h>

using metal::uint;

struct FrameUniforms {
    metal::float2 resolution;
    float backing_scale;
    float mm_per_px;
    float ambient_secs;
    float cue_secs;
    float transition_secs;
    float calm;
};
struct Params {
    metal::float4 paper;
    metal::float4 ink;
    metal::float4 accent;
    float outline;
    float posterize;
    float cornerRadius;
    float tooth;
    float useMask;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    metal::float4 seed;
};
struct VsOut {
    metal::float4 pos;
    metal::float2 uv;
};

float hash21_(
    metal::float2 p_in
) {
    metal::float2 p = {};
    p = metal::fract(p_in * metal::float2(123.34, 456.21));
    metal::float2 _e7 = p;
    metal::float2 _e8 = p;
    metal::float2 _e9 = p;
    p = _e7 + metal::float2(metal::dot(_e8, _e9 + metal::float2(45.32)));
    float _e17 = p.x;
    float _e19 = p.y;
    return metal::fract(_e17 * _e19);
}

metal::float2 hash22_(
    metal::float2 p_in_1
) {
    metal::float3 p3_ = {};
    p3_ = metal::fract(metal::float3(p_in_1.x, p_in_1.y, p_in_1.x) * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e12 = p3_;
    metal::float3 _e13 = p3_;
    metal::float3 _e14 = p3_;
    p3_ = _e12 + metal::float3(metal::dot(_e13, _e14.yzx + metal::float3(33.33)));
    metal::float3 _e22 = p3_;
    metal::float3 _e24 = p3_;
    metal::float3 _e27 = p3_;
    return metal::fract((_e22.xx + _e24.yz) * _e27.zy);
}

float rm_noise_hash(
    metal::float2 p_in_2
) {
    metal::float2 p_1 = {};
    p_1 = metal::fract(p_in_2 * metal::float2(127.1, 311.7));
    metal::float2 _e7 = p_1;
    metal::float2 _e8 = p_1;
    metal::float2 _e9 = p_1;
    p_1 = _e7 + metal::float2(metal::dot(_e8, _e9 + metal::float2(19.19)));
    float _e17 = p_1.x;
    float _e19 = p_1.y;
    return metal::fract(_e17 * _e19);
}

float vnoise(
    metal::float2 p_2
) {
    metal::float2 i_1 = metal::floor(p_2);
    metal::float2 f = metal::fract(p_2);
    metal::float2 u = (f * f) * (metal::float2(3.0) - (2.0 * f));
    float _e10 = rm_noise_hash(i_1);
    float _e15 = rm_noise_hash(i_1 + metal::float2(1.0, 0.0));
    float _e20 = rm_noise_hash(i_1 + metal::float2(0.0, 1.0));
    float _e25 = rm_noise_hash(i_1 + metal::float2(1.0, 1.0));
    return metal::mix(metal::mix(_e10, _e15, u.x), metal::mix(_e20, _e25, u.x), u.y);
}

float fbm(
    metal::float2 p_in_3
) {
    metal::float2 p_3 = {};
    float val = 0.0;
    float amp = 0.5;
    int i = 0;
    p_3 = p_in_3;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e27 = i;
            i = _e27 + 1;
        }
        loop_init = false;
        int _e8 = i;
        if (_e8 < 4) {
        } else {
            break;
        }
        {
            float _e11 = val;
            float _e12 = amp;
            metal::float2 _e13 = p_3;
            float _e14 = vnoise(_e13);
            val = _e11 + (_e12 * _e14);
            metal::float2 _e17 = p_3;
            p_3 = (_e17 * 2.03) + metal::float2(17.1, 31.7);
            float _e24 = amp;
            amp = _e24 * 0.5;
        }
#define LOOP_IS_BOUNDED { volatile bool unpredictable_break_from_loop = false; if (unpredictable_break_from_loop) break; }
        LOOP_IS_BOUNDED
    }
    float _e30 = val;
    return _e30;
}

float luma(
    metal::float3 rgb
) {
    return metal::dot(rgb, metal::float3(0.2126, 0.7152, 0.0722));
}

metal::float3 srgb_to_linear(
    metal::float3 c
) {
    return metal::pow(metal::max(c, metal::float3(0.0)), metal::float3(2.2));
}

metal::float3 linear_to_srgb(
    metal::float3 c_1
) {
    return metal::pow(metal::max(c_1, metal::float3(0.0)), metal::float3(0.45454547));
}

float rm_paper_hash(
    metal::float2 p_in_4
) {
    metal::float2 p_4 = {};
    p_4 = metal::fract(p_in_4 * metal::float2(0.1031, 0.103));
    metal::float2 _e7 = p_4;
    metal::float2 _e8 = p_4;
    metal::float2 _e9 = p_4;
    p_4 = _e7 + metal::float2(metal::dot(_e8, _e9.yx + metal::float2(33.33)));
    float _e18 = p_4.x;
    float _e20 = p_4.y;
    float _e23 = p_4.x;
    return metal::fract((_e18 + _e20) * _e23);
}

float paper_tooth(
    metal::float2 mm_pos,
    float strength,
    metal::float2 seed_offset
) {
    float _e7 = rm_paper_hash(metal::floor(mm_pos * 18.0) + seed_offset);
    float fine = _e7 - 0.5;
    float fiber_a = (metal::sin(((mm_pos.x * 6.2) + (mm_pos.y * 1.3)) + seed_offset.x) * 0.5) + 0.5;
    float fiber_b = (metal::sin(((mm_pos.y * 8.1) - (mm_pos.x * 0.9)) + seed_offset.y) * 0.5) + 0.5;
    float tooth = (fine * 0.12) + (((fiber_a * fiber_b) - 0.25) * 0.08);
    return metal::clamp(1.0 + (tooth * strength), 0.82, 1.12);
}

float sd_rounded_box(
    metal::float2 p_5,
    metal::float2 b,
    float r
) {
    metal::float2 q = (metal::abs(p_5) - b) + metal::float2(r, r);
    return (metal::min(metal::max(q.x, q.y), 0.0) + metal::length(metal::max(q, metal::float2(0.0, 0.0)))) - r;
}

float sample_luma(
    metal::float2 uv,
    metal::texture2d<float, metal::access::sample> source_tex,
    metal::sampler source_samp
) {
    metal::float4 _e8 = source_tex.sample(source_samp, metal::clamp(uv, metal::float2(0.0), metal::float2(1.0)));
    metal::float3 s = _e8.xyz;
    metal::float3 _e10 = srgb_to_linear(s);
    float _e11 = luma(_e10);
    return _e11;
}

metal::float4 shade(
    metal::float2 uv_1,
    constant FrameUniforms& frame,
    constant Params& params,
    metal::texture2d<float, metal::access::sample> source_tex,
    metal::sampler source_samp,
    metal::texture2d<float, metal::access::sample> mask_tex,
    metal::sampler mask_samp
) {
    metal::float3 badge_col = {};
    metal::float2 _e3 = frame.resolution;
    metal::float2 px = uv_1 * _e3;
    metal::float2 _e10 = frame.resolution;
    metal::float2 texel = metal::float2(1.0, 1.0) / metal::max(_e10, metal::float2(1.0, 1.0));
    metal::float2 p_norm = uv_1 - metal::float2(0.5, 0.5);
    float _e25 = params.cornerRadius;
    float _e29 = sd_rounded_box(p_norm, metal::float2(0.44, 0.44), metal::clamp(_e25, 0.0, 0.43));
    float aa = metal::max(texel.x, texel.y) * 1.5;
    float in_badge = 1.0 - metal::smoothstep(-(aa), aa, _e29);
    float border_ring = (1.0 - metal::smoothstep(-(aa), aa, metal::abs(_e29 + 0.006) - 0.006)) * in_badge;
    metal::float2 inner_uv = metal::clamp((uv_1 - metal::float2(0.08, 0.08)) / metal::float2(0.84), metal::float2(0.0), metal::float2(1.0));
    metal::float4 _e63 = source_tex.sample(source_samp, inner_uv);
    metal::float3 src = _e63.xyz;
    metal::float4 _e67 = mask_tex.sample(mask_samp, inner_uv);
    float mask_raw = _e67.x;
    float _e75 = params.useMask;
    float fg = (_e75 > 0.5) ? metal::smoothstep(0.15, 0.85, mask_raw) : 1.0;
    float _e81 = params.outline;
    metal::float2 step_uv = texel * (1.2 + (_e81 * 0.9));
    float _e93 = sample_luma(inner_uv + metal::float2(-(step_uv.x), -(step_uv.y)), source_tex, source_samp);
    float _e99 = sample_luma(inner_uv + metal::float2(0.0, -(step_uv.y)), source_tex, source_samp);
    float _e105 = sample_luma(inner_uv + metal::float2(step_uv.x, -(step_uv.y)), source_tex, source_samp);
    float _e111 = sample_luma(inner_uv + metal::float2(-(step_uv.x), 0.0), source_tex, source_samp);
    float _e116 = sample_luma(inner_uv + metal::float2(step_uv.x, 0.0), source_tex, source_samp);
    float _e122 = sample_luma(inner_uv + metal::float2(-(step_uv.x), step_uv.y), source_tex, source_samp);
    float _e127 = sample_luma(inner_uv + metal::float2(0.0, step_uv.y), source_tex, source_samp);
    float _e132 = sample_luma(inner_uv + metal::float2(step_uv.x, step_uv.y), source_tex, source_samp);
    float gx = ((((-(_e93) - (2.0 * _e111)) - _e122) + _e105) + (2.0 * _e116)) + _e132;
    float gy = ((((-(_e93) - (2.0 * _e99)) - _e105) + _e122) + (2.0 * _e127)) + _e132;
    float _e159 = params.outline;
    float edge = metal::smoothstep(0.18, 0.62, metal::length(metal::float2(gx, gy)) * _e159) * fg;
    metal::float3 _e163 = srgb_to_linear(src);
    float _e164 = luma(_e163);
    float _e168 = params.posterize;
    float steps = metal::max(2.0, metal::floor(_e168 + 0.5));
    float q_tone = metal::floor(metal::clamp(1.0 - _e164, 0.0, 0.999) * steps) / (steps - 1.0);
    float sat = metal::max(src.x, metal::max(src.y, src.z)) - metal::min(src.x, metal::min(src.y, src.z));
    float warm = metal::clamp(((src.x - src.z) * 0.9) + 0.35, 0.0, 1.0);
    float accent_mix = metal::smoothstep(0.22, 0.65, sat * (0.45 + warm)) * fg;
    metal::float4 _e215 = params.seed;
    float _e220 = vnoise((px * 0.14) + (_e215.xy * 211.0));
    float _e227 = params.tooth;
    float grain = ((_e220 - 0.5) * 0.06) * _e227;
    metal::float4 _e231 = params.paper;
    metal::float3 ground = metal::clamp(_e231.xyz + metal::float3(grain), metal::float3(0.0), metal::float3(1.0));
    metal::float4 _e242 = params.ink;
    metal::float4 _e246 = params.accent;
    metal::float3 fill_col = metal::mix(_e242.xyz, _e246.xyz, accent_mix);
    badge_col = metal::mix(ground, fill_col, metal::clamp((q_tone * 0.85) * fg, 0.0, 1.0));
    metal::float3 _e257 = badge_col;
    metal::float4 _e260 = params.ink;
    badge_col = metal::mix(_e257, _e260.xyz, metal::clamp(edge * 0.92, 0.0, 1.0));
    metal::float3 _e268 = badge_col;
    metal::float4 _e271 = params.ink;
    badge_col = metal::mix(_e268, _e271.xyz, border_ring * 0.82);
    metal::float4 _e278 = params.paper;
    metal::float3 outer = metal::mix(_e278.xyz, metal::float3(0.88, 0.86, 0.82), 0.35);
    metal::float3 _e286 = badge_col;
    metal::float3 final_col = metal::mix(outer, _e286, in_badge);
    return metal::float4(metal::clamp(final_col, metal::float3(0.0), metal::float3(1.0)), 1.0);
}

struct vs_mainInput {
};
struct vs_mainOutput {
    metal::float4 pos [[position]];
    metal::float2 uv [[user(loc0), center_perspective]];
};
vertex vs_mainOutput vs_main(
  uint vid [[vertex_id]]
) {
    VsOut out = {};
    float x = (static_cast<float>(static_cast<int>(vid) & 1) * 4.0) - 1.0;
    float y = (static_cast<float>((static_cast<int>(vid) >> 1u) & 1) * 4.0) - 1.0;
    out.pos = metal::float4(x, y, 0.0, 1.0);
    out.uv = metal::float2((x * 0.5) + 0.5, 0.5 - (y * 0.5));
    VsOut _e34 = out;
    const auto _tmp = _e34;
    return vs_mainOutput { _tmp.pos, _tmp.uv };
}


struct fs_mainInput {
    metal::float2 uv [[user(loc0), center_perspective]];
};
struct fs_mainOutput {
    metal::float4 member_1 [[color(0)]];
};
fragment fs_mainOutput fs_main(
  fs_mainInput varyings_1 [[stage_in]]
, metal::float4 pos [[position]]
, constant FrameUniforms& frame [[user(fake0)]]
, constant Params& params [[user(fake0)]]
, metal::texture2d<float, metal::access::sample> source_tex [[user(fake0)]]
, metal::sampler source_samp [[user(fake0)]]
, metal::texture2d<float, metal::access::sample> mask_tex [[user(fake0)]]
, metal::sampler mask_samp [[user(fake0)]]
) {
    const VsOut in = { pos, varyings_1.uv };
    metal::float4 _e2 = shade(in.uv, frame, params, source_tex, source_samp, mask_tex, mask_samp);
    return fs_mainOutput { _e2 };
}

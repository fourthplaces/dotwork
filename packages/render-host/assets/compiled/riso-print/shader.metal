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
    metal::float4 inkPrimary;
    metal::float4 inkSecondary;
    float screenCell;
    float dotGain;
    float misregister;
    float tooth;
    float contrast;
    float invertSource;
    float useMask;
    float _pad0_;
    metal::float4 seed;
};
struct VsOut {
    metal::float4 pos;
    metal::float2 uv;
};

float rm_noise_hash(
    metal::float2 p_in
) {
    metal::float2 p = {};
    p = metal::fract(p_in * metal::float2(127.1, 311.7));
    metal::float2 _e7 = p;
    metal::float2 _e8 = p;
    metal::float2 _e9 = p;
    p = _e7 + metal::float2(metal::dot(_e8, _e9 + metal::float2(19.19)));
    float _e17 = p.x;
    float _e19 = p.y;
    return metal::fract(_e17 * _e19);
}

float vnoise(
    metal::float2 p_1
) {
    metal::float2 i_1 = metal::floor(p_1);
    metal::float2 f = metal::fract(p_1);
    metal::float2 u = (f * f) * (metal::float2(3.0) - (2.0 * f));
    float _e10 = rm_noise_hash(i_1);
    float _e15 = rm_noise_hash(i_1 + metal::float2(1.0, 0.0));
    float _e20 = rm_noise_hash(i_1 + metal::float2(0.0, 1.0));
    float _e25 = rm_noise_hash(i_1 + metal::float2(1.0, 1.0));
    return metal::mix(metal::mix(_e10, _e15, u.x), metal::mix(_e20, _e25, u.x), u.y);
}

float fbm(
    metal::float2 p_in_1
) {
    metal::float2 p_2 = {};
    float val = 0.0;
    float amp = 0.5;
    int i = 0;
    p_2 = p_in_1;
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
            metal::float2 _e13 = p_2;
            float _e14 = vnoise(_e13);
            val = _e11 + (_e12 * _e14);
            metal::float2 _e17 = p_2;
            p_2 = (_e17 * 2.03) + metal::float2(17.1, 31.7);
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

float halftone_dot(
    metal::float2 px,
    float angle_rad,
    float cell_px,
    float density,
    float dot_gain
) {
    float ca = metal::cos(angle_rad);
    float sa = metal::sin(angle_rad);
    metal::float2 rot = metal::float2((ca * px.x) - (sa * px.y), (sa * px.x) + (ca * px.y));
    float cell = metal::max(cell_px, 1.0);
    metal::float2 local = metal::fract(rot / metal::float2(cell)) - metal::float2(0.5);
    float dist = metal::length(local);
    float r = metal::clamp(metal::sqrt(metal::clamp(density, 0.0, 1.0)) * (0.58 + (dot_gain * 0.35)), 0.0, 0.78);
    float aa = 1.2 / cell;
    return 1.0 - metal::smoothstep(r - aa, r + aa, dist);
}

float rm_paper_hash(
    metal::float2 p_in_2
) {
    metal::float2 p_3 = {};
    p_3 = metal::fract(p_in_2 * metal::float2(0.1031, 0.103));
    metal::float2 _e7 = p_3;
    metal::float2 _e8 = p_3;
    metal::float2 _e9 = p_3;
    p_3 = _e7 + metal::float2(metal::dot(_e8, _e9.yx + metal::float2(33.33)));
    float _e18 = p_3.x;
    float _e20 = p_3.y;
    float _e23 = p_3.x;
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

metal::float3 blend_multiply(
    metal::float3 base_col,
    metal::float3 top_col,
    float coverage
) {
    metal::float3 overprint = base_col * top_col;
    return metal::mix(base_col, overprint, metal::clamp(coverage, 0.0, 1.0));
}

metal::float3 blend_screen(
    metal::float3 base_col_1,
    metal::float3 top_col_1,
    float coverage_1
) {
    metal::float3 scr = metal::float3(1.0) - ((metal::float3(1.0) - base_col_1) * (metal::float3(1.0) - top_col_1));
    return metal::mix(base_col_1, scr, metal::clamp(coverage_1, 0.0, 1.0));
}

metal::float4 shade(
    metal::float2 uv,
    constant FrameUniforms& frame,
    constant Params& params
) {
    float tone_a = {};
    float tone_b = {};
    metal::float3 col = {};
    metal::float2 _e3 = frame.resolution;
    metal::float2 px_1 = uv * _e3;
    float _e8 = frame.mm_per_px;
    float _e11 = frame.mm_per_px;
    float mm_scale = (_e11 > 0.0) ? _e8 : 0.0846667;
    metal::float2 mm_pos_1 = px_1 * mm_scale;
    metal::float2 p_4 = (uv - metal::float2(0.5)) * 2.2;
    float radial = 1.0 - metal::smoothstep(0.15, 0.95, metal::length(p_4));
    metal::float4 _e31 = params.seed;
    float _e38 = frame.ambient_secs;
    float _e44 = fbm(((uv * 3.8) + (_e31.xy * 7.0)) + metal::float2(_e38 * 0.05, 0.0));
    float _e52 = params.contrast;
    tone_a = metal::clamp(((radial * 0.75) + (_e44 * 0.45)) * _e52, 0.0, 1.0);
    float _e69 = params.contrast;
    tone_b = metal::clamp((((1.0 - radial) * 0.55) + ((1.0 - _e44) * 0.5)) * _e69, 0.0, 1.0);
    float _e77 = params.invertSource;
    if (_e77 > 0.5) {
        float _e80 = tone_a;
        tone_a = 1.0 - _e80;
        float _e83 = tone_b;
        tone_b = 1.0 - _e83;
    }
    float _e88 = params.misregister;
    float _e91 = params.misregister;
    metal::float2 offset_b = metal::float2(_e88, -(_e91) * 0.65);
    float _e98 = params.screenCell;
    float cell_1 = metal::max(_e98, 2.0);
    float _e102 = tone_a;
    float _e105 = params.dotGain;
    float _e106 = halftone_dot(px_1, 0.261799, cell_1, _e102, _e105);
    float _e109 = tone_b;
    float _e112 = params.dotGain;
    float _e113 = halftone_dot(px_1 + offset_b, 1.308997, cell_1, _e109, _e112);
    float _e116 = params.tooth;
    metal::float4 _e119 = params.seed;
    float _e123 = paper_tooth(mm_pos_1, _e116, _e119.zw * 40.0);
    metal::float4 _e126 = params.paper;
    col = _e126.xyz * _e123;
    metal::float3 _e130 = col;
    metal::float4 _e133 = params.inkPrimary;
    metal::float3 _e137 = blend_multiply(_e130, _e133.xyz, _e106 * 0.92);
    col = _e137;
    metal::float3 _e138 = col;
    metal::float4 _e141 = params.inkSecondary;
    metal::float3 _e145 = blend_multiply(_e138, _e141.xyz, _e113 * 0.88);
    col = _e145;
    metal::float3 _e146 = col;
    return metal::float4(_e146, 1.0);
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
) {
    const VsOut in = { pos, varyings_1.uv };
    metal::float4 _e2 = shade(in.uv, frame, params);
    return fs_mainOutput { _e2 };
}

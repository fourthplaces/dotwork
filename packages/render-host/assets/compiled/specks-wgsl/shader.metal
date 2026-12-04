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
    float density;
    float radius;
    float tooth;
    float drift;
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

float rm_paper_hash(
    metal::float2 p_in_2
) {
    metal::float2 p_1 = {};
    p_1 = metal::fract(p_in_2 * metal::float2(0.1031, 0.103));
    metal::float2 _e7 = p_1;
    metal::float2 _e8 = p_1;
    metal::float2 _e9 = p_1;
    p_1 = _e7 + metal::float2(metal::dot(_e8, _e9.yx + metal::float2(33.33)));
    float _e18 = p_1.x;
    float _e20 = p_1.y;
    float _e23 = p_1.x;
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
    metal::float2 _e3 = frame.resolution;
    metal::float2 px = uv * _e3;
    float _e8 = frame.mm_per_px;
    float _e11 = frame.mm_per_px;
    float mm_scale = (_e11 > 0.0) ? _e8 : 0.0846667;
    metal::float2 mm_pos_1 = px * mm_scale;
    float _e18 = frame.ambient_secs;
    float _e21 = params.drift;
    float _e26 = frame.calm;
    float motion = (_e26 > 0.5) ? 0.0 : (_e18 * _e21);
    float _e32 = params.density;
    metal::float4 _e41 = params.seed;
    metal::float2 grid_uv = ((uv * _e32) + metal::float2(0.0, motion * 0.4)) + (_e41.xy * 13.0);
    metal::float2 cell = metal::floor(grid_uv);
    metal::float2 local = metal::fract(grid_uv);
    metal::float4 _e50 = params.seed;
    metal::float2 _e55 = hash22_(cell + (_e50.zw * 31.0));
    float _e58 = params.radius;
    float _e63 = hash21_(cell + metal::float2(7.3, 19.1));
    float speck_r = metal::min(_e58 * (0.45 + (0.85 * _e63)), 0.44);
    float margin = speck_r + 0.04;
    metal::float2 center = metal::float2(margin) + (_e55 * metal::max(0.0, 1.0 - (2.0 * margin)));
    float d = metal::length(local - center);
    float _e87 = frame.resolution.x;
    float _e90 = params.density;
    float aa = 1.5 / metal::max(_e87 / metal::max(_e90, 1.0), 1.0);
    float cov = 1.0 - metal::smoothstep(speck_r - aa, speck_r + aa, d);
    float _e107 = hash21_(cell + metal::float2(41.7, 3.1));
    bool is_accent = _e107 > 0.78;
    metal::float4 _e112 = params.ink;
    metal::float4 _e116 = params.accent;
    metal::float3 chosen_ink = is_accent ? _e116.xyz : _e112.xyz;
    float _e121 = params.tooth;
    metal::float4 _e124 = params.seed;
    float _e128 = paper_tooth(mm_pos_1, _e121, _e124.xy * 50.0);
    metal::float4 _e131 = params.paper;
    metal::float3 paper_col = _e131.xyz * _e128;
    metal::float3 _e136 = blend_multiply(paper_col, chosen_ink, cov * 0.92);
    return metal::float4(_e136, 1.0);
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

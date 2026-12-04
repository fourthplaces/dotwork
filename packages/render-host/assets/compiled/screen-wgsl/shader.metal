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
    metal::float4 ink1_;
    metal::float4 ink2_;
    metal::float4 paper;
    float field;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    metal::float4 seed;
    float screen;
    float cell;
    float angle1_;
    float angle2_;
    float gain;
    float tooth;
    float _pad3_;
    float _pad4_;
};
struct VsOut {
    metal::float4 pos;
    metal::float2 uv;
};
constant float SC_SHEET = 1100.0;

float hash_11_(
    float p
) {
    float q = {};
    q = metal::fract(p * 0.1031);
    float _e5 = q;
    float _e6 = q;
    q = _e5 * (_e6 + 33.33);
    float _e10 = q;
    float _e11 = q;
    float _e12 = q;
    q = _e10 * (_e11 + _e12);
    float _e15 = q;
    return metal::fract(_e15);
}

float hash_12_(
    metal::float2 p_1
) {
    metal::float3 p3_ = {};
    p3_ = metal::fract(p_1.xyx * 0.1031);
    metal::float3 _e6 = p3_;
    metal::float3 _e7 = p3_;
    metal::float3 _e8 = p3_;
    p3_ = _e6 + metal::float3(metal::dot(_e7, _e8.yzx + metal::float3(33.33)));
    float _e17 = p3_.x;
    float _e19 = p3_.y;
    float _e22 = p3_.z;
    return metal::fract((_e17 + _e19) * _e22);
}

float hash_13_(
    metal::float3 p_2
) {
    metal::float3 p3_1 = {};
    p3_1 = metal::fract(p_2 * 0.1031);
    metal::float3 _e5 = p3_1;
    metal::float3 _e6 = p3_1;
    metal::float3 _e7 = p3_1;
    p3_1 = _e5 + metal::float3(metal::dot(_e6, _e7.zyx + metal::float3(31.32)));
    float _e16 = p3_1.x;
    float _e18 = p3_1.y;
    float _e21 = p3_1.z;
    return metal::fract((_e16 + _e18) * _e21);
}

metal::float2 hash_21_(
    float p_3
) {
    metal::float3 p3_2 = {};
    p3_2 = metal::fract(metal::float3(p_3) * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p3_2;
    metal::float3 _e10 = p3_2;
    metal::float3 _e11 = p3_2;
    p3_2 = _e9 + metal::float3(metal::dot(_e10, _e11.yzx + metal::float3(33.33)));
    metal::float3 _e19 = p3_2;
    metal::float3 _e21 = p3_2;
    metal::float3 _e24 = p3_2;
    return metal::fract((_e19.xx + _e21.yz) * _e24.zy);
}

metal::float2 hash_22_(
    metal::float2 p_4
) {
    metal::float3 p3_3 = {};
    p3_3 = metal::fract(p_4.xyx * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p3_3;
    metal::float3 _e10 = p3_3;
    metal::float3 _e11 = p3_3;
    p3_3 = _e9 + metal::float3(metal::dot(_e10, _e11.yzx + metal::float3(33.33)));
    metal::float3 _e19 = p3_3;
    metal::float3 _e21 = p3_3;
    metal::float3 _e24 = p3_3;
    return metal::fract((_e19.xx + _e21.yz) * _e24.zy);
}

metal::float2 hash_23_(
    metal::float3 p_5
) {
    metal::float3 p3_4 = {};
    p3_4 = metal::fract(p_5 * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e8 = p3_4;
    metal::float3 _e9 = p3_4;
    metal::float3 _e10 = p3_4;
    p3_4 = _e8 + metal::float3(metal::dot(_e9, _e10.yzx + metal::float3(33.33)));
    metal::float3 _e18 = p3_4;
    metal::float3 _e20 = p3_4;
    metal::float3 _e23 = p3_4;
    return metal::fract((_e18.xx + _e20.yz) * _e23.zy);
}

metal::float3 hash_31_(
    float p_6
) {
    metal::float3 p3_5 = {};
    p3_5 = metal::fract(metal::float3(p_6) * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p3_5;
    metal::float3 _e10 = p3_5;
    metal::float3 _e11 = p3_5;
    p3_5 = _e9 + metal::float3(metal::dot(_e10, _e11.yzx + metal::float3(33.33)));
    metal::float3 _e19 = p3_5;
    metal::float3 _e21 = p3_5;
    metal::float3 _e24 = p3_5;
    return metal::fract((_e19.xxy + _e21.yzz) * _e24.zyx);
}

metal::float3 hash_32_(
    metal::float2 p_7
) {
    metal::float3 p3_6 = {};
    p3_6 = metal::fract(p_7.xyx * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p3_6;
    metal::float3 _e10 = p3_6;
    metal::float3 _e11 = p3_6;
    p3_6 = _e9 + metal::float3(metal::dot(_e10, _e11.yxz + metal::float3(33.33)));
    metal::float3 _e19 = p3_6;
    metal::float3 _e21 = p3_6;
    metal::float3 _e24 = p3_6;
    return metal::fract((_e19.xxy + _e21.yzz) * _e24.zyx);
}

metal::float3 hash_33_(
    metal::float3 p_8
) {
    metal::float3 p3_7 = {};
    p3_7 = metal::fract(p_8 * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e8 = p3_7;
    metal::float3 _e9 = p3_7;
    metal::float3 _e10 = p3_7;
    p3_7 = _e8 + metal::float3(metal::dot(_e9, _e10.yxz + metal::float3(33.33)));
    metal::float3 _e18 = p3_7;
    metal::float3 _e20 = p3_7;
    metal::float3 _e23 = p3_7;
    return metal::fract((_e18.xxy + _e20.yxx) * _e23.zyx);
}

metal::float4 hash_42_(
    metal::float2 p_9
) {
    metal::float4 p4_ = {};
    p4_ = metal::fract(p_9.xyxy * metal::float4(0.1031, 0.103, 0.0973, 0.1099));
    metal::float4 _e10 = p4_;
    metal::float4 _e11 = p4_;
    metal::float4 _e12 = p4_;
    p4_ = _e10 + metal::float4(metal::dot(_e11, _e12.wzxy + metal::float4(33.33)));
    metal::float4 _e20 = p4_;
    metal::float4 _e22 = p4_;
    metal::float4 _e25 = p4_;
    return metal::fract((_e20.xxyz + _e22.yzzw) * _e25.zywx);
}

uint hash_pcg(
    uint v
) {
    uint state = (v * 747796405u) + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

metal::uint2 hash_pcg2_(
    metal::uint2 v_1
) {
    metal::uint2 w = {};
    w = (v_1 * 1664525u) + metal::uint2(1013904223u);
    uint _e9 = w.x;
    uint _e11 = w.y;
    w.x = _e9 + (_e11 * 1664525u);
    uint _e17 = w.y;
    uint _e19 = w.x;
    w.y = _e17 + (_e19 * 1664525u);
    metal::uint2 _e23 = w;
    metal::uint2 _e24 = w;
    w = _e23 ^ (_e24 >> metal::uint2(16u));
    uint _e31 = w.x;
    uint _e33 = w.y;
    w.x = _e31 + (_e33 * 1664525u);
    uint _e39 = w.y;
    uint _e41 = w.x;
    w.y = _e39 + (_e41 * 1664525u);
    metal::uint2 _e45 = w;
    metal::uint2 _e46 = w;
    w = _e45 ^ (_e46 >> metal::uint2(16u));
    metal::uint2 _e51 = w;
    return _e51;
}

float hash_cell(
    metal::int2 c
) {
    metal::uint2 _e2 = hash_pcg2_(as_type<metal::uint2>(c));
    return static_cast<float>(_e2.x >> 8u) * 0.000000059604645;
}

metal::uint3 hash_pcg3_(
    metal::uint3 v_2
) {
    metal::uint3 w_1 = {};
    w_1 = (v_2 * 1664525u) + metal::uint3(1013904223u);
    uint _e9 = w_1.x;
    uint _e11 = w_1.y;
    uint _e13 = w_1.z;
    w_1.x = _e9 + (_e11 * _e13);
    uint _e18 = w_1.y;
    uint _e20 = w_1.z;
    uint _e22 = w_1.x;
    w_1.y = _e18 + (_e20 * _e22);
    uint _e27 = w_1.z;
    uint _e29 = w_1.x;
    uint _e31 = w_1.y;
    w_1.z = _e27 + (_e29 * _e31);
    metal::uint3 _e34 = w_1;
    metal::uint3 _e35 = w_1;
    w_1 = _e34 ^ (_e35 >> metal::uint3(16u));
    uint _e42 = w_1.x;
    uint _e44 = w_1.y;
    uint _e46 = w_1.z;
    w_1.x = _e42 + (_e44 * _e46);
    uint _e51 = w_1.y;
    uint _e53 = w_1.z;
    uint _e55 = w_1.x;
    w_1.y = _e51 + (_e53 * _e55);
    uint _e60 = w_1.z;
    uint _e62 = w_1.x;
    uint _e64 = w_1.y;
    w_1.z = _e60 + (_e62 * _e64);
    metal::uint3 _e67 = w_1;
    return _e67;
}

metal::float3 hash_cell3_(
    metal::int3 c_1
) {
    metal::uint3 _e2 = hash_pcg3_(as_type<metal::uint3>(c_1));
    return static_cast<metal::float3>(_e2 >> metal::uint3(8u)) * 0.000000059604645;
}

float noise_value2_(
    metal::float2 p_10
) {
    metal::float2 i_6 = metal::floor(p_10);
    metal::float2 f = metal::fract(p_10);
    metal::float2 u = (f * f) * (metal::float2(3.0) - (2.0 * f));
    float _e10 = hash_12_(i_6);
    float _e15 = hash_12_(i_6 + metal::float2(1.0, 0.0));
    float _e20 = hash_12_(i_6 + metal::float2(0.0, 1.0));
    float _e25 = hash_12_(i_6 + metal::float2(1.0, 1.0));
    return metal::mix(metal::mix(_e10, _e15, u.x), metal::mix(_e20, _e25, u.x), u.y);
}

float noise_value3_(
    metal::float3 p_11
) {
    metal::float3 i_7 = metal::floor(p_11);
    metal::float3 f_1 = metal::fract(p_11);
    metal::float3 u_1 = (f_1 * f_1) * (metal::float3(3.0) - (2.0 * f_1));
    float _e10 = hash_13_(i_7);
    float _e16 = hash_13_(i_7 + metal::float3(1.0, 0.0, 0.0));
    float a_1 = metal::mix(_e10, _e16, u_1.x);
    float _e24 = hash_13_(i_7 + metal::float3(0.0, 1.0, 0.0));
    float _e30 = hash_13_(i_7 + metal::float3(1.0, 1.0, 0.0));
    float b_1 = metal::mix(_e24, _e30, u_1.x);
    float _e38 = hash_13_(i_7 + metal::float3(0.0, 0.0, 1.0));
    float _e44 = hash_13_(i_7 + metal::float3(1.0, 0.0, 1.0));
    float c_6 = metal::mix(_e38, _e44, u_1.x);
    float _e52 = hash_13_(i_7 + metal::float3(0.0, 1.0, 1.0));
    float _e58 = hash_13_(i_7 + metal::float3(1.0, 1.0, 1.0));
    float d = metal::mix(_e52, _e58, u_1.x);
    return metal::mix(metal::mix(a_1, b_1, u_1.y), metal::mix(c_6, d, u_1.y), u_1.z);
}

metal::float2 noise_grad2_(
    metal::float2 i
) {
    float _e1 = hash_12_(i);
    float a_2 = _e1 * 6.2831855;
    return metal::float2(metal::cos(a_2), metal::sin(a_2));
}

float noise_gradient2_(
    metal::float2 p_12
) {
    metal::float2 i_8 = metal::floor(p_12);
    metal::float2 f_2 = metal::fract(p_12);
    metal::float2 u_2 = ((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    metal::float2 _e15 = noise_grad2_(i_8);
    float a_3 = metal::dot(_e15, f_2);
    metal::float2 _e21 = noise_grad2_(i_8 + metal::float2(1.0, 0.0));
    float b_2 = metal::dot(_e21, f_2 - metal::float2(1.0, 0.0));
    metal::float2 _e31 = noise_grad2_(i_8 + metal::float2(0.0, 1.0));
    float c_7 = metal::dot(_e31, f_2 - metal::float2(0.0, 1.0));
    metal::float2 _e41 = noise_grad2_(i_8 + metal::float2(1.0, 1.0));
    float d_1 = metal::dot(_e41, f_2 - metal::float2(1.0, 1.0));
    return 1.4142137 * metal::mix(metal::mix(a_3, b_2, u_2.x), metal::mix(c_7, d_1, u_2.x), u_2.y);
}

metal::float3 noise_grad3_(
    metal::float3 i_1
) {
    metal::float3 _e1 = hash_33_(i_1);
    return metal::normalize(((_e1 * 2.0) - metal::float3(1.0)) + metal::float3(0.0001));
}

float noise_gradient3_(
    metal::float3 p_13
) {
    metal::float3 i_9 = metal::floor(p_13);
    metal::float3 f_3 = metal::fract(p_13);
    metal::float3 u_3 = ((f_3 * f_3) * f_3) * ((f_3 * ((f_3 * 6.0) - metal::float3(15.0))) + metal::float3(10.0));
    metal::float3 _e15 = noise_grad3_(i_9);
    metal::float3 _e22 = noise_grad3_(i_9 + metal::float3(1.0, 0.0, 0.0));
    float a_4 = metal::mix(metal::dot(_e15, f_3), metal::dot(_e22, f_3 - metal::float3(1.0, 0.0, 0.0)), u_3.x);
    metal::float3 _e36 = noise_grad3_(i_9 + metal::float3(0.0, 1.0, 0.0));
    metal::float3 _e48 = noise_grad3_(i_9 + metal::float3(1.0, 1.0, 0.0));
    float b_3 = metal::mix(metal::dot(_e36, f_3 - metal::float3(0.0, 1.0, 0.0)), metal::dot(_e48, f_3 - metal::float3(1.0, 1.0, 0.0)), u_3.x);
    metal::float3 _e62 = noise_grad3_(i_9 + metal::float3(0.0, 0.0, 1.0));
    metal::float3 _e74 = noise_grad3_(i_9 + metal::float3(1.0, 0.0, 1.0));
    float c_8 = metal::mix(metal::dot(_e62, f_3 - metal::float3(0.0, 0.0, 1.0)), metal::dot(_e74, f_3 - metal::float3(1.0, 0.0, 1.0)), u_3.x);
    metal::float3 _e88 = noise_grad3_(i_9 + metal::float3(0.0, 1.0, 1.0));
    metal::float3 _e100 = noise_grad3_(i_9 + metal::float3(1.0, 1.0, 1.0));
    float d_2 = metal::mix(metal::dot(_e88, f_3 - metal::float3(0.0, 1.0, 1.0)), metal::dot(_e100, f_3 - metal::float3(1.0, 1.0, 1.0)), u_3.x);
    return 1.1547005 * metal::mix(metal::mix(a_4, b_3, u_3.y), metal::mix(c_8, d_2, u_3.y), u_3.z);
}

metal::float2 noise_octave2_(
    metal::float2 p_14
) {
    return (metal::float2((1.6 * p_14.x) - (1.2 * p_14.y), (1.2 * p_14.x) + (1.6 * p_14.y)) * 1.015) + metal::float2(17.1);
}

float noise_fbm2_(
    metal::float2 p_15,
    int octaves
) {
    metal::float2 q_1 = {};
    float s = 0.0;
    float w_2 = 0.5;
    float sum = 0.0;
    int i_2 = 0;
    q_1 = p_15;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e28 = i_2;
            i_2 = _e28 + 1;
        }
        loop_init = false;
        int _e11 = i_2;
        if (_e11 < octaves) {
        } else {
            break;
        }
        {
            float _e13 = w_2;
            metal::float2 _e14 = q_1;
            float _e15 = noise_gradient2_(_e14);
            float _e17 = s;
            s = _e17 + (_e13 * _e15);
            float _e19 = w_2;
            float _e20 = sum;
            sum = _e20 + _e19;
            metal::float2 _e22 = q_1;
            metal::float2 _e23 = noise_octave2_(_e22);
            q_1 = _e23;
            float _e25 = w_2;
            w_2 = _e25 * 0.5;
        }
#define LOOP_IS_BOUNDED { volatile bool unpredictable_break_from_loop = false; if (unpredictable_break_from_loop) break; }
        LOOP_IS_BOUNDED
    }
    float _e30 = s;
    float _e31 = sum;
    return _e30 / metal::max(_e31, 0.000001);
}

float noise_fbm3_(
    metal::float3 p_16,
    int octaves_1
) {
    metal::float3 q_2 = {};
    float s_1 = 0.0;
    float w_3 = 0.5;
    float sum_1 = 0.0;
    int i_3 = 0;
    q_2 = p_16;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e36 = i_3;
            i_3 = _e36 + 1;
        }
        loop_init_1 = false;
        int _e11 = i_3;
        if (_e11 < octaves_1) {
        } else {
            break;
        }
        {
            float _e13 = w_3;
            metal::float3 _e14 = q_2;
            float _e15 = noise_gradient3_(_e14);
            float _e17 = s_1;
            s_1 = _e17 + (_e13 * _e15);
            float _e19 = w_3;
            float _e20 = sum_1;
            sum_1 = _e20 + _e19;
            metal::float3 _e22 = q_2;
            metal::float2 _e24 = noise_octave2_(_e22.xy);
            float _e26 = q_2.z;
            q_2 = metal::float3(_e24, (_e26 * 2.03) + 11.3);
            float _e33 = w_3;
            w_3 = _e33 * 0.5;
        }
        LOOP_IS_BOUNDED
    }
    float _e38 = s_1;
    float _e39 = sum_1;
    return _e38 / metal::max(_e39, 0.000001);
}

float noise_fbmValue2_(
    metal::float2 p_17,
    int octaves_2
) {
    metal::float2 q_3 = {};
    float s_2 = 0.0;
    float w_4 = 0.5;
    float sum_2 = 0.0;
    int i_4 = 0;
    q_3 = p_17;
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e28 = i_4;
            i_4 = _e28 + 1;
        }
        loop_init_2 = false;
        int _e11 = i_4;
        if (_e11 < octaves_2) {
        } else {
            break;
        }
        {
            float _e13 = w_4;
            metal::float2 _e14 = q_3;
            float _e15 = noise_value2_(_e14);
            float _e17 = s_2;
            s_2 = _e17 + (_e13 * _e15);
            float _e19 = w_4;
            float _e20 = sum_2;
            sum_2 = _e20 + _e19;
            metal::float2 _e22 = q_3;
            metal::float2 _e23 = noise_octave2_(_e22);
            q_3 = _e23;
            float _e25 = w_4;
            w_4 = _e25 * 0.5;
        }
        LOOP_IS_BOUNDED
    }
    float _e30 = s_2;
    float _e31 = sum_2;
    return _e30 / metal::max(_e31, 0.000001);
}

float noise_ridged2_(
    metal::float2 p_18,
    int octaves_3
) {
    metal::float2 q_4 = {};
    float s_3 = 0.0;
    float w_5 = 0.5;
    float sum_3 = 0.0;
    int i_5 = 0;
    q_4 = p_18;
    bool loop_init_3 = true;
    while(true) {
        if (!loop_init_3) {
            int _e32 = i_5;
            i_5 = _e32 + 1;
        }
        loop_init_3 = false;
        int _e11 = i_5;
        if (_e11 < octaves_3) {
        } else {
            break;
        }
        {
            metal::float2 _e13 = q_4;
            float _e14 = noise_gradient2_(_e13);
            float n = 1.0 - metal::abs(_e14);
            float _e18 = w_5;
            float _e21 = s_3;
            s_3 = _e21 + ((_e18 * n) * n);
            float _e23 = w_5;
            float _e24 = sum_3;
            sum_3 = _e24 + _e23;
            metal::float2 _e26 = q_4;
            metal::float2 _e27 = noise_octave2_(_e26);
            q_4 = _e27;
            float _e29 = w_5;
            w_5 = _e29 * 0.5;
        }
        LOOP_IS_BOUNDED
    }
    float _e34 = s_3;
    float _e35 = sum_3;
    return _e34 / metal::max(_e35, 0.000001);
}

metal::float2 noise_warp2_(
    metal::float2 p_19,
    int octaves_4
) {
    float _e2 = noise_fbm2_(p_19, octaves_4);
    float _e7 = noise_fbm2_(p_19 + metal::float2(5.2, 1.3), octaves_4);
    return metal::float2(_e2, _e7);
}

float noise_cellValue2_(
    metal::float2 p_20
) {
    metal::float2 i_10 = metal::floor(p_20);
    metal::float2 f_4 = metal::fract(p_20);
    metal::float2 u_4 = (f_4 * f_4) * (metal::float2(3.0) - (2.0 * f_4));
    metal::int2 c_9 = static_cast<metal::int2>(i_10);
    float _e11 = hash_cell(c_9);
    float _e16 = hash_cell(c_9 + metal::int2(1, 0));
    float _e21 = hash_cell(c_9 + metal::int2(0, 1));
    float _e26 = hash_cell(c_9 + metal::int2(1, 1));
    return metal::mix(metal::mix(_e11, _e16, u_4.x), metal::mix(_e21, _e26, u_4.x), u_4.y);
}

float noise_cellValue3_(
    metal::float3 p_21
) {
    metal::float3 i_11 = metal::floor(p_21);
    metal::float3 f_5 = metal::fract(p_21);
    metal::float3 u_5 = (f_5 * f_5) * (metal::float3(3.0) - (2.0 * f_5));
    metal::int3 c_10 = static_cast<metal::int3>(i_11);
    metal::float3 _e11 = hash_cell3_(c_10);
    metal::float3 _e18 = hash_cell3_(c_10 + metal::int3(1, 0, 0));
    float a_5 = metal::mix(_e11.x, _e18.x, u_5.x);
    metal::float3 _e27 = hash_cell3_(c_10 + metal::int3(0, 1, 0));
    metal::float3 _e34 = hash_cell3_(c_10 + metal::int3(1, 1, 0));
    float b_4 = metal::mix(_e27.x, _e34.x, u_5.x);
    metal::float3 _e43 = hash_cell3_(c_10 + metal::int3(0, 0, 1));
    metal::float3 _e50 = hash_cell3_(c_10 + metal::int3(1, 0, 1));
    float c2_ = metal::mix(_e43.x, _e50.x, u_5.x);
    metal::float3 _e59 = hash_cell3_(c_10 + metal::int3(0, 1, 1));
    metal::float3 _e66 = hash_cell3_(c_10 + metal::int3(1, 1, 1));
    float d_3 = metal::mix(_e59.x, _e66.x, u_5.x);
    return metal::mix(metal::mix(a_5, b_4, u_5.y), metal::mix(c2_, d_3, u_5.y), u_5.z);
}

metal::float2 noise_cellGrad2_(
    metal::int2 c_2
) {
    float _e1 = hash_cell(c_2);
    float a_6 = _e1 * 6.2831855;
    return metal::float2(metal::cos(a_6), metal::sin(a_6));
}

float noise_cellGradient2_(
    metal::float2 p_22
) {
    metal::float2 i_12 = metal::floor(p_22);
    metal::float2 f_6 = metal::fract(p_22);
    metal::float2 u_6 = ((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    metal::int2 c_11 = static_cast<metal::int2>(i_12);
    metal::float2 _e16 = noise_cellGrad2_(c_11);
    float a_7 = metal::dot(_e16, f_6);
    metal::float2 _e22 = noise_cellGrad2_(c_11 + metal::int2(1, 0));
    float b_5 = metal::dot(_e22, f_6 - metal::float2(1.0, 0.0));
    metal::float2 _e32 = noise_cellGrad2_(c_11 + metal::int2(0, 1));
    float c2_1 = metal::dot(_e32, f_6 - metal::float2(0.0, 1.0));
    metal::float2 _e42 = noise_cellGrad2_(c_11 + metal::int2(1, 1));
    float d_4 = metal::dot(_e42, f_6 - metal::float2(1.0, 1.0));
    return 1.4142137 * metal::mix(metal::mix(a_7, b_5, u_6.x), metal::mix(c2_1, d_4, u_6.x), u_6.y);
}

metal::float3 noise_cellGrad3_(
    metal::int3 c_3
) {
    metal::float3 _e1 = hash_cell3_(c_3);
    return metal::normalize(((_e1 * 2.0) - metal::float3(1.0)) + metal::float3(0.0001));
}

float noise_cellGradient3_(
    metal::float3 p_23
) {
    metal::float3 i_13 = metal::floor(p_23);
    metal::float3 f_7 = metal::fract(p_23);
    metal::float3 u_7 = ((f_7 * f_7) * f_7) * ((f_7 * ((f_7 * 6.0) - metal::float3(15.0))) + metal::float3(10.0));
    metal::int3 c_12 = static_cast<metal::int3>(i_13);
    metal::float3 _e16 = noise_cellGrad3_(c_12);
    metal::float3 _e23 = noise_cellGrad3_(c_12 + metal::int3(1, 0, 0));
    float a_8 = metal::mix(metal::dot(_e16, f_7), metal::dot(_e23, f_7 - metal::float3(1.0, 0.0, 0.0)), u_7.x);
    metal::float3 _e37 = noise_cellGrad3_(c_12 + metal::int3(0, 1, 0));
    metal::float3 _e49 = noise_cellGrad3_(c_12 + metal::int3(1, 1, 0));
    float b_6 = metal::mix(metal::dot(_e37, f_7 - metal::float3(0.0, 1.0, 0.0)), metal::dot(_e49, f_7 - metal::float3(1.0, 1.0, 0.0)), u_7.x);
    metal::float3 _e63 = noise_cellGrad3_(c_12 + metal::int3(0, 0, 1));
    metal::float3 _e75 = noise_cellGrad3_(c_12 + metal::int3(1, 0, 1));
    float c2_2 = metal::mix(metal::dot(_e63, f_7 - metal::float3(0.0, 0.0, 1.0)), metal::dot(_e75, f_7 - metal::float3(1.0, 0.0, 1.0)), u_7.x);
    metal::float3 _e89 = noise_cellGrad3_(c_12 + metal::int3(0, 1, 1));
    metal::float3 _e101 = noise_cellGrad3_(c_12 + metal::int3(1, 1, 1));
    float d_5 = metal::mix(metal::dot(_e89, f_7 - metal::float3(0.0, 1.0, 1.0)), metal::dot(_e101, f_7 - metal::float3(1.0, 1.0, 1.0)), u_7.x);
    return 1.1547005 * metal::mix(metal::mix(a_8, b_6, u_7.y), metal::mix(c2_2, d_5, u_7.y), u_7.z);
}

metal::float3 color_toLinear(
    metal::float3 srgb
) {
    metal::float3 c_13 = metal::clamp(srgb, metal::float3(0.0), metal::float3(1.0));
    return metal::select(metal::pow((c_13 + metal::float3(0.055)) / metal::float3(1.055), metal::float3(2.4)), c_13 / metal::float3(12.92), c_13 <= metal::float3(0.04045));
}

metal::float3 color_toSRGB(
    metal::float3 linear
) {
    metal::float3 c_14 = metal::clamp(linear, metal::float3(0.0), metal::float3(1.0));
    return metal::select((1.055 * metal::pow(c_14, metal::float3(0.41666666))) - metal::float3(0.055), c_14 * 12.92, c_14 <= metal::float3(0.0031308));
}

float color_luminance(
    metal::float3 c_4
) {
    return metal::dot(c_4, metal::float3(0.2126, 0.7152, 0.0722));
}

metal::float3 color_toOKLab(
    metal::float3 c_5
) {
    float l = {};
    float m = {};
    float s_4 = {};
    l = ((0.41222146 * c_5.x) + (0.53633255 * c_5.y)) + (0.051445995 * c_5.z);
    m = ((0.2119035 * c_5.x) + (0.6806995 * c_5.y)) + (0.10739696 * c_5.z);
    s_4 = ((0.08830246 * c_5.x) + (0.28171885 * c_5.y)) + (0.6299787 * c_5.z);
    float _e37 = l;
    float _e39 = l;
    l = metal::sign(_e37) * metal::pow(metal::abs(_e39), 0.33333334);
    float _e44 = m;
    float _e46 = m;
    m = metal::sign(_e44) * metal::pow(metal::abs(_e46), 0.33333334);
    float _e51 = s_4;
    float _e53 = s_4;
    s_4 = metal::sign(_e51) * metal::pow(metal::abs(_e53), 0.33333334);
    float _e58 = l;
    float _e61 = m;
    float _e65 = s_4;
    float _e69 = l;
    float _e72 = m;
    float _e76 = s_4;
    float _e80 = l;
    float _e83 = m;
    float _e87 = s_4;
    return metal::float3(((0.21045426 * _e58) + (0.7936178 * _e61)) - (0.004072047 * _e65), ((1.9779985 * _e69) - (2.4285922 * _e72)) + (0.4505937 * _e76), ((0.025904037 * _e80) + (0.78277177 * _e83)) - (0.80867577 * _e87));
}

metal::float3 color_fromOKLab(
    metal::float3 lab
) {
    float l_1 = {};
    float m_1 = {};
    float s_5 = {};
    l_1 = (lab.x + (0.39633778 * lab.y)) + (0.21580376 * lab.z);
    m_1 = (lab.x - (0.105561346 * lab.y)) - (0.06385417 * lab.z);
    s_5 = (lab.x - (0.08948418 * lab.y)) - (1.2914855 * lab.z);
    float _e31 = l_1;
    float _e32 = l_1;
    float _e34 = l_1;
    l_1 = (_e31 * _e32) * _e34;
    float _e36 = m_1;
    float _e37 = m_1;
    float _e39 = m_1;
    m_1 = (_e36 * _e37) * _e39;
    float _e41 = s_5;
    float _e42 = s_5;
    float _e44 = s_5;
    s_5 = (_e41 * _e42) * _e44;
    float _e46 = l_1;
    float _e49 = m_1;
    float _e53 = s_5;
    float _e57 = l_1;
    float _e60 = m_1;
    float _e64 = s_5;
    float _e68 = l_1;
    float _e71 = m_1;
    float _e75 = s_5;
    return metal::float3(((4.0767417 * _e46) - (3.3077116 * _e49)) + (0.23096994 * _e53), ((-1.268438 * _e57) + (2.6097574 * _e60)) - (0.34131938 * _e64), ((-0.0041960864 * _e68) - (0.7034186 * _e71)) + (1.7076147 * _e75));
}

metal::float3 color_mixOKLab(
    metal::float3 a,
    metal::float3 b,
    float t
) {
    metal::float3 _e3 = color_toOKLab(a);
    metal::float3 _e4 = color_toOKLab(b);
    metal::float3 _e6 = color_fromOKLab(metal::mix(_e3, _e4, t));
    return _e6;
}

metal::float2 halftone_turn(
    metal::float2 p_24,
    float angle
) {
    float c_15 = metal::cos(angle);
    float s_9 = metal::sin(angle);
    return metal::float2((c_15 * p_24.x) - (s_9 * p_24.y), (s_9 * p_24.x) + (c_15 * p_24.y));
}

metal::float2 halftone_cell(
    metal::float2 p_25,
    float angle_1,
    float cell
) {
    metal::float2 _e3 = halftone_turn(p_25, angle_1);
    return metal::fract(_e3 / metal::float2(cell)) - metal::float2(0.5);
}

float halftone_round(
    float cov,
    metal::float2 p_26,
    float angle_2,
    float cell_1,
    float px
) {
    if (cov <= 0.0) {
        return 0.0;
    }
    if (cov >= 1.0) {
        return 1.0;
    }
    metal::float2 _e11 = halftone_turn(p_26, angle_2);
    metal::float2 q_5 = _e11 / metal::float2(cell_1);
    float edge = (0.5 * px) / cell_1;
    if (cov <= 0.5) {
        float r = metal::length(metal::fract(q_5) - metal::float2(0.5));
        float R = metal::sqrt(cov / 3.1415927);
        return 1.0 - metal::smoothstep(R - edge, R + edge, r);
    }
    float r_1 = metal::length(metal::fract(q_5 + metal::float2(0.5)) - metal::float2(0.5));
    float R_1 = metal::sqrt((1.0 - cov) / 3.1415927);
    return metal::smoothstep(R_1 - edge, R_1 + edge, r_1);
}

float halftone_euclid(
    float cov_1,
    metal::float2 p_27,
    float angle_3,
    float cell_2,
    float px_1
) {
    if (cov_1 <= 0.0) {
        return 0.0;
    }
    if (cov_1 >= 1.0) {
        return 1.0;
    }
    metal::float2 _e11 = halftone_turn(p_27, angle_3);
    metal::float2 q_6 = _e11 * (6.2831855 / cell_2);
    float spot = 0.5 - (0.25 * (metal::cos(q_6.x) + metal::cos(q_6.y)));
    float slope = (0.25 * (6.2831855 / cell_2)) * metal::length(metal::float2(metal::sin(q_6.x), metal::sin(q_6.y)));
    float w_6 = ((0.5 * px_1) * slope) + 0.0001;
    return metal::smoothstep(spot - w_6, spot + w_6, cov_1);
}

float halftone_line(
    float cov_2,
    metal::float2 p_28,
    float angle_4,
    float cell_3,
    float px_2
) {
    if (cov_2 <= 0.0) {
        return 0.0;
    }
    if (cov_2 >= 1.0) {
        return 1.0;
    }
    metal::float2 _e11 = halftone_turn(p_28, angle_4);
    float d_6 = metal::abs(metal::fract(_e11.y / cell_3) - 0.5) * 2.0;
    float w_7 = px_2 / cell_3;
    return 1.0 - metal::smoothstep(cov_2 - w_7, cov_2 + w_7, d_6);
}

float halftone_gain(
    float cov_3,
    float gain
) {
    return 1.0 - metal::pow(1.0 - metal::saturate(cov_3), 1.0 + (2.0 * gain));
}

metal::float3 paper_stock(
    metal::float2 P,
    metal::float3 scale
) {
    float _e9 = noise_fbmValue2_((P * metal::float2(0.105, 0.017)) * scale.x, 3);
    float _e17 = noise_fbmValue2_((P * metal::float2(0.032, 0.085)) * scale.y, 3);
    float _e27 = noise_fbmValue2_((P * metal::float2(0.11, 0.038)) * scale.y, 3);
    float mid = (_e17 * 0.55) + (_e27 * 0.45);
    float _e38 = noise_value2_(((P * 1.6) * scale.z) + metal::float2(3.1));
    float _e48 = noise_value2_(((P * 4.1) * scale.z) + metal::float2(19.7));
    float fine = (_e38 * 0.55) + (_e48 * 0.45);
    return metal::float3(_e9, mid, fine);
}

float paper_fibre(
    metal::float3 s_6
) {
    return ((s_6.x * 0.3) + (s_6.y * 0.4)) + (s_6.z * 0.3);
}

float paper_resist(
    metal::float3 s_7
) {
    return metal::smoothstep(0.6, 0.85, (s_7.y * 0.42) + (s_7.z * 0.58));
}

metal::float3 paper_sheet(
    metal::float2 P_1,
    metal::float3 s_8,
    metal::float3 base,
    float tooth,
    float fibre,
    metal::float3 tint,
    float pulp,
    float fleck
) {
    metal::float3 p_29 = {};
    float fib = ((((s_8.x * 0.38) + (s_8.y * 0.37)) + (s_8.z * 0.25)) - 0.5) * 2.0;
    p_29 = base * (1.0 - ((tooth * fibre) * fib));
    metal::float3 _e29 = p_29;
    float _e36 = noise_fbmValue2_((P_1 * pulp) + metal::float2(41.2), 3);
    p_29 = _e29 + (((tint * tooth) * (_e36 - 0.5)) * 2.0);
    float _e51 = hash_12_(metal::floor(P_1 / metal::float2(fleck)) + metal::float2(3.7));
    float gate = metal::smoothstep(0.996, 0.999, _e51);
    float blob = 1.0 - metal::smoothstep(0.12, 0.48, metal::length(metal::fract(P_1 / metal::float2(fleck)) - metal::float2(0.5)));
    metal::float3 _e65 = p_29;
    return metal::saturate(_e65 * (1.0 - ((gate * blob) * (0.15 + (0.3 * tooth)))));
}

float paper_grain(
    metal::float2 P_2
) {
    float _e7 = noise_value2_((P_2 / metal::float2(1.3)) + metal::float2(7.7));
    float _e16 = hash_12_(metal::floor(P_2) + metal::float2(29.0));
    return ((_e7 - 0.5) * 1.4) + (_e16 - 0.5);
}

float sc_cover(
    int field,
    metal::float2 uv,
    metal::float2 P_3,
    metal::float4 seed,
    float which
) {
    if (field == 1) {
        return (which < 0.5) ? uv.x : (1.0 - uv.y);
    }
    float _e25 = noise_fbmValue2_(((P_3 * 0.0032) + (seed.xy * 53.0)) + metal::float2(which * 17.3), 3);
    return metal::smoothstep(0.32, 0.72, _e25);
}

float sc_ink(
    int kind,
    float cov_4,
    metal::float2 P_4,
    float degrees,
    float cell_4,
    float px_3
) {
    float angle_5 = degrees * 0.0174533;
    if (kind == 0) {
        float _e10 = halftone_round(cov_4, P_4, angle_5, cell_4, px_3);
        return _e10;
    }
    if (kind == 1) {
        float _e13 = halftone_euclid(cov_4, P_4, angle_5, cell_4, px_3);
        return _e13;
    }
    float _e14 = halftone_line(cov_4, P_4, angle_5, cell_4, px_3);
    return _e14;
}

metal::float4 shade(
    metal::float2 uv_1,
    constant FrameUniforms& frame,
    constant Params& params
) {
    metal::float3 colour = {};
    float _e5 = frame.resolution.x;
    float px_4 = SC_SHEET / metal::max(_e5, 1.0);
    metal::float2 _e11 = frame.resolution;
    metal::float2 P_5 = (uv_1 * _e11) * px_4;
    float _e16 = params.field;
    int field_1 = static_cast<int>(_e16 + 0.5);
    float _e22 = params.screen;
    int kind_1 = static_cast<int>(_e22 + 0.5);
    metal::float3 _e28 = paper_stock(P_5, metal::float3(1.0));
    metal::float4 _e31 = params.paper;
    metal::float3 _e33 = color_toLinear(_e31.xyz);
    float _e36 = params.tooth;
    metal::float3 _e44 = paper_sheet(P_5, _e28, _e33, _e36, 0.09, metal::float3(0.02, 0.006, -0.012), 0.011, 3.4);
    float _e47 = params.tooth;
    float _e50 = paper_resist(_e28);
    float take = 1.0 - ((0.55 * _e47) * _e50);
    metal::float4 _e56 = params.seed;
    float _e58 = sc_cover(field_1, uv_1, P_5, _e56, 0.0);
    float _e61 = params.gain;
    float _e62 = halftone_gain(_e58, _e61);
    metal::float4 _e65 = params.seed;
    float _e67 = sc_cover(field_1, uv_1, P_5, _e65, 1.0);
    float _e70 = params.gain;
    float _e71 = halftone_gain(_e67, _e70);
    float _e74 = params.angle1_;
    float _e77 = params.cell;
    float _e78 = sc_ink(kind_1, _e62, P_5, _e74, _e77, px_4);
    float a1_ = _e78 * take;
    float _e82 = params.angle2_;
    float _e85 = params.cell;
    float _e86 = sc_ink(kind_1, _e71, P_5, _e82, _e85, px_4);
    float a2_ = _e86 * take;
    colour = _e44;
    metal::float3 _e89 = colour;
    metal::float4 _e94 = params.ink1_;
    metal::float3 _e96 = color_toLinear(_e94.xyz);
    colour = _e89 * metal::mix(metal::float3(1.0), _e96, a1_);
    metal::float3 _e99 = colour;
    metal::float4 _e104 = params.ink2_;
    metal::float3 _e106 = color_toLinear(_e104.xyz);
    colour = _e99 * metal::mix(metal::float3(1.0), _e106, a2_);
    metal::float3 _e109 = colour;
    metal::float3 _e110 = color_toSRGB(_e109);
    return metal::float4(_e110, 1.0);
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

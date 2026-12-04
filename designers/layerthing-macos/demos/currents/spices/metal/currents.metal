// currents: Dotwork's currents-wgsl module as naga compiled it to Metal, copied from
// packages/render-host/assets/compiled/currents-wgsl/shader.metal and adapted mechanically only:
//  - helper parameters `constant FrameUniforms&` and `constant Params&` read `thread const` here, because
//    outputs/metal/look.metal maps LTFrame and LTDials into local FrameUniforms and Params values;
//  - the generated entry points at the end (vs_main, and fs_main with its invalid [[user(fake0)]]
//    buffers) are left out: LayerThing supplies lt_vertex, and look_main calls shade();
//  - in shade(), the stream value's metal::dfdy is negated for the bevel gradient because Metal's
//    screen Y grows downward and WebGL's grows upward (a parity correction, not a naga output).
// Every other line is the generated code unchanged. Its names are metal::-qualified, so the prelude's
// `using namespace metal;` doesn't change what they mean. Functions: hash_*, noise_*, curr_*, shade.
// Safe for: the Currents look only (FrameUniforms and Params are its own structs).
//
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
    float tilt;
    float fov;
    float flow;
    float lines;
    float duty;
    float wake;
    float swirl;
    float fold;
    float islands;
    float reach;
    float bend;
    float speed;
    metal::float4 seed;
    float ballX;
    float ballY;
    float ballSize;
    float pool;
    metal::float4 chrome;
    float stream;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    metal::float4 hot1_;
    metal::float4 hot2_;
    metal::float4 hot3_;
    metal::float4 ink;
    metal::float4 deep;
    metal::float4 far;
    metal::float4 gap;
    float relief;
    float gloss;
    float grain;
    float dusk;
    float stir;
    float _pad3_;
    float _pad4_;
    float _pad5_;
};
struct VsOut {
    metal::float4 pos;
    metal::float2 uv;
};
constant float CURRENTS_PI = 3.1415927;
constant metal::float3 CURRENTS_EYE = metal::float3(0.0, 1.0, 0.0);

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
    float a = metal::mix(_e10, _e16, u_1.x);
    float _e24 = hash_13_(i_7 + metal::float3(0.0, 1.0, 0.0));
    float _e30 = hash_13_(i_7 + metal::float3(1.0, 1.0, 0.0));
    float b = metal::mix(_e24, _e30, u_1.x);
    float _e38 = hash_13_(i_7 + metal::float3(0.0, 0.0, 1.0));
    float _e44 = hash_13_(i_7 + metal::float3(1.0, 0.0, 1.0));
    float c_4 = metal::mix(_e38, _e44, u_1.x);
    float _e52 = hash_13_(i_7 + metal::float3(0.0, 1.0, 1.0));
    float _e58 = hash_13_(i_7 + metal::float3(1.0, 1.0, 1.0));
    float d = metal::mix(_e52, _e58, u_1.x);
    return metal::mix(metal::mix(a, b, u_1.y), metal::mix(c_4, d, u_1.y), u_1.z);
}

metal::float2 noise_grad2_(
    metal::float2 i
) {
    float _e1 = hash_12_(i);
    float a_1 = _e1 * 6.2831855;
    return metal::float2(metal::cos(a_1), metal::sin(a_1));
}

float noise_gradient2_(
    metal::float2 p_12
) {
    metal::float2 i_8 = metal::floor(p_12);
    metal::float2 f_2 = metal::fract(p_12);
    metal::float2 u_2 = ((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    metal::float2 _e15 = noise_grad2_(i_8);
    float a_2 = metal::dot(_e15, f_2);
    metal::float2 _e21 = noise_grad2_(i_8 + metal::float2(1.0, 0.0));
    float b_1 = metal::dot(_e21, f_2 - metal::float2(1.0, 0.0));
    metal::float2 _e31 = noise_grad2_(i_8 + metal::float2(0.0, 1.0));
    float c_5 = metal::dot(_e31, f_2 - metal::float2(0.0, 1.0));
    metal::float2 _e41 = noise_grad2_(i_8 + metal::float2(1.0, 1.0));
    float d_1 = metal::dot(_e41, f_2 - metal::float2(1.0, 1.0));
    return 1.4142137 * metal::mix(metal::mix(a_2, b_1, u_2.x), metal::mix(c_5, d_1, u_2.x), u_2.y);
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
    float a_3 = metal::mix(metal::dot(_e15, f_3), metal::dot(_e22, f_3 - metal::float3(1.0, 0.0, 0.0)), u_3.x);
    metal::float3 _e36 = noise_grad3_(i_9 + metal::float3(0.0, 1.0, 0.0));
    metal::float3 _e48 = noise_grad3_(i_9 + metal::float3(1.0, 1.0, 0.0));
    float b_2 = metal::mix(metal::dot(_e36, f_3 - metal::float3(0.0, 1.0, 0.0)), metal::dot(_e48, f_3 - metal::float3(1.0, 1.0, 0.0)), u_3.x);
    metal::float3 _e62 = noise_grad3_(i_9 + metal::float3(0.0, 0.0, 1.0));
    metal::float3 _e74 = noise_grad3_(i_9 + metal::float3(1.0, 0.0, 1.0));
    float c_6 = metal::mix(metal::dot(_e62, f_3 - metal::float3(0.0, 0.0, 1.0)), metal::dot(_e74, f_3 - metal::float3(1.0, 0.0, 1.0)), u_3.x);
    metal::float3 _e88 = noise_grad3_(i_9 + metal::float3(0.0, 1.0, 1.0));
    metal::float3 _e100 = noise_grad3_(i_9 + metal::float3(1.0, 1.0, 1.0));
    float d_2 = metal::mix(metal::dot(_e88, f_3 - metal::float3(0.0, 1.0, 1.0)), metal::dot(_e100, f_3 - metal::float3(1.0, 1.0, 1.0)), u_3.x);
    return 1.1547005 * metal::mix(metal::mix(a_3, b_2, u_3.y), metal::mix(c_6, d_2, u_3.y), u_3.z);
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
    metal::int2 c_7 = static_cast<metal::int2>(i_10);
    float _e11 = hash_cell(c_7);
    float _e16 = hash_cell(c_7 + metal::int2(1, 0));
    float _e21 = hash_cell(c_7 + metal::int2(0, 1));
    float _e26 = hash_cell(c_7 + metal::int2(1, 1));
    return metal::mix(metal::mix(_e11, _e16, u_4.x), metal::mix(_e21, _e26, u_4.x), u_4.y);
}

float noise_cellValue3_(
    metal::float3 p_21
) {
    metal::float3 i_11 = metal::floor(p_21);
    metal::float3 f_5 = metal::fract(p_21);
    metal::float3 u_5 = (f_5 * f_5) * (metal::float3(3.0) - (2.0 * f_5));
    metal::int3 c_8 = static_cast<metal::int3>(i_11);
    metal::float3 _e11 = hash_cell3_(c_8);
    metal::float3 _e18 = hash_cell3_(c_8 + metal::int3(1, 0, 0));
    float a_4 = metal::mix(_e11.x, _e18.x, u_5.x);
    metal::float3 _e27 = hash_cell3_(c_8 + metal::int3(0, 1, 0));
    metal::float3 _e34 = hash_cell3_(c_8 + metal::int3(1, 1, 0));
    float b_3 = metal::mix(_e27.x, _e34.x, u_5.x);
    metal::float3 _e43 = hash_cell3_(c_8 + metal::int3(0, 0, 1));
    metal::float3 _e50 = hash_cell3_(c_8 + metal::int3(1, 0, 1));
    float c2_ = metal::mix(_e43.x, _e50.x, u_5.x);
    metal::float3 _e59 = hash_cell3_(c_8 + metal::int3(0, 1, 1));
    metal::float3 _e66 = hash_cell3_(c_8 + metal::int3(1, 1, 1));
    float d_3 = metal::mix(_e59.x, _e66.x, u_5.x);
    return metal::mix(metal::mix(a_4, b_3, u_5.y), metal::mix(c2_, d_3, u_5.y), u_5.z);
}

metal::float2 noise_cellGrad2_(
    metal::int2 c_2
) {
    float _e1 = hash_cell(c_2);
    float a_5 = _e1 * 6.2831855;
    return metal::float2(metal::cos(a_5), metal::sin(a_5));
}

float noise_cellGradient2_(
    metal::float2 p_22
) {
    metal::float2 i_12 = metal::floor(p_22);
    metal::float2 f_6 = metal::fract(p_22);
    metal::float2 u_6 = ((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    metal::int2 c_9 = static_cast<metal::int2>(i_12);
    metal::float2 _e16 = noise_cellGrad2_(c_9);
    float a_6 = metal::dot(_e16, f_6);
    metal::float2 _e22 = noise_cellGrad2_(c_9 + metal::int2(1, 0));
    float b_4 = metal::dot(_e22, f_6 - metal::float2(1.0, 0.0));
    metal::float2 _e32 = noise_cellGrad2_(c_9 + metal::int2(0, 1));
    float c2_1 = metal::dot(_e32, f_6 - metal::float2(0.0, 1.0));
    metal::float2 _e42 = noise_cellGrad2_(c_9 + metal::int2(1, 1));
    float d_4 = metal::dot(_e42, f_6 - metal::float2(1.0, 1.0));
    return 1.4142137 * metal::mix(metal::mix(a_6, b_4, u_6.x), metal::mix(c2_1, d_4, u_6.x), u_6.y);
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
    metal::int3 c_10 = static_cast<metal::int3>(i_13);
    metal::float3 _e16 = noise_cellGrad3_(c_10);
    metal::float3 _e23 = noise_cellGrad3_(c_10 + metal::int3(1, 0, 0));
    float a_7 = metal::mix(metal::dot(_e16, f_7), metal::dot(_e23, f_7 - metal::float3(1.0, 0.0, 0.0)), u_7.x);
    metal::float3 _e37 = noise_cellGrad3_(c_10 + metal::int3(0, 1, 0));
    metal::float3 _e49 = noise_cellGrad3_(c_10 + metal::int3(1, 1, 0));
    float b_5 = metal::mix(metal::dot(_e37, f_7 - metal::float3(0.0, 1.0, 0.0)), metal::dot(_e49, f_7 - metal::float3(1.0, 1.0, 0.0)), u_7.x);
    metal::float3 _e63 = noise_cellGrad3_(c_10 + metal::int3(0, 0, 1));
    metal::float3 _e75 = noise_cellGrad3_(c_10 + metal::int3(1, 0, 1));
    float c2_2 = metal::mix(metal::dot(_e63, f_7 - metal::float3(0.0, 0.0, 1.0)), metal::dot(_e75, f_7 - metal::float3(1.0, 0.0, 1.0)), u_7.x);
    metal::float3 _e89 = noise_cellGrad3_(c_10 + metal::int3(0, 1, 1));
    metal::float3 _e101 = noise_cellGrad3_(c_10 + metal::int3(1, 1, 1));
    float d_5 = metal::mix(metal::dot(_e89, f_7 - metal::float3(0.0, 1.0, 1.0)), metal::dot(_e101, f_7 - metal::float3(1.0, 1.0, 1.0)), u_7.x);
    return 1.1547005 * metal::mix(metal::mix(a_7, b_5, u_7.y), metal::mix(c2_2, d_5, u_7.y), u_7.z);
}

metal::float3 curr_ray_through(
    metal::float2 uv,
    thread const FrameUniforms& frame,
    thread const Params& params
) {
    float _e3 = params.tilt;
    float t = ((_e3) * 0.017453292519943295474);
    metal::float3 forward = metal::float3(0.0, -(metal::sin(t)), metal::cos(t));
    metal::float3 up = metal::float3(0.0, metal::cos(t), metal::sin(t));
    float _e16 = params.fov;
    float k = metal::tan(((_e16) * 0.017453292519943295474) * 0.5);
    float _e24 = frame.resolution.x;
    float _e28 = frame.resolution.y;
    float aspect = _e24 / metal::max(_e28, 1.0);
    metal::float2 s_4 = metal::float2(((uv.x - 0.5) * 2.0) * aspect, (0.5 - uv.y) * 2.0);
    return metal::normalize(forward + (k * ((s_4.x * metal::float3(1.0, 0.0, 0.0)) + (s_4.y * up))));
}

metal::float2 curr_on_plane(
    metal::float3 origin,
    metal::float3 dir
) {
    float denom = (metal::abs(dir.y) < 0.0001) ? -0.0001 : dir.y;
    metal::float3 hit = origin + (dir * (-(origin.y) / denom));
    return metal::float2(hit.x, hit.z);
}

metal::float2 curr_stream_at(
    metal::float2 p_24,
    metal::float2 ball,
    float drift_t,
    thread const Params& params
) {
    float along = {};
    float across = {};
    float psi = {};
    float _e5 = params.flow;
    float a_8 = ((_e5) * 0.017453292519943295474);
    metal::float2 f_8 = metal::float2(metal::sin(a_8), -(metal::cos(a_8)));
    metal::float2 n_1 = metal::float2(-(f_8.y), f_8.x);
    metal::float2 q_5 = p_24 - ball;
    along = metal::dot(q_5, f_8);
    across = metal::dot(q_5, n_1);
    float _e22 = params.pool;
    float _e25 = params.ballSize;
    float rb = metal::max(_e22 * _e25, 0.001);
    float _e31 = along;
    float _e32 = across;
    float _e39 = params.reach;
    float env_a = metal::smoothstep(-0.12, 0.5, (_e31 + (0.12 * metal::abs(_e32))) + _e39);
    float env_1 = env_a * ((metal::smoothstep(0.9, 1.7, metal::length(q_5) / rb) * 0.9) + 0.1);
    float _e52 = along;
    float _e56 = across;
    float _e60 = params.swirl;
    metal::float4 _e64 = params.seed;
    metal::float2 w_6 = (metal::float2((_e52 * 0.62) - drift_t, _e56) * _e60) + (_e64.zw * 91.0);
    float _e75 = noise_fbm2_((w_6 * 0.8) + metal::float2(11.3), 3);
    float _e82 = noise_fbm2_((w_6 * 0.8) - metal::float2(7.9), 3);
    metal::float2 warp = metal::float2(_e75, _e82);
    float _e86 = params.fold;
    metal::float2 w2_ = w_6 + ((_e86 * 2.2) * warp);
    float _e95 = noise_fbm2_(w2_ + metal::float2(3.1), 4);
    float _e100 = noise_fbm2_(w2_ - metal::float2(5.7), 4);
    metal::float2 push = metal::float2(_e95, _e100);
    float _e104 = params.wake;
    float _e107 = params.stir;
    float amount = (_e104 * _e107) * env_1;
    float _e110 = along;
    along = _e110 + ((amount * 1.6) * push.x);
    float _e116 = across;
    across = _e116 + ((amount * 2.2) * push.y);
    float _e122 = along;
    float _e123 = along;
    float _e125 = across;
    float _e126 = across;
    float r2_ = (_e122 * _e123) + (_e125 * _e126);
    float _e129 = across;
    psi = _e129 * (1.0 - ((rb * rb) / metal::max(r2_, rb * rb)));
    metal::float4 _e140 = params.seed;
    metal::float2 s0_ = _e140.xy * 37.0;
    float _e144 = psi;
    float _e147 = params.bend;
    float _e153 = noise_gradient2_((q_5 * 0.9) + s0_);
    float _e157 = noise_gradient2_((q_5 * 2.1) - s0_);
    psi = _e144 + ((_e147 * 0.5) * (_e153 + (0.5 * _e157)));
    float _e163 = psi;
    float _e166 = params.islands;
    float _e173 = noise_gradient2_((w2_ * 1.3) + metal::float2(9.0));
    psi = _e163 + ((amount * _e166) * _e173);
    float _e176 = psi;
    return metal::float2(_e176, metal::dot(q_5, f_8));
}

metal::float3 curr_hot_color(
    float along_1,
    thread const Params& params
) {
    metal::float4 _e3 = params.hot1_;
    metal::float4 _e7 = params.hot2_;
    metal::float3 c_11 = metal::mix(_e3.xyz, _e7.xyz, metal::smoothstep(-0.55, -0.02, along_1));
    metal::float4 _e15 = params.hot3_;
    return metal::mix(c_11, _e15.xyz, metal::smoothstep(0.08, 0.42, along_1));
}

metal::float3 curr_plane_color(
    metal::float2 pa,
    float aa,
    metal::float2 g,
    float aa_psi,
    float depth,
    thread const Params& params
) {
    float mask = {};
    metal::float3 line = {};
    metal::float3 col = {};
    float psi_1 = pa.x;
    float _e8 = params.lines;
    float c_12 = psi_1 * _e8;
    float f_9 = metal::fract(c_12);
    float _e13 = params.duty;
    float u_8 = metal::clamp(f_9 / metal::max(_e13, 0.01), 0.0, 1.0);
    float _e26 = params.duty;
    float _e29 = params.duty;
    mask = metal::smoothstep(0.0, metal::max(aa, 0.0001), f_9) - metal::smoothstep(_e26, _e29 + metal::max(aa, 0.0001), f_9);
    float _e36 = mask;
    float _e39 = params.duty;
    mask = metal::mix(_e36, _e39, metal::smoothstep(0.45, 1.1, aa));
    metal::float2 light = metal::normalize(metal::float2(-0.55, -0.83));
    float facing = metal::cos(CURRENTS_PI * u_8) * metal::dot(-(g), light);
    float sharp = 1.0 - metal::smoothstep(0.3, 0.9, aa);
    metal::float4 _e61 = params.far;
    metal::float4 _e65 = params.ink;
    metal::float3 body = metal::mix(_e61.xyz, _e65.xyz, metal::smoothstep(3.1, 1.7, depth));
    float _e73 = params.relief;
    float tone = 0.62 + (((0.38 * _e73) * facing) * sharp);
    metal::float4 _e82 = params.deep;
    line = metal::mix(_e82.xyz * 0.6, body * 0.93, metal::smoothstep(0.02, 0.56, tone));
    float rim_light = metal::smoothstep(0.74, 0.96, tone) * metal::sin(CURRENTS_PI * u_8);
    metal::float3 _e100 = line;
    float _e109 = params.gloss;
    line = metal::mix(_e100, metal::mix(body, metal::float3(1.0, 0.95, 1.0), 0.45), (_e109 * 1.4) * rim_light);
    metal::float3 _e114 = line;
    line = _e114 * (0.88 + (0.12 * metal::sin(CURRENTS_PI * u_8)));
    metal::float4 _e125 = params.gap;
    metal::float3 _e127 = line;
    float _e128 = mask;
    col = metal::mix(_e125.xyz, _e127, _e128);
    float st = params.stream;
    float band = 1.0 - metal::smoothstep(st - aa_psi, st + aa_psi, metal::abs(psi_1));
    float rim = metal::smoothstep(st * 0.55, metal::max(st, 0.00001), metal::abs(psi_1));
    metal::float3 _e147 = curr_hot_color(pa.y, params);
    metal::float3 hot = _e147 * (1.0 - (0.28 * rim));
    float edge = metal::smoothstep(st, st + (2.0 * aa_psi), metal::abs(psi_1)) * (1.0 - metal::smoothstep(st + (2.0 * aa_psi), st + (5.0 * aa_psi), metal::abs(psi_1)));
    float has_stream = metal::step(0.0001, st);
    metal::float3 _e171 = col;
    metal::float4 _e174 = params.gap;
    col = metal::mix(_e171, _e174.xyz, (edge * 0.8) * has_stream);
    metal::float3 _e180 = col;
    col = metal::mix(_e180, hot, band * has_stream);
    metal::float3 _e183 = col;
    return _e183;
}

metal::float4 shade(
    metal::float2 uv_1,
    thread const FrameUniforms& frame,
    thread const Params& params
) {
    metal::float3 col_1 = {};
    metal::float3 env = metal::float3(0.0);
    metal::float3 paint = {};
    metal::float2 _e3 = frame.resolution;
    metal::float2 px = uv_1 * _e3;
    float _e7 = frame.ambient_secs;
    float _e10 = params.speed;
    float _e14 = frame.calm;
    float drift_t_1 = (_e7 * _e10) * (1.0 - _e14);
    metal::float3 _e18 = curr_ray_through(uv_1, frame, params);
    float _e22 = params.ballX;
    float _e25 = params.ballY;
    metal::float3 _e27 = curr_ray_through(metal::float2(_e22, _e25), frame, params);
    metal::float2 _e28 = curr_on_plane(CURRENTS_EYE, _e27);
    float _e32 = params.ballSize;
    metal::float3 center = metal::float3(_e28.x, _e32, _e28.y);
    metal::float2 _e36 = curr_on_plane(CURRENTS_EYE, _e18);
    float depth_1 = metal::length(metal::float3(_e36.x, 0.0, _e36.y) - CURRENTS_EYE);
    metal::float2 _e44 = curr_stream_at(_e36, _e28, drift_t_1, params);
    float _e46 = metal::dfdx(_e44.x);
    // [LayerThing] Negated: Metal fragment Y grows downward, WebGL's grows upward, so the signed
    // y derivative flips the bevel lighting. fwidth (unsigned) is left as generated.
    float _e48 = -metal::dfdy(_e44.x);
    metal::float2 grad = metal::float2(_e46, _e48);
    float aa_psi_1 = metal::max(metal::length(grad), 0.000001);
    metal::float2 g_1 = grad / metal::float2(aa_psi_1);
    float _e57 = params.lines;
    metal::float3 _e59 = curr_plane_color(_e44, aa_psi_1 * _e57, g_1, aa_psi_1, depth_1, params);
    col_1 = _e59;
    metal::float3 sun = metal::normalize(metal::float3(-0.45, 0.8, 0.42));
    metal::float3 to_center = center - metal::float3(_e36.x, 0.0, _e36.y);
    float tc = metal::max(metal::dot(to_center, sun), 0.0);
    float miss = metal::length(to_center - (sun * tc));
    metal::float3 _e77 = col_1;
    float _e82 = params.ballSize;
    float _e87 = params.ballSize;
    col_1 = _e77 * metal::mix(0.45, 1.0, metal::smoothstep(_e82 * 0.5, _e87 * 1.15, miss));
    float corner = metal::length((uv_1 - metal::float2(1.02, -0.04)) * metal::float2(0.85, 1.25));
    float night = metal::smoothstep(0.78, 0.12, corner);
    metal::float3 _e105 = col_1;
    float _e110 = params.dusk;
    col_1 = _e105 * metal::mix(1.0, 0.04, _e110 * night);
    metal::float3 _e114 = col_1;
    metal::float3 _e115 = col_1;
    metal::float4 _e118 = params.far;
    float _e125 = params.dusk;
    col_1 = metal::mix(_e114, (_e115 * _e118.xyz) * 1.6, (0.35 * _e125) * metal::smoothstep(1.4, 2.8, depth_1));
    metal::float3 oc = CURRENTS_EYE - center;
    float b_6 = metal::dot(oc, _e18);
    float _e140 = params.ballSize;
    float _e143 = params.ballSize;
    float disc = (b_6 * b_6) - (metal::dot(oc, oc) - (_e140 * _e143));
    float _e147 = metal::fwidth(disc);
    float fw_disc = metal::max(_e147, 0.000001);
    if (disc > 0.0) {
        float t_1 = -(b_6) - metal::sqrt(disc);
        metal::float3 hit_1 = CURRENTS_EYE + (_e18 * t_1);
        float _e161 = params.ballSize;
        metal::float3 n_2 = (hit_1 - center) / metal::float3(metal::max(_e161, 0.001));
        metal::float3 r = metal::reflect(_e18, n_2);
        if (r.y < -0.02) {
            metal::float2 _e173 = curr_on_plane(hit_1, r);
            metal::float2 _e174 = curr_stream_at(_e173, _e28, drift_t_1, params);
            metal::float3 _e181 = curr_plane_color(_e174, 0.42, metal::float2(0.7, 0.7), 0.004, 1.2, params);
            float lum = metal::dot(_e181, metal::float3(0.3, 0.55, 0.15));
            float _e193 = params.ballSize;
            float away = metal::smoothstep(2.0, 9.0, metal::length(_e173 - _e28) / metal::max(_e193, 0.001));
            metal::float4 _e205 = params.chrome;
            env = metal::mix(metal::mix(metal::float3(lum), _e181, 0.5) * 0.5, _e205.xyz * 0.62, away);
        } else {
            float h = metal::smoothstep(-0.02, 0.95, r.y);
            metal::float4 _e216 = params.chrome;
            env = _e216.xyz * metal::mix(0.12, 0.95, metal::pow(metal::max(h, 0.0), 0.8));
            metal::float3 _e226 = env;
            env = _e226 * (0.8 + (0.2 * metal::smoothstep(-0.3, 0.6, r.x)));
        }
        metal::float3 lamp_at = metal::normalize(metal::float3(-0.42, 0.84, -0.34));
        float halo = metal::smoothstep(0.55, 0.98, metal::dot(r, lamp_at));
        float lamp_a = metal::smoothstep(0.93, 0.99, metal::dot(r, lamp_at));
        float lamp_b = metal::smoothstep(0.965, 0.995, metal::dot(r, metal::normalize(metal::float3(0.16, 0.93, -0.33))));
        metal::float3 _e258 = env;
        env = _e258 + (metal::float3(1.0) * ((((0.42 * halo) * halo) + (0.6 * lamp_a)) + (0.55 * lamp_b)));
        float _e274 = params.tilt;
        float tl = ((_e274) * 0.017453292519943295474);
        metal::float3 cam_up = metal::float3(0.0, metal::cos(tl), metal::sin(tl));
        metal::float2 nv = metal::float2(n_2.x, metal::dot(n_2, cam_up));
        float lam = metal::dot(nv, metal::normalize(metal::float2(-0.38, 0.92)));
        metal::float4 _e290 = params.chrome;
        paint = _e290.xyz * metal::mix(0.02, 1.0, metal::smoothstep(-0.7, 0.55, lam));
        metal::float3 _e300 = paint;
        metal::float4 _e303 = params.chrome;
        paint = _e300 + (((_e303.xyz * 0.35) * metal::smoothstep(0.8, 0.99, metal::length(nv))) * metal::smoothstep(0.2, 0.9, metal::dot(nv, metal::normalize(metal::float2(0.75, -0.66)))));
        metal::float3 _e322 = env;
        metal::float3 _e323 = paint;
        env = metal::mix(_e322, _e323 + (metal::float3(1.0) * ((((0.22 * halo) * halo) + (0.6 * lamp_a)) + (0.55 * lamp_b))), 0.6);
        float fres = metal::pow(1.0 - metal::max(metal::dot(n_2, -(_e18)), 0.0), 3.0);
        metal::float3 _e347 = env;
        metal::float4 _e350 = params.chrome;
        env = metal::mix(_e347, _e350.xyz * 0.75, fres * 0.55);
        metal::float3 _e357 = env;
        metal::float4 _e360 = params.seed;
        float _e365 = hash_12_(px + (_e360.xy * 500.0));
        env = _e357 * (1.0 + ((_e365 - 0.5) * 0.22));
        float cover = metal::smoothstep(0.0, 2.0 * fw_disc, disc);
        metal::float3 _e377 = col_1;
        metal::float3 _e378 = env;
        col_1 = metal::mix(_e377, _e378, cover);
    }
    metal::float4 _e385 = params.seed;
    float _e390 = hash_12_((px + metal::float2(17.0)) + (_e385.zw * 300.0));
    float gr = _e390 - 0.5;
    metal::float4 _e397 = params.seed;
    float _e402 = noise_value2_((px * 0.35) + (_e397.xy * 50.0));
    float mottled = _e402 - 0.5;
    metal::float4 _e410 = params.seed;
    float _e415 = hash_12_(metal::floor(px * 0.75) + (_e410.xy * 211.0));
    float stipple = _e415 - 0.5;
    metal::float3 _e418 = col_1;
    float _e421 = params.grain;
    col_1 = _e418 * (1.0 + (_e421 * (((0.22 * gr) + (0.16 * mottled)) + (0.3 * stipple))));
    metal::float3 _e434 = col_1;
    return metal::float4(metal::clamp(_e434, metal::float3(0.0), metal::float3(1.0)), 1.0);
}

// [LayerThing] Generated entry points (vs_main; fs_main with [[user(fake0)]] buffers) omitted here.
// lt_vertex comes from the prelude; look_main in outputs/metal/look.metal calls shade().

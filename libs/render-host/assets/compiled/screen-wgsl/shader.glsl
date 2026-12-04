#version 300 es

precision highp float;
precision highp int;

struct FrameUniforms {
    vec2 resolution;
    float backing_scale;
    float mm_per_px;
    float ambient_secs;
    float cue_secs;
    float transition_secs;
    float calm;
};
struct Params {
    vec4 ink1_;
    vec4 ink2_;
    vec4 paper;
    float field;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    vec4 seed;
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
    vec4 pos;
    vec2 uv;
};
const float SC_SHEET = 1100.0;

uniform FrameUniforms_block_0Fragment { FrameUniforms _group_0_binding_0_fs; };

uniform Params_block_1Fragment { Params _group_0_binding_1_fs; };

smooth in vec2 _vs2fs_location0;
layout(location = 0) out vec4 _fs2p_location0;

float hash_11_(float p) {
    float q = 0.0;
    q = fract((p * 0.1031));
    float _e5 = q;
    float _e6 = q;
    q = (_e5 * (_e6 + 33.33));
    float _e10 = q;
    float _e11 = q;
    float _e12 = q;
    q = (_e10 * (_e11 + _e12));
    float _e15 = q;
    return fract(_e15);
}

float hash_12_(vec2 p_1) {
    vec3 p3_ = vec3(0.0);
    p3_ = fract((p_1.xyx * 0.1031));
    vec3 _e6 = p3_;
    vec3 _e7 = p3_;
    vec3 _e8 = p3_;
    p3_ = (_e6 + vec3(dot(_e7, (_e8.yzx + vec3(33.33)))));
    float _e17 = p3_.x;
    float _e19 = p3_.y;
    float _e22 = p3_.z;
    return fract(((_e17 + _e19) * _e22));
}

float hash_13_(vec3 p_2) {
    vec3 p3_1 = vec3(0.0);
    p3_1 = fract((p_2 * 0.1031));
    vec3 _e5 = p3_1;
    vec3 _e6 = p3_1;
    vec3 _e7 = p3_1;
    p3_1 = (_e5 + vec3(dot(_e6, (_e7.zyx + vec3(31.32)))));
    float _e16 = p3_1.x;
    float _e18 = p3_1.y;
    float _e21 = p3_1.z;
    return fract(((_e16 + _e18) * _e21));
}

vec2 hash_21_(float p_3) {
    vec3 p3_2 = vec3(0.0);
    p3_2 = fract((vec3(p_3) * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e9 = p3_2;
    vec3 _e10 = p3_2;
    vec3 _e11 = p3_2;
    p3_2 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33)))));
    vec3 _e19 = p3_2;
    vec3 _e21 = p3_2;
    vec3 _e24 = p3_2;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

vec2 hash_22_(vec2 p_4) {
    vec3 p3_3 = vec3(0.0);
    p3_3 = fract((p_4.xyx * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e9 = p3_3;
    vec3 _e10 = p3_3;
    vec3 _e11 = p3_3;
    p3_3 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33)))));
    vec3 _e19 = p3_3;
    vec3 _e21 = p3_3;
    vec3 _e24 = p3_3;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

vec2 hash_23_(vec3 p_5) {
    vec3 p3_4 = vec3(0.0);
    p3_4 = fract((p_5 * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e8 = p3_4;
    vec3 _e9 = p3_4;
    vec3 _e10 = p3_4;
    p3_4 = (_e8 + vec3(dot(_e9, (_e10.yzx + vec3(33.33)))));
    vec3 _e18 = p3_4;
    vec3 _e20 = p3_4;
    vec3 _e23 = p3_4;
    return fract(((_e18.xx + _e20.yz) * _e23.zy));
}

vec3 hash_31_(float p_6) {
    vec3 p3_5 = vec3(0.0);
    p3_5 = fract((vec3(p_6) * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e9 = p3_5;
    vec3 _e10 = p3_5;
    vec3 _e11 = p3_5;
    p3_5 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33)))));
    vec3 _e19 = p3_5;
    vec3 _e21 = p3_5;
    vec3 _e24 = p3_5;
    return fract(((_e19.xxy + _e21.yzz) * _e24.zyx));
}

vec3 hash_32_(vec2 p_7) {
    vec3 p3_6 = vec3(0.0);
    p3_6 = fract((p_7.xyx * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e9 = p3_6;
    vec3 _e10 = p3_6;
    vec3 _e11 = p3_6;
    p3_6 = (_e9 + vec3(dot(_e10, (_e11.yxz + vec3(33.33)))));
    vec3 _e19 = p3_6;
    vec3 _e21 = p3_6;
    vec3 _e24 = p3_6;
    return fract(((_e19.xxy + _e21.yzz) * _e24.zyx));
}

vec3 hash_33_(vec3 p_8) {
    vec3 p3_7 = vec3(0.0);
    p3_7 = fract((p_8 * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e8 = p3_7;
    vec3 _e9 = p3_7;
    vec3 _e10 = p3_7;
    p3_7 = (_e8 + vec3(dot(_e9, (_e10.yxz + vec3(33.33)))));
    vec3 _e18 = p3_7;
    vec3 _e20 = p3_7;
    vec3 _e23 = p3_7;
    return fract(((_e18.xxy + _e20.yxx) * _e23.zyx));
}

vec4 hash_42_(vec2 p_9) {
    vec4 p4_ = vec4(0.0);
    p4_ = fract((p_9.xyxy * vec4(0.1031, 0.103, 0.0973, 0.1099)));
    vec4 _e10 = p4_;
    vec4 _e11 = p4_;
    vec4 _e12 = p4_;
    p4_ = (_e10 + vec4(dot(_e11, (_e12.wzxy + vec4(33.33)))));
    vec4 _e20 = p4_;
    vec4 _e22 = p4_;
    vec4 _e25 = p4_;
    return fract(((_e20.xxyz + _e22.yzzw) * _e25.zywx));
}

uint hash_pcg(uint v) {
    uint state = ((v * 747796405u) + 2891336453u);
    uint word = (((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u);
    return ((word >> 22u) ^ word);
}

uvec2 hash_pcg2_(uvec2 v_1) {
    uvec2 w = uvec2(0u);
    w = ((v_1 * 1664525u) + uvec2(1013904223u));
    uint _e9 = w.x;
    uint _e11 = w.y;
    w.x = (_e9 + (_e11 * 1664525u));
    uint _e17 = w.y;
    uint _e19 = w.x;
    w.y = (_e17 + (_e19 * 1664525u));
    uvec2 _e23 = w;
    uvec2 _e24 = w;
    w = (_e23 ^ (_e24 >> uvec2(16u)));
    uint _e31 = w.x;
    uint _e33 = w.y;
    w.x = (_e31 + (_e33 * 1664525u));
    uint _e39 = w.y;
    uint _e41 = w.x;
    w.y = (_e39 + (_e41 * 1664525u));
    uvec2 _e45 = w;
    uvec2 _e46 = w;
    w = (_e45 ^ (_e46 >> uvec2(16u)));
    uvec2 _e51 = w;
    return _e51;
}

float hash_cell(ivec2 c) {
    uvec2 _e2 = hash_pcg2_(uvec2(c));
    return (float((_e2.x >> 8u)) * 5.9604645e-8);
}

uvec3 hash_pcg3_(uvec3 v_2) {
    uvec3 w_1 = uvec3(0u);
    w_1 = ((v_2 * 1664525u) + uvec3(1013904223u));
    uint _e9 = w_1.x;
    uint _e11 = w_1.y;
    uint _e13 = w_1.z;
    w_1.x = (_e9 + (_e11 * _e13));
    uint _e18 = w_1.y;
    uint _e20 = w_1.z;
    uint _e22 = w_1.x;
    w_1.y = (_e18 + (_e20 * _e22));
    uint _e27 = w_1.z;
    uint _e29 = w_1.x;
    uint _e31 = w_1.y;
    w_1.z = (_e27 + (_e29 * _e31));
    uvec3 _e34 = w_1;
    uvec3 _e35 = w_1;
    w_1 = (_e34 ^ (_e35 >> uvec3(16u)));
    uint _e42 = w_1.x;
    uint _e44 = w_1.y;
    uint _e46 = w_1.z;
    w_1.x = (_e42 + (_e44 * _e46));
    uint _e51 = w_1.y;
    uint _e53 = w_1.z;
    uint _e55 = w_1.x;
    w_1.y = (_e51 + (_e53 * _e55));
    uint _e60 = w_1.z;
    uint _e62 = w_1.x;
    uint _e64 = w_1.y;
    w_1.z = (_e60 + (_e62 * _e64));
    uvec3 _e67 = w_1;
    return _e67;
}

vec3 hash_cell3_(ivec3 c_1) {
    uvec3 _e2 = hash_pcg3_(uvec3(c_1));
    return (vec3((_e2 >> uvec3(8u))) * 5.9604645e-8);
}

float noise_value2_(vec2 p_10) {
    vec2 i_6 = floor(p_10);
    vec2 f = fract(p_10);
    vec2 u = ((f * f) * (vec2(3.0) - (2.0 * f)));
    float _e10 = hash_12_(i_6);
    float _e15 = hash_12_((i_6 + vec2(1.0, 0.0)));
    float _e20 = hash_12_((i_6 + vec2(0.0, 1.0)));
    float _e25 = hash_12_((i_6 + vec2(1.0, 1.0)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

float noise_value3_(vec3 p_11) {
    vec3 i_7 = floor(p_11);
    vec3 f_1 = fract(p_11);
    vec3 u_1 = ((f_1 * f_1) * (vec3(3.0) - (2.0 * f_1)));
    float _e10 = hash_13_(i_7);
    float _e16 = hash_13_((i_7 + vec3(1.0, 0.0, 0.0)));
    float a_1 = mix(_e10, _e16, u_1.x);
    float _e24 = hash_13_((i_7 + vec3(0.0, 1.0, 0.0)));
    float _e30 = hash_13_((i_7 + vec3(1.0, 1.0, 0.0)));
    float b_1 = mix(_e24, _e30, u_1.x);
    float _e38 = hash_13_((i_7 + vec3(0.0, 0.0, 1.0)));
    float _e44 = hash_13_((i_7 + vec3(1.0, 0.0, 1.0)));
    float c_6 = mix(_e38, _e44, u_1.x);
    float _e52 = hash_13_((i_7 + vec3(0.0, 1.0, 1.0)));
    float _e58 = hash_13_((i_7 + vec3(1.0, 1.0, 1.0)));
    float d = mix(_e52, _e58, u_1.x);
    return mix(mix(a_1, b_1, u_1.y), mix(c_6, d, u_1.y), u_1.z);
}

vec2 noise_grad2_(vec2 i) {
    float _e1 = hash_12_(i);
    float a_2 = (_e1 * 6.2831855);
    return vec2(cos(a_2), sin(a_2));
}

float noise_gradient2_(vec2 p_12) {
    vec2 i_8 = floor(p_12);
    vec2 f_2 = fract(p_12);
    vec2 u_2 = (((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6.0) - vec2(15.0))) + vec2(10.0)));
    vec2 _e15 = noise_grad2_(i_8);
    float a_3 = dot(_e15, f_2);
    vec2 _e21 = noise_grad2_((i_8 + vec2(1.0, 0.0)));
    float b_2 = dot(_e21, (f_2 - vec2(1.0, 0.0)));
    vec2 _e31 = noise_grad2_((i_8 + vec2(0.0, 1.0)));
    float c_7 = dot(_e31, (f_2 - vec2(0.0, 1.0)));
    vec2 _e41 = noise_grad2_((i_8 + vec2(1.0, 1.0)));
    float d_1 = dot(_e41, (f_2 - vec2(1.0, 1.0)));
    return (1.4142137 * mix(mix(a_3, b_2, u_2.x), mix(c_7, d_1, u_2.x), u_2.y));
}

vec3 noise_grad3_(vec3 i_1) {
    vec3 _e1 = hash_33_(i_1);
    return normalize((((_e1 * 2.0) - vec3(1.0)) + vec3(0.0001)));
}

float noise_gradient3_(vec3 p_13) {
    vec3 i_9 = floor(p_13);
    vec3 f_3 = fract(p_13);
    vec3 u_3 = (((f_3 * f_3) * f_3) * ((f_3 * ((f_3 * 6.0) - vec3(15.0))) + vec3(10.0)));
    vec3 _e15 = noise_grad3_(i_9);
    vec3 _e22 = noise_grad3_((i_9 + vec3(1.0, 0.0, 0.0)));
    float a_4 = mix(dot(_e15, f_3), dot(_e22, (f_3 - vec3(1.0, 0.0, 0.0))), u_3.x);
    vec3 _e36 = noise_grad3_((i_9 + vec3(0.0, 1.0, 0.0)));
    vec3 _e48 = noise_grad3_((i_9 + vec3(1.0, 1.0, 0.0)));
    float b_3 = mix(dot(_e36, (f_3 - vec3(0.0, 1.0, 0.0))), dot(_e48, (f_3 - vec3(1.0, 1.0, 0.0))), u_3.x);
    vec3 _e62 = noise_grad3_((i_9 + vec3(0.0, 0.0, 1.0)));
    vec3 _e74 = noise_grad3_((i_9 + vec3(1.0, 0.0, 1.0)));
    float c_8 = mix(dot(_e62, (f_3 - vec3(0.0, 0.0, 1.0))), dot(_e74, (f_3 - vec3(1.0, 0.0, 1.0))), u_3.x);
    vec3 _e88 = noise_grad3_((i_9 + vec3(0.0, 1.0, 1.0)));
    vec3 _e100 = noise_grad3_((i_9 + vec3(1.0, 1.0, 1.0)));
    float d_2 = mix(dot(_e88, (f_3 - vec3(0.0, 1.0, 1.0))), dot(_e100, (f_3 - vec3(1.0, 1.0, 1.0))), u_3.x);
    return (1.1547005 * mix(mix(a_4, b_3, u_3.y), mix(c_8, d_2, u_3.y), u_3.z));
}

vec2 noise_octave2_(vec2 p_14) {
    return ((vec2(((1.6 * p_14.x) - (1.2 * p_14.y)), ((1.2 * p_14.x) + (1.6 * p_14.y))) * 1.015) + vec2(17.1));
}

float noise_fbm2_(vec2 p_15, int octaves) {
    vec2 q_1 = vec2(0.0);
    float s = 0.0;
    float w_2 = 0.5;
    float sum = 0.0;
    int i_2 = 0;
    q_1 = p_15;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e28 = i_2;
            i_2 = (_e28 + 1);
        }
        loop_init = false;
        int _e11 = i_2;
        if ((_e11 < octaves)) {
        } else {
            break;
        }
        {
            float _e13 = w_2;
            vec2 _e14 = q_1;
            float _e15 = noise_gradient2_(_e14);
            float _e17 = s;
            s = (_e17 + (_e13 * _e15));
            float _e19 = w_2;
            float _e20 = sum;
            sum = (_e20 + _e19);
            vec2 _e22 = q_1;
            vec2 _e23 = noise_octave2_(_e22);
            q_1 = _e23;
            float _e25 = w_2;
            w_2 = (_e25 * 0.5);
        }
    }
    float _e30 = s;
    float _e31 = sum;
    return (_e30 / max(_e31, 1e-6));
}

float noise_fbm3_(vec3 p_16, int octaves_1) {
    vec3 q_2 = vec3(0.0);
    float s_1 = 0.0;
    float w_3 = 0.5;
    float sum_1 = 0.0;
    int i_3 = 0;
    q_2 = p_16;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e36 = i_3;
            i_3 = (_e36 + 1);
        }
        loop_init_1 = false;
        int _e11 = i_3;
        if ((_e11 < octaves_1)) {
        } else {
            break;
        }
        {
            float _e13 = w_3;
            vec3 _e14 = q_2;
            float _e15 = noise_gradient3_(_e14);
            float _e17 = s_1;
            s_1 = (_e17 + (_e13 * _e15));
            float _e19 = w_3;
            float _e20 = sum_1;
            sum_1 = (_e20 + _e19);
            vec3 _e22 = q_2;
            vec2 _e24 = noise_octave2_(_e22.xy);
            float _e26 = q_2.z;
            q_2 = vec3(_e24, ((_e26 * 2.03) + 11.3));
            float _e33 = w_3;
            w_3 = (_e33 * 0.5);
        }
    }
    float _e38 = s_1;
    float _e39 = sum_1;
    return (_e38 / max(_e39, 1e-6));
}

float noise_fbmValue2_(vec2 p_17, int octaves_2) {
    vec2 q_3 = vec2(0.0);
    float s_2 = 0.0;
    float w_4 = 0.5;
    float sum_2 = 0.0;
    int i_4 = 0;
    q_3 = p_17;
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e28 = i_4;
            i_4 = (_e28 + 1);
        }
        loop_init_2 = false;
        int _e11 = i_4;
        if ((_e11 < octaves_2)) {
        } else {
            break;
        }
        {
            float _e13 = w_4;
            vec2 _e14 = q_3;
            float _e15 = noise_value2_(_e14);
            float _e17 = s_2;
            s_2 = (_e17 + (_e13 * _e15));
            float _e19 = w_4;
            float _e20 = sum_2;
            sum_2 = (_e20 + _e19);
            vec2 _e22 = q_3;
            vec2 _e23 = noise_octave2_(_e22);
            q_3 = _e23;
            float _e25 = w_4;
            w_4 = (_e25 * 0.5);
        }
    }
    float _e30 = s_2;
    float _e31 = sum_2;
    return (_e30 / max(_e31, 1e-6));
}

float noise_ridged2_(vec2 p_18, int octaves_3) {
    vec2 q_4 = vec2(0.0);
    float s_3 = 0.0;
    float w_5 = 0.5;
    float sum_3 = 0.0;
    int i_5 = 0;
    q_4 = p_18;
    bool loop_init_3 = true;
    while(true) {
        if (!loop_init_3) {
            int _e32 = i_5;
            i_5 = (_e32 + 1);
        }
        loop_init_3 = false;
        int _e11 = i_5;
        if ((_e11 < octaves_3)) {
        } else {
            break;
        }
        {
            vec2 _e13 = q_4;
            float _e14 = noise_gradient2_(_e13);
            float n = (1.0 - abs(_e14));
            float _e18 = w_5;
            float _e21 = s_3;
            s_3 = (_e21 + ((_e18 * n) * n));
            float _e23 = w_5;
            float _e24 = sum_3;
            sum_3 = (_e24 + _e23);
            vec2 _e26 = q_4;
            vec2 _e27 = noise_octave2_(_e26);
            q_4 = _e27;
            float _e29 = w_5;
            w_5 = (_e29 * 0.5);
        }
    }
    float _e34 = s_3;
    float _e35 = sum_3;
    return (_e34 / max(_e35, 1e-6));
}

vec2 noise_warp2_(vec2 p_19, int octaves_4) {
    float _e2 = noise_fbm2_(p_19, octaves_4);
    float _e7 = noise_fbm2_((p_19 + vec2(5.2, 1.3)), octaves_4);
    return vec2(_e2, _e7);
}

float noise_cellValue2_(vec2 p_20) {
    vec2 i_10 = floor(p_20);
    vec2 f_4 = fract(p_20);
    vec2 u_4 = ((f_4 * f_4) * (vec2(3.0) - (2.0 * f_4)));
    ivec2 c_9 = ivec2(i_10);
    float _e11 = hash_cell(c_9);
    float _e16 = hash_cell((c_9 + ivec2(1, 0)));
    float _e21 = hash_cell((c_9 + ivec2(0, 1)));
    float _e26 = hash_cell((c_9 + ivec2(1, 1)));
    return mix(mix(_e11, _e16, u_4.x), mix(_e21, _e26, u_4.x), u_4.y);
}

float noise_cellValue3_(vec3 p_21) {
    vec3 i_11 = floor(p_21);
    vec3 f_5 = fract(p_21);
    vec3 u_5 = ((f_5 * f_5) * (vec3(3.0) - (2.0 * f_5)));
    ivec3 c_10 = ivec3(i_11);
    vec3 _e11 = hash_cell3_(c_10);
    vec3 _e18 = hash_cell3_((c_10 + ivec3(1, 0, 0)));
    float a_5 = mix(_e11.x, _e18.x, u_5.x);
    vec3 _e27 = hash_cell3_((c_10 + ivec3(0, 1, 0)));
    vec3 _e34 = hash_cell3_((c_10 + ivec3(1, 1, 0)));
    float b_4 = mix(_e27.x, _e34.x, u_5.x);
    vec3 _e43 = hash_cell3_((c_10 + ivec3(0, 0, 1)));
    vec3 _e50 = hash_cell3_((c_10 + ivec3(1, 0, 1)));
    float c2_ = mix(_e43.x, _e50.x, u_5.x);
    vec3 _e59 = hash_cell3_((c_10 + ivec3(0, 1, 1)));
    vec3 _e66 = hash_cell3_((c_10 + ivec3(1, 1, 1)));
    float d_3 = mix(_e59.x, _e66.x, u_5.x);
    return mix(mix(a_5, b_4, u_5.y), mix(c2_, d_3, u_5.y), u_5.z);
}

vec2 noise_cellGrad2_(ivec2 c_2) {
    float _e1 = hash_cell(c_2);
    float a_6 = (_e1 * 6.2831855);
    return vec2(cos(a_6), sin(a_6));
}

float noise_cellGradient2_(vec2 p_22) {
    vec2 i_12 = floor(p_22);
    vec2 f_6 = fract(p_22);
    vec2 u_6 = (((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6.0) - vec2(15.0))) + vec2(10.0)));
    ivec2 c_11 = ivec2(i_12);
    vec2 _e16 = noise_cellGrad2_(c_11);
    float a_7 = dot(_e16, f_6);
    vec2 _e22 = noise_cellGrad2_((c_11 + ivec2(1, 0)));
    float b_5 = dot(_e22, (f_6 - vec2(1.0, 0.0)));
    vec2 _e32 = noise_cellGrad2_((c_11 + ivec2(0, 1)));
    float c2_1 = dot(_e32, (f_6 - vec2(0.0, 1.0)));
    vec2 _e42 = noise_cellGrad2_((c_11 + ivec2(1, 1)));
    float d_4 = dot(_e42, (f_6 - vec2(1.0, 1.0)));
    return (1.4142137 * mix(mix(a_7, b_5, u_6.x), mix(c2_1, d_4, u_6.x), u_6.y));
}

vec3 noise_cellGrad3_(ivec3 c_3) {
    vec3 _e1 = hash_cell3_(c_3);
    return normalize((((_e1 * 2.0) - vec3(1.0)) + vec3(0.0001)));
}

float noise_cellGradient3_(vec3 p_23) {
    vec3 i_13 = floor(p_23);
    vec3 f_7 = fract(p_23);
    vec3 u_7 = (((f_7 * f_7) * f_7) * ((f_7 * ((f_7 * 6.0) - vec3(15.0))) + vec3(10.0)));
    ivec3 c_12 = ivec3(i_13);
    vec3 _e16 = noise_cellGrad3_(c_12);
    vec3 _e23 = noise_cellGrad3_((c_12 + ivec3(1, 0, 0)));
    float a_8 = mix(dot(_e16, f_7), dot(_e23, (f_7 - vec3(1.0, 0.0, 0.0))), u_7.x);
    vec3 _e37 = noise_cellGrad3_((c_12 + ivec3(0, 1, 0)));
    vec3 _e49 = noise_cellGrad3_((c_12 + ivec3(1, 1, 0)));
    float b_6 = mix(dot(_e37, (f_7 - vec3(0.0, 1.0, 0.0))), dot(_e49, (f_7 - vec3(1.0, 1.0, 0.0))), u_7.x);
    vec3 _e63 = noise_cellGrad3_((c_12 + ivec3(0, 0, 1)));
    vec3 _e75 = noise_cellGrad3_((c_12 + ivec3(1, 0, 1)));
    float c2_2 = mix(dot(_e63, (f_7 - vec3(0.0, 0.0, 1.0))), dot(_e75, (f_7 - vec3(1.0, 0.0, 1.0))), u_7.x);
    vec3 _e89 = noise_cellGrad3_((c_12 + ivec3(0, 1, 1)));
    vec3 _e101 = noise_cellGrad3_((c_12 + ivec3(1, 1, 1)));
    float d_5 = mix(dot(_e89, (f_7 - vec3(0.0, 1.0, 1.0))), dot(_e101, (f_7 - vec3(1.0, 1.0, 1.0))), u_7.x);
    return (1.1547005 * mix(mix(a_8, b_6, u_7.y), mix(c2_2, d_5, u_7.y), u_7.z));
}

vec3 color_toLinear(vec3 srgb) {
    vec3 c_13 = clamp(srgb, vec3(0.0), vec3(1.0));
    return mix(pow(((c_13 + vec3(0.055)) / vec3(1.055)), vec3(2.4)), (c_13 / vec3(12.92)), lessThanEqual(c_13, vec3(0.04045)));
}

vec3 color_toSRGB(vec3 linear) {
    vec3 c_14 = clamp(linear, vec3(0.0), vec3(1.0));
    return mix(((1.055 * pow(c_14, vec3(0.41666666))) - vec3(0.055)), (c_14 * 12.92), lessThanEqual(c_14, vec3(0.0031308)));
}

float color_luminance(vec3 c_4) {
    return dot(c_4, vec3(0.2126, 0.7152, 0.0722));
}

vec3 color_toOKLab(vec3 c_5) {
    float l = 0.0;
    float m = 0.0;
    float s_4 = 0.0;
    l = (((0.41222146 * c_5.x) + (0.53633255 * c_5.y)) + (0.051445995 * c_5.z));
    m = (((0.2119035 * c_5.x) + (0.6806995 * c_5.y)) + (0.10739696 * c_5.z));
    s_4 = (((0.08830246 * c_5.x) + (0.28171885 * c_5.y)) + (0.6299787 * c_5.z));
    float _e37 = l;
    float _e39 = l;
    l = (sign(_e37) * pow(abs(_e39), 0.33333334));
    float _e44 = m;
    float _e46 = m;
    m = (sign(_e44) * pow(abs(_e46), 0.33333334));
    float _e51 = s_4;
    float _e53 = s_4;
    s_4 = (sign(_e51) * pow(abs(_e53), 0.33333334));
    float _e58 = l;
    float _e61 = m;
    float _e65 = s_4;
    float _e69 = l;
    float _e72 = m;
    float _e76 = s_4;
    float _e80 = l;
    float _e83 = m;
    float _e87 = s_4;
    return vec3((((0.21045426 * _e58) + (0.7936178 * _e61)) - (0.004072047 * _e65)), (((1.9779985 * _e69) - (2.4285922 * _e72)) + (0.4505937 * _e76)), (((0.025904037 * _e80) + (0.78277177 * _e83)) - (0.80867577 * _e87)));
}

vec3 color_fromOKLab(vec3 lab) {
    float l_1 = 0.0;
    float m_1 = 0.0;
    float s_5 = 0.0;
    l_1 = ((lab.x + (0.39633778 * lab.y)) + (0.21580376 * lab.z));
    m_1 = ((lab.x - (0.105561346 * lab.y)) - (0.06385417 * lab.z));
    s_5 = ((lab.x - (0.08948418 * lab.y)) - (1.2914855 * lab.z));
    float _e31 = l_1;
    float _e32 = l_1;
    float _e34 = l_1;
    l_1 = ((_e31 * _e32) * _e34);
    float _e36 = m_1;
    float _e37 = m_1;
    float _e39 = m_1;
    m_1 = ((_e36 * _e37) * _e39);
    float _e41 = s_5;
    float _e42 = s_5;
    float _e44 = s_5;
    s_5 = ((_e41 * _e42) * _e44);
    float _e46 = l_1;
    float _e49 = m_1;
    float _e53 = s_5;
    float _e57 = l_1;
    float _e60 = m_1;
    float _e64 = s_5;
    float _e68 = l_1;
    float _e71 = m_1;
    float _e75 = s_5;
    return vec3((((4.0767417 * _e46) - (3.3077116 * _e49)) + (0.23096994 * _e53)), (((-1.268438 * _e57) + (2.6097574 * _e60)) - (0.34131938 * _e64)), (((-0.0041960864 * _e68) - (0.7034186 * _e71)) + (1.7076147 * _e75)));
}

vec3 color_mixOKLab(vec3 a, vec3 b, float t) {
    vec3 _e3 = color_toOKLab(a);
    vec3 _e4 = color_toOKLab(b);
    vec3 _e6 = color_fromOKLab(mix(_e3, _e4, t));
    return _e6;
}

vec2 halftone_turn(vec2 p_24, float angle) {
    float c_15 = cos(angle);
    float s_9 = sin(angle);
    return vec2(((c_15 * p_24.x) - (s_9 * p_24.y)), ((s_9 * p_24.x) + (c_15 * p_24.y)));
}

vec2 halftone_cell(vec2 p_25, float angle_1, float cell) {
    vec2 _e3 = halftone_turn(p_25, angle_1);
    return (fract((_e3 / vec2(cell))) - vec2(0.5));
}

float halftone_round(float cov, vec2 p_26, float angle_2, float cell_1, float px) {
    if ((cov <= 0.0)) {
        return 0.0;
    }
    if ((cov >= 1.0)) {
        return 1.0;
    }
    vec2 _e11 = halftone_turn(p_26, angle_2);
    vec2 q_5 = (_e11 / vec2(cell_1));
    float edge = ((0.5 * px) / cell_1);
    if ((cov <= 0.5)) {
        float r = length((fract(q_5) - vec2(0.5)));
        float R = sqrt((cov / 3.1415927));
        return (1.0 - smoothstep((R - edge), (R + edge), r));
    }
    float r_1 = length((fract((q_5 + vec2(0.5))) - vec2(0.5)));
    float R_1 = sqrt(((1.0 - cov) / 3.1415927));
    return smoothstep((R_1 - edge), (R_1 + edge), r_1);
}

float halftone_euclid(float cov_1, vec2 p_27, float angle_3, float cell_2, float px_1) {
    if ((cov_1 <= 0.0)) {
        return 0.0;
    }
    if ((cov_1 >= 1.0)) {
        return 1.0;
    }
    vec2 _e11 = halftone_turn(p_27, angle_3);
    vec2 q_6 = (_e11 * (6.2831855 / cell_2));
    float spot = (0.5 - (0.25 * (cos(q_6.x) + cos(q_6.y))));
    float slope = ((0.25 * (6.2831855 / cell_2)) * length(vec2(sin(q_6.x), sin(q_6.y))));
    float w_6 = (((0.5 * px_1) * slope) + 0.0001);
    return smoothstep((spot - w_6), (spot + w_6), cov_1);
}

float halftone_line(float cov_2, vec2 p_28, float angle_4, float cell_3, float px_2) {
    if ((cov_2 <= 0.0)) {
        return 0.0;
    }
    if ((cov_2 >= 1.0)) {
        return 1.0;
    }
    vec2 _e11 = halftone_turn(p_28, angle_4);
    float d_6 = (abs((fract((_e11.y / cell_3)) - 0.5)) * 2.0);
    float w_7 = (px_2 / cell_3);
    return (1.0 - smoothstep((cov_2 - w_7), (cov_2 + w_7), d_6));
}

float halftone_gain(float cov_3, float gain) {
    return (1.0 - pow((1.0 - clamp(cov_3, 0.0, 1.0)), (1.0 + (2.0 * gain))));
}

vec3 paper_stock(vec2 P, vec3 scale) {
    float _e9 = noise_fbmValue2_(((P * vec2(0.105, 0.017)) * scale.x), 3);
    float _e17 = noise_fbmValue2_(((P * vec2(0.032, 0.085)) * scale.y), 3);
    float _e27 = noise_fbmValue2_(((P * vec2(0.11, 0.038)) * scale.y), 3);
    float mid = ((_e17 * 0.55) + (_e27 * 0.45));
    float _e38 = noise_value2_((((P * 1.6) * scale.z) + vec2(3.1)));
    float _e48 = noise_value2_((((P * 4.1) * scale.z) + vec2(19.7)));
    float fine = ((_e38 * 0.55) + (_e48 * 0.45));
    return vec3(_e9, mid, fine);
}

float paper_fibre(vec3 s_6) {
    return (((s_6.x * 0.3) + (s_6.y * 0.4)) + (s_6.z * 0.3));
}

float paper_resist(vec3 s_7) {
    return smoothstep(0.6, 0.85, ((s_7.y * 0.42) + (s_7.z * 0.58)));
}

vec3 paper_sheet(vec2 P_1, vec3 s_8, vec3 base, float tooth, float fibre, vec3 tint, float pulp, float fleck) {
    vec3 p_29 = vec3(0.0);
    float fib = (((((s_8.x * 0.38) + (s_8.y * 0.37)) + (s_8.z * 0.25)) - 0.5) * 2.0);
    p_29 = (base * (1.0 - ((tooth * fibre) * fib)));
    vec3 _e29 = p_29;
    float _e36 = noise_fbmValue2_(((P_1 * pulp) + vec2(41.2)), 3);
    p_29 = (_e29 + (((tint * tooth) * (_e36 - 0.5)) * 2.0));
    float _e51 = hash_12_((floor((P_1 / vec2(fleck))) + vec2(3.7)));
    float gate = smoothstep(0.996, 0.999, _e51);
    float blob = (1.0 - smoothstep(0.12, 0.48, length((fract((P_1 / vec2(fleck))) - vec2(0.5)))));
    vec3 _e65 = p_29;
    return clamp((_e65 * (1.0 - ((gate * blob) * (0.15 + (0.3 * tooth))))), vec3(0.0), vec3(1.0));
}

float paper_grain(vec2 P_2) {
    float _e7 = noise_value2_(((P_2 / vec2(1.3)) + vec2(7.7)));
    float _e16 = hash_12_((floor(P_2) + vec2(29.0)));
    return (((_e7 - 0.5) * 1.4) + (_e16 - 0.5));
}

float sc_cover(int field, vec2 uv, vec2 P_3, vec4 seed, float which) {
    if ((field == 1)) {
        return ((which < 0.5) ? uv.x : (1.0 - uv.y));
    }
    float _e25 = noise_fbmValue2_((((P_3 * 0.0032) + (seed.xy * 53.0)) + vec2((which * 17.3))), 3);
    return smoothstep(0.32, 0.72, _e25);
}

float sc_ink(int kind, float cov_4, vec2 P_4, float degrees_, float cell_4, float px_3) {
    float angle_5 = (degrees_ * 0.0174533);
    if ((kind == 0)) {
        float _e10 = halftone_round(cov_4, P_4, angle_5, cell_4, px_3);
        return _e10;
    }
    if ((kind == 1)) {
        float _e13 = halftone_euclid(cov_4, P_4, angle_5, cell_4, px_3);
        return _e13;
    }
    float _e14 = halftone_line(cov_4, P_4, angle_5, cell_4, px_3);
    return _e14;
}

vec4 shade(vec2 uv_1) {
    vec3 colour = vec3(0.0);
    float _e5 = _group_0_binding_0_fs.resolution.x;
    float px_4 = (SC_SHEET / max(_e5, 1.0));
    vec2 _e11 = _group_0_binding_0_fs.resolution;
    vec2 P_5 = ((uv_1 * _e11) * px_4);
    float _e16 = _group_0_binding_1_fs.field;
    int field_1 = int((_e16 + 0.5));
    float _e22 = _group_0_binding_1_fs.screen;
    int kind_1 = int((_e22 + 0.5));
    vec3 _e28 = paper_stock(P_5, vec3(1.0));
    vec4 _e31 = _group_0_binding_1_fs.paper;
    vec3 _e33 = color_toLinear(_e31.xyz);
    float _e36 = _group_0_binding_1_fs.tooth;
    vec3 _e44 = paper_sheet(P_5, _e28, _e33, _e36, 0.09, vec3(0.02, 0.006, -0.012), 0.011, 3.4);
    float _e47 = _group_0_binding_1_fs.tooth;
    float _e50 = paper_resist(_e28);
    float take = (1.0 - ((0.55 * _e47) * _e50));
    vec4 _e56 = _group_0_binding_1_fs.seed;
    float _e58 = sc_cover(field_1, uv_1, P_5, _e56, 0.0);
    float _e61 = _group_0_binding_1_fs.gain;
    float _e62 = halftone_gain(_e58, _e61);
    vec4 _e65 = _group_0_binding_1_fs.seed;
    float _e67 = sc_cover(field_1, uv_1, P_5, _e65, 1.0);
    float _e70 = _group_0_binding_1_fs.gain;
    float _e71 = halftone_gain(_e67, _e70);
    float _e74 = _group_0_binding_1_fs.angle1_;
    float _e77 = _group_0_binding_1_fs.cell;
    float _e78 = sc_ink(kind_1, _e62, P_5, _e74, _e77, px_4);
    float a1_ = (_e78 * take);
    float _e82 = _group_0_binding_1_fs.angle2_;
    float _e85 = _group_0_binding_1_fs.cell;
    float _e86 = sc_ink(kind_1, _e71, P_5, _e82, _e85, px_4);
    float a2_ = (_e86 * take);
    colour = _e44;
    vec3 _e89 = colour;
    vec4 _e94 = _group_0_binding_1_fs.ink1_;
    vec3 _e96 = color_toLinear(_e94.xyz);
    colour = (_e89 * mix(vec3(1.0), _e96, a1_));
    vec3 _e99 = colour;
    vec4 _e104 = _group_0_binding_1_fs.ink2_;
    vec3 _e106 = color_toLinear(_e104.xyz);
    colour = (_e99 * mix(vec3(1.0), _e106, a2_));
    vec3 _e109 = colour;
    vec3 _e110 = color_toSRGB(_e109);
    return vec4(_e110, 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}


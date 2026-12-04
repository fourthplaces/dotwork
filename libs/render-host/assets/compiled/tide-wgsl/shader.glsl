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
    vec4 top;
    vec4 bottom;
    float shape;
    float bands;
    float wobble;
    float grain;
    vec4 seed;
    float phase;
    float lift;
    float tilt;
    float _pad0_;
};
struct VsOut {
    vec4 pos;
    vec2 uv;
};
const float TD_TAU = 6.2831855;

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
            float n_1 = (1.0 - abs(_e14));
            float _e18 = w_5;
            float _e21 = s_3;
            s_3 = (_e21 + ((_e18 * n_1) * n_1));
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

vec3 td_band(float k, float n, vec3 top, vec3 bottom) {
    vec3 _e10 = color_mixOKLab(top, bottom, clamp((k / max((n - 1.0), 1.0)), 0.0, 1.0));
    return _e10;
}

vec4 shade(vec2 uv) {
    float v_3 = 0.0;
    vec3 colour = vec3(0.0);
    float _e4 = _group_0_binding_0_fs.resolution.x;
    float _e8 = _group_0_binding_0_fs.resolution.y;
    float aspect = (_e4 / max(_e8, 1.0));
    vec2 p_24 = vec2(((uv.x - 0.5) * aspect), (uv.y - 0.5));
    float _e22 = _group_0_binding_1_fs.phase;
    float a_9 = (_e22 * TD_TAU);
    vec2 drift = (0.45 * vec2(cos(a_9), sin(a_9)));
    float _e32 = _group_0_binding_1_fs.wobble;
    vec4 _e39 = _group_0_binding_1_fs.seed;
    float _e45 = noise_gradient2_((((p_24 * 2.2) + (_e39.xy * 37.0)) + drift));
    float bend = ((_e32 * 0.22) * _e45);
    float _e50 = _group_0_binding_1_fs.tilt;
    v_3 = (uv.y + ((_e50 * 0.6) * (uv.x - 0.5)));
    float _e61 = _group_0_binding_1_fs.shape;
    if ((_e61 >= 0.5)) {
        v_3 = (length(p_24) * 1.4);
    }
    float _e67 = v_3;
    v_3 = clamp((_e67 + bend), 0.0, 1.0);
    float _e72 = _group_0_binding_1_fs.bands;
    float n_2 = max(_e72, 2.0);
    float _e75 = v_3;
    float f_8 = (_e75 * n_2);
    float k_1 = min(floor(f_8), (n_2 - 1.0));
    float into = (f_8 - k_1);
    vec4 _e84 = _group_0_binding_1_fs.top;
    vec3 _e86 = color_toLinear(_e84.xyz);
    vec4 _e89 = _group_0_binding_1_fs.bottom;
    vec3 _e91 = color_toLinear(_e89.xyz);
    vec3 _e92 = td_band(k_1, n_2, _e86, _e91);
    colour = _e92;
    float _e97 = _group_0_binding_0_fs.resolution.y;
    float px = (n_2 / max(_e97, 1.0));
    vec3 _e105 = td_band(max((k_1 - 1.0), 0.0), n_2, _e86, _e91);
    vec3 _e106 = colour;
    colour = mix(_e105, _e106, smoothstep(0.0, (px * 1.5), into));
    vec3 _e112 = colour;
    float _e115 = _group_0_binding_1_fs.lift;
    colour = (_e112 * (1.0 - (((_e115 * 0.32) * exp((-(into) * 7.0))) * step(0.5, k_1))));
    float _e131 = _group_0_binding_1_fs.grain;
    if ((_e131 > 0.5)) {
        vec3 _e134 = colour;
        vec2 _e137 = _group_0_binding_0_fs.resolution;
        vec4 _e141 = _group_0_binding_1_fs.seed;
        float _e146 = hash_12_(((uv * _e137) + (_e141.zw * 91.0)));
        colour = (_e134 + vec3(((_e146 - 0.5) * 0.03)));
    }
    vec3 _e153 = colour;
    vec3 _e154 = color_toSRGB(_e153);
    return vec4(_e154, 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}


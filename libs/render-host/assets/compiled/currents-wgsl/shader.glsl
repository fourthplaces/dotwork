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
    vec4 seed;
    float ballX;
    float ballY;
    float ballSize;
    float pool;
    vec4 chrome;
    float stream;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    vec4 hot1_;
    vec4 hot2_;
    vec4 hot3_;
    vec4 ink;
    vec4 deep;
    vec4 far;
    vec4 gap;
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
    vec4 pos;
    vec2 uv;
};
const float CURRENTS_PI = 3.1415927;
const vec3 CURRENTS_EYE = vec3(0.0, 1.0, 0.0);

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
    float a = mix(_e10, _e16, u_1.x);
    float _e24 = hash_13_((i_7 + vec3(0.0, 1.0, 0.0)));
    float _e30 = hash_13_((i_7 + vec3(1.0, 1.0, 0.0)));
    float b = mix(_e24, _e30, u_1.x);
    float _e38 = hash_13_((i_7 + vec3(0.0, 0.0, 1.0)));
    float _e44 = hash_13_((i_7 + vec3(1.0, 0.0, 1.0)));
    float c_4 = mix(_e38, _e44, u_1.x);
    float _e52 = hash_13_((i_7 + vec3(0.0, 1.0, 1.0)));
    float _e58 = hash_13_((i_7 + vec3(1.0, 1.0, 1.0)));
    float d = mix(_e52, _e58, u_1.x);
    return mix(mix(a, b, u_1.y), mix(c_4, d, u_1.y), u_1.z);
}

vec2 noise_grad2_(vec2 i) {
    float _e1 = hash_12_(i);
    float a_1 = (_e1 * 6.2831855);
    return vec2(cos(a_1), sin(a_1));
}

float noise_gradient2_(vec2 p_12) {
    vec2 i_8 = floor(p_12);
    vec2 f_2 = fract(p_12);
    vec2 u_2 = (((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6.0) - vec2(15.0))) + vec2(10.0)));
    vec2 _e15 = noise_grad2_(i_8);
    float a_2 = dot(_e15, f_2);
    vec2 _e21 = noise_grad2_((i_8 + vec2(1.0, 0.0)));
    float b_1 = dot(_e21, (f_2 - vec2(1.0, 0.0)));
    vec2 _e31 = noise_grad2_((i_8 + vec2(0.0, 1.0)));
    float c_5 = dot(_e31, (f_2 - vec2(0.0, 1.0)));
    vec2 _e41 = noise_grad2_((i_8 + vec2(1.0, 1.0)));
    float d_1 = dot(_e41, (f_2 - vec2(1.0, 1.0)));
    return (1.4142137 * mix(mix(a_2, b_1, u_2.x), mix(c_5, d_1, u_2.x), u_2.y));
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
    float a_3 = mix(dot(_e15, f_3), dot(_e22, (f_3 - vec3(1.0, 0.0, 0.0))), u_3.x);
    vec3 _e36 = noise_grad3_((i_9 + vec3(0.0, 1.0, 0.0)));
    vec3 _e48 = noise_grad3_((i_9 + vec3(1.0, 1.0, 0.0)));
    float b_2 = mix(dot(_e36, (f_3 - vec3(0.0, 1.0, 0.0))), dot(_e48, (f_3 - vec3(1.0, 1.0, 0.0))), u_3.x);
    vec3 _e62 = noise_grad3_((i_9 + vec3(0.0, 0.0, 1.0)));
    vec3 _e74 = noise_grad3_((i_9 + vec3(1.0, 0.0, 1.0)));
    float c_6 = mix(dot(_e62, (f_3 - vec3(0.0, 0.0, 1.0))), dot(_e74, (f_3 - vec3(1.0, 0.0, 1.0))), u_3.x);
    vec3 _e88 = noise_grad3_((i_9 + vec3(0.0, 1.0, 1.0)));
    vec3 _e100 = noise_grad3_((i_9 + vec3(1.0, 1.0, 1.0)));
    float d_2 = mix(dot(_e88, (f_3 - vec3(0.0, 1.0, 1.0))), dot(_e100, (f_3 - vec3(1.0, 1.0, 1.0))), u_3.x);
    return (1.1547005 * mix(mix(a_3, b_2, u_3.y), mix(c_6, d_2, u_3.y), u_3.z));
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
    ivec2 c_7 = ivec2(i_10);
    float _e11 = hash_cell(c_7);
    float _e16 = hash_cell((c_7 + ivec2(1, 0)));
    float _e21 = hash_cell((c_7 + ivec2(0, 1)));
    float _e26 = hash_cell((c_7 + ivec2(1, 1)));
    return mix(mix(_e11, _e16, u_4.x), mix(_e21, _e26, u_4.x), u_4.y);
}

float noise_cellValue3_(vec3 p_21) {
    vec3 i_11 = floor(p_21);
    vec3 f_5 = fract(p_21);
    vec3 u_5 = ((f_5 * f_5) * (vec3(3.0) - (2.0 * f_5)));
    ivec3 c_8 = ivec3(i_11);
    vec3 _e11 = hash_cell3_(c_8);
    vec3 _e18 = hash_cell3_((c_8 + ivec3(1, 0, 0)));
    float a_4 = mix(_e11.x, _e18.x, u_5.x);
    vec3 _e27 = hash_cell3_((c_8 + ivec3(0, 1, 0)));
    vec3 _e34 = hash_cell3_((c_8 + ivec3(1, 1, 0)));
    float b_3 = mix(_e27.x, _e34.x, u_5.x);
    vec3 _e43 = hash_cell3_((c_8 + ivec3(0, 0, 1)));
    vec3 _e50 = hash_cell3_((c_8 + ivec3(1, 0, 1)));
    float c2_ = mix(_e43.x, _e50.x, u_5.x);
    vec3 _e59 = hash_cell3_((c_8 + ivec3(0, 1, 1)));
    vec3 _e66 = hash_cell3_((c_8 + ivec3(1, 1, 1)));
    float d_3 = mix(_e59.x, _e66.x, u_5.x);
    return mix(mix(a_4, b_3, u_5.y), mix(c2_, d_3, u_5.y), u_5.z);
}

vec2 noise_cellGrad2_(ivec2 c_2) {
    float _e1 = hash_cell(c_2);
    float a_5 = (_e1 * 6.2831855);
    return vec2(cos(a_5), sin(a_5));
}

float noise_cellGradient2_(vec2 p_22) {
    vec2 i_12 = floor(p_22);
    vec2 f_6 = fract(p_22);
    vec2 u_6 = (((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6.0) - vec2(15.0))) + vec2(10.0)));
    ivec2 c_9 = ivec2(i_12);
    vec2 _e16 = noise_cellGrad2_(c_9);
    float a_6 = dot(_e16, f_6);
    vec2 _e22 = noise_cellGrad2_((c_9 + ivec2(1, 0)));
    float b_4 = dot(_e22, (f_6 - vec2(1.0, 0.0)));
    vec2 _e32 = noise_cellGrad2_((c_9 + ivec2(0, 1)));
    float c2_1 = dot(_e32, (f_6 - vec2(0.0, 1.0)));
    vec2 _e42 = noise_cellGrad2_((c_9 + ivec2(1, 1)));
    float d_4 = dot(_e42, (f_6 - vec2(1.0, 1.0)));
    return (1.4142137 * mix(mix(a_6, b_4, u_6.x), mix(c2_1, d_4, u_6.x), u_6.y));
}

vec3 noise_cellGrad3_(ivec3 c_3) {
    vec3 _e1 = hash_cell3_(c_3);
    return normalize((((_e1 * 2.0) - vec3(1.0)) + vec3(0.0001)));
}

float noise_cellGradient3_(vec3 p_23) {
    vec3 i_13 = floor(p_23);
    vec3 f_7 = fract(p_23);
    vec3 u_7 = (((f_7 * f_7) * f_7) * ((f_7 * ((f_7 * 6.0) - vec3(15.0))) + vec3(10.0)));
    ivec3 c_10 = ivec3(i_13);
    vec3 _e16 = noise_cellGrad3_(c_10);
    vec3 _e23 = noise_cellGrad3_((c_10 + ivec3(1, 0, 0)));
    float a_7 = mix(dot(_e16, f_7), dot(_e23, (f_7 - vec3(1.0, 0.0, 0.0))), u_7.x);
    vec3 _e37 = noise_cellGrad3_((c_10 + ivec3(0, 1, 0)));
    vec3 _e49 = noise_cellGrad3_((c_10 + ivec3(1, 1, 0)));
    float b_5 = mix(dot(_e37, (f_7 - vec3(0.0, 1.0, 0.0))), dot(_e49, (f_7 - vec3(1.0, 1.0, 0.0))), u_7.x);
    vec3 _e63 = noise_cellGrad3_((c_10 + ivec3(0, 0, 1)));
    vec3 _e75 = noise_cellGrad3_((c_10 + ivec3(1, 0, 1)));
    float c2_2 = mix(dot(_e63, (f_7 - vec3(0.0, 0.0, 1.0))), dot(_e75, (f_7 - vec3(1.0, 0.0, 1.0))), u_7.x);
    vec3 _e89 = noise_cellGrad3_((c_10 + ivec3(0, 1, 1)));
    vec3 _e101 = noise_cellGrad3_((c_10 + ivec3(1, 1, 1)));
    float d_5 = mix(dot(_e89, (f_7 - vec3(0.0, 1.0, 1.0))), dot(_e101, (f_7 - vec3(1.0, 1.0, 1.0))), u_7.x);
    return (1.1547005 * mix(mix(a_7, b_5, u_7.y), mix(c2_2, d_5, u_7.y), u_7.z));
}

vec3 curr_ray_through(vec2 uv) {
    float _e3 = _group_0_binding_1_fs.tilt;
    float t = radians(_e3);
    vec3 forward = vec3(0.0, -(sin(t)), cos(t));
    vec3 up = vec3(0.0, cos(t), sin(t));
    float _e16 = _group_0_binding_1_fs.fov;
    float k = tan((radians(_e16) * 0.5));
    float _e24 = _group_0_binding_0_fs.resolution.x;
    float _e28 = _group_0_binding_0_fs.resolution.y;
    float aspect = (_e24 / max(_e28, 1.0));
    vec2 s_4 = vec2((((uv.x - 0.5) * 2.0) * aspect), ((0.5 - uv.y) * 2.0));
    return normalize((forward + (k * ((s_4.x * vec3(1.0, 0.0, 0.0)) + (s_4.y * up)))));
}

vec2 curr_on_plane(vec3 origin, vec3 dir) {
    float denom = ((abs(dir.y) < 0.0001) ? -0.0001 : dir.y);
    vec3 hit = (origin + (dir * (-(origin.y) / denom)));
    return vec2(hit.x, hit.z);
}

vec2 curr_stream_at(vec2 p_24, vec2 ball, float drift_t) {
    float along = 0.0;
    float across = 0.0;
    float psi = 0.0;
    float _e5 = _group_0_binding_1_fs.flow;
    float a_8 = radians(_e5);
    vec2 f_8 = vec2(sin(a_8), -(cos(a_8)));
    vec2 n_1 = vec2(-(f_8.y), f_8.x);
    vec2 q_5 = (p_24 - ball);
    along = dot(q_5, f_8);
    across = dot(q_5, n_1);
    float _e22 = _group_0_binding_1_fs.pool;
    float _e25 = _group_0_binding_1_fs.ballSize;
    float rb = max((_e22 * _e25), 0.001);
    float _e31 = along;
    float _e32 = across;
    float _e39 = _group_0_binding_1_fs.reach;
    float env_a = smoothstep(-0.12, 0.5, ((_e31 + (0.12 * abs(_e32))) + _e39));
    float env_1 = (env_a * ((smoothstep(0.9, 1.7, (length(q_5) / rb)) * 0.9) + 0.1));
    float _e52 = along;
    float _e56 = across;
    float _e60 = _group_0_binding_1_fs.swirl;
    vec4 _e64 = _group_0_binding_1_fs.seed;
    vec2 w_6 = ((vec2(((_e52 * 0.62) - drift_t), _e56) * _e60) + (_e64.zw * 91.0));
    float _e75 = noise_fbm2_(((w_6 * 0.8) + vec2(11.3)), 3);
    float _e82 = noise_fbm2_(((w_6 * 0.8) - vec2(7.9)), 3);
    vec2 warp = vec2(_e75, _e82);
    float _e86 = _group_0_binding_1_fs.fold;
    vec2 w2_ = (w_6 + ((_e86 * 2.2) * warp));
    float _e95 = noise_fbm2_((w2_ + vec2(3.1)), 4);
    float _e100 = noise_fbm2_((w2_ - vec2(5.7)), 4);
    vec2 push = vec2(_e95, _e100);
    float _e104 = _group_0_binding_1_fs.wake;
    float _e107 = _group_0_binding_1_fs.stir;
    float amount = ((_e104 * _e107) * env_1);
    float _e110 = along;
    along = (_e110 + ((amount * 1.6) * push.x));
    float _e116 = across;
    across = (_e116 + ((amount * 2.2) * push.y));
    float _e122 = along;
    float _e123 = along;
    float _e125 = across;
    float _e126 = across;
    float r2_ = ((_e122 * _e123) + (_e125 * _e126));
    float _e129 = across;
    psi = (_e129 * (1.0 - ((rb * rb) / max(r2_, (rb * rb)))));
    vec4 _e140 = _group_0_binding_1_fs.seed;
    vec2 s0_ = (_e140.xy * 37.0);
    float _e144 = psi;
    float _e147 = _group_0_binding_1_fs.bend;
    float _e153 = noise_gradient2_(((q_5 * 0.9) + s0_));
    float _e157 = noise_gradient2_(((q_5 * 2.1) - s0_));
    psi = (_e144 + ((_e147 * 0.5) * (_e153 + (0.5 * _e157))));
    float _e163 = psi;
    float _e166 = _group_0_binding_1_fs.islands;
    float _e173 = noise_gradient2_(((w2_ * 1.3) + vec2(9.0)));
    psi = (_e163 + ((amount * _e166) * _e173));
    float _e176 = psi;
    return vec2(_e176, dot(q_5, f_8));
}

vec3 curr_hot_color(float along_1) {
    vec4 _e3 = _group_0_binding_1_fs.hot1_;
    vec4 _e7 = _group_0_binding_1_fs.hot2_;
    vec3 c_11 = mix(_e3.xyz, _e7.xyz, smoothstep(-0.55, -0.02, along_1));
    vec4 _e15 = _group_0_binding_1_fs.hot3_;
    return mix(c_11, _e15.xyz, smoothstep(0.08, 0.42, along_1));
}

vec3 curr_plane_color(vec2 pa, float aa, vec2 g, float aa_psi, float depth) {
    float mask = 0.0;
    vec3 line = vec3(0.0);
    vec3 col = vec3(0.0);
    float psi_1 = pa.x;
    float _e8 = _group_0_binding_1_fs.lines;
    float c_12 = (psi_1 * _e8);
    float f_9 = fract(c_12);
    float _e13 = _group_0_binding_1_fs.duty;
    float u_8 = clamp((f_9 / max(_e13, 0.01)), 0.0, 1.0);
    float _e26 = _group_0_binding_1_fs.duty;
    float _e29 = _group_0_binding_1_fs.duty;
    mask = (smoothstep(0.0, max(aa, 0.0001), f_9) - smoothstep(_e26, (_e29 + max(aa, 0.0001)), f_9));
    float _e36 = mask;
    float _e39 = _group_0_binding_1_fs.duty;
    mask = mix(_e36, _e39, smoothstep(0.45, 1.1, aa));
    vec2 light = normalize(vec2(-0.55, -0.83));
    float facing = (cos((CURRENTS_PI * u_8)) * dot(-(g), light));
    float sharp = (1.0 - smoothstep(0.3, 0.9, aa));
    vec4 _e61 = _group_0_binding_1_fs.far;
    vec4 _e65 = _group_0_binding_1_fs.ink;
    vec3 body = mix(_e61.xyz, _e65.xyz, smoothstep(3.1, 1.7, depth));
    float _e73 = _group_0_binding_1_fs.relief;
    float tone = (0.62 + (((0.38 * _e73) * facing) * sharp));
    vec4 _e82 = _group_0_binding_1_fs.deep;
    line = mix((_e82.xyz * 0.6), (body * 0.93), smoothstep(0.02, 0.56, tone));
    float rim_light = (smoothstep(0.74, 0.96, tone) * sin((CURRENTS_PI * u_8)));
    vec3 _e100 = line;
    float _e109 = _group_0_binding_1_fs.gloss;
    line = mix(_e100, mix(body, vec3(1.0, 0.95, 1.0), 0.45), ((_e109 * 1.4) * rim_light));
    vec3 _e114 = line;
    line = (_e114 * (0.88 + (0.12 * sin((CURRENTS_PI * u_8)))));
    vec4 _e125 = _group_0_binding_1_fs.gap;
    vec3 _e127 = line;
    float _e128 = mask;
    col = mix(_e125.xyz, _e127, _e128);
    float st = _group_0_binding_1_fs.stream;
    float band = (1.0 - smoothstep((st - aa_psi), (st + aa_psi), abs(psi_1)));
    float rim = smoothstep((st * 0.55), max(st, 1e-5), abs(psi_1));
    vec3 _e147 = curr_hot_color(pa.y);
    vec3 hot = (_e147 * (1.0 - (0.28 * rim)));
    float edge = (smoothstep(st, (st + (2.0 * aa_psi)), abs(psi_1)) * (1.0 - smoothstep((st + (2.0 * aa_psi)), (st + (5.0 * aa_psi)), abs(psi_1))));
    float has_stream = step(0.0001, st);
    vec3 _e171 = col;
    vec4 _e174 = _group_0_binding_1_fs.gap;
    col = mix(_e171, _e174.xyz, ((edge * 0.8) * has_stream));
    vec3 _e180 = col;
    col = mix(_e180, hot, (band * has_stream));
    vec3 _e183 = col;
    return _e183;
}

vec4 shade(vec2 uv_1) {
    vec3 col_1 = vec3(0.0);
    vec3 env = vec3(0.0);
    vec3 paint = vec3(0.0);
    vec2 _e3 = _group_0_binding_0_fs.resolution;
    vec2 px = (uv_1 * _e3);
    float _e7 = _group_0_binding_0_fs.ambient_secs;
    float _e10 = _group_0_binding_1_fs.speed;
    float _e14 = _group_0_binding_0_fs.calm;
    float drift_t_1 = ((_e7 * _e10) * (1.0 - _e14));
    vec3 _e18 = curr_ray_through(uv_1);
    float _e22 = _group_0_binding_1_fs.ballX;
    float _e25 = _group_0_binding_1_fs.ballY;
    vec3 _e27 = curr_ray_through(vec2(_e22, _e25));
    vec2 _e28 = curr_on_plane(CURRENTS_EYE, _e27);
    float _e32 = _group_0_binding_1_fs.ballSize;
    vec3 center = vec3(_e28.x, _e32, _e28.y);
    vec2 _e36 = curr_on_plane(CURRENTS_EYE, _e18);
    float depth_1 = length((vec3(_e36.x, 0.0, _e36.y) - CURRENTS_EYE));
    vec2 _e44 = curr_stream_at(_e36, _e28, drift_t_1);
    float _e46 = dFdx(_e44.x);
    float _e48 = dFdy(_e44.x);
    vec2 grad = vec2(_e46, _e48);
    float aa_psi_1 = max(length(grad), 1e-6);
    vec2 g_1 = (grad / vec2(aa_psi_1));
    float _e57 = _group_0_binding_1_fs.lines;
    vec3 _e59 = curr_plane_color(_e44, (aa_psi_1 * _e57), g_1, aa_psi_1, depth_1);
    col_1 = _e59;
    vec3 sun = normalize(vec3(-0.45, 0.8, 0.42));
    vec3 to_center = (center - vec3(_e36.x, 0.0, _e36.y));
    float tc = max(dot(to_center, sun), 0.0);
    float miss = length((to_center - (sun * tc)));
    vec3 _e77 = col_1;
    float _e82 = _group_0_binding_1_fs.ballSize;
    float _e87 = _group_0_binding_1_fs.ballSize;
    col_1 = (_e77 * mix(0.45, 1.0, smoothstep((_e82 * 0.5), (_e87 * 1.15), miss)));
    float corner = length(((uv_1 - vec2(1.02, -0.04)) * vec2(0.85, 1.25)));
    float night = smoothstep(0.78, 0.12, corner);
    vec3 _e105 = col_1;
    float _e110 = _group_0_binding_1_fs.dusk;
    col_1 = (_e105 * mix(1.0, 0.04, (_e110 * night)));
    vec3 _e114 = col_1;
    vec3 _e115 = col_1;
    vec4 _e118 = _group_0_binding_1_fs.far;
    float _e125 = _group_0_binding_1_fs.dusk;
    col_1 = mix(_e114, ((_e115 * _e118.xyz) * 1.6), ((0.35 * _e125) * smoothstep(1.4, 2.8, depth_1)));
    vec3 oc = (CURRENTS_EYE - center);
    float b_6 = dot(oc, _e18);
    float _e140 = _group_0_binding_1_fs.ballSize;
    float _e143 = _group_0_binding_1_fs.ballSize;
    float disc = ((b_6 * b_6) - (dot(oc, oc) - (_e140 * _e143)));
    float _e147 = fwidth(disc);
    float fw_disc = max(_e147, 1e-6);
    if ((disc > 0.0)) {
        float t_1 = (-(b_6) - sqrt(disc));
        vec3 hit_1 = (CURRENTS_EYE + (_e18 * t_1));
        float _e161 = _group_0_binding_1_fs.ballSize;
        vec3 n_2 = ((hit_1 - center) / vec3(max(_e161, 0.001)));
        vec3 r = reflect(_e18, n_2);
        if ((r.y < -0.02)) {
            vec2 _e173 = curr_on_plane(hit_1, r);
            vec2 _e174 = curr_stream_at(_e173, _e28, drift_t_1);
            vec3 _e181 = curr_plane_color(_e174, 0.42, vec2(0.7, 0.7), 0.004, 1.2);
            float lum = dot(_e181, vec3(0.3, 0.55, 0.15));
            float _e193 = _group_0_binding_1_fs.ballSize;
            float away = smoothstep(2.0, 9.0, (length((_e173 - _e28)) / max(_e193, 0.001)));
            vec4 _e205 = _group_0_binding_1_fs.chrome;
            env = mix((mix(vec3(lum), _e181, 0.5) * 0.5), (_e205.xyz * 0.62), away);
        } else {
            float h = smoothstep(-0.02, 0.95, r.y);
            vec4 _e216 = _group_0_binding_1_fs.chrome;
            env = (_e216.xyz * mix(0.12, 0.95, pow(max(h, 0.0), 0.8)));
            vec3 _e226 = env;
            env = (_e226 * (0.8 + (0.2 * smoothstep(-0.3, 0.6, r.x))));
        }
        vec3 lamp_at = normalize(vec3(-0.42, 0.84, -0.34));
        float halo = smoothstep(0.55, 0.98, dot(r, lamp_at));
        float lamp_a = smoothstep(0.93, 0.99, dot(r, lamp_at));
        float lamp_b = smoothstep(0.965, 0.995, dot(r, normalize(vec3(0.16, 0.93, -0.33))));
        vec3 _e258 = env;
        env = (_e258 + (vec3(1.0) * ((((0.42 * halo) * halo) + (0.6 * lamp_a)) + (0.55 * lamp_b))));
        float _e274 = _group_0_binding_1_fs.tilt;
        float tl = radians(_e274);
        vec3 cam_up = vec3(0.0, cos(tl), sin(tl));
        vec2 nv = vec2(n_2.x, dot(n_2, cam_up));
        float lam = dot(nv, normalize(vec2(-0.38, 0.92)));
        vec4 _e290 = _group_0_binding_1_fs.chrome;
        paint = (_e290.xyz * mix(0.02, 1.0, smoothstep(-0.7, 0.55, lam)));
        vec3 _e300 = paint;
        vec4 _e303 = _group_0_binding_1_fs.chrome;
        paint = (_e300 + (((_e303.xyz * 0.35) * smoothstep(0.8, 0.99, length(nv))) * smoothstep(0.2, 0.9, dot(nv, normalize(vec2(0.75, -0.66))))));
        vec3 _e322 = env;
        vec3 _e323 = paint;
        env = mix(_e322, (_e323 + (vec3(1.0) * ((((0.22 * halo) * halo) + (0.6 * lamp_a)) + (0.55 * lamp_b)))), 0.6);
        float fres = pow((1.0 - max(dot(n_2, -(_e18)), 0.0)), 3.0);
        vec3 _e347 = env;
        vec4 _e350 = _group_0_binding_1_fs.chrome;
        env = mix(_e347, (_e350.xyz * 0.75), (fres * 0.55));
        vec3 _e357 = env;
        vec4 _e360 = _group_0_binding_1_fs.seed;
        float _e365 = hash_12_((px + (_e360.xy * 500.0)));
        env = (_e357 * (1.0 + ((_e365 - 0.5) * 0.22)));
        float cover = smoothstep(0.0, (2.0 * fw_disc), disc);
        vec3 _e377 = col_1;
        vec3 _e378 = env;
        col_1 = mix(_e377, _e378, cover);
    }
    vec4 _e385 = _group_0_binding_1_fs.seed;
    float _e390 = hash_12_(((px + vec2(17.0)) + (_e385.zw * 300.0)));
    float gr = (_e390 - 0.5);
    vec4 _e397 = _group_0_binding_1_fs.seed;
    float _e402 = noise_value2_(((px * 0.35) + (_e397.xy * 50.0)));
    float mottled = (_e402 - 0.5);
    vec4 _e410 = _group_0_binding_1_fs.seed;
    float _e415 = hash_12_((floor((px * 0.75)) + (_e410.xy * 211.0)));
    float stipple = (_e415 - 0.5);
    vec3 _e418 = col_1;
    float _e421 = _group_0_binding_1_fs.grain;
    col_1 = (_e418 * (1.0 + (_e421 * (((0.22 * gr) + (0.16 * mottled)) + (0.3 * stipple)))));
    vec3 _e434 = col_1;
    return vec4(clamp(_e434, vec3(0.0), vec3(1.0)), 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}


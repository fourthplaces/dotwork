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
    top: vec4<f32>,
    bottom: vec4<f32>,
    shape: f32,
    bands: f32,
    wobble: f32,
    grain: f32,
    seed: vec4<f32>,
    phase: f32,
    lift: f32,
    tilt: f32,
    _pad0_: f32,
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

const TD_TAU: f32 = 6.2831855f;

@group(0) @binding(0) 
var<uniform> frame: FrameUniforms;
@group(0) @binding(1) 
var<uniform> params: Params;

fn hash_11_(p: f32) -> f32 {
    var q: f32;

    q = fract((p * 0.1031f));
    let _e5 = q;
    let _e6 = q;
    q = (_e5 * (_e6 + 33.33f));
    let _e10 = q;
    let _e11 = q;
    let _e12 = q;
    q = (_e10 * (_e11 + _e12));
    let _e15 = q;
    return fract(_e15);
}

fn hash_12_(p_1: vec2<f32>) -> f32 {
    var p3_: vec3<f32>;

    p3_ = fract((p_1.xyx * 0.1031f));
    let _e6 = p3_;
    let _e7 = p3_;
    let _e8 = p3_;
    p3_ = (_e6 + vec3(dot(_e7, (_e8.yzx + vec3(33.33f)))));
    let _e17 = p3_.x;
    let _e19 = p3_.y;
    let _e22 = p3_.z;
    return fract(((_e17 + _e19) * _e22));
}

fn hash_13_(p_2: vec3<f32>) -> f32 {
    var p3_1: vec3<f32>;

    p3_1 = fract((p_2 * 0.1031f));
    let _e5 = p3_1;
    let _e6 = p3_1;
    let _e7 = p3_1;
    p3_1 = (_e5 + vec3(dot(_e6, (_e7.zyx + vec3(31.32f)))));
    let _e16 = p3_1.x;
    let _e18 = p3_1.y;
    let _e21 = p3_1.z;
    return fract(((_e16 + _e18) * _e21));
}

fn hash_21_(p_3: f32) -> vec2<f32> {
    var p3_2: vec3<f32>;

    p3_2 = fract((vec3(p_3) * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p3_2;
    let _e10 = p3_2;
    let _e11 = p3_2;
    p3_2 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e19 = p3_2;
    let _e21 = p3_2;
    let _e24 = p3_2;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

fn hash_22_(p_4: vec2<f32>) -> vec2<f32> {
    var p3_3: vec3<f32>;

    p3_3 = fract((p_4.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p3_3;
    let _e10 = p3_3;
    let _e11 = p3_3;
    p3_3 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e19 = p3_3;
    let _e21 = p3_3;
    let _e24 = p3_3;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

fn hash_23_(p_5: vec3<f32>) -> vec2<f32> {
    var p3_4: vec3<f32>;

    p3_4 = fract((p_5 * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e8 = p3_4;
    let _e9 = p3_4;
    let _e10 = p3_4;
    p3_4 = (_e8 + vec3(dot(_e9, (_e10.yzx + vec3(33.33f)))));
    let _e18 = p3_4;
    let _e20 = p3_4;
    let _e23 = p3_4;
    return fract(((_e18.xx + _e20.yz) * _e23.zy));
}

fn hash_31_(p_6: f32) -> vec3<f32> {
    var p3_5: vec3<f32>;

    p3_5 = fract((vec3(p_6) * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p3_5;
    let _e10 = p3_5;
    let _e11 = p3_5;
    p3_5 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e19 = p3_5;
    let _e21 = p3_5;
    let _e24 = p3_5;
    return fract(((_e19.xxy + _e21.yzz) * _e24.zyx));
}

fn hash_32_(p_7: vec2<f32>) -> vec3<f32> {
    var p3_6: vec3<f32>;

    p3_6 = fract((p_7.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p3_6;
    let _e10 = p3_6;
    let _e11 = p3_6;
    p3_6 = (_e9 + vec3(dot(_e10, (_e11.yxz + vec3(33.33f)))));
    let _e19 = p3_6;
    let _e21 = p3_6;
    let _e24 = p3_6;
    return fract(((_e19.xxy + _e21.yzz) * _e24.zyx));
}

fn hash_33_(p_8: vec3<f32>) -> vec3<f32> {
    var p3_7: vec3<f32>;

    p3_7 = fract((p_8 * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e8 = p3_7;
    let _e9 = p3_7;
    let _e10 = p3_7;
    p3_7 = (_e8 + vec3(dot(_e9, (_e10.yxz + vec3(33.33f)))));
    let _e18 = p3_7;
    let _e20 = p3_7;
    let _e23 = p3_7;
    return fract(((_e18.xxy + _e20.yxx) * _e23.zyx));
}

fn hash_42_(p_9: vec2<f32>) -> vec4<f32> {
    var p4_: vec4<f32>;

    p4_ = fract((p_9.xyxy * vec4<f32>(0.1031f, 0.103f, 0.0973f, 0.1099f)));
    let _e10 = p4_;
    let _e11 = p4_;
    let _e12 = p4_;
    p4_ = (_e10 + vec4(dot(_e11, (_e12.wzxy + vec4(33.33f)))));
    let _e20 = p4_;
    let _e22 = p4_;
    let _e25 = p4_;
    return fract(((_e20.xxyz + _e22.yzzw) * _e25.zywx));
}

fn hash_pcg(v: u32) -> u32 {
    let state = ((v * 747796405u) + 2891336453u);
    let word = (((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u);
    return ((word >> 22u) ^ word);
}

fn hash_pcg2_(v_1: vec2<u32>) -> vec2<u32> {
    var w: vec2<u32>;

    w = ((v_1 * 1664525u) + vec2(1013904223u));
    let _e9 = w.x;
    let _e11 = w.y;
    w.x = (_e9 + (_e11 * 1664525u));
    let _e17 = w.y;
    let _e19 = w.x;
    w.y = (_e17 + (_e19 * 1664525u));
    let _e23 = w;
    let _e24 = w;
    w = (_e23 ^ (_e24 >> vec2(16u)));
    let _e31 = w.x;
    let _e33 = w.y;
    w.x = (_e31 + (_e33 * 1664525u));
    let _e39 = w.y;
    let _e41 = w.x;
    w.y = (_e39 + (_e41 * 1664525u));
    let _e45 = w;
    let _e46 = w;
    w = (_e45 ^ (_e46 >> vec2(16u)));
    let _e51 = w;
    return _e51;
}

fn hash_cell(c: vec2<i32>) -> f32 {
    let _e2 = hash_pcg2_(bitcast<vec2<u32>>(c));
    return (f32((_e2.x >> 8u)) * 0.000000059604645f);
}

fn hash_pcg3_(v_2: vec3<u32>) -> vec3<u32> {
    var w_1: vec3<u32>;

    w_1 = ((v_2 * 1664525u) + vec3(1013904223u));
    let _e9 = w_1.x;
    let _e11 = w_1.y;
    let _e13 = w_1.z;
    w_1.x = (_e9 + (_e11 * _e13));
    let _e18 = w_1.y;
    let _e20 = w_1.z;
    let _e22 = w_1.x;
    w_1.y = (_e18 + (_e20 * _e22));
    let _e27 = w_1.z;
    let _e29 = w_1.x;
    let _e31 = w_1.y;
    w_1.z = (_e27 + (_e29 * _e31));
    let _e34 = w_1;
    let _e35 = w_1;
    w_1 = (_e34 ^ (_e35 >> vec3(16u)));
    let _e42 = w_1.x;
    let _e44 = w_1.y;
    let _e46 = w_1.z;
    w_1.x = (_e42 + (_e44 * _e46));
    let _e51 = w_1.y;
    let _e53 = w_1.z;
    let _e55 = w_1.x;
    w_1.y = (_e51 + (_e53 * _e55));
    let _e60 = w_1.z;
    let _e62 = w_1.x;
    let _e64 = w_1.y;
    w_1.z = (_e60 + (_e62 * _e64));
    let _e67 = w_1;
    return _e67;
}

fn hash_cell3_(c_1: vec3<i32>) -> vec3<f32> {
    let _e2 = hash_pcg3_(bitcast<vec3<u32>>(c_1));
    return (vec3<f32>((_e2 >> vec3(8u))) * 0.000000059604645f);
}

fn noise_value2_(p_10: vec2<f32>) -> f32 {
    let i_6 = floor(p_10);
    let f = fract(p_10);
    let u = ((f * f) * (vec2(3f) - (2f * f)));
    let _e10 = hash_12_(i_6);
    let _e15 = hash_12_((i_6 + vec2<f32>(1f, 0f)));
    let _e20 = hash_12_((i_6 + vec2<f32>(0f, 1f)));
    let _e25 = hash_12_((i_6 + vec2<f32>(1f, 1f)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

fn noise_value3_(p_11: vec3<f32>) -> f32 {
    let i_7 = floor(p_11);
    let f_1 = fract(p_11);
    let u_1 = ((f_1 * f_1) * (vec3(3f) - (2f * f_1)));
    let _e10 = hash_13_(i_7);
    let _e16 = hash_13_((i_7 + vec3<f32>(1f, 0f, 0f)));
    let a_1 = mix(_e10, _e16, u_1.x);
    let _e24 = hash_13_((i_7 + vec3<f32>(0f, 1f, 0f)));
    let _e30 = hash_13_((i_7 + vec3<f32>(1f, 1f, 0f)));
    let b_1 = mix(_e24, _e30, u_1.x);
    let _e38 = hash_13_((i_7 + vec3<f32>(0f, 0f, 1f)));
    let _e44 = hash_13_((i_7 + vec3<f32>(1f, 0f, 1f)));
    let c_6 = mix(_e38, _e44, u_1.x);
    let _e52 = hash_13_((i_7 + vec3<f32>(0f, 1f, 1f)));
    let _e58 = hash_13_((i_7 + vec3<f32>(1f, 1f, 1f)));
    let d = mix(_e52, _e58, u_1.x);
    return mix(mix(a_1, b_1, u_1.y), mix(c_6, d, u_1.y), u_1.z);
}

fn noise_grad2_(i: vec2<f32>) -> vec2<f32> {
    let _e1 = hash_12_(i);
    let a_2 = (_e1 * 6.2831855f);
    return vec2<f32>(cos(a_2), sin(a_2));
}

fn noise_gradient2_(p_12: vec2<f32>) -> f32 {
    let i_8 = floor(p_12);
    let f_2 = fract(p_12);
    let u_2 = (((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = noise_grad2_(i_8);
    let a_3 = dot(_e15, f_2);
    let _e21 = noise_grad2_((i_8 + vec2<f32>(1f, 0f)));
    let b_2 = dot(_e21, (f_2 - vec2<f32>(1f, 0f)));
    let _e31 = noise_grad2_((i_8 + vec2<f32>(0f, 1f)));
    let c_7 = dot(_e31, (f_2 - vec2<f32>(0f, 1f)));
    let _e41 = noise_grad2_((i_8 + vec2<f32>(1f, 1f)));
    let d_1 = dot(_e41, (f_2 - vec2<f32>(1f, 1f)));
    return (1.4142137f * mix(mix(a_3, b_2, u_2.x), mix(c_7, d_1, u_2.x), u_2.y));
}

fn noise_grad3_(i_1: vec3<f32>) -> vec3<f32> {
    let _e1 = hash_33_(i_1);
    return normalize((((_e1 * 2f) - vec3(1f)) + vec3(0.0001f)));
}

fn noise_gradient3_(p_13: vec3<f32>) -> f32 {
    let i_9 = floor(p_13);
    let f_3 = fract(p_13);
    let u_3 = (((f_3 * f_3) * f_3) * ((f_3 * ((f_3 * 6f) - vec3(15f))) + vec3(10f)));
    let _e15 = noise_grad3_(i_9);
    let _e22 = noise_grad3_((i_9 + vec3<f32>(1f, 0f, 0f)));
    let a_4 = mix(dot(_e15, f_3), dot(_e22, (f_3 - vec3<f32>(1f, 0f, 0f))), u_3.x);
    let _e36 = noise_grad3_((i_9 + vec3<f32>(0f, 1f, 0f)));
    let _e48 = noise_grad3_((i_9 + vec3<f32>(1f, 1f, 0f)));
    let b_3 = mix(dot(_e36, (f_3 - vec3<f32>(0f, 1f, 0f))), dot(_e48, (f_3 - vec3<f32>(1f, 1f, 0f))), u_3.x);
    let _e62 = noise_grad3_((i_9 + vec3<f32>(0f, 0f, 1f)));
    let _e74 = noise_grad3_((i_9 + vec3<f32>(1f, 0f, 1f)));
    let c_8 = mix(dot(_e62, (f_3 - vec3<f32>(0f, 0f, 1f))), dot(_e74, (f_3 - vec3<f32>(1f, 0f, 1f))), u_3.x);
    let _e88 = noise_grad3_((i_9 + vec3<f32>(0f, 1f, 1f)));
    let _e100 = noise_grad3_((i_9 + vec3<f32>(1f, 1f, 1f)));
    let d_2 = mix(dot(_e88, (f_3 - vec3<f32>(0f, 1f, 1f))), dot(_e100, (f_3 - vec3<f32>(1f, 1f, 1f))), u_3.x);
    return (1.1547005f * mix(mix(a_4, b_3, u_3.y), mix(c_8, d_2, u_3.y), u_3.z));
}

fn noise_octave2_(p_14: vec2<f32>) -> vec2<f32> {
    return ((vec2<f32>(((1.6f * p_14.x) - (1.2f * p_14.y)), ((1.2f * p_14.x) + (1.6f * p_14.y))) * 1.015f) + vec2(17.1f));
}

fn noise_fbm2_(p_15: vec2<f32>, octaves: i32) -> f32 {
    var q_1: vec2<f32>;
    var s: f32 = 0f;
    var w_2: f32 = 0.5f;
    var sum: f32 = 0f;
    var i_2: i32 = 0i;

    q_1 = p_15;
    loop {
        let _e11 = i_2;
        if (_e11 < octaves) {
        } else {
            break;
        }
        {
            let _e13 = w_2;
            let _e14 = q_1;
            let _e15 = noise_gradient2_(_e14);
            let _e17 = s;
            s = (_e17 + (_e13 * _e15));
            let _e19 = w_2;
            let _e20 = sum;
            sum = (_e20 + _e19);
            let _e22 = q_1;
            let _e23 = noise_octave2_(_e22);
            q_1 = _e23;
            let _e25 = w_2;
            w_2 = (_e25 * 0.5f);
        }
        continuing {
            let _e28 = i_2;
            i_2 = (_e28 + 1i);
        }
    }
    let _e30 = s;
    let _e31 = sum;
    return (_e30 / max(_e31, 0.000001f));
}

fn noise_fbm3_(p_16: vec3<f32>, octaves_1: i32) -> f32 {
    var q_2: vec3<f32>;
    var s_1: f32 = 0f;
    var w_3: f32 = 0.5f;
    var sum_1: f32 = 0f;
    var i_3: i32 = 0i;

    q_2 = p_16;
    loop {
        let _e11 = i_3;
        if (_e11 < octaves_1) {
        } else {
            break;
        }
        {
            let _e13 = w_3;
            let _e14 = q_2;
            let _e15 = noise_gradient3_(_e14);
            let _e17 = s_1;
            s_1 = (_e17 + (_e13 * _e15));
            let _e19 = w_3;
            let _e20 = sum_1;
            sum_1 = (_e20 + _e19);
            let _e22 = q_2;
            let _e24 = noise_octave2_(_e22.xy);
            let _e26 = q_2.z;
            q_2 = vec3<f32>(_e24, ((_e26 * 2.03f) + 11.3f));
            let _e33 = w_3;
            w_3 = (_e33 * 0.5f);
        }
        continuing {
            let _e36 = i_3;
            i_3 = (_e36 + 1i);
        }
    }
    let _e38 = s_1;
    let _e39 = sum_1;
    return (_e38 / max(_e39, 0.000001f));
}

fn noise_fbmValue2_(p_17: vec2<f32>, octaves_2: i32) -> f32 {
    var q_3: vec2<f32>;
    var s_2: f32 = 0f;
    var w_4: f32 = 0.5f;
    var sum_2: f32 = 0f;
    var i_4: i32 = 0i;

    q_3 = p_17;
    loop {
        let _e11 = i_4;
        if (_e11 < octaves_2) {
        } else {
            break;
        }
        {
            let _e13 = w_4;
            let _e14 = q_3;
            let _e15 = noise_value2_(_e14);
            let _e17 = s_2;
            s_2 = (_e17 + (_e13 * _e15));
            let _e19 = w_4;
            let _e20 = sum_2;
            sum_2 = (_e20 + _e19);
            let _e22 = q_3;
            let _e23 = noise_octave2_(_e22);
            q_3 = _e23;
            let _e25 = w_4;
            w_4 = (_e25 * 0.5f);
        }
        continuing {
            let _e28 = i_4;
            i_4 = (_e28 + 1i);
        }
    }
    let _e30 = s_2;
    let _e31 = sum_2;
    return (_e30 / max(_e31, 0.000001f));
}

fn noise_ridged2_(p_18: vec2<f32>, octaves_3: i32) -> f32 {
    var q_4: vec2<f32>;
    var s_3: f32 = 0f;
    var w_5: f32 = 0.5f;
    var sum_3: f32 = 0f;
    var i_5: i32 = 0i;

    q_4 = p_18;
    loop {
        let _e11 = i_5;
        if (_e11 < octaves_3) {
        } else {
            break;
        }
        {
            let _e13 = q_4;
            let _e14 = noise_gradient2_(_e13);
            let n_1 = (1f - abs(_e14));
            let _e18 = w_5;
            let _e21 = s_3;
            s_3 = (_e21 + ((_e18 * n_1) * n_1));
            let _e23 = w_5;
            let _e24 = sum_3;
            sum_3 = (_e24 + _e23);
            let _e26 = q_4;
            let _e27 = noise_octave2_(_e26);
            q_4 = _e27;
            let _e29 = w_5;
            w_5 = (_e29 * 0.5f);
        }
        continuing {
            let _e32 = i_5;
            i_5 = (_e32 + 1i);
        }
    }
    let _e34 = s_3;
    let _e35 = sum_3;
    return (_e34 / max(_e35, 0.000001f));
}

fn noise_warp2_(p_19: vec2<f32>, octaves_4: i32) -> vec2<f32> {
    let _e2 = noise_fbm2_(p_19, octaves_4);
    let _e7 = noise_fbm2_((p_19 + vec2<f32>(5.2f, 1.3f)), octaves_4);
    return vec2<f32>(_e2, _e7);
}

fn noise_cellValue2_(p_20: vec2<f32>) -> f32 {
    let i_10 = floor(p_20);
    let f_4 = fract(p_20);
    let u_4 = ((f_4 * f_4) * (vec2(3f) - (2f * f_4)));
    let c_9 = vec2<i32>(i_10);
    let _e11 = hash_cell(c_9);
    let _e16 = hash_cell((c_9 + vec2<i32>(1i, 0i)));
    let _e21 = hash_cell((c_9 + vec2<i32>(0i, 1i)));
    let _e26 = hash_cell((c_9 + vec2<i32>(1i, 1i)));
    return mix(mix(_e11, _e16, u_4.x), mix(_e21, _e26, u_4.x), u_4.y);
}

fn noise_cellValue3_(p_21: vec3<f32>) -> f32 {
    let i_11 = floor(p_21);
    let f_5 = fract(p_21);
    let u_5 = ((f_5 * f_5) * (vec3(3f) - (2f * f_5)));
    let c_10 = vec3<i32>(i_11);
    let _e11 = hash_cell3_(c_10);
    let _e18 = hash_cell3_((c_10 + vec3<i32>(1i, 0i, 0i)));
    let a_5 = mix(_e11.x, _e18.x, u_5.x);
    let _e27 = hash_cell3_((c_10 + vec3<i32>(0i, 1i, 0i)));
    let _e34 = hash_cell3_((c_10 + vec3<i32>(1i, 1i, 0i)));
    let b_4 = mix(_e27.x, _e34.x, u_5.x);
    let _e43 = hash_cell3_((c_10 + vec3<i32>(0i, 0i, 1i)));
    let _e50 = hash_cell3_((c_10 + vec3<i32>(1i, 0i, 1i)));
    let c2_ = mix(_e43.x, _e50.x, u_5.x);
    let _e59 = hash_cell3_((c_10 + vec3<i32>(0i, 1i, 1i)));
    let _e66 = hash_cell3_((c_10 + vec3<i32>(1i, 1i, 1i)));
    let d_3 = mix(_e59.x, _e66.x, u_5.x);
    return mix(mix(a_5, b_4, u_5.y), mix(c2_, d_3, u_5.y), u_5.z);
}

fn noise_cellGrad2_(c_2: vec2<i32>) -> vec2<f32> {
    let _e1 = hash_cell(c_2);
    let a_6 = (_e1 * 6.2831855f);
    return vec2<f32>(cos(a_6), sin(a_6));
}

fn noise_cellGradient2_(p_22: vec2<f32>) -> f32 {
    let i_12 = floor(p_22);
    let f_6 = fract(p_22);
    let u_6 = (((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6f) - vec2(15f))) + vec2(10f)));
    let c_11 = vec2<i32>(i_12);
    let _e16 = noise_cellGrad2_(c_11);
    let a_7 = dot(_e16, f_6);
    let _e22 = noise_cellGrad2_((c_11 + vec2<i32>(1i, 0i)));
    let b_5 = dot(_e22, (f_6 - vec2<f32>(1f, 0f)));
    let _e32 = noise_cellGrad2_((c_11 + vec2<i32>(0i, 1i)));
    let c2_1 = dot(_e32, (f_6 - vec2<f32>(0f, 1f)));
    let _e42 = noise_cellGrad2_((c_11 + vec2<i32>(1i, 1i)));
    let d_4 = dot(_e42, (f_6 - vec2<f32>(1f, 1f)));
    return (1.4142137f * mix(mix(a_7, b_5, u_6.x), mix(c2_1, d_4, u_6.x), u_6.y));
}

fn noise_cellGrad3_(c_3: vec3<i32>) -> vec3<f32> {
    let _e1 = hash_cell3_(c_3);
    return normalize((((_e1 * 2f) - vec3(1f)) + vec3(0.0001f)));
}

fn noise_cellGradient3_(p_23: vec3<f32>) -> f32 {
    let i_13 = floor(p_23);
    let f_7 = fract(p_23);
    let u_7 = (((f_7 * f_7) * f_7) * ((f_7 * ((f_7 * 6f) - vec3(15f))) + vec3(10f)));
    let c_12 = vec3<i32>(i_13);
    let _e16 = noise_cellGrad3_(c_12);
    let _e23 = noise_cellGrad3_((c_12 + vec3<i32>(1i, 0i, 0i)));
    let a_8 = mix(dot(_e16, f_7), dot(_e23, (f_7 - vec3<f32>(1f, 0f, 0f))), u_7.x);
    let _e37 = noise_cellGrad3_((c_12 + vec3<i32>(0i, 1i, 0i)));
    let _e49 = noise_cellGrad3_((c_12 + vec3<i32>(1i, 1i, 0i)));
    let b_6 = mix(dot(_e37, (f_7 - vec3<f32>(0f, 1f, 0f))), dot(_e49, (f_7 - vec3<f32>(1f, 1f, 0f))), u_7.x);
    let _e63 = noise_cellGrad3_((c_12 + vec3<i32>(0i, 0i, 1i)));
    let _e75 = noise_cellGrad3_((c_12 + vec3<i32>(1i, 0i, 1i)));
    let c2_2 = mix(dot(_e63, (f_7 - vec3<f32>(0f, 0f, 1f))), dot(_e75, (f_7 - vec3<f32>(1f, 0f, 1f))), u_7.x);
    let _e89 = noise_cellGrad3_((c_12 + vec3<i32>(0i, 1i, 1i)));
    let _e101 = noise_cellGrad3_((c_12 + vec3<i32>(1i, 1i, 1i)));
    let d_5 = mix(dot(_e89, (f_7 - vec3<f32>(0f, 1f, 1f))), dot(_e101, (f_7 - vec3<f32>(1f, 1f, 1f))), u_7.x);
    return (1.1547005f * mix(mix(a_8, b_6, u_7.y), mix(c2_2, d_5, u_7.y), u_7.z));
}

fn color_toLinear(srgb: vec3<f32>) -> vec3<f32> {
    let c_13 = clamp(srgb, vec3(0f), vec3(1f));
    return select(pow(((c_13 + vec3(0.055f)) / vec3(1.055f)), vec3(2.4f)), (c_13 / vec3(12.92f)), (c_13 <= vec3(0.04045f)));
}

fn color_toSRGB(linear: vec3<f32>) -> vec3<f32> {
    let c_14 = clamp(linear, vec3(0f), vec3(1f));
    return select(((1.055f * pow(c_14, vec3(0.41666666f))) - vec3(0.055f)), (c_14 * 12.92f), (c_14 <= vec3(0.0031308f)));
}

fn color_luminance(c_4: vec3<f32>) -> f32 {
    return dot(c_4, vec3<f32>(0.2126f, 0.7152f, 0.0722f));
}

fn color_toOKLab(c_5: vec3<f32>) -> vec3<f32> {
    var l: f32;
    var m: f32;
    var s_4: f32;

    l = (((0.41222146f * c_5.x) + (0.53633255f * c_5.y)) + (0.051445995f * c_5.z));
    m = (((0.2119035f * c_5.x) + (0.6806995f * c_5.y)) + (0.10739696f * c_5.z));
    s_4 = (((0.08830246f * c_5.x) + (0.28171885f * c_5.y)) + (0.6299787f * c_5.z));
    let _e37 = l;
    let _e39 = l;
    l = (sign(_e37) * pow(abs(_e39), 0.33333334f));
    let _e44 = m;
    let _e46 = m;
    m = (sign(_e44) * pow(abs(_e46), 0.33333334f));
    let _e51 = s_4;
    let _e53 = s_4;
    s_4 = (sign(_e51) * pow(abs(_e53), 0.33333334f));
    let _e58 = l;
    let _e61 = m;
    let _e65 = s_4;
    let _e69 = l;
    let _e72 = m;
    let _e76 = s_4;
    let _e80 = l;
    let _e83 = m;
    let _e87 = s_4;
    return vec3<f32>((((0.21045426f * _e58) + (0.7936178f * _e61)) - (0.004072047f * _e65)), (((1.9779985f * _e69) - (2.4285922f * _e72)) + (0.4505937f * _e76)), (((0.025904037f * _e80) + (0.78277177f * _e83)) - (0.80867577f * _e87)));
}

fn color_fromOKLab(lab: vec3<f32>) -> vec3<f32> {
    var l_1: f32;
    var m_1: f32;
    var s_5: f32;

    l_1 = ((lab.x + (0.39633778f * lab.y)) + (0.21580376f * lab.z));
    m_1 = ((lab.x - (0.105561346f * lab.y)) - (0.06385417f * lab.z));
    s_5 = ((lab.x - (0.08948418f * lab.y)) - (1.2914855f * lab.z));
    let _e31 = l_1;
    let _e32 = l_1;
    let _e34 = l_1;
    l_1 = ((_e31 * _e32) * _e34);
    let _e36 = m_1;
    let _e37 = m_1;
    let _e39 = m_1;
    m_1 = ((_e36 * _e37) * _e39);
    let _e41 = s_5;
    let _e42 = s_5;
    let _e44 = s_5;
    s_5 = ((_e41 * _e42) * _e44);
    let _e46 = l_1;
    let _e49 = m_1;
    let _e53 = s_5;
    let _e57 = l_1;
    let _e60 = m_1;
    let _e64 = s_5;
    let _e68 = l_1;
    let _e71 = m_1;
    let _e75 = s_5;
    return vec3<f32>((((4.0767417f * _e46) - (3.3077116f * _e49)) + (0.23096994f * _e53)), (((-1.268438f * _e57) + (2.6097574f * _e60)) - (0.34131938f * _e64)), (((-0.0041960864f * _e68) - (0.7034186f * _e71)) + (1.7076147f * _e75)));
}

fn color_mixOKLab(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    let _e3 = color_toOKLab(a);
    let _e4 = color_toOKLab(b);
    let _e6 = color_fromOKLab(mix(_e3, _e4, t));
    return _e6;
}

fn td_band(k: f32, n: f32, top: vec3<f32>, bottom: vec3<f32>) -> vec3<f32> {
    let _e10 = color_mixOKLab(top, bottom, saturate((k / max((n - 1f), 1f))));
    return _e10;
}

fn shade(uv: vec2<f32>) -> vec4<f32> {
    var v_3: f32;
    var colour: vec3<f32>;

    let _e4 = frame.resolution.x;
    let _e8 = frame.resolution.y;
    let aspect = (_e4 / max(_e8, 1f));
    let p_24 = vec2<f32>(((uv.x - 0.5f) * aspect), (uv.y - 0.5f));
    let _e22 = params.phase;
    let a_9 = (_e22 * TD_TAU);
    let drift = (0.45f * vec2<f32>(cos(a_9), sin(a_9)));
    let _e32 = params.wobble;
    let _e39 = params.seed;
    let _e45 = noise_gradient2_((((p_24 * 2.2f) + (_e39.xy * 37f)) + drift));
    let bend = ((_e32 * 0.22f) * _e45);
    let _e50 = params.tilt;
    v_3 = (uv.y + ((_e50 * 0.6f) * (uv.x - 0.5f)));
    let _e61 = params.shape;
    if (_e61 >= 0.5f) {
        v_3 = (length(p_24) * 1.4f);
    }
    let _e67 = v_3;
    v_3 = saturate((_e67 + bend));
    let _e72 = params.bands;
    let n_2 = max(_e72, 2f);
    let _e75 = v_3;
    let f_8 = (_e75 * n_2);
    let k_1 = min(floor(f_8), (n_2 - 1f));
    let into = (f_8 - k_1);
    let _e84 = params.top;
    let _e86 = color_toLinear(_e84.xyz);
    let _e89 = params.bottom;
    let _e91 = color_toLinear(_e89.xyz);
    let _e92 = td_band(k_1, n_2, _e86, _e91);
    colour = _e92;
    let _e97 = frame.resolution.y;
    let px = (n_2 / max(_e97, 1f));
    let _e105 = td_band(max((k_1 - 1f), 0f), n_2, _e86, _e91);
    let _e106 = colour;
    colour = mix(_e105, _e106, smoothstep(0f, (px * 1.5f), into));
    let _e112 = colour;
    let _e115 = params.lift;
    colour = (_e112 * (1f - (((_e115 * 0.32f) * exp((-(into) * 7f))) * step(0.5f, k_1))));
    let _e131 = params.grain;
    if (_e131 > 0.5f) {
        let _e134 = colour;
        let _e137 = frame.resolution;
        let _e141 = params.seed;
        let _e146 = hash_12_(((uv * _e137) + (_e141.zw * 91f)));
        colour = (_e134 + vec3(((_e146 - 0.5f) * 0.03f)));
    }
    let _e153 = colour;
    let _e154 = color_toSRGB(_e153);
    return vec4<f32>(_e154, 1f);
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

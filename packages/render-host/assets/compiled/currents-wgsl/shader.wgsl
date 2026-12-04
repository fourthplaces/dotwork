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
    tilt: f32,
    fov: f32,
    flow: f32,
    lines: f32,
    duty: f32,
    wake: f32,
    swirl: f32,
    fold: f32,
    islands: f32,
    reach: f32,
    bend: f32,
    speed: f32,
    seed: vec4<f32>,
    ballX: f32,
    ballY: f32,
    ballSize: f32,
    pool: f32,
    chrome: vec4<f32>,
    stream: f32,
    _pad0_: f32,
    _pad1_: f32,
    _pad2_: f32,
    hot1_: vec4<f32>,
    hot2_: vec4<f32>,
    hot3_: vec4<f32>,
    ink: vec4<f32>,
    deep: vec4<f32>,
    far: vec4<f32>,
    gap: vec4<f32>,
    relief: f32,
    gloss: f32,
    grain: f32,
    dusk: f32,
    stir: f32,
    _pad3_: f32,
    _pad4_: f32,
    _pad5_: f32,
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

const CURRENTS_PI: f32 = 3.1415927f;
const CURRENTS_EYE: vec3<f32> = vec3<f32>(0f, 1f, 0f);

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
    let a = mix(_e10, _e16, u_1.x);
    let _e24 = hash_13_((i_7 + vec3<f32>(0f, 1f, 0f)));
    let _e30 = hash_13_((i_7 + vec3<f32>(1f, 1f, 0f)));
    let b = mix(_e24, _e30, u_1.x);
    let _e38 = hash_13_((i_7 + vec3<f32>(0f, 0f, 1f)));
    let _e44 = hash_13_((i_7 + vec3<f32>(1f, 0f, 1f)));
    let c_4 = mix(_e38, _e44, u_1.x);
    let _e52 = hash_13_((i_7 + vec3<f32>(0f, 1f, 1f)));
    let _e58 = hash_13_((i_7 + vec3<f32>(1f, 1f, 1f)));
    let d = mix(_e52, _e58, u_1.x);
    return mix(mix(a, b, u_1.y), mix(c_4, d, u_1.y), u_1.z);
}

fn noise_grad2_(i: vec2<f32>) -> vec2<f32> {
    let _e1 = hash_12_(i);
    let a_1 = (_e1 * 6.2831855f);
    return vec2<f32>(cos(a_1), sin(a_1));
}

fn noise_gradient2_(p_12: vec2<f32>) -> f32 {
    let i_8 = floor(p_12);
    let f_2 = fract(p_12);
    let u_2 = (((f_2 * f_2) * f_2) * ((f_2 * ((f_2 * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = noise_grad2_(i_8);
    let a_2 = dot(_e15, f_2);
    let _e21 = noise_grad2_((i_8 + vec2<f32>(1f, 0f)));
    let b_1 = dot(_e21, (f_2 - vec2<f32>(1f, 0f)));
    let _e31 = noise_grad2_((i_8 + vec2<f32>(0f, 1f)));
    let c_5 = dot(_e31, (f_2 - vec2<f32>(0f, 1f)));
    let _e41 = noise_grad2_((i_8 + vec2<f32>(1f, 1f)));
    let d_1 = dot(_e41, (f_2 - vec2<f32>(1f, 1f)));
    return (1.4142137f * mix(mix(a_2, b_1, u_2.x), mix(c_5, d_1, u_2.x), u_2.y));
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
    let a_3 = mix(dot(_e15, f_3), dot(_e22, (f_3 - vec3<f32>(1f, 0f, 0f))), u_3.x);
    let _e36 = noise_grad3_((i_9 + vec3<f32>(0f, 1f, 0f)));
    let _e48 = noise_grad3_((i_9 + vec3<f32>(1f, 1f, 0f)));
    let b_2 = mix(dot(_e36, (f_3 - vec3<f32>(0f, 1f, 0f))), dot(_e48, (f_3 - vec3<f32>(1f, 1f, 0f))), u_3.x);
    let _e62 = noise_grad3_((i_9 + vec3<f32>(0f, 0f, 1f)));
    let _e74 = noise_grad3_((i_9 + vec3<f32>(1f, 0f, 1f)));
    let c_6 = mix(dot(_e62, (f_3 - vec3<f32>(0f, 0f, 1f))), dot(_e74, (f_3 - vec3<f32>(1f, 0f, 1f))), u_3.x);
    let _e88 = noise_grad3_((i_9 + vec3<f32>(0f, 1f, 1f)));
    let _e100 = noise_grad3_((i_9 + vec3<f32>(1f, 1f, 1f)));
    let d_2 = mix(dot(_e88, (f_3 - vec3<f32>(0f, 1f, 1f))), dot(_e100, (f_3 - vec3<f32>(1f, 1f, 1f))), u_3.x);
    return (1.1547005f * mix(mix(a_3, b_2, u_3.y), mix(c_6, d_2, u_3.y), u_3.z));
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
            let n = (1f - abs(_e14));
            let _e18 = w_5;
            let _e21 = s_3;
            s_3 = (_e21 + ((_e18 * n) * n));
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
    let c_7 = vec2<i32>(i_10);
    let _e11 = hash_cell(c_7);
    let _e16 = hash_cell((c_7 + vec2<i32>(1i, 0i)));
    let _e21 = hash_cell((c_7 + vec2<i32>(0i, 1i)));
    let _e26 = hash_cell((c_7 + vec2<i32>(1i, 1i)));
    return mix(mix(_e11, _e16, u_4.x), mix(_e21, _e26, u_4.x), u_4.y);
}

fn noise_cellValue3_(p_21: vec3<f32>) -> f32 {
    let i_11 = floor(p_21);
    let f_5 = fract(p_21);
    let u_5 = ((f_5 * f_5) * (vec3(3f) - (2f * f_5)));
    let c_8 = vec3<i32>(i_11);
    let _e11 = hash_cell3_(c_8);
    let _e18 = hash_cell3_((c_8 + vec3<i32>(1i, 0i, 0i)));
    let a_4 = mix(_e11.x, _e18.x, u_5.x);
    let _e27 = hash_cell3_((c_8 + vec3<i32>(0i, 1i, 0i)));
    let _e34 = hash_cell3_((c_8 + vec3<i32>(1i, 1i, 0i)));
    let b_3 = mix(_e27.x, _e34.x, u_5.x);
    let _e43 = hash_cell3_((c_8 + vec3<i32>(0i, 0i, 1i)));
    let _e50 = hash_cell3_((c_8 + vec3<i32>(1i, 0i, 1i)));
    let c2_ = mix(_e43.x, _e50.x, u_5.x);
    let _e59 = hash_cell3_((c_8 + vec3<i32>(0i, 1i, 1i)));
    let _e66 = hash_cell3_((c_8 + vec3<i32>(1i, 1i, 1i)));
    let d_3 = mix(_e59.x, _e66.x, u_5.x);
    return mix(mix(a_4, b_3, u_5.y), mix(c2_, d_3, u_5.y), u_5.z);
}

fn noise_cellGrad2_(c_2: vec2<i32>) -> vec2<f32> {
    let _e1 = hash_cell(c_2);
    let a_5 = (_e1 * 6.2831855f);
    return vec2<f32>(cos(a_5), sin(a_5));
}

fn noise_cellGradient2_(p_22: vec2<f32>) -> f32 {
    let i_12 = floor(p_22);
    let f_6 = fract(p_22);
    let u_6 = (((f_6 * f_6) * f_6) * ((f_6 * ((f_6 * 6f) - vec2(15f))) + vec2(10f)));
    let c_9 = vec2<i32>(i_12);
    let _e16 = noise_cellGrad2_(c_9);
    let a_6 = dot(_e16, f_6);
    let _e22 = noise_cellGrad2_((c_9 + vec2<i32>(1i, 0i)));
    let b_4 = dot(_e22, (f_6 - vec2<f32>(1f, 0f)));
    let _e32 = noise_cellGrad2_((c_9 + vec2<i32>(0i, 1i)));
    let c2_1 = dot(_e32, (f_6 - vec2<f32>(0f, 1f)));
    let _e42 = noise_cellGrad2_((c_9 + vec2<i32>(1i, 1i)));
    let d_4 = dot(_e42, (f_6 - vec2<f32>(1f, 1f)));
    return (1.4142137f * mix(mix(a_6, b_4, u_6.x), mix(c2_1, d_4, u_6.x), u_6.y));
}

fn noise_cellGrad3_(c_3: vec3<i32>) -> vec3<f32> {
    let _e1 = hash_cell3_(c_3);
    return normalize((((_e1 * 2f) - vec3(1f)) + vec3(0.0001f)));
}

fn noise_cellGradient3_(p_23: vec3<f32>) -> f32 {
    let i_13 = floor(p_23);
    let f_7 = fract(p_23);
    let u_7 = (((f_7 * f_7) * f_7) * ((f_7 * ((f_7 * 6f) - vec3(15f))) + vec3(10f)));
    let c_10 = vec3<i32>(i_13);
    let _e16 = noise_cellGrad3_(c_10);
    let _e23 = noise_cellGrad3_((c_10 + vec3<i32>(1i, 0i, 0i)));
    let a_7 = mix(dot(_e16, f_7), dot(_e23, (f_7 - vec3<f32>(1f, 0f, 0f))), u_7.x);
    let _e37 = noise_cellGrad3_((c_10 + vec3<i32>(0i, 1i, 0i)));
    let _e49 = noise_cellGrad3_((c_10 + vec3<i32>(1i, 1i, 0i)));
    let b_5 = mix(dot(_e37, (f_7 - vec3<f32>(0f, 1f, 0f))), dot(_e49, (f_7 - vec3<f32>(1f, 1f, 0f))), u_7.x);
    let _e63 = noise_cellGrad3_((c_10 + vec3<i32>(0i, 0i, 1i)));
    let _e75 = noise_cellGrad3_((c_10 + vec3<i32>(1i, 0i, 1i)));
    let c2_2 = mix(dot(_e63, (f_7 - vec3<f32>(0f, 0f, 1f))), dot(_e75, (f_7 - vec3<f32>(1f, 0f, 1f))), u_7.x);
    let _e89 = noise_cellGrad3_((c_10 + vec3<i32>(0i, 1i, 1i)));
    let _e101 = noise_cellGrad3_((c_10 + vec3<i32>(1i, 1i, 1i)));
    let d_5 = mix(dot(_e89, (f_7 - vec3<f32>(0f, 1f, 1f))), dot(_e101, (f_7 - vec3<f32>(1f, 1f, 1f))), u_7.x);
    return (1.1547005f * mix(mix(a_7, b_5, u_7.y), mix(c2_2, d_5, u_7.y), u_7.z));
}

fn curr_ray_through(uv: vec2<f32>) -> vec3<f32> {
    let _e3 = params.tilt;
    let t = radians(_e3);
    let forward = vec3<f32>(0f, -(sin(t)), cos(t));
    let up = vec3<f32>(0f, cos(t), sin(t));
    let _e16 = params.fov;
    let k = tan((radians(_e16) * 0.5f));
    let _e24 = frame.resolution.x;
    let _e28 = frame.resolution.y;
    let aspect = (_e24 / max(_e28, 1f));
    let s_4 = vec2<f32>((((uv.x - 0.5f) * 2f) * aspect), ((0.5f - uv.y) * 2f));
    return normalize((forward + (k * ((s_4.x * vec3<f32>(1f, 0f, 0f)) + (s_4.y * up)))));
}

fn curr_on_plane(origin: vec3<f32>, dir: vec3<f32>) -> vec2<f32> {
    let denom = select(dir.y, -0.0001f, (abs(dir.y) < 0.0001f));
    let hit = (origin + (dir * (-(origin.y) / denom)));
    return vec2<f32>(hit.x, hit.z);
}

fn curr_stream_at(p_24: vec2<f32>, ball: vec2<f32>, drift_t: f32) -> vec2<f32> {
    var along: f32;
    var across: f32;
    var psi: f32;

    let _e5 = params.flow;
    let a_8 = radians(_e5);
    let f_8 = vec2<f32>(sin(a_8), -(cos(a_8)));
    let n_1 = vec2<f32>(-(f_8.y), f_8.x);
    let q_5 = (p_24 - ball);
    along = dot(q_5, f_8);
    across = dot(q_5, n_1);
    let _e22 = params.pool;
    let _e25 = params.ballSize;
    let rb = max((_e22 * _e25), 0.001f);
    let _e31 = along;
    let _e32 = across;
    let _e39 = params.reach;
    let env_a = smoothstep(-0.12f, 0.5f, ((_e31 + (0.12f * abs(_e32))) + _e39));
    let env_1 = (env_a * ((smoothstep(0.9f, 1.7f, (length(q_5) / rb)) * 0.9f) + 0.1f));
    let _e52 = along;
    let _e56 = across;
    let _e60 = params.swirl;
    let _e64 = params.seed;
    let w_6 = ((vec2<f32>(((_e52 * 0.62f) - drift_t), _e56) * _e60) + (_e64.zw * 91f));
    let _e75 = noise_fbm2_(((w_6 * 0.8f) + vec2(11.3f)), 3i);
    let _e82 = noise_fbm2_(((w_6 * 0.8f) - vec2(7.9f)), 3i);
    let warp = vec2<f32>(_e75, _e82);
    let _e86 = params.fold;
    let w2_ = (w_6 + ((_e86 * 2.2f) * warp));
    let _e95 = noise_fbm2_((w2_ + vec2(3.1f)), 4i);
    let _e100 = noise_fbm2_((w2_ - vec2(5.7f)), 4i);
    let push = vec2<f32>(_e95, _e100);
    let _e104 = params.wake;
    let _e107 = params.stir;
    let amount = ((_e104 * _e107) * env_1);
    let _e110 = along;
    along = (_e110 + ((amount * 1.6f) * push.x));
    let _e116 = across;
    across = (_e116 + ((amount * 2.2f) * push.y));
    let _e122 = along;
    let _e123 = along;
    let _e125 = across;
    let _e126 = across;
    let r2_ = ((_e122 * _e123) + (_e125 * _e126));
    let _e129 = across;
    psi = (_e129 * (1f - ((rb * rb) / max(r2_, (rb * rb)))));
    let _e140 = params.seed;
    let s0_ = (_e140.xy * 37f);
    let _e144 = psi;
    let _e147 = params.bend;
    let _e153 = noise_gradient2_(((q_5 * 0.9f) + s0_));
    let _e157 = noise_gradient2_(((q_5 * 2.1f) - s0_));
    psi = (_e144 + ((_e147 * 0.5f) * (_e153 + (0.5f * _e157))));
    let _e163 = psi;
    let _e166 = params.islands;
    let _e173 = noise_gradient2_(((w2_ * 1.3f) + vec2(9f)));
    psi = (_e163 + ((amount * _e166) * _e173));
    let _e176 = psi;
    return vec2<f32>(_e176, dot(q_5, f_8));
}

fn curr_hot_color(along_1: f32) -> vec3<f32> {
    let _e3 = params.hot1_;
    let _e7 = params.hot2_;
    let c_11 = mix(_e3.xyz, _e7.xyz, smoothstep(-0.55f, -0.02f, along_1));
    let _e15 = params.hot3_;
    return mix(c_11, _e15.xyz, smoothstep(0.08f, 0.42f, along_1));
}

fn curr_plane_color(pa: vec2<f32>, aa: f32, g: vec2<f32>, aa_psi: f32, depth: f32) -> vec3<f32> {
    var mask: f32;
    var line: vec3<f32>;
    var col: vec3<f32>;

    let psi_1 = pa.x;
    let _e8 = params.lines;
    let c_12 = (psi_1 * _e8);
    let f_9 = fract(c_12);
    let _e13 = params.duty;
    let u_8 = clamp((f_9 / max(_e13, 0.01f)), 0f, 1f);
    let _e26 = params.duty;
    let _e29 = params.duty;
    mask = (smoothstep(0f, max(aa, 0.0001f), f_9) - smoothstep(_e26, (_e29 + max(aa, 0.0001f)), f_9));
    let _e36 = mask;
    let _e39 = params.duty;
    mask = mix(_e36, _e39, smoothstep(0.45f, 1.1f, aa));
    let light = normalize(vec2<f32>(-0.55f, -0.83f));
    let facing = (cos((CURRENTS_PI * u_8)) * dot(-(g), light));
    let sharp = (1f - smoothstep(0.3f, 0.9f, aa));
    let _e61 = params.far;
    let _e65 = params.ink;
    let body = mix(_e61.xyz, _e65.xyz, smoothstep(3.1f, 1.7f, depth));
    let _e73 = params.relief;
    let tone = (0.62f + (((0.38f * _e73) * facing) * sharp));
    let _e82 = params.deep;
    line = mix((_e82.xyz * 0.6f), (body * 0.93f), smoothstep(0.02f, 0.56f, tone));
    let rim_light = (smoothstep(0.74f, 0.96f, tone) * sin((CURRENTS_PI * u_8)));
    let _e100 = line;
    let _e109 = params.gloss;
    line = mix(_e100, mix(body, vec3<f32>(1f, 0.95f, 1f), 0.45f), ((_e109 * 1.4f) * rim_light));
    let _e114 = line;
    line = (_e114 * (0.88f + (0.12f * sin((CURRENTS_PI * u_8)))));
    let _e125 = params.gap;
    let _e127 = line;
    let _e128 = mask;
    col = mix(_e125.xyz, _e127, _e128);
    let st = params.stream;
    let band = (1f - smoothstep((st - aa_psi), (st + aa_psi), abs(psi_1)));
    let rim = smoothstep((st * 0.55f), max(st, 0.00001f), abs(psi_1));
    let _e147 = curr_hot_color(pa.y);
    let hot = (_e147 * (1f - (0.28f * rim)));
    let edge = (smoothstep(st, (st + (2f * aa_psi)), abs(psi_1)) * (1f - smoothstep((st + (2f * aa_psi)), (st + (5f * aa_psi)), abs(psi_1))));
    let has_stream = step(0.0001f, st);
    let _e171 = col;
    let _e174 = params.gap;
    col = mix(_e171, _e174.xyz, ((edge * 0.8f) * has_stream));
    let _e180 = col;
    col = mix(_e180, hot, (band * has_stream));
    let _e183 = col;
    return _e183;
}

fn shade(uv_1: vec2<f32>) -> vec4<f32> {
    var col_1: vec3<f32>;
    var env: vec3<f32> = vec3(0f);
    var paint: vec3<f32>;

    let _e3 = frame.resolution;
    let px = (uv_1 * _e3);
    let _e7 = frame.ambient_secs;
    let _e10 = params.speed;
    let _e14 = frame.calm;
    let drift_t_1 = ((_e7 * _e10) * (1f - _e14));
    let _e18 = curr_ray_through(uv_1);
    let _e22 = params.ballX;
    let _e25 = params.ballY;
    let _e27 = curr_ray_through(vec2<f32>(_e22, _e25));
    let _e28 = curr_on_plane(CURRENTS_EYE, _e27);
    let _e32 = params.ballSize;
    let center = vec3<f32>(_e28.x, _e32, _e28.y);
    let _e36 = curr_on_plane(CURRENTS_EYE, _e18);
    let depth_1 = length((vec3<f32>(_e36.x, 0f, _e36.y) - CURRENTS_EYE));
    let _e44 = curr_stream_at(_e36, _e28, drift_t_1);
    let _e46 = dpdx(_e44.x);
    let _e48 = dpdy(_e44.x);
    let grad = vec2<f32>(_e46, _e48);
    let aa_psi_1 = max(length(grad), 0.000001f);
    let g_1 = (grad / vec2(aa_psi_1));
    let _e57 = params.lines;
    let _e59 = curr_plane_color(_e44, (aa_psi_1 * _e57), g_1, aa_psi_1, depth_1);
    col_1 = _e59;
    let sun = normalize(vec3<f32>(-0.45f, 0.8f, 0.42f));
    let to_center = (center - vec3<f32>(_e36.x, 0f, _e36.y));
    let tc = max(dot(to_center, sun), 0f);
    let miss = length((to_center - (sun * tc)));
    let _e77 = col_1;
    let _e82 = params.ballSize;
    let _e87 = params.ballSize;
    col_1 = (_e77 * mix(0.45f, 1f, smoothstep((_e82 * 0.5f), (_e87 * 1.15f), miss)));
    let corner = length(((uv_1 - vec2<f32>(1.02f, -0.04f)) * vec2<f32>(0.85f, 1.25f)));
    let night = smoothstep(0.78f, 0.12f, corner);
    let _e105 = col_1;
    let _e110 = params.dusk;
    col_1 = (_e105 * mix(1f, 0.04f, (_e110 * night)));
    let _e114 = col_1;
    let _e115 = col_1;
    let _e118 = params.far;
    let _e125 = params.dusk;
    col_1 = mix(_e114, ((_e115 * _e118.xyz) * 1.6f), ((0.35f * _e125) * smoothstep(1.4f, 2.8f, depth_1)));
    let oc = (CURRENTS_EYE - center);
    let b_6 = dot(oc, _e18);
    let _e140 = params.ballSize;
    let _e143 = params.ballSize;
    let disc = ((b_6 * b_6) - (dot(oc, oc) - (_e140 * _e143)));
    let _e147 = fwidth(disc);
    let fw_disc = max(_e147, 0.000001f);
    if (disc > 0f) {
        let t_1 = (-(b_6) - sqrt(disc));
        let hit_1 = (CURRENTS_EYE + (_e18 * t_1));
        let _e161 = params.ballSize;
        let n_2 = ((hit_1 - center) / vec3(max(_e161, 0.001f)));
        let r = reflect(_e18, n_2);
        if (r.y < -0.02f) {
            let _e173 = curr_on_plane(hit_1, r);
            let _e174 = curr_stream_at(_e173, _e28, drift_t_1);
            let _e181 = curr_plane_color(_e174, 0.42f, vec2<f32>(0.7f, 0.7f), 0.004f, 1.2f);
            let lum = dot(_e181, vec3<f32>(0.3f, 0.55f, 0.15f));
            let _e193 = params.ballSize;
            let away = smoothstep(2f, 9f, (length((_e173 - _e28)) / max(_e193, 0.001f)));
            let _e205 = params.chrome;
            env = mix((mix(vec3(lum), _e181, 0.5f) * 0.5f), (_e205.xyz * 0.62f), away);
        } else {
            let h = smoothstep(-0.02f, 0.95f, r.y);
            let _e216 = params.chrome;
            env = (_e216.xyz * mix(0.12f, 0.95f, pow(max(h, 0f), 0.8f)));
            let _e226 = env;
            env = (_e226 * (0.8f + (0.2f * smoothstep(-0.3f, 0.6f, r.x))));
        }
        let lamp_at = normalize(vec3<f32>(-0.42f, 0.84f, -0.34f));
        let halo = smoothstep(0.55f, 0.98f, dot(r, lamp_at));
        let lamp_a = smoothstep(0.93f, 0.99f, dot(r, lamp_at));
        let lamp_b = smoothstep(0.965f, 0.995f, dot(r, normalize(vec3<f32>(0.16f, 0.93f, -0.33f))));
        let _e258 = env;
        env = (_e258 + (vec3(1f) * ((((0.42f * halo) * halo) + (0.6f * lamp_a)) + (0.55f * lamp_b))));
        let _e274 = params.tilt;
        let tl = radians(_e274);
        let cam_up = vec3<f32>(0f, cos(tl), sin(tl));
        let nv = vec2<f32>(n_2.x, dot(n_2, cam_up));
        let lam = dot(nv, normalize(vec2<f32>(-0.38f, 0.92f)));
        let _e290 = params.chrome;
        paint = (_e290.xyz * mix(0.02f, 1f, smoothstep(-0.7f, 0.55f, lam)));
        let _e300 = paint;
        let _e303 = params.chrome;
        paint = (_e300 + (((_e303.xyz * 0.35f) * smoothstep(0.8f, 0.99f, length(nv))) * smoothstep(0.2f, 0.9f, dot(nv, normalize(vec2<f32>(0.75f, -0.66f))))));
        let _e322 = env;
        let _e323 = paint;
        env = mix(_e322, (_e323 + (vec3(1f) * ((((0.22f * halo) * halo) + (0.6f * lamp_a)) + (0.55f * lamp_b)))), 0.6f);
        let fres = pow((1f - max(dot(n_2, -(_e18)), 0f)), 3f);
        let _e347 = env;
        let _e350 = params.chrome;
        env = mix(_e347, (_e350.xyz * 0.75f), (fres * 0.55f));
        let _e357 = env;
        let _e360 = params.seed;
        let _e365 = hash_12_((px + (_e360.xy * 500f)));
        env = (_e357 * (1f + ((_e365 - 0.5f) * 0.22f)));
        let cover = smoothstep(0f, (2f * fw_disc), disc);
        let _e377 = col_1;
        let _e378 = env;
        col_1 = mix(_e377, _e378, cover);
    }
    let _e385 = params.seed;
    let _e390 = hash_12_(((px + vec2(17f)) + (_e385.zw * 300f)));
    let gr = (_e390 - 0.5f);
    let _e397 = params.seed;
    let _e402 = noise_value2_(((px * 0.35f) + (_e397.xy * 50f)));
    let mottled = (_e402 - 0.5f);
    let _e410 = params.seed;
    let _e415 = hash_12_((floor((px * 0.75f)) + (_e410.xy * 211f)));
    let stipple = (_e415 - 0.5f);
    let _e418 = col_1;
    let _e421 = params.grain;
    col_1 = (_e418 * (1f + (_e421 * (((0.22f * gr) + (0.16f * mottled)) + (0.3f * stipple)))));
    let _e434 = col_1;
    return vec4<f32>(clamp(_e434, vec3(0f), vec3(1f)), 1f);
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

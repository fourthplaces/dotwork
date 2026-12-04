// hash: fast pseudo-random numbers from positions, for noise, grain, jitter
// and per-cell choices. Same input, same output, no state.
//
// Float hashes are Dave Hoskins' "Hash without Sine" (MIT,
// https://www.shadertoy.com/view/4djSRW), named hash_<outputs><inputs>,
// all 0 <= x < 1.
//
// Safe inputs: feed the float hashes whole numbers (cells, pixels) up to
// about 100,000 each way. Measured on Apple GPUs with the Metal twin (same
// formulas, also 32-bit floats): no visible pattern up to 262,000; past about
// 100,000 they give fewer distinct values, and hash_11 shows stripes by
// 1,000,000. Fractional inputs show the hash's own ripples. The integer
// hashes (hash_pcg, hash_pcg2, hash_pcg3, hash_cell, hash_cell3) take any
// whole number.
//
//   fn hash_11(p: f32) -> f32
//   fn hash_12(p: vec2f) -> f32
//   fn hash_13(p: vec3f) -> f32
//   fn hash_21(p: f32) -> vec2f
//   fn hash_22(p: vec2f) -> vec2f
//   fn hash_23(p: vec3f) -> vec2f
//   fn hash_31(p: f32) -> vec3f
//   fn hash_32(p: vec2f) -> vec3f
//   fn hash_33(p: vec3f) -> vec3f
//   fn hash_42(p: vec2f) -> vec4f
//   fn hash_pcg(v: u32) -> u32          PCG (Jarzynski and Olano, "Hash
//   fn hash_pcg2(v: vec2u) -> vec2u     Functions for GPU Rendering", 2020)
//   fn hash_pcg3(v: vec3u) -> vec3u     the same paper's pcg3d
//   fn hash_cell(c: vec2i) -> f32       0 <= x < 1 for a whole-number cell, any size
//   fn hash_cell3(c: vec3i) -> vec3f    three numbers, 0 <= x < 1, for a 3D cell, any size
//
// WGSL (WebGPU). Matches Spices/metal/hash.metal.

fn hash_11(p: f32) -> f32 {
    var q = fract(p * 0.1031);
    q = q * (q + 33.33);
    q = q * (q + q);
    return fract(q);
}

fn hash_12(p: vec2f) -> f32 {
    var p3 = fract(p.xyx * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash_13(p: vec3f) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 = p3 + dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash_21(p: f32) -> vec2f {
    var p3 = fract(vec3f(p) * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

fn hash_22(p: vec2f) -> vec2f {
    var p3 = fract(p.xyx * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

fn hash_23(p: vec3f) -> vec2f {
    var p3 = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

fn hash_31(p: f32) -> vec3f {
    var p3 = fract(vec3f(p) * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

fn hash_32(p: vec2f) -> vec3f {
    var p3 = fract(p.xyx * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

fn hash_33(p: vec3f) -> vec3f {
    var p3 = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx);
}

fn hash_42(p: vec2f) -> vec4f {
    var p4 = fract(p.xyxy * vec4f(0.1031, 0.1030, 0.0973, 0.1099));
    p4 = p4 + dot(p4, p4.wzxy + 33.33);
    return fract((p4.xxyz + p4.yzzw) * p4.zywx);
}

fn hash_pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash_pcg2(v: vec2u) -> vec2u {
    var w = v * 1664525u + 1013904223u;
    w.x = w.x + w.y * 1664525u;
    w.y = w.y + w.x * 1664525u;
    w = w ^ (w >> vec2u(16u));
    w.x = w.x + w.y * 1664525u;
    w.y = w.y + w.x * 1664525u;
    w = w ^ (w >> vec2u(16u));
    return w;
}

fn hash_cell(c: vec2i) -> f32 {
    return f32(hash_pcg2(bitcast<vec2u>(c)).x >> 8u) * (1.0 / 16777216.0);
}

fn hash_pcg3(v: vec3u) -> vec3u {
    var w = v * 1664525u + 1013904223u;
    w.x = w.x + w.y * w.z;
    w.y = w.y + w.z * w.x;
    w.z = w.z + w.x * w.y;
    w = w ^ (w >> vec3u(16u));
    w.x = w.x + w.y * w.z;
    w.y = w.y + w.z * w.x;
    w.z = w.z + w.x * w.y;
    return w;
}

fn hash_cell3(c: vec3i) -> vec3f {
    return vec3f(hash_pcg3(bitcast<vec3u>(c)) >> vec3u(8u)) * (1.0 / 16777216.0);
}

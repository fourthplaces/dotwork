// hash: fast pseudo-random numbers from positions, for noise, grain, jitter
// and per-cell choices. Same input, same output, no state.
//
// Float hashes are Dave Hoskins' "Hash without Sine" (MIT,
// https://www.shadertoy.com/view/4djSRW), named hash_<outputs><inputs>,
// all 0 <= x < 1.
//
// Safe inputs: feed the float hashes whole numbers (cells, pixels) up to
// about 100,000 each way, in highp. Checked on Apple GPUs (Metal, same
// formulas): no visible pattern up to 262,000; past about 100,000 they give
// fewer distinct values, and hash_11 shows stripes by 1,000,000. Fractional
// inputs show the hash's own ripples. The integer hashes take any whole number.
//
//   float hash_11(float p)
//   float hash_12(vec2 p)
//   float hash_13(vec3 p)
//   vec2  hash_21(float p)
//   vec2  hash_22(vec2 p)
//   vec2  hash_23(vec3 p)
//   vec3  hash_31(float p)
//   vec3  hash_32(vec2 p)
//   vec3  hash_33(vec3 p)
//   vec4  hash_42(vec2 p)
//   uint  hash_pcg(uint v)       PCG (Jarzynski and Olano, "Hash Functions
//   uvec2 hash_pcg2(uvec2 v)     for GPU Rendering", 2020)
//   uvec3 hash_pcg3(uvec3 v)     the same paper's pcg3d
//   float hash_cell(ivec2 c)     0 <= x < 1 for a whole-number cell, any size
//   vec3  hash_cell3(ivec3 c)    three numbers, 0 <= x < 1, for a 3D cell, any size
//
// GLSL ES 3.00 (WebGL2): paste after the #version and precision lines. Needs
// "precision highp float;": a mediump float may be 16-bit, which has no
// fraction left past 1,024, and every float hash here breaks. The integer
// hashes need "precision highp int;", which fragment shaders lack by default.
// Matches Spices/metal/hash.metal.

float hash_11(float p) {
    p = fract(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

float hash_12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float hash_13(vec3 p3) {
    p3 = fract(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

vec2 hash_21(float p) {
    vec3 p3 = fract(vec3(p) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

vec2 hash_22(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

vec2 hash_23(vec3 p3) {
    p3 = fract(p3 * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

vec3 hash_31(float p) {
    vec3 p3 = fract(vec3(p) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

vec3 hash_32(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

vec3 hash_33(vec3 p3) {
    p3 = fract(p3 * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx);
}

vec4 hash_42(vec2 p) {
    vec4 p4 = fract(vec4(p.xyxy) * vec4(0.1031, 0.1030, 0.0973, 0.1099));
    p4 += dot(p4, p4.wzxy + 33.33);
    return fract((p4.xxyz + p4.yzzw) * p4.zywx);
}

uint hash_pcg(uint v) {
    uint state = v * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

uvec2 hash_pcg2(uvec2 v) {
    v = v * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> 16u);
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> 16u);
    return v;
}

float hash_cell(ivec2 c) {
    return float(hash_pcg2(uvec2(c)).x >> 8u) * (1.0 / 16777216.0);
}

uvec3 hash_pcg3(uvec3 v) {
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v = v ^ (v >> 16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

vec3 hash_cell3(ivec3 c) {
    return vec3(hash_pcg3(uvec3(c)) >> 8u) * (1.0 / 16777216.0);
}

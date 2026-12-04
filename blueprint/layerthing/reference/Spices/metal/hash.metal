// hash: fast pseudo-random numbers from positions, for noise, grain, jitter
// and per-cell choices. Same input, same output, no state.
//
// Float hashes are Dave Hoskins' "Hash without Sine" (MIT,
// https://www.shadertoy.com/view/4djSRW), named hash_<outputs><inputs>,
// all 0 <= x < 1.
//
// Safe inputs: feed the float hashes whole numbers (cells, pixels) up to
// about 100,000 each way. Checked on Apple GPUs: no visible pattern up to
// 262,000; past about 100,000 they give fewer distinct values, and hash_11
// shows stripes by 1,000,000. Fractional inputs show the hash's own ripples.
// The integer hashes (hash_pcg, hash_pcg2, hash_pcg3, hash_cell, hash_cell3)
// take any whole number.
//
//   float  hash_11(float p)
//   float  hash_12(float2 p)
//   float  hash_13(float3 p)
//   float2 hash_21(float p)
//   float2 hash_22(float2 p)
//   float2 hash_23(float3 p)
//   float3 hash_31(float p)
//   float3 hash_32(float2 p)
//   float3 hash_33(float3 p)
//   float4 hash_42(float2 p)
//   uint   hash_pcg(uint v)      PCG (Jarzynski and Olano, "Hash Functions
//   uint2  hash_pcg2(uint2 v)    for GPU Rendering", 2020)
//   uint3  hash_pcg3(uint3 v)    the same paper's pcg3d
//   float  hash_cell(int2 c)     0 <= x < 1 for a whole-number cell, any size
//   float3 hash_cell3(int3 c)    three numbers, 0 <= x < 1, for a 3D cell, any size
//
// Matches Spices/glsl/hash.glsl.

inline float hash_11(float p) {
    p = fract(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

inline float hash_12(float2 p) {
    float3 p3 = fract(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

inline float hash_13(float3 p3) {
    p3 = fract(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

inline float2 hash_21(float p) {
    float3 p3 = fract(float3(p) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

inline float2 hash_22(float2 p) {
    float3 p3 = fract(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

inline float2 hash_23(float3 p3) {
    p3 = fract(p3 * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

inline float3 hash_31(float p) {
    float3 p3 = fract(float3(p) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

inline float3 hash_32(float2 p) {
    float3 p3 = fract(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

inline float3 hash_33(float3 p3) {
    p3 = fract(p3 * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx);
}

inline float4 hash_42(float2 p) {
    float4 p4 = fract(float4(p.xyxy) * float4(0.1031, 0.1030, 0.0973, 0.1099));
    p4 += dot(p4, p4.wzxy + 33.33);
    return fract((p4.xxyz + p4.yzzw) * p4.zywx);
}

inline uint hash_pcg(uint v) {
    uint state = v * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

inline uint2 hash_pcg2(uint2 v) {
    v = v * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> 16u);
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> 16u);
    return v;
}

inline float hash_cell(int2 c) {
    return float(hash_pcg2(as_type<uint2>(c)).x >> 8u) * (1.0 / 16777216.0);
}

inline uint3 hash_pcg3(uint3 v) {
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

inline float3 hash_cell3(int3 c) {
    return float3(hash_pcg3(as_type<uint3>(c)) >> 8u) * (1.0 / 16777216.0);
}

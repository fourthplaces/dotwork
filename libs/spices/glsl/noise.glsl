// noise: smooth random fields, for clouds, wobble, paper and anything that
// should vary softly. Needs Spices/glsl/hash.glsl pasted in first.
//
//   float noise_value2(vec2 p)        value noise, 0..1, cubic between lattice points
//   float noise_value3(vec3 p)        the same in 3D (use z for time)
//   float noise_gradient2(vec2 p)     gradient (Perlin) noise, about -1..1, quintic fade
//   float noise_gradient3(vec3 p)     the same in 3D
//   float noise_fbm2(vec2 p, int octaves)       gradient noise in octaves, about -1..1
//   float noise_fbm3(vec3 p, int octaves)
//   float noise_fbmValue2(vec2 p, int octaves)  value noise in octaves, 0..1
//   float noise_ridged2(vec2 p, int octaves)    sharp ridges where the noise
//                                               crosses zero, 0..1
//   vec2  noise_warp2(vec2 p, int octaves)      two unrelated fbm values,
//                                               about -1..1, to bend p with
//
//   float noise_cellValue2(vec2 p)      the same four lattice noises, with each
//   float noise_cellValue3(vec3 p)      lattice point's random number from the
//   float noise_cellGradient2(vec2 p)   integer hash of its cell (hash_cell,
//   float noise_cellGradient3(vec3 p)   hash_cell3): a different pattern, same
//                                       character, safe at any lattice point
//
// Octaves double in frequency and halve in weight, turning a little each step
// so the lattice doesn't show. Results are scaled by the weights' sum, so more
// octaves add detail without adding contrast. GLSL ES 3.00 (WebGL2).
// Matches Spices/metal/noise.metal.
//
// Needs "precision highp float;" (and "precision highp int;" for the cell
// versions): a mediump float may be 16-bit, which has no fraction left past
// 1,024. Safe inputs, in highp: the float-hash noises (value, gradient and
// everything built on them) want |p| under about 100,000 at the finest
// octave, the float hashes' range. Octave k samples about p * 2^k, so fbm with
// n octaves wants |p| under 100,000 / 2^(n-1): about 3,000 for 6 octaves. The
// cell versions take any lattice point; both kinds stay smooth to about
// 1,000,000, where fract(p) still has 1/16 steps, and show steps by 4,000,000.
// Checked on Apple GPUs with the Metal twin of this file.

float noise_value2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash_12(i);
    float b = hash_12(i + vec2(1, 0));
    float c = hash_12(i + vec2(0, 1));
    float d = hash_12(i + vec2(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

float noise_value3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    vec3 u = f * f * (3.0 - 2.0 * f);
    float a = mix(hash_13(i), hash_13(i + vec3(1, 0, 0)), u.x);
    float b = mix(hash_13(i + vec3(0, 1, 0)), hash_13(i + vec3(1, 1, 0)), u.x);
    float c = mix(hash_13(i + vec3(0, 0, 1)), hash_13(i + vec3(1, 0, 1)), u.x);
    float d = mix(hash_13(i + vec3(0, 1, 1)), hash_13(i + vec3(1, 1, 1)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

vec2 noise_grad2_(vec2 i) {
    float a = hash_12(i) * 6.2831853;
    return vec2(cos(a), sin(a));
}

float noise_gradient2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float a = dot(noise_grad2_(i), f);
    float b = dot(noise_grad2_(i + vec2(1, 0)), f - vec2(1, 0));
    float c = dot(noise_grad2_(i + vec2(0, 1)), f - vec2(0, 1));
    float d = dot(noise_grad2_(i + vec2(1, 1)), f - vec2(1, 1));
    // Unit gradients peak at 1/sqrt(2); stretch that to 1.
    return 1.4142136 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

vec3 noise_grad3_(vec3 i) {
    return normalize(hash_33(i) * 2.0 - 1.0 + 1e-4);
}

float noise_gradient3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    vec3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float a = mix(dot(noise_grad3_(i), f), dot(noise_grad3_(i + vec3(1, 0, 0)), f - vec3(1, 0, 0)), u.x);
    float b = mix(dot(noise_grad3_(i + vec3(0, 1, 0)), f - vec3(0, 1, 0)), dot(noise_grad3_(i + vec3(1, 1, 0)), f - vec3(1, 1, 0)), u.x);
    float c = mix(dot(noise_grad3_(i + vec3(0, 0, 1)), f - vec3(0, 0, 1)), dot(noise_grad3_(i + vec3(1, 0, 1)), f - vec3(1, 0, 1)), u.x);
    float d = mix(dot(noise_grad3_(i + vec3(0, 1, 1)), f - vec3(0, 1, 1)), dot(noise_grad3_(i + vec3(1, 1, 1)), f - vec3(1, 1, 1)), u.x);
    return 1.1547005 * mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

// One octave step: a turn of about 37 degrees, double the frequency, and a shift.
vec2 noise_octave2_(vec2 p) {
    return vec2(1.6 * p.x - 1.2 * p.y, 1.2 * p.x + 1.6 * p.y) * 1.015 + 17.1;
}

float noise_fbm2(vec2 p, int octaves) {
    float s = 0.0, w = 0.5, sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        s += w * noise_gradient2(p);
        sum += w;
        p = noise_octave2_(p);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

float noise_fbm3(vec3 p, int octaves) {
    float s = 0.0, w = 0.5, sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        s += w * noise_gradient3(p);
        sum += w;
        p = vec3(noise_octave2_(p.xy), p.z * 2.03 + 11.3);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

float noise_fbmValue2(vec2 p, int octaves) {
    float s = 0.0, w = 0.5, sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        s += w * noise_value2(p);
        sum += w;
        p = noise_octave2_(p);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

float noise_ridged2(vec2 p, int octaves) {
    float s = 0.0, w = 0.5, sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        float n = 1.0 - abs(noise_gradient2(p));
        s += w * n * n;
        sum += w;
        p = noise_octave2_(p);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

vec2 noise_warp2(vec2 p, int octaves) {
    return vec2(noise_fbm2(p, octaves), noise_fbm2(p + vec2(5.2, 1.3), octaves));
}

// The cell versions: as above, with hash_cell and hash_cell3 at whole-number cells.

float noise_cellValue2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    ivec2 c = ivec2(i);
    float a = hash_cell(c);
    float b = hash_cell(c + ivec2(1, 0));
    float c2 = hash_cell(c + ivec2(0, 1));
    float d = hash_cell(c + ivec2(1, 1));
    return mix(mix(a, b, u.x), mix(c2, d, u.x), u.y);
}

float noise_cellValue3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    vec3 u = f * f * (3.0 - 2.0 * f);
    ivec3 c = ivec3(i);
    float a = mix(hash_cell3(c).x, hash_cell3(c + ivec3(1, 0, 0)).x, u.x);
    float b = mix(hash_cell3(c + ivec3(0, 1, 0)).x, hash_cell3(c + ivec3(1, 1, 0)).x, u.x);
    float c2 = mix(hash_cell3(c + ivec3(0, 0, 1)).x, hash_cell3(c + ivec3(1, 0, 1)).x, u.x);
    float d = mix(hash_cell3(c + ivec3(0, 1, 1)).x, hash_cell3(c + ivec3(1, 1, 1)).x, u.x);
    return mix(mix(a, b, u.y), mix(c2, d, u.y), u.z);
}

vec2 noise_cellGrad2_(ivec2 c) {
    float a = hash_cell(c) * 6.2831853;
    return vec2(cos(a), sin(a));
}

float noise_cellGradient2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    ivec2 c = ivec2(i);
    float a = dot(noise_cellGrad2_(c), f);
    float b = dot(noise_cellGrad2_(c + ivec2(1, 0)), f - vec2(1, 0));
    float c2 = dot(noise_cellGrad2_(c + ivec2(0, 1)), f - vec2(0, 1));
    float d = dot(noise_cellGrad2_(c + ivec2(1, 1)), f - vec2(1, 1));
    return 1.4142136 * mix(mix(a, b, u.x), mix(c2, d, u.x), u.y);
}

vec3 noise_cellGrad3_(ivec3 c) {
    return normalize(hash_cell3(c) * 2.0 - 1.0 + 1e-4);
}

float noise_cellGradient3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    vec3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    ivec3 c = ivec3(i);
    float a = mix(dot(noise_cellGrad3_(c), f), dot(noise_cellGrad3_(c + ivec3(1, 0, 0)), f - vec3(1, 0, 0)), u.x);
    float b = mix(dot(noise_cellGrad3_(c + ivec3(0, 1, 0)), f - vec3(0, 1, 0)), dot(noise_cellGrad3_(c + ivec3(1, 1, 0)), f - vec3(1, 1, 0)), u.x);
    float c2 = mix(dot(noise_cellGrad3_(c + ivec3(0, 0, 1)), f - vec3(0, 0, 1)), dot(noise_cellGrad3_(c + ivec3(1, 0, 1)), f - vec3(1, 0, 1)), u.x);
    float d = mix(dot(noise_cellGrad3_(c + ivec3(0, 1, 1)), f - vec3(0, 1, 1)), dot(noise_cellGrad3_(c + ivec3(1, 1, 1)), f - vec3(1, 1, 1)), u.x);
    return 1.1547005 * mix(mix(a, b, u.y), mix(c2, d, u.y), u.z);
}

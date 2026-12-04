// noise: smooth random fields, for clouds, wobble, paper and anything that
// should vary softly. Needs Spices/wgsl/hash.wgsl pasted in first.
//
//   fn noise_value2(p: vec2f) -> f32        value noise, 0..1, cubic between lattice points
//   fn noise_value3(p: vec3f) -> f32        the same in 3D (use z for time)
//   fn noise_gradient2(p: vec2f) -> f32     gradient (Perlin) noise, about -1..1, quintic fade
//   fn noise_gradient3(p: vec3f) -> f32     the same in 3D
//   fn noise_fbm2(p: vec2f, octaves: i32) -> f32       gradient noise in octaves, about -1..1
//   fn noise_fbm3(p: vec3f, octaves: i32) -> f32
//   fn noise_fbmValue2(p: vec2f, octaves: i32) -> f32  value noise in octaves, 0..1
//   fn noise_ridged2(p: vec2f, octaves: i32) -> f32    sharp ridges where the noise
//                                                      crosses zero, 0..1
//   fn noise_warp2(p: vec2f, octaves: i32) -> vec2f    two unrelated fbm values,
//                                                      about -1..1, to bend p with
//
//   fn noise_cellValue2(p: vec2f) -> f32      the same four lattice noises, with each
//   fn noise_cellValue3(p: vec3f) -> f32      lattice point's random number from the
//   fn noise_cellGradient2(p: vec2f) -> f32   integer hash of its cell (hash_cell,
//   fn noise_cellGradient3(p: vec3f) -> f32   hash_cell3): a different pattern, same
//                                             character, safe at any lattice point
//
// Octaves double in frequency and halve in weight, turning a little each step
// so the lattice doesn't show. Results are scaled by the weights' sum, so more
// octaves add detail without adding contrast.
//
// Safe inputs: the float-hash noises (value, gradient and everything built on
// them) want |p| under about 100,000 at the finest octave, the float hashes'
// range. Octave k samples about p * 2^k, so fbm with n octaves wants |p| under
// 100,000 / 2^(n-1): about 3,000 for 6 octaves. The cell versions take any
// lattice point; both kinds stay smooth to about 1,000,000, where fract(p)
// still has 1/16 steps, and show steps by 4,000,000. Measured on Apple GPUs
// with the Metal twin.
//
// WGSL (WebGPU). Matches Spices/metal/noise.metal.

fn noise_value2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash_12(i);
    let b = hash_12(i + vec2f(1.0, 0.0));
    let c = hash_12(i + vec2f(0.0, 1.0));
    let d = hash_12(i + vec2f(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise_value3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash_13(i), hash_13(i + vec3f(1.0, 0.0, 0.0)), u.x);
    let b = mix(hash_13(i + vec3f(0.0, 1.0, 0.0)), hash_13(i + vec3f(1.0, 1.0, 0.0)), u.x);
    let c = mix(hash_13(i + vec3f(0.0, 0.0, 1.0)), hash_13(i + vec3f(1.0, 0.0, 1.0)), u.x);
    let d = mix(hash_13(i + vec3f(0.0, 1.0, 1.0)), hash_13(i + vec3f(1.0, 1.0, 1.0)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

fn noise_grad2_(i: vec2f) -> vec2f {
    let a = hash_12(i) * 6.2831853;
    return vec2f(cos(a), sin(a));
}

fn noise_gradient2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(noise_grad2_(i), f);
    let b = dot(noise_grad2_(i + vec2f(1.0, 0.0)), f - vec2f(1.0, 0.0));
    let c = dot(noise_grad2_(i + vec2f(0.0, 1.0)), f - vec2f(0.0, 1.0));
    let d = dot(noise_grad2_(i + vec2f(1.0, 1.0)), f - vec2f(1.0, 1.0));
    // Unit gradients peak at 1/sqrt(2); stretch that to 1.
    return 1.4142136 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise_grad3_(i: vec3f) -> vec3f {
    return normalize(hash_33(i) * 2.0 - 1.0 + 1e-4);
}

fn noise_gradient3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = mix(dot(noise_grad3_(i), f), dot(noise_grad3_(i + vec3f(1.0, 0.0, 0.0)), f - vec3f(1.0, 0.0, 0.0)), u.x);
    let b = mix(dot(noise_grad3_(i + vec3f(0.0, 1.0, 0.0)), f - vec3f(0.0, 1.0, 0.0)), dot(noise_grad3_(i + vec3f(1.0, 1.0, 0.0)), f - vec3f(1.0, 1.0, 0.0)), u.x);
    let c = mix(dot(noise_grad3_(i + vec3f(0.0, 0.0, 1.0)), f - vec3f(0.0, 0.0, 1.0)), dot(noise_grad3_(i + vec3f(1.0, 0.0, 1.0)), f - vec3f(1.0, 0.0, 1.0)), u.x);
    let d = mix(dot(noise_grad3_(i + vec3f(0.0, 1.0, 1.0)), f - vec3f(0.0, 1.0, 1.0)), dot(noise_grad3_(i + vec3f(1.0, 1.0, 1.0)), f - vec3f(1.0, 1.0, 1.0)), u.x);
    return 1.1547005 * mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

// One octave step: a turn of about 37 degrees, double the frequency, and a shift.
fn noise_octave2_(p: vec2f) -> vec2f {
    return vec2f(1.6 * p.x - 1.2 * p.y, 1.2 * p.x + 1.6 * p.y) * 1.015 + 17.1;
}

fn noise_fbm2(p: vec2f, octaves: i32) -> f32 {
    var q = p;
    var s = 0.0;
    var w = 0.5;
    var sum = 0.0;
    for (var i = 0; i < octaves; i++) {
        s += w * noise_gradient2(q);
        sum += w;
        q = noise_octave2_(q);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

fn noise_fbm3(p: vec3f, octaves: i32) -> f32 {
    var q = p;
    var s = 0.0;
    var w = 0.5;
    var sum = 0.0;
    for (var i = 0; i < octaves; i++) {
        s += w * noise_gradient3(q);
        sum += w;
        q = vec3f(noise_octave2_(q.xy), q.z * 2.03 + 11.3);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

fn noise_fbmValue2(p: vec2f, octaves: i32) -> f32 {
    var q = p;
    var s = 0.0;
    var w = 0.5;
    var sum = 0.0;
    for (var i = 0; i < octaves; i++) {
        s += w * noise_value2(q);
        sum += w;
        q = noise_octave2_(q);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

fn noise_ridged2(p: vec2f, octaves: i32) -> f32 {
    var q = p;
    var s = 0.0;
    var w = 0.5;
    var sum = 0.0;
    for (var i = 0; i < octaves; i++) {
        let n = 1.0 - abs(noise_gradient2(q));
        s += w * n * n;
        sum += w;
        q = noise_octave2_(q);
        w *= 0.5;
    }
    return s / max(sum, 1e-6);
}

fn noise_warp2(p: vec2f, octaves: i32) -> vec2f {
    return vec2f(noise_fbm2(p, octaves), noise_fbm2(p + vec2f(5.2, 1.3), octaves));
}

// The cell versions: as above, with hash_cell and hash_cell3 at whole-number cells.

fn noise_cellValue2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec2i(i);
    let a = hash_cell(c);
    let b = hash_cell(c + vec2i(1, 0));
    let c2 = hash_cell(c + vec2i(0, 1));
    let d = hash_cell(c + vec2i(1, 1));
    return mix(mix(a, b, u.x), mix(c2, d, u.x), u.y);
}

fn noise_cellValue3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3i(i);
    let a = mix(hash_cell3(c).x, hash_cell3(c + vec3i(1, 0, 0)).x, u.x);
    let b = mix(hash_cell3(c + vec3i(0, 1, 0)).x, hash_cell3(c + vec3i(1, 1, 0)).x, u.x);
    let c2 = mix(hash_cell3(c + vec3i(0, 0, 1)).x, hash_cell3(c + vec3i(1, 0, 1)).x, u.x);
    let d = mix(hash_cell3(c + vec3i(0, 1, 1)).x, hash_cell3(c + vec3i(1, 1, 1)).x, u.x);
    return mix(mix(a, b, u.y), mix(c2, d, u.y), u.z);
}

fn noise_cellGrad2_(c: vec2i) -> vec2f {
    let a = hash_cell(c) * 6.2831853;
    return vec2f(cos(a), sin(a));
}

fn noise_cellGradient2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let c = vec2i(i);
    let a = dot(noise_cellGrad2_(c), f);
    let b = dot(noise_cellGrad2_(c + vec2i(1, 0)), f - vec2f(1.0, 0.0));
    let c2 = dot(noise_cellGrad2_(c + vec2i(0, 1)), f - vec2f(0.0, 1.0));
    let d = dot(noise_cellGrad2_(c + vec2i(1, 1)), f - vec2f(1.0, 1.0));
    return 1.4142136 * mix(mix(a, b, u.x), mix(c2, d, u.x), u.y);
}

fn noise_cellGrad3_(c: vec3i) -> vec3f {
    return normalize(hash_cell3(c) * 2.0 - 1.0 + 1e-4);
}

fn noise_cellGradient3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let c = vec3i(i);
    let a = mix(dot(noise_cellGrad3_(c), f), dot(noise_cellGrad3_(c + vec3i(1, 0, 0)), f - vec3f(1.0, 0.0, 0.0)), u.x);
    let b = mix(dot(noise_cellGrad3_(c + vec3i(0, 1, 0)), f - vec3f(0.0, 1.0, 0.0)), dot(noise_cellGrad3_(c + vec3i(1, 1, 0)), f - vec3f(1.0, 1.0, 0.0)), u.x);
    let c2 = mix(dot(noise_cellGrad3_(c + vec3i(0, 0, 1)), f - vec3f(0.0, 0.0, 1.0)), dot(noise_cellGrad3_(c + vec3i(1, 0, 1)), f - vec3f(1.0, 0.0, 1.0)), u.x);
    let d = mix(dot(noise_cellGrad3_(c + vec3i(0, 1, 1)), f - vec3f(0.0, 1.0, 1.0)), dot(noise_cellGrad3_(c + vec3i(1, 1, 1)), f - vec3f(1.0, 1.0, 1.0)), u.x);
    return 1.1547005 * mix(mix(a, b, u.y), mix(c2, d, u.y), u.z);
}

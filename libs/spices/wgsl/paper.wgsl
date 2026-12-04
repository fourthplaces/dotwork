// paper: a sheet's fibre, tooth and grain, for prints that sit on paper.
// Needs Spices/wgsl/hash.wgsl and noise.wgsl pasted in first.
// P is in paper px: pixels of a sheet about 1100 px wide; scale P to keep
// the fibre the same size at other sizes.
//
// WGSL has no default arguments or overloads, so paper_stock and paper_sheet
// take every parameter the Metal versions have. To draw what the Metal ones
// draw when the extras are left out, pass scale vec3f(1.0) to paper_stock,
// and fibre 0.09, tint vec3f(0.02, 0.006, -0.012), pulp 0.011 and fleck 3.4
// to paper_sheet: the values the overprint proof was tuned with.
//
//   fn paper_stock(P: vec2f, scale: vec3f) -> vec3f
//                                    fibre height at three scales, each
//                                    0..1: long coarse fibre along the
//                                    feed (down the sheet), a cross
//                                    weave, and fine tooth. scale
//                                    multiplies each layer's frequency:
//                                    2 makes that layer half the size
//   fn paper_fibre(s: vec3f) -> f32  one height from those, 0..1, for
//                                    ragged ink edges
//   fn paper_resist(s: vec3f) -> f32 0..1 where raised fibre refuses ink:
//                                    pinholes and speckle in solids
//   fn paper_sheet(P: vec2f, s: vec3f, base: vec3f, tooth: f32,
//                  fibre: f32, tint: vec3f, pulp: f32, fleck: f32) -> vec3f
//                                    the bare sheet in linear colour: base
//                                    with fibre, faint warm and cool pulp
//                                    and rare dark flecks. tooth 0 smooth,
//                                    1 rough. At tooth 1: fibre is how far
//                                    fibre lightens and darkens the sheet,
//                                    tint the pulp's colour swing. pulp is
//                                    the pulp blotches' frequency per paper
//                                    px; fleck the fleck grid's cell, paper px
//   fn paper_grain(P: vec2f) -> f32  fine grain, about -1..1, as a scan of
//                                    the sheet shows it
//
// Safe inputs: P from 0 to about 20,000 paper px. paper_stock's fine tooth
// samples float-hash noise at P * 4.1 (times scale.z), and that noise holds
// to about 100,000 (see noise).
//
// From an earlier overprint proof shader of ours,
// by way of the Metal set. WGSL (WebGPU). Matches Spices/metal/paper.metal.

fn paper_stock(P: vec2f, scale: vec3f) -> vec3f {
    let coarse = noise_fbmValue2(P * vec2f(0.105, 0.017) * scale.x, 3);
    let mid = noise_fbmValue2(P * vec2f(0.032, 0.085) * scale.y, 3) * 0.55 + noise_fbmValue2(P * vec2f(0.11, 0.038) * scale.y, 3) * 0.45;
    let fine = noise_value2(P * 1.6 * scale.z + 3.1) * 0.55 + noise_value2(P * 4.1 * scale.z + 19.7) * 0.45;
    return vec3f(coarse, mid, fine);
}

fn paper_fibre(s: vec3f) -> f32 {
    return s.x * 0.3 + s.y * 0.4 + s.z * 0.3;
}

fn paper_resist(s: vec3f) -> f32 {
    return smoothstep(0.6, 0.85, s.y * 0.42 + s.z * 0.58);
}

fn paper_sheet(P: vec2f, s: vec3f, base: vec3f, tooth: f32,
               fibre: f32, tint: vec3f, pulp: f32, fleck: f32) -> vec3f {
    let fib = (s.x * 0.38 + s.y * 0.37 + s.z * 0.25 - 0.5) * 2.0;
    var p = base * (1.0 - tooth * fibre * fib);
    p = p + tint * tooth * (noise_fbmValue2(P * pulp + 41.2, 3) - 0.5) * 2.0;
    let gate = smoothstep(0.996, 0.999, hash_12(floor(P / fleck) + 3.7));
    let blob = 1.0 - smoothstep(0.12, 0.48, length(fract(P / fleck) - 0.5));
    return saturate(p * (1.0 - gate * blob * (0.15 + 0.3 * tooth)));
}

fn paper_grain(P: vec2f) -> f32 {
    return (noise_value2(P / 1.3 + 7.7) - 0.5) * 1.4 + (hash_12(floor(P) + 29.0) - 0.5);
}

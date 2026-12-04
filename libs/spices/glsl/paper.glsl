// paper: a sheet's fibre, tooth and grain, for prints that sit on paper.
// Needs Spices/glsl/hash.glsl and noise.glsl pasted in first.
// P is in paper px: pixels of a sheet about 1100 px wide; scale P to keep
// the fibre the same size at other sizes.
//
//   vec3  paper_stock(vec2 P)
//   vec3  paper_stock(vec2 P, vec3 scale)
//                                    fibre height at three scales, each
//                                    0..1: long coarse fibre along the
//                                    feed (down the sheet), a cross
//                                    weave, and fine tooth. scale
//                                    multiplies each layer's frequency:
//                                    2 makes that layer half the size
//                                    (without it, vec3(1.0))
//   float paper_fibre(vec3 s)        one height from those, 0..1, for
//                                    ragged ink edges
//   float paper_resist(vec3 s)       0..1 where raised fibre refuses ink:
//                                    pinholes and speckle in solids
//   vec3  paper_sheet(vec2 P, vec3 s, vec3 base, float tooth)
//   vec3  paper_sheet(vec2 P, vec3 s, vec3 base, float tooth,
//                     float fibre, vec3 tint, float pulp, float fleck)
//                                    the bare sheet in linear colour: base
//                                    with fibre, faint warm and cool pulp
//                                    and rare dark flecks. tooth 0 smooth,
//                                    1 rough. At tooth 1: fibre is how far
//                                    fibre lightens and darkens the sheet,
//                                    tint the pulp's colour swing. pulp is
//                                    the pulp blotches' frequency per paper
//                                    px; fleck the fleck grid's cell, paper
//                                    px. Without them: 0.09,
//                                    vec3(0.02, 0.006, -0.012), 0.011, 3.4
//   float paper_grain(vec2 P)        fine grain, about -1..1, as a scan of
//                                    the sheet shows it
//
// The defaults are the values the overprint proof was tuned with; leaving
// them out draws exactly what this spice always drew.
//
// Needs "precision highp float;" (see hash). Safe inputs: P from 0 to about
// 20,000 paper px. paper_stock's fine tooth samples float-hash noise at
// P * 4.1 (times scale.z), and that noise holds to about 100,000 (see noise).
//
// From an earlier overprint proof shader of ours,
// by way of Flux's print and Riso Dots, which each carried a copy. GLSL ES
// 3.00 (WebGL2). Matches Spices/metal/paper.metal.

vec3 paper_stock(vec2 P, vec3 scale) {
    float coarse = noise_fbmValue2(P * vec2(0.105, 0.017) * scale.x, 3);
    float mid = noise_fbmValue2(P * vec2(0.032, 0.085) * scale.y, 3) * 0.55 + noise_fbmValue2(P * vec2(0.11, 0.038) * scale.y, 3) * 0.45;
    float fine = noise_value2(P * 1.6 * scale.z + 3.1) * 0.55 + noise_value2(P * 4.1 * scale.z + 19.7) * 0.45;
    return vec3(coarse, mid, fine);
}

vec3 paper_stock(vec2 P) {
    return paper_stock(P, vec3(1.0));
}

float paper_fibre(vec3 s) {
    return s.x * 0.3 + s.y * 0.4 + s.z * 0.3;
}

float paper_resist(vec3 s) {
    return smoothstep(0.6, 0.85, s.y * 0.42 + s.z * 0.58);
}

vec3 paper_sheet(vec2 P, vec3 s, vec3 base, float tooth, float fibre, vec3 tint, float pulp, float fleck) {
    float fib = (s.x * 0.38 + s.y * 0.37 + s.z * 0.25 - 0.5) * 2.0;
    vec3 p = base * (1.0 - tooth * fibre * fib);
    p += tint * tooth * (noise_fbmValue2(P * pulp + 41.2, 3) - 0.5) * 2.0;
    float gate = smoothstep(0.996, 0.999, hash_12(floor(P / fleck) + 3.7));
    float blob = 1.0 - smoothstep(0.12, 0.48, length(fract(P / fleck) - 0.5));
    return clamp(p * (1.0 - gate * blob * (0.15 + 0.3 * tooth)), 0.0, 1.0);
}

vec3 paper_sheet(vec2 P, vec3 s, vec3 base, float tooth) {
    return paper_sheet(P, s, base, tooth, 0.09, vec3(0.02, 0.006, -0.012), 0.011, 3.4);
}

float paper_grain(vec2 P) {
    return (noise_value2(P / 1.3 + 7.7) - 0.5) * 1.4 + (hash_12(floor(P) + 29.0) - 0.5);
}

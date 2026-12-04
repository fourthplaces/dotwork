// paper: a sheet's fibre, tooth and grain, for prints that sit on paper.
// Needs the hash and noise spices first (spices: ["hash", "noise", "paper"]).
// P is in paper px: pixels of a sheet about 1100 px wide; scale P to keep
// the fibre the same size at other sizes.
//
//   float3 paper_stock(float2 P, float3 scale = 1)
//                                      fibre height at three scales, each
//                                      0..1: long coarse fibre along the
//                                      feed (down the sheet), a cross
//                                      weave, and fine tooth. scale
//                                      multiplies each layer's frequency:
//                                      2 makes that layer half the size
//   float  paper_fibre(float3 s)       one height from those, 0..1, for
//                                      ragged ink edges
//   float  paper_resist(float3 s)      0..1 where raised fibre refuses ink:
//                                      pinholes and speckle in solids
//   float3 paper_sheet(float2 P, float3 s, float3 base, float tooth,
//                      float fibre = 0.09,
//                      float3 tint = float3(0.02, 0.006, -0.012),
//                      float pulp = 0.011, float fleck = 3.4)
//                                      the bare sheet in linear colour: base
//                                      with fibre, faint warm and cool pulp
//                                      and rare dark flecks. tooth 0 smooth,
//                                      1 rough. At tooth 1: fibre is how far
//                                      fibre lightens and darkens the sheet,
//                                      tint the pulp's colour swing. pulp is
//                                      the pulp blotches' frequency per paper
//                                      px; fleck the fleck grid's cell, paper px
//   float  paper_grain(float2 P)       fine grain, about -1..1, as a scan of
//                                      the sheet shows it
//
// The defaults are the values the overprint proof was tuned with; leaving
// them out draws exactly what this spice always drew.
//
// Safe inputs: P from 0 to about 20,000 paper px. paper_stock's fine tooth
// samples float-hash noise at P * 4.1 (times scale.z), and that noise holds
// to about 100,000 (see noise).
//
// From an earlier overprint proof shader of ours,
// by way of Flux's print and Riso Dots, which each carried a copy. Matches
// Spices/glsl/paper.glsl.

inline float3 paper_stock(float2 P, float3 scale = float3(1.0)) {
    float coarse = noise_fbmValue2(P * float2(0.105, 0.017) * scale.x, 3);
    float mid = noise_fbmValue2(P * float2(0.032, 0.085) * scale.y, 3) * 0.55 + noise_fbmValue2(P * float2(0.11, 0.038) * scale.y, 3) * 0.45;
    float fine = noise_value2(P * 1.6 * scale.z + 3.1) * 0.55 + noise_value2(P * 4.1 * scale.z + 19.7) * 0.45;
    return float3(coarse, mid, fine);
}

inline float paper_fibre(float3 s) {
    return s.x * 0.3 + s.y * 0.4 + s.z * 0.3;
}

inline float paper_resist(float3 s) {
    return smoothstep(0.6, 0.85, s.y * 0.42 + s.z * 0.58);
}

inline float3 paper_sheet(float2 P, float3 s, float3 base, float tooth,
                          float fibre = 0.09, float3 tint = float3(0.02, 0.006, -0.012),
                          float pulp = 0.011, float fleck = 3.4) {
    float fib = (s.x * 0.38 + s.y * 0.37 + s.z * 0.25 - 0.5) * 2.0;
    float3 p = base * (1.0 - tooth * fibre * fib);
    p += tint * tooth * (noise_fbmValue2(P * pulp + 41.2, 3) - 0.5) * 2.0;
    float gate = smoothstep(0.996, 0.999, hash_12(floor(P / fleck) + 3.7));
    float blob = 1.0 - smoothstep(0.12, 0.48, length(fract(P / fleck) - 0.5));
    return saturate(p * (1.0 - gate * blob * (0.15 + 0.3 * tooth)));
}

inline float paper_grain(float2 P) {
    return (noise_value2(P / 1.3 + 7.7) - 0.5) * 1.4 + (hash_12(floor(P) + 29.0) - 0.5);
}

// The print's press: the source, shifted by `shift`, inked with `ink` where the grain (the edge
// `noise.out` -> `press.grain`) is dark. A dotwork-shader kernel.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let base = textureSample(source_tex, source_samp, uv + vec2<f32>(params.shift, 0.0)).rgb;
    let grain = textureSample(grain_tex, grain_samp, uv).r;
    let inked = mix(params.ink.rgb, base, smoothstep(0.35, 0.65, grain));
    return vec4<f32>(inked, 1.0);
}

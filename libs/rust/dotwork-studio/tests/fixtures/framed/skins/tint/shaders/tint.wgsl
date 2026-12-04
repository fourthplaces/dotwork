// The tint: the source slot (input `source`, from the edge `source` -> `main.source`) warmed by
// `strength`. A dotwork-shader kernel.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let base = textureSample(source_tex, source_samp, uv).rgb;
    let warm = base * vec3<f32>(1.0, 0.85, 0.7);
    return vec4<f32>(mix(base, warm, params.strength), 1.0);
}

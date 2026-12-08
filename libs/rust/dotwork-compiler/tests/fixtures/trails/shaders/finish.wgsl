// The finish: the simulation's output (input `source`, from the edge `sim.out` -> `finish.source`)
// tinted by `tint`, a little dimmer when the host asks for calm. A dotwork-shader kernel.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let glow = textureSample(source_tex, source_samp, uv).r;
    let level = mix(1.0, 0.85, frame.calm);
    return vec4<f32>(params.tint.rgb * glow * level, 1.0);
}

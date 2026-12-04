// The simulation: last frame (`prev`, bound because the pass has feedback) fades by `decay`, and
// sparks land where lt::hash says. A dotwork-shader kernel: frame, params, prev and the entry points
// come from the compiler.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let last = textureSample(prev_tex, prev_samp, uv).r;
    let cell = floor(uv * frame.resolution) + vec2<f32>(f32(frame.frame_index), 0.0);
    let spark = select(0.0, 1.0, hash_12(cell) > 1.0 - 0.01 * params.spark);
    return vec4<f32>(max(last * params.decay, spark), 0.0, 0.0, 1.0);
}

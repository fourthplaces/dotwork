fn shade(uv: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(uv * params.gain, frame.calm, 1.0);
}

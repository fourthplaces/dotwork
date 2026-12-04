// The base: an ink ramp across the frame, mixed between its axes by `spread`, speckled by lt::hash.
// A dotwork-shader kernel: frame, params and the entry points come from the compiler.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let speckle = hash_12(floor(uv * frame.resolution)) * 0.1;
    let level = mix(uv.x, uv.y, params.spread) + speckle;
    return vec4<f32>(params.ink.rgb * level, 1.0);
}

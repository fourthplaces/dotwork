// The poster's paint: bands of the skin's ink swirled by `swirl`, speckled by lt::hash. A
// dotwork-shader kernel: frame, params and the entry points come from the compiler.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let centre = uv - vec2<f32>(0.5, 0.5);
    let angle = atan2(centre.y, centre.x) + params.swirl * 6.2831853 * length(centre);
    let band = 0.5 + 0.5 * sin(angle * 3.0 + frame.ambient_secs);
    let speck = hash_12(floor(uv * frame.resolution)) * 0.1;
    return vec4<f32>(params.ink.rgb * band + vec3<f32>(speck), 1.0);
}

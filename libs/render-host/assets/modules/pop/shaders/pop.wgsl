// Pop: wobbly dotted grid with spring open/shut motion.
// Uses dw::hash (hash_12) and dw::noise (noise_value2).

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let h = max(frame.resolution.y, 1.0);
    let aspect = frame.resolution.x / h;
    let g = vec2<f32>(uv.x * aspect, uv.y) * max(params.cells, 1.0);
    let cell = floor(g);
    let f = fract(g) - vec2<f32>(0.5, 0.5);
    let n = noise_value2(g * 3.0 + params.seed.zw * 311.0);
    let r = 0.42 * params.open * (0.55 + 0.45 * hash_12(cell + floor(params.seed.xy * 997.0)));
    let w = params.wobble * 0.12 * (n - 0.5);
    let px = max(params.cells, 1.0) / h;
    let dot_mask = 1.0 - smoothstep(-px, px, length(f) - r - w);
    let col = mix(params.paper.rgb, params.ink.rgb, dot_mask);
    return vec4<f32>(col, 1.0);
}

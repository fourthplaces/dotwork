// The print's grain: the source's light broken up by noise as strong as `grain`, from lt::hash and
// the print's own `speckle` spice (spices/wgsl/speckle.wgsl in this folder). A dotwork-shader kernel.

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let light = dot(textureSample(source_tex, source_samp, uv).rgb, vec3<f32>(0.299, 0.587, 0.114));
    let cell = floor(uv * frame.resolution);
    let noise = 0.5 * (hash_12(cell) + speckle_at(cell)) - 0.5;
    let value = light + noise * params.grain;
    return vec4<f32>(value, value, value, 1.0);
}

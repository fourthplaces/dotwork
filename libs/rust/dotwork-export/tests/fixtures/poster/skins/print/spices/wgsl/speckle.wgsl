// The print's own spice: a cheap per-cell speckle in [0, 1).

fn speckle_at(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

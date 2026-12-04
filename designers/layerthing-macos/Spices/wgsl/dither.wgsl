// dither: thresholds for turning a tone into on and off pixels without
// banding. Compare a tone against the threshold, or hand both to
// dither_quantize for a few levels instead of two.
//
//   fn dither_bayer4(pixel: vec2i) -> f32    ordered 4x4 Bayer threshold, 0..1
//   fn dither_bayer8(pixel: vec2i) -> f32    ordered 8x8 Bayer threshold, 0..1: the
//                                            crosshatch look of old screens
//   fn dither_ign(pixel: vec2f) -> f32       interleaved gradient noise (Jimenez,
//                                            2014): an even, almost blue-noise
//                                            threshold, 0..1, with no table
//   fn dither_quantize(v: f32, levels: f32, threshold: f32) -> f32
//                                            v (0..1) on `levels` steps, the threshold
//                                            choosing between the two nearest
//
// Pass whole pixel positions, or cells of several pixels for a coarse
// dither.
//
// Safe inputs: the Bayer functions take any pixel. dither_ign keeps its
// pattern for pixel positions up to about 65,000, with 2,048 threshold levels
// there (plenty for 8-bit tones); by 262,000 it is down to 512 levels and its
// average drifts. Measured on Apple GPUs with the Metal twin.
//
// WGSL (WebGPU). Matches Spices/metal/dither.metal.

// A Bayer index: the bits of x ^ y and y, interleaved finest first.
fn dither_index_(pixel: vec2i, bits: u32) -> u32 {
    let x = u32(pixel.x);
    let y = u32(pixel.y);
    let xy = x ^ y;
    var v = 0u;
    for (var k = 0u; k < bits; k++) {
        v = (v << 2u) | (((xy >> k) & 1u) << 1u) | ((y >> k) & 1u);
    }
    return v;
}

fn dither_bayer4(pixel: vec2i) -> f32 {
    return (f32(dither_index_(pixel, 2u)) + 0.5) / 16.0;
}

fn dither_bayer8(pixel: vec2i) -> f32 {
    return (f32(dither_index_(pixel, 3u)) + 0.5) / 64.0;
}

fn dither_ign(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2f(0.06711056, 0.00583715))));
}

fn dither_quantize(v: f32, levels: f32, threshold: f32) -> f32 {
    let steps = max(levels - 1.0, 1.0);
    return saturate(floor(saturate(v) * steps + threshold) / steps);
}

// dither: thresholds for turning a tone into on and off pixels without
// banding. Compare a tone against the threshold, or hand both to
// dither_quantize for a few levels instead of two.
//
//   float dither_bayer4(ivec2 pixel)   ordered 4x4 Bayer threshold, 0..1
//   float dither_bayer8(ivec2 pixel)   ordered 8x8 Bayer threshold, 0..1: the
//                                      crosshatch look of old screens
//   float dither_ign(vec2 pixel)       interleaved gradient noise (Jimenez,
//                                      2014): an even, almost blue-noise
//                                      threshold, 0..1, with no table
//   float dither_quantize(float v, float levels, float threshold)
//                                      v (0..1) on `levels` steps, the threshold
//                                      choosing between the two nearest
//
// Pass whole pixel positions, or cells of several pixels for a coarse
// dither. GLSL ES 3.00 (WebGL2); needs "precision highp float;" (a mediump
// float may be 16-bit, which has no fraction left past 1,024, and
// dither_ign breaks), and the Bayer functions need "precision highp int;".
// Matches Spices/metal/dither.metal.
//
// Safe inputs, in highp: the Bayer functions take any pixel. dither_ign keeps
// its pattern for pixel positions up to about 65,000, with 2,048 threshold
// levels there (plenty for 8-bit tones); by 262,000 it is down to 512 levels
// and its average drifts. Checked on Apple GPUs with the Metal twin of this file.

// A Bayer index: the bits of x ^ y and y, interleaved finest first.
uint dither_index_(ivec2 pixel, uint bits) {
    uint x = uint(pixel.x), y = uint(pixel.y), xy = x ^ y, v = 0u;
    for (uint k = 0u; k < bits; k++) {
        v = (v << 2u) | (((xy >> k) & 1u) << 1u) | ((y >> k) & 1u);
    }
    return v;
}

float dither_bayer4(ivec2 pixel) {
    return (float(dither_index_(pixel, 2u)) + 0.5) / 16.0;
}

float dither_bayer8(ivec2 pixel) {
    return (float(dither_index_(pixel, 3u)) + 0.5) / 64.0;
}

float dither_ign(vec2 pixel) {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2(0.06711056, 0.00583715))));
}

float dither_quantize(float v, float levels, float threshold) {
    float steps = max(levels - 1.0, 1.0);
    return clamp(floor(clamp(v, 0.0, 1.0) * steps + threshold) / steps, 0.0, 1.0);
}

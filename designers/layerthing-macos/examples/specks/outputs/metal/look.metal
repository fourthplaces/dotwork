// Specks: a grid of dots, each a random size from the seed.
//
// The app pastes the prelude (LTVertexOut, LTFrame), the generated LTDials
// struct and the hash spice above this file. Every dial is a float4: a number
// or a bool is in .x, a colour in .rgb, a seed in all four.

fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    // Square cells counted down the canvas height, so any canvas shape keeps round dots.
    float2 g = in.uv * frame.size / frame.size.y * d.cells.x;
    float2 cell = floor(g);
    float2 f = fract(g) - 0.5;
    float r = 0.45 * d.size.x * (0.4 + 0.6 * hash_12(cell + floor(d.seed.xy * 997.0)));
    float dist = d.square.x > 0.5 ? max(abs(f.x), abs(f.y)) : length(f);
    float px = d.cells.x / frame.size.y;
    float dot = 1.0 - smoothstep(-px, px, dist - r);
    return float4(mix(d.paper.rgb, d.ink.rgb, dot), 1.0);
}

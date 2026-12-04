// Screen: two inks through halftone screens, on paper.
//
// Everything is measured in paper px, pixels of a sheet 1100 wide, so the dots
// and the paper's fibre stay the same size at any canvas size. Needs the
// spices hash, noise, color, halftone and paper.

constant float SC_SHEET = 1100.0;

// How much of one ink the picture wants at P, 0 to 1.
static float sc_cover(int field, float2 uv, float2 P, float4 seed, float which) {
    if (field == 1) return which < 0.5 ? uv.x : 1.0 - uv.y;
    float n = noise_fbmValue2(P * 0.0032 + seed.xy * 53.0 + which * 17.3, 3);
    return smoothstep(0.32, 0.72, n);
}

static float sc_ink(int kind, float cov, float2 P, float degrees, float cell, float px) {
    float angle = degrees * 0.0174533;
    if (kind == 0) return halftone_round(cov, P, angle, cell, px);
    if (kind == 1) return halftone_euclid(cov, P, angle, cell, px);
    return halftone_line(cov, P, angle, cell, px);
}

fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    float px = SC_SHEET / frame.size.x;            // one device pixel, in paper px
    float2 P = in.uv * frame.size * px;
    int field = int(d.field.x + 0.5);
    int kind = int(d.screen.x + 0.5);

    float3 stock = paper_stock(P);
    float3 sheet = paper_sheet(P, stock, color_toLinear(d.paper.rgb), d.tooth.x);
    // Raised fibre refuses a little ink.
    float take = 1.0 - 0.55 * d.tooth.x * paper_resist(stock);

    float c1 = halftone_gain(sc_cover(field, in.uv, P, d.seed, 0.0), d.gain.x);
    float c2 = halftone_gain(sc_cover(field, in.uv, P, d.seed, 1.0), d.gain.x);
    float a1 = sc_ink(kind, c1, P, d.angle1.x, d.cell.x, px) * take;
    float a2 = sc_ink(kind, c2, P, d.angle2.x, d.cell.x, px) * take;

    // Inks are films: each multiplies the light coming back off the paper.
    float3 colour = sheet;
    colour *= mix(float3(1.0), color_toLinear(d.ink1.rgb), a1);
    colour *= mix(float3(1.0), color_toLinear(d.ink2.rgb), a2);
    return float4(color_toSRGB(colour), 1.0);
}

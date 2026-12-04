// Tide: bands of colour that drift.
//
// A Metal canvas draws only when a dial changes or a transition runs, so the
// motion comes from states. The hidden dial `phase` runs 0 to 1 in a loop that
// never ends; `lift` follows taps; `tilt` follows the scroll input. Needs the
// spices hash, noise and color.

constant float TD_TAU = 6.2831853;

// The colour of band k of n, top to bottom, mixed through OKLab so the middle
// bands keep their colour instead of going grey.
static float3 td_band(float k, float n, float3 top, float3 bottom) {
    return color_mixOKLab(top, bottom, saturate(k / max(n - 1.0, 1.0)));
}

fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    float aspect = frame.size.x / frame.size.y;
    float2 p = float2((in.uv.x - 0.5) * aspect, in.uv.y - 0.5);

    // phase walks a circle through the noise, so the loop closes with no jump.
    float a = d.phase.x * TD_TAU;
    float2 drift = 0.45 * float2(cos(a), sin(a));
    float bend = d.wobble.x * 0.22 * noise_gradient2(p * 2.2 + d.seed.xy * 37.0 + drift);

    float v = d.shape.x < 0.5
        ? in.uv.y + d.tilt.x * 0.6 * (in.uv.x - 0.5)
        : length(p) * 1.4;
    v = saturate(v + bend);

    float n = d.bands.x;
    float f = v * n;
    float k = min(floor(f), n - 1.0);
    float into = f - k;                       // 0 at a band's top edge, 1 at its bottom

    float3 top = color_toLinear(d.top.rgb);
    float3 bottom = color_toLinear(d.bottom.rgb);
    float3 colour = td_band(k, n, top, bottom);

    // One soft pixel between bands.
    float px = n / frame.size.y;
    colour = mix(td_band(max(k - 1.0, 0.0), n, top, bottom), colour, smoothstep(0.0, px * 1.5, into));

    // Lifted: each band casts a shadow on the one below it.
    colour *= 1.0 - d.lift.x * 0.32 * exp(-into * 7.0) * step(0.5, k);

    if (d.grain.x > 0.5) {
        colour += (hash_12(in.position.xy + d.seed.zw * 91.0) - 0.5) * 0.03;
    }
    return float4(color_toSRGB(colour), 1.0);
}

// blend: the standard blend modes, as in CSS mix-blend-mode, per the W3C
// Compositing and Blending spec. Each mixes a source colour s over a
// backdrop b, both 0..1, and returns the blended colour. The modes are
// defined on encoded (sRGB) values, so feed sRGB to match other tools.
//
//   vec3 blend_darken(b, s)      blend_multiply(b, s)    blend_colorBurn(b, s)
//   vec3 blend_linearBurn(b, s)  blend_darkerColor(b, s)
//   vec3 blend_lighten(b, s)     blend_screen(b, s)      blend_colorDodge(b, s)
//   vec3 blend_add(b, s)         blend_lighterColor(b, s)
//   vec3 blend_overlay(b, s)     blend_softLight(b, s)   blend_hardLight(b, s)
//   vec3 blend_vividLight(b, s)  blend_linearLight(b, s) blend_pinLight(b, s)
//   vec3 blend_hardMix(b, s)
//   vec3 blend_difference(b, s)  blend_exclusion(b, s)   blend_subtract(b, s)
//   vec3 blend_divide(b, s)
//   vec3 blend_hue(b, s)         blend_saturation(b, s)  blend_color(b, s)
//   vec3 blend_luminosity(b, s)
//   vec3 blend_mode(int mode, b, s)
//          by number, in the usual menu order: 0 normal, 1 darken, 2 multiply,
//          3 colour burn, 4 linear burn, 5 darker colour, 6 lighten, 7 screen,
//          8 colour dodge, 9 add, 10 lighter colour, 11 overlay, 12 soft light,
//          13 hard light, 14 vivid light, 15 linear light, 16 pin light,
//          17 hard mix, 18 difference, 19 exclusion, 20 subtract, 21 divide,
//          22 hue, 23 saturation, 24 colour, 25 luminosity. A choice dial's
//          index fits straight in.
//   vec4 blend_over(vec4 backdrop, vec4 source, vec3 mixed)
//          composite with straight alpha: the blended colour only where the
//          backdrop has paint, the plain source over transparency
//
// Ported from an earlier app's WGSL layer compositor. GLSL ES 3.00 (WebGL2). Matches
// Spices/metal/blend.metal.

float blend_lum_(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }

vec3 blend_clip_(vec3 c) {
    float l = blend_lum_(c);
    float n = min(c.r, min(c.g, c.b)), x = max(c.r, max(c.g, c.b));
    if (n < 0.0) c = l + (c - l) * l / max(l - n, 1e-6);
    if (x > 1.0) c = l + (c - l) * (1.0 - l) / max(x - l, 1e-6);
    return c;
}

vec3 blend_setLum_(vec3 c, float l) { return blend_clip_(c + (l - blend_lum_(c))); }

float blend_sat_(vec3 c) { return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)); }

vec3 blend_setSat_(vec3 c, float s) {
    float n = min(c.r, min(c.g, c.b)), x = max(c.r, max(c.g, c.b));
    return x <= n ? vec3(0.0) : (c - n) * s / (x - n);
}

vec3 blend_darken(vec3 b, vec3 s) { return min(b, s); }
vec3 blend_multiply(vec3 b, vec3 s) { return b * s; }
vec3 blend_colorBurn(vec3 b, vec3 s) {
    vec3 r = 1.0 - min(vec3(1.0), (1.0 - b) / max(s, vec3(1e-6)));
    r = mix(r, vec3(0.0), lessThanEqual(s, vec3(0.0)));
    return mix(r, vec3(1.0), greaterThanEqual(b, vec3(1.0)));
}
vec3 blend_linearBurn(vec3 b, vec3 s) { return max(vec3(0.0), b + s - 1.0); }
vec3 blend_darkerColor(vec3 b, vec3 s) { return blend_lum_(b) < blend_lum_(s) ? b : s; }
vec3 blend_lighten(vec3 b, vec3 s) { return max(b, s); }
vec3 blend_screen(vec3 b, vec3 s) { return b + s - b * s; }
vec3 blend_colorDodge(vec3 b, vec3 s) {
    vec3 r = min(vec3(1.0), b / max(1.0 - s, vec3(1e-6)));
    r = mix(r, vec3(1.0), greaterThanEqual(s, vec3(1.0)));
    return mix(r, vec3(0.0), lessThanEqual(b, vec3(0.0)));
}
vec3 blend_add(vec3 b, vec3 s) { return min(vec3(1.0), b + s); }
vec3 blend_lighterColor(vec3 b, vec3 s) { return blend_lum_(b) > blend_lum_(s) ? b : s; }
vec3 blend_hardLight(vec3 b, vec3 s) {
    return mix(1.0 - 2.0 * (1.0 - b) * (1.0 - s), 2.0 * b * s, lessThanEqual(s, vec3(0.5)));
}
vec3 blend_overlay(vec3 b, vec3 s) { return blend_hardLight(s, b); }
vec3 blend_softLight(vec3 b, vec3 s) {
    vec3 d = mix(sqrt(b), ((16.0 * b - 12.0) * b + 4.0) * b, lessThanEqual(b, vec3(0.25)));
    return mix(b + (2.0 * s - 1.0) * (d - b), b - (1.0 - 2.0 * s) * b * (1.0 - b), lessThanEqual(s, vec3(0.5)));
}
vec3 blend_vividLight(vec3 b, vec3 s) {
    return mix(blend_colorDodge(b, 2.0 * s - 1.0), blend_colorBurn(b, 2.0 * s), lessThanEqual(s, vec3(0.5)));
}
vec3 blend_linearLight(vec3 b, vec3 s) { return clamp(b + 2.0 * s - 1.0, 0.0, 1.0); }
vec3 blend_pinLight(vec3 b, vec3 s) {
    return mix(max(b, 2.0 * s - 1.0), min(b, 2.0 * s), lessThanEqual(s, vec3(0.5)));
}
vec3 blend_hardMix(vec3 b, vec3 s) { return step(vec3(1.0), b + s); }
vec3 blend_difference(vec3 b, vec3 s) { return abs(b - s); }
vec3 blend_exclusion(vec3 b, vec3 s) { return b + s - 2.0 * b * s; }
vec3 blend_subtract(vec3 b, vec3 s) { return max(vec3(0.0), b - s); }
vec3 blend_divide(vec3 b, vec3 s) {
    return mix(min(vec3(1.0), b / max(s, vec3(1e-6))), vec3(1.0), lessThanEqual(s, vec3(0.0)));
}
vec3 blend_hue(vec3 b, vec3 s) { return blend_setLum_(blend_setSat_(s, blend_sat_(b)), blend_lum_(b)); }
vec3 blend_saturation(vec3 b, vec3 s) { return blend_setLum_(blend_setSat_(b, blend_sat_(s)), blend_lum_(b)); }
vec3 blend_color(vec3 b, vec3 s) { return blend_setLum_(s, blend_lum_(b)); }
vec3 blend_luminosity(vec3 b, vec3 s) { return blend_setLum_(b, blend_lum_(s)); }

vec3 blend_mode(int mode, vec3 b, vec3 s) {
    switch (mode) {
        case 1: return blend_darken(b, s);
        case 2: return blend_multiply(b, s);
        case 3: return blend_colorBurn(b, s);
        case 4: return blend_linearBurn(b, s);
        case 5: return blend_darkerColor(b, s);
        case 6: return blend_lighten(b, s);
        case 7: return blend_screen(b, s);
        case 8: return blend_colorDodge(b, s);
        case 9: return blend_add(b, s);
        case 10: return blend_lighterColor(b, s);
        case 11: return blend_overlay(b, s);
        case 12: return blend_softLight(b, s);
        case 13: return blend_hardLight(b, s);
        case 14: return blend_vividLight(b, s);
        case 15: return blend_linearLight(b, s);
        case 16: return blend_pinLight(b, s);
        case 17: return blend_hardMix(b, s);
        case 18: return blend_difference(b, s);
        case 19: return blend_exclusion(b, s);
        case 20: return blend_subtract(b, s);
        case 21: return blend_divide(b, s);
        case 22: return blend_hue(b, s);
        case 23: return blend_saturation(b, s);
        case 24: return blend_color(b, s);
        case 25: return blend_luminosity(b, s);
        default: return s;
    }
}

vec4 blend_over(vec4 backdrop, vec4 source, vec3 mixed) {
    float sa = source.a, ba = backdrop.a;
    vec3 c = sa * (1.0 - ba) * source.rgb + sa * ba * mixed + (1.0 - sa) * ba * backdrop.rgb;
    float a = sa + ba * (1.0 - sa);
    return vec4(c / max(a, 1e-5), a);
}

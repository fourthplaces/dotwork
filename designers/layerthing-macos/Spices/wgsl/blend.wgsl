// blend: the standard blend modes, as in CSS mix-blend-mode, per the W3C
// Compositing and Blending spec. Each mixes a source colour s over a
// backdrop b, both 0..1, and returns the blended colour. The modes are
// defined on encoded (sRGB) values, so feed sRGB to match other tools.
// Every mode takes (b: vec3f, s: vec3f) and returns vec3f:
//
//   blend_darken      blend_multiply     blend_colorBurn
//   blend_linearBurn  blend_darkerColor
//   blend_lighten     blend_screen       blend_colorDodge
//   blend_add         blend_lighterColor
//   blend_overlay     blend_softLight    blend_hardLight
//   blend_vividLight  blend_linearLight  blend_pinLight
//   blend_hardMix
//   blend_difference  blend_exclusion    blend_subtract
//   blend_divide
//   blend_hue         blend_saturation   blend_color
//   blend_luminosity
//   fn blend_mode(mode: i32, b: vec3f, s: vec3f) -> vec3f
//          by number, in the usual menu order: 0 normal, 1 darken, 2 multiply,
//          3 colour burn, 4 linear burn, 5 darker colour, 6 lighten, 7 screen,
//          8 colour dodge, 9 add, 10 lighter colour, 11 overlay, 12 soft light,
//          13 hard light, 14 vivid light, 15 linear light, 16 pin light,
//          17 hard mix, 18 difference, 19 exclusion, 20 subtract, 21 divide,
//          22 hue, 23 saturation, 24 colour, 25 luminosity. A choice dial's
//          index fits straight in.
//   fn blend_over(backdrop: vec4f, source: vec4f, mixed: vec3f) -> vec4f
//          composite with straight alpha: the blended colour only where the
//          backdrop has paint, the plain source over transparency
//
// Ported from an earlier app's WGSL layer compositor by way of the Metal set. WGSL (WebGPU). Matches
// Spices/metal/blend.metal.

fn blend_lum_(c: vec3f) -> f32 { return dot(c, vec3f(0.3, 0.59, 0.11)); }

fn blend_clip_(color: vec3f) -> vec3f {
    var c = color;
    let l = blend_lum_(c);
    let n = min(c.r, min(c.g, c.b));
    let x = max(c.r, max(c.g, c.b));
    if (n < 0.0) { c = l + (c - l) * l / max(l - n, 1e-6); }
    if (x > 1.0) { c = l + (c - l) * (1.0 - l) / max(x - l, 1e-6); }
    return c;
}

fn blend_setLum_(c: vec3f, l: f32) -> vec3f { return blend_clip_(c + (l - blend_lum_(c))); }

fn blend_sat_(c: vec3f) -> f32 { return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)); }

fn blend_setSat_(c: vec3f, s: f32) -> vec3f {
    let n = min(c.r, min(c.g, c.b));
    let x = max(c.r, max(c.g, c.b));
    if (x <= n) { return vec3f(0.0); }
    return (c - n) * s / (x - n);
}

fn blend_darken(b: vec3f, s: vec3f) -> vec3f { return min(b, s); }
fn blend_multiply(b: vec3f, s: vec3f) -> vec3f { return b * s; }
fn blend_colorBurn(b: vec3f, s: vec3f) -> vec3f {
    var r = 1.0 - min(vec3f(1.0), (1.0 - b) / max(s, vec3f(1e-6)));
    r = select(r, vec3f(0.0), s <= vec3f(0.0));
    return select(r, vec3f(1.0), b >= vec3f(1.0));
}
fn blend_linearBurn(b: vec3f, s: vec3f) -> vec3f { return max(vec3f(0.0), b + s - 1.0); }
fn blend_darkerColor(b: vec3f, s: vec3f) -> vec3f { return select(s, b, blend_lum_(b) < blend_lum_(s)); }
fn blend_lighten(b: vec3f, s: vec3f) -> vec3f { return max(b, s); }
fn blend_screen(b: vec3f, s: vec3f) -> vec3f { return b + s - b * s; }
fn blend_colorDodge(b: vec3f, s: vec3f) -> vec3f {
    var r = min(vec3f(1.0), b / max(1.0 - s, vec3f(1e-6)));
    r = select(r, vec3f(1.0), s >= vec3f(1.0));
    return select(r, vec3f(0.0), b <= vec3f(0.0));
}
fn blend_add(b: vec3f, s: vec3f) -> vec3f { return min(vec3f(1.0), b + s); }
fn blend_lighterColor(b: vec3f, s: vec3f) -> vec3f { return select(s, b, blend_lum_(b) > blend_lum_(s)); }
fn blend_hardLight(b: vec3f, s: vec3f) -> vec3f {
    return select(1.0 - 2.0 * (1.0 - b) * (1.0 - s), 2.0 * b * s, s <= vec3f(0.5));
}
fn blend_overlay(b: vec3f, s: vec3f) -> vec3f { return blend_hardLight(s, b); }
fn blend_softLight(b: vec3f, s: vec3f) -> vec3f {
    let d = select(sqrt(b), ((16.0 * b - 12.0) * b + 4.0) * b, b <= vec3f(0.25));
    return select(b + (2.0 * s - 1.0) * (d - b), b - (1.0 - 2.0 * s) * b * (1.0 - b), s <= vec3f(0.5));
}
fn blend_vividLight(b: vec3f, s: vec3f) -> vec3f {
    return select(blend_colorDodge(b, 2.0 * s - 1.0), blend_colorBurn(b, 2.0 * s), s <= vec3f(0.5));
}
fn blend_linearLight(b: vec3f, s: vec3f) -> vec3f { return saturate(b + 2.0 * s - 1.0); }
fn blend_pinLight(b: vec3f, s: vec3f) -> vec3f {
    return select(max(b, 2.0 * s - 1.0), min(b, 2.0 * s), s <= vec3f(0.5));
}
fn blend_hardMix(b: vec3f, s: vec3f) -> vec3f { return step(vec3f(1.0), b + s); }
fn blend_difference(b: vec3f, s: vec3f) -> vec3f { return abs(b - s); }
fn blend_exclusion(b: vec3f, s: vec3f) -> vec3f { return b + s - 2.0 * b * s; }
fn blend_subtract(b: vec3f, s: vec3f) -> vec3f { return max(vec3f(0.0), b - s); }
fn blend_divide(b: vec3f, s: vec3f) -> vec3f {
    return select(min(vec3f(1.0), b / max(s, vec3f(1e-6))), vec3f(1.0), s <= vec3f(0.0));
}
fn blend_hue(b: vec3f, s: vec3f) -> vec3f { return blend_setLum_(blend_setSat_(s, blend_sat_(b)), blend_lum_(b)); }
fn blend_saturation(b: vec3f, s: vec3f) -> vec3f { return blend_setLum_(blend_setSat_(b, blend_sat_(s)), blend_lum_(b)); }
fn blend_color(b: vec3f, s: vec3f) -> vec3f { return blend_setLum_(s, blend_lum_(b)); }
fn blend_luminosity(b: vec3f, s: vec3f) -> vec3f { return blend_setLum_(b, blend_lum_(s)); }

fn blend_mode(mode: i32, b: vec3f, s: vec3f) -> vec3f {
    switch (mode) {
        case 1: { return blend_darken(b, s); }
        case 2: { return blend_multiply(b, s); }
        case 3: { return blend_colorBurn(b, s); }
        case 4: { return blend_linearBurn(b, s); }
        case 5: { return blend_darkerColor(b, s); }
        case 6: { return blend_lighten(b, s); }
        case 7: { return blend_screen(b, s); }
        case 8: { return blend_colorDodge(b, s); }
        case 9: { return blend_add(b, s); }
        case 10: { return blend_lighterColor(b, s); }
        case 11: { return blend_overlay(b, s); }
        case 12: { return blend_softLight(b, s); }
        case 13: { return blend_hardLight(b, s); }
        case 14: { return blend_vividLight(b, s); }
        case 15: { return blend_linearLight(b, s); }
        case 16: { return blend_pinLight(b, s); }
        case 17: { return blend_hardMix(b, s); }
        case 18: { return blend_difference(b, s); }
        case 19: { return blend_exclusion(b, s); }
        case 20: { return blend_subtract(b, s); }
        case 21: { return blend_divide(b, s); }
        case 22: { return blend_hue(b, s); }
        case 23: { return blend_saturation(b, s); }
        case 24: { return blend_color(b, s); }
        case 25: { return blend_luminosity(b, s); }
        default: { return s; }
    }
}

fn blend_over(backdrop: vec4f, source: vec4f, mixed: vec3f) -> vec4f {
    let sa = source.a;
    let ba = backdrop.a;
    let c = sa * (1.0 - ba) * source.rgb + sa * ba * mixed + (1.0 - sa) * ba * backdrop.rgb;
    let a = sa + ba * (1.0 - sa);
    return vec4f(c / max(a, 1e-5), a);
}

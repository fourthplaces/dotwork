// color: colour maths. Colour dials arrive as 0-1 sRGB; do light maths
// (mixing, multiplying ink films, blurring) in linear, and hand sRGB back.
//
//   fn color_toLinear(srgb: vec3f) -> vec3f     sRGB to linear, the exact curve
//   fn color_toSRGB(linear: vec3f) -> vec3f     linear to sRGB, clamped to 0..1
//   fn color_luminance(linear: vec3f) -> f32    relative luminance, Rec. 709 weights
//   fn color_toOKLab(linear: vec3f) -> vec3f    linear sRGB to OKLab (L 0..1, a and b about -0.4..0.4)
//   fn color_fromOKLab(lab: vec3f) -> vec3f     OKLab to linear sRGB, not clamped
//   fn color_mixOKLab(a: vec3f, b: vec3f, t: f32) -> vec3f
//                                               mix two linear colours through OKLab,
//                                               so the middle keeps its lightness and
//                                               hue instead of going muddy
//
// OKLab is Björn Ottosson's (https://bottosson.github.io/posts/oklab/).
// WGSL (WebGPU). Matches Spices/metal/color.metal.

fn color_toLinear(srgb: vec3f) -> vec3f {
    let c = clamp(srgb, vec3f(0.0), vec3f(1.0));
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn color_toSRGB(linear: vec3f) -> vec3f {
    let c = clamp(linear, vec3f(0.0), vec3f(1.0));
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

fn color_luminance(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

fn color_toOKLab(c: vec3f) -> vec3f {
    var l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    var m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    var s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    l = sign(l) * pow(abs(l), 1.0 / 3.0);
    m = sign(m) * pow(abs(m), 1.0 / 3.0);
    s = sign(s) * pow(abs(s), 1.0 / 3.0);
    return vec3f(0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
                 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
                 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s);
}

fn color_fromOKLab(lab: vec3f) -> vec3f {
    var l = lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z;
    var m = lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z;
    var s = lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z;
    l = l * l * l;
    m = m * m * m;
    s = s * s * s;
    return vec3f( 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
                 -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
                 -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s);
}

fn color_mixOKLab(a: vec3f, b: vec3f, t: f32) -> vec3f {
    return color_fromOKLab(mix(color_toOKLab(a), color_toOKLab(b), t));
}

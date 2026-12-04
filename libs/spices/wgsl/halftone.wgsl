// halftone: amplitude-modulated screens, the dots of print. Each turns a
// coverage (0 paper, 1 solid) at point p into ink (0 to 1) through a lattice
// of cells `cell` wide, turned by `angle` radians. px is one device pixel in
// the units of p (1 when p is in pixels), for an edge one pixel soft.
//
//   fn halftone_cell(p: vec2f, angle: f32, cell: f32) -> vec2f
//          where p sits in its cell after turning, -0.5..0.5 each way
//   fn halftone_round(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32
//          round dots whose area is the coverage; past half coverage they
//          turn into round holes of paper at the cell corners
//   fn halftone_euclid(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32
//          the cosine spot: round dots in the tints that chain into a
//          checkerboard at half coverage and close to holes in the shadows,
//          with no jump on the way
//   fn halftone_line(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32
//          lines along the screen angle, thicker with coverage
//   fn halftone_gain(cov: f32, gain: f32) -> f32
//          dot gain: ink spreads, so tints print heavier. gain 0 none, 1 a lot
//
// WGSL (WebGPU). Matches Spices/metal/halftone.metal. Common angles per ink:
// 15, 75, 0, 45.

fn halftone_turn_(p: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(c * p.x - s * p.y, s * p.x + c * p.y);
}

fn halftone_cell(p: vec2f, angle: f32, cell: f32) -> vec2f {
    return fract(halftone_turn_(p, angle) / cell) - 0.5;
}

fn halftone_round(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32 {
    if (cov <= 0.0) { return 0.0; }
    if (cov >= 1.0) { return 1.0; }
    let q = halftone_turn_(p, angle) / cell;
    let edge = 0.5 * px / cell;
    if (cov <= 0.5) {
        let r = length(fract(q) - 0.5);
        let R = sqrt(cov / 3.14159265);
        return 1.0 - smoothstep(R - edge, R + edge, r);
    }
    let r = length(fract(q + 0.5) - 0.5);
    let R = sqrt((1.0 - cov) / 3.14159265);
    return smoothstep(R - edge, R + edge, r);
}

fn halftone_euclid(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32 {
    if (cov <= 0.0) { return 0.0; }
    if (cov >= 1.0) { return 1.0; }
    let q = halftone_turn_(p, angle) * (6.2831853 / cell);
    let spot = 0.5 - 0.25 * (cos(q.x) + cos(q.y));
    // How fast the spot changes here, so the edge stays a pixel wide.
    let slope = 0.25 * (6.2831853 / cell) * length(vec2f(sin(q.x), sin(q.y)));
    let w = 0.5 * px * slope + 1e-4;
    return smoothstep(spot - w, spot + w, cov);
}

fn halftone_line(cov: f32, p: vec2f, angle: f32, cell: f32, px: f32) -> f32 {
    if (cov <= 0.0) { return 0.0; }
    if (cov >= 1.0) { return 1.0; }
    let d = abs(fract(halftone_turn_(p, angle).y / cell) - 0.5) * 2.0;
    let w = px / cell;
    return 1.0 - smoothstep(cov - w, cov + w, d);
}

fn halftone_gain(cov: f32, gain: f32) -> f32 {
    return 1.0 - pow(1.0 - saturate(cov), 1.0 + 2.0 * gain);
}

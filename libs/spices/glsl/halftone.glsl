// halftone: amplitude-modulated screens, the dots of print. Each turns a
// coverage (0 paper, 1 solid) at point p into ink (0 to 1) through a lattice
// of cells `cell` wide, turned by `angle` radians. px is one device pixel in
// the units of p (1 when p is in pixels), for an edge one pixel soft.
//
//   vec2  halftone_cell(vec2 p, float angle, float cell)
//         where p sits in its cell after turning, -0.5..0.5 each way
//   float halftone_round(float cov, vec2 p, float angle, float cell, float px)
//         round dots whose area is the coverage; past half coverage they
//         turn into round holes of paper at the cell corners
//   float halftone_euclid(float cov, vec2 p, float angle, float cell, float px)
//         the cosine spot: round dots in the tints that chain into a
//         checkerboard at half coverage and close to holes in the shadows,
//         with no jump on the way
//   float halftone_line(float cov, vec2 p, float angle, float cell, float px)
//         lines along the screen angle, thicker with coverage
//   float halftone_gain(float cov, float gain)
//         dot gain: ink spreads, so tints print heavier. gain 0 none, 1 a lot
//
// GLSL ES 3.00 (WebGL2). Matches Spices/metal/halftone.metal. Common angles
// per ink: 15, 75, 0, 45.

vec2 halftone_turn_(vec2 p, float angle) {
    float c = cos(angle), s = sin(angle);
    return vec2(c * p.x - s * p.y, s * p.x + c * p.y);
}

vec2 halftone_cell(vec2 p, float angle, float cell) {
    return fract(halftone_turn_(p, angle) / cell) - 0.5;
}

float halftone_round(float cov, vec2 p, float angle, float cell, float px) {
    if (cov <= 0.0) return 0.0;
    if (cov >= 1.0) return 1.0;
    vec2 q = halftone_turn_(p, angle) / cell;
    float edge = 0.5 * px / cell;
    if (cov <= 0.5) {
        float r = length(fract(q) - 0.5);
        float R = sqrt(cov / 3.14159265);
        return 1.0 - smoothstep(R - edge, R + edge, r);
    }
    float r = length(fract(q + 0.5) - 0.5);
    float R = sqrt((1.0 - cov) / 3.14159265);
    return smoothstep(R - edge, R + edge, r);
}

float halftone_euclid(float cov, vec2 p, float angle, float cell, float px) {
    if (cov <= 0.0) return 0.0;
    if (cov >= 1.0) return 1.0;
    vec2 q = halftone_turn_(p, angle) * (6.2831853 / cell);
    float spot = 0.5 - 0.25 * (cos(q.x) + cos(q.y));
    // How fast the spot changes here, so the edge stays a pixel wide.
    float slope = 0.25 * (6.2831853 / cell) * length(vec2(sin(q.x), sin(q.y)));
    float w = 0.5 * px * slope + 1e-4;
    return smoothstep(spot - w, spot + w, cov);
}

float halftone_line(float cov, vec2 p, float angle, float cell, float px) {
    if (cov <= 0.0) return 0.0;
    if (cov >= 1.0) return 1.0;
    float d = abs(fract(halftone_turn_(p, angle).y / cell) - 0.5) * 2.0;
    float w = px / cell;
    return 1.0 - smoothstep(cov - w, cov + w, d);
}

float halftone_gain(float cov, float gain) {
    return 1.0 - pow(1.0 - clamp(cov, 0.0, 1.0), 1.0 + 2.0 * gain);
}

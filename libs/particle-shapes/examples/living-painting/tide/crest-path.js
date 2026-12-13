// The crest gesture, one stroke in 3D, after the user's sketch: from the sea the path runs left
// and up in a long rising J, stands nearly upright, turns over the top to the right and toward the
// viewer, and ends in a short hook that fades. No painting here, and nothing is allocated.
//
// Axes, in world units (a pixel at the origin): x right, y UP from the flat mean sea at 0,
// z AWAY from the viewer. Screen units are the 960x720 design pixels.
//
// The shape is drawn as it should look at angle 0, then each point is lifted exactly into 3D at
// its own depth. So the default view matches the sketch, and other angles show a true space curve.

const HOME_X = 480, HOME_Y = 493; // where (0, 0, 0) lands
const EYE = 1350; // eye to origin, also the focal length, so scale is 1 there
// The camera's own yaw and elevation. Together they send sea retreating along +z up and a little
// left on screen: dx/dz = -0.22, dy/dz = -0.36.
const YAW = Math.asin(0.22);
const TILT_SIN = 0.36 / Math.cos(YAW), TILT_COS = Math.sqrt(1 - TILT_SIN * TILT_SIN);
const YAW_SIN = Math.sin(YAW), YAW_COS = Math.cos(YAW);

// Where each of the four cubic pieces ends along q: travel stays nearly even up to the crown
// (q = 0.765), then slows as the lip falls.
const Q1 = 0.385, Q2 = 0.605, Q3 = 0.765;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};

// Cubic Bezier (in its Hermite form) from a to b over a span of q, with slopes da and db per unit
// q. Neighbouring pieces share their end slopes, so tangent and speed are continuous.
function curve(a, da, b, db, t, span) {
  const t2 = t * t, t3 = t2 * t;
  return (2 * t3 - 3 * t2 + 1) * a + (t3 - 2 * t2 + t) * span * da
    + (3 * t2 - 2 * t3) * b + (t3 - t2) * span * db;
}

/**
 * The point at lifetime q (0..1) of the gesture that leaves the sea at (x, 0, z).
 * `height` is the rise (60..390), `roll` the lip's radius (9..65).
 * Fills and returns `out`: { x, y, z, white, alpha }, white and alpha in 0..1.
 */
export function crestPath(x, z, height, roll, q, out) {
  const h = clamp(height, 60, 390), u = clamp(q, 0, 1);
  const wide = h / 365; // the J's size, against the sketch's
  const lip = Math.min(clamp(roll, 9, 65), h * 0.3) / 46; // a low wave cannot hold a big lip
  // The knot where the J turns into the lip. Across is right, up is up, both from the start.
  const neck = h + 1 - 62 * lip, neckX = -155 * wide;
  const tall = neck / 304;
  const neckRise = 560 * Math.min(tall, 1.5 * lip); // a tight lip must not overshoot its crown

  let across, up;
  if (u < Q1) {
    const t = u / Q1;
    across = curve(0, -405 * wide, -134 * wide, -178 * wide, t, Q1);
    up = curve(0, 171 * tall, 177 * tall, 650 * tall, t, Q1);
  } else if (u < Q2) {
    const t = (u - Q1) / (Q2 - Q1);
    across = curve(-134 * wide, -178 * wide, neckX, 70 * lip, t, Q2 - Q1);
    up = curve(177 * tall, 650 * tall, neck, neckRise, t, Q2 - Q1);
  } else if (u < Q3) {
    const t = (u - Q2) / (Q3 - Q2);
    across = curve(neckX, 70 * lip, neckX + 60 * lip, 450 * lip, t, Q3 - Q2);
    up = curve(neck, neckRise, neck + 62 * lip, -14 * lip, t, Q3 - Q2);
  } else {
    const t = (u - Q3) / (1 - Q3);
    across = curve(neckX + 60 * lip, 450 * lip, neckX + 79 * lip, -204 * lip, t, 1 - Q3);
    up = curve(neck + 62 * lip, -14 * lip, neck - 5 * lip, -396 * lip, t, 1 - Q3);
  }

  // The base feeds back into the sea's depth, then the tip peels forward.
  const away = 220 * wide * u * (1 - u) - 60 * lip * u * u * u;

  // Lift (across, up) into 3D at depth `away`: the projection at angle 0, solved for x and y.
  const k = across / EYE, l = up / EYE;
  const sc = YAW_SIN * TILT_COS;
  const reach = EYE + away * YAW_COS * TILT_COS;
  const a = YAW_COS - k * sc, b = k * TILT_SIN;
  const c = YAW_SIN * TILT_SIN - l * sc, d = TILT_COS + l * TILT_SIN;
  const e = away * YAW_SIN + k * reach;
  const f = l * reach - away * YAW_COS * TILT_SIN;
  const det = a * d - b * c;

  out.x = x + (e * d - b * f) / det;
  out.y = (a * f - c * e) / det;
  out.z = z + away;
  out.white = smooth(0.08, 0.74, u);
  out.alpha = smooth(0, 0.12, u) * (1 - smooth(0.82, 1, u));
  return out;
}

/**
 * Pinhole projection of a world point; `angle` (degrees) is extra yaw about the vertical axis
 * through the origin. Fills and returns `out`: { x, y, depth, scale }. depth is the distance from
 * the camera along its view (larger is farther), scale the perspective size there.
 */
export function projectCrest(x, y, z, angle, out) {
  const turn = YAW + (angle * Math.PI) / 180;
  const sin = Math.sin(turn), cos = Math.cos(turn);
  const side = x * cos - z * sin, back = x * sin + z * cos;
  const depth = Math.max(1, EYE + back * TILT_COS - y * TILT_SIN);
  const scale = EYE / depth;
  out.x = HOME_X + side * scale;
  out.y = HOME_Y - (y * TILT_COS + back * TILT_SIN) * scale;
  out.depth = depth;
  out.scale = scale;
  return out;
}

// An articulated rig for the painted gull, in the painting's reference pixels (960 x 720, y down).
// The wing is a real chain, shoulder -> elbow -> wrist -> primaries: each joint turns by its own local
// angle and carries everything beyond it, and dabs near a joint take a share of the turn. Nothing is
// integrated, so any time can be asked for in any order.

export const BODY = 17, WING = 18, FAR_WING = 19;

const BEAT = 2.4, GLIDE = 3.8, PERIOD = 2 * BEAT + GLIDE, LEAD = 0.8, DOWN = 0.45;
const DEG = Math.PI / 180;
const SCALE = 0.94;

const clamp01 = v => (v < 0 ? 0 : v > 1 ? 1 : v);
const smooth = v => { v = clamp01(v); return v * v * (3 - 2 * v); };
const ease = v => { v = clamp01(v); return v * v * v * (v * (v * 6 - 15) + 10); };
const wrap = t => ((((t - LEAD) % PERIOD) + PERIOD) % PERIOD);

// 0 = wing raised (as painted), 1 = bottom of the stroke
function stroke(t) {
  const tau = wrap(t);
  if (tau >= 2 * BEAT) return 0;
  const u = (tau % BEAT) / BEAT;
  return u < DOWN ? ease(u / DOWN) : 1 - ease((u - DOWN) / (1 - DOWN));
}

// 0..1..0 across the recovery only: the elbow and wrist give while the wing comes back up
function recovery(t) {
  const tau = wrap(t);
  if (tau >= 2 * BEAT) return 0;
  const u = (tau % BEAT) / BEAT;
  return u < DOWN ? 0 : Math.sin(Math.PI * (u - DOWN) / (1 - DOWN)) ** 2;
}

function inside(poly, x, y) {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const xi = poly[i][0], yi = poly[i][1], xk = poly[k][0], yk = poly[k][1];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
}

export function gull(config) {
  const { body, wing, shoulder, elbow, wrist, tip } = config;
  const feathers = [wrist[0] + 0.45 * (tip[0] - wrist[0]), wrist[1] + 0.45 * (tip[1] - wrist[1])];
  const joints = [shoulder, elbow, wrist, feathers];
  const unit = (a, b) => {
    const x = b[0] - a[0], y = b[1] - a[1], n = Math.hypot(x, y) || 1;
    return [x / n, y / n];
  };
  const bones = [unit(shoulder, elbow), unit(elbow, wrist), unit(wrist, feathers), unit(feathers, tip)];
  // across each joint, the direction "further out along the wing"
  const axes = bones.map((b, i) => {
    if (!i) return b;
    const x = b[0] + bones[i - 1][0], y = b[1] + bones[i - 1][1], n = Math.hypot(x, y) || 1;
    return [x / n, y / n];
  });
  // where each joint's share starts and how far it takes to become whole (px along its axis)
  const from = [0, -28, -30, -35], over = [115, 56, 60, 70];

  const near = new Float64Array(4), far = new Float64Array(4);
  let pitch = 0, cos = 1, sin = 0, moveX = 0, moveY = 0, tail = 0;
  let farReach = 1, farX = 0, farY = 0, nearReach = 1;

  // opt-in perspective: the stroke swings out of the picture, toward the viewer, instead of hinging in it
  const toward = clamp01(config.toward ?? 0);
  const span = unit(shoulder, tip), chord = [-span[1], span[0]]; // chord: a quarter turn from the span
  const EYE = 1000, SWING = 90 * DEG; // much past a right angle, the mid-wing would fold over itself
  let swingCos = 1, swingSin = 0;

  // (x, y: the painted place, which settles how much this dab swings; p: its posed place, rewritten)
  function project(isFar, x, y, p) {
    const reach = (x - shoulder[0]) * span[0] + (y - shoulder[1]) * span[1];
    const w = smooth((reach - 20) / 190); // nothing at the root, so the shoulder stays sewn on
    if (!w || !swingSin) return;
    const rx = p.x - shoulder[0], ry = p.y - shoulder[1];
    const s = rx * span[0] + ry * span[1], c = rx * chord[0] + ry * chord[1];
    const lift = 1 + (swingCos - 1) * w;
    // nearer things look larger; the far wing swings away and draws in a little
    const depth = reach * w * swingSin * (isFar ? -0.6 : 1), k = EYE / (EYE - depth);
    p.x = shoulder[0] + (s * span[0] + c * chord[0]) * k;
    p.y = shoulder[1] + (s * span[1] * lift + c * chord[1]) * k;
    const lean = Math.atan2(span[1] * lift, span[0]) - Math.atan2(span[1], span[0]);
    p.turn += Math.atan2(Math.sin(lean), Math.cos(lean));
  }
  const posed = { x: 0, y: 0, turn: 0 };

  function begin(t, drawn = 0) {
    const gust = drawn < -1 ? -1 : drawn > 1 ? 1 : drawn || 0;
    const s0 = stroke(t), s1 = stroke(t - 0.08), s2 = stroke(t - 0.17), s3 = stroke(t - 0.3);
    const give = recovery(t - 0.1), flick = recovery(t - 0.26);

    near[0] = -45 * DEG * s0 + 0.022 * gust;
    near[1] = -7 * DEG * s1 + 7 * DEG * give;
    near[2] = 2 * DEG * s2 - 11 * DEG * give + 0.018 * gust;
    near[3] = -4 * DEG * s3 - 7 * DEG * flick + 0.035 * gust;

    // the far wing: the same skeleton seen at a shallower angle, identical at rest so it stays hidden
    far[0] = near[0] * (1 - 0.34 * s0);
    far[1] = near[1] * (1 - 0.2 * s1) + 3 * DEG * s1;
    far[2] = near[2] + 3 * DEG * s2;
    far[3] = near[3];
    nearReach = 1 - 0.07 * Math.sin(Math.PI * s0) ** 2;
    farReach = 1 - 0.2 * s0;
    farX = 16 * s0;
    farY = -5 * s0;

    pitch = 0.022 * Math.sin(t * 0.47) - 0.024 * s1 + 0.008 * gust;
    cos = Math.cos(pitch); sin = Math.sin(pitch);
    moveX = -60 + 30 * Math.sin(t * 0.19) + 5 * Math.sin(t * 0.53);
    moveY = 6 * Math.sin(t * 0.41) - 8 * stroke(t - 0.25) + 2 * gust;
    tail = 0.075 * s3 - 0.035 * give + 0.022 * gust + 0.012 * Math.sin(t * 1.3);

    if (toward) {
      // most of the in-picture hinge gives way to the swing through depth
      near[0] *= 1 - 0.75 * toward;
      far[0] *= 1 - 0.75 * toward;
      swingCos = Math.cos(SWING * toward * s0);
      swingSin = Math.sin(SWING * toward * s0);
      // a gentle surge forward after each stroke, and a longer glide across the sky
      moveX += toward * (24 * Math.sin(t * 0.19) + 14 * stroke(t - 0.45));
    }
  }

  function place(px, py, turn, out) {
    const ox = shoulder[0], oy = shoulder[1];
    const dx = (px - ox) * SCALE, dy = (py - oy) * SCALE;
    out.x = ox + moveX + dx * cos - dy * sin;
    out.y = oy + moveY + dx * sin + dy * cos;
    out.turn = turn + pitch;
    return out;
  }

  function pose(part, x, y, out) {
    let px = x, py = y, turn = 0;
    if (part === WING || part === FAR_WING) {
      const angles = part === FAR_WING ? far : near;
      // outermost joint first, about its painted position: the inner joints then carry it along
      for (let i = 3; i >= 0; i--) {
        const j = joints[i], a = axes[i];
        const share = smooth(((x - j[0]) * a[0] + (y - j[1]) * a[1] - from[i]) / over[i]);
        if (!share) continue;
        const q = angles[i] * share, c = Math.cos(q), s = Math.sin(q);
        const rx = px - j[0], ry = py - j[1];
        px = j[0] + rx * c - ry * s;
        py = j[1] + rx * s + ry * c;
        turn += q;
      }
      // foreshortening, growing out of the shoulder so the root never leaves the body
      const out1 = smooth(((x - shoulder[0]) * axes[0][0] + (y - shoulder[1]) * axes[0][1]) / 150);
      const isFar = part === FAR_WING;
      const reach = 1 + ((isFar ? farReach : nearReach) - 1) * out1;
      px = shoulder[0] + (px - shoulder[0]) * reach + (isFar ? farX * out1 : 0);
      py = shoulder[1] + (py - shoulder[1]) * reach + (isFar ? farY * out1 : 0);
      if (toward) {
        posed.x = px; posed.y = py; posed.turn = turn;
        project(isFar, x, y, posed);
        px = posed.x; py = posed.y; turn = posed.turn;
      }
    } else if (part === BODY) {
      // only the tail feathers bend; head and beak ride the body rigidly
      const share = smooth((shoulder[0] - 60 - x) / 100);
      if (share) {
        const q = tail * share, c = Math.cos(q), s = Math.sin(q);
        const jx = shoulder[0] - 70, jy = shoulder[1] + 35, rx = x - jx, ry = y - jy;
        px = jx + rx * c - ry * s;
        py = jy + rx * s + ry * c;
        turn = q;
      }
    } else {
      out.x = x; out.y = y; out.turn = 0;
      return out;
    }
    return place(px, py, turn, out);
  }

  function role(x, y) {
    return inside(wing, x, y) ? WING : inside(body, x, y) ? BODY : 0;
  }

  begin(0, 0);
  return { role, begin, pose };
}

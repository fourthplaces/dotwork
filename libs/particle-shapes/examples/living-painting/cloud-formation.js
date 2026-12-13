/* ============================================================
   CLOUD FORMATION: the cloud marks given a new rest shape, painted as broken oil brushwork.

   Pure and deterministic, run once at the making. Lobes [cx, cy, rx, ry, tilt = 0, opacity = 1]
   (page px) are merged into a warped density field, periodic in x, and every CLOUD row is settled
   anew over it, lit from the upper left. KEY, CL and every other row are left as they are.
   ============================================================ */
import { CLOUD, PERIOD } from './picture-clouds.js';

const NX = 347, NY = 240, CX = PERIOD / NX, CY = 720 / NY, LX = -0.55, LY = -0.835;
const PALETTE = [[146, 140, 188], [194, 178, 204], [246, 224, 196], [255, 244, 207]];

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  mod = (v, n) => ((v % n) + n) % n,
  fract = v => v - Math.floor(v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453);

/** value noise, -1..1, about `scale` px across, repeating every PERIOD in x */
function noise(x, y, scale, seed) {
  const cells = Math.max(1, Math.round(PERIOD / scale)), u = (x / PERIOD) * cells, v = y / scale,
    i = Math.floor(u), j = Math.floor(v), a = smooth(0, 1, u - i), b = smooth(0, 1, v - j),
    at = (p, q) => hash(mod(p, cells) + q * 57.31, seed) * 2 - 1,
    top = at(i, j) + (at(i + 1, j) - at(i, j)) * a,
    low = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * a;
  return top + (low - top) * b;
}

export function cloudFormation(rows, count, broadEnd, formation) {
  const { HX, HY, TX, TY, LN, SZ, CR, CG, CB, AL, A0, A1, CL } = rows,
    { lobes = [], seed = 1, palette = PALETTE, softness = 1, feather = 1, stroke = 1 } = formation,
    shapes = lobes.map(([cx, cy, rx, ry, tilt = 0, opacity = 1]) =>
      ({ cx, cy, rx, ry, opacity, co: Math.cos(tilt), si: Math.sin(tilt) }));
  if (!shapes.length) return;

  // THE FIELD: how much cloud, how its billow faces the light, and the way paint sweeps round it
  const D = new Float32Array(NX * NY), face = new Float32Array(NX * NY), flow = new Float32Array(NX * NY);
  for (let j = 0, c = 0; j < NY; j++)
    for (let i = 0; i < NX; i++, c++) {
      let x = (i + 0.5) * CX, y = (j + 0.5) * CY, wx = 0, wy = 0;
      [[100, 11], [33, 6], [11, 3], [5, 2]].forEach(([scale, amp], o) => {
        wx += amp * feather * noise(x, y, scale, seed + o * 2);
        wy += amp * feather * noise(x, y, scale, seed + o * 2 + 1);
      });
      x += wx;
      y += wy;
      let sum = 0, weight = 0, best = 0;
      for (const s of shapes) {
        const dx = mod(x - s.cx + PERIOD / 2, PERIOD) - PERIOD / 2, dy = y - s.cy,
          u = (dx * s.co + dy * s.si) / s.rx, v = (dy * s.co - dx * s.si) / s.ry,
          q = Math.hypot(u, v), edge = 9 * softness + 0.01,
          d = s.opacity * smooth(-edge, edge * 1.6, (1 - q) * Math.min(s.rx, s.ry));
        if (!d) continue;
        // (the outward way, back on the page)
        const gx = (u / s.rx) * s.co - (v / s.ry) * s.si, gy = (u / s.rx) * s.si + (v / s.ry) * s.co,
          gl = Math.hypot(gx, gy) || 1, w = d ** 6;
        sum += w * clamp(q, 0, 1) * ((gx / gl) * LX + (gy / gl) * LY);
        weight += w;
        if (d * (0.4 + q) > best) {
          best = d * (0.4 + q);
          flow[c] = Math.atan2(gx, -gy);
        }
        D[c] = Math.max(D[c], d);
      }
      face[c] = weight ? sum / weight : 0;
    }
  // (thickness: the density, softened)
  const R = 4, across = new Float32Array(NX * NY), thick = new Float32Array(NX * NY);
  for (let j = 0, c = 0; j < NY; j++)
    for (let i = 0; i < NX; i++, c++)
      for (let k = -R; k <= R; k++) across[c] += D[j * NX + mod(i + k, NX)] / (2 * R + 1);
  for (let j = 0, c = 0; j < NY; j++)
    for (let i = 0; i < NX; i++, c++)
      for (let k = -R; k <= R; k++) thick[c] += across[clamp(j + k, 0, NY - 1) * NX + i] / (2 * R + 1);
  const thickAt = (x, y) => thick[clamp((y / CY) | 0, 0, NY - 1) * NX + (mod(x / CX, NX) | 0)];

  // (where the marks may go: cells in proportion to their cloud)
  const cells = [], sums = [];
  let total = 0;
  for (let c = 0; c < D.length; c++)
    if (D[c] > 0.04) {
      total += 0.25 + 0.75 * D[c];
      cells.push(c);
      sums.push(total);
    }
  if (!total) return;

  for (const broad of [true, false]) {
    const marks = [];
    for (let i = broad ? 0 : broadEnd; i < (broad ? Math.min(broadEnd, count) : count); i++)
      if (CL[i] === CLOUD) marks.push(i);
    // (shuffled, so that laying them evenly in turn does not paint in scan lines)
    marks.sort((a, b) => hash(a, seed + 11) - hash(b, seed + 11) || a - b);
    for (let m = 0, at = 0; m < marks.length; m++) {
      const i = marks[m], want = ((m + 0.5) / marks.length) * total;
      while (sums[at] < want) at++;
      const c = cells[at], d = D[c],
        h = n => hash(i, seed + n),
        fleck = !broad && h(13) < 0.045;
      let x = ((c % NX) + h(17)) * CX, y = (((c / NX) | 0) + h(19)) * CY;
      let angle = flow[c] + 0.7 * noise(x, y, 27, seed + 23) + (h(29) - 0.5) * 0.6;
      if (fleck) {
        // (a loose wisp, blown a little off the edge)
        x += (h(31) - 0.5) * 34 * feather;
        y += (h(37) - 0.5) * 18 * feather;
        angle = (h(29) - 0.5) * 0.7;
      }
      x = mod(x, PERIOD);
      y = clamp(y, 0, 719.9);
      const here = thickAt(x, y),
        lit = here - thickAt(x + LX * 24, y + LY * 24),
        under = Math.max(0, here - thickAt(x, y + 30)),
        tone = clamp(0.55 + 0.34 * face[c] + 0.6 * lit - 0.45 * under +
          0.17 * noise(x, y, 19, seed + 41) + (h(43) - 0.5) * (broad ? 0.1 : 0.24), 0, 1) * (palette.length - 1),
        p = Math.min(palette.length - 2, tone | 0), t = tone - p, grain = (h(47) - 0.5) * (broad ? 7 : 13),
        dir = Math.cos(angle) < 0 ? -1 : 1;
      HX[i] = x; HY[i] = y;
      TX[i] = dir * Math.cos(angle); TY[i] = dir * Math.sin(angle);
      LN[i] = (broad ? 8 + 8 * h(53) : fleck ? 5 + 9 * h(53) : 3.5 + 6 * h(53)) * stroke;
      SZ[i] = broad ? 2.2 + 0.8 * h(59) : fleck ? 0.7 + 0.6 * h(59) : 1.2 + 0.75 * h(59);
      AL[i] = (broad ? 0.9 : fleck ? 0.6 : 0.86) * (0.3 + 0.7 * smooth(0, 0.75, d));
      [CR, CG, CB].forEach((channel, ch) => {
        channel[i] = clamp(palette[p][ch] + (palette[p + 1][ch] - palette[p][ch]) * t + grain, 0, 255);
      });
      A0[i] = x; A1[i] = 0;
    }
  }
}

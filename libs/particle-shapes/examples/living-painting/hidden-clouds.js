/* ============================================================
   THE CLOUDS BEHIND THE SAILS: without them a sail-shaped hole travels off with the bank.

   Pure, setup only. Each mark of boat above the skyline gets one more mark of cloud at the same home,
   its paint borrowed from real cloud at about the same height, mirrored outward past the boat.
   Where the mirrored place is clear sky, nothing is made.
   ============================================================ */
import { CLOUD } from './picture-clouds.js';
import { HULL, CANVAS } from './sailing.js';

// (BAND: the rows a span is measured over; RIM: past the cloudless halo about the boat)
const CELL = 8, BAND = 6, RIM = 12;
// (the mirrored place first, then short steps further out)
const STEPS = [0, 28, 62];

const fract = v => v - Math.floor(v),
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453),
  markKey = i => ((Math.imul(i, 0x9e3779b1) + 17357) & 0xffffff) / 0x1000000,
  cell = (i, j) => j * 4096 + i;

/** Appends rows from `painted` on, at most `limit` and never past the arrays' end. Returns how many. */
export function behindSails(boat, sky, painted, limit, field) {
  const { HX, HY, TX, TY, LN, SZ, AL, CR, CG, CB, CL, KEY, A0, A1 } = field;
  if (!boat || !sky) return 0;
  // (one pass: the real cloud into a grid, the hidden places and their span in each band)
  const clouds = new Map(), spans = new Map(), hidden = [];
  for (let i = 0; i < painted; i++) {
    const x = HX[i], y = HY[i];
    if (CL[i] === CLOUD) {
      const c = cell(Math.floor(x / CELL), Math.floor(y / CELL));
      if (!clouds.has(c)) clouds.set(c, []);
      clouds.get(c).push(i);
    } else if ((CL[i] === HULL || CL[i] === CANVAS) && y < sky.line(x)) {
      const b = Math.floor(y / BAND), span = spans.get(b);
      if (!span) spans.set(b, [x, x]);
      else {
        span[0] = Math.min(span[0], x);
        span[1] = Math.max(span[1], x);
      }
      hidden.push(i);
    }
  }
  // (the nearest real cloud mark within a cell or so of a place, or -1: clear sky)
  const nearest = (x, y) => {
    const ci = Math.floor(x / CELL), cj = Math.floor(y / CELL);
    let best = -1, far = 12 * 12;
    for (let j = cj - 1; j <= cj + 1; j++)
      for (let i = ci - 1; i <= ci + 1; i++)
        for (const s of clouds.get(cell(i, j)) ?? []) {
          const d = (HX[s] - x) ** 2 + (HY[s] - y) ** 2;
          if (d < far) {
            far = d;
            best = s;
          }
        }
    return best;
  };

  const room = Math.min(limit, HX.length - painted);
  let m = painted;
  // (the hidden places come in their even, scattered order, so a short limit still covers evenly)
  for (let h = 0; h < hidden.length && m - painted < room; h++) {
    const i = hidden[h], x = HX[i], y = HY[i], b = Math.floor(y / BAND), [lo, hi] = spans.get(b),
      // (mostly from the nearer side, mixing about the middle, so one side's cloud thins across)
      u = (x - lo) / (hi - lo || 1), t = Math.min(1, Math.max(0, (u - 0.2) / 0.6)),
      left = hash(i, 101) >= t * t * (3 - 2 * t),
      // (each height slides a little its own way, so the mirror never shows as one)
      slide = RIM + 9 * (1 + Math.sin(y * 0.071) * Math.cos(y * 0.029)) + 6 * hash(i, 103),
      away = (left ? x - lo : hi - x) + slide, lift = (hash(i, 107) - 0.5) * 8;
    let s = -1;
    for (let k = 0; k < STEPS.length && s < 0; k++)
      s = nearest(left ? lo - away - STEPS[k] : hi + away + STEPS[k], y + lift);
    if (s < 0) continue;
    HX[m] = x; HY[m] = y; TX[m] = TX[s]; TY[m] = TY[s]; LN[m] = LN[s]; SZ[m] = SZ[s];
    AL[m] = AL[s]; CR[m] = CR[s]; CG[m] = CG[s]; CB[m] = CB[s];
    A0[m] = x; A1[m] = 0; KEY[m] = markKey(m); CL[m] = CLOUD;
    m++;
  }
  return m - painted;
}

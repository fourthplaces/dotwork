// THE MAPLE STUDY: at build time only, one named illustration (01-... the library book, 07-... the
// save point) is decoded by ffmpeg at 960 x 720 and its maple re-made as deterministic particles:
// a larger dark foundation, then smaller broken touches, each with the picture's own colour there.
// Nothing of the picture is kept: only { book, dabs, homes }.
//   dabs: 3 numbers a dab. [x*2 + y*2*2048, r<<16|g<<8|b, (dx*2+32) | (dy*2+32)<<6 | size*100<<12 | leaf<<20]
//   homes: 36 [x, y] pairs, bright foliage about the lower boughs, for the leaf agents.
import { execFileSync } from 'node:child_process';
import path from 'node:path';

const W = 960, H = 720, FOUNDATION = 4800, TOUCHES = 11000, HOMES = 36;
const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const hash = (i, s) => { const v = Math.sin(i * 12.9898 + s * 78.233) * 43758.5453; return v - Math.floor(v); };
// (an edge of the trunk: x at y, through [y0, x0, y1, x1, ...])
const edge = (e, y) => {
  if (y <= e[0]) return e[1];
  for (let i = 2; i < e.length; i += 2)
    if (y <= e[i]) return e[i - 1] + ((e[i + 1] - e[i - 1]) * (y - e[i - 2])) / (e[i] - e[i - 2]);
  return e[e.length - 1];
};

const STUDIES = {
  '01-': {
    book: true, sx: 0.72, sy: 0.84, top: 398, root: 615,
    left: [398, 24, 557, 15, 611, 0], right: [398, 124, 510, 113, 567, 94, 610, 86],
    // (honey and rust, never the pale parchment; and the blue-grey of the trunk on the left)
    crown: (x, y, r, g, b) => y < 398 &&
      ((x < 801 && b < 119 && (r > b + 38 || r < 130)) || (x < 240 && Math.max(r, g, b) < 165 && r < b + 20)),
    bark: (r, g, b) => r <= b + 38,
  },
  '07-': {
    book: false, sx: 0.76, sy: 0.86, top: 345, root: 581,
    left: [350, 48, 484, 42, 555, 0], right: [350, 150, 500, 142, 580, 174],
    // (warm leafage and the dark boughs, never the blue sky or the pink horizon)
    crown: (x, y, r, g, b) => y < 396 && x < 715 && (y < 253 || x < 480) && (y < 330 || x < 326) &&
      b < 123 && (r > b + 9 || (r < 95 && b < 84 && y < 350)),
    bark: (r, g, b) => r < 95 && b < 84 && r < b + 30,
  },
};

export function mapleStudy(file) {
  const S = STUDIES[path.basename(file).slice(0, 3)];
  if (!S) throw new Error('maple study: the art must be named 01-... or 07-..., got ' + path.basename(file));
  const px = execFileSync('ffmpeg', ['-v', 'error', '-i', file, '-vf', 'scale=960:720', '-frames:v', '1',
    '-pix_fmt', 'rgb24', '-f', 'rawvideo', 'pipe:1'], { maxBuffer: 4e6 });
  if (px.length !== W * H * 3) throw new Error('maple study: expected one 960x720 rgb24 frame');

  // WHAT IS THE MAPLE: 0 not, 1 bark (dark, cool, or within the trunk), 2 foliage (warm).
  const M = new Uint8Array(W * H), L = new Float32Array(W * H);
  let area = 0;
  for (let y = 0, p = 0; y < H; y++) {
    const lx = edge(S.left, y), rx = edge(S.right, y);
    for (let x = 0; x < W; x++, p++) {
      const r = px[p * 3], g = px[p * 3 + 1], b = px[p * 3 + 2];
      L[p] = 0.3 * r + 0.59 * g + 0.11 * b;
      if (y >= S.top && x >= lx && x <= rx) {
        // (a soft, uneven root)
        if (y <= S.root + 5 * Math.sin(x * 0.19) - 9 * hash(p, 5) ** 2) M[p] = 1;
      } else if (S.crown(x, y, r, g, b)) M[p] = S.bark(r, g, b) ? 1 : 2;
      if (M[p]) area++;
    }
  }
  if (area < 2000) throw new Error('maple study: no maple found in ' + path.basename(file));

  const dabs = [], leaves = [];
  const put = (p, c, seed, fine) => {
    const x = p % W, y = (p - x) / W, leaf = M[p] === 2;
    // (the way the paint runs here: along the edge, by the structure tensor of the light)
    let jxx = 0, jyy = 0, jxy = 0;
    for (let v = -3; v <= 3; v++)
      for (let u = -3; u <= 3; u++) {
        const q = clamp(y + v, 1, H - 2) * W + clamp(x + u, 1, W - 2),
          gx = L[q + 1] - L[q - 1], gy = L[q + W] - L[q - W];
        jxx += gx * gx; jyy += gy * gy; jxy += gx * gy;
      }
    const coh = Math.hypot(jxx - jyy, 2 * jxy) / (jxx + jyy + 1e-3);
    let th = 0.5 * Math.atan2(2 * jxy, jxx - jyy) + Math.PI / 2;
    if (leaf) th += (hash(c, seed + 11) - 0.5) * 1.2; // (clusters tilt softly)
    let tx = Math.cos(th), ty = Math.sin(th);
    if (ty > 0) { tx = -tx; ty = -ty; } // (upward, as the boughs grow)
    if (!leaf) { tx = tx * coh + 0.1 * (1 - coh); ty = ty * coh - (1 - coh); }
    const tl = Math.hypot(tx, ty) || 1,
      len = leaf ? 1 + 4 * hash(c, seed + 12) : 5 + 7 * hash(c, seed + 12),
      k = hash(c, seed + 13);
    let r = px[p * 3], g = px[p * 3 + 1], b = px[p * 3 + 2];
    if (!fine) {
      // (the foundation: the maple's own colour about this place, a little deeper)
      let m = 0; r = g = b = 0;
      for (let v = -1; v <= 1; v++)
        for (let u = -1; u <= 1; u++) {
          const q = clamp(y + v, 0, H - 1) * W + clamp(x + u, 0, W - 1);
          if (!M[q]) continue;
          r += px[q * 3]; g += px[q * 3 + 1]; b += px[q * 3 + 2]; m++;
        }
      r = (r / m) * 0.86; g = (g / m) * 0.86; b = (b / m) * 0.86;
    }
    const X = S.sx * x - 3, Y = S.sy * y - 4,
      size = fine ? 0.45 + 0.4 * k * k + (leaf ? 0 : 0.08) : 0.9 + 0.4 * k;
    dabs.push(
      clamp(Math.round(X * 2), 0, 2047) + clamp(Math.round(Y * 2), 0, 2047) * 2048,
      (Math.round(r) << 16) | (Math.round(g) << 8) | Math.round(b),
      (Math.round((tx / tl) * len * 2) + 32) | ((Math.round((ty / tl) * len * 2) + 32) << 6) |
        (Math.round(size * 100) << 12) | ((leaf ? 1 : 0) << 20));
    if (fine && leaf) leaves.push([X, Y, L[p]]);
  };
  // (jittered, stratified: one place in each cell; some touches seek the brightest of three)
  const pass = (count, seed, fine) => {
    const cell = Math.sqrt(area / count);
    for (let cy = 0, c = 0; cy < H; cy += cell)
      for (let cx = 0; cx < W; cx += cell, c++) {
        const tries = fine && hash(c, seed) < 0.35 ? 3 : 1;
        let best = -1;
        for (let t = 0; t < tries; t++) {
          const x = Math.min(W - 1, Math.floor(cx + hash(c, seed + 1 + t * 2) * cell)),
            y = Math.min(H - 1, Math.floor(cy + hash(c, seed + 2 + t * 2) * cell)),
            p = y * W + x;
          if (M[p] && (best < 0 || L[p] > L[best])) best = p;
        }
        if (best >= 0) put(best, c, seed, fine);
      }
  };
  pass(FOUNDATION, 100, false);
  pass(TOUCHES, 200, true);

  // THE HOMES: bright foliage of the lower half, each as far from the others as may be.
  const ys = leaves.map((l) => l[1]).sort((a, b) => a - b), low = ys[ys.length >> 1],
    mean = leaves.reduce((s, l) => s + l[2], 0) / (leaves.length || 1),
    cand = leaves.filter((l) => l[0] >= 22 && l[1] >= low && l[2] >= mean);
  if (cand.length < HOMES) throw new Error('maple study: too little bright foliage for the leaves');
  const near = new Float64Array(cand.length).fill(Infinity), homes = [];
  let pick = 0;
  for (let i = 1; i < cand.length; i++) if (cand[i][2] > cand[pick][2]) pick = i;
  for (let h = 0; h < HOMES; h++) {
    const [hx, hy] = cand[pick];
    homes.push([Math.round(hx * 10) / 10, Math.round(hy * 10) / 10]);
    let far = -1;
    for (let i = 0; i < cand.length; i++) {
      near[i] = Math.min(near[i], Math.hypot(cand[i][0] - hx, cand[i][1] - hy));
      const v = near[i] * (0.6 + 0.4 * cand[i][2] / 255);
      if (far < 0 || v > near[far] * (0.6 + 0.4 * cand[far][2] / 255)) far = i;
    }
    pick = far;
  }
  return { book: S.book, dabs, homes };
}

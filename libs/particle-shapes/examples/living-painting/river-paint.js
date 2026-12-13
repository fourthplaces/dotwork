// river-paint.js — procedural Brushwork river + grassy island for the
// moonlit maple & sailboat living painting. Pure particles: every mark is a
// dab(x, y, r, g, b, size, opacity, z, dx, dy) call. No canvas, no actors.
//
// Design space 960x720, y down. Water runs from the far waterline (y 400) to
// the bottom edge (y 720) and flows steadily toward +x with a soft wrap.

const TAU = Math.PI * 2;
const HALF_PI = Math.PI / 2;

const WATER_TOP = 400;
const WATER_SPAN = 320;
const WRAP_X0 = -40;
const WRAP_W = 1040;

const GRID_X = 12;
const GRID_Y = 8; // 96 wind samples per frame

const N_BASE = 5600;
const N_RIBBONS = 10;
const N_PER_RIBBON = 340;
const N_RIBBON = N_RIBBONS * N_PER_RIBBON;
const N_CURLS = 14;
const N_PER_CURL = 36;
const N_MOON = 620;
const N_GOLD = 520;
const N_SHIMMER = N_MOON + N_GOLD;
const N_WAKE = 460;
const MAX_RINGS = 36;
const RING_SLOTS = 44;

const N_MOSS = 1500;
const N_TUFTS = 105;
const N_LITTER = 380;
const N_SOIL = 260;
const N_BANK_REFLECT = 160;
const N_REEDS = 30;
const N_ISLAND =
  N_MOSS + N_TUFTS * 8 + N_LITTER + N_SOIL + N_BANK_REFLECT + N_REEDS * 3;

function mulberry32(seed) {
  let a = seed | 0;
  return function next() {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function sstep(a, b, x) {
  if (x <= a) return 0;
  if (x >= b) return 1;
  const u = (x - a) / (b - a);
  return u * u * (3 - 2 * u);
}

function clamp(x, a, b) {
  return x < a ? a : x > b ? b : x;
}

// --- island silhouette (soft, never drawn as a line) -----------------------

function islandTop(x) {
  const u = clamp(x / 390, 0, 1);
  return 425 + 83 * Math.pow(u, 1.2) + 3.5 * Math.sin(x * 0.031 + 0.6) * (1 - u);
}

function islandBottom(x) {
  const b =
    x < 215 ? 545 - 24 * (x / 215) : 521 - 13 * Math.min(1, (x - 215) / 175);
  return b + 2 * Math.sin((x - 215) * 0.045);
}

function islandCover(x, y) {
  if (x > 396 || y < 418 || y > 562) return 0;
  const ty = islandTop(x);
  const by = islandBottom(x);
  if (y < ty - 4 || y > by + 6) return 0;
  return (
    sstep(ty - 4, ty + 8, y) *
    (1 - sstep(by - 6, by + 6, y)) *
    (1 - sstep(350, 396, x))
  );
}

function depthZ(y) {
  return 0.2 - 0.6 * clamp((y - WATER_TOP) / WATER_SPAN, 0, 1);
}

export function riverPaint() {
  const rng = mulberry32(0x51f3a7c9);
  const gauss = () => (rng() + rng() + rng() + rng() - 2) * 1.73;

  // ---- wind grid ----------------------------------------------------------
  const gVx = new Float32Array(GRID_X * GRID_Y).fill(18);
  const gVy = new Float32Array(GRID_X * GRID_Y);
  const gSt = new Float32Array(GRID_X * GRID_Y).fill(0.15);
  const windOut = { vx: 18, vy: 0, strength: 0.15 };
  let wvx = 18;
  let wvy = 0;
  let wst = 0.15;

  function sampleGrid(x, y) {
    let fx = (x * (GRID_X - 1)) / 960;
    let fy = ((y - WATER_TOP) * (GRID_Y - 1)) / WATER_SPAN;
    fx = fx < 0 ? 0 : fx > GRID_X - 1.001 ? GRID_X - 1.001 : fx;
    fy = fy < 0 ? 0 : fy > GRID_Y - 1.001 ? GRID_Y - 1.001 : fy;
    const i = fx | 0;
    const j = fy | 0;
    const u = fx - i;
    const v = fy - j;
    const a = j * GRID_X + i;
    const b = a + GRID_X;
    const w00 = (1 - u) * (1 - v);
    const w10 = u * (1 - v);
    const w01 = (1 - u) * v;
    const w11 = u * v;
    wvx = gVx[a] * w00 + gVx[a + 1] * w10 + gVx[b] * w01 + gVx[b + 1] * w11;
    wvy = gVy[a] * w00 + gVy[a + 1] * w10 + gVy[b] * w01 + gVy[b + 1] * w11;
    wst = gSt[a] * w00 + gSt[a + 1] * w10 + gSt[b] * w01 + gSt[b + 1] * w11;
  }

  // ---- base water: ink blue / midnight teal broken sheets -----------------
  const bX = new Float32Array(N_BASE);
  const bY = new Float32Array(N_BASE);
  const bD = new Float32Array(N_BASE);
  const bSp = new Float32Array(N_BASE);
  const bLen = new Float32Array(N_BASE);
  const bSz = new Float32Array(N_BASE);
  const bOp = new Float32Array(N_BASE);
  const bR = new Float32Array(N_BASE);
  const bG = new Float32Array(N_BASE);
  const bB = new Float32Array(N_BASE);
  const bOx = new Float32Array(N_BASE);
  const bOy = new Float32Array(N_BASE);
  for (let i = 0; i < N_BASE; i++) {
    const d = Math.pow(rng(), 1.5);
    const y = WATER_TOP + WATER_SPAN * d;
    const x = WRAP_X0 + WRAP_W * rng();
    bX[i] = x;
    bY[i] = y;
    bD[i] = d;
    bSp[i] = (5 + 26 * d) * (0.7 + 0.6 * rng());
    bLen[i] = rng() < 0.25 ? 1.5 + 2 * rng() : (5 + 34 * d) * (0.5 + rng());
    bSz[i] = (0.32 + 1.0 * d) * (0.7 + 0.6 * rng());
    bOp[i] = 0.2 + 0.36 * rng();
    const band = 0.5 + 0.5 * Math.sin(y * 0.09 + 3 * Math.sin(x * 0.004));
    const teal = band * rng();
    const blue = rng() < 0.14 ? 0.5 + 0.5 * rng() : 0;
    // ink (9,18,38) -> midnight teal (10,52,64), sometimes deep blue (16,40,84)
    bR[i] = 9 + 1 * teal + 7 * blue;
    bG[i] = 18 + 34 * teal + 4 * blue;
    bB[i] = 38 + 26 * teal + 32 * blue;
  }

  // ---- braided cerulean / turquoise ribbons -------------------------------
  const rY = new Float32Array(N_RIBBONS);
  const rD = new Float32Array(N_RIBBONS);
  const rA = new Float32Array(N_RIBBONS);
  const rK = new Float32Array(N_RIBBONS);
  const rW = new Float32Array(N_RIBBONS);
  const rP1 = new Float32Array(N_RIBBONS);
  const rP2 = new Float32Array(N_RIBBONS);
  const rP3 = new Float32Array(N_RIBBONS);
  const rSep = new Float32Array(N_RIBBONS);
  const rSp = new Float32Array(N_RIBBONS);

  const pRib = new Uint8Array(N_RIBBON);
  const pX = new Float32Array(N_RIBBON);
  const pLat = new Float32Array(N_RIBBON);
  const pM = new Float32Array(N_RIBBON);
  const pSpd = new Float32Array(N_RIBBON);
  const pLen = new Float32Array(N_RIBBON);
  const pSz = new Float32Array(N_RIBBON);
  const pOp = new Float32Array(N_RIBBON);
  const pR = new Float32Array(N_RIBBON);
  const pG = new Float32Array(N_RIBBON);
  const pB = new Float32Array(N_RIBBON);
  const pOx = new Float32Array(N_RIBBON);
  const pOy = new Float32Array(N_RIBBON);
  {
    let n = 0;
    for (let j = 0; j < N_RIBBONS; j++) {
      const d = clamp(
        Math.pow((j + 0.5) / N_RIBBONS, 1.35) + (rng() - 0.5) * 0.03,
        0.015,
        0.97,
      );
      rD[j] = d;
      rY[j] = WATER_TOP + WATER_SPAN * d;
      rA[j] = 2.5 + 24 * d;
      rK[j] = TAU / (180 + 420 * d);
      rW[j] = (0.35 + 0.5 * rng()) * 0.72;
      rP1[j] = rng() * TAU;
      rP2[j] = rng() * TAU;
      rP3[j] = rng() * TAU;
      rSep[j] = (1.5 + 11 * d) * 0.5;
      rSp[j] = (8 + 34 * d) * (j % 2 ? 0.72 + 0.2 * rng() : 1.05 + 0.35 * rng());
      const width = 2 + 13 * d;
      // wrap-seamless clump frequencies keep the paint broken forever
      const f1 = (TAU * (3 + ((rng() * 3) | 0))) / WRAP_W;
      const f2 = (TAU * (7 + ((rng() * 5) | 0))) / WRAP_W;
      const c1 = rng() * TAU;
      const c2 = rng() * TAU;
      let made = 0;
      let guard = 0;
      while (made < N_PER_RIBBON && guard++ < 40000) {
        const m = (rng() * 3) | 0;
        const s = rng() * WRAP_W;
        const clump = sstep(
          0.05,
          0.6,
          Math.sin(s * f1 + c1 + m * 1.7) * 0.6 +
            Math.sin(s * f2 + c2 + m * 2.9) * 0.5,
        );
        if (clump < 0.06) continue;
        pRib[n] = j;
        pX[n] = WRAP_X0 + s;
        pLat[n] = (rng() + rng() + rng() - 1.5) * 0.66 * width * 0.5 * 1.6;
        pM[n] = m * 1.047;
        pSpd[n] = rSp[j] * (1 + 0.06 * (m - 1));
        const long = rng();
        pLen[n] = (6 + 44 * d) * (0.35 + long) * 0.8;
        pSz[n] = (0.3 + 1.05 * d) * (0.55 + 0.7 * rng()) * (1.1 - 0.3 * long);
        pOp[n] = clump * (0.3 + 0.5 * rng()) * 0.83;
        const c = rng();
        if (c < 0.03) {
          pR[n] = 240; pG[n] = 234; pB[n] = 208; // sparse ivory
          pOp[n] *= 0.9;
          pSz[n] *= 0.7;
        } else if (c < 0.13) {
          pR[n] = 120 + 20 * rng(); pG[n] = 200; pB[n] = 208; // pale aqua
          pSz[n] *= 0.8;
        } else if (c < 0.45) {
          pR[n] = 30 + 14 * rng(); pG[n] = 160 + 22 * rng(); pB[n] = 168; // turquoise
        } else if (c < 0.8) {
          pR[n] = 28 + 12 * rng(); pG[n] = 118 + 20 * rng(); pB[n] = 176; // cerulean
        } else {
          pR[n] = 18; pG[n] = 78 + 14 * rng(); pB[n] = 126; // deep cerulean
        }
        n++;
        made++;
      }
    }
  }

  // ---- curls: hooked spirals riding the current ---------------------------
  const cX = new Float32Array(N_CURLS);
  const cY = new Float32Array(N_CURLS);
  const cD = new Float32Array(N_CURLS);
  const cRad = new Float32Array(N_CURLS);
  const cHand = new Float32Array(N_CURLS);
  const cSp = new Float32Array(N_CURLS);
  const cPh = new Float32Array(N_CURLS);
  const cOx = new Float32Array(N_CURLS);
  const cOy = new Float32Array(N_CURLS);
  const N_CURL_P = N_CURLS * N_PER_CURL;
  const qU = new Float32Array(N_CURL_P);
  const qJx = new Float32Array(N_CURL_P);
  const qJy = new Float32Array(N_CURL_P);
  const qLen = new Float32Array(N_CURL_P);
  const qSz = new Float32Array(N_CURL_P);
  const qOp = new Float32Array(N_CURL_P);
  const qR = new Float32Array(N_CURL_P);
  const qG = new Float32Array(N_CURL_P);
  const qB = new Float32Array(N_CURL_P);
  for (let c = 0; c < N_CURLS; c++) {
    const d = 0.12 + 0.86 * Math.pow((c + rng()) / N_CURLS, 1.2);
    cD[c] = d;
    cY[c] = WATER_TOP + WATER_SPAN * d;
    cX[c] = WRAP_X0 + WRAP_W * (((c * 0.618) % 1) * 0.9 + rng() * 0.1);
    cRad[c] = 5 + 30 * d * (0.7 + 0.5 * rng());
    cHand[c] = rng() < 0.5 ? -1 : 1;
    cSp[c] = (8 + 30 * d) * (0.75 + 0.5 * rng());
    cPh[c] = rng() * TAU;
    for (let k = 0; k < N_PER_CURL; k++) {
      const q = c * N_PER_CURL + k;
      const u = -0.35 + 1.35 * ((k + rng()) / N_PER_CURL);
      qU[q] = u;
      qJx[q] = (rng() - 0.5) * (1 + 4 * d);
      qJy[q] = (rng() - 0.5) * (1 + 3 * d);
      qLen[q] = (5 + 24 * d) * (0.5 + rng());
      qSz[q] = (0.3 + 0.8 * d) * (0.6 + 0.6 * rng());
      qOp[q] = 0.3 + 0.45 * rng();
      const cc = rng();
      if (cc < 0.08) {
        qR[q] = 236; qG[q] = 232; qB[q] = 210;
      } else if (cc < 0.4) {
        qR[q] = 110 + 30 * rng(); qG[q] = 198; qB[q] = 206;
      } else if (cc < 0.75) {
        qR[q] = 34; qG[q] = 164 + 16 * rng(); qB[q] = 172;
      } else {
        qR[q] = 30; qG[q] = 120; qB[q] = 176;
      }
    }
  }

  // ---- shimmer: moon glitter near x~760 + maple gold below the tree -------
  const sX = new Float32Array(N_SHIMMER);
  const sY = new Float32Array(N_SHIMMER);
  const sD = new Float32Array(N_SHIMMER);
  const sLen = new Float32Array(N_SHIMMER);
  const sSz = new Float32Array(N_SHIMMER);
  const sOp = new Float32Array(N_SHIMMER);
  const sPh = new Float32Array(N_SHIMMER);
  const sRate = new Float32Array(N_SHIMMER);
  const sR = new Float32Array(N_SHIMMER);
  const sG = new Float32Array(N_SHIMMER);
  const sB = new Float32Array(N_SHIMMER);
  for (let i = 0; i < N_MOON; i++) {
    const d = Math.pow(rng(), 1.2);
    const g = gauss();
    sD[i] = d;
    sX[i] = 760 + g * (12 + 62 * d);
    sY[i] = WATER_TOP + 2 + (WATER_SPAN - 4) * d;
    sLen[i] = (3 + 22 * d) * (0.4 + rng());
    sSz[i] = (0.28 + 0.6 * d) * (0.6 + 0.6 * rng());
    const centre = 1 / (1 + g * g);
    sOp[i] = (0.22 + 0.5 * rng()) * (0.45 + 0.55 * centre);
    sPh[i] = rng() * TAU;
    sRate[i] = 0.5 + 1.5 * rng();
    const c = rng();
    if (c < 0.3 * (0.6 + centre)) {
      sR[i] = 232; sG[i] = 184 + 14 * rng(); sB[i] = 92; // gold
    } else if (c < 0.86) {
      sR[i] = 244; sG[i] = 236; sB[i] = 208; // ivory
    } else {
      sR[i] = 178; sG[i] = 218; sB[i] = 222; // cool glint
    }
  }
  {
    let i = N_MOON;
    let guard = 0;
    while (i < N_SHIMMER && guard++ < 40000) {
      const g = gauss();
      const x = 235 + g * 88;
      if (x < 8 || x > 500) continue;
      const top = (x < 398 ? islandBottom(x) : 512) + 7;
      const v = Math.pow(rng(), 1.25);
      const y = top + (714 - top) * v;
      const d = (y - WATER_TOP) / WATER_SPAN;
      sD[i] = d;
      sX[i] = x;
      sY[i] = y;
      sLen[i] = (4 + 20 * d) * (0.4 + rng());
      sSz[i] = (0.3 + 0.7 * d) * (0.6 + 0.6 * rng());
      sOp[i] = (0.14 + 0.34 * rng()) * (1 - 0.45 * v) / (1 + 0.35 * g * g);
      sPh[i] = rng() * TAU;
      sRate[i] = 0.3 + 0.9 * rng();
      const c = rng();
      if (c < 0.3) {
        sR[i] = 226; sG[i] = 176; sB[i] = 62; // gold
      } else if (c < 0.62) {
        sR[i] = 196; sG[i] = 138; sB[i] = 44; // amber
      } else if (c < 0.84) {
        sR[i] = 150; sG[i] = 78; sB[i] = 30; // rust
      } else {
        sR[i] = 110; sG[i] = 96; sB[i] = 40; // dark olive gold
      }
      i++;
    }
  }

  // ---- wake ---------------------------------------------------------------
  const wS = new Float32Array(N_WAKE);
  const wL = new Float32Array(N_WAKE);
  const wRate = new Float32Array(N_WAKE);
  const wLen = new Float32Array(N_WAKE);
  const wSz = new Float32Array(N_WAKE);
  const wOp = new Float32Array(N_WAKE);
  const wPh = new Float32Array(N_WAKE);
  const wR = new Float32Array(N_WAKE);
  const wG = new Float32Array(N_WAKE);
  const wB = new Float32Array(N_WAKE);
  for (let i = 0; i < N_WAKE; i++) {
    wS[i] = rng();
    // gather along the two arms of the V, with a little foam between
    const arm = rng() < 0.7 ? (rng() < 0.5 ? -1 : 1) * (0.72 + 0.28 * rng()) : rng() * 2 - 1;
    wL[i] = arm;
    wRate[i] = 0.07 + 0.08 * rng();
    wLen[i] = 4 + 13 * rng();
    wSz[i] = 0.35 + 0.5 * rng();
    wOp[i] = 0.22 + 0.42 * rng();
    wPh[i] = rng() * TAU;
    const c = rng();
    if (c < 0.22) {
      wR[i] = 238; wG[i] = 234; wB[i] = 214;
    } else if (c < 0.6) {
      wR[i] = 136; wG[i] = 204; wB[i] = 210;
    } else {
      wR[i] = 44; wG[i] = 150; wB[i] = 180;
    }
  }

  // ---- ripple ring slots --------------------------------------------------
  const kJit = new Float32Array(48);
  const kRad = new Float32Array(48);
  const kLen = new Float32Array(48);
  const kAlpha = new Float32Array(48);
  const kTone = new Float32Array(48);
  for (let k = 0; k < 48; k++) {
    kJit[k] = rng();
    kRad[k] = rng() < 0.3 ? 0.56 + 0.08 * rng() : 0.95 + 0.1 * rng();
    kLen[k] = 0.4 + 1.2 * rng();
    kAlpha[k] = rng() < 0.34 ? 0 : 0.35 + 0.65 * rng();
    kTone[k] = rng();
  }

  // ---- island + reeds (shared arrays; swayed like grass) ------------------
  const iX = new Float32Array(N_ISLAND);
  const iY = new Float32Array(N_ISLAND);
  const iDx = new Float32Array(N_ISLAND);
  const iDy = new Float32Array(N_ISLAND);
  const iSw = new Float32Array(N_ISLAND); // head shift per px of sway
  const iSd = new Float32Array(N_ISLAND); // stroke-vector change per px of sway
  const iPh = new Float32Array(N_ISLAND);
  const iSz = new Float32Array(N_ISLAND);
  const iOp = new Float32Array(N_ISLAND);
  const iZ = new Float32Array(N_ISLAND);
  const iR = new Float32Array(N_ISLAND);
  const iG = new Float32Array(N_ISLAND);
  const iB = new Float32Array(N_ISLAND);
  let iN = 0;
  function put(x, y, dx, dy, sw, sd, ph, sz, op, r, g, b, z) {
    if (iN >= N_ISLAND) return;
    iX[iN] = x; iY[iN] = y; iDx[iN] = dx; iDy[iN] = dy;
    iSw[iN] = sw; iSd[iN] = sd; iPh[iN] = ph;
    iSz[iN] = sz; iOp[iN] = op; iZ[iN] = z;
    iR[iN] = r; iG[iN] = g; iB[iN] = b;
    iN++;
  }
  let ptX = 0;
  let ptY = 0;
  let ptV = 0;
  function islandPoint(topBias) {
    for (let guard = 0; guard < 200; guard++) {
      const x = -12 + 404 * Math.pow(rng(), 1.3);
      const top = islandTop(x);
      const thick = islandBottom(x) - top;
      if (rng() * 125 > thick + 8) continue;
      const v = topBias ? rng() * 0.18 : rng();
      ptX = x; ptY = top + thick * v; ptV = v;
      return;
    }
    ptX = 60; ptY = 470; ptV = 0.4;
  }

  // moss body
  for (let i = 0; i < N_MOSS; i++) {
    islandPoint(false);
    const x = ptX, y = ptY, v = ptV;
    const taper = sstep(300, 395, x);
    const light = clamp((1 - v) * 0.6 + rng() * 0.45 - taper * 0.3, 0, 1);
    const ang = (rng() - 0.5) * 2.2 + 0.2;
    const len = 3 + 7 * rng();
    let r = 10 + 30 * light, g = 26 + 54 * light, b = 22 + 18 * light;
    const c = rng();
    if (c < 0.12) { r = 58 + 20 * rng(); g = 94 + 14 * rng(); b = 44; } // olive light
    else if (c < 0.2) { r = 20; g = 58; b = 50; } // cool moonlit moss
    const edge = sstep(0, 0.14, v) * (1 - 0.6 * sstep(0.84, 1, v)) * (1 - 0.7 * taper);
    put(
      x + (rng() - 0.5) * 3, y + (rng() - 0.5) * 3,
      Math.cos(ang) * len, Math.sin(ang) * len * 0.5,
      0.3, 0.35, rng() * TAU,
      0.6 + 0.8 * rng(), (0.4 + 0.45 * rng()) * (0.35 + 0.65 * edge),
      r, g, b, depthZ(y) - 0.02,
    );
  }

  // soil along the bank and around the roots (x215 y515)
  for (let i = 0; i < N_SOIL; i++) {
    let x;
    if (i < N_SOIL * 0.45) x = 215 + gauss() * 34;
    else x = -8 + 392 * rng();
    x = clamp(x, -8, 384);
    const bot = islandBottom(x);
    const y = bot + 1 - rng() * rng() * 15;
    const len = 4 + 9 * rng();
    const c = rng();
    const r = c < 0.4 ? 40 : c < 0.75 ? 58 : 24;
    const g = c < 0.4 ? 28 : c < 0.75 ? 40 : 18;
    const b = c < 0.4 ? 22 : c < 0.75 ? 28 : 18;
    put(
      x, y, len, (rng() - 0.5) * 2.4 - 0.4, 0, 0, rng() * TAU,
      0.6 + 0.7 * rng(), (0.35 + 0.4 * rng()) * (1 - 0.6 * sstep(320, 390, x)),
      r, g, b, depthZ(y) - 0.02,
    );
  }

  // dark soft reflection of the bank melting into the water
  for (let i = 0; i < N_BANK_REFLECT; i++) {
    const x = -8 + 396 * rng();
    const fall = rng();
    const y = islandBottom(x) + 3 + 22 * fall;
    const c = rng();
    put(
      x, y, 6 + 11 * rng(), (rng() - 0.5) * 1.2, 0.6, 0.15, rng() * TAU,
      0.6 + 0.6 * rng(), (0.22 + 0.3 * rng()) * (1 - 0.8 * fall) * (1 - 0.6 * sstep(330, 390, x)),
      c < 0.5 ? 8 : 16, c < 0.5 ? 26 : 44, c < 0.5 ? 26 : 30, depthZ(y) - 0.02,
    );
  }

  // curved grass tufts: 4 blades x 2 segments
  for (let tft = 0; tft < N_TUFTS; tft++) {
    islandPoint(rng() < 0.32);
    const bx = ptX, by = ptY;
    const sc = 0.75 + 0.5 * clamp((by - 425) / 100, 0, 1.2);
    const lean = (rng() - 0.5) * 0.5 + 0.12;
    const taper = sstep(310, 395, bx);
    const z = depthZ(by) - 0.03;
    for (let bl = 0; bl < 4; bl++) {
      const a = lean + (bl - 1.5) * 0.3 + (rng() - 0.5) * 0.3;
      const L = (7 + 12 * rng()) * sc * (1 - 0.4 * taper);
      const bend = (a >= 0 ? 1 : -1) * (0.35 + 0.5 * rng());
      const x1 = bx + (rng() - 0.5) * 3 + Math.sin(a) * L * 0.55;
      const y1 = by - Math.cos(a) * L * 0.55;
      const dx2 = Math.sin(a + bend) * L * 0.5;
      const dy2 = -Math.cos(a + bend) * L * 0.5;
      const ph = rng() * TAU;
      const c = rng();
      let r = 44 + 26 * rng(), g = 98 + 28 * rng(), b = 46;
      if (c < 0.1) { r = 170; g = 150; b = 60; } // dry gold blade
      else if (c < 0.3) { r = 30; g = 70; b = 40; }
      const op = (0.5 + 0.38 * rng()) * (1 - 0.5 * taper);
      const sz = 0.42 + 0.26 * rng();
      put(x1, y1, x1 - bx, y1 - by, 0.4, 0.4, ph, sz, op, r * 0.72, g * 0.72, b * 0.8, z);
      put(x1 + dx2, y1 + dy2, dx2, dy2, 1, 0.6, ph, sz * 0.85, op * 0.92, r + 14, g + 16, b + 10, z);
    }
  }

  // yellow-gold leaf litter, gathered under the maple
  {
    let made = 0;
    let guard = 0;
    while (made < N_LITTER && guard++ < 20000) {
      let x, y;
      if (rng() < 0.68) {
        x = 215 + gauss() * 72;
        if (x < -4 || x > 384) continue;
        const top = islandTop(x), bot = islandBottom(x);
        y = bot - 3 - Math.pow(rng(), 1.5) * (bot - top) * 0.8;
      } else {
        islandPoint(false);
        x = ptX; y = ptY;
      }
      const ang = rng() * TAU;
      const len = 1.5 + 3.5 * rng();
      const c = rng();
      let r, g, b;
      if (c < 0.34) { r = 236; g = 190; b = 70; }
      else if (c < 0.68) { r = 212; g = 160; b = 52; }
      else if (c < 0.88) { r = 176; g = 108; b = 36; }
      else { r = 150; g = 70; b = 30; }
      put(
        x, y, Math.cos(ang) * len, Math.sin(ang) * len * 0.5, 0.15, 0.12, rng() * TAU,
        0.45 + 0.45 * rng(), (0.45 + 0.4 * rng()) * (1 - 0.6 * sstep(330, 392, x)),
        r, g, b, depthZ(y) - 0.03,
      );
      made++;
    }
  }

  // tiny bottom-left tuft of foreground reeds
  for (let k = 0; k < N_REEDS; k++) {
    const bx = 50 + gauss() * 26;
    const by = 722 + 6 * rng();
    const H = 36 + 58 * rng();
    const a0 = (rng() - 0.5) * 0.5 + 0.1;
    const curve = (a0 >= 0 ? 1 : -1) * (0.12 + 0.3 * rng());
    const ph = rng() * TAU;
    const gold = rng() < 0.2;
    let px = bx, py = by;
    for (let s = 0; s < 3; s++) {
      const a = a0 + curve * s;
      const dx = Math.sin(a) * H / 3;
      const dy = -Math.cos(a) * H / 3;
      px += dx; py += dy;
      const tip = s / 2;
      put(
        px, py, dx, dy,
        ((s + 1) * (s + 1) / 9) * 2.4, ((2 * s + 1) / 9) * 2.4, ph,
        0.95 - 0.3 * tip, 0.8 - 0.15 * tip,
        gold && s === 2 ? 190 : 16 + 34 * tip,
        gold && s === 2 ? 160 : 44 + 56 * tip,
        gold && s === 2 ? 66 : 32 + 14 * tip,
        -0.4,
      );
    }
  }

  // ---- frame state --------------------------------------------------------
  let lastT = NaN;
  let lastPoseX = NaN;
  let heading = 1;

  return function paintRiver(t, wind, pose, dab) {
    let dt = t - lastT;
    const first = !(dt === dt);
    const rewind = dt < 0;
    if (rewind) {
      // time ran backwards: everything accumulated goes back to its initial value
      bOx.fill(0); bOy.fill(0);
      pOx.fill(0); pOy.fill(0);
      cOx.fill(0); cOy.fill(0);
      gVx.fill(18); gVy.fill(0); gSt.fill(0.15);
      lastPoseX = NaN;
      heading = 1;
    }
    if (first || rewind) dt = 0;
    else if (dt > 0.1) dt = 0.1;
    lastT = t;

    // -- wind grid (96 samples, smoothed) --
    const canSample = wind && typeof wind.sample === 'function';
    const blend = first || rewind ? 1 : Math.min(1, dt * 8);
    for (let j = 0, n = 0; j < GRID_Y; j++) {
      const gy = WATER_TOP + (j * WATER_SPAN) / (GRID_Y - 1);
      for (let i = 0; i < GRID_X; i++, n++) {
        let vx = 18, vy = 0, st = 0.15;
        if (canSample) {
          windOut.vx = 18; windOut.vy = 0; windOut.strength = 0.15;
          const s = wind.sample((i * 960) / (GRID_X - 1), gy, t, windOut) || windOut;
          if (s.vx === s.vx) vx = s.vx;
          if (s.vy === s.vy) vy = s.vy;
          if (s.strength === s.strength) st = s.strength;
        }
        gVx[n] += (vx - gVx[n]) * blend;
        gVy[n] += (vy - gVy[n]) * blend;
        gSt[n] += (st - gSt[n]) * blend;
      }
    }

    // -- base water --
    for (let i = 0; i < N_BASE; i++) {
      const d = bD[i];
      const y0 = bY[i];
      let x = bX[i] + bSp[i] * t + bOx[i];
      x -= WRAP_W * Math.floor((x - WRAP_X0) / WRAP_W);
      sampleGrid(x, y0);
      if (dt > 0) {
        const mob = 0.3 + 0.6 * d;
        let ox = bOx[i] + (wvx - 18) * mob * dt;
        if (ox > WRAP_W) ox -= WRAP_W; else if (ox < -WRAP_W) ox += WRAP_W;
        bOx[i] = ox;
        bOy[i] += (wvy * 0.3 * mob - bOy[i] * 0.9) * dt;
      }
      let op = bOp[i];
      if (x < 0) op *= (x + 40) * 0.025; else if (x > 960) op *= (1000 - x) * 0.025;
      const k = TAU / (160 + 380 * d);
      const amp = 1 + 7 * d;
      const a = k * x - (0.45 + 0.25 * d) * t + y0 * 0.06;
      const y = y0 + amp * Math.sin(a) + bOy[i];
      if (x < 396) op *= 1 - islandCover(x, y);
      if (op < 0.015) continue;
      const g = 0.5 + wst;
      const tx = 1 + (wvx - 18) * 0.011 * g;
      const ty = amp * k * Math.cos(a) + wvy * 0.008 * g;
      const inv = bLen[i] / (Math.sqrt(tx * tx + ty * ty) + 1e-4);
      const dx = tx * inv;
      const dy = ty * inv;
      dab(x + dx * 0.5, y + dy * 0.5, bR[i], bG[i], bB[i], bSz[i], op, 0.2 - 0.6 * d, dx, dy, i);
    }

    // -- braided ribbons --
    for (let i = 0; i < N_RIBBON; i++) {
      const j = pRib[i];
      const d = rD[j];
      let x = pX[i] + pSpd[i] * t + pOx[i];
      x -= WRAP_W * Math.floor((x - WRAP_X0) / WRAP_W);
      sampleGrid(x, rY[j]);
      if (dt > 0) {
        const mob = 0.3 + 0.6 * d;
        let ox = pOx[i] + (wvx - 18) * mob * dt;
        if (ox > WRAP_W) ox -= WRAP_W; else if (ox < -WRAP_W) ox += WRAP_W;
        pOx[i] = ox;
        pOy[i] += (wvy * 0.3 * mob - pOy[i] * 0.9) * dt;
      }
      let op = pOp[i] * (1 + 0.25 * wst);
      if (x < 0) op *= (x + 40) * 0.025; else if (x > 960) op *= (1000 - x) * 0.025;
      if (op < 0.015) continue;
      const k = rK[j];
      const w = rW[j];
      const amp = rA[j];
      const sep = rSep[j];
      const m = pM[i];
      const a1 = k * x - w * t + rP1[j];
      const a2 = k * 0.47 * x - w * 0.6 * t + rP2[j] + m;
      const a3 = k * 1.9 * x - w * 1.3 * t + rP3[j] + m;
      const y =
        rY[j] + pLat[i] + pOy[i] +
        amp * (0.6 * Math.sin(a1) + 0.55 * Math.sin(a2)) + sep * Math.sin(a3);
      if (y < WATER_TOP - 1) continue;
      if (x < 396) {
        op *= 1 - islandCover(x, y);
        if (op < 0.015) continue;
      }
      // a little extra light where the ribbons cross the moon path
      const q = (x - 760) / (40 + 90 * d);
      const q2 = q * q;
      op *= 1 + 0.45 / (1 + q2 * q2);
      if (op > 1) op = 1;
      const g = 0.5 + wst;
      const tx = 1 + (wvx - 18) * 0.011 * g;
      const ty =
        amp * k * (0.6 * Math.cos(a1) + 0.2585 * Math.cos(a2)) +
        sep * k * 1.9 * Math.cos(a3) + wvy * 0.008 * g;
      const inv = (pLen[i] * (1 + 0.4 * wst)) / (Math.sqrt(tx * tx + ty * ty) + 1e-4);
      const dx = tx * inv;
      const dy = ty * inv;
      dab(x + dx * 0.5, y + dy * 0.5, pR[i], pG[i], pB[i], pSz[i], op, 0.2 - 0.6 * d, dx, dy, 6000 + i);
    }

    // -- curls --
    for (let c = 0; c < N_CURLS; c++) {
      const d = cD[c];
      let cx = cX[c] + cSp[c] * t + cOx[c];
      cx -= WRAP_W * Math.floor((cx - WRAP_X0) / WRAP_W);
      sampleGrid(cx, cY[c]);
      if (dt > 0) {
        const mob = 0.3 + 0.6 * d;
        let ox = cOx[c] + (wvx - 18) * mob * dt;
        if (ox > WRAP_W) ox -= WRAP_W; else if (ox < -WRAP_W) ox += WRAP_W;
        cOx[c] = ox;
        cOy[c] += (wvy * 0.3 * mob - cOy[c] * 0.9) * dt;
      }
      const ph = cPh[c];
      const cy = cY[c] + cOy[c] + (2 + 8 * d) * Math.sin(cx * 0.011 - t * 0.5 + ph);
      let vis = 0.3 + 0.7 * sstep(-0.6, 0.5, Math.sin(t * 0.23 + ph * 3));
      if (cx < 0) vis *= (cx + 40) * 0.025; else if (cx > 960) vis *= (1000 - cx) * 0.025;
      if (cx < 430) vis *= 1 - islandCover(cx - 20, cy);
      if (vis < 0.03) continue;
      const hand = cHand[c];
      const R = cRad[c] * (1 + 0.12 * Math.sin(t * 0.7 + ph)) * (1 + 0.3 * wst);
      const z = 0.2 - 0.6 * d;
      const wdx = (wvx - 18) * 0.006 * (0.5 + wst);
      const wdy = wvy * 0.005 * (0.5 + wst);
      const base = c * N_PER_CURL;
      for (let k = 0; k < N_PER_CURL; k++) {
        const q = base + k;
        const u = qU[q];
        let px, py, tx, ty, len = qLen[q];
        if (u < 0) {
          px = cx + u * R * 4;
          py = cy - hand * R * 0.34;
          tx = 1; ty = 0;
        } else {
          const th = -HALF_PI + u * TAU * 1.3;
          const r = R * (1 - 0.72 * u);
          const cs = Math.cos(th);
          const sn = Math.sin(th);
          px = cx + r * cs * 1.5;
          py = cy + hand * r * sn * 0.34;
          tx = -sn * 1.5; ty = hand * cs * 0.34;
          len *= 1 - 0.5 * u;
        }
        const op = 0.18 * qOp[q] * vis * sstep(-0.36, -0.08, u) * (1 - sstep(0.8, 1, u));
        if (op < 0.015 || py < WATER_TOP) continue;
        tx += wdx; ty += wdy;
        const inv = len / (Math.sqrt(tx * tx + ty * ty) + 1e-4);
        const dx = tx * inv;
        const dy = ty * inv;
        dab(px + qJx[q] + dx * 0.5, py + qJy[q] + dy * 0.5, qR[q], qG[q], qB[q], qSz[q], op, z, dx, dy, 11000 + q);
      }
    }

    // -- moon glitter + maple gold reflection --
    for (let i = 0; i < N_SHIMMER; i++) {
      const d = sD[i];
      const ph = sPh[i];
      const tw = Math.sin(t * sRate[i] + ph);
      let op = i < N_MOON ? sOp[i] * sstep(-0.25, 0.9, tw) : sOp[i] * (0.55 + 0.45 * tw);
      if (op < 0.02) continue;
      const y0 = sY[i];
      sampleGrid(sX[i], y0);
      const g = 0.5 + wst;
      const x = sX[i] + (1.5 + 4 * d) * Math.sin(t * 0.5 + ph * 1.7) + (wvx - 18) * 0.05 * g;
      const k = TAU / (160 + 380 * d);
      const amp = 1 + 7 * d;
      const a = k * x - (0.45 + 0.25 * d) * t + y0 * 0.06;
      const y = y0 + amp * Math.sin(a) * 0.7 + wvy * 0.04 * g;
      if (y < WATER_TOP) continue;
      if (x < 396) {
        op *= 1 - islandCover(x, y);
        if (op < 0.02) continue;
      }
      const tx = 1 + (wvx - 18) * 0.008 * g;
      const ty = amp * k * Math.cos(a) * 0.7 + wvy * 0.006 * g;
      const inv = sLen[i] / (Math.sqrt(tx * tx + ty * ty) + 1e-4);
      const dx = tx * inv;
      const dy = ty * inv;
      dab(x + dx * 0.5, y + dy * 0.5, sR[i], sG[i], sB[i], sSz[i], op, 0.2 - 0.6 * d, dx, dy, 12000 + i);
    }

    // -- soft tapering wake behind the boat --
    {
      const bx = pose && pose.x === pose.x ? pose.x : 685;
      const by = pose && pose.y === pose.y ? pose.y : 508;
      const tilt = pose && pose.tilt === pose.tilt ? pose.tilt : 0;
      if (dt > 0 && lastPoseX === lastPoseX) {
        const v = (bx - lastPoseX) / dt;
        if (v > 2 || v < -2) heading += (clamp(v / 20, -1, 1) - heading) * Math.min(1, dt * 1.5);
      }
      lastPoseX = bx;
      const z = depthZ(by + 8);
      for (let i = 0; i < N_WAKE; i++) {
        let s = wS[i] + t * wRate[i];
        s -= Math.floor(s);
        const fadeIn = s < 0.08 ? s * 12.5 : 1;
        const fall = 1 - s;
        const op = wOp[i] * fadeIn * fall * Math.sqrt(fall);
        if (op < 0.015) continue;
        const l = wL[i];
        const ph = wPh[i];
        const x = bx - heading * (12 + s * 225) + 3 * Math.sin(t * 0.8 + ph);
        const y =
          by + 1.5 + s * 8 + l * (2 + s * 17) + tilt * 3 * fall +
          (1 + 2.5 * s) * Math.sin(x * 0.045 - t * 1.1 + ph);
        const len = wLen[i] * (0.6 + 0.9 * s);
        const dx = -heading * len;
        const dy = l * len * 0.22;
        dab(x + dx * 0.5, y + dy * 0.5, wR[i], wG[i], wB[i], wSz[i] * (0.8 + 0.5 * s), op, z, dx, dy, 14000 + i);
      }
    }

    // -- expanding broken elliptical ripples --
    const rings = wind && wind.rings;
    if (rings && rings.length) {
      const count = rings.length < MAX_RINGS ? rings.length : MAX_RINGS;
      for (let n = 0; n < count; n++) {
        const ring = rings[n];
        if (!ring) continue;
        const alpha = ring.alpha;
        const radius = ring.radius;
        const rx0 = ring.x;
        const ry0 = ring.y;
        if (!(alpha > 0.01) || !(radius > 0.5) || !(ry0 > WATER_TOP - 2)) continue;
        const d = clamp((ry0 - WATER_TOP) / WATER_SPAN, 0, 1);
        const ps = 0.55 + 0.6 * d;
        const rr = (radius > 100 ? 100 : radius) * ps;
        const fade = 0.6 * (alpha > 1 ? 1 : alpha) * (1 - 0.6 * Math.min(1, radius / 100));
        let seed = Math.floor(rx0 * 7.3 + ry0 * 13.7) % 48;
        if (seed < 0) seed += 48;
        const z = 0.2 - 0.6 * d;
        const size = 0.32 + 0.5 * d;
        for (let k = 0; k < RING_SLOTS; k++) {
          const sl = (k + seed) % 48;
          const af = kAlpha[sl];
          if (af === 0) continue;
          const rf = kRad[sl];
          const a = ((k + kJit[sl]) / RING_SLOTS) * TAU + seed * 0.37;
          const cs = Math.cos(a);
          const sn = Math.sin(a);
          const x = rx0 + cs * rr * rf;
          const y = ry0 + sn * rr * rf * 0.36;
          if (y < WATER_TOP) continue;
          let op = fade * af * (rf < 0.8 ? 0.55 : 1) * (0.7 + 0.3 * sn);
          if (x < 396) op *= 1 - islandCover(x, y);
          if (op < 0.012) continue;
          const len = (2.5 + rr * 0.16) * kLen[sl];
          const dx = -sn * len;
          const dy = cs * len * 0.36;
          const tone = kTone[sl];
          let r, g, b;
          if (tone < 0.12) { r = 238; g = 232; b = 208; }
          else if (sn > 0) { r = 150 + 40 * tone; g = 210; b = 214; }
          else { r = 60 + 30 * tone; g = 140; b = 172; }
          dab(x + dx * 0.5, y + dy * 0.5, r, g, b, size, op, z, dx, dy, 15000 + seed * RING_SLOTS + k);
        }
      }
    }

    // -- island, litter, bank reflection and reeds (drawn over the water) --
    for (let i = 0; i < iN; i++) {
      const sw = iSw[i];
      let x = iX[i];
      let y = iY[i];
      let dx = iDx[i];
      let dy = iDy[i];
      if (sw > 0) {
        sampleGrid(x, y);
        const lean = clamp((wvx - 18) / 72, -1.2, 1.2) * 4 * (0.3 + wst) + 0.8;
        const s =
          lean +
          Math.sin(t * (1.5 + 0.5 * Math.sin(iPh[i])) + iPh[i] + x * 0.035) *
            (0.9 + 3.2 * wst);
        const sd = iSd[i];
        x += s * sw;
        dx += s * sd;
        dy += wvy * 0.022 * sd;
      }
      dab(x, y, iR[i], iG[i], iB[i], iSz[i], iOp[i], iZ[i], dx, dy, 18000 + i);
    }
  };
}

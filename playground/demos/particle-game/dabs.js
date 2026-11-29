'use strict';
/* ============================================================
   THE DABS: what is to be painted, said once.

   Every particle that is seen becomes one DAB: three places on the screen (a curve: its start, what it bends toward,
   its end), half its width, and its colour; and the dabs are in the order they are to be painted, the first under
   the last. Everything about how a particle LOOKS is decided here, and nowhere else: where it is on the screen, how
   large, how much of it is seen, which colour that makes it, what is painted over what, and the stroke of one that is
   moving (the places it has really been, which the game says: game.stroke).

   Whoever paints only paints. There are two: the graphics card (draw-card.js: every dab at once) and the browser
   (createDabView, below: a line stroked for each). They are given the very same dabs.

     (There were two drawings that each decided all of this for themselves, draw.js and draw-card.js, and they did not
      agree: a dot on its way was fainter in the one than the other, by 77 to 240 in Astra's measure. Astra, reviewing
      the design, 23 November: "The first step I would actually build is shared dab preparation." What is here is the
      card's own, moved; nothing in it was changed in the moving. draw.js is still there, for the older pages that
      ask for what only it draws: trails, see-through paint, a glow.)

   IT CHANGES NOTHING IN THE GAME. It reads the game's state and asks it for strokes; it keeps nothing from one
   picture to the next.
   ============================================================ */
function createDabs(game, universe) {
  const { X, Y, Z, KIND, SHOWN, FAINT, SCALE, TRAVELS, BACK, SEEN, WAS, TURN, RUNS } = game.particles, CAP = game.CAP, kinds = game.kinds, K = kinds.length;
  const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const css = c => 'rgb(' + c.map(Math.round).join(',') + ')';
  const shown = kinds.map(k => hex(k.color)), colour = shown.map(css);
  // (Going from one colour to another is done in OKLab, as in draw.js.)
  const lin = v => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const unlin = v => Math.round(255 * Math.max(0, Math.min(1, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)));
  const toLab = c => { const r = lin(c[0]), g = lin(c[1]), b = lin(c[2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]; };
  const labShown = shown.map(toLab);
  const PAGE = [11, 12, 15], PAGELAB = toLab(PAGE);
  // The same steps as draw.js: of faintness; of faintness and of the turn, for one turning colour; of depth; of a stroke's past.
  const LEVELS = 24, STEPS = 8, SLICES = 40, ZFAR = 3, ZNEAR = -2, CAMERA = 4.2;
  const SX = new Float32Array(CAP), SY = new Float32Array(CAP), SIZE = new Float32Array(CAP), ALPHA = new Float32Array(CAP);
  const view = { yaw: 0, pitch: 0, spin: false, perspective: true, depth: false, size: 0.65, at: [0, 0, 0], zoom: 1, width: 0, height: 0, dpr: 1, glow: 0, trail: 0, dab: 0.7, dabMost: 6, solid: true, deep: 0, dark: 0, darkFrom: -0.7, darkOver: 2.2 };
  // WHAT IS PAINTED OVER WHAT. As in draw.js: from the back of the scene to the front, in slices of depth; in a slice,
  // first those turning colour (the faintest first), then the rest, the faintest first, colour by colour; and of one
  // colour, the three sizes in turn. Every particle is given its place in that order as one number, and they are put
  // in order by counting: no comparing.
  const PER = STEPS * 3 + LEVELS * K * 3, COUNT = new Uint32Array((SLICES + 1) * PER + 1), PLACE = new Uint32Array(CAP), LIVE = new Uint32Array(CAP), ORDER = new Uint32Array(CAP);
  // The colour a particle is drawn in, as one number (red, green, blue). Worked out when first wanted, and kept.
  let SOLID = new Int32Array(K * LEVELS).fill(-1), TURNED = new Map();
  const solidOf = (c, level) => { let v = SOLID[c * LEVELS + level]; if (v < 0) { const seenAs = (level + 0.5) / LEVELS, r = shown[c].map((v, i) => Math.round(PAGE[i] + (v - PAGE[i]) * seenAs)); v = SOLID[c * LEVELS + level] = r[0] | r[1] << 8 | r[2] << 16; } return v; };
  const turnedOf = (kind, was, step, seen) => { const key = ((kind * K + was) * STEPS + step) * STEPS + seen; let v = TURNED.get(key);
    if (v === undefined) { const a = labShown[kind], b = labShown[was], t = (step + 0.5) / STEPS, u = t * t * (3 - 2 * t), as = (seen + 0.5) / STEPS, lab = n => { const v = a[n] + (b[n] - a[n]) * u; return PAGELAB[n] + (v - PAGELAB[n]) * as; };
      const L = lab(0), A = lab(1), B = lab(2), l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3, m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3, s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
      v = unlin(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s) | unlin(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s) << 8 | unlin(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s) << 16; TURNED.set(key, v); }
    return v; };

  const EACH = 32, bytes = new ArrayBuffer(CAP * EACH), F = new Float32Array(bytes), U = new Uint32Array(bytes);      // a dab: seven numbers and its colour

  // THE DABS OF ONE PICTURE, for a canvas so many pixels wide and high. It gives how many there are; they are in "F"
  // and "U" (the same bytes), eight numbers each, in the order they are to be painted, the first under the last.
  function prepare(wide, high) {
    const cy = Math.cos(view.yaw), sy = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch);
    const scale = Math.min(view.width, view.height * 1.1) * 0.36 * view.dpr * view.zoom, ax = view.at[0], ay = view.at[1], az = view.at[2], mx = wide / 2, my = high * 0.47;
    // 1. EVERY PARTICLE: where it is on the screen, how large, how much of it is seen, and its place in the order. (As draw.js.)
    COUNT.fill(0); let live = 0;
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const px = X[p] - ax, py = Y[p] - ay, pz = Z[p] - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp;
      const f = view.perspective ? CAMERA / (CAMERA + z) : 1; SX[p] = mx + x * f * scale; SY[p] = my + y * f * scale;
      // HOW LARGE, BY HOW FAR OFF (view.deep, 0 to 1). At 1, as the stage has it, a dab is as much smaller or larger as
      // the view makes everything at its depth. At 0, hardly at all: a fifth smaller for the farthest things, and no
      // larger for near ones. (Craig, 21 November: "what about z index strokes? Do they change size with camera
      // depth?"; and having tried both on the playground: "Depth is better".)
      const settledSize = Math.max(0.8, Math.min(1, 1.3 * CAMERA / (CAMERA + Math.max(0, z))));
      SIZE[p] = 2.4 * 1.1 * (view.deep > 0 ? settledSize + (f - settledSize) * view.deep : settledSize) * view.dpr * view.size * SCALE[p];      // (and by what share of its own size its entity is shown at: game.js, part 9)
      const sunk = view.dark > 0 ? 1 - view.dark * Math.max(0, Math.min(1, (z - view.darkFrom) / view.darkOver)) : 1;
      const alpha = SHOWN[p] * FAINT[p] * SEEN[p] * 0.95 * sunk; if (alpha < 0.03) continue;
      // (THE ORDER IT IS PAINTED IN goes by how deep it is and how much farther back it is painted, "BACK", together:
      //  game.js. Where it is, how big and how dark go by how deep it is alone.)
      const slice = 1 + Math.max(0, Math.min(SLICES - 1, Math.floor((ZFAR - z - BACK[p]) / (ZFAR - ZNEAR) * SLICES))), size = ((p * 2654435761) >>> 0) % 3, fresh = TURN[p] >= 0.97;
      // (One that has not yet begun to turn is drawn exactly as before, in its old colour, among the rest: see draw.js.
      //  Those turning are painted in fewer, thicker slices of depth.)
      const place = TURN[p] > 0 && !fresh ? (1 + 2 * Math.floor((slice - 1) / 2)) * PER + Math.min(STEPS - 1, Math.floor(alpha * STEPS)) * 3 + size
        : slice * PER + STEPS * 3 + (Math.min(LEVELS - 1, Math.floor(alpha * LEVELS)) * K + (fresh ? WAS[p] : KIND[p])) * 3 + size;
      ALPHA[p] = alpha; PLACE[p] = place; COUNT[place + 1]++; LIVE[live++] = p;
    }
    for (let n = 1; n < COUNT.length; n++) COUNT[n] += COUNT[n - 1];
    for (let n = 0; n < live; n++) { const p = LIVE[n]; ORDER[COUNT[PLACE[p]]++] = p; }
    // 2. EVERY DAB, in that order. A STROKE IS THE PATH ITS PARTICLE HAS JUST TRAVELLED: the very places it was at (see
    // draw.js, where this was settled). One not on a path is a dot, a little longer one way than the other.
    const string = 1 / (scale || 1), T = game.strokeAt, wider = 1 + 0.9 * view.dab;
    const onScreen = (wx, wy, wz, into) => { const px = wx - ax, py = wy - ay, pz = wz - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp, f = view.perspective ? CAMERA / (CAMERA + z) : 1; into[0] = mx + x * f * scale; into[1] = my + y * f * scale; };
    const M1 = [0, 0], M2 = [0, 0];
    for (let n = 0; n < live; n++) {
      const p = ORDER[n], q = p * 3, x = X[p], y = Y[p], z = Z[p], own = (p * 2654435761) >>> 0, o = n * 8, sx = SX[p], sy2 = SY[p];
      const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab, bx = Math.cos(turn) * bit, by = Math.sin(turn) * bit;
      let long = 0;      // how long it is drawn, if it is drawn out into a stroke
      if (!RUNS[p]) { F[o] = sx - bx; F[o + 1] = sy2 - by; F[o + 2] = sx; F[o + 3] = sy2; F[o + 4] = sx + bx; F[o + 5] = sy2 + by; }
      else {
        const most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255);      // how long its dab may be
        // Where it has been, for as long as its tail and no longer than its dab may be: the dots say (game.js, "stroke").
        // The dab is the curve through where it is, the place half way back, and the place at the end.
        game.stroke(p, most); const hx = T[0], hy = T[1], hz = T[2], ex = T[3], ey = T[4], ez = T[5];
        onScreen(2 * hx - (x + ex) / 2, 2 * hy - (y + ey) / 2, 2 * hz - (z + ez) / 2, M1); onScreen(ex, ey, ez, M2);
        // (Until it has moved a pixel or two it is the resting dot EXACTLY; then the one becomes the other over the next few pixels.)
        const far = Math.sqrt((sx - M2[0]) * (sx - M2[0]) + (sy2 - M2[1]) * (sy2 - M2[1])), lack = Math.max(0, Math.min(1, 1 - (far - 1.5 * view.dpr) / (3 * view.dpr))), grown = 1 - lack, ox = bx * lack, oy = by * lack;
        F[o] = sx + (M2[0] - sx) * grown - ox; F[o + 1] = sy2 + (M2[1] - sy2) * grown - oy; F[o + 2] = sx + (M1[0] - sx) * grown; F[o + 3] = sy2 + (M1[1] - sy2) * grown; F[o + 4] = sx + ox; F[o + 5] = sy2 + oy;
        long = Math.hypot(F[o + 2] - F[o], F[o + 3] - F[o + 1]) + Math.hypot(F[o + 4] - F[o + 2], F[o + 5] - F[o + 3]);
      }
      // PAINT THAT IS TRAVELLING GIVES NO MORE LIGHT THAN IT DID AS A DOT. A dab on its way from one scene to the next is
      // drawn out into a stroke, which covers more of the picture; so it is as much FAINTER as it covers more. (What it
      // covers: its length by its width, and its two round ends.)
      //   (A stroke was as strong as the dot. At a change of scene, when thousands of dabs set out at once, the whole
      //    picture was a quarter brighter for a second. Craig, 22 November: "There is a SLIGHT flash when animating
      //    between scenes ... Colors get brighter??" Thinner was tried beside fainter; Craig: "Fainter is better.")
      // PAINT THAT RUNS ALONG ITS OWN LINE IS AS STRONG AS EVER: a wave, a river. Its stroke is how it is painted, and
      // its strength was settled by eye as a stroke.
      //   (For an hour every stroke was made fainter, a running line's too. A sea is half strokes: it was little more
      //    than half as bright. Craig: "the waves scene is super faded." Claude had measured the valley, 2%, and not the sea.)
      const half = SIZE[p] * wider * (own % 3 === 0 ? 0.72 : own % 3 === 1 ? 1 : 1.38) / 2; let a = ALPHA[p];
      // (How much it is paint in transit is the dots' to say: game.particles.TRAVELS, which comes and goes over a moment.)
      if (TRAVELS[p] > 0 && long > 2 * bit) a *= 1 - TRAVELS[p] * (1 - (4 * half * bit + Math.PI * half * half) / (2 * half * long + Math.PI * half * half));
      F[o + 6] = half;
      const fresh = TURN[p] >= 0.97;
      U[o + 7] = TURN[p] > 0 && !fresh ? turnedOf(KIND[p], WAS[p], Math.min(STEPS - 1, Math.floor(TURN[p] * STEPS)), Math.min(STEPS - 1, Math.floor(a * STEPS))) : solidOf(fresh ? WAS[p] : KIND[p], Math.min(LEVELS - 1, Math.floor(a * LEVELS)));
    }
    return live;
  }

  // The colours may be changed as a whole after the view is made (as in draw.js).
  function recolour(change) { SOLID.fill(-1); TURNED = new Map(); kinds.forEach((k, i) => { const c = change(hex(k.color)); shown[i] = c; colour[i] = css(c); labShown[i] = toLab(c); }); }

  return { prepare, view, colour, recolour, F, U, bytes, PAGE, EACH };
}

// THE BROWSER PAINTS THEM: for where the graphics card cannot. Each dab is a curve stroked at its width, with round ends,
// in its colour; in the order given. (The card softens a dab's edge by its own sum and the browser by its own: the
// pictures are the same dabs, and not the same to the last pixel.)
function createDabView(canvas, game, universe) {
  const ctx = canvas.getContext('2d', { alpha: false }), dabs = createDabs(game, universe), view = dabs.view, F = dabs.F, U = dabs.U, PAGE = dabs.PAGE;
  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }
  function draw() {
    const live = dabs.prepare(canvas.width, canvas.height);
    ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalAlpha = 1; ctx.fillStyle = 'rgb(' + PAGE.join(',') + ')'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    // (Dabs that follow one another in the same colour and width are one path: the browser strokes it in one go.)
    let colour = -1, wide = -1, open = false;
    for (let n = 0; n < live; n++) { const o = n * 8, c = U[o + 7] & 0xffffff, w = Math.max(1, Math.round(F[o + 6] * 4) / 2);
      if (c !== colour || w !== wide) { if (open) ctx.stroke(); colour = c; wide = w; ctx.strokeStyle = 'rgb(' + (c & 255) + ',' + (c >> 8 & 255) + ',' + (c >> 16 & 255) + ')'; ctx.lineWidth = w; ctx.beginPath(); open = true; }
      ctx.moveTo(F[o], F[o + 1]); ctx.quadraticCurveTo(F[o + 2], F[o + 3], F[o + 4], F[o + 5]); }
    if (open) ctx.stroke();
  }
  return { draw, resize, view, colour: dabs.colour, recolour: dabs.recolour };
}
if (typeof module !== 'undefined') module.exports = { createDabs, createDabView };

'use strict';
/* ============================================================
   THE DRAWING

   How the game is shown. None of this is rules: a different way
   of drawing would leave every particle exactly where it is.

   A particle is a small round dot, with no glow. What is far
   off is drawn smaller and dimmer, and its colour goes over
   toward the pale blue of distance. Nothing hides anything.
   ============================================================ */

function createView(canvas, game, universe) {
  const ctx = canvas.getContext('2d'), { X, Y, Z, KIND, SHOWN, FAINT, SCALE, TRAVELS, BACK, SEEN, WAS, TURN, RUNS } = game.particles, CAP = game.CAP, kinds = game.kinds;
  const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));

  // A particle shows its colour.
  const shown = kinds.map(k => hex(k.color));
  const css = c => 'rgb(' + c.map(Math.round).join(',') + ')';
  const colour = shown.map(css), distant = shown.map(c => css(c.map((v, i) => v * 0.62 + [150, 170, 205][i] * 0.38)));

  // Going from one colour to another is done in OKLab, where even steps look even, so a shift does not dip through mud.
  const lin = v => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const unlin = v => Math.round(255 * Math.max(0, Math.min(1, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)));
  const toLab = c => { const r = lin(c[0]), g = lin(c[1]), b = lin(c[2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]; };
  const fromLab = (L, a, b) => { const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
    return 'rgb(' + unlin(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s) + ',' + unlin(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s) + ',' + unlin(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s) + ')'; };
  const labShown = shown.map(toLab);

  const PAGE = [11, 12, 15], far = c => c.map((v, i) => v * 0.62 + [150, 170, 205][i] * 0.38);      // the page's own colour; and a colour as it is far off
  let SOLID = [], SOLIDRGB = [];                            // (no transparency) the colour each colour is drawn in at each step of fading, worked out when first wanted
  const LEVELS = 24, STEPS = 8,      // how many steps of faintness a particle is drawn in; and, for one turning colour, of faintness and of the turn
        SX = new Float32Array(CAP), SY = new Float32Array(CAP), SIZE = new Float32Array(CAP);
  // (no transparency) the scene is painted from the back to the front, in this many slices of depth.
  //   (There were eight, each as deep as five eighths of a unit. Two things closer together in depth than that were
  //    painted in whichever order their colours came, not by which was in front. So a boat set just in front of the
  //    water was painted under it. Forty, an eighth of a unit each, since 22 November.)
  const SLICES = 40, ZFAR = 3, ZNEAR = -2;
  const buckets = Array.from({ length: (SLICES + 1) * kinds.length * 2 * LEVELS }, () => []);
  const view = { yaw: 0.6, pitch: 0.18, spin: true, perspective: true, depth: true, size: 0.65, at: [0, 0, 0], zoom: 1, width: 0, height: 0, dpr: 1, glow: 0, trail: 0, dab: 0, dark: 0, darkFrom: -0.7, darkOver: 2.2 };

  let frameNo = 0, looked = '';
  // For dabs of paint: two places that follow behind each particle, one after the other, and when it was last drawn. They
  // are places IN THE SCENE, not on the screen, so that turning the view does not draw every dab out into a streak.
  const F1 = new Float32Array(CAP * 3), F2 = new Float32Array(CAP * 3), DRAWN = new Int32Array(CAP).fill(-9);
  // Where each particle was after each of the last few steps, and when those were (for dabs). The game's own: its state. This keeps none.

  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }

  function draw() {
    // TRAILS, if the page asks (view.trail, 0 to 1; 0 unless set). The picture before is not wiped away but dimmed, so a
    // particle that is moving leaves a fading streak behind it, and one that is still leaves nothing. It moves no particle.
    // (A second way, thin lasting lines, was tried on 21 November. Craig: "what you had before was better." It was taken out.)
    // THE VIEW'S OWN MOVEMENT LEAVES NO TRAIL. Craig: "There's still this blurring effect when panning that I don't like."
    // When the view turns or moves, everything shifts on the screen though no particle has moved. So in any picture in
    // which the view is not where it was, the picture before is wiped away whole.
    const looking = [view.yaw, view.pitch, view.zoom, view.at[0], view.at[1], view.at[2], view.width, view.height, view.size].join(), turned = looking !== looked; looked = looking;
    const streaks = view.trail > 0 && !turned;
    ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalAlpha = streaks ? Math.max(0.05, 1 - view.trail) : 1; ctx.fillStyle = '#0b0c0f'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    if (streaks) {
      // Dimming alone never quite reaches the page's own dark: a faint grey mark was left behind every moving particle
      // ("a faint, faint shadow", Craig). So every other picture, everything is also taken down by one step of
      // brightness, and then nothing is allowed darker than the page. What is left of a trail now goes out completely.
      if (frameNo % 2 === 0) { ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'difference'; ctx.fillStyle = 'rgb(1,1,1)'; ctx.fillRect(0, 0, canvas.width, canvas.height); }
      ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'lighten'; ctx.fillStyle = '#0b0c0f'; ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.globalCompositeOperation = 'source-over';
    }
    const cy = Math.cos(view.yaw), sy = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch);
    const scale = Math.min(view.width, view.height * 1.1) * 0.36 * view.dpr * view.zoom, [ax, ay, az] = view.at,      // the camera looks at a place, from an angle, from nearer or farther
       mx = canvas.width / 2, my = canvas.height * 0.47, CAMERA = 4.2, turning = [];
    // Where a place in the scene is on the screen, as the view now stands.
    const onScreen = (wx, wy, wz) => { const px = wx - ax, py = wy - ay, pz = wz - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp, f = view.perspective ? CAMERA / (CAMERA + z) : 1; return [mx + x * f * scale, my + y * f * scale]; };
    // (Dabs.) The two places behind a particle, which follow it: they are what a moving dab is drawn out along.
    // If the page caps a dab's length (view.dabMost), the two places follow from much farther back: most of a second of
    // the path, not a sixth. The dab is then that stretch of path drawn small, so a short dab shows the bend it is on.
    // (Craig: "some of the strokes are still stiff. 5px pills still need to bend around curves.")
    const ownLag = view.dabMost > 0 ? (view.dabLag || 0.06) : 0.34 - 0.24 * view.dab;      // how quickly they catch up: the more dab, the longer the stroke
    // ONLY WHAT MOVES ON ITS OWN IS DRAWN OUT. Craig, 21 November, of the boat's sail smearing as the boat rocked: "for
    // things that are stationary, the dots should not stretch ... colors only stretch if they follow a path, if they are
    // moving independently." The game says which those are (RUNS): on an arrow, on a journey, or free. One that is only
    // carried by its shape stays a dot: its two places keep close behind it, so a stroke it arrived with closes up in a
    // moment and is not drawn out again.
    // A STROKE IS THE PATH ITS PARTICLE HAS JUST TRAVELLED. Not a path worked out for it: the very places it was at.
    // Where a page caps a dab's length, the drawing keeps, for every particle, where it was at each of the last few
    // pictures (PAST). The dab of a particle on a path is laid back along those places from where it is now: as far as the
    // dab is long, or as far as it came in the last half second if that is less. So a dab bends exactly as its particle
    // turned, is as long as it is fast, and cannot leap, because where a thing has been does not leap.
    //   Craig, 21 November: "the strokes should follow curve to exactly the path that they're currently on"; "some strokes
    //   bend hard, and the dots need to bend that much too"; and of a change of scene: "there's still a little bit of a
    //   flash as soon as I click".
    //   Four ways came before this one, each in use for part of that day:
    //     two places that caught up with the particle in time: the dab pointed where it had been going a moment ago;
    //     two places towed behind it on a string: a dab through three places turns half as much as the path through them;
    //     the path worked out from its velocity and the pull on it at that instant: exact while the pull is steady, and
    //       wrong at the instant the pull changes (a journey beginning), where every stroke was cut short or hooked;
    //     the same, with the dab's length changed only by degrees: it hooked the more.
    //   Each of the last two needed limits and special cases round it. This needs none: it does not ask how a particle is
    //   being moved, only where it has been.
    //   (Where it has been is the game's to know, and is in its state: game.particles.PAST. Until 21 November each drawing
    //   kept its own, and wiped a particle's whenever it went one picture undrawn: a stroke that faded from sight on its
    //   journey came back as a dot.)
    const worked = view.dabMost > 0, string = 1 / (scale || 1), T = game.strokeAt;
    const follow = p => { const q = p * 3, lag = RUNS[p] ? ownLag : 0.5;
      if (worked) { const x = X[p], y = Y[p], z = Z[p];
        if (!RUNS[p]) { F1[q] = F2[q] = x; F1[q + 1] = F2[q + 1] = y; F1[q + 2] = F2[q + 2] = z; DRAWN[p] = frameNo; return; }      // not on a path: a dot
        const own = (p * 2654435761) >>> 0, most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255);      // how long its dab may be (its own length, as any dab has)
        // Where it has been, for as long as its tail and no longer than its dab may be: the dots say (game.js, "stroke").
        game.stroke(p, most); const mx = T[0], my = T[1], mz = T[2], ex = T[3], ey = T[4], ez = T[5];
        F2[q] = ex; F2[q + 1] = ey; F2[q + 2] = ez;
        F1[q] = 2 * mx - (x + ex) / 2; F1[q + 1] = 2 * my - (y + ey) / 2; F1[q + 2] = 2 * mz - (z + ez) / 2;
        DRAWN[p] = frameNo; return; }
      if (DRAWN[p] === frameNo - 1) { for (let c = 0; c < 3; c++) { const now = c === 0 ? X[p] : c === 1 ? Y[p] : Z[p]; F1[q + c] += (now - F1[q + c]) * lag; F2[q + c] += (F1[q + c] - F2[q + c]) * lag; } }
      else { F1[q] = F2[q] = X[p]; F1[q + 1] = F2[q + 1] = Y[p]; F1[q + 2] = F2[q + 2] = Z[p]; }      // new here: no path yet
      DRAWN[p] = frameNo; };
    // The line of one particle's dab, added to the path being made. ("own" is the particle's own number, for what is its alone.)
    const dabOf = (p, own, ctx) => {      // ("ctx" here is whatever the line is added to: the canvas's path, or a path kept aside)
              const x = SX[p], y = SY[p], q = p * 3, long = worked && RUNS[p] ? 1 : 0.55 + 0.9 * ((own >>> 8) % 256) / 255;      // its own length for the same speed
              const [mx1, my1] = onScreen(F1[q], F1[q + 1], F1[q + 2]), [mx2, my2] = onScreen(F2[q], F2[q + 1], F2[q + 2]);      // where those two places are, as the view now stands
              const gone = Math.hypot(x - mx2, y - my2) * long;
              // (One on a path is never the little oval lying its own way: as it slows its dab only shortens, down to a round
              //  dot. It used to change to the oval below a certain speed, and back, and so flickered.)
              if (!(worked && RUNS[p]) && gone < (RUNS[p] ? 0.6 : 4 * view.dpr)) { const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab;      // still: a dot, a little longer one way
                ctx.moveTo(x - Math.cos(turn) * bit, y - Math.sin(turn) * bit); ctx.lineTo(x + Math.cos(turn) * bit, y + Math.sin(turn) * bit + 0.01); }
              else { const l = worked && RUNS[p] ? 1 : view.dabMost > 0 ? long * Math.min(1, view.dabMost * SIZE[p] / gone) : long;      // (a page may say the longest a dab is drawn, in dab-widths: a stroke, not a hair)
                // (One on a path that is hardly moving is NEVER SMALLER THAN A DOT AT REST. A dot at rest is a little longer one way
                //  than the other; one on a path was a bare round point until it moved, which is less paint. So at a change
                //  of scene every dot shrank as it was given its new place, and the picture dimmed by a fifth in an eighth
                //  of a second. Now what its stroke lacks of a resting dot's length is made up, along the dot's own way;
                //  and less of it as the stroke grows, so that the one becomes the other with no step.)
                let ox = 0, oy = 0, grown = 1; if (worked && RUNS[p]) { const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab, lack = Math.max(0, Math.min(1, 1 - (gone - 1.5 * view.dpr) / (3 * view.dpr))); ox = Math.cos(turn) * bit * lack; oy = Math.sin(turn) * bit * lack; grown = 1 - lack; }
                // (Until it has moved a pixel or two it is the resting dot EXACTLY, not nearly: a dot in place that is given a
                //  journey must not change at all until it goes. Then the one becomes the other over the next few pixels.)
                ctx.moveTo(x + (mx2 - x) * l * grown - ox, y + (my2 - y) * l * grown - oy); ctx.quadraticCurveTo(x + (mx1 - x) * l * grown, y + (my1 - y) * l * grown, x + ox, y + oy + 0.01); } };      // (the hundredth: a dab of no length at all is still drawn, as a dot)
    // THE DABS OF ONE COLOUR, PAINTED. Three sizes, each in one go.
    //   (Three looks were tried here on 21 November and taken out: no two dabs quite one colour, thick paint with its
    //    shadow and its light, and a flat brush. Craig: "The oil painting has gone a little bit too far, and I think what
    //    we had was just perfect.")
    function paintDabs(list, rgb, alpha) {
      // (Dabs of one width are drawn together. A width is one of three, by chance, times the particle's own size, to the
      //  quarter of a dot: it was the size of whichever particle came last in the list, for all of them.)
      const paths = new Map();
      for (const p of list) { const own = (p * 2654435761) >>> 0, key = (own % 3) + 3 * Math.max(1, Math.round(SIZE[p] * 4)); let path = paths.get(key); if (!path) paths.set(key, path = new Path2D()); dabOf(p, own, path); }
      ctx.lineCap = 'round'; ctx.lineJoin = 'round'; ctx.globalAlpha = alpha;
      for (const [key, path] of paths) { const size = key % 3;
        ctx.lineWidth = Math.floor(key / 3) / 4 * (1 + 0.9 * view.dab) * [0.72, 1, 1.38][size]; if (rgb) ctx.strokeStyle = css(rgb.map(v => Math.max(0, Math.min(255, v)))); ctx.stroke(path); }
    }
    for (const b of buckets) b.length = 0;
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const px = X[p] - ax, py = Y[p] - ay, pz = Z[p] - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp;
      const f = view.perspective ? CAMERA / (CAMERA + z) : 1; SX[p] = mx + x * f * scale; SY[p] = my + y * f * scale;
      const near = view.depth ? Math.max(0, Math.min(1, 0.5 - z / 3.2)) : 0.75;
      // (view.deep, 0 to 1: how much a dab's size follows how far off it is. As in draw-card.js, so that the two drawings agree.)
      const settledSize = Math.max(0.8, Math.min(1, 1.3 * CAMERA / (CAMERA + Math.max(0, z))));
      SIZE[p] = 2.4 * (view.depth ? 0.7 + 0.75 * near : 1.1) * (view.deep > 0 ? settledSize + (f - settledSize) * view.deep : settledSize) * view.dpr * view.size * SCALE[p];      // (and by what share of its own size its entity is shown at: game.js, part 9)
      // DARKER FURTHER BACK, if the page asks (view.dark, 0 to 1; 0 unless set): what is nearest is at full strength, and
      // the farther back a thing is, the more it sinks into the dark of the page.
      const sunk = view.dark > 0 ? 1 - view.dark * Math.max(0, Math.min(1, (z - view.darkFrom) / view.darkOver)) : 1;
      const alpha = SHOWN[p] * FAINT[p] * SEEN[p] * (view.depth ? 0.62 + 0.38 * near : 0.95) * sunk;      // there, as faint as its shape makes it, and as much as is seen of it on its way
      // PAINT THAT IS TRAVELLING GIVES NO MORE LIGHT THAN IT DID AS A DOT: drawn out into a stroke, it is as much fainter
      // as it covers more. Paint that runs along its own line is as strong as ever. (As draw-card.js, where the reasons
      // are. How long it is drawn: how far it has come, within its own length and its tail.)
      let seenAs = alpha;
      if (worked && RUNS[p] && TRAVELS[p] > 0) { const own = (p * 2654435761) >>> 0, most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255), came = game.stroke(p, most);
        const long = came * scale * f, half = SIZE[p] * (1 + 0.9 * view.dab) * [0.72, 1, 1.38][own % 3] / 2, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab;
        if (long > 2 * bit) seenAs *= 1 - TRAVELS[p] * (1 - (4 * half * bit + Math.PI * half * half) / (2 * half * long + Math.PI * half * half)); }
      if (seenAs < 0.03) continue;                // too faint to be seen: not drawn at all (it used to be drawn at the faintest step)
      // (No transparency: which slice of depth it is painted in. Every particle is painted at its own depth, one on its way
      //  too. First those on their way were painted under everything, and each came out on top at once as it arrived:
      //  Craig, "colors are still chunking in from transparent to light. It's abrupt.")
      const slice = !view.solid ? 0 : 1 + Math.max(0, Math.min(SLICES - 1, Math.floor((ZFAR - z - BACK[p]) / (ZFAR - ZNEAR) * SLICES)));      // (painted in the order of how deep it is and how much farther back it is painted: as draw-card.js)
      // WHAT IS IN PLACE DOES NOT CHANGE AT A CLICK. Craig, 21 November: "everything that was in place, as soon as I click
      // a transition, it just briefly changes. That's the issue." At a change every particle is told its new colour at
      // once, and from that moment was drawn the other way, as one turning colour: in other steps of faintness, and laid
      // under its neighbours where it had lain among them. Nothing about it had changed yet, and half the picture
      // shifted. Now one that has not yet begun to turn (still all but wholly its old colour) is drawn exactly as before,
      // in its old colour, among the rest.
      const fresh = TURN[p] >= 0.97;
      if (TURN[p] > 0 && !fresh) { turning.push(p, seenAs, slice > 0 ? 1 + 2 * Math.floor((slice - 1) / 2) : 0); continue; }      // (those turning colour are painted in fewer, thicker slices of depth: see STEPS)
      const far = view.depth && z > 1.6 ? 1 : 0;
      buckets[((slice * 2 * kinds.length + (fresh ? WAS[p] : KIND[p]) + far * kinds.length) * LEVELS) + Math.min(LEVELS - 1, Math.floor(seenAs * LEVELS))].push(p);
    }
    frameNo++;
    // NO TRANSPARENCY, if the page asks (view.solid; off unless set). Craig, 21 November: "Fading out means increasing
    // contrast until it matches the background." A faded particle is then not drawn thinner: it is drawn whole, in a
    // colour that much nearer the page's own. So paint covers paint, and nothing shows through anything.
    // PAINT THAT COVERS MUST BE LAID FROM THE BACK. Craig: "it looks like the water is actually being covered by the
    // hills." So the scene is painted in slices of depth, the farthest first; and within a slice the faintest first.
    const solid = !!view.solid, K2 = kinds.length * 2;
    let turnGroups = null;
    {
      for (let n = 0; n < (solid ? SLICES + 1 : 1) * K2 * LEVELS; n++) {
        const slice = Math.floor(n / (K2 * LEVELS)), r = n % (K2 * LEVELS), c = solid ? r % K2 : Math.floor(r / LEVELS), level = solid ? Math.floor(r / K2) : r % LEVELS;
        if (solid && r === 0) paintTurning(slice);      // those of this slice that are turning colour, under the rest of it
        const list = buckets[(slice * K2 + c) * LEVELS + level], seenAs = (level + 0.5) / LEVELS, alpha = solid ? 1 : seenAs; if (!list.length) continue;
        if (solid && !SOLID[c * LEVELS + level]) SOLID[c * LEVELS + level] = css(SOLIDRGB[c * LEVELS + level] = (c < kinds.length ? shown[c] : far(shown[c - kinds.length])).map((v, i) => PAGE[i] + (v - PAGE[i]) * seenAs));
        ctx.fillStyle = solid ? SOLID[c * LEVELS + level] : c < kinds.length ? colour[c] : distant[c - kinds.length];
        if (view.glow > 0) {                   // EACH PARTICLE'S OWN GLOW, if the page asks for one (view.glow, 0 to 1; 0 unless set): a wider, faint disc under the dot
          ctx.beginPath(); for (const p of list) { const r = SIZE[p] * 1.5; ctx.moveTo(SX[p] + r, SY[p]); ctx.arc(SX[p], SY[p], r, 0, 6.2832); }
          ctx.globalCompositeOperation = 'lighter'; ctx.globalAlpha = Math.min(1, seenAs * 0.2 * view.glow); ctx.fill(); ctx.globalCompositeOperation = 'source-over';      // light adds up where glows overlap
        }
        if (view.dab > 0) {
          // DABS OF PAINT, if the page asks (view.dab, 0 to 1; 0 unless set). Craig: "If these dots are there, they should
          // feel like oil paint." A particle is drawn as a dab with round ends. It moves no particle.
          //   - A STILL particle is a dot. ("If they are motionless then my sense is they should just be dots.") Not a
          //     perfect round one: each is a little longer one way than the other, at an angle of its own, as a touch of
          //     a loaded brush is.
          //   - A MOVING particle's dab is drawn out along the path it has just taken: a curve from where it was a moment
          //     ago to where it is, so on a bend it bends. The faster, the longer: its length is how fast it is going.
          //   - NO TWO ARE ALIKE. Each particle has its own size (three sizes) and its own length for the same speed.
          // Dabs are thicker than dots, so that they touch and overlap as paint does.
          for (const p of list) follow(p);
          ctx.strokeStyle = ctx.fillStyle; paintDabs(list, solid ? SOLIDRGB[c * LEVELS + level] : null, alpha);
          continue;
        }
        ctx.beginPath(); for (const p of list) { const r = SIZE[p] / 2; ctx.moveTo(SX[p] + r, SY[p]); ctx.arc(SX[p], SY[p], r, 0, 6.2832); }
        ctx.globalAlpha = alpha; ctx.fill();
      }
    }
    if (!solid) paintTurning(0);
    // One on its way from one colour to another.
    function paintTurning(slice) {
    if (view.dab > 0 && turning.length) {
      // As dabs, like any other: a particle does not change its shape while it changes its colour. There may be tens of
      // thousands at a change of scene, so they are drawn together: all that go between the same two colours, are as far
      // along, as much seen (each in STEPS steps) and of one size, in one go.
      const K = kinds.length;
      if (!turnGroups) { turnGroups = Array.from({ length: SLICES + 1 }, () => new Map());
        for (let q = 0; q < turning.length; q += 3) { const p = turning[q], own = (p * 2654435761) >>> 0, groups = turnGroups[turning[q + 2]]; follow(p);
          const key = (((KIND[p] * K + WAS[p]) * STEPS + Math.min(STEPS - 1, Math.floor(TURN[p] * STEPS))) * STEPS + Math.min(STEPS - 1, Math.floor(turning[q + 1] * STEPS))) * 3 + own % 3;
          const g = groups.get(key); if (g) g.push(p); else groups.set(key, [p]); } }
      const groups = turnGroups[slice]; if (!groups.size) return;
      ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      const PAGELAB = toLab(PAGE), each = solid ? [...groups].sort((a, b) => Math.floor(a[0] / 3) % STEPS - Math.floor(b[0] / 3) % STEPS) : groups;      // (no transparency: the faintest first)
      for (const [key, list] of each) { const size = key % 3, seen = Math.floor(key / 3) % STEPS, step = Math.floor(key / 3 / STEPS) % STEPS, pair = Math.floor(key / 3 / STEPS / STEPS), a = labShown[Math.floor(pair / K)], b = labShown[pair % K];
        const v = (step + 0.5) / STEPS, u = v * v * (3 - 2 * v);
        const as = (seen + 0.5) / STEPS, back = solid ? as : 1, lab = n => { const v = a[n] + (b[n] - a[n]) * u; return PAGELAB[n] + (v - PAGELAB[n]) * back; };
        ctx.globalAlpha = solid ? 1 : as; ctx.strokeStyle = fromLab(lab(0), lab(1), lab(2));
        // (The colour as three numbers. A canvas gives back '#rrggbb' for a colour set as 'rgb(r, g, b)', and this read it
        //  as that alone: anything that gave it back as it was set had every turning dab near black. Astra, 22 November.)
        const set = String(ctx.strokeStyle), rgb = set[0] === '#' ? [1, 3, 5].map(n => parseInt(set.slice(n, n + 2), 16)) : (set.match(/[\d.]+/g) || [0, 0, 0]).slice(0, 3).map(Number);
        paintDabs(list, solid ? rgb : null, solid ? 1 : as); }
    } else if (slice === 0) for (let q = 0; q < turning.length; q += 3) {
      const p = turning[q], a = labShown[KIND[p]], b = labShown[WAS[p]], v = TURN[p], u = v * v * (3 - 2 * v), r = SIZE[p] / 2;
      ctx.globalAlpha = turning[q + 1]; ctx.fillStyle = fromLab(a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u);
      ctx.beginPath(); ctx.arc(SX[p], SY[p], r, 0, 6.2832); ctx.fill();
    }
    }
  }

  // The colours may be changed as a whole after the view is made: "change" is given each colour as [r, g, b] and gives
  // back the colour to draw it in. (So a brighter or stronger look is in the colours themselves, not a filter laid over.)
  function recolour(change) {
    SOLID = []; SOLIDRGB = []; kinds.forEach((k, i) => { const c = change(hex(k.color)); shown[i] = c; colour[i] = css(c); distant[i] = css(c.map((v, n) => v * 0.62 + [150, 170, 205][n] * 0.38)); labShown[i] = toLab(c); });
  }

  return { draw, resize, view, colour, recolour };
}

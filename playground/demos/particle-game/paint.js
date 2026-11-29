'use strict';
// PAINT: the drawing done by the graphics card. Every particle is one mark.
//
// It began on 21 November as a throwaway page for an oil-paint look (demos/oil). Craig took the look back ("The oil
// painting has gone a little bit too far") but the drawing itself stayed worth having, for one plain reason: speed. The
// older drawing (draw.js) paints with the canvas's own lines, and must paint together whatever shares a colour. During a
// change of scene every particle is on its way from one colour to another and fading besides, so nothing shares a colour:
// the book fell to 16 pictures a second in a turn of the page. Here every mark has its own colour at no cost, and 48,000
// are drawn in about 2 ms. Craig, of the book: "it's super slow now ... really, really, really, really slow."
//
//     const paint = createPaint(canvas, game, { apart, fill });   paint.look is what a mark is like; paint.draw() draws.
//
// What a mark is like is "look" (see PLAIN below for every word of it). With look.oil at 0 a mark is clean and digital:
// one flat colour, a smooth edge. The engine is asked nothing new: it says where each particle is, its colour, how much of
// it is seen, whether it is on a path, how fast it is going and how it is pulled, and which point it holds.
function createPaint(canvas, game, { apart = 1.6, fill = 0.96 } = {}) {
  // The colours, as the other pages show them: brighter and stronger.
  const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const COLOUR = game.kinds.map(k => { const lit = hex(k.color).map(v => Math.min(255, v * 2)), grey = 0.2126 * lit[0] + 0.7152 * lit[1] + 0.0722 * lit[2]; return lit.map(v => Math.max(0, Math.min(255, grey + (v - grey) * 1.65)) / 255); });

  // ---------------------------------------------------------------- the graphics card
  const gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
  const SEGMENTS = 6, CAP = game.CAP, PER = 13;      // a mark is a strip of this many pieces; and the numbers each mark is given
  const VERTEX = `#version 300 es
  in vec2 aAt;                  // along the mark (0 its tail, 1 its head) and which side (-1, 1)
  in vec2 iHead, iBend, iTail;  // where the particle is, and the two places behind it, on the screen
  in float iWide, iDepth, iSeed, iRound;
  in vec3 iColour;
  uniform vec2 uScreen;
  out vec2 vAt; out float vLong, vSeed, vRound; out vec3 vColour; out vec2 vAlong;
  void main() {
    float t = aAt.x, s = 1.0 - t;
    vec2 here = s * s * iTail + 2.0 * s * t * iBend + t * t * iHead;                 // a smooth curve through the three
    vec2 going = 2.0 * s * (iBend - iTail) + 2.0 * t * (iHead - iBend);
    going = length(going) > 0.0001 ? normalize(going) : vec2(1.0, 0.0);
    vec2 place = here + vec2(-going.y, going.x) * aAt.y * iWide * 0.5;
    gl_Position = vec4(place.x / uScreen.x * 2.0 - 1.0, 1.0 - place.y / uScreen.y * 2.0, iDepth, 1.0);
    vAt = aAt; vSeed = iSeed; vColour = iColour; vAlong = going; vRound = iRound;
    vLong = (length(iBend - iTail) + length(iHead - iBend)) / (iWide * 0.5);          // how long the mark is, in half-widths
  }`;
  const FRAGMENT = `#version 300 es
  precision highp float;
  in vec2 vAt; in float vLong, vSeed, vRound; in vec3 vColour; in vec2 vAlong;
  uniform float uBristles, uRelief, uRagged, uMix, uGaps, uTaper, uSquare, uGrain, uSoft, uRim, uShine, uSlab, uRidge, uAlpha, uWash, uVary, uLip, uCanvas, uWeave, uDrop;
  out vec4 colour;
  float chance(float n) { return fract(sin(n * 127.1 + vSeed * 311.7) * 43758.5453); }
  float mine(float n) { return fract(sin(vSeed * 91.7 + n * 13.3) * 24634.6345) - 0.5; }      // something this mark alone has, from -0.5 to 0.5
  float speck(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
  void main() {
    // TAPER: the mark may narrow toward its tail, as a pointed brush leaves it.
    // NO TWO MARKS ALIKE (uVary). Craig: "Can we add randomness to marks as well? So that the texture isn't uniform."
    // Each mark has its own number of bristles, its own thickness and raggedness, its own shade, an edge that wavers its
    // own way, and its own load of paint, which may run out toward the tail.
    float along = vAt.x * vLong;
    float bristles = max(1.0, floor(uBristles * (1.0 + mine(1.0) * 1.2 * uVary) + 0.5)), relief = uRelief * (1.0 + mine(2.0) * 1.3 * uVary), ragged = uRagged * (1.0 + mine(3.0) * 1.6 * uVary) * (1.0 - vRound);      // (a bubble is round: no ragged ends, no drop, no wavering edge)
    // A DROP (uDrop). Craig: "oil painting strokes are more like drops right? There's a specific effect." A loaded brush
    // leaves a mark like a drop: full and round at one end, where the paint is, and drawn out thinner behind it.
    float full = mix(1.0, 0.16 + 0.84 * pow(vAt.x, 0.6), uDrop * (1.0 - vRound)); relief *= mix(1.0, 0.4 + 1.0 * vAt.x, uDrop);
    float across = vAt.y / (full * mix(1.0, 0.12 + 0.88 * vAt.x, uTaper) * (1.0 - uVary * (1.0 - vRound) * (0.1 + 0.12 * sin(along * (1.6 + mine(4.0)) + vSeed * 40.0)))); if (abs(across) > 1.0) discard;
    float which = floor((across * 0.5 + 0.5) * bristles), within = fract((across * 0.5 + 0.5) * bristles);
    float a = chance(which), b = chance(which + 17.0), c = chance(which + 41.0);
    // THE SHAPE: round at both ends or cut square; and each bristle begins and leaves off at its own place.
    float round_ = (1.0 - sqrt(max(0.0, 1.0 - across * across))) * (1.0 - uSquare);
    float begin = round_ + a * ragged * 1.1, finish = vLong - round_ - b * ragged * 1.1;
    float inside = min(along - begin, finish - along);
    if (inside < 0.0) discard;
    // A DRY BRUSH: a bristle misses here and there along its way. THE TOOTH OF THE PAPER: the ground shows through in specks.
    float dry = uGaps + uVary * max(0.0, mine(5.0)) * (1.0 - vAt.x) * 0.9;      // (its load running out toward the tail)
    if (dry > 0.0 && chance(which * 3.0 + floor(along * 1.3) + 77.0) < dry * (0.35 + 0.65 * c)) discard;
    if (uGrain > 0.0 && speck(floor(gl_FragCoord.xy / 2.0)) < uGrain * 0.75) discard;
    // THE PAINT STANDS UP: a dome thickest along the middle, or a flat slab with a bevelled edge (a knife); ridged by
    // the bristles; and falling away at the two ends.
    float edge = 1.0 - abs(across), dome = sqrt(max(0.0, 1.0 - across * across));
    float slopeAcross = mix(-across / max(0.3, dome) * 0.55, -sign(across) * (1.0 - smoothstep(0.0, 0.22, edge)) * 1.4, uSlab) - sin(within * 6.2832) * (0.35 + 0.5 * c) * uRidge;
    float ends = mix(0.6, 0.3, uSlab);
    float slopeAlong = inside < ends ? (finish - along < along - begin ? -1.0 : 1.0) * (ends - inside) / ends : 0.0;
    // A LIP WHERE THE BRUSH LIFTS: the paint it was pushing is left standing in a small ridge just short of the head.
    float fromHead = finish - along, lip = exp(-pow((fromHead - 0.6) / 0.35, 2.0));
    slopeAlong += uLip * 3.2 * (fromHead - 0.6) * lip;
    // THE CANVAS UNDER IT: its weave shows through a little everywhere, and most where the paint is thin (at the edges).
    vec2 thread = gl_FragCoord.xy * uWeave;
    float thin = 0.35 + 0.65 * (1.0 - smoothstep(0.0, 0.5, min(edge, inside * 0.6)));
    float woven = (cos(thread.x) * sin(thread.y) * 0.55 + sin(thread.x) * cos(thread.y) * 0.83) * uCanvas * thin;
    // The light comes from the upper left. How much this bit of paint faces it:
    vec2 light = normalize(vec2(-0.55, -0.83)), side = vec2(-vAlong.y, vAlong.x);
    float lit = -(slopeAcross * dot(side, light) + slopeAlong * dot(vAlong, light)) + woven * 0.6;
    vec3 paint = vColour * (1.0 + (c - 0.5) * uMix * 0.7) * (1.0 + mine(6.0) * 0.3 * uVary);
    paint += (chance(which + 63.0) - 0.5) * uMix * 0.16 * vec3(1.0, 0.15, -1.0) * (0.25 + dot(vColour, vec3(0.3, 0.6, 0.1)));      // and a little warmer or cooler                         // a streak a little lighter or darker
    paint *= 1.0 + relief * 0.42 * clamp(lit, -1.2, 1.2);
    paint += uShine * relief * 0.16 * pow(clamp(lit, 0.0, 1.0), 3.0);             // a little shine where it faces the light most
    // A WASH: colour gathers at the edge of a wet mark; and its edge may be soft.
    float margin = min(edge, inside * 0.6);
    paint *= 1.0 - uRim * 0.45 * (1.0 - smoothstep(0.0, 0.35, margin));
    // A SMOOTH EDGE: how much of this speck of the screen the mark covers, so its edge is not cut in steps.
    float rim = min(edge, inside), cover = clamp(rim / max(0.0001, fwidth(rim)), 0.0, 1.0);
    float there = (uSoft > 0.0 ? smoothstep(0.0, uSoft, margin) : cover) * uAlpha;
    colour = uWash > 0.5 ? vec4(mix(vec3(1.0), paint, there), 1.0) : vec4(paint, there);      // (a wash darkens what is under it, as on paper)
  }`;
  const shader = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
  const program = gl.createProgram(); gl.attachShader(program, shader(gl.VERTEX_SHADER, VERTEX)); gl.attachShader(program, shader(gl.FRAGMENT_SHADER, FRAGMENT)); gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const strip = []; for (let n = 0; n <= SEGMENTS; n++) strip.push(n / SEGMENTS, -1, n / SEGMENTS, 1);
  const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  const stripBuffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, stripBuffer); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(strip), gl.STATIC_DRAW);
  const at = gl.getAttribLocation(program, 'aAt'); gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
  const marks = new Float32Array(CAP * PER), markBuffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, markBuffer); gl.bufferData(gl.ARRAY_BUFFER, marks.byteLength, gl.DYNAMIC_DRAW);
  let offset = 0; for (const [name, size] of [['iHead', 2], ['iBend', 2], ['iTail', 2], ['iWide', 1], ['iDepth', 1], ['iSeed', 1], ['iColour', 3], ['iRound', 1]]) { const loc = gl.getAttribLocation(program, name);
    if (loc >= 0) { gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, size, gl.FLOAT, false, PER * 4, offset * 4); gl.vertexAttribDivisor(loc, 1); } offset += size; }
  // (iHead 2, iBend 2, iTail 2, iWide 1, iDepth 1, iSeed 1, iColour 3, iRound 1: thirteen.)
  // THE GROUND: the page's colour, with the weave of a canvas in it, lit from the same side as the paint.
  const ground = gl.createProgram();
  gl.attachShader(ground, shader(gl.VERTEX_SHADER, `#version 300 es
  void main() { vec2 at = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0); gl_Position = vec4(at, 0.999, 1.0); }`));
  gl.attachShader(ground, shader(gl.FRAGMENT_SHADER, `#version 300 es
  precision highp float; uniform vec3 uPage; uniform float uCanvas, uWeave; out vec4 colour;
  void main() { vec2 thread = gl_FragCoord.xy * uWeave; float woven = cos(thread.x) * sin(thread.y) * 0.55 + sin(thread.x) * cos(thread.y) * 0.83;
    colour = vec4(uPage * (1.0 + uCanvas * 0.5 * woven) + uCanvas * 0.012 * woven, 1.0); }`));
  gl.linkProgram(ground); if (!gl.getProgramParameter(ground, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(ground));
  const G = name => gl.getUniformLocation(ground, name);
  const U = name => gl.getUniformLocation(program, name);
  const UNIFORMS = ['bristles', 'relief', 'ragged', 'mix', 'gaps', 'taper', 'square', 'grain', 'soft', 'rim', 'shine', 'slab', 'ridge', 'alpha', 'vary', 'lip', 'canvas', 'drop'].map(key => [U('u' + key[0].toUpperCase() + key.slice(1)), key]);
  gl.depthFunc(gl.LEQUAL);

  // ---------------------------------------------------------------- the picture
  // WHAT A LOOK IS MADE OF. The knobs turn some of these; a look sets all of them.
  //   lies   how a mark at rest lies: 'own' (each its own way), 'level' (all one way), 'hatch' (two ways, crossed)
  //   most   the longest a moving mark is drawn, in its own widths
  //   paint  'solid' (covers, nearest on top), 'wash' (see-through, darkening what is under it), 'light' (adds up, like light)
  //   page   the ground it is painted on
  const PLAIN = { size: 2, amount: 1.2, bristles: 6, relief: 1, ragged: 0.6, mix: 0.5, long: 1.8, gaps: 0, taper: 0, grain: 0, square: 0, soft: 0, rim: 0, shine: 1, slab: 0, ridge: 1, alpha: 1, vary: 0.6, curve: 0.45, lip: 0.6, canvas: 0.5, form: 0.8, drop: 0.7, sized: 1, oil: 1, loose: 0.008,
    lies: 'own', most: 5, paint: 'solid', page: [11, 12, 15] };
  const look = { ...PLAIN };
  // HOW MUCH OIL (look.oil, 0 to 1). Craig, 21 November: "an oil painting feel without it looking like an oil painting. It
  // should just have like a touch of that ... It's actually a digital product ... the digital version of what we have,
  // mixed with this slightly oil painting quality." At 0 a mark is clean: one flat colour, a smooth edge, no bristles, no
  // thickness, no canvas. At 1 it is all the look says. Between, every quality of the paint itself is that much there.
  // What is NOT turned down with it is how the picture is painted: brushes that fit their room, strokes along the form,
  // large under small, the curve of a stroke. Those are drawing, not paint.
  const CLEAN = { relief: 0, ridge: 0, ragged: 0, mix: 0, canvas: 0, lip: 0, drop: 0, vary: 0.12, gaps: 0, grain: 0, shine: 0 };
  const worn = key => key in CLEAN ? CLEAN[key] + (look[key] - CLEAN[key]) * look.oil : look[key];
  const { X, Y, Z, VX, VY, VZ, AX, AY, AZ, KIND, SHOWN, FAINT, SEEN, WAS, TURN, RUNS, ROAM, WELL } = game.particles;
  // Two places that follow behind each particle, in the scene: what a moving mark is drawn along. One that moves on its
  // own is followed from well back, so its mark shows the bend it is on; one only carried by its shape is followed closely,
  // so it stays a touch of the brush. (The same rule as the other pages' drawing.)
  const ASKED = new Array(CAP).fill(null), ASKEDFOR = new Int32Array(CAP).fill(-2); let heldWas = null;      // the brush each particle was last given, and for which point
  const F1 = new Float32Array(CAP * 3), F2 = new Float32Array(CAP * 3), SEENBEFORE = new Uint8Array(CAP);
  let wide = 0, tall = 0, dpr = 1, dark = 1;
  const fit = () => { dpr = Math.min(2, window.devicePixelRatio || 1); wide = canvas.clientWidth; tall = canvas.clientHeight; canvas.width = Math.round(wide * dpr); canvas.height = Math.round(tall * dpr); gl.viewport(0, 0, canvas.width, canvas.height); };
  function draw() {
    const scale = fill * Math.min(wide / 2.4, tall / 1.8) * dpr, mx = canvas.width / 2, my = canvas.height * 0.47, CAMERA = 4.2;
    const base = 2.4 * 1.1 * dpr * look.size, darkFrom = -0.7 * apart, darkOver = 2.2 * apart;
    const page = look.page.map(v => v / 255), WHITE = [1, 1, 1], BLACK = [0, 0, 0], vary = worn('vary');
    const held = game.held; if (held.spotOf !== heldWas) { heldWas = held.spotOf; ASKEDFOR.fill(-2); }      // a new scene: every point is another
    let n = 0;
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) { SEENBEFORE[p] = 0; continue; }
      const q = p * 3, lag = RUNS[p] ? 0.06 : 0.5;
      if (SEENBEFORE[p]) { for (let c = 0; c < 3; c++) { const now = c === 0 ? X[p] : c === 1 ? Y[p] : Z[p]; F1[q + c] += (now - F1[q + c]) * lag; F2[q + c] += (F1[q + c] - F2[q + c]) * lag; } }
      else { F1[q] = F2[q] = X[p]; F1[q + 1] = F2[q + 1] = Y[p]; F1[q + 2] = F2[q + 2] = Z[p]; SEENBEFORE[p] = 1; }
      const z = Z[p], sunk = 1 - dark * Math.max(0, Math.min(1, (z - darkFrom) / darkOver)), seen = SHOWN[p] * FAINT[p] * SEEN[p] * 0.95 * sunk;
      if (seen < 0.03) continue;
      const f = CAMERA / (CAMERA + z), x = mx + X[p] * f * scale, y = my + Y[p] * f * scale;
      const f1 = CAMERA / (CAMERA + F1[q + 2]), f2 = CAMERA / (CAMERA + F2[q + 2]);
      let bx = mx + F1[q] * f1 * scale, by = my + F1[q + 1] * f1 * scale, tx = mx + F2[q] * f2 * scale, ty = my + F2[q + 1] * f2 * scale;
      // A FADING MARK GROWS SMALL as well as nearer the ground's colour, so one that is nearly gone is a speck and never a dark
      // slab lying over brighter paint. (Seen first in the palette-knife look.)
      const here = Math.min(1, SHOWN[p] * FAINT[p] * SEEN[p] * 1.25);
      // THE BRUSH THE PAINTING ASKS FOR HERE. The game says which point of which shape this particle holds, and the shape is
      // asked for that point's brush: the way the stroke lies, the room across it and along it, how it bends.
      //   A mark is as wide as fits across and as long as fits along, within what the look allows; so plain paint gets large
      //   brushes and detail small ones, and the small are laid over the large.
      // (The shape is asked once for each point a particle takes, not at every picture: asking 48,000 times a picture cost 7 ms.)
      const point = WELL[p]; if (ASKEDFOR[p] !== point) { ASKEDFOR[p] = point; const shape = point >= 0 ? held.shapes[held.shapeOf[point]] : null; ASKED[p] = shape && shape.brush ? shape.brush(held.spotOf[point]) : null; }
      const asked = ASKED[p];
      const own = (p * 2654435761) >>> 0, sized = asked ? look.sized : 0, lies = asked ? asked.way : NaN, inPixels = scale * f;
      const byChance = base * [0.72, 1, 1.38][own % 3], fitted = asked ? Math.max(base * 0.5, Math.min(base * 2.3, 2 * asked.across * inPixels)) : byChance;
      const width = (byChance * (1 - sized) + fitted * sized) * (0.35 + 0.65 * here) * (1 + (((own >>> 12) % 256) / 255 - 0.5) * 0.7 * vary);
      const restByChance = width * look.long * (0.75 + 0.5 * ((own >>> 8) % 256) / 255), restFitted = asked ? Math.max(width, Math.min(width * look.long * 2.4, 2 * asked.along * inPixels)) : restByChance;
      const rest = (restByChance * (1 - sized) + restFitted * sized) * (1 + (((own >>> 3) % 256) / 255 - 0.5) * 0.8 * vary);
      const turns = asked ? Math.max(-1.3, Math.min(1.3, asked.bend * rest / inPixels)) : 0, brush = fitted / base;      // how much the way turns over this mark's own length
      // THREE RULES FOR THE SHAPE OF A MARK. Craig, 21 November: "if dots move in space, they should be like bubbles, almost.
      // If they move on a path, they should move like strokes. If they are static, then they may have some length to them,
      // like a brush stroke." And of what was there: "I see a bunch of hovering dots ... and they still look like beans."
      //   ON A PATH (an arrow, a journey): a stroke along the path, however slowly it goes; longer the faster.
      //   LOOSE IN SPACE (free, or roaming about its place): a bubble. Round, with no length and no lie.
      //   AT REST in its place (or only carried by its shape): a brush mark, with length, lying along the form.
      // The game says which: RUNS (on a path) and ROAM (how fast it moves about its own place).
      const gone = Math.hypot(x - tx, y - ty), bubble = RUNS[p] ? 0 : Math.max(0, Math.min(1, (ROAM[p] - look.loose) / look.loose));
      let round = bubble;
      // ON A PATH, the mark is the very arc the particle is travelling: worked out from its velocity and the pull on it, for as
      // far back as the mark is long (see "A STROKE IS THE VERY ARC ITS PARTICLE IS TRAVELLING" in draw.js, where this was
      // first made). Never so far back that the pull would have turned it round; and never shorter than a mark at rest.
      const speed = RUNS[p] ? Math.hypot(VX[p], VY[p], VZ[p]) : 0, far = speed * inPixels;      // how fast, in the scene and on the screen
      if (RUNS[p] && far * 0.5 > rest * 0.5) {
        const pull = Math.hypot(AX[p], AY[p], AZ[p]), long = Math.max(rest, Math.min(far * 0.5, width * look.most));
        const t = Math.min(0.5, long / far, pull > 1e-6 ? 0.8 * speed / pull : 0.5), h = t / 2, tt = t * t / 2, hh = h * h / 2;
        const ex = X[p] - VX[p] * t + AX[p] * tt, ey = Y[p] - VY[p] * t + AY[p] * tt, ez = Z[p] - VZ[p] * t + AZ[p] * tt, fe = CAMERA / (CAMERA + ez);
        const cx = 2 * (X[p] - VX[p] * h + AX[p] * hh) - (X[p] + ex) / 2, cy = 2 * (Y[p] - VY[p] * h + AY[p] * hh) - (Y[p] + ey) / 2;
        tx = mx + ex * fe * scale; ty = my + ey * fe * scale; bx = mx + cx * f * scale; by = my + cy * f * scale;
        const drawn = Math.hypot(x - tx, y - ty); if (drawn < rest && drawn > 1e-3) { const k = rest / drawn; tx = x + (tx - x) * k; ty = y + (ty - y) * k; bx = x + (bx - x) * k; by = y + (by - y) * k; }
      } else {      // at rest, or loose: a touch of the brush, lying its own way or as the look says; the looser, the rounder
        // ALONG THE FORM: the painting says which way the brush went under each dot, and a mark at rest lies that way, a
        // little off it by its own amount. Where the painting says nothing (flat paint), the mark lies its own way.
        const wild = ((own >>> 16) % 256) / 255 * Math.PI, form = look.form > 0 && lies === lies ? lies + (wild / Math.PI - 0.5) * 2.2 * (1 - look.form) : wild;
        const turn = look.lies === 'level' ? 0 : look.lies === 'hatch' ? ((own >>> 16) % 2 ? 0.785 : 2.356) + (((own >>> 20) % 64) / 64 - 0.5) * 0.25 : form, long_ = rest + (width - rest) * bubble, cx = Math.cos(turn) * long_, cy = Math.sin(turn) * long_;
        // AT REST IT STILL HAS A CURVE, if it has any length. Craig: "strokes at rest should always have a curve if there's
        // length, just like an oil painting might." A hand does not draw a ruled line: each bows to one side, by its own amount.
        const chance = look.curve * Math.min(1, Math.max(0, look.long - 1)) * (0.35 + 0.65 * ((own >>> 22) % 256) / 255) * ((own >>> 30) % 2 ? 1 : -1);
        const bow = (sized && turns ? -turns / 4 * look.curve * 2.2 * sized + chance * 0.3 : chance) * (1 - bubble);      // (it bends as the picture's lines do there, if they do; else by chance)
        tx = x - cx; ty = y - cy; bx = x - cx * 0.5 - cy * bow; by = y - cy * 0.5 + cx * bow;
      }
      const k = COLOUR[KIND[p]], ground = look.paint === 'wash' ? WHITE : look.paint === 'light' ? BLACK : page; let r = k[0], g = k[1], b = k[2];
      if (TURN[p] > 0) { const w = COLOUR[WAS[p]], v = TURN[p], u = v * v * (3 - 2 * v); r += (w[0] - r) * u; g += (w[1] - g) * u; b += (w[2] - b) * u; }      // on its way from one colour to another
      const o = n * PER; marks[o] = x; marks[o + 1] = y; marks[o + 2] = bx; marks[o + 3] = by; marks[o + 4] = tx; marks[o + 5] = ty; marks[o + 6] = width;
      marks[o + 7] = Math.max(-0.99, Math.min(0.99, (z + 3) / 7 * 2 - 1 + ((own >>> 4) % 97) * 0.00002 + (brush - 1) * 0.003 * sized));      // (and a large brush's mark lies under a small one's)      // how far back, for what covers what
      marks[o + 8] = (own % 1000) / 1000; marks[o + 12] = round;
      marks[o + 9] = ground[0] + (r - ground[0]) * seen; marks[o + 10] = ground[1] + (g - ground[1]) * seen; marks[o + 11] = ground[2] + (b - ground[2]) * seen;      // faded is nearer the page's colour, not see-through
      n++;
    }
    gl.clearColor(page[0], page[1], page[2], 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.disable(gl.BLEND); gl.disable(gl.SAMPLE_ALPHA_TO_COVERAGE); gl.disable(gl.DEPTH_TEST); gl.useProgram(ground); gl.uniform3f(G('uPage'), page[0], page[1], page[2]); gl.uniform1f(G('uCanvas'), worn('canvas')); gl.uniform1f(G('uWeave'), Math.PI / (2.6 * dpr)); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.useProgram(program);
    if (look.paint === 'solid') { gl.enable(gl.DEPTH_TEST); gl.disable(gl.BLEND); gl.enable(gl.SAMPLE_ALPHA_TO_COVERAGE); }
    else { gl.disable(gl.DEPTH_TEST); gl.disable(gl.SAMPLE_ALPHA_TO_COVERAGE); gl.enable(gl.BLEND); if (look.paint === 'wash') gl.blendFunc(gl.DST_COLOR, gl.ZERO); else gl.blendFunc(gl.SRC_ALPHA, gl.ONE); }
    gl.bindBuffer(gl.ARRAY_BUFFER, markBuffer); gl.bufferSubData(gl.ARRAY_BUFFER, 0, marks, 0, n * PER);
    gl.uniform2f(U('uScreen'), canvas.width, canvas.height); for (const [name, key] of UNIFORMS) gl.uniform1f(name, worn(key)); gl.uniform1f(U('uWeave'), Math.PI / (2.6 * dpr)); gl.uniform1f(U('uWash'), look.paint === 'wash' ? 1 : 0);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, (SEGMENTS + 1) * 2, n);
    return n;
  }

  return { draw, fit, look, PLAIN, CLEAN, get dark() { return dark; }, set dark(v) { dark = v; } };
}
if (typeof module !== 'undefined') module.exports = createPaint;

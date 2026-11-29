/* ============================================================
   WHOEVER PAINTS

   The layers hand over dots and say nothing of how they are drawn (docs/particle-named-dots.md, 3). This draws what
   the strokes hand over (strokes.js): for each dot one ribbon along the way it came, in its colour, as much seen as
   it says. No layer asks anything of it. It owns the canvas, and so the graphics card behind it: so it is the
   painter that offers a show strokes worked out on that card (card-strokes.js).

   HOW A STROKE LOOKS IS DECIDED HERE, and nowhere else: how wide it is (LOOK, below), and in the two programs for
   the graphics card, that it is round at both ends, its edge faded across one screen-dot, and a little fainter
   when it is drawn out.

   AND HOW DEPTH IS SEEN. Every dot says how far back it is. Craig: "It should get darker as I go further back into
   layers." The painter may be told two numbers (DEPTH, below), each nothing until it is turned: how much darker a
   dot is with distance, and how much smaller. (Which dot is painted over which is not here: that is the order the
   dots come in, which their scene settles: scene.js.)

   THE CANVAS IS THE PAINTER'S ALONE. It sets the graphics card up once, when it is made, and every painting after
   trusts that nothing else has drawn on that canvas.
   ============================================================ */
import { PAGE, EYE } from './page.js';
import { sizedTo } from './canvas.js';
// (how many across a sheet of dots is; and how many across the grid of ways: the painter's own
// grid of ways, from the processor, is as many across as the card's)
import { ACROSS, fine } from './sheets.js';
import { WAYS_ACROSS } from './card-strokes.js';
import { createCard } from './card.js';
import { toldOver, turnedBy, notLessThanNone } from './told.js';

// HOW WIDE A STROKE IS: one unit of the page is so many strokes across; and never under so many of
// the canvas's own units.
const LOOK = { across: 130, least: 2 };
// WHAT IS TOO FAINT TO PAINT: a dot seen no more than this, and paint no stronger than this at a
// screen-dot, is not painted at all.
const FAINTEST = 0.004;
// (what the fade of a round's edge adds to its area, over pi: taken off its radius, squared)
const EDGE = 1 / 12;
// HOW DEPTH IS SEEN, as the painter may be told it. EVERY DOT BY ITSELF, at every moment: a dot
// that goes back into the page grows darker as it goes, whatever carries it there (a spin, a
// turn, a change from one state to another). Craig: "darken dots as they move through Z plane."
//   darker    how far a dot sinks into the dark of the page with distance, from 0 (not at all:
//             what is settled) to 1: at 1, the farthest is not seen at all
//   smaller   how much smaller a dot is with distance, from 0 to 1: at 1, the farthest is four
//             fifths as big
//   darkFrom  WHERE "FAR" BEGINS: a dot is at full strength up to so far back (in the page's own
//             measure: the page is 2.4 wide, and less than none is toward us)
//   darkOver  and it is at its darkest so much farther back than that: more than none
// (The two last are the older engine's numbers when nobody says, as Craig judged them there:
// ledger 4.2.)
const DEPTH = { darker: 0, smaller: 0, darkFrom: -1.1, darkOver: 3.5 };
// HOW BIG "FAR" IS. A dot is at its full size up to "full" times the eye's distance over what it
// is from the eye, and never under "least" of it. (How far off the eye is, is the page's:
// page.js.)
const FAR = { full: 1.3, least: 0.8 };
// WHERE EACH CORNER OF A RIBBON IS. A ribbon has two corners at each of its places, and two more
// at each end for its round ends: the graphics card counts them off, and this says where each is.
// (It is said in two parts. HOW A RIBBON LOOKS is one, written once. WHAT IT IS GIVEN is the
// other, and there are two of those: numbers from the processor, and sheets on the card.)
const GIVEN = `#version 300 es
  precision highp float;
  precision highp int;
  uniform int places;
  uniform vec2 half_;
  uniform float unit, wide, darker, smaller, darkFrom, darkOver;
  out vec4 colour;
  out vec3 place;
  out float radius;`;
// GIVEN BY THE PROCESSOR: one number for each dot of each thing it wears, and its way as a grid
// of fine numbers.
const FROM_ROWS = `
  in float r, g, b, size, seen, here, howLong, deep;
  uniform sampler2D ways;
  void given() {}
  /* one place of this dot's way (asked for one before the first, or after the last, it is that one) */
  vec2 placeAt(int k) {
    int at = gl_InstanceID * places + clamp(k, 0, places - 1);
    ivec2 cell = ivec2(at % ${WAYS_ACROSS}, at / ${WAYS_ACROSS});
    return texelFetch(ways, cell, 0).xy * vec2(1.0, -1.0) * unit;
  }`;
// GIVEN BY THE CARD: the sheets the strokes' pass filled (card-strokes.js), read where they are.
const FROM_SHEETS = `
  uniform highp usampler2D ways, longs, look, sight, stands;
  float r, g, b, size, seen, here, howLong, deep;
  vec4 rowOf(highp usampler2D grid) {
    ivec2 cell = ivec2(gl_InstanceID % ${ACROSS}, gl_InstanceID / ${ACROSS});
    return uintBitsToFloat(texelFetch(grid, cell, 0));
  }
  void given() {
    vec4 its = rowOf(look), seenAs = rowOf(sight);
    r = its.x;
    g = its.y;
    b = its.z;
    size = its.w;
    seen = seenAs.x;
    here = seenAs.y;
    howLong = rowOf(longs).x;
    deep = rowOf(stands).z;
  }
  vec2 placeAt(int k) {
    int at = gl_InstanceID * places + clamp(k, 0, places - 1);
    ivec2 cell = ivec2(at % ${WAYS_ACROSS}, at / ${WAYS_ACROSS});
    vec2 its = uintBitsToFloat(texelFetch(ways, cell, 0)).xy;
    return its * vec2(1.0, -1.0) * unit;
  }`;
const RIBBON = `
  void main() {
    given();
    /* which place this corner is at (one less than the first: the round end behind it; one more
       than the last: the one ahead), and which side of the way */
    int column = gl_VertexID / 2 - 1;
    float side = gl_VertexID % 2 == 0 ? -1.0 : 1.0;
    int k = clamp(column, 0, places - 1);
    float cap = column < 0 ? -1.0 : column >= places ? 1.0 : 0.0;

    /* the place, and the way the ribbon is going there: from the place before it to the one after */
    vec2 P = placeAt(k);
    vec2 T = placeAt(k + 1) - placeAt(k - 1);
    vec2 whole = placeAt(places - 1) - placeAt(0);
    vec2 u = length(T) > 0.01 ? normalize(T) : length(whole) > 0.01 ? normalize(whole) : vec2(1.0, 0.0);
    vec2 n = vec2(-u.y, u.x);

    /* how depth is seen (DEPTH, FAR): how much of it is left by distance, and how big it is */
    float sunk = 1.0 - darker * clamp((deep - darkFrom) / darkOver, 0.0, 1.0);
    float off = ${fine(EYE)} + max(0.0, deep);
    float by = clamp(${fine(FAR.full * EYE)} / off, ${fine(FAR.least)}, 1.0);
    float sized = size * mix(1.0, by, smaller);

    float len = howLong * unit;
    radius = seen * here > ${fine(FAINTEST)} ? max(0.75, wide * sized * 0.5) : 0.0;
    /* (what is drawn on reaches half a screen-dot past its edge: the edge is faded across one
       screen-dot, half of it either side. See PAINT.) */
    float reach = radius > 0.0 ? radius + 0.5 : 0.0;
    float along = len * float(k) / float(places - 1) + cap * reach;
    float across = side * reach;
    gl_Position = vec4((P + u * cap * reach + n * across) / half_, 0.0, 1.0);
    place = vec3(along, across, len);

    /* a drawn-out stroke is a little fainter, not thinner */
    float fainter = mix(1.0, 0.6, clamp(len / (radius * 16.0 + 0.001), 0.0, 1.0));
    colour = vec4(r / 255.0, g / 255.0, b / 255.0, clamp(seen * here, 0.0, 1.0) * fainter * sunk);
  }`;
// WHAT IS PAINTED AT EACH PLACE IN IT: its colour, out to its edge, and round at both ends.
// THE EDGE IS FADED ACROSS ONE SCREEN-DOT, AND NO MORE: half of it outside, half inside, so that
// it is not jagged and the paint is no less for it. ALL THE LIGHT A DOT GIVES IS ITS AREA, at
// every size: so the fade is centred a hair inside the edge (a round's fade, summed, is its area
// and a twelfth more: "EDGE" takes that off). Craig, of a boat shown small: "why is it dim to
// begin with? Why is there opacity?" (The edge was faded over more than a screen-dot, inside
// the dot, whatever its size: a dot one screen-dot in radius gave a quarter of its light, and
// one that lay between the screen's dots gave none.)
const PAINT = `#version 300 es
  precision mediump float;
  in vec4 colour;
  in vec3 place;
  in float radius;
  out vec4 paint_;

  void main() {
    float dx = place.x - clamp(place.x, 0.0, place.z);
    float far = length(vec2(dx, place.y));
    float edge = sqrt(max(radius * radius - ${fine(EDGE)}, 0.0));
    float a = colour.a * clamp(edge + 0.5 - far, 0.0, 1.0);
    if (a <= ${fine(FAINTEST)}) discard;
    paint_ = vec4(colour.rgb, a);
  }`;
// THE PAINTER OF STROKES. It owns its canvas, and so the graphics card behind it. It gives:
//   paint(s)        "s" is what the strokes answer with: the dots as they are, and for each THE WAY
//                   IT CAME, as places along it, and how long that way is. It may be rows of
//                   numbers the processor worked out (strokes.js), or sheets on this painter's
//                   card (card-strokes.js): the picture is the same
//   set(name, to),  how depth is seen (DEPTH), turned by name; and as it is now. It may be told the
//   settings        same when it is made
//   strokes(told)   a maker of strokes that are worked out on this painter's card: for a show to
//                   be told (show.js, "strokes")
//   card            the card itself, for whoever checks it
// A STROKE IS ONE RIBBON ALONG THE WAY ITS DOT CAME: from where it was, through every place it is
// given, to where it is. Round at both ends, and as wide all along. Craig: "they're a
// little bit stiff and so they need to curve to their path." (One ribbon, not pieces end to end:
// pieces would lie over each other at each join, and paint that is partly seen would show darker
// there.) A drawn-out stroke is a little fainter, not thinner. A dot at rest is a round dot.
function strokePainter(canvas, told = {}) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false }),
    how = toldOver(DEPTH, told, 'A painter'),
    asDepth = (to, name) => {
      // (where far begins is any number; how far it goes on is more than none; the rest are
      // shares, not less than none)
      if (name !== 'darkFrom' && name !== 'darkOver')
        return notLessThanNone(to, 'A painter is told how much ' + name + ' with depth');
      if (!(Number.isFinite(to) && (name === 'darkFrom' || to > 0)))
        throw new Error('A painter is told ' + name + ' as a number: where far is');
      return to;
    },
    looked = Object.keys(how).map(name => asDepth(how[name], name)),
    // (each dot's own numbers, and the row of the dots each is: how far back it is, is "z")
    PAINTED = ['r', 'g', 'b', 'size', 'seen', 'here', 'howLong', 'deep'],
    rowOf = { howLong: s => s.long, deep: s => s.now.z },
    make = (type, text) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, text);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
  // A ribbon's program, for one of the two things it may be given; with where each thing it is
  // told goes.
  const ribbonOf = (given, names) => {
    const program = gl.createProgram();
    gl.attachShader(program, make(gl.VERTEX_SHADER, GIVEN + given + RIBBON));
    gl.attachShader(program, make(gl.FRAGMENT_SHADER, PAINT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(program));
    const told = Object.fromEntries(
      ['half_', 'unit', 'wide', 'places', ...Object.keys(DEPTH), ...names].map(name => [
        name,
        gl.getUniformLocation(program, name)
      ])
    );
    return { program, told };
  };
  // What is the same whichever it is given: the canvas at its size, the ground, how wide a stroke
  // is, and how paint lies over paint. It is set at every painting: the card's passes use the
  // same graphics card, and leave it otherwise.
  function begun({ program, told }, places) {
    const { w, h, unit } = sizedTo(canvas);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.clearColor(PAGE.colour[0] / 255, PAGE.colour[1] / 255, PAGE.colour[2] / 255, 1);
    gl.useProgram(program);
    gl.uniform2f(told.half_, w / 2, h / 2);
    gl.uniform1f(told.unit, unit);
    gl.uniform1f(told.wide, Math.max(LOOK.least, unit / LOOK.across));
    gl.uniform1i(told.places, places);
    for (const name in DEPTH) gl.uniform1f(told[name], how[name]);
  }
  const ribbons = (places, n) => {
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 2 * (places + 2), n);
    gl.bindVertexArray(null);
  };

  // ---------------------------------------------------------------
  // GIVEN ROWS OF NUMBERS, from the processor.
  const rows = ribbonOf(FROM_ROWS, ['ways']),
    // (one number for each dot, of each of these: its colour, how big, how seen, how much of it
    // is here, and how long its way is)
    given = gl.createVertexArray(),
    // (the grid of ways: two numbers at each place, across and down)
    waysGrid = gl.createTexture();
  gl.bindVertexArray(given);
  const rowsOf = Object.fromEntries(
    PAINTED.map(name => {
      const at = gl.getAttribLocation(rows.program, name),
        buffer = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 1, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(at, 1);
      return [name, buffer];
    })
  );
  gl.bindVertexArray(null);
  gl.bindTexture(gl.TEXTURE_2D, waysGrid);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  let rowsOfGrid = 0,
    filled = null;
  function fromRows(s) {
    const d = s.now,
      n = s.n,
      places = s.places,
      numbers = n * places * 2,
      down = Math.max(1, Math.ceil((n * places) / WAYS_ACROSS));
    begun(rows, places);
    for (const name of PAINTED) {
      gl.bindBuffer(gl.ARRAY_BUFFER, rowsOf[name]);
      gl.bufferData(
        gl.ARRAY_BUFFER,
        (rowOf[name] ? rowOf[name](s) : d[name]).subarray(0, n),
        gl.DYNAMIC_DRAW
      );
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, waysGrid);
    gl.uniform1i(rows.told.ways, 0);
    // (the grid is as many rows as the ways need; what is past the last way is not read)
    if (down !== rowsOfGrid) {
      rowsOfGrid = down;
      filled = new Float32Array(WAYS_ACROSS * down * 2);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG32F, WAYS_ACROSS, down, 0, gl.RG, gl.FLOAT, null);
    }
    filled.set(s.path.subarray(0, numbers));
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, WAYS_ACROSS, down, gl.RG, gl.FLOAT, filled);
    gl.bindVertexArray(given);
    ribbons(places, n);
  }

  // ---------------------------------------------------------------
  // GIVEN SHEETS, on this painter's card: drawn from where they are. Nothing is brought back to
  // the processor. (The card is made when it is first wanted.)
  let card = null,
    sheets = null,
    corners = null;
  const cardOf = () => {
    if (!card) {
      card = createCard(gl);
      sheets = ribbonOf(FROM_SHEETS, ['ways', 'longs', 'look', 'sight', 'stands']);
      // (a ribbon's corners are counted off by the card: it is given no numbers of its own)
      corners = gl.createVertexArray();
    }
    return card;
  };
  function fromSheets(s) {
    if (s.ways.across !== WAYS_ACROSS)
      throw new Error('The ways are not as many across as a ribbon reads');
    begun(sheets, s.places);
    [
      ['ways', s.ways.grid],
      ['longs', s.long.grid],
      ['look', s.now.grids[1]],
      ['sight', s.now.grids[2]],
      ['stands', s.now.grids[0]]
    ].forEach(([name, grid], k) => {
      gl.activeTexture(gl.TEXTURE0 + k);
      gl.bindTexture(gl.TEXTURE_2D, grid);
      gl.uniform1i(sheets.told[name], k);
    });
    gl.bindVertexArray(corners);
    ribbons(s.places, s.n);
  }

  return {
    // (what it is given says which it is: ways on the card, or a path of numbers)
    paint: s => (s.ways ? fromSheets(s) : fromRows(s)),
    strokes: told => cardOf().strokes(told),
    // HOW DEPTH IS SEEN MAY BE TURNED WHILE IT PLAYS, by name: heard at the next painting.
    set: turnedBy(
      'A painter',
      Object.fromEntries(Object.keys(DEPTH).map(name => [name, to => (how[name] = asDepth(to, name))]))
    ),
    get settings() {
      return { ...how };
    },
    get card() {
      return cardOf();
    }
  };
}

export { strokePainter };

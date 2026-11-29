/* ============================================================
   SHEETS: grids of numbers on the graphics card, and sums that fill them

   What every layer's pass on the card is made with (card.js; its shape is docs/particle-shape.md). Nothing
   here knows of a scene, a change or a stroke.

   A SHEET says of each dot what a thing that holds dots says (dots.js): where it is, which dot it is, its look. It
   is three grids of whole numbers, one cell for each row. A fine number is kept as its own bits: every card of this
   kind can write whole numbers into a grid, so nothing here rests on a feature a device may lack.

       place    across, down, deep, which dot (-1: the row holds none)
       look     red, green, blue, how big
       sight    how much seen, how much of it is here, its brush, how long it has been

   A SUM is a small program for the card: it is run once for each dot, and each writes one cell.

   WHAT IS MADE ON THE CARD IS GIVEN BACK BY WHOEVER MADE IT ("letGo"): the card does not know when a thing is
   over. And a pass relies on nothing left from before: at each asking it says which grids it reads.
   ============================================================ */

// How many cells across a sheet is.
const ACROSS = 256;
// (which of the card's places for a grid is kept for making one: no pass reads from it)
const MAKING = 15;
// A number as the graphics card reads a fine one: always with its point.
const fine = n => (Number.isInteger(n) ? n + '.0' : String(n));
// How every sum begins.
const HEAD = `#version 300 es
  precision highp float;
  precision highp int;
  const float TAU = 6.283185307179586;
  /* WHICH DOT A POINT IS, AND WHICH PLACE OF THAT DOT'S WAY (for a sum that says "ofWay": at how
     many places each dot is asked). Asked only where each dot is now, a sum is drawn as so
     many points; asked for ways, as so many dots, each a point for every place ("asked"). */
  #define DOT (ofWay > 1 ? gl_InstanceID : gl_VertexID)
  #define PLACE (ofWay > 1 ? gl_VertexID : 0)`;

// A DOT'S REACH, said once for every sum that is asked for ways (a scene's, a change's). HOW LONG
// BEFORE NOW A PLACE OF A DOT'S WAY IS, in ticks: the last place is now, the first the dot's whole
// reach ago, the rest evenly between. A dot's reach is the least of its brush, how long it has
// been, and a whole stroke (docs/particle-two-clocks.md, 13.3). "row": the row this dot is
// written at, of whoever asks.
//   ofWay    at how many places of its way each dot is asked (1: only where it is now)
//   tail     how long a stroke is at the most, in ticks
//   reaches  what whoever asks says now of each dot's sight: its third and fourth numbers are the
//            dot's brush and how long it has been, in ticks
//   asks     which row of that each row written is, where it is not the same row ("mapped"). A
//            row that is nobody's (-1) has no reach
const REACH = `
  uniform int ofWay;
  uniform float tail;
  uniform highp usampler2D reaches;
  uniform sampler2D asks;
  uniform bool mapped;
  float ticksAgo(int row) {
    if (ofWay < 2) return 0.0;
    if (mapped) row = int(texelFetch(asks, ivec2(row % ${ACROSS}, row / ${ACROSS}), 0).r);
    if (row < 0) return 0.0;
    vec4 said = uintBitsToFloat(texelFetch(reaches, ivec2(row % ${ACROSS}, row / ${ACROSS}), 0));
    return min(min(said.z, said.w), tail) * (1.0 - float(PLACE) / float(ofWay - 1));
  }`;
// One number worked out for each dot, written into its cell.
const ONE = `${HEAD}
  flat in uvec4 cell_;
  out uvec4 cell;
  void main() { cell = cell_; }`;
// What each dot worked out is written into its cell, as it is.
const WRITTEN = `${HEAD}
  flat in uvec4 place_, look_, sight_;
  layout(location = 0) out uvec4 place;
  layout(location = 1) out uvec4 look;
  layout(location = 2) out uvec4 sight;
  void main() {
    place = place_;
    look = look_;
    sight = sight_;
  }`;
const NO_DOT = new Uint32Array(new Float32Array([0, 0, 0, -1]).buffer),
  NOTHING = new Uint32Array(4);

// WHAT A PASS IS MADE WITH, on one card. "gl": a canvas's WebGL2.
function sheetsOn(gl) {
  // HOW BIG A GRID THIS CARD CAN HOLD. One asked for that is bigger is refused, said plainly:
  // it would otherwise be made smaller, or not at all, and say nothing.
  const MOST = gl.getParameter(gl.MAX_TEXTURE_SIZE),
    fits = (across, down, what) => {
      if (across > MOST || down > MOST)
        throw new Error(
          'This graphics card cannot hold ' + what + ': ' + across + ' by ' + down + ', over ' + MOST
        );
      return down;
    };
  // EVERYTHING MADE ON THE CARD IS WRITTEN DOWN, with how it is given back. So there is one way
  // of giving back ("letGo"), whatever the thing is; and the whole card can be given back
  // ("ended"), by whoever is done with it.
  const mine = new Map(),
    beingMade = [],
    kept = (one, back) => {
      mine.set(one, back);
      if (beingMade.length) beingMade[beingMade.length - 1].add(one);
      return one;
    },
    back = one => {
      if (!mine.has(one)) return;
      gl[mine.get(one)](one);
      mine.delete(one);
    };
  // A THING IS MADE WHOLE, OR NOT AT ALL: if making it is refused part way, what was made for it
  // by then is given back, and the refusal goes on to whoever asked. (What another thing made
  // meanwhile, and finished, is that thing's own, and stays.)
  function orNothing(make) {
    const made = new Set();
    beingMade.push(made);
    try {
      return make();
    } catch (refused) {
      made.forEach(back);
      throw refused;
    } finally {
      beingMade.pop();
    }
  }
  // A GRID IS MADE ON A PLACE OF ITS OWN. A pass says which grids it reads at each asking
  // ("reading"), and relies on nothing left from before; so making a grid, at any time, changes
  // nothing a pass reads.
  const making = (kind = gl.TEXTURE_2D) => {
    const grid = kept(gl.createTexture(), 'deleteTexture');
    gl.activeTexture(gl.TEXTURE0 + MAKING);
    gl.bindTexture(kind, grid);
    gl.texParameteri(kind, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(kind, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    return grid;
  };
  const sumOf = (corners, written = WRITTEN) => {
    const make = (type, text) => {
        const s = gl.createShader(type);
        gl.shaderSource(s, text);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
        return s;
      },
      program = kept(gl.createProgram(), 'deleteProgram');
    // (its two halves are given back with it: they are asked to go once they are put together)
    for (const half of [make(gl.VERTEX_SHADER, corners), make(gl.FRAGMENT_SHADER, written)]) {
      gl.attachShader(program, half);
      gl.deleteShader(half);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(program));
    // (where each thing it is told goes, found once)
    const found = new Map(),
      at = name => {
        if (!found.has(name)) found.set(name, gl.getUniformLocation(program, name));
        return found.get(name);
      };
    return { program, at };
  };

  // A SHEET for so many rows.
  function sheetFor(n) {
    const high = Math.max(1, Math.ceil(n / ACROSS)),
      down = fits(ACROSS, high, 'a sheet of ' + n + ' rows'),
      frame = kept(gl.createFramebuffer(), 'deleteFramebuffer'),
      grids = [0, 1, 2].map(k => {
        const grid = making();
        gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32UI, ACROSS, down);
        gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
        const where = gl.COLOR_ATTACHMENT0 + k;
        gl.framebufferTexture2D(gl.FRAMEBUFFER, where, gl.TEXTURE_2D, grid, 0);
        return grid;
      });
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1, gl.COLOR_ATTACHMENT2]);
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
      throw new Error('This graphics card cannot write a sheet of whole numbers');
    return { n, across: ACROSS, down, frame, grids };
  }
  // A sheet, ready to be written into: every row holding no dot.
  function begun(sheet) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, sheet.frame);
    gl.viewport(0, 0, ACROSS, sheet.down);
    gl.disable(gl.BLEND);
    gl.clearBufferuiv(gl.COLOR, 0, NO_DOT);
    gl.clearBufferuiv(gl.COLOR, 1, NOTHING);
    gl.clearBufferuiv(gl.COLOR, 2, NOTHING);
  }
  // A THING ON THE CARD THAT WRITES ITS ROWS WHERE IT IS TOLD, AS A THING THAT CAN BE ASKED. Said
  // once, for a scene (card-scene.js), a thing made of things (card-things.js) and a change
  // (card-change.js): so any of them may be held by any. "writer" says:
  //   n, rows                        how many rows it has; and which of them it works out
  //   told(tick)                     what its answer at a tick is worked out from
  //   write(into, base, tick, way)   its rows, written into a sheet or a grid it is given, from
  //                                  a row of that ("base"): EVERYTHING IT WRITES, AND
  //                                  EVERYTHING IT READS OF WHOEVER ASKS (a way's reaches), IS
  //                                  AT THAT ROW AND ITS OWN. "way": nothing, where its dots
  //                                  are now; or a way it is asked for (card-strokes.js)
  //   letGo()                        what it kept on the card is given back
  // It gives the same, and:
  //   fill(tick)             its own sheet at that tick, written over at the next asking. Told
  //                          the same again, it is the same sheet: it is not filled twice. (The
  //                          sheet is made when first asked for: one that is only ever held
  //                          by another writes into that one's.)
  //   way(tick, way, grid)   each dot's own way at a tick, written into the grid it is given
  function writing(writer) {
    let sheet = null;
    return {
      ...writer,
      fill(tick) {
        sheet ||= sheetFor(writer.n);
        const told = writer.told(tick),
          was = sheet.told;
        if (was && told.length === was.length && told.every((one, k) => was[k] === one))
          return sheet;
        begun(sheet);
        writer.write(sheet, 0, tick, null);
        sheet.told = told;
        return sheet;
      },
      way(tick, way, grid) {
        into(grid.frame, grid.across, grid.down);
        writer.write(grid, 0, tick, way);
        return grid;
      },
      letGo() {
        letGo(sheet);
        writer.letGo();
      }
    };
  }
  // A GRID OF FINE NUMBERS FOR A SUM TO READ: so many across, each cell so many numbers.
  function gridOf(numbers, across, each) {
    const cellsOf = Math.ceil(numbers.length / each),
      high = Math.max(1, Math.ceil(cellsOf / across)),
      down = fits(across, high, 'a grid of ' + cellsOf + ' cells'),
      whole = new Float32Array(across * down * each),
      grid = making();
    whole.set(numbers);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const kinds = { 1: [gl.R32F, gl.RED], 2: [gl.RG32F, gl.RG], 4: [gl.RGBA32F, gl.RGBA] },
      [kind, cells] = kinds[each];
    gl.texImage2D(gl.TEXTURE_2D, 0, kind, across, down, 0, cells, gl.FLOAT, whole);
    return grid;
  }
  // The rows a sum is given, one number or more to each place. A row may be told again later,
  // by its name ("told"): the numbers of it are written over.
  function rowsOf(sum, given) {
    // (the same numbers, said two ways: one to each point, "plain"; and one to each dot, however
    // many places of its way the dot is asked at: "asked")
    const rows = kept(gl.createVertexArray(), 'deleteVertexArray'),
      plain = kept(gl.createVertexArray(), 'deleteVertexArray'),
      buffers = [],
      byName = {};
    for (const [name, numbers, each] of given) {
      const at = gl.getAttribLocation(sum.program, name);
      if (at < 0) continue;
      buffers.push((byName[name] = kept(gl.createBuffer(), 'deleteBuffer')));
      gl.bindBuffer(gl.ARRAY_BUFFER, byName[name]);
      gl.bufferData(gl.ARRAY_BUFFER, numbers, gl.STATIC_DRAW);
      for (const one of [rows, plain]) {
        gl.bindVertexArray(one);
        gl.enableVertexAttribArray(at);
        gl.vertexAttribPointer(at, each, gl.FLOAT, false, 0, 0);
        if (one === rows) gl.vertexAttribDivisor(at, 1);
      }
    }
    gl.bindVertexArray(null);
    rows.plain = plain;
    // (the numbers it was given are let go with it: "letGo")
    rows.numbers = buffers;
    rows.told = (name, numbers) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, byName[name]);
      gl.bufferData(gl.ARRAY_BUFFER, numbers, gl.DYNAMIC_DRAW);
    };
    return rows;
  }
  // SO MANY DOTS ARE ASKED, EACH AT SO MANY PLACES OF ITS WAY (one: where it is now), with the rows
  // a sum was given. In the sum, DOT is which dot and PLACE which place (HEAD).
  const asked = (rows, n, places = 1) => {
    gl.bindVertexArray(places > 1 ? rows : rows.plain);
    if (places > 1) gl.drawArraysInstanced(gl.POINTS, 0, places, n);
    else gl.drawArrays(gl.POINTS, 0, n);
    gl.bindVertexArray(null);
  };
  // Grids for a sum to read, from so many on.
  const reading = (sum, grids, from = 0) =>
    grids.forEach(([name, grid], k) => {
      gl.activeTexture(gl.TEXTURE0 + from + k);
      gl.bindTexture(gl.TEXTURE_2D, grid);
      gl.uniform1i(sum.at(name), from + k);
    });

  // ONE GRID OF WHOLE NUMBERS to write into: so many cells, so many across.
  function gridFor(cells, across) {
    const high = Math.max(1, Math.ceil(cells / across)),
      down = fits(across, high, 'a grid of ' + cells + ' cells'),
      grid = making(),
      frame = kept(gl.createFramebuffer(), 'deleteFramebuffer');
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32UI, across, down);
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, grid, 0);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
    return { cells, across, down, grid, frame };
  }
  const into = (frame, across, down) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.viewport(0, 0, across, down);
    gl.disable(gl.BLEND);
  };
  // A SHEET'S DOTS, brought back to the processor.
  function read(sheet) {
    const cells = ACROSS * sheet.down,
      back = k => {
        const bits = new Uint32Array(cells * 4);
        gl.bindFramebuffer(gl.FRAMEBUFFER, sheet.frame);
        gl.readBuffer(gl.COLOR_ATTACHMENT0 + k);
        gl.readPixels(0, 0, ACROSS, sheet.down, gl.RGBA_INTEGER, gl.UNSIGNED_INT, bits);
        return new Float32Array(bits.buffer);
      },
      [place, look, sight] = [0, 1, 2].map(back),
      row = (from, which) => Float32Array.from({ length: sheet.n }, (_, i) => from[i * 4 + which]);
    return {
      n: sheet.n,
      ...{ x: row(place, 0), y: row(place, 1), z: row(place, 2), id: row(place, 3) },
      ...{ r: row(look, 0), g: row(look, 1), b: row(look, 2), size: row(look, 3) },
      ...{ seen: row(sight, 0), here: row(sight, 1), brush: row(sight, 2), been: row(sight, 3) }
    };
  }

  // One grid of numbers, brought back to the processor: for whoever checks it.
  function readGrid(one) {
    const bits = new Uint32Array(one.across * one.down * 4);
    gl.bindFramebuffer(gl.FRAMEBUFFER, one.frame);
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.readPixels(0, 0, one.across, one.down, gl.RGBA_INTEGER, gl.UNSIGNED_INT, bits);
    return new Float32Array(bits.buffer);
  }


  // WHAT IS NO LONGER WANTED IS GIVEN BACK TO THE CARD: a sheet, a grid, or the rows a sum was
  // given, with everything it is made of. (The card does not know when a thing is over;
  // whoever made it says.) Given back twice, or never made here, nothing is done.
  function letGo(...things) {
    for (const one of things)
      if (one)
        [...(one.grids || []), one.grid, one.frame, one.plain, ...(one.numbers || []), one].forEach(back);
  }
  // THE WHOLE CARD IS GIVEN BACK: everything made on it that has not been already.
  const ended = () => [...mine.keys()].forEach(back);

  return {
    ...{ gl, sumOf, sheetFor, begun, writing, gridOf, rowsOf, reading, asked },
    ...{ gridFor, into, read, readGrid, letGo, ended, orNothing },
    // (how many things made on the card are not yet given back: for whoever checks that)
    get holding() {
      return mine.size;
    }
  };
}

export { ACROSS, HEAD, REACH, ONE, sheetsOn, fine };

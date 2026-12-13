/* ============================================================
   A STROKE WIND, WORKED OUT ON THE GRAPHICS CARD

   Where each mark of a planned stroke wind is at a tick of its flight (motion/transition.js,
   "planStrokeWind"): x, y, how much it is seen, and its size. It is the sum the processor's change
   does at(tick) (change-at.js, line.js) for the one kind of row such a plan is made of: a mark that
   only goes or only comes, carried apart. Its ease and its fade are card-change.js's own.

   It is asked first ("launch"), so that the card works while the processor does other things, and
   read after ("read"). Anything it cannot do it says no to, and the processor does the sum.
   ============================================================ */
import { HEAD } from './sheets.js';
import { EASED, CARRIED, EASE_ACROSS, easeTable } from './card-change.js';

// How many places a mark's way is drawn toward, and how many numbers a row is given.
const PLACES = 4,
  EACH = 16,
  OUT = ['outX', 'outY', 'outSeen', 'outSize'];

const WIND = `${HEAD}
  /* began: where its mark was at the start, and how far it drifts.
     times: when it sets out, how long it takes and rests; and how it is carried, less than none
     for a mark that comes. acrossBy, downBy: how far aside it is drawn at each place of its way. */
  layout(location = 0) in vec4 began;
  layout(location = 1) in vec4 times;
  layout(location = 2) in vec4 acrossBy;
  layout(location = 3) in vec4 downBy;
  uniform float since;
  out float outX, outY, outSeen, outSize;
  ${EASED}
  ${CARRIED}
  void main() {
    bool leaves = times.w > 0.0;
    vec2 a = leaves ? began.xy : began.xy + began.zw;
    vec2 b = leaves ? began.xy + began.zw : began.xy;
    float share = shareOf(since, times.x, times.y, times.z);
    vec2 at = share <= 0.0 ? a : share >= 1.0 ? b : a + (b - a) * share;
    float s = share, d = 1.0 - share;
    vec4 drawn = vec4(5.0 * s * d * d * d * d, 10.0 * s * s * d * d * d,
      10.0 * s * s * s * d * d, 5.0 * s * s * s * s * d);
    at += vec2(dot(drawn, acrossBy), dot(drawn, downBy));
    /* (a planned mark is wholly seen and of size one before it fades: transition.js, "side") */
    vec3 fade = carriedFade(share, leaves, abs(times.w) == 3.0);
    outX = at.x;
    outY = at.y;
    outSeen = fade.x;
    outSize = fade.z;
    gl_Position = vec4(0.0);
  }`;
const UNSEEN = `#version 300 es
  precision highp float;
  void main() {}`;

// The rows the card is given for a plan, or null if the plan is not of the one kind it can do.
function rowsOfPlan(plan) {
  const { made, n } = plan.change,
    { asides, drift, kind, kinds, carry, grown, fromRow, toRow, wait, takes, rests } = made,
    [leaving, coming] = plan.started,
    goes = kinds.indexOf('goes'),
    comes = kinds.indexOf('comes');
  if (!(n > 0) || made.air || made.whirl || !carry) return null;
  if (asides.x.length !== PLACES || asides.y.length !== PLACES) return null;
  const rows = new Float32Array(n * EACH);
  for (let i = 0; i < n; i++) {
    const leaves = kind[i] === goes,
      head = leaves ? leaving : coming,
      row = leaves ? fromRow[i] : toRow[i];
    if ((!leaves && kind[i] !== comes) || row < 0 || grown?.[i]) return null;
    if (carry[i] !== 1 && carry[i] !== 2 && carry[i] !== 3) return null;
    const at = i * EACH;
    rows[at] = head.x[row];
    rows[at + 1] = head.y[row];
    rows[at + 2] = drift.x[i];
    rows[at + 3] = drift.y[i];
    rows[at + 4] = wait[i];
    rows[at + 5] = takes[i];
    rows[at + 6] = rests?.[i] || 0;
    rows[at + 7] = leaves ? carry[i] : -carry[i];
    for (let j = 0; j < PLACES; j++) {
      rows[at + 8 + j] = asides.x[j][i];
      rows[at + 12 + j] = asides.y[j][i];
    }
  }
  return rows;
}

// Everything made on the card for it, or null if this card cannot.
function madeOn(gl) {
  const program = gl.createProgram(),
    halves = [
      [gl.VERTEX_SHADER, WIND],
      [gl.FRAGMENT_SHADER, UNSEEN]
    ].map(([type, text]) => {
      const half = gl.createShader(type);
      gl.shaderSource(half, text);
      gl.compileShader(half);
      gl.attachShader(program, half);
      return half;
    });
  gl.transformFeedbackVaryings(program, OUT, gl.SEPARATE_ATTRIBS);
  gl.linkProgram(program);
  const linked = gl.getProgramParameter(program, gl.LINK_STATUS);
  halves.forEach(half => gl.deleteShader(half));
  if (!linked) {
    gl.deleteProgram(program);
    return null;
  }
  return {
    program,
    since: gl.getUniformLocation(program, 'since'),
    ease: gl.getUniformLocation(program, 'ease'),
    table: gl.createTexture(),
    rows: gl.createVertexArray(),
    given: gl.createBuffer(),
    feedback: gl.createTransformFeedback(),
    out: OUT.map(() => gl.createBuffer())
  };
}

// A plan's rows and its ease, put on the card.
function upload(gl, kit, rows, table, n) {
  const array = gl.getParameter(gl.ARRAY_BUFFER_BINDING),
    unpack = gl.getParameter(gl.PIXEL_UNPACK_BUFFER_BINDING),
    flipped = gl.getParameter(gl.UNPACK_FLIP_Y_WEBGL),
    multiplied = gl.getParameter(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL),
    rowLength = gl.getParameter(gl.UNPACK_ROW_LENGTH),
    skipRows = gl.getParameter(gl.UNPACK_SKIP_ROWS),
    skipPixels = gl.getParameter(gl.UNPACK_SKIP_PIXELS),
    down = Math.ceil(table.length / EASE_ACROSS),
    whole = new Float32Array(EASE_ACROSS * down);
  whole.set(table);
  try {
    gl.bindVertexArray(kit.rows);
    gl.bindBuffer(gl.ARRAY_BUFFER, kit.given);
    gl.bufferData(gl.ARRAY_BUFFER, rows, gl.STATIC_DRAW);
    for (let k = 0; k < 4; k++) {
      gl.enableVertexAttribArray(k);
      gl.vertexAttribPointer(k, 4, gl.FLOAT, false, EACH * 4, k * 16);
    }

    gl.bindTransformFeedback(gl.TRANSFORM_FEEDBACK, kit.feedback);
    kit.out.forEach((buffer, k) => {
      gl.bindBufferBase(gl.TRANSFORM_FEEDBACK_BUFFER, k, buffer);
      gl.bufferData(gl.TRANSFORM_FEEDBACK_BUFFER, n * 4, gl.DYNAMIC_READ);
    });
    gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, null);

    gl.bindTexture(gl.TEXTURE_2D, kit.table);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.bindBuffer(gl.PIXEL_UNPACK_BUFFER, null);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
    gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
    gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, EASE_ACROSS, down, 0, gl.RED, gl.FLOAT, whole);
  } finally {
    gl.bindBuffer(gl.ARRAY_BUFFER, array);
    gl.bindBuffer(gl.PIXEL_UNPACK_BUFFER, unpack);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, flipped);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, multiplied);
    gl.pixelStorei(gl.UNPACK_ROW_LENGTH, rowLength);
    gl.pixelStorei(gl.UNPACK_SKIP_ROWS, skipRows);
    gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, skipPixels);
  }
}

// A WIND ON A CARD. "gl": a canvas's WebGL2, which may be a painter's too: what is changed on it
// is put back.
//   launch(plan, tick)   asks the card for the marks at a tick of the flight. False if it cannot:
//                        no such card, a plan of another kind, a tick that is not on the way, or
//                        a transform feedback of someone else's is under way (paused or not)
//   read()               what the last launch asked for, a row for each row of plan.change, in
//                        rows written over at the next reading; or null, and if the card says
//                        anything went wrong, its plan is not asked of it again
//   dispose()            gives back everything made on the card
function createCardWind(gl) {
  let kit = null,
    unable = typeof gl?.createTransformFeedback !== 'function',
    // (the one change that is on the card, held weakly: its arrays go when its owner lets it go;
    // how often it had been retold, and whether it can be done)
    held = new WeakSet(),
    told = NaN,
    fits = false,
    launched = false,
    count = 0,
    answer = null;

  const hold = flight => {
    held = new WeakSet([flight]);
    told = flight.retold;
  };

  // (a lost card has lost everything made on it: it is all made again when next asked)
  const forget = () => {
    kit = answer = null;
    held = new WeakSet();
    count = 0;
    fits = launched = false;
    if (typeof gl?.createTransformFeedback === 'function') unable = false;
  };
  gl?.canvas?.addEventListener?.('webglcontextlost', forget);

  function work(plan, tick) {
    const flight = plan.change,
      program = gl.getParameter(gl.CURRENT_PROGRAM),
      vertices = gl.getParameter(gl.VERTEX_ARRAY_BINDING),
      feedback = gl.getParameter(gl.TRANSFORM_FEEDBACK_BINDING),
      // ("bindBufferBase" binds here too, besides the place it names)
      written = gl.getParameter(gl.TRANSFORM_FEEDBACK_BUFFER_BINDING),
      frame = gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING),
      unit = gl.getParameter(gl.ACTIVE_TEXTURE),
      discarded = gl.isEnabled(gl.RASTERIZER_DISCARD);
    gl.activeTexture(gl.TEXTURE0);
    const texture = gl.getParameter(gl.TEXTURE_BINDING_2D);
    try {
      if (!kit && !(kit = madeOn(gl))) {
        unable = true;
        return false;
      }
      if (!held.has(flight) || told !== flight.retold) {
        hold(flight);
        const rows = rowsOfPlan(plan);
        fits = !!rows;
        if (!fits) return false;
        if (count !== flight.n || !answer) {
          count = flight.n;
          answer = {
            x: new Float32Array(count),
            y: new Float32Array(count),
            seen: new Float32Array(count),
            size: new Float32Array(count)
          };
        }
        upload(gl, kit, rows, easeTable(flight.made), count);
      }
      if (!fits) return false;
      gl.useProgram(kit.program);
      gl.bindVertexArray(kit.rows);
      gl.bindTexture(gl.TEXTURE_2D, kit.table);
      gl.uniform1i(kit.ease, 0);
      gl.uniform1f(kit.since, tick - flight.made.tap);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
      gl.bindTransformFeedback(gl.TRANSFORM_FEEDBACK, kit.feedback);
      gl.enable(gl.RASTERIZER_DISCARD);
      gl.beginTransformFeedback(gl.POINTS);
      gl.drawArrays(gl.POINTS, 0, count);
      gl.endTransformFeedback();
      gl.flush();
      return true;
    } finally {
      gl.bindTransformFeedback(gl.TRANSFORM_FEEDBACK, feedback);
      gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, written);
      if (!discarded) gl.disable(gl.RASTERIZER_DISCARD);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.activeTexture(unit);
      gl.bindVertexArray(vertices);
      gl.useProgram(program);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, frame);
    }
  }

  return {
    launch(plan, tick) {
      launched = false;
      const flight = plan?.change;
      if (unable || !flight?.made || gl.isContextLost()) return false;
      if (!(tick > 0 && tick < plan.ticks && tick >= flight.made.tap)) return false;
      // (a plan prepared elsewhere, as in a worker, may not say when it is done)
      if (typeof flight.done !== 'function' || flight.done(tick)) return false;
      // (not to be worked into another's feedback: this asking is the processor's)
      if (gl.getParameter(gl.TRANSFORM_FEEDBACK_ACTIVE)) return false;
      try {
        launched = work(plan, tick);
      } catch {
        // (not to be tried again part made: this plan is the processor's)
        hold(flight);
        fits = false;
      }
      return launched;
    },
    read() {
      if (!launched || gl.isContextLost()) return null;
      const before = gl.getParameter(gl.COPY_READ_BUFFER_BINDING);
      try {
        for (let k = 0; k < OUT.length; k++) {
          gl.bindBuffer(gl.COPY_READ_BUFFER, kit.out[k]);
          const into = k === 0 ? answer.x : k === 1 ? answer.y : k === 2 ? answer.seen : answer.size;
          gl.getBufferSubData(gl.COPY_READ_BUFFER, 0, into);
        }
        // (WHAT FAILS ON A CARD SAYS NOTHING, and would leave an older answer here. So it is
        // asked, once, after the reading, which has waited for it already. An error of anyone's
        // since it was last asked refuses the plan: the processor's is never wrong)
        if (gl.getError() === gl.NO_ERROR) return answer;
        fits = launched = false;
        return null;
      } catch {
        fits = launched = false;
        return null;
      } finally {
        gl.bindBuffer(gl.COPY_READ_BUFFER, before);
      }
    },
    dispose() {
      gl?.canvas?.removeEventListener?.('webglcontextlost', forget);
      if (kit) {
        gl.deleteProgram(kit.program);
        gl.deleteTexture(kit.table);
        gl.deleteVertexArray(kit.rows);
        gl.deleteBuffer(kit.given);
        gl.deleteTransformFeedback(kit.feedback);
        kit.out.forEach(buffer => gl.deleteBuffer(buffer));
      }
      forget();
      unable = true;
    }
  };
}

export { createCardWind };

'use strict';
/* ============================================================
   THE GRAPHICS CARD PAINTS THE DABS.

   Craig, 21 November, of what to do next for speed: "WebGL drawing".

   What is to be painted is said by dabs.js, once, for whoever paints. This hands the graphics card every dab at once,
   and the card colours the pixels each one covers. It decides nothing about how a particle looks.

     (It decided all of it, as draw.js did, each for itself. See dabs.js.)

   A dab's edge is softened by the card's own sum. The curve of a dab is worked out for each pixel near it.
   ============================================================ */
function createCardView(canvas, game, universe) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, depth: false, stencil: false, powerPreference: 'high-performance' });
  if (!gl) return null;
  // WHAT IS TO BE PAINTED is said by the dabs (dabs.js): this only paints it.
  const dabsOf = createDabs(game, universe), view = dabsOf.view, F = dabsOf.F, PAGE = dabsOf.PAGE, EACH = dabsOf.EACH, CAP = game.CAP;

  // THE CARD'S PART. Each dab is given to it as three places on the screen (a curve: its start, what it bends toward,
  // its end), half its width, and its colour. The card covers the dab with a small rectangle, and for each pixel in it
  // works out how far that pixel is from the curve: within half the width, it is paint.
  // (All of it is made in "setUp", so that it can be made again: see LOST below.)
  let program, vao, dabs, canvasIs;
  function setUp() {
  program = (() => {
    const make = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const p = gl.createProgram();
    gl.attachShader(p, make(gl.VERTEX_SHADER, `#version 300 es
      layout(location = 0) in vec2 corner; layout(location = 1) in vec2 p0; layout(location = 2) in vec2 p1; layout(location = 3) in vec2 p2; layout(location = 4) in float halfWide; layout(location = 5) in vec4 paint;
      uniform vec2 canvas; out vec2 at; flat out vec2 a; flat out vec2 b; flat out vec2 c; flat out float h; flat out vec3 col;
      void main() { vec2 lo = min(p0, min(p1, p2)) - halfWide - 1.5, hi = max(p0, max(p1, p2)) + halfWide + 1.5; at = mix(lo, hi, corner);
        a = p0; b = p1; c = p2; h = halfWide; col = paint.rgb; gl_Position = vec4(at.x / canvas.x * 2.0 - 1.0, 1.0 - at.y / canvas.y * 2.0, 0.0, 1.0); }`));
    gl.attachShader(p, make(gl.FRAGMENT_SHADER, `#version 300 es
      precision highp float; in vec2 at; flat in vec2 a; flat in vec2 b; flat in vec2 c; flat in float h; flat in vec3 col; out vec4 o;
      float toLine(vec2 p, vec2 from, vec2 to) { vec2 along = to - from, off = p - from; return length(off - along * clamp(dot(off, along) / max(dot(along, along), 1e-8), 0.0, 1.0)); }
      void main() { float d = 1e9; vec2 was = a;
        for (int i = 1; i <= 6; i++) { float t = float(i) / 6.0; vec2 now = mix(mix(a, b, t), mix(b, c, t), t); d = min(d, toLine(at, was, now)); was = now; }
        float cover = clamp(h - d + 0.5, 0.0, 1.0); if (cover <= 0.0) discard; o = vec4(col * cover, cover); }`));
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p)); return p; })();
  vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  const corners = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, corners); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  dabs = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, dabs); gl.bufferData(gl.ARRAY_BUFFER, dabsOf.bytes.byteLength, gl.DYNAMIC_DRAW);
  [[1, 2, 0], [2, 2, 8], [3, 2, 16], [4, 1, 24]].forEach(([at, many, from]) => { gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, many, gl.FLOAT, false, EACH, from); gl.vertexAttribDivisor(at, 1); });
  gl.enableVertexAttribArray(5); gl.vertexAttribPointer(5, 4, gl.UNSIGNED_BYTE, true, EACH, 28); gl.vertexAttribDivisor(5, 1);
  canvasIs = gl.getUniformLocation(program, 'canvas');
  }
  setUp();
  // LOST. A phone may take the graphics card away from a page (when it is put in the background, or the phone is short
  // of memory) and give it back later. Craig, 21 November: "people will use this on their mobile phones". While it is
  // gone nothing is drawn; when it is given back, the card's part is made again and the drawing goes on.
  canvas.addEventListener('webglcontextlost', event => event.preventDefault());
  canvas.addEventListener('webglcontextrestored', setUp);

  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }

  function draw() {
    if (gl.isContextLost()) return;
    const live = dabsOf.prepare(canvas.width, canvas.height);
    // 3. THE CARD paints them, the first under the last.
    gl.viewport(0, 0, canvas.width, canvas.height); gl.clearColor(PAGE[0] / 255, PAGE[1] / 255, PAGE[2] / 255, 1); gl.clear(gl.COLOR_BUFFER_BIT);
    if (!live) return;
    gl.useProgram(program); gl.uniform2f(canvasIs, canvas.width, canvas.height); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, dabs); gl.bufferSubData(gl.ARRAY_BUFFER, 0, F, 0, live * 8);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, live);
  }

  return { draw, resize, view, colour: dabsOf.colour, recolour: dabsOf.recolour };
}
if (typeof module !== 'undefined') module.exports = { createCardView };

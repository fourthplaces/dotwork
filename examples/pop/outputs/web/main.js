// Pop on a web canvas: a grid of dots whose size follows the hidden `open`
// dial, which the look's states move. A click fires the `tap` input.
//
// Inside LayerThing the app has put the bridge on the page and runs the
// states. Opened from the repo in a browser, the bridge loads from Bridge/
// and runs the states itself. Either way the hash and noise come from the
// spice drawer through lt.spice, and the seed's four numbers from rng.js.

function loadBridge() {
  if (window.layerthing) return Promise.resolve(window.layerthing);
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = new URL("../../../../libs/bridge/layerthing.js", import.meta.url);
    script.onload = () => resolve(window.layerthing);
    script.onerror = () => reject(new Error("pop: no bridge at " + script.src));
    document.head.append(script);
  });
}

const lt = await loadBridge();
const [look, { rng_seedFloats }, hash, noise] = await Promise.all([
  lt.look,
  lt.spiceURL("js/rng.js").then((url) => import(url)),
  lt.spice("glsl/hash.glsl"),
  lt.spice("glsl/noise.glsl"),
]);
lt.declare(look.dials);

const fragment = `#version 300 es
precision highp float;
precision highp int;
uniform vec2 size;
uniform vec3 paper, ink;
uniform float cells, wobble, open;
uniform vec4 seed;
out vec4 color;
${hash}
${noise}
void main() {
  vec2 g = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y) / size.y * cells;
  vec2 cell = floor(g);
  vec2 f = fract(g) - 0.5;
  float r = 0.42 * open * (0.55 + 0.45 * hash_12(cell + floor(seed.xy * 997.0)));
  float w = wobble * 0.12 * (noise_value2(g * 3.0 + seed.zw * 311.0) - 0.5);
  float px = cells / size.y;
  float dot = 1.0 - smoothstep(-px, px, length(f) - r - w);
  color = vec4(mix(paper, ink, dot), 1.0);
}`;
const vertex = `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0); }`;

const canvas = document.getElementById("art");
const gl = canvas.getContext("webgl2");
const compile = (type, text) => {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, text);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
  return shader;
};
const program = gl.createProgram();
gl.attachShader(program, compile(gl.VERTEX_SHADER, vertex));
gl.attachShader(program, compile(gl.FRAGMENT_SHADER, fragment));
gl.linkProgram(program);
if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
const at = (name) => gl.getUniformLocation(program, name);
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

let pending = false;
let drawn = false;

const draw = () => {
  pending = false;
  const { width, height } = lt.canvas;
  if (!(width > 0 && height > 0)) return;
  const d = lt.dials;
  canvas.width = width;
  canvas.height = height;
  document.body.style.background = d.paper;
  gl.viewport(0, 0, width, height);
  gl.useProgram(program);
  gl.uniform2f(at("size"), width, height);
  gl.uniform3fv(at("paper"), rgb(d.paper));
  gl.uniform3fv(at("ink"), rgb(d.ink));
  gl.uniform1f(at("cells"), d.cells);
  gl.uniform1f(at("wobble"), d.wobble);
  gl.uniform1f(at("open"), d.open);
  gl.uniform4fv(at("seed"), rng_seedFloats(d.seed));
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  // Tell the app once the pixels are on screen.
  requestAnimationFrame(() => {
    if (drawn) lt.frame();
    else lt.ready();
    drawn = true;
  });
};

const schedule = () => {
  if (pending) return;
  pending = true;
  requestAnimationFrame(draw);
};

canvas.addEventListener("click", () => lt.input("tap"));
lt.on("dials", schedule);
lt.on("size", schedule);
schedule();

// Currents (Tame Impala) on a web canvas: Dotwork's currents-wgsl module, compiled by naga to
// GLSL ES 3.00 (currents.glsl, used unchanged), run on WebGL2 the way Dotwork's wgsl-engine runs it:
// the same full-screen vertex shader and uv (0,0 top-left), a FrameUniforms block at binding 0 and a
// Params block at binding 1. Each block is packed from the program's own reflection (member offsets
// from the driver), so only members the shader really uses are written, at the offsets it expects.
//
// The water moves on its own: ambient_secs advances every animation frame. The hidden `stir` dial is
// moved by the look's states; a click fires `tap` (Stir / Calm).
//
// Inside LayerThing (or an exported page) the bridge is already on the page; opened from the repo in
// a browser it loads from Bridge/ and runs the states itself. The seed's four numbers come from the
// rng spice: FNV-1a, as Dotwork's seed_to_vec4 and LayerThing's Metal seeds compute them.

function loadBridge() {
  if (window.layerthing) return Promise.resolve(window.layerthing);
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = new URL("../../../../Bridge/layerthing.js", import.meta.url);
    script.onload = () => resolve(window.layerthing);
    script.onerror = () => reject(new Error("currents: no bridge at " + script.src));
    document.head.append(script);
  });
}

const fetchText = async (url) => {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`currents: ${url}: ${response.status}`);
  return response.text();
};

const lt = await loadBridge();
const [look, { rng_seedFloats }, fragment] = await Promise.all([
  lt.look,
  lt.spiceURL("js/rng.js").then((url) => import(url)),
  fetchText(new URL("currents.glsl", import.meta.url)),
]);
if (!look || !Array.isArray(look.dials)) throw new Error("currents: no look.json for this page");
lt.declare(look.dials);
const specs = new Map(look.dials.map((spec) => [spec.id, spec]));

// Dotwork's FULLSCREEN_VERT (packages/render-host/src/runtime/wgsl-engine.ts), word for word.
const vertex = `#version 300 es
precision highp float;
smooth out vec2 _vs2fs_location0;
void main() {
  vec2 pos = vec2((gl_VertexID & 1) * 4 - 1, (gl_VertexID >> 1) * 4 - 1);
  _vs2fs_location0 = vec2(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

// MARK: - Program, built once

const canvas = document.getElementById("art");
const gl = canvas.getContext("webgl2", { antialias: false, preserveDrawingBuffer: true });
if (!gl) throw new Error("currents: WebGL2 unavailable");

const compile = (type, text) => {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, text);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
  return shader;
};
const program = gl.createProgram();
const vs = compile(gl.VERTEX_SHADER, vertex);
const fs = compile(gl.FRAGMENT_SHADER, fragment);
gl.attachShader(program, vs);
gl.attachShader(program, fs);
gl.linkProgram(program);
if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
gl.deleteShader(vs);
gl.deleteShader(fs);
gl.useProgram(program);
gl.bindVertexArray(gl.createVertexArray());

// MARK: - Uniform blocks, laid out by reflection

const WRITERS = {
  [gl.FLOAT]: (view, at, v) => void (view[at] = v[0]),
  [gl.FLOAT_VEC2]: (view, at, v) => view.set(v.slice(0, 2), at),
  [gl.FLOAT_VEC3]: (view, at, v) => view.set(v.slice(0, 3), at),
  [gl.FLOAT_VEC4]: (view, at, v) => view.set(v.slice(0, 4), at),
};

// A block's active members, `{ field, type, at }` with `at` in floats, and a buffer of the block's
// size bound at `binding`; null when the shader doesn't use the block at all.
const reflectBlock = (name, binding) => {
  const index = gl.getUniformBlockIndex(program, name);
  if (index === gl.INVALID_INDEX) return null;
  gl.uniformBlockBinding(program, index, binding);
  const size = gl.getActiveUniformBlockParameter(program, index, gl.UNIFORM_BLOCK_DATA_SIZE);
  const indices = Array.from(gl.getActiveUniformBlockParameter(program, index, gl.UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES));
  const offsets = indices.length ? gl.getActiveUniforms(program, indices, gl.UNIFORM_OFFSET) : [];
  const members = indices.map((u, i) => {
    const info = gl.getActiveUniform(program, u);
    // "_group_0_binding_1_fs.tilt" (some drivers prefix the block name too): the field is the last part.
    const field = info.name.replace(/\[0\]$/, "").split(".").pop();
    return { field, type: info.type, at: offsets[i] / 4, write: WRITERS[info.type] };
  });
  const data = new Float32Array(Math.max(4, Math.ceil(size / 16) * 4));
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.UNIFORM_BUFFER, buffer);
  gl.bufferData(gl.UNIFORM_BUFFER, data.byteLength, gl.DYNAMIC_DRAW);
  gl.bindBufferBase(gl.UNIFORM_BUFFER, binding, buffer);
  return { members, data, buffer };
};

const upload = (block) => {
  gl.bindBuffer(gl.UNIFORM_BUFFER, block.buffer);
  gl.bufferSubData(gl.UNIFORM_BUFFER, 0, block.data);
};

const frameBlock = reflectBlock("FrameUniforms_block_0Fragment", 0);
const paramsBlock = reflectBlock("Params_block_1Fragment", 1);

// Params fields are dial ids; naga adds "_" to names ending in a digit (hot1 → hot1_). Padding and
// anything else with no dial is left at zero.
const dialFor = (field) => (specs.has(field) ? field : specs.has(field.replace(/_+$/, "")) ? field.replace(/_+$/, "") : null);
if (paramsBlock) for (const m of paramsBlock.members) m.dial = dialFor(m.field);

// MARK: - Values

// Normalized RGB; alpha from #rrggbbaa, else 1.
const rgba = (hex) => {
  const body = String(hex).replace(/^#/, "");
  const byte = (i) => parseInt(body.slice(i, i + 2), 16) / 255;
  if (!/^[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(body)) return [0, 0, 0, 1];
  return [byte(0), byte(2), byte(4), body.length === 8 ? byte(6) : 1];
};

let seedText = null;
let seedFloats = [0, 0, 0, 0];
const seedVec = (text) => {
  if (text !== seedText) {
    seedText = text;
    seedFloats = rng_seedFloats(text);
  }
  return seedFloats;
};

const dialValue = (spec, value) => {
  const v = value === undefined ? spec.default : value;
  switch (spec.type) {
    case "color":
      return rgba(v);
    case "seed":
      return seedVec(String(v));
    case "bool":
      return [v ? 1 : 0, 0, 0, 0];
    default: {
      const n = Number(v);
      return [Number.isFinite(n) ? n : Number(spec.default) || 0, 0, 0, 0];
    }
  }
};

const packParams = () => {
  if (!paramsBlock) return;
  const d = lt.dials;
  for (const m of paramsBlock.members) {
    if (!m.dial || !m.write) continue;
    m.write(paramsBlock.data, m.at, dialValue(specs.get(m.dial), d[m.dial]));
  }
  upload(paramsBlock);
  document.body.style.background = typeof d.gap === "string" ? d.gap.slice(0, 7) : "";
};

// FrameUniforms as Dotwork's engine fills them. Only ambient_secs (and cue_secs) change per frame.
const frame = { width: 0, height: 0, ambient: 0, cue: 0 };
const FRAME_FIELDS = {
  resolution: () => [frame.width, frame.height],
  backing_scale: () => [1],
  mm_per_px: () => [0.25],
  ambient_secs: () => [frame.ambient],
  cue_secs: () => [frame.cue],
  transition_secs: () => [0],
  calm: () => [0],
};
const packFrame = () => {
  if (!frameBlock) return;
  for (const m of frameBlock.members) {
    const get = FRAME_FIELDS[m.field];
    if (get && m.write) m.write(frameBlock.data, m.at, get());
  }
  upload(frameBlock);
};

// MARK: - The loop

let paramsDirty = true;
let changed = true; // dials or size changed since the last frame the app heard about
let drawn = false;
let startedAt = null;
let lastCueAt = null;
let cues = 0;
let lastTold = 0;

// cue_secs is seconds since the latest tap, as LTFrame.seconds is on Metal. (This shader declares it
// but doesn't read it; it is filled so the block matches Dotwork's engine.) A bridge with the
// "trigger" feature fires `trigger` once for every tap the canvas takes, from a click here, the Dials
// pane, `inputs.trigger` or the browser panel, whether or not the states answer it.
const triggerEvents = Array.isArray(lt.features) && lt.features.includes("trigger");
const cue = () => {
  lastCueAt = performance.now();
  cues += 1;
};

lt.on("dials", () => {
  paramsDirty = true;
  changed = true;
});
lt.on("size", () => void (changed = true));
lt.on("trigger", cue);

// Inside LayerThing the app answers a click's tap with `trigger` once it takes it. In a browser the
// bridge answers at once, before lt.input returns, or not at all when it runs no states (a file opened
// directly, ?states=0); an older bridge never answers. Without an answer the click cues by itself.
canvas.addEventListener("click", () => {
  const before = cues;
  lt.input("tap");
  const answered = triggerEvents && (lt.bridge === "app" || cues !== before);
  if (!answered) cue();
});

const tick = (now) => {
  requestAnimationFrame(tick);
  const width = Math.round(lt.canvas.width);
  const height = Math.round(lt.canvas.height);
  if (!(width > 0 && height > 0)) return;
  if (startedAt === null) startedAt = now;

  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
    changed = true;
  }
  if (paramsDirty) {
    paramsDirty = false;
    packParams();
  }
  frame.width = width;
  frame.height = height;
  frame.ambient = (now - startedAt) / 1000;
  frame.cue = (now - (lastCueAt ?? startedAt)) / 1000;
  packFrame();
  gl.drawArrays(gl.TRIANGLES, 0, 3);

  // Tell the app once the first pixels are up; after that, after every change, and a few times a
  // second while the water only drifts, so snapshots stay fresh without a message every frame.
  if (!drawn) {
    drawn = true;
    lastTold = now;
    changed = false;
    requestAnimationFrame(() => lt.ready());
  } else if (changed || now - lastTold > 250) {
    changed = false;
    lastTold = now;
    lt.frame();
  }
};
requestAnimationFrame(tick);

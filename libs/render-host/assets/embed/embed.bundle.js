// src/runtime/utils.ts
var SHADER_LIB_URLS = {
  "blend.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/blend.glsl",
    document.baseURI
  ).href,
  "color.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/color.glsl",
    document.baseURI
  ).href,
  "dither.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/dither.glsl",
    document.baseURI
  ).href,
  "halftone.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/halftone.glsl",
    document.baseURI
  ).href,
  "hash.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/hash.glsl",
    document.baseURI
  ).href,
  "noise.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/noise.glsl",
    document.baseURI
  ).href,
  "paper.glsl": new URL(
    /* @vite-ignore */
    "../../assets/shader-lib/paper.glsl",
    document.baseURI
  ).href
};
var SHADER_LIB_CACHE = /* @__PURE__ */ new Map();
async function loadShaderLibs(names) {
  const out = {};
  for (const name of names) {
    let cached = SHADER_LIB_CACHE.get(name);
    if (cached === void 0) {
      const inEmbed = typeof location !== "undefined" && location.pathname.startsWith("/render-embed");
      const url = inEmbed ? `/shader-lib/${name}` : SHADER_LIB_URLS[name] ?? `/shader-lib/${name}`;
      const res = await fetch(url);
      if (!res.ok) throw new Error(`Failed to load shader lib '${name}' (${res.status})`);
      cached = await res.text();
      SHADER_LIB_CACHE.set(name, cached);
    }
    out[name] = cached;
  }
  return out;
}
function flatParamsFromPass(pass) {
  const out = {};
  if (!pass?.values) return out;
  for (const [key, tagged] of Object.entries(pass.values)) {
    out[key] = tagged.value;
  }
  return out;
}
function hexToRgb01(hex) {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16) / 255;
    const g = parseInt(clean[1] + clean[1], 16) / 255;
    const b = parseInt(clean[2] + clean[2], 16) / 255;
    return [r, g, b];
  }
  if (clean.length >= 6) {
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    return [r, g, b];
  }
  return [0, 0, 0];
}
function rgb01ToHex(r, g, b) {
  const ch = (v) => Math.max(0, Math.min(255, Math.round(v * 255))).toString(16).padStart(2, "0");
  return `#${ch(r)}${ch(g)}${ch(b)}`;
}
function lerpHexColor(aHex, bHex, t) {
  const tc = Math.max(0, Math.min(1, t));
  const [ar, ag, ab] = hexToRgb01(aHex);
  const [br, bg, bb] = hexToRgb01(bHex);
  return rgb01ToHex(ar + (br - ar) * tc, ag + (bg - ag) * tc, ab + (bb - ab) * tc);
}
function resolveBlendedPass(plan) {
  if (!plan) return null;
  const tr = plan.transition;
  const fromPass = tr?.from_passes?.[0];
  const toPass = tr?.to_passes?.[0];
  if (!tr || !fromPass || !toPass || typeof tr.progress !== "number" || !Number.isFinite(tr.progress)) {
    return plan.passes[0] ?? null;
  }
  const p = tr.progress;
  const pClamped = Math.max(0, Math.min(1, p));
  if (p === 0) return fromPass;
  const fromFloats = fromPass.packed?.floats ?? [];
  const toFloats = toPass.packed?.floats ?? [];
  const layout = toPass.packed?.layout ?? fromPass.packed?.layout ?? [];
  const blendedFloats = toFloats.slice();
  if (fromFloats.length === toFloats.length && layout.length > 0) {
    for (const field of layout) {
      const { param, offset, width } = field;
      if (offset < 0 || offset + width > blendedFloats.length) continue;
      if (param === "seed") {
        for (let k = 0; k < width; k++) {
          blendedFloats[offset + k] = p >= 0.5 ? toFloats[offset + k] : fromFloats[offset + k];
        }
      } else if (width === 4) {
        for (let k = 0; k < 4; k++) {
          const a = fromFloats[offset + k];
          const b = toFloats[offset + k];
          blendedFloats[offset + k] = Math.max(0, Math.min(1, a + (b - a) * pClamped));
        }
      } else {
        for (let k = 0; k < width; k++) {
          const a = fromFloats[offset + k];
          const b = toFloats[offset + k];
          let v = a + (b - a) * p;
          if (a > 0 && b > 0 && v <= 0) v = 1e-4;
          blendedFloats[offset + k] = v;
        }
      }
    }
  }
  const blendedValues = { ...toPass.values };
  for (const [key, toVal] of Object.entries(toPass.values ?? {})) {
    const fromVal = fromPass.values?.[key];
    if (!fromVal || fromVal.kind !== toVal.kind) {
      blendedValues[key] = p >= 0.5 ? toVal : fromVal ?? toVal;
      continue;
    }
    switch (toVal.kind) {
      case "float": {
        const a = fromVal.value;
        const b = toVal.value;
        let v = a + (b - a) * p;
        if (a > 0 && b > 0 && v <= 0) v = 1e-4;
        blendedValues[key] = { kind: "float", value: v };
        break;
      }
      case "color": {
        const aHex = fromVal.value;
        blendedValues[key] = { kind: "color", value: lerpHexColor(aHex, toVal.value, pClamped) };
        break;
      }
      case "vec2": {
        const a = fromVal.value;
        blendedValues[key] = {
          kind: "vec2",
          value: [a[0] + (toVal.value[0] - a[0]) * p, a[1] + (toVal.value[1] - a[1]) * p]
        };
        break;
      }
      case "vec3": {
        const a = fromVal.value;
        blendedValues[key] = {
          kind: "vec3",
          value: [
            a[0] + (toVal.value[0] - a[0]) * p,
            a[1] + (toVal.value[1] - a[1]) * p,
            a[2] + (toVal.value[2] - a[2]) * p
          ]
        };
        break;
      }
      default:
        blendedValues[key] = p >= 0.5 ? toVal : fromVal;
        break;
    }
  }
  return {
    ...p >= 0.5 ? toPass : fromPass,
    values: blendedValues,
    packed: {
      floats: blendedFloats,
      layout
    }
  };
}
function createDemoSourceCanvas(width = 720, height = 720, variant = "portrait") {
  const kind = variant === "arch" || variant === 1 ? "arch" : variant === "flower" || variant === 2 ? "flower" : "portrait";
  const c = document.createElement("canvas");
  c.width = width;
  c.height = height;
  const ctx = c.getContext("2d");
  if (!ctx) return c;
  if (kind === "arch") {
    const bg = ctx.createLinearGradient(0, 0, 0, height);
    bg.addColorStop(0, "#c8dff0");
    bg.addColorStop(0.55, "#f2d9b8");
    bg.addColorStop(1, "#314468");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, width, height);
    ctx.fillStyle = "#e5623c";
    ctx.beginPath();
    ctx.arc(width * 0.5, height * 0.44, width * 0.14, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#243047";
    ctx.beginPath();
    ctx.rect(width * 0.14, height * 0.16, width * 0.72, height * 0.78);
    ctx.moveTo(width * 0.3, height * 0.94);
    ctx.lineTo(width * 0.3, height * 0.48);
    ctx.arc(width * 0.5, height * 0.48, width * 0.2, Math.PI, 0, false);
    ctx.lineTo(width * 0.7, height * 0.94);
    ctx.closePath();
    ctx.fill("evenodd");
    ctx.strokeStyle = "#f6e7cf";
    ctx.lineWidth = Math.max(6, width * 0.014);
    ctx.beginPath();
    ctx.moveTo(width * 0.3, height * 0.92);
    ctx.lineTo(width * 0.3, height * 0.48);
    ctx.arc(width * 0.5, height * 0.48, width * 0.2, Math.PI, 0, false);
    ctx.lineTo(width * 0.7, height * 0.92);
    ctx.stroke();
    ctx.fillStyle = "#141c2c";
    ctx.fillRect(width * 0.08, height * 0.86, width * 0.84, height * 0.14);
    return c;
  }
  if (kind === "flower") {
    const bg = ctx.createLinearGradient(0, 0, 0, height);
    bg.addColorStop(0, "#ebe7db");
    bg.addColorStop(0.62, "#d3dfd6");
    bg.addColorStop(1, "#223836");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, width, height);
    ctx.strokeStyle = "#1f5a43";
    ctx.lineWidth = Math.max(10, width * 0.02);
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(width * 0.5, height * 0.88);
    ctx.quadraticCurveTo(width * 0.47, height * 0.68, width * 0.5, height * 0.48);
    ctx.stroke();
    const drawLeaf = (sign) => {
      ctx.fillStyle = "#256b4e";
      ctx.beginPath();
      ctx.moveTo(width * 0.5, height * 0.73);
      ctx.quadraticCurveTo(width * (0.5 + sign * 0.24), height * 0.68, width * (0.5 + sign * 0.22), height * 0.56);
      ctx.quadraticCurveTo(width * (0.5 + sign * 0.1), height * 0.62, width * 0.5, height * 0.73);
      ctx.fill();
    };
    drawLeaf(-1);
    drawLeaf(1);
    const petals = [
      [-0.42, "#d9483b"],
      [0.42, "#d9483b"],
      [-0.2, "#eb6b42"],
      [0.2, "#eb6b42"],
      [0, "#f4b942"]
    ];
    for (const [ang, col] of petals) {
      ctx.save();
      ctx.translate(width * 0.5, height * 0.5);
      ctx.rotate(ang);
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.ellipse(0, -height * 0.14, width * 0.085, height * 0.16, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = "#19222b";
      ctx.lineWidth = Math.max(3, width * 6e-3);
      ctx.stroke();
      ctx.restore();
    }
    return c;
  }
  const sky = ctx.createLinearGradient(0, 0, 0, height);
  sky.addColorStop(0, "#f3d8b0");
  sky.addColorStop(0.55, "#e89d6c");
  sky.addColorStop(1, "#263859");
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = "#d94b2b";
  ctx.beginPath();
  ctx.arc(width * 0.56, height * 0.36, Math.min(width, height) * 0.19, 0, Math.PI * 2);
  ctx.fill();
  const hill = (yBase, amp, freq, phase, color) => {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.moveTo(0, height);
    for (let x = 0; x <= width; x += 12) {
      const y = yBase + Math.sin(x * freq + phase) * amp + Math.cos(x * freq * 0.5) * amp * 0.4;
      ctx.lineTo(x, y);
    }
    ctx.lineTo(width, height);
    ctx.closePath();
    ctx.fill();
  };
  hill(height * 0.58, height * 0.045, 55e-4, 0.4, "#3c527a");
  hill(height * 0.69, height * 0.05, 42e-4, 2.1, "#1d2d4f");
  hill(height * 0.81, height * 0.035, 7e-3, 4, "#101829");
  ctx.strokeStyle = "#121520";
  ctx.lineWidth = Math.max(4, width * 9e-3);
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(width * 0.32, height * 0.34);
  ctx.quadraticCurveTo(width * 0.39, height * 0.28, width * 0.45, height * 0.35);
  ctx.quadraticCurveTo(width * 0.51, height * 0.27, width * 0.59, height * 0.32);
  ctx.stroke();
  return c;
}

// src/runtime/wgsl-engine.ts
var FULLSCREEN_VERT = `#version 300 es
precision highp float;
smooth out vec2 _vs2fs_location0;
void main() {
  vec2 pos = vec2((gl_VertexID & 1) * 4 - 1, (gl_VertexID >> 1) * 4 - 1);
  _vs2fs_location0 = vec2(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;
function compileShader(gl, type, src) {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("WebGL2 failed to allocate shader");
  gl.shaderSource(shader, src);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? "Shader compile error";
    gl.deleteShader(shader);
    throw new Error(log);
  }
  return shader;
}
function makeTexture(gl, unit) {
  const tex = gl.createTexture();
  if (!tex) throw new Error("WebGL2 failed to allocate texture");
  gl.activeTexture(gl.TEXTURE0 + unit);
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  return tex;
}
var SharedWgslContextPool = class {
  canvas;
  gl;
  programs = /* @__PURE__ */ new Map();
  texSource;
  texMask;
  frameUbo;
  paramsUbo;
  frameBuf = new Float32Array(8);
  whitePixel = new Uint8Array([255, 255, 255, 255]);
  constructor() {
    this.canvas = document.createElement("canvas");
    this.canvas.width = 512;
    this.canvas.height = 512;
    const gl = this.canvas.getContext("webgl2", {
      preserveDrawingBuffer: true,
      antialias: false,
      alpha: true,
      premultipliedAlpha: true
    });
    if (!gl) throw new Error("Shared WebGL2 context unavailable");
    this.gl = gl;
    this.texSource = makeTexture(gl, 0);
    this.texMask = makeTexture(gl, 1);
    this.frameUbo = gl.createBuffer();
    this.paramsUbo = gl.createBuffer();
  }
  getProgram(glslEs300Source) {
    const existing = this.programs.get(glslEs300Source);
    if (existing) return existing;
    const gl = this.gl;
    const program = gl.createProgram();
    if (!program) throw new Error("WebGL2 failed to create shared program");
    const vs = compileShader(gl, gl.VERTEX_SHADER, FULLSCREEN_VERT);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, glslEs300Source);
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(program) ?? "Program link error";
      gl.deleteProgram(program);
      throw new Error(log);
    }
    const frameIdx = gl.getUniformBlockIndex(program, "FrameUniforms_block_0Fragment");
    const paramsIdx = gl.getUniformBlockIndex(program, "Params_block_1Fragment");
    if (frameIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, frameIdx, 0);
    if (paramsIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, paramsIdx, 1);
    const entry = {
      program,
      frameIdx,
      paramsIdx,
      sourceTexLoc: gl.getUniformLocation(program, "_group_0_binding_2_fs"),
      maskTexLoc: gl.getUniformLocation(program, "_group_0_binding_4_fs")
    };
    this.programs.set(glslEs300Source, entry);
    return entry;
  }
  renderToCanvas(targetCanvas, targetCtx, entry, input, sourceImg, maskImg) {
    const gl = this.gl;
    const rw = Math.max(1, Math.round(input.width));
    const rh = Math.max(1, Math.round(input.height));
    if (this.canvas.width < rw) this.canvas.width = rw;
    if (this.canvas.height < rh) this.canvas.height = rh;
    if (targetCanvas.width !== rw || targetCanvas.height !== rh) {
      targetCanvas.width = rw;
      targetCanvas.height = rh;
    }
    gl.viewport(0, this.canvas.height - rh, rw, rh);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(entry.program);
    if (entry.sourceTexLoc && sourceImg) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texSource);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sourceImg);
      gl.uniform1i(entry.sourceTexLoc, 0);
    }
    if (entry.maskTexLoc) {
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.texMask);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      if (maskImg) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, maskImg);
      } else {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.whitePixel);
      }
      gl.uniform1i(entry.maskTexLoc, 1);
    }
    const fu = input.plan.frame_uniforms;
    this.frameBuf[0] = rw;
    this.frameBuf[1] = rh;
    this.frameBuf[2] = fu.backing_scale || 1;
    this.frameBuf[3] = fu.mm_per_px ?? 0.25;
    this.frameBuf[4] = fu.ambient_secs || 0;
    this.frameBuf[5] = fu.cue_secs || 0;
    this.frameBuf[6] = fu.transition_secs || 0;
    this.frameBuf[7] = fu.calm ? 1 : 0;
    if (entry.frameIdx !== gl.INVALID_INDEX && this.frameUbo) {
      gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.frameUbo);
      gl.bufferData(gl.UNIFORM_BUFFER, this.frameBuf, gl.DYNAMIC_DRAW);
    }
    if (entry.paramsIdx !== gl.INVALID_INDEX && this.paramsUbo) {
      const raw = input.pass.packed?.floats ?? [];
      const paddedLen = Math.max(4, Math.ceil(raw.length / 4) * 4);
      const pArr = new Float32Array(paddedLen);
      pArr.set(raw);
      gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, this.paramsUbo);
      gl.bufferData(gl.UNIFORM_BUFFER, pArr, gl.DYNAMIC_DRAW);
    }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    targetCtx.clearRect(0, 0, rw, rh);
    targetCtx.drawImage(this.canvas, 0, 0, rw, rh, 0, 0, rw, rh);
  }
};
var sharedPoolSingleton = null;
function getSharedWgslPool() {
  if (!sharedPoolSingleton) {
    sharedPoolSingleton = new SharedWgslContextPool();
  }
  return sharedPoolSingleton;
}
function createWgslCanvasEngine(canvas, glslEs300Source, options = {}) {
  if (options.useSharedContext) {
    const ctx2d = canvas.getContext("2d");
    if (!ctx2d) throw new Error("2D target context unavailable for shared WebGL2 pool");
    const pool = getSharedWgslPool();
    const entry = pool.getProgram(glslEs300Source);
    let fallbackSource2 = entry.sourceTexLoc ? createDemoSourceCanvas(512, 512, 0) : null;
    let customSource2 = null;
    let customMask2 = null;
    let disposed2 = false;
    return {
      kind: "wgsl",
      stages: ["final"],
      setSource(src) {
        customSource2 = src;
      },
      setMask(mask) {
        customMask2 = mask;
      },
      render(input) {
        if (disposed2 || input.width <= 0 || input.height <= 0) return;
        pool.renderToCanvas(
          canvas,
          ctx2d,
          entry,
          input,
          input.source ?? customSource2 ?? fallbackSource2,
          input.mask ?? customMask2
        );
      },
      dispose() {
        disposed2 = true;
        fallbackSource2 = null;
      }
    };
  }
  const gl = canvas.getContext("webgl2", {
    preserveDrawingBuffer: true,
    antialias: false,
    alpha: Boolean(options.transparent),
    premultipliedAlpha: Boolean(options.transparent)
  });
  if (!gl) throw new Error("WebGL2 unavailable");
  const program = gl.createProgram();
  if (!program) throw new Error("WebGL2 failed to create program");
  const vs = compileShader(gl, gl.VERTEX_SHADER, FULLSCREEN_VERT);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, glslEs300Source);
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(program) ?? "Program link error";
    gl.deleteProgram(program);
    throw new Error(log);
  }
  const frameIdx = gl.getUniformBlockIndex(program, "FrameUniforms_block_0Fragment");
  const paramsIdx = gl.getUniformBlockIndex(program, "Params_block_1Fragment");
  if (frameIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, frameIdx, 0);
  if (paramsIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, paramsIdx, 1);
  const sourceTexLoc = gl.getUniformLocation(program, "_group_0_binding_2_fs");
  const maskTexLoc = gl.getUniformLocation(program, "_group_0_binding_4_fs");
  const texSource = sourceTexLoc ? makeTexture(gl, 0) : null;
  const texMask = maskTexLoc ? makeTexture(gl, 1) : null;
  if (texMask) {
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, texMask);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array([255, 255, 255, 255])
    );
  }
  const frameUbo = gl.createBuffer();
  const paramsUbo = gl.createBuffer();
  const frameBuf = new Float32Array(8);
  let fallbackSource = texSource ? createDemoSourceCanvas(512, 512, 0) : null;
  let customSource = null;
  let customMask = null;
  let lastMaskRef = null;
  let disposed = false;
  const upload = (tex, unit, img) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  };
  return {
    kind: "wgsl",
    stages: ["final"],
    setSource(src) {
      customSource = src;
    },
    setMask(mask) {
      customMask = mask;
      lastMaskRef = null;
    },
    render({ plan, pass, width, height, source, mask }) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(program);
      if (texSource && sourceTexLoc) {
        const srcImg = source ?? customSource ?? fallbackSource;
        if (srcImg) upload(texSource, 0, srcImg);
        gl.uniform1i(sourceTexLoc, 0);
      }
      if (texMask && maskTexLoc) {
        const mImg = mask ?? customMask;
        if (mImg && mImg !== lastMaskRef) {
          upload(texMask, 1, mImg);
          lastMaskRef = mImg;
        }
        gl.uniform1i(maskTexLoc, 1);
      }
      const fu = plan.frame_uniforms;
      frameBuf[0] = canvas.width;
      frameBuf[1] = canvas.height;
      frameBuf[2] = fu.backing_scale || 1;
      frameBuf[3] = fu.mm_per_px ?? 0.25;
      frameBuf[4] = fu.ambient_secs || 0;
      frameBuf[5] = fu.cue_secs || 0;
      frameBuf[6] = fu.transition_secs || 0;
      frameBuf[7] = fu.calm ? 1 : 0;
      if (frameIdx !== gl.INVALID_INDEX && frameUbo) {
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, frameUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, frameBuf, gl.DYNAMIC_DRAW);
      }
      if (paramsIdx !== gl.INVALID_INDEX && paramsUbo) {
        const raw = pass.packed?.floats ?? [];
        const paddedLen = Math.max(4, Math.ceil(raw.length / 4) * 4);
        const pArr = new Float32Array(paddedLen);
        pArr.set(raw);
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, paramsUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, pArr, gl.DYNAMIC_DRAW);
      }
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (texSource) gl.deleteTexture(texSource);
      if (texMask) gl.deleteTexture(texMask);
      if (frameUbo) gl.deleteBuffer(frameUbo);
      if (paramsUbo) gl.deleteBuffer(paramsUbo);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      gl.deleteProgram(program);
      fallbackSource = null;
    }
  };
}

// src/runtime/riso-engine.ts
var VERT = `#version 300 es
void main() {
  gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0);
}`;
var STAGES = ["source", "separation", "halftone", "paper", "final"];
function buildFrag(libs) {
  return `#version 300 es
precision highp float;
precision highp int;

uniform vec2 uSize;
uniform sampler2D uSource;
uniform sampler2D uMask;
uniform sampler2D uType;
uniform int uHasMask;
uniform int uUseMask;
uniform int uInvert;
uniform int uStage;

uniform vec3 uPaper;
uniform vec3 uInk1;
uniform vec3 uInk2;
uniform float uCell;
uniform float uDotGain;
uniform float uMisregister;
uniform float uTooth;
uniform float uContrast;
uniform vec4 uSeed;

out vec4 outColor;

${libs["hash.glsl"]}
${libs["noise.glsl"]}
${libs["color.glsl"]}
${libs["halftone.glsl"]}
${libs["paper.glsl"]}

vec2 coverUv(vec2 uv) {
  return clamp(uv, 0.0, 1.0);
}

vec2 separate(vec3 srgb, float maskVal) {
  vec3 lin = color_toLinear(srgb);
  float lum = color_luminance(lin);
  float tone = uInvert == 1 ? pow(clamp(lum * 1.8, 0.0, 1.0), 0.55) : (1.0 - lum);
  tone = clamp((tone - 0.5) * uContrast + 0.5, 0.0, 1.0);

  float warm = clamp((srgb.r - srgb.b) * 0.85 + 0.35, 0.0, 1.0);
  float sat = max(srgb.r, max(srgb.g, srgb.b)) - min(srgb.r, min(srgb.g, srgb.b));

  float cov1 = clamp(tone * (0.85 - 0.35 * warm * sat), 0.0, 1.0);
  float cov2 = clamp(tone * (0.28 + 0.85 * warm * (0.35 + sat)), 0.0, 1.0);

  if (uHasMask == 1 && uUseMask == 1) {
    cov1 *= mix(0.06, 1.0, maskVal);
    cov2 *= mix(0.04, 1.0, maskVal);
  }
  return vec2(cov1, cov2);
}

void main() {
  vec2 px = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y);
  vec2 uv = px / uSize;

  float paperScale = 1100.0 / max(1.0, min(uSize.x, uSize.y));
  vec2 P = px * paperScale;

  vec3 src = texture(uSource, coverUv(uv)).rgb;
  float maskVal = uHasMask == 1 ? texture(uMask, coverUv(uv)).r : 1.0;

  if (uStage == 0) {
    vec3 bg = vec3(0.11, 0.12, 0.14);
    outColor = vec4(uHasMask == 1 && uUseMask == 1 ? mix(bg, src, maskVal) : src, 1.0);
    return;
  }

  float ang = uSeed.x * 6.2831853;
  vec2 shiftPx = vec2(cos(ang), sin(ang)) * uMisregister;
  vec2 uv2 = clamp(uv + shiftPx / uSize, 0.0, 1.0);

  vec3 src2 = texture(uSource, uv2).rgb;
  float mask2 = uHasMask == 1 ? texture(uMask, uv2).r : 1.0;

  vec2 sep1 = separate(src, maskVal);
  vec2 sep2 = separate(src2, mask2);
  float c1 = halftone_gain(sep1.x, uDotGain);
  float c2 = halftone_gain(sep2.y, uDotGain);

  if (uStage == 1) {
    outColor = vec4(c2, c1, 0.15 + 0.5 * c1, 1.0);
    return;
  }

  vec3 stock = paper_stock(P + uSeed.zw * 500.0);
  float fibre = paper_fibre(stock);
  float resist = paper_resist(stock);
  vec3 paperLin = paper_sheet(P + uSeed.zw * 500.0, stock, color_toLinear(uPaper), uTooth);

  if (uStage == 3) {
    outColor = vec4(color_toSRGB(paperLin), 1.0);
    return;
  }

  float cellPx = uCell;
  float h1 = halftone_euclid(c1, px + vec2(fibre * 1.4), 0.261799, max(2.0, cellPx), 1.0);
  float h2 = halftone_euclid(c2, px + shiftPx + vec2(fibre * 1.4), 1.308997, max(2.0, cellPx), 1.0);

  h1 *= mix(1.0, 1.0 - 0.32 * resist, uTooth);
  h2 *= mix(1.0, 1.0 - 0.32 * resist, uTooth);

  float typeAlpha = texture(uType, uv).a;
  float typeInk = typeAlpha * mix(1.0, 1.0 - 0.25 * resist, uTooth);

  if (uStage == 2) {
    vec3 screenCol = vec3(1.0) * (1.0 - 0.8 * max(h1, typeInk)) * (1.0 - 0.45 * h2);
    outColor = vec4(screenCol, 1.0);
    return;
  }

  vec3 ink1Lin = color_toLinear(uInk1);
  vec3 ink2Lin = color_toLinear(uInk2);

  vec3 col = paperLin;
  col *= mix(vec3(1.0), ink1Lin, clamp(h1 * 0.92, 0.0, 1.0));
  col *= mix(vec3(1.0), ink2Lin, clamp(h2 * 0.88, 0.0, 1.0));
  col *= mix(vec3(1.0), ink1Lin, clamp(typeInk * 0.96, 0.0, 1.0));

  float g = paper_grain(P + uSeed.xy * 123.0) * 0.015 * uTooth;
  col = clamp(col + g, 0.0, 1.0);

  outColor = vec4(color_toSRGB(col), 1.0);
}`;
}
function drawHeadlineCanvas(canvas, text, width, height) {
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, width, height);
  const clean = text.trim();
  if (!clean) return;
  const pad = Math.round(Math.min(width, height) * 0.06);
  const size = Math.round(Math.min(width, height) * 0.068);
  ctx.fillStyle = "#000000";
  ctx.font = `700 ${size}px Georgia, "Times New Roman", serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.fillText(clean, Math.round(width * 0.5), pad, Math.round(width * 0.62));
}
async function createRisoCanvasEngine(canvas, seedToVec4Fn) {
  const libs = await loadShaderLibs(["hash.glsl", "noise.glsl", "color.glsl", "halftone.glsl", "paper.glsl"]);
  const gl = canvas.getContext("webgl2", { preserveDrawingBuffer: true, antialias: false });
  if (!gl) throw new Error("WebGL2 unavailable");
  const compile = (type, src) => {
    const sh = gl.createShader(type);
    if (!sh) throw new Error("Failed to create shader");
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) ?? "Riso shader compile error");
    }
    return sh;
  };
  const prog = gl.createProgram();
  if (!prog) throw new Error("Failed to create program");
  const vs = compile(gl.VERTEX_SHADER, VERT);
  const fs = compile(gl.FRAGMENT_SHADER, buildFrag(libs));
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) ?? "Riso program link error");
  }
  const makeTex = (unit) => {
    const tex = gl.createTexture();
    if (!tex) throw new Error("Failed to create texture");
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    return tex;
  };
  const texSource = makeTex(0);
  const texMask = makeTex(1);
  const texType = makeTex(2);
  const typeCanvas = document.createElement("canvas");
  let fallback = createDemoSourceCanvas(768, 768, 0);
  let customSource = null;
  let customMask = null;
  let lastHeadline = null;
  let lastTypeSize = "";
  let lastMaskRef = null;
  let disposed = false;
  const loc = {
    size: gl.getUniformLocation(prog, "uSize"),
    source: gl.getUniformLocation(prog, "uSource"),
    mask: gl.getUniformLocation(prog, "uMask"),
    type: gl.getUniformLocation(prog, "uType"),
    hasMask: gl.getUniformLocation(prog, "uHasMask"),
    useMask: gl.getUniformLocation(prog, "uUseMask"),
    invert: gl.getUniformLocation(prog, "uInvert"),
    stage: gl.getUniformLocation(prog, "uStage"),
    paper: gl.getUniformLocation(prog, "uPaper"),
    ink1: gl.getUniformLocation(prog, "uInk1"),
    ink2: gl.getUniformLocation(prog, "uInk2"),
    cell: gl.getUniformLocation(prog, "uCell"),
    dotGain: gl.getUniformLocation(prog, "uDotGain"),
    misregister: gl.getUniformLocation(prog, "uMisregister"),
    tooth: gl.getUniformLocation(prog, "uTooth"),
    contrast: gl.getUniformLocation(prog, "uContrast"),
    seed: gl.getUniformLocation(prog, "uSeed")
  };
  const upload = (tex, unit, img) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  };
  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, texMask);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
  return {
    kind: "webgl2-riso",
    stages: [...STAGES],
    setSource(src) {
      customSource = src;
    },
    setMask(mask) {
      customMask = mask;
      lastMaskRef = null;
    },
    render({ pass, stage, width, height, source, mask, text }) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      const srcImg = source ?? customSource ?? fallback;
      if (srcImg) upload(texSource, 0, srcImg);
      const activeMask = mask ?? customMask;
      const hasMask = Boolean(activeMask);
      if (activeMask && activeMask !== lastMaskRef) {
        upload(texMask, 1, activeMask);
        lastMaskRef = activeMask;
      }
      const slotHeadline = pass.resolved_slots.headline?.kind === "text" ? pass.resolved_slots.headline.text : void 0;
      const headline = slotHeadline ?? text ?? "";
      const sizeKey = `${canvas.width}x${canvas.height}`;
      if (headline !== lastHeadline || sizeKey !== lastTypeSize) {
        drawHeadlineCanvas(typeCanvas, headline, canvas.width, canvas.height);
        upload(texType, 2, typeCanvas);
        lastHeadline = headline;
        lastTypeSize = sizeKey;
      }
      const p = flatParamsFromPass(pass);
      const paper = hexToRgb01(String(p.paper ?? "#f5f0e2"));
      const ink1 = hexToRgb01(String(p.inkPrimary ?? "#1d41ba"));
      const ink2 = hexToRgb01(String(p.inkSecondary ?? "#e8452b"));
      const seedVec = seedToVec4Fn(String(p.seed ?? "riso"));
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(prog);
      gl.uniform2f(loc.size, canvas.width, canvas.height);
      gl.uniform1i(loc.source, 0);
      gl.uniform1i(loc.mask, 1);
      gl.uniform1i(loc.type, 2);
      gl.uniform1i(loc.hasMask, hasMask ? 1 : 0);
      gl.uniform1i(loc.useMask, p.useMask ? 1 : 0);
      gl.uniform1i(loc.invert, p.invertSource ? 1 : 0);
      const stageIdx = Math.max(0, STAGES.indexOf(stage ?? "final"));
      gl.uniform1i(loc.stage, stageIdx);
      gl.uniform3f(loc.paper, paper[0], paper[1], paper[2]);
      gl.uniform3f(loc.ink1, ink1[0], ink1[1], ink1[2]);
      gl.uniform3f(loc.ink2, ink2[0], ink2[1], ink2[2]);
      gl.uniform1f(loc.cell, Number(p.screenCell ?? 6));
      gl.uniform1f(loc.dotGain, Number(p.dotGain ?? 0.14));
      gl.uniform1f(loc.misregister, Number(p.misregister ?? 1.8));
      gl.uniform1f(loc.tooth, Number(p.tooth ?? 0.55));
      gl.uniform1f(loc.contrast, Number(p.contrast ?? 1.15));
      gl.uniform4f(loc.seed, seedVec[0], seedVec[1], seedVec[2], seedVec[3]);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      gl.deleteTexture(texSource);
      gl.deleteTexture(texMask);
      gl.deleteTexture(texType);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      fallback = null;
    }
  };
}

// src/runtime/pop-engine.ts
var VERT2 = `#version 300 es
void main() {
  gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0);
}`;
function buildFrag2(hash, noise) {
  return `#version 300 es
precision highp float;
precision highp int;
uniform vec2 uSize;
uniform vec3 uPaper, uInk;
uniform float uCells, uWobble, uOpen;
uniform vec4 uSeed;
uniform int uStage;
out vec4 outColor;
${hash}
${noise}
void main() {
  vec2 g = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y) / uSize.y * uCells;
  vec2 cell = floor(g);
  vec2 f = fract(g) - 0.5;
  float n = noise_value2(g * 3.0 + uSeed.zw * 311.0);
  if (uStage == 0) {
    outColor = vec4(vec3(n), 1.0);
    return;
  }
  float r = 0.42 * uOpen * (0.55 + 0.45 * hash_12(cell + floor(uSeed.xy * 997.0)));
  float w = uWobble * 0.12 * (n - 0.5);
  float px = uCells / uSize.y;
  float dotMask = 1.0 - smoothstep(-px, px, length(f) - r - w);
  outColor = vec4(mix(uPaper, uInk, dotMask), 1.0);
}`;
}
async function createPopCanvasEngine(canvas, seedToVec4Fn, onTrigger) {
  const libs = await loadShaderLibs(["hash.glsl", "noise.glsl"]);
  const gl = canvas.getContext("webgl2", { preserveDrawingBuffer: true, antialias: false });
  if (!gl) throw new Error("WebGL2 unavailable");
  const compile = (type, src) => {
    const sh = gl.createShader(type);
    if (!sh) throw new Error("Failed to create shader");
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) ?? "Pop shader compile error");
    }
    return sh;
  };
  const prog = gl.createProgram();
  if (!prog) throw new Error("Failed to create program");
  const vs = compile(gl.VERTEX_SHADER, VERT2);
  const fs = compile(gl.FRAGMENT_SHADER, buildFrag2(libs["hash.glsl"], libs["noise.glsl"]));
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) ?? "Pop program link error");
  }
  const loc = {
    size: gl.getUniformLocation(prog, "uSize"),
    paper: gl.getUniformLocation(prog, "uPaper"),
    ink: gl.getUniformLocation(prog, "uInk"),
    cells: gl.getUniformLocation(prog, "uCells"),
    wobble: gl.getUniformLocation(prog, "uWobble"),
    open: gl.getUniformLocation(prog, "uOpen"),
    seed: gl.getUniformLocation(prog, "uSeed"),
    stage: gl.getUniformLocation(prog, "uStage")
  };
  const onClick = () => onTrigger?.("tap");
  canvas.addEventListener("click", onClick);
  let disposed = false;
  return {
    kind: "webgl2-pop",
    stages: ["noise", "final"],
    render({ pass, stage, width, height }) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      const p = flatParamsFromPass(pass);
      const paper = hexToRgb01(String(p.paper ?? "#f4eedf"));
      const ink = hexToRgb01(String(p.ink ?? "#1f2326"));
      const seedVec = seedToVec4Fn(String(p.seed ?? "a1"));
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(prog);
      gl.uniform2f(loc.size, canvas.width, canvas.height);
      gl.uniform3fv(loc.paper, paper);
      gl.uniform3fv(loc.ink, ink);
      gl.uniform1f(loc.cells, Number(p.cells ?? 14));
      gl.uniform1f(loc.wobble, Number(p.wobble ?? 0.35));
      gl.uniform1f(loc.open, Number(p.open ?? 0));
      gl.uniform4f(loc.seed, seedVec[0], seedVec[1], seedVec[2], seedVec[3]);
      gl.uniform1i(loc.stage, stage === "noise" ? 0 : 1);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      canvas.removeEventListener("click", onClick);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      gl.deleteProgram(prog);
    }
  };
}

// src/runtime/poster-engine.ts
var DEFAULT_SETS = [
  ["look", "dial", "roll", "lock", "spice", "board", "canvas", "state"],
  ["turn", "tune", "try", "keep", "mix", "place", "draw", "move"]
];
function fnv1a32(str) {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}
function makeDice(seed) {
  let state = fnv1a32(`${seed}:accent`) || 2654435769;
  return () => {
    state = state + 1831565813 >>> 0;
    let t = Math.imul(state ^ state >>> 15, 1 | state);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}
function applyCase(word, casing) {
  if (!word) return "";
  if (casing === "upper") return word.toUpperCase();
  if (casing === "title") return word[0].toUpperCase() + word.slice(1).toLowerCase();
  return word.toLowerCase();
}
function createPosterCanvasEngine(canvas, onTrigger) {
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("2D context unavailable for Poster canvas");
  let disposed = false;
  const onClick = () => onTrigger?.("tap");
  canvas.addEventListener("click", onClick);
  return {
    kind: "plugin:poster-canvas/v1",
    stages: ["final"],
    render({ pass, width, height, text }) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      const p = flatParamsFromPass(pass);
      const paper = String(p.paper ?? "#f4f1ea");
      const ink = String(p.ink ?? "#1b1a1f");
      const accent = String(p.accent ?? "#e8452c");
      const columns = Math.max(1, Math.min(4, Math.round(Number(p.columns ?? 2))));
      const weight = Math.max(100, Math.min(900, Math.round(Number(p.weight ?? 800))));
      const tracking = Number(p.tracking ?? -0.03);
      const casing = String(p.casing ?? "upper");
      const rules = p.rules === void 0 ? true : Boolean(p.rules);
      const seed = String(p.seed ?? "a1");
      const wordSetIdx = Number(p.set ?? 0) >= 0.5 ? 1 : 0;
      const customWords = (text ?? "").split(/[,\n]+/).map((s) => s.trim()).filter(Boolean);
      const words = customWords.length > 0 ? customWords : DEFAULT_SETS[wordSetIdx];
      ctx.save();
      ctx.fillStyle = paper;
      ctx.fillRect(0, 0, rw, rh);
      const pad = Math.round(Math.min(rw, rh) * 0.065);
      const colGap = Math.round(pad * 0.6);
      const rows = Math.max(1, Math.ceil(words.length / columns));
      const innerW = Math.max(16, rw - pad * 2);
      const innerH = Math.max(16, rh - pad * 2);
      const cellW = (innerW - colGap * (columns - 1)) / columns;
      const cellH = innerH / rows;
      const rulePx = Math.max(1.5, Math.round(rw / 360));
      const nextRand = makeDice(seed);
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      for (let i = 0; i < words.length; i++) {
        const col = i % columns;
        const row = Math.floor(i / columns);
        const x = pad + col * (cellW + colGap);
        const y = pad + row * cellH;
        if (rules) {
          ctx.fillStyle = ink;
          ctx.fillRect(x, y, cellW, rulePx);
        }
        const label = applyCase(words[i], casing);
        const useAccent = nextRand() < 0.3;
        ctx.fillStyle = useAccent ? accent : ink;
        let fontSize = Math.min(cellH * 0.62, cellW * 0.42);
        const fontFamily = '"Geist", "Inter", -apple-system, BlinkMacSystemFont, sans-serif';
        ctx.font = `${weight} ${Math.round(fontSize)}px ${fontFamily}`;
        const letterExtra = tracking * fontSize * Math.max(0, label.length - 1);
        const measured = ctx.measureText(label).width + letterExtra;
        if (measured > cellW * 0.96 && measured > 0) {
          fontSize = fontSize * cellW * 0.96 / measured;
          ctx.font = `${weight} ${Math.max(10, Math.round(fontSize))}px ${fontFamily}`;
        }
        const midY = y + cellH * 0.54;
        if (Math.abs(tracking) < 2e-3) {
          ctx.fillText(label, x, midY);
        } else {
          let cursor = x;
          const stepExtra = tracking * fontSize;
          for (const ch of label) {
            ctx.fillText(ch, cursor, midY);
            cursor += ctx.measureText(ch).width + stepExtra;
          }
        }
      }
      ctx.restore();
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      canvas.removeEventListener("click", onClick);
    }
  };
}

// src/embed/render-canvas.ts
var readerModPromise = null;
async function loadReaderWasm() {
  if (!readerModPromise) {
    readerModPromise = (async () => {
      const url = "/render-reader/runtime_wasm.js";
      const mod = await import(
        /* @vite-ignore */
        url
      );
      await mod.default();
      return mod;
    })();
  }
  return readerModPromise;
}
function loadImage(dataUrl) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("Failed to decode bundled image asset"));
    img.src = dataUrl;
  });
}
async function createEngineForBundle(canvas, manifest, bundle, seedToVec4) {
  if (manifest.targets?.some((t) => t.backend === "plugin" && t.runtime === "poster-canvas/v1")) {
    return createPosterCanvasEngine(canvas);
  }
  const glsl = bundle.shaders?.[manifest.id]?.targets?.glsl_es300;
  if (glsl) {
    return createWgslCanvasEngine(canvas, glsl, { useSharedContext: true });
  }
  if (manifest.stages?.includes("separation")) {
    return createRisoCanvasEngine(canvas, seedToVec4);
  }
  return createPopCanvasEngine(canvas, seedToVec4);
}
var RenderCanvasElement = class extends HTMLElement {
  _canvas;
  _player = null;
  _engine = null;
  _source = null;
  _mask = null;
  _raf = null;
  _lastTs = 0;
  _ambient = 0;
  _calm = false;
  static get observedAttributes() {
    return ["calm"];
  }
  constructor() {
    super();
    const shadow = this.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    style.textContent = `
      :host { display: block; position: relative; width: 100%; height: 100%; overflow: hidden; }
      canvas { width: 100%; height: 100%; display: block; object-fit: contain; }
    `;
    this._canvas = document.createElement("canvas");
    shadow.append(style, this._canvas);
  }
  attributeChangedCallback(name, _oldVal, newVal) {
    if (name === "calm") {
      this._calm = newVal !== null && newVal !== "false";
      this._draw();
    }
  }
  disconnectedCallback() {
    if (this._raf !== null) cancelAnimationFrame(this._raf);
    this._raf = null;
    this._engine?.dispose?.();
    this._engine = null;
    this._player?.free();
    this._player = null;
  }
  async loadBundle(bundle) {
    const reader = await loadReaderWasm();
    this._engine?.dispose?.();
    this._player?.free();
    this._player = new reader.WasmRenderPlayer(JSON.stringify(bundle));
    const node = bundle.document.nodes[0];
    const manifest = bundle.modules[node.module];
    if (!manifest) throw new Error(`Missing module '${node.module}' in bundle`);
    this._source = null;
    this._mask = null;
    const slotAssets = bundle.slot_assets ?? {};
    const decodeSlot = async (slotName) => {
      const hash = slotAssets[slotName];
      const asset = hash ? bundle.assets?.[hash] : null;
      if (!asset?.data_base64) return null;
      return loadImage(`data:${asset.mime_type || "image/png"};base64,${asset.data_base64}`);
    };
    this._source = await decodeSlot("source");
    this._mask = await decodeSlot("mask");
    this._engine = await createEngineForBundle(this._canvas, manifest, bundle, reader.seedToVec4);
    if (this._source) this._engine.setSource?.(this._source);
    if (this._mask) this._engine.setMask?.(this._mask);
    this._draw();
    const tick = (now) => {
      const dt = this._lastTs > 0 ? Math.min(0.1, (now - this._lastTs) / 1e3) : 0.016;
      this._lastTs = now;
      if (!this._calm) this._ambient += dt;
      this._draw();
      this._raf = requestAnimationFrame(tick);
    };
    this._raf = requestAnimationFrame(tick);
  }
  getInterface() {
    if (!this._player) return null;
    return JSON.parse(this._player.getInterfaceJson());
  }
  setRoleColor(role, hex) {
    if (!this._player) return;
    this._player.setRoleColorJson(role, hex);
    this._draw();
  }
  _draw() {
    if (!this._player || !this._engine) return;
    const rect = this.getBoundingClientRect();
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(320, Math.round((rect.width || 640) * dpr));
    const h = Math.max(200, Math.round((rect.height || 400) * dpr));
    if (this._canvas.width !== w || this._canvas.height !== h) {
      this._canvas.width = w;
      this._canvas.height = h;
    }
    const plan = JSON.parse(
      this._player.tickJson(
        JSON.stringify({ width: w, height: h, backing_scale: dpr }),
        JSON.stringify({
          transition_secs: this._ambient,
          cue_clock: { mode: this._calm ? "paused" : "free_running", secs: this._ambient },
          ambient_secs: this._ambient,
          since_last_input_secs: 0,
          calm: this._calm
        })
      )
    );
    const pass = resolveBlendedPass(plan);
    if (pass) {
      this._engine.render({
        plan,
        pass,
        width: w,
        height: h,
        source: this._source,
        mask: this._mask
      });
    }
  }
};
if (!customElements.get("render-canvas")) {
  customElements.define("render-canvas", RenderCanvasElement);
}

// src/embed/embed-entry.ts
async function bootEmbed() {
  const el = document.getElementById("embed");
  const controls = document.getElementById("controls");
  const ifaceOut = document.getElementById("iface-out");
  if (!el || !controls || !ifaceOut) return;
  let bundle = null;
  try {
    const stored = localStorage.getItem("dotwork.embed.bundle") ?? localStorage.getItem("rm-v2-last-bundle") ?? sessionStorage.getItem("rm-v2-last-bundle");
    if (stored) bundle = JSON.parse(stored);
  } catch (err) {
    ifaceOut.textContent = `Stored bundle parse error: ${String(err)}`;
  }
  if (!bundle) {
    ifaceOut.textContent = "No exported .rlbundle found in localStorage. Click Embed from Dotwork Studio Design tab.";
    return;
  }
  await el.loadBundle(bundle);
  const iface = el.getInterface();
  ifaceOut.textContent = JSON.stringify(iface, null, 2);
  controls.innerHTML = "";
  for (const r of iface?.roles ?? []) {
    const lbl = document.createElement("label");
    lbl.textContent = `Role: ${r.role}`;
    const input = document.createElement("input");
    input.type = "color";
    input.value = r.role === "paper" ? "#f4efe4" : r.role === "accent" ? "#e8452c" : "#1d3fbb";
    input.addEventListener("input", () => el.setRoleColor(r.role, input.value));
    lbl.appendChild(input);
    controls.appendChild(lbl);
  }
  const calmBtn = document.createElement("button");
  let calm = false;
  calmBtn.textContent = "Calm Mode: Off";
  calmBtn.addEventListener("click", () => {
    calm = !calm;
    calmBtn.textContent = `Calm Mode: ${calm ? "On" : "Off"}`;
    el.setAttribute("calm", calm ? "true" : "false");
  });
  controls.appendChild(calmBtn);
}
void bootEmbed();

// Standalone strict TypeScript WebGL2 Riso Print engine (2-drum halftone + paper tooth + Core ML cutout + headline).
// ZERO v1 `core/evaluator.js` or `core/schema.js` imports — driven purely by Rust `EvaluatedPass` + `seedToVec4`.

import type { CanvasEngine, RenderFrameInput } from './types.js';
import { createDemoSourceCanvas, flatParamsFromPass, hexToRgb01, loadShaderLibs } from './utils.js';

const VERT = `#version 300 es
void main() {
  gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0);
}`;

const STAGES = ['source', 'separation', 'halftone', 'paper', 'final'] as const;

function buildFrag(libs: Record<string, string>): string {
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

${libs['hash.glsl']}
${libs['noise.glsl']}
${libs['color.glsl']}
${libs['halftone.glsl']}
${libs['paper.glsl']}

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

function drawHeadlineCanvas(canvas: HTMLCanvasElement, text: string, width: number, height: number): void {
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.clearRect(0, 0, width, height);
  const clean = text.trim();
  if (!clean) return;
  const pad = Math.round(Math.min(width, height) * 0.06);
  const size = Math.round(Math.min(width, height) * 0.068);
  ctx.fillStyle = '#000000';
  ctx.font = `700 ${size}px Georgia, "Times New Roman", serif`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'top';
  ctx.fillText(clean, Math.round(width * 0.5), pad, Math.round(width * 0.62));
}

export async function createRisoCanvasEngine(
  canvas: HTMLCanvasElement,
  seedToVec4Fn: (seed: string) => Float32Array | number[]
): Promise<CanvasEngine> {
  const libs = await loadShaderLibs(['hash.glsl', 'noise.glsl', 'color.glsl', 'halftone.glsl', 'paper.glsl']);
  const gl = canvas.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
  if (!gl) throw new Error('WebGL2 unavailable');

  const compile = (type: number, src: string): WebGLShader => {
    const sh = gl.createShader(type);
    if (!sh) throw new Error('Failed to create shader');
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) ?? 'Riso shader compile error');
    }
    return sh;
  };

  const prog = gl.createProgram();
  if (!prog) throw new Error('Failed to create program');
  const vs = compile(gl.VERTEX_SHADER, VERT);
  const fs = compile(gl.FRAGMENT_SHADER, buildFrag(libs));
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) ?? 'Riso program link error');
  }

  const makeTex = (unit: number): WebGLTexture => {
    const tex = gl.createTexture();
    if (!tex) throw new Error('Failed to create texture');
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
  const typeCanvas = document.createElement('canvas');
  let fallback: HTMLCanvasElement | null = createDemoSourceCanvas(768, 768, 0);
  let customSource: HTMLCanvasElement | HTMLImageElement | null = null;
  let customMask: HTMLCanvasElement | HTMLImageElement | null = null;
  let lastHeadline: string | null = null;
  let lastTypeSize = '';
  let lastMaskRef: HTMLCanvasElement | HTMLImageElement | null = null;
  let disposed = false;

  const loc = {
    size: gl.getUniformLocation(prog, 'uSize'),
    source: gl.getUniformLocation(prog, 'uSource'),
    mask: gl.getUniformLocation(prog, 'uMask'),
    type: gl.getUniformLocation(prog, 'uType'),
    hasMask: gl.getUniformLocation(prog, 'uHasMask'),
    useMask: gl.getUniformLocation(prog, 'uUseMask'),
    invert: gl.getUniformLocation(prog, 'uInvert'),
    stage: gl.getUniformLocation(prog, 'uStage'),
    paper: gl.getUniformLocation(prog, 'uPaper'),
    ink1: gl.getUniformLocation(prog, 'uInk1'),
    ink2: gl.getUniformLocation(prog, 'uInk2'),
    cell: gl.getUniformLocation(prog, 'uCell'),
    dotGain: gl.getUniformLocation(prog, 'uDotGain'),
    misregister: gl.getUniformLocation(prog, 'uMisregister'),
    tooth: gl.getUniformLocation(prog, 'uTooth'),
    contrast: gl.getUniformLocation(prog, 'uContrast'),
    seed: gl.getUniformLocation(prog, 'uSeed'),
  };

  const upload = (tex: WebGLTexture, unit: number, img: HTMLCanvasElement | HTMLImageElement) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  };

  // Seed 1x1 white mask
  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, texMask);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));

  return {
    kind: 'webgl2-riso',
    stages: [...STAGES],
    setSource(src) {
      customSource = src;
    },
    setMask(mask) {
      customMask = mask;
      lastMaskRef = null;
    },
    render({ pass, stage, width, height, source, mask, text }: RenderFrameInput) {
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

      const slotHeadline =
        pass.resolved_slots.headline?.kind === 'text' ? pass.resolved_slots.headline.text : undefined;
      const headline = slotHeadline ?? text ?? '';
      const sizeKey = `${canvas.width}x${canvas.height}`;
      if (headline !== lastHeadline || sizeKey !== lastTypeSize) {
        drawHeadlineCanvas(typeCanvas, headline, canvas.width, canvas.height);
        upload(texType, 2, typeCanvas);
        lastHeadline = headline;
        lastTypeSize = sizeKey;
      }

      const p = flatParamsFromPass(pass);
      const paper = hexToRgb01(String(p.paper ?? '#f5f0e2'));
      const ink1 = hexToRgb01(String(p.inkPrimary ?? '#1d41ba'));
      const ink2 = hexToRgb01(String(p.inkSecondary ?? '#e8452b'));
      const seedVec = seedToVec4Fn(String(p.seed ?? 'riso'));

      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(prog);
      gl.uniform2f(loc.size, canvas.width, canvas.height);
      gl.uniform1i(loc.source, 0);
      gl.uniform1i(loc.mask, 1);
      gl.uniform1i(loc.type, 2);
      gl.uniform1i(loc.hasMask, hasMask ? 1 : 0);
      gl.uniform1i(loc.useMask, p.useMask ? 1 : 0);
      gl.uniform1i(loc.invert, p.invertSource ? 1 : 0);
      const stageIdx = Math.max(0, STAGES.indexOf((stage ?? 'final') as (typeof STAGES)[number]));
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
    },
  };
}

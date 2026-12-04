// Standalone strict TypeScript WebGL2 LayerThing Pop engine.
// ZERO v1 `core/evaluator.js` or `core/schema.js` imports — driven purely by Rust `EvaluatedPass` + `seedToVec4`.

import type { CanvasEngine, RenderFrameInput } from './types.js';
import { flatParamsFromPass, hexToRgb01, loadShaderLibs } from './utils.js';

const VERT = `#version 300 es
void main() {
  gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0);
}`;

function buildFrag(hash: string, noise: string): string {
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

export async function createPopCanvasEngine(
  canvas: HTMLCanvasElement,
  seedToVec4Fn: (seed: string) => Float32Array | number[],
  onTrigger?: (inputId: string) => void
): Promise<CanvasEngine> {
  const libs = await loadShaderLibs(['hash.glsl', 'noise.glsl']);
  const gl = canvas.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
  if (!gl) throw new Error('WebGL2 unavailable');

  const compile = (type: number, src: string): WebGLShader => {
    const sh = gl.createShader(type);
    if (!sh) throw new Error('Failed to create shader');
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) ?? 'Pop shader compile error');
    }
    return sh;
  };

  const prog = gl.createProgram();
  if (!prog) throw new Error('Failed to create program');
  const vs = compile(gl.VERTEX_SHADER, VERT);
  const fs = compile(gl.FRAGMENT_SHADER, buildFrag(libs['hash.glsl'], libs['noise.glsl']));
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) ?? 'Pop program link error');
  }

  const loc = {
    size: gl.getUniformLocation(prog, 'uSize'),
    paper: gl.getUniformLocation(prog, 'uPaper'),
    ink: gl.getUniformLocation(prog, 'uInk'),
    cells: gl.getUniformLocation(prog, 'uCells'),
    wobble: gl.getUniformLocation(prog, 'uWobble'),
    open: gl.getUniformLocation(prog, 'uOpen'),
    seed: gl.getUniformLocation(prog, 'uSeed'),
    stage: gl.getUniformLocation(prog, 'uStage'),
  };

  const onClick = () => onTrigger?.('tap');
  canvas.addEventListener('click', onClick);
  let disposed = false;

  return {
    kind: 'webgl2-pop',
    stages: ['noise', 'final'],
    render({ pass, stage, width, height }: RenderFrameInput) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      const p = flatParamsFromPass(pass);
      const paper = hexToRgb01(String(p.paper ?? '#f4eedf'));
      const ink = hexToRgb01(String(p.ink ?? '#1f2326'));
      const seedVec = seedToVec4Fn(String(p.seed ?? 'a1'));

      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(prog);
      gl.uniform2f(loc.size, canvas.width, canvas.height);
      gl.uniform3fv(loc.paper, paper);
      gl.uniform3fv(loc.ink, ink);
      gl.uniform1f(loc.cells, Number(p.cells ?? 14));
      gl.uniform1f(loc.wobble, Number(p.wobble ?? 0.35));
      gl.uniform1f(loc.open, Number(p.open ?? 0.0));
      gl.uniform4f(loc.seed, seedVec[0], seedVec[1], seedVec[2], seedVec[3]);
      gl.uniform1i(loc.stage, stage === 'noise' ? 0 : 1);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      canvas.removeEventListener('click', onClick);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      gl.deleteProgram(prog);
    },
  };
}

// High-craft `defineShaderEngine()` sugar over `defineWebEngine({ surface: 'webgl2', sharedPool: true })`.
// Eliminates ~160 lines of boilerplate per custom shader wrapper (fullscreen-triangle VS, hex/rgb
// color parsing, smoothed hover/press/focus/ripple state, cached uniform locations, and automatic
// schema-arg + live-token binding) so an AI or human can author a mixed-media WebGL2 wrapper in
// ~40 lines of pure GLSL — with optional foreground overlay pass (`overlayFragment`) over real HTML!

import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import {
  defineWebEngine,
  type WebEngineFrameContext,
  type WebEngineLayerPlacement,
  type WebEngineScene,
} from './defineWebEngine.ts';
import type { EngineTargetSchema } from './schemaKit.ts';
import {
  getCachedUniformLocation,
  type SharedWebGl2Pool,
  type WebGlProgramCompiler,
} from './webglPool.ts';

export const DEFAULT_FULLSCREEN_VERTEX_SHADER = `#version 300 es
precision highp float;
const vec2 _DW_POS[3] = vec2[3](
  vec2(-1.0, -1.0),
  vec2( 3.0, -1.0),
  vec2(-1.0,  3.0)
);
out vec2 vUv;
void main() {
  vec2 p = _DW_POS[gl_VertexID];
  vUv = p * 0.5 + 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

export interface ShaderEngineInteractionState {
  hoverMix: number;
  pressMix: number;
  focusMix: number;
  rippleEnergy: number;
  pointerNx: number;
  pointerNy: number;
  lastPressed: boolean;
}

export type ShaderUniformValue = number | readonly number[];

export interface ShaderEngineSpec {
  targetId?: string;
  label?: string;
  schema: EngineTargetSchema;
  /** GLSL ES 3.00 fragment shader for the primary surface (`underlay` or `overlay`). */
  fragment: string;
  /** Optional custom GLSL ES 3.00 vertex shader (defaults to fullscreen triangle emitting `vUv`). */
  vertex?: string;
  /** Optional second GLSL ES 3.00 fragment shader rendered on Layer 2 (`overlay`, `pointer-events: none`) over HTML children. */
  overlayFragment?: string;
  /** Layer placement (defaults to `'both'` when `overlayFragment` is provided, otherwise `schema.layer ?? 'underlay'`). */
  layer?: WebEngineLayerPlacement;
  /** Bleed padding in CSS px (defaults to `schema.bleed ?? 0`). */
  bleed?: number;
  /** Share the page-global 1-context WebGL2 pool (default `true`). */
  sharedPool?: boolean;
  /** Optional WebGL2 pool override for tests. */
  webglPool?: SharedWebGl2Pool;
  /** Continuous animation loop (default `true`). */
  animate?: boolean;
  /** Optional per-frame extra uniform map (`{ uCustom: 0.5 }` or `{ uVec: [1, 2, 3] }`). */
  uniforms?: (
    frame: WebEngineFrameContext<ShaderEngineInteractionState>,
  ) => Record<string, ShaderUniformValue> | void;
  /** Optional per-frame hook for emitting scoped `frame.ui.emit(...)` events or custom logic. */
  onFrame?: (frame: WebEngineFrameContext<ShaderEngineInteractionState>) => void;
}

/** Parse CSS `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, or `rgba()` into linear `[r, g, b, a]` in `0..1`. */
export function parseCssColorRgba(
  raw: unknown,
  fallback: readonly [number, number, number, number] = [0.32, 1.0, 0.85, 1.0],
): [number, number, number, number] {
  if (typeof raw !== 'string') return [fallback[0], fallback[1], fallback[2], fallback[3]];
  const s = raw.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(s);
  if (hex) {
    const h = hex[1]!;
    if (h.length === 3 || h.length === 4) {
      return [
        parseInt(h[0]! + h[0]!, 16) / 255,
        parseInt(h[1]! + h[1]!, 16) / 255,
        parseInt(h[2]! + h[2]!, 16) / 255,
        h.length === 4 ? parseInt(h[3]! + h[3]!, 16) / 255 : 1,
      ];
    }
    return [
      parseInt(h.slice(0, 2), 16) / 255,
      parseInt(h.slice(2, 4), 16) / 255,
      parseInt(h.slice(4, 6), 16) / 255,
      h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1,
    ];
  }
  const rgb =
    /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)$/i.exec(
      s,
    );
  if (rgb) {
    return [
      Math.max(0, Math.min(1, Number(rgb[1]) / 255)),
      Math.max(0, Math.min(1, Number(rgb[2]) / 255)),
      Math.max(0, Math.min(1, Number(rgb[3]) / 255)),
      rgb[4] !== undefined ? Math.max(0, Math.min(1, Number(rgb[4]))) : 1,
    ];
  }
  return [fallback[0], fallback[1], fallback[2], fallback[3]];
}

function toUniformName(argName: string): string {
  if (!argName) return 'uValue';
  return `u${argName[0]!.toUpperCase()}${argName.slice(1)}`;
}

function setUniformValue(
  gl: WebGL2RenderingContext,
  program: WebGLProgram,
  name: string,
  value: ShaderUniformValue,
): void {
  const loc = getCachedUniformLocation(gl, program, name);
  if (!loc) return;
  if (typeof value === 'number') {
    gl.uniform1f?.(loc, Number.isFinite(value) ? value : 0);
    return;
  }
  if (value.length === 2) {
    gl.uniform2f?.(loc, value[0] ?? 0, value[1] ?? 0);
  } else if (value.length === 3) {
    gl.uniform3f?.(loc, value[0] ?? 0, value[1] ?? 0, value[2] ?? 0);
  } else if (value.length >= 4) {
    gl.uniform4f?.(loc, value[0] ?? 0, value[1] ?? 0, value[2] ?? 0, value[3] ?? 1);
  }
}

function resolvePrimaryNode(scene: WebEngineScene, schema: EngineTargetSchema) {
  for (const el of schema.elements ?? []) {
    const tag = (el.tag ?? el.name ?? '').trim();
    if (!tag) continue;
    const found = scene.firstTag(tag);
    if (found) return found;
  }
  return scene.nodes[0];
}

function bindStandardAndSchemaUniforms(
  gl: WebGL2RenderingContext,
  program: WebGLProgram,
  frame: WebEngineFrameContext<ShaderEngineInteractionState>,
  schema: EngineTargetSchema,
  extraUniforms?: Record<string, ShaderUniformValue> | void,
): void {
  const { width, height, dpr, time, scene, state, ui } = frame;
  const calm = ui.interaction.reducedMotion;

  setUniformValue(gl, program, 'uSize', [width, height]);
  setUniformValue(gl, program, 'uBleed', ui.box.bleed * dpr);
  setUniformValue(gl, program, 'uDpr', dpr);
  setUniformValue(gl, program, 'uTime', calm ? 0 : time);
  setUniformValue(gl, program, 'uPointer', [state.pointerNx, 1.0 - state.pointerNy]);
  setUniformValue(gl, program, 'uVelocity', [ui.pointer.vx, ui.pointer.vy]);
  setUniformValue(gl, program, 'uState', [
    state.hoverMix,
    state.pressMix,
    state.focusMix,
    calm ? 0 : state.rippleEnergy,
  ]);
  setUniformValue(gl, program, 'uReducedMotion', calm ? 1 : 0);

  // Bind up to 8 wrapped HTML child rects normalized to surface coordinates (`uChildCount`, `uChildRects[i]`)
  const childCountLoc = getCachedUniformLocation(gl, program, 'uChildCount');
  const maxChildren = Math.min(8, ui.children.length);
  if (childCountLoc) {
    gl.uniform1i?.(childCountLoc, maxChildren);
  }
  const innerW = Math.max(1, ui.box.width);
  const innerH = Math.max(1, ui.box.height);
  for (let i = 0; i < maxChildren; i += 1) {
    const ch = ui.children[i]!;
    setUniformValue(gl, program, `uChildRects[${i}]`, [
      ch.bounds.x / innerW,
      ch.bounds.y / innerH,
      ch.bounds.width / innerW,
      ch.bounds.height / innerH,
    ]);
  }

  // Auto-bind every arg declared in `schema.json` -> `u<PascalName>`
  const node = resolvePrimaryNode(scene, schema);
  for (const el of schema.elements ?? []) {
    for (const arg of el.args ?? []) {
      const uName = toUniformName(arg.name);
      const raw =
        ui.tokens[arg.name] ??
        scene.params[arg.name] ??
        node?.args[arg.name] ??
        scene.tokens[arg.name] ??
        arg.default;
      if (arg.type === 'color') {
        const rgba = parseCssColorRgba(raw, parseCssColorRgba(arg.default));
        setUniformValue(gl, program, uName, [rgba[0], rgba[1], rgba[2]]);
        setUniformValue(gl, program, `${uName}Rgba`, rgba);
      } else if (arg.type === 'boolean') {
        setUniformValue(gl, program, uName, raw ? 1 : 0);
      } else if (arg.type === 'vec2' && Array.isArray(raw)) {
        setUniformValue(gl, program, uName, [Number(raw[0]) || 0, Number(raw[1]) || 0]);
      } else if (
        arg.type === 'number' ||
        arg.type === 'length' ||
        arg.type === 'angle' ||
        typeof raw === 'number'
      ) {
        const n = typeof raw === 'number' && Number.isFinite(raw) ? raw : Number(arg.default ?? 0);
        setUniformValue(gl, program, uName, Number.isFinite(n) ? n : 0);
      }
    }
  }

  if (extraUniforms) {
    for (const [k, v] of Object.entries(extraUniforms)) {
      setUniformValue(gl, program, k, v);
    }
  }
}

/**
 * Define a pooled WebGL2 mixed-media shader wrapper in ~40 lines of GLSL.
 * Automatically binds `uSize`, `uBleed`, `uDpr`, `uTime`, `uPointer`, `uVelocity`, `uState`,
 * `uReducedMotion`, `uChildRects[0..7]`, and every typed arg from `schema.json`.
 */
export function defineShaderEngine(spec: ShaderEngineSpec): RenderEnginePlugin {
  const vertexSrc = spec.vertex ?? DEFAULT_FULLSCREEN_VERTEX_SHADER;
  const targetId = spec.targetId ?? spec.schema.id ?? spec.schema.target ?? 'custom/shader';
  const layer: WebEngineLayerPlacement =
    spec.layer ?? (spec.overlayFragment ? 'both' : (spec.schema.layer ?? 'underlay'));

  const drawPass = (
    gl: WebGL2RenderingContext,
    compileProgram: WebGlProgramCompiler,
    fragSrc: string,
    cacheKey: string,
    frame: WebEngineFrameContext<ShaderEngineInteractionState>,
    extraUniforms?: Record<string, ShaderUniformValue> | void,
  ) => {
    const program = compileProgram(vertexSrc, fragSrc, cacheKey);
    gl.useProgram(program);
    bindStandardAndSchemaUniforms(gl, program, frame, spec.schema, extraUniforms);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  return defineWebEngine<ShaderEngineInteractionState>({
    targetId: spec.targetId,
    label: spec.label,
    schema: spec.schema,
    surface: 'webgl2',
    layer,
    bleed: spec.bleed,
    sharedPool: spec.sharedPool ?? true,
    webglPool: spec.webglPool,
    animate: spec.animate ?? true,
    init() {
      return {
        hoverMix: 0,
        pressMix: 0,
        focusMix: 0,
        rippleEnergy: 0,
        pointerNx: 0.5,
        pointerNy: 0.5,
        lastPressed: false,
      };
    },
    render(frame) {
      const { gl, compileProgram, width, height, dt, scene, state, ui } = frame;
      if (width <= 0 || height <= 0) return;

      const viscosityRaw = Number(scene.params.viscosity ?? 0.45);
      const viscosity = Number.isFinite(viscosityRaw) ? Math.max(0, Math.min(1, viscosityRaw)) : 0.45;
      const step = Math.min(0.05, Math.max(0.008, dt || 1 / 60));
      const smooth = 1 - Math.exp(-step * (14 - viscosity * 7));

      const targetHover = ui.interaction.hovered || Boolean(scene.variants.hover) ? 1 : 0;
      const targetPress = ui.interaction.pressed || Boolean(scene.variants.press) ? 1 : 0;
      const targetFocus = ui.interaction.focusVisible || ui.interaction.focused ? 1 : 0;

      state.hoverMix += (targetHover - state.hoverMix) * smooth;
      state.pressMix += (targetPress - state.pressMix) * smooth;
      state.focusMix += (targetFocus - state.focusMix) * smooth;

      const speed = Math.hypot(ui.pointer.vx, ui.pointer.vy);
      const impulse = Math.min(1.5, speed / 900);
      state.rippleEnergy = Math.max(
        impulse,
        state.rippleEnergy * Math.exp(-step * (3.2 + viscosity * 3.0)),
      );

      if (ui.pointer.inside) {
        state.pointerNx += (ui.pointer.nx - state.pointerNx) * Math.min(1, smooth * 1.4);
        state.pointerNy += (ui.pointer.ny - state.pointerNy) * Math.min(1, smooth * 1.4);
      }

      if (frame.mode === 'preview' && ui.interaction.pressed && !state.lastPressed) {
        state.rippleEnergy = 1.25;
      }
      spec.onFrame?.(frame);
      state.lastPressed = ui.interaction.pressed;

      const extraUniforms = spec.uniforms?.(frame);

      if (gl) {
        drawPass(gl, compileProgram, spec.fragment, `${targetId}:main`, frame, extraUniforms);
      }
      if (spec.overlayFragment && frame.renderOverlay) {
        frame.renderOverlay((overlayGl, overlayCompile) => {
          drawPass(
            overlayGl,
            overlayCompile,
            spec.overlayFragment!,
            `${targetId}:overlay`,
            frame,
            extraUniforms,
          );
        });
      }
    },
    snapshot(state) {
      return { ...state };
    },
    restore(saved, state) {
      if (saved && typeof saved === 'object') {
        Object.assign(state, saved);
      }
    },
  });
}

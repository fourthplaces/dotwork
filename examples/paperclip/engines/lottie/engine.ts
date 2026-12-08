// Pure visual renderer + Design-mode manipulator for `custom/lottie`.
// Wall 24b pure: zero global keyboard listeners, zero AudioContext, zero setInterval.
// All interactive Preview playback & keyboard shortcuts live strictly in `./controller.ts`.

import {
  defineWebEngine,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import type { PcMutationOp, SelectionTransformGesture, SelectionTransformPlan } from '@dotwork/stage-protocol';
import pulseOrbJson from './animations/pulse-orb.json';
import rocketLaunchJson from './animations/rocket-launch.json';
import successCheckJson from './animations/success-check.json';
import musicEqualizerJson from './animations/music-equalizer.json';
import { lottieController, type LottiePreviewRuntime } from './controller.ts';
import {
  clamp,
  compileSceneToLottieDocument,
  decodeBase64Bytes,
  num,
  parseLottieJson,
  resolveFrameForTime,
  str,
  unpackDotLottie,
  type LottieEngineState,
  type LottieJson,
} from './model.ts';
import { computeCompTransform, renderLottieFrame } from './renderer.ts';
import schema from './schema.json';

function buildBundledPresets(): Record<string, LottieJson> {
  const out: Record<string, LottieJson> = {};
  const rawEntries: Array<[string, unknown]> = [
    ['rocket-launch', rocketLaunchJson],
    ['pulse-orb', pulseOrbJson],
    ['success-check', successCheckJson],
    ['music-equalizer', musicEqualizerJson],
  ];
  for (const [id, raw] of rawEntries) {
    const parsed = parseLottieJson(raw);
    if (parsed) out[id] = parsed;
  }
  return out;
}

function sceneSignature(scene: WebEngineScene, state: LottieEngineState): string {
  return JSON.stringify({
    nodes: scene.nodes,
    tokens: scene.tokens,
    drivers: scene.drivers,
    variants: scene.variants,
    params: scene.params,
    activeSrc: state.activeSrc,
    runtimeSrcOverride: state.runtimeSrcOverride,
    customName: state.customName,
    hasCustom: Boolean(state.customJson),
    extKeys: Object.keys(state.externalCache),
  });
}

function maybeFetchExternalLottie(src: string, state: LottieEngineState): void {
  if (!src || src === 'procedural' || state.loadedPresets[src]) return;
  if (state.externalCache[src] || state.externalPending[src] || state.externalErrors[src]) return;

  // Inline JSON string
  if (src.startsWith('{')) {
    const parsed = parseLottieJson(src);
    if (parsed) {
      state.externalCache[src] = parsed;
      state.sceneKey = '';
    }
    return;
  }

  // Inline data: URL (JSON or .lottie ZIP base64)
  if (src.startsWith('data:')) {
    const commaIdx = src.indexOf(',');
    if (commaIdx < 0) return;
    const header = src.slice(0, commaIdx).toLowerCase();
    const body = src.slice(commaIdx + 1);
    if (header.includes('json')) {
      try {
        const text = header.includes(';base64')
          ? new TextDecoder().decode(decodeBase64Bytes(body))
          : decodeURIComponent(body);
        const parsed = parseLottieJson(text);
        if (parsed) {
          state.externalCache[src] = parsed;
          state.sceneKey = '';
        }
      } catch (err) {
        state.externalErrors[src] = String(err);
      }
      return;
    }
    if (header.includes(';base64')) {
      let decoded: Uint8Array;
      try {
        decoded = decodeBase64Bytes(body);
      } catch (err) {
        state.externalErrors[src] = String(err);
        return;
      }
      state.externalPending[src] = true;
      void unpackDotLottie(decoded)
        .then((entries) => {
          delete state.externalPending[src];
          if (entries[0]) {
            state.externalCache[src] = entries[0].data;
            state.sceneKey = '';
            state.invalidate?.();
          } else {
            state.externalErrors[src] = 'No Lottie animation found in archive';
          }
        })
        .catch((err) => {
          delete state.externalPending[src];
          state.externalErrors[src] = String(err);
        });
    }
    return;
  }

  // HTTP / relative workspace URL
  if (typeof fetch !== 'function') return;
  if (!/^(?:https?:\/\/|\/|\.\/|\.\.\/)/.test(src)) return;
  const cleanSrcPath = src.split(/[?#]/)[0]?.toLowerCase() ?? '';
  state.externalPending[src] = true;
  void fetch(src)
    .then(async (res) => {
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      if (cleanSrcPath.endsWith('.lottie') || cleanSrcPath.endsWith('.zip')) {
        const buf = new Uint8Array(await res.arrayBuffer());
        const entries = await unpackDotLottie(buf);
        if (!entries[0]) throw new Error('Empty .lottie archive');
        state.externalCache[src] = entries[0].data;
      } else {
        const parsed = parseLottieJson(await res.text());
        if (!parsed) throw new Error('Invalid Lottie JSON');
        state.externalCache[src] = parsed;
      }
      delete state.externalPending[src];
      state.sceneKey = '';
      state.invalidate?.();
    })
    .catch((err) => {
      delete state.externalPending[src];
      state.externalErrors[src] = String(err);
    });
}

function syncStateFromScene(scene: WebEngineScene, state: LottieEngineState): void {
  const root = scene.firstTag('Lottie');
  const requestedSrc = str(
    root?.args.src ?? scene.params.src,
    scene.byTag('ShapeLayer').length > 0 ? 'procedural' : 'rocket-launch',
  );
  maybeFetchExternalLottie(requestedSrc, state);

  const key = sceneSignature(scene, state);
  if (key === state.sceneKey) return;
  state.sceneKey = key;
  state.compiled = compileSceneToLottieDocument(
    scene,
    state.loadedPresets,
    state.customJson,
    state.externalCache,
    state.runtimeSrcOverride,
  );
}

function makeSetArgOp(elementId: string, arg: string, value: number): PcMutationOp {
  return {
    op: 'setElementArg',
    elementId,
    arg,
    value: { kind: 'number', value: Math.round(value * 100) / 100 },
  } as unknown as PcMutationOp;
}

export const plugin = defineWebEngine<LottieEngineState, LottiePreviewRuntime>({
  schema,
  clockModel: 'scrubbable',
  animate: true,
  controller: lottieController,

  init(scene) {
    const loadedPresets = buildBundledPresets();
    const compiled = compileSceneToLottieDocument(scene, loadedPresets, null, {});
    const state: LottieEngineState = {
      compiled,
      loadedPresets,
      activeSrc: compiled.playback.src,
      runtimeSrcOverride: null,
      customJson: null,
      customName: null,
      loadedPackEntries: [],
      externalCache: {},
      externalPending: {},
      externalErrors: {},
      scrubTimeSeconds: null,
      lastFrame: compiled.json.ip,
      layerBounds: {},
      runtimeColorOverrides: {},
      runtimeHiddenLayers: {},
      runtimeProgressOverride: null,
      runtimePlayingOverride: null,
      runtimeSpeedOverride: null,
      runtimeLoopOverride: null,
      runtimeDirectionOverride: null,
      runtimeMarkerOverride: null,
      sceneKey: '',
    };
    syncStateFromScene(scene, state);
    return state;
  },

  onSceneUpdate(scene, state) {
    syncStateFromScene(scene, state);
  },

  onSeek(timeSeconds, scene, state) {
    syncStateFromScene(scene, state);
    state.scrubTimeSeconds = Math.max(0, timeSeconds);
  },

  onModeChange(_mode, scene, state) {
    syncStateFromScene(scene, state);
    state.scrubTimeSeconds = null;
  },

  render({ ctx2d, width, height, dpr, time, isScrubbed, mode, scene, state, runtime, invalidate }) {
    if (!ctx2d) return;
    state.invalidate = invalidate;
    syncStateFromScene(scene, state);

    const compiled = state.compiled;
    const doc = compiled.json;
    const pb = compiled.playback;

    let frame = doc.ip;
    if (isScrubbed) {
      // Deterministic Studio Motion Filmstrip or explicit `seek` timestamp
      const resolved = resolveFrameForTime(doc, time, {
        speed: pb.speed,
        loopMode: pb.loopMode,
        direction: pb.direction,
        marker: pb.marker,
      });
      frame = resolved.frame;
    } else if (mode === 'preview' && runtime) {
      frame = runtime.currentFrame;
    } else if (mode === 'preview') {
      const resolved = resolveFrameForTime(doc, time, {
        speed: pb.speed,
        loopMode: pb.loopMode,
        direction: pb.direction,
        marker: pb.marker,
      });
      frame = resolved.frame;
    } else {
      // Design mode: deterministic frame from `progress` prop or driver (0..1)
      const activeMarker = pb.marker
        ? (doc.markers ?? []).find((m) => m.cm.toLowerCase() === pb.marker.toLowerCase())
        : undefined;
      const segStart = activeMarker ? clamp(activeMarker.tm, doc.ip, doc.op - 1) : doc.ip;
      const segEnd = activeMarker
        ? clamp(activeMarker.tm + Math.max(1, activeMarker.dr), segStart + 1, doc.op)
        : doc.op;
      const p = state.runtimeProgressOverride ?? pb.progress;
      frame = segStart + clamp(p, 0, 1) * Math.max(1, segEnd - segStart);
    }

    state.lastFrame = frame;

    const result = renderLottieFrame(ctx2d, {
      compiled,
      frame,
      width,
      height,
      dpr,
      mode,
      runtimeColorOverrides: state.runtimeColorOverrides,
      runtimeHiddenLayers: state.runtimeHiddenLayers,
      onAssetReady: invalidate,
    });
    state.layerBounds = result.boundsBySourceId;
  },

  getNodeBounds(scene: WebEngineScene, state: LottieEngineState, viewport: WebEngineViewport) {
    syncStateFromScene(scene, state);
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {
      ...state.layerBounds,
    };
    const doc = state.compiled.json;
    const t = computeCompTransform(
      doc.w,
      doc.h,
      viewport.width,
      viewport.height,
      state.compiled.playback.fit,
    );

    // Ensure declarative ShapeLayer / TextLayer nodes always have crisp bounds even before first paint
    for (const node of scene.byTag('ShapeLayer')) {
      if (out[node.sourceId]) continue;
      const cx = num(node.args.x, doc.w * 0.5);
      const cy = num(node.args.y, doc.h * 0.5);
      const r = num(node.args.radius, 60);
      const w = num(node.args.width, r * 2);
      const h = num(node.args.height, r * 2);
      out[node.sourceId] = {
        x: t.offsetX + (cx - w * 0.5) * t.scaleX,
        y: t.offsetY + (cy - h * 0.5) * t.scaleY,
        width: Math.max(16, w * t.scaleX),
        height: Math.max(16, h * t.scaleY),
      };
    }

    for (const node of scene.byTag('TextLayer')) {
      if (out[node.sourceId]) continue;
      const cx = num(node.args.x, doc.w * 0.5);
      const cy = num(node.args.y, doc.h * 0.82);
      const sz = num(node.args.size, 28);
      const text = str(node.args.text ?? node.text, 'DOTWORK');
      const w = Math.max(sz * 2, text.length * sz * 0.62);
      const h = sz * 1.3;
      out[node.sourceId] = {
        x: t.offsetX + (cx - w * 0.5) * t.scaleX,
        y: t.offsetY + (cy - h * 0.5) * t.scaleY,
        width: Math.max(24, w * t.scaleX),
        height: Math.max(18, h * t.scaleY),
      };
    }

    return out;
  },

  describeNodeTransform(node: WebEngineNode) {
    if (node.tag === 'ShapeLayer') {
      return { canMove: true, canResizeBox: true, canScale: true };
    }
    if (node.tag === 'TextLayer' || node.tag === 'Layer') {
      return { canMove: true, canResizeBox: false, canScale: true };
    }
    return { canMove: false, canResizeBox: false, canScale: false };
  },

  planNodeTransform(
    gesture: SelectionTransformGesture,
    node: WebEngineNode,
    _scene: WebEngineScene,
    state: LottieEngineState,
    viewport: WebEngineViewport,
  ): SelectionTransformPlan | null {
    if (node.tag !== 'ShapeLayer' && node.tag !== 'TextLayer' && node.tag !== 'Layer') {
      return null;
    }
    const doc = state.compiled.json;
    const t = computeCompTransform(
      doc.w,
      doc.h,
      viewport.width,
      viewport.height,
      state.compiled.playback.fit,
    );
    const invSx = 1 / Math.max(0.01, t.scaleX);
    const invSy = 1 / Math.max(0.01, t.scaleY);

    if (gesture.kind === 'move' || gesture.kind === 'nudge') {
      const screenDx =
        gesture.kind === 'move'
          ? gesture.dxScreen
          : typeof gesture.dxPx === 'number'
            ? gesture.dxPx
            : gesture.dxNorm * viewport.width;
      const screenDy =
        gesture.kind === 'move'
          ? gesture.dyScreen
          : typeof gesture.dyPx === 'number'
            ? gesture.dyPx
            : gesture.dyNorm * viewport.height;
      const dx = screenDx * invSx;
      const dy = screenDy * invSy;
      const curX = num(node.args.x, doc.w * 0.5);
      const curY = num(node.args.y, doc.h * 0.5);
      const nextX = clamp(Math.round(curX + dx), -doc.w, doc.w * 2);
      const nextY = clamp(Math.round(curY + dy), -doc.h, doc.h * 2);
      return {
        kind: 'pcMutate',
        label: `Move ${node.name ?? node.tag}`,
        ops: [
          makeSetArgOp(node.sourceId, 'x', nextX),
          makeSetArgOp(node.sourceId, 'y', nextY),
        ],
      };
    }

    if (gesture.kind === 'resizeBox' && node.tag === 'ShapeLayer') {
      const nextW = Math.max(12, Math.round(gesture.nextBox.width * invSx));
      const nextH = Math.max(12, Math.round(gesture.nextBox.height * invSy));
      const nextCx = Math.round((gesture.nextBox.x + gesture.nextBox.width * 0.5 - t.offsetX) * invSx);
      const nextCy = Math.round((gesture.nextBox.y + gesture.nextBox.height * 0.5 - t.offsetY) * invSy);
      const shapeKind = str(node.args.shape, 'ellipse').toLowerCase();
      const ops: PcMutationOp[] = [
        makeSetArgOp(node.sourceId, 'x', nextCx),
        makeSetArgOp(node.sourceId, 'y', nextCy),
      ];
      if (shapeKind === 'star' || shapeKind === 'polygon' || shapeKind === 'heart' || shapeKind === 'bolt' || shapeKind === 'check') {
        ops.push(makeSetArgOp(node.sourceId, 'radius', Math.max(8, Math.round(Math.min(nextW, nextH) * 0.5))));
      } else {
        ops.push(makeSetArgOp(node.sourceId, 'width', nextW));
        ops.push(makeSetArgOp(node.sourceId, 'height', nextH));
      }
      return {
        kind: 'pcMutate',
        label: `Resize ${node.name ?? node.tag}`,
        ops,
      };
    }

    if (gesture.kind === 'scale') {
      const ratio = Number.isFinite(gesture.scaleRatio) && gesture.scaleRatio > 0 ? gesture.scaleRatio : 1;
      if (node.tag === 'TextLayer') {
        const curSize = num(node.args.size, 28);
        const nextSize = clamp(Math.round(curSize * ratio), 8, 256);
        return {
          kind: 'pcMutate',
          label: `Scale ${node.name ?? node.tag}`,
          ops: [makeSetArgOp(node.sourceId, 'size', nextSize)],
        };
      }
      if (node.tag === 'ShapeLayer') {
        const shapeKind = str(node.args.shape, 'ellipse').toLowerCase();
        if (shapeKind === 'star' || shapeKind === 'polygon' || shapeKind === 'heart' || shapeKind === 'bolt' || shapeKind === 'check') {
          const curR = num(node.args.radius, 48);
          return {
            kind: 'pcMutate',
            label: `Scale ${node.name ?? node.tag}`,
            ops: [makeSetArgOp(node.sourceId, 'radius', clamp(Math.round(curR * ratio), 8, doc.w))],
          };
        }
        const curW = num(node.args.width, 120);
        const curH = num(node.args.height, 120);
        return {
          kind: 'pcMutate',
          label: `Scale ${node.name ?? node.tag}`,
          ops: [
            makeSetArgOp(node.sourceId, 'width', clamp(Math.round(curW * ratio), 12, doc.w * 2)),
            makeSetArgOp(node.sourceId, 'height', clamp(Math.round(curH * ratio), 12, doc.h * 2)),
          ],
        };
      }
    }

    return null;
  },

  getGizmos(nodeId, scene, state) {
    const target =
      scene.byTag('ShapeLayer').find((n) => n.sourceId === nodeId || n.id === nodeId || n.name === nodeId) ??
      scene.byTag('TextLayer').find((n) => n.sourceId === nodeId || n.id === nodeId || n.name === nodeId);
    if (!target) return [];
    const doc = state.compiled.json;
    const nx = clamp(num(target.args.x, doc.w * 0.5) / Math.max(1, doc.w), 0, 1);
    const ny = clamp(num(target.args.y, doc.h * 0.5) / Math.max(1, doc.h), 0, 1);
    return [
      {
        kind: 'translate-2d',
        id: `${target.sourceId}:pos`,
        x: nx,
        y: ny,
        label: target.name ?? target.tag,
      },
    ];
  },

  snapshot(state) {
    return {
      activeSrc: state.activeSrc,
      runtimeSrcOverride: state.runtimeSrcOverride,
      customJson: state.customJson,
      customName: state.customName,
      lastFrame: state.lastFrame,
      runtimeColorOverrides: { ...state.runtimeColorOverrides },
      runtimeHiddenLayers: { ...state.runtimeHiddenLayers },
      runtimeProgressOverride: state.runtimeProgressOverride,
      runtimePlayingOverride: state.runtimePlayingOverride,
      runtimeSpeedOverride: state.runtimeSpeedOverride,
      runtimeLoopOverride: state.runtimeLoopOverride,
      runtimeDirectionOverride: state.runtimeDirectionOverride,
      runtimeMarkerOverride: state.runtimeMarkerOverride,
    };
  },

  restore(saved, state) {
    if (!saved || typeof saved !== 'object') return;
    const prev = saved as Partial<LottieEngineState>;
    if (typeof prev.activeSrc === 'string') state.activeSrc = prev.activeSrc;
    if (prev.runtimeSrcOverride !== undefined) state.runtimeSrcOverride = prev.runtimeSrcOverride;
    if (prev.customJson) state.customJson = prev.customJson;
    if (typeof prev.customName === 'string' || prev.customName === null) {
      state.customName = prev.customName ?? null;
    }
    if (typeof prev.lastFrame === 'number') state.lastFrame = prev.lastFrame;
    if (prev.runtimeColorOverrides) state.runtimeColorOverrides = { ...prev.runtimeColorOverrides };
    if (prev.runtimeHiddenLayers) state.runtimeHiddenLayers = { ...prev.runtimeHiddenLayers };
    if (prev.runtimeProgressOverride !== undefined) state.runtimeProgressOverride = prev.runtimeProgressOverride;
    if (prev.runtimePlayingOverride !== undefined) state.runtimePlayingOverride = prev.runtimePlayingOverride;
    if (prev.runtimeSpeedOverride !== undefined) state.runtimeSpeedOverride = prev.runtimeSpeedOverride;
    if (prev.runtimeLoopOverride !== undefined) state.runtimeLoopOverride = prev.runtimeLoopOverride;
    if (prev.runtimeDirectionOverride !== undefined) state.runtimeDirectionOverride = prev.runtimeDirectionOverride;
    if (prev.runtimeMarkerOverride !== undefined) state.runtimeMarkerOverride = prev.runtimeMarkerOverride;
    state.sceneKey = '';
  },
});

export default plugin;

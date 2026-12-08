// Pure visual renderer + Design-mode manipulator for `custom/lottie`.
// Wall 24b pure: zero global keyboard listeners, zero AudioContext, zero setInterval.
// All interactive Preview playback & keyboard shortcuts live strictly in `./controller.ts`.

import {
  defineWebEngine,
  type WebEngineDropSource,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import type {
  DropActionSpec,
  DropSourceKind,
  EngineExportFormat,
  EngineExportResult,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
  LayerNode,
  PcMutationOp,
  PlaytestStateSnapshot,
  SelectionTransformGesture,
  SelectionTransformPlan,
} from '@dotwork/stage-protocol';
import pulseOrbJson from './animations/pulse-orb.json';
import rocketLaunchJson from './animations/rocket-launch.json';
import successCheckJson from './animations/success-check.json';
import musicEqualizerJson from './animations/music-equalizer.json';
import { lottieController, type LottiePreviewRuntime } from './controller.ts';
import {
  clamp,
  compileSceneToLottieDocument,
  decodeBase64Bytes,
  evalMulti,
  exportLottieJson,
  isLottieShapeTag,
  isLottieTextTag,
  LOTTIE_SHAPE_TAG_TO_KIND,
  makeLottieVirtualLayerId,
  matchesPattern,
  num,
  packDotLottie,
  parseLottieJson,
  parseLottieVirtualLayerId,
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

function collectAllNodes(nodes: WebEngineNode[], out: WebEngineNode[] = []): WebEngineNode[] {
  for (const n of nodes) {
    out.push(n);
    if (n.children.length > 0) collectAllNodes(n.children, out);
  }
  return out;
}

function syncStateFromScene(scene: WebEngineScene, state: LottieEngineState): void {
  const root = scene.firstTag('Lottie');
  const hasDrawable = collectAllNodes(scene.nodes).some(
    (n) => isLottieShapeTag(n.tag) || isLottieTextTag(n.tag),
  );
  const requestedSrc = str(
    root?.args.src ?? scene.params.src,
    hasDrawable ? 'procedural' : 'rocket-launch',
  );
  maybeFetchExternalLottie(requestedSrc, state);

  const key = sceneSignature(scene, state);
  if (key === state.sceneKey) return;
  const nextPcNodesKey = JSON.stringify(scene.nodes);
  const pcNodesChanged = state.pcNodesKey !== undefined && state.pcNodesKey !== nextPcNodesKey;
  state.pcNodesKey = nextPcNodesKey;
  state.sceneKey = key;
  if (pcNodesChanged) {
    // Reconcile transient runtime visibility/color caches whenever the `.pc` AST updates
    // (edits or Cmd+Z Undo) so declarative `<Layer>`/`<ColorSlot>` rules are never shadowed.
    state.runtimeHiddenLayers = {};
    state.runtimeColorOverrides = {};
  }
  state.compiled = compileSceneToLottieDocument(
    scene,
    state.loadedPresets,
    state.customJson,
    state.externalCache,
    state.runtimeSrcOverride,
  );
  if (Object.keys(state.dragBaseline).length === 0) {
    state.runtimeLayerTransforms = {};
  }
}

function wrapAngle180(deg: number): number {
  const wrapped = ((((deg + 180) % 360) + 360) % 360) - 180;
  return Math.round(wrapped * 10) / 10;
}

function makeSetArgOp(elementId: string, arg: string, value: number): PcMutationOp {
  return {
    op: 'setElementArg',
    elementId,
    arg,
    value: { kind: 'number', value: Math.round(value * 100) / 100 },
  } as unknown as PcMutationOp;
}

function makePcLiteralExpr(value: string | number | boolean): Record<string, unknown> {
  if (typeof value === 'boolean') return { kind: 'bool', value };
  if (typeof value === 'number') {
    return { kind: 'number', value: Math.round(value * 100) / 100 };
  }
  const trimmed = value.trim();
  const varMatch = trimmed.match(/^var\(([^)]+)\)$/);
  if (varMatch && varMatch[1]) {
    const segments = varMatch[1].trim().split('.').map((s) => s.trim()).filter(Boolean);
    if (segments.length > 0) return { kind: 'var', value: { segments } };
  }
  if (/^#[0-9a-fA-F]{3,8}$/.test(trimmed)) {
    return { kind: 'hexColor', value: trimmed };
  }
  return { kind: 'str', value };
}

function makeInsertElementOp(
  parentId: string,
  tag: string,
  args: Array<[string, string | number | boolean]>,
  name?: string | null,
): PcMutationOp {
  const id = `lottie-${tag.toLowerCase()}-${Math.random().toString(36).slice(2, 8)}`;
  return {
    op: 'insertChildElement',
    parentId,
    element: {
      id,
      tag,
      name: name ?? null,
      args: args.map(([k, v]) => [k, makePcLiteralExpr(v)]),
      styles: [],
      overrides: [],
      children: [],
    },
  } as unknown as PcMutationOp;
}

function findMatchingLayerNode(scene: WebEngineScene, layerName: string): WebEngineNode | null {
  for (const node of collectAllNodes(scene.nodes)) {
    if (node.tag !== 'Layer') continue;
    if (str(node.args.match, node.name ?? '') === layerName) return node;
  }
  return null;
}

function upsertLottieLayerOverride(
  scene: WebEngineScene,
  layerName: string,
  patch: Record<string, string | number | boolean>,
  mutate: (ops: PcMutationOp[], label?: string) => void,
  label: string,
): void {
  const root = scene.firstTag('Lottie');
  if (!root) return;
  const existing = findMatchingLayerNode(scene, layerName);
  if (existing) {
    const ops: PcMutationOp[] = Object.entries(patch).map(
      ([arg, value]) =>
        ({
          op: 'setElementArg',
          elementId: existing.sourceId,
          arg,
          value: makePcLiteralExpr(value),
        }) as unknown as PcMutationOp,
    );
    mutate(ops, label);
    return;
  }
  const args: Array<[string, string | number | boolean]> = [
    ['match', layerName],
    ...Object.entries(patch),
  ];
  mutate([makeInsertElementOp(root.sourceId, 'Layer', args)], label);
}

function resolveVirtualLayerEffectiveTransform(
  state: LottieEngineState,
  layerIndex: number,
  layerName: string,
): { x: number; y: number; scale: number; rotation: number } {
  const doc = state.compiled.json;
  const rawLayer = doc.layers[layerIndex];
  const basePos = rawLayer
    ? evalMulti(rawLayer.ks?.p, state.lastFrame, [doc.w * 0.5, doc.h * 0.5])
    : [doc.w * 0.5, doc.h * 0.5];
  const existingOv = state.compiled.layerOverrides.find((o) =>
    matchesPattern(rawLayer?.nm ?? layerName, o.match, layerIndex),
  );
  const liveOv = state.runtimeLayerTransforms[layerName];
  return {
    x: liveOv?.x ?? existingOv?.x ?? (basePos[0] ?? doc.w * 0.5),
    y: liveOv?.y ?? existingOv?.y ?? (basePos[1] ?? doc.h * 0.5),
    scale: liveOv?.scale ?? existingOv?.scale ?? 1,
    rotation: liveOv?.rotation ?? existingOv?.rotation ?? 0,
  };
}

function findMatchingColorSlotNode(scene: WebEngineScene, match: string): WebEngineNode | null {
  for (const node of collectAllNodes(scene.nodes)) {
    if (node.tag !== 'ColorSlot') continue;
    if (str(node.args.match, '') === match) return node;
  }
  return null;
}

export const LOTTIE_EXPORT_FORMATS: readonly EngineExportFormat[] = [
  {
    id: 'lottie-json',
    label: 'Lottie JSON',
    filename: 'animation.json',
    mimeType: 'application/json',
    language: 'json',
  },
  {
    id: 'dotlottie',
    label: '.lottie Archive',
    filename: 'animation.lottie',
    mimeType: 'application/zip',
    language: 'json',
    binary: true,
  },
  {
    id: 'mount-embed',
    label: 'Embed (<Mount>)',
    filename: 'embed.pc',
    mimeType: 'text/plain',
    language: 'tsx',
  },
];

export const plugin = defineWebEngine<LottieEngineState, LottiePreviewRuntime>({
  schema,
  clockModel: 'scrubbable',
  animate: true,
  controller: lottieController,
  exportFormats: LOTTIE_EXPORT_FORMATS,

  onExportArtifact(
    formatId: string,
    scene: WebEngineScene,
    state: LottieEngineState,
  ): EngineExportResult | null {
    const baseName =
      (state.customName ?? state.compiled.json.nm ?? state.compiled.playback.src ?? 'animation')
        .replace(/\.[^.]+$/, '')
        .replace(/[^a-zA-Z0-9_-]+/g, '-')
        .replace(/^-+|-+$/g, '') || 'animation';

    if (formatId === 'lottie-json') {
      return {
        filename: `${baseName}.json`,
        mimeType: 'application/json',
        language: 'json',
        text: exportLottieJson(
          state.compiled,
          state.runtimeColorOverrides,
          state.runtimeHiddenLayers,
        ),
      };
    }

    if (formatId === 'dotlottie') {
      const packed = packDotLottie(
        state.compiled,
        state.runtimeColorOverrides,
        state.runtimeHiddenLayers,
        baseName,
      );
      return {
        filename: packed.filename,
        mimeType: 'application/zip',
        language: 'json',
        bytes: packed.bytes,
        text: [
          `// dotLottie Archive: ${packed.filename} (${packed.bytes.byteLength.toLocaleString()} bytes)`,
          `// Contains manifest.json + animations/${baseName}.json with all live overrides baked in.`,
          `// Click "Download" above to save the binary .lottie file.`,
          '',
          packed.manifestJson,
        ].join('\n'),
      };
    }

    if (formatId === 'mount-embed') {
      const rootName = scene.firstTag('Lottie')?.name || 'LottieShowcase';
      return {
        filename: `${baseName}-embed.pc`,
        mimeType: 'text/plain',
        language: 'tsx',
        text: [
          `// 1. Mount directly inside any Paperclip HTML, SwiftUI, or Compose screen:`,
          `import "./engines/lottie/scene.pc" as anim`,
          ``,
          `div {`,
          `  style { width: 360px; height: 360px; border-radius: 16px; overflow: hidden; }`,
          `  anim.${rootName}(speed: ${state.compiled.playback.speed})`,
          `}`,
          ``,
          `// 2. Or ship the exported ${baseName}.json / ${baseName}.lottie in any standard Lottie player:`,
          `// <dotlottie-player src="/assets/${baseName}.lottie" autoplay loop />`,
        ].join('\n'),
      };
    }

    return null;
  },

  dropActions(kind: DropSourceKind): DropActionSpec[] {
    if (kind === 'json') {
      return [
        {
          id: 'load-lottie-json',
          label: 'Load Lottie JSON',
          description: 'Open this Bodymovin .json animation live on stage',
          defaultAction: true,
        },
      ];
    }
    if (kind === 'archive') {
      return [
        {
          id: 'load-dotlottie',
          label: 'Load .lottie Archive',
          description: 'Unpack and play this .lottie archive live on stage',
          defaultAction: true,
        },
      ];
    }
    return [];
  },

  async onDropAction(
    _actionId: string,
    source: WebEngineDropSource,
    _scene: WebEngineScene,
    state: LottieEngineState,
  ) {
    const filename = source.filename ?? 'dropped.lottie';
    let parsed: LottieJson | null = null;
    if (source.text) {
      parsed = parseLottieJson(source.text);
    } else if (source.bytes) {
      const lower = filename.toLowerCase();
      if (lower.endsWith('.lottie') || lower.endsWith('.zip') || source.kind === 'archive') {
        const entries = await unpackDotLottie(source.bytes);
        if (entries.length > 0 && entries[0]) {
          state.loadedPackEntries = entries;
          parsed = entries[0].data;
        }
      } else {
        try {
          parsed = parseLottieJson(new TextDecoder().decode(source.bytes));
        } catch {
          parsed = null;
        }
      }
    }
    if (!parsed) return;
    state.customJson = parsed;
    state.customName = filename;
    state.runtimeSrcOverride = null;
    state.runtimeColorOverrides = {};
    state.runtimeHiddenLayers = {};
    state.runtimeMarkerOverride = null;
    state.sceneKey = '';
  },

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
      runtimeLayerTransforms: {},
      dragBaseline: {},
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
    const clamped = Math.max(0, timeSeconds);
    state.scrubTimeSeconds = clamped;
    const dur = Math.max(0.001, state.compiled.durationSeconds);
    state.runtimeProgressOverride = clamp((clamped % dur) / dur, 0, 1);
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
    const effectiveMarker = state.runtimeMarkerOverride !== null ? state.runtimeMarkerOverride : pb.marker;

    let frame = doc.ip;
    if (isScrubbed) {
      // Deterministic Studio Motion Filmstrip or explicit `seek` timestamp (composition-absolute seconds)
      const resolved = resolveFrameForTime(doc, time, {
        speed: pb.speed,
        loopMode: pb.loopMode,
        direction: pb.direction,
        marker: '',
      });
      frame = resolved.frame;
    } else if (mode === 'preview' && runtime) {
      frame = runtime.currentFrame;
    } else if (mode === 'preview') {
      const resolved = resolveFrameForTime(doc, time, {
        speed: pb.speed,
        loopMode: pb.loopMode,
        direction: pb.direction,
        marker: effectiveMarker,
      });
      frame = resolved.frame;
    } else {
      // Design mode: deterministic frame from `progress` prop or driver (0..1)
      const activeMarker = effectiveMarker
        ? (doc.markers ?? []).find((m) => m.cm.toLowerCase() === effectiveMarker.toLowerCase())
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
      runtimeLayerTransforms: state.runtimeLayerTransforms,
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

    // Ensure declarative Lottie shape & text nodes always have crisp bounds even before first paint
    for (const node of collectAllNodes(scene.nodes)) {
      if (out[node.sourceId]) continue;
      if (isLottieShapeTag(node.tag)) {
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
      } else if (isLottieTextTag(node.tag)) {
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
    }

    return out;
  },

  describeNodeTransform(node: WebEngineNode) {
    const rotationDeg = num(node.args.rotation, 0);
    if (isLottieShapeTag(node.tag)) {
      return { canMove: true, canResizeBox: node.tag !== 'Path', canScale: true, canRotate: true, rotationDeg };
    }
    if (isLottieTextTag(node.tag) || node.tag === 'Layer') {
      return { canMove: true, canResizeBox: false, canScale: true, canRotate: true, rotationDeg };
    }
    return { canMove: false, canResizeBox: false, canScale: false, canRotate: false };
  },

  planNodeTransform(
    gesture: SelectionTransformGesture,
    node: WebEngineNode,
    _scene: WebEngineScene,
    state: LottieEngineState,
    viewport: WebEngineViewport,
  ): SelectionTransformPlan | null {
    const isShape = isLottieShapeTag(node.tag);
    const isText = isLottieTextTag(node.tag);
    const isLayerOverride = node.tag === 'Layer';
    if (!isShape && !isText && !isLayerOverride) {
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
    const zoom = Math.max(0.1, viewport.zoom ?? 1);
    const invSx = 1 / Math.max(0.01, t.scaleX);
    const invSy = 1 / Math.max(0.01, t.scaleY);

    if (gesture.kind === 'move' || gesture.kind === 'nudge') {
      if (gesture.kind === 'move' && gesture.phase !== 'end') {
        return null;
      }
      const worldDx =
        gesture.kind === 'move'
          ? gesture.dxScreen / zoom
          : typeof gesture.dxPx === 'number'
            ? gesture.dxPx
            : gesture.dxNorm * viewport.width;
      const worldDy =
        gesture.kind === 'move'
          ? gesture.dyScreen / zoom
          : typeof gesture.dyPx === 'number'
            ? gesture.dyPx
            : gesture.dyNorm * viewport.height;
      const dx = worldDx * invSx;
      const dy = worldDy * invSy;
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

    if (gesture.kind === 'rotate') {
      if (gesture.phase !== 'end') return null;
      const curRot = num(node.args.rotation, 0);
      const nextRot = wrapAngle180(
        curRot + (Number.isFinite(gesture.deltaDeg) ? gesture.deltaDeg : 0),
      );
      return {
        kind: 'pcMutate',
        label: `Rotate ${node.name ?? node.tag}`,
        ops: [makeSetArgOp(node.sourceId, 'rotation', nextRot)],
      };
    }

    if (gesture.kind === 'resizeBox' && isShape) {
      if (gesture.phase !== 'end') return null;
      const nextW = Math.max(12, Math.round(gesture.nextBox.width * invSx));
      const nextH = Math.max(12, Math.round(gesture.nextBox.height * invSy));
      const nextCx = Math.round((gesture.nextBox.x + gesture.nextBox.width * 0.5 - t.offsetX) * invSx);
      const nextCy = Math.round((gesture.nextBox.y + gesture.nextBox.height * 0.5 - t.offsetY) * invSy);
      const shapeKind =
        LOTTIE_SHAPE_TAG_TO_KIND[node.tag] ?? str(node.args.shape, 'ellipse').toLowerCase();
      const ops: PcMutationOp[] = [
        makeSetArgOp(node.sourceId, 'x', nextCx),
        makeSetArgOp(node.sourceId, 'y', nextCy),
      ];
      if (
        shapeKind === 'star' ||
        shapeKind === 'polygon' ||
        shapeKind === 'heart' ||
        shapeKind === 'bolt' ||
        shapeKind === 'check'
      ) {
        ops.push(makeSetArgOp(node.sourceId, 'radius', Math.max(8, Math.round(Math.min(nextW, nextH) * 0.5))));
      } else if (shapeKind !== 'path') {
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
      if (gesture.phase !== 'end') return null;
      const ratio = Number.isFinite(gesture.scaleRatio) && gesture.scaleRatio > 0 ? gesture.scaleRatio : 1;
      if (isLayerOverride) {
        const curScale = num(node.args.scale, 1);
        return {
          kind: 'pcMutate',
          label: `Scale ${node.name ?? node.tag}`,
          ops: [makeSetArgOp(node.sourceId, 'scale', clamp(curScale * ratio, 0.05, 4.0))],
        };
      }
      if (isText) {
        const curSize = num(node.args.size, 28);
        const nextSize = clamp(Math.round(curSize * ratio), 8, 256);
        return {
          kind: 'pcMutate',
          label: `Scale ${node.name ?? node.tag}`,
          ops: [makeSetArgOp(node.sourceId, 'size', nextSize)],
        };
      }
      if (isShape) {
        const shapeKind =
          LOTTIE_SHAPE_TAG_TO_KIND[node.tag] ?? str(node.args.shape, 'ellipse').toLowerCase();
        if (shapeKind === 'path') {
          const curScale = num(node.args.scale, 1);
          return {
            kind: 'pcMutate',
            label: `Scale ${node.name ?? node.tag}`,
            ops: [makeSetArgOp(node.sourceId, 'scale', clamp(curScale * ratio, 0.05, 4.0))],
          };
        }
        if (
          shapeKind === 'star' ||
          shapeKind === 'polygon' ||
          shapeKind === 'heart' ||
          shapeKind === 'bolt' ||
          shapeKind === 'check'
        ) {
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
    const target = collectAllNodes(scene.nodes).find(
      (n) =>
        (isLottieShapeTag(n.tag) || isLottieTextTag(n.tag)) &&
        (n.sourceId === nodeId || n.id === nodeId || n.name === nodeId),
    );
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

  getLayers(scene: WebEngineScene, state: LottieEngineState, viewport: WebEngineViewport): LayerNode[] {
    const root = scene.firstTag('Lottie');
    const parentId = root?.sourceId ?? null;
    const vw = Math.max(1, viewport.width);
    const vh = Math.max(1, viewport.height);
    const out: LayerNode[] = [];

    for (const layer of state.compiled.layers) {
      // Skip declarative `.pc` layers (they already live in the AST tree)
      if (layer.sourceId) continue;
      // Skip layers explicitly replaced (`replace: true`) by a declarative `.pc` shape
      const existingOv = state.compiled.layerOverrides.find((o) =>
        matchesPattern(layer.name, o.match, layer.index),
      );
      if (existingOv?.replace === true) continue;

      const vid = makeLottieVirtualLayerId(layer.index, layer.name);
      const box = state.layerBounds[vid] ?? (existingOv ? state.layerBounds[existingOv.sourceId] : undefined);
      const hidden =
        !layer.visible ||
        existingOv?.visible === false ||
        Boolean(state.runtimeHiddenLayers[layer.name]) ||
        Boolean(state.runtimeHiddenLayers[String(layer.index)]);
      const eff = resolveVirtualLayerEffectiveTransform(state, layer.index, layer.name);
      const liveTx = state.runtimeLayerTransforms[layer.name];
      const hasOverrides = Boolean(
        existingOv ||
          (liveTx && Object.keys(liveTx).length > 0) ||
          state.runtimeHiddenLayers[layer.name] === true,
      );

      out.push({
        id: vid,
        parentId,
        name: layer.name,
        kind: layer.type === 5 ? 'text' : 'element',
        badge: layer.typeLabel,
        color: layer.colors[0] ?? null,
        hidden,
        toggleable: true,
        virtual: true,
        modified: hasOverrides,
        rotationDeg: eff.rotation,
        transformCaps: {
          canMove: true,
          canScale: true,
          canRotate: true,
        },
        ...(box
          ? {
              normRect: {
                x: clamp(box.x / vw, 0, 1),
                y: clamp(box.y / vh, 0, 1),
                width: clamp(box.width / vw, 0, 1),
                height: clamp(box.height / vh, 0, 1),
              },
            }
          : {}),
        meta: {
          layerIndex: layer.index,
          layerName: layer.name,
          layerType: layer.typeLabel,
          colors: layer.colors,
          inFrame: layer.inFrame,
          outFrame: layer.outFrame,
          source: state.customName ?? state.compiled.playback.src,
        },
      });
    }
    return out;
  },

  onToggleLayer(
    layerId: string,
    scene: WebEngineScene,
    state: LottieEngineState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) {
    const parsed = parseLottieVirtualLayerId(layerId);
    if (!parsed) return;
    const summary = state.compiled.layers[parsed.index];
    const currentlyHidden =
      (summary ? !summary.visible : false) ||
      Boolean(state.runtimeHiddenLayers[parsed.name]) ||
      Boolean(state.runtimeHiddenLayers[String(parsed.index)]);
    const nextHidden = !currentlyHidden;
    delete state.runtimeHiddenLayers[String(parsed.index)];
    if (nextHidden) state.runtimeHiddenLayers[parsed.name] = true;
    else delete state.runtimeHiddenLayers[parsed.name];

    const root = scene.firstTag('Lottie');
    if (!root) return;
    const existing = findMatchingLayerNode(scene, parsed.name);
    if (existing) {
      mutate(
        [
          {
            op: 'setElementArg',
            elementId: existing.sourceId,
            arg: 'visible',
            value: makePcLiteralExpr(!nextHidden),
          } as unknown as PcMutationOp,
        ],
        `${nextHidden ? 'Hide' : 'Show'} ${parsed.name}`,
      );
    } else {
      mutate(
        [
          makeInsertElementOp(root.sourceId, 'Layer', [
            ['match', parsed.name],
            ['visible', !nextHidden],
          ]),
        ],
        `${nextHidden ? 'Hide' : 'Show'} ${parsed.name}`,
      );
    }
  },

  onInspectLayer(
    layerId: string,
    _scene: WebEngineScene,
    state: LottieEngineState,
  ): InspectorSection[] {
    const parsed = parseLottieVirtualLayerId(layerId);
    if (!parsed) return [];
    const summary = state.compiled.layers[parsed.index];
    if (!summary) return [];

    const hidden =
      !summary.visible ||
      Boolean(state.runtimeHiddenLayers[summary.name]) ||
      Boolean(state.runtimeHiddenLayers[String(summary.index)]);

    const layerControls: InspectorControlSpec[] = [
      {
        kind: 'toggle',
        id: 'vlayer.visible',
        label: 'Visible',
        value: !hidden,
      },
    ];

    const colors = summary.colors.slice(0, 4);
    colors.forEach((hex, idx) => {
      const liveHex = state.runtimeColorOverrides[hex] ?? hex;
      layerControls.push({
        kind: 'color',
        id: `vlayer.color.${idx}`,
        label: colors.length === 1 ? 'Color' : `Color ${idx + 1}`,
        value: liveHex,
        supportsTokenRef: true,
      });
    });

    const eff = resolveVirtualLayerEffectiveTransform(state, summary.index, summary.name);
    const doc = state.compiled.json;

    const sections: InspectorSection[] = [
      {
        id: `lottie.vlayer.${summary.index}`,
        title: summary.name,
        scope: 'entity',
        tab: 'design',
        targetId: layerId,
        summary: `${summary.typeLabel} · f${Math.round(summary.inFrame)}–${Math.round(summary.outFrame)}`,
        controls: layerControls,
      },
      {
        id: `lottie.vlayer.transform.${summary.index}`,
        title: 'Transform',
        scope: 'entity',
        tab: 'design',
        targetId: layerId,
        controls: [
          {
            kind: 'number',
            id: 'vlayer.x',
            label: 'X',
            prefix: 'X',
            rowGroup: 'pos',
            value: Math.round(eff.x * 10) / 10,
            min: -doc.w,
            max: doc.w * 2,
            step: 2,
          },
          {
            kind: 'number',
            id: 'vlayer.y',
            label: 'Y',
            prefix: 'Y',
            rowGroup: 'pos',
            value: Math.round(eff.y * 10) / 10,
            min: -doc.h,
            max: doc.h * 2,
            step: 2,
          },
          {
            kind: 'slider',
            id: 'vlayer.scale',
            label: 'Scale',
            value: Math.round(eff.scale * 100) / 100,
            min: 0.05,
            max: 4.0,
            step: 0.05,
            unit: '×',
          },
          {
            kind: 'angle',
            id: 'vlayer.rotation',
            label: 'Rotate',
            value: Math.round(eff.rotation * 10) / 10,
            step: 1,
          },
        ],
      },
      {
        id: `lottie.vlayer.promote.${summary.index}`,
        title: 'Direct & Promote',
        scope: 'entity',
        tab: 'design',
        targetId: layerId,
        controls: [
          {
            kind: 'action',
            id: 'vlayer.promote',
            label: 'Promote Layer to .pc',
          },
          {
            kind: 'action',
            id: 'vlayer.replace',
            label: 'Replace with Editable Shape',
            accent: true,
          },
        ],
      },
    ];
    return sections;
  },

  onLayerControl(
    layerId: string,
    controlId: string,
    value: InspectorControlValue,
    scene: WebEngineScene,
    state: LottieEngineState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ): boolean {
    const parsed = parseLottieVirtualLayerId(layerId);
    if (!parsed) return false;
    const summary = state.compiled.layers[parsed.index];
    if (!summary) return false;
    const root = scene.firstTag('Lottie');

    if (controlId === 'vlayer.visible' && typeof value === 'boolean') {
      delete state.runtimeHiddenLayers[String(parsed.index)];
      if (!value) state.runtimeHiddenLayers[summary.name] = true;
      else delete state.runtimeHiddenLayers[summary.name];
      if (root) {
        const existing = findMatchingLayerNode(scene, summary.name);
        if (existing) {
          mutate(
            [
              {
                op: 'setElementArg',
                elementId: existing.sourceId,
                arg: 'visible',
                value: makePcLiteralExpr(value),
              } as unknown as PcMutationOp,
            ],
            `${value ? 'Show' : 'Hide'} ${summary.name}`,
          );
        } else {
          mutate(
            [
              makeInsertElementOp(root.sourceId, 'Layer', [
                ['match', summary.name],
                ['visible', value],
              ]),
            ],
            `${value ? 'Show' : 'Hide'} ${summary.name}`,
          );
        }
      }
      return true;
    }

    if (controlId.startsWith('vlayer.color.') && typeof value === 'string') {
      const idx = Number(controlId.slice('vlayer.color.'.length));
      const origHex = summary.colors[idx];
      if (!origHex) return false;
      const trimmed = value.trim();
      if (!trimmed.startsWith('var(')) {
        state.runtimeColorOverrides[origHex] = trimmed;
      }
      if (root) {
        const existingSlot = findMatchingColorSlotNode(scene, origHex);
        if (existingSlot) {
          mutate(
            [
              {
                op: 'setElementArg',
                elementId: existingSlot.sourceId,
                arg: 'color',
                value: makePcLiteralExpr(trimmed),
              } as unknown as PcMutationOp,
            ],
            `Recolor ${summary.name}`,
          );
        } else {
          mutate(
            [
              makeInsertElementOp(root.sourceId, 'ColorSlot', [
                ['match', origHex],
                ['color', trimmed],
              ]),
            ],
            `Recolor ${summary.name}`,
          );
        }
      }
      return true;
    }

    if (
      (controlId === 'vlayer.x' ||
        controlId === 'vlayer.y' ||
        controlId === 'vlayer.scale' ||
        controlId === 'vlayer.rotation') &&
      typeof value === 'number' &&
      Number.isFinite(value)
    ) {
      const prop = controlId.slice('vlayer.'.length) as 'x' | 'y' | 'scale' | 'rotation';
      const nextVal =
        prop === 'scale'
          ? Math.round(clamp(value, 0.05, 4.0) * 100) / 100
          : Math.round(value * 10) / 10;
      state.runtimeLayerTransforms[summary.name] = {
        ...(state.runtimeLayerTransforms[summary.name] ?? {}),
        [prop]: nextVal,
      };
      upsertLottieLayerOverride(
        scene,
        summary.name,
        { [prop]: nextVal },
        mutate,
        `Update ${summary.name} ${prop}`,
      );
      return true;
    }

    if (controlId === 'vlayer.promote' && root) {
      const existing = findMatchingLayerNode(scene, summary.name);
      if (!existing) {
        mutate(
          [
            makeInsertElementOp(root.sourceId, 'Layer', [
              ['match', summary.name],
              ['visible', true],
            ]),
          ],
          `Promote ${summary.name} to .pc`,
        );
      }
      return true;
    }

    if (controlId === 'vlayer.replace' && root) {
      const doc = state.compiled.json;
      const cx = Math.round(doc.w * 0.5);
      const cy = Math.round(doc.h * 0.5);
      const fill = summary.colors[0] ?? '#52ffd8';
      state.runtimeHiddenLayers[summary.name] = true;
      const ops: PcMutationOp[] = [];
      const existing = findMatchingLayerNode(scene, summary.name);
      if (existing) {
        ops.push({
          op: 'setElementArg',
          elementId: existing.sourceId,
          arg: 'replace',
          value: makePcLiteralExpr(true),
        } as unknown as PcMutationOp);
      } else {
        ops.push(
          makeInsertElementOp(root.sourceId, 'Layer', [
            ['match', summary.name],
            ['replace', true],
          ]),
        );
      }
      ops.push(
        makeInsertElementOp(
          root.sourceId,
          'Ellipse',
          [
            ['x', cx],
            ['y', cy],
            ['width', Math.round(doc.w * 0.28)],
            ['height', Math.round(doc.h * 0.28)],
            ['fill', fill],
            ['motion', 'pulse'],
          ],
          summary.name.replace(/[^a-zA-Z0-9_]+/g, '_').replace(/^(\d)/, '_$1') || 'ReplacedLayer',
        ),
      );
      mutate(ops, `Replace ${summary.name} with editable shape`);
      return true;
    }

    return false;
  },

  onLayerTransform(
    layerId: string,
    gesture: SelectionTransformGesture,
    scene: WebEngineScene,
    state: LottieEngineState,
    viewport: WebEngineViewport,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ): SelectionTransformPlan | null {
    const parsed = parseLottieVirtualLayerId(layerId);
    if (!parsed) return null;
    const summary = state.compiled.layers[parsed.index];
    if (!summary) return null;

    const doc = state.compiled.json;
    const t = computeCompTransform(
      doc.w,
      doc.h,
      viewport.width,
      viewport.height,
      state.compiled.playback.fit,
    );
    const zoom = Math.max(0.1, viewport.zoom ?? 1);
    const eff = resolveVirtualLayerEffectiveTransform(state, summary.index, summary.name);
    const baseKey = layerId;

    const setLive = (patch: { x?: number; y?: number; scale?: number; rotation?: number }) => {
      state.runtimeLayerTransforms[summary.name] = {
        ...(state.runtimeLayerTransforms[summary.name] ?? {}),
        ...patch,
      };
    };

    const cancelActiveGesture = () => {
      delete state.dragBaseline[baseKey];
      delete state.runtimeLayerTransforms[summary.name];
    };

    if (gesture.kind === 'move') {
      if (gesture.phase === 'cancel') {
        cancelActiveGesture();
        return null;
      }
      if (gesture.phase === 'start' || !state.dragBaseline[baseKey]) {
        state.dragBaseline[baseKey] = { ...eff };
      }
      const base = state.dragBaseline[baseKey]!;
      const invSx = 1 / Math.max(0.01, t.scaleX * zoom);
      const invSy = 1 / Math.max(0.01, t.scaleY * zoom);
      const nextX = clamp(Math.round((base.x + gesture.dxScreen * invSx) * 10) / 10, -doc.w, doc.w * 2);
      const nextY = clamp(Math.round((base.y + gesture.dyScreen * invSy) * 10) / 10, -doc.h, doc.h * 2);
      setLive({ x: nextX, y: nextY });
      if (gesture.phase === 'end') {
        delete state.dragBaseline[baseKey];
        upsertLottieLayerOverride(
          scene,
          summary.name,
          { x: nextX, y: nextY },
          mutate,
          `Move ${summary.name}`,
        );
      }
      return null;
    }

    if (gesture.kind === 'scale') {
      if (gesture.phase === 'cancel') {
        cancelActiveGesture();
        return null;
      }
      if (gesture.phase === 'start' || !state.dragBaseline[baseKey]) {
        state.dragBaseline[baseKey] = { ...eff };
      }
      const base = state.dragBaseline[baseKey]!;
      const ratio = Number.isFinite(gesture.scaleRatio) && gesture.scaleRatio > 0 ? gesture.scaleRatio : 1;
      const nextScale = Math.round(clamp(base.scale * ratio, 0.05, 4.0) * 100) / 100;
      setLive({ scale: nextScale });
      if (gesture.phase === 'end') {
        delete state.dragBaseline[baseKey];
        upsertLottieLayerOverride(
          scene,
          summary.name,
          { scale: nextScale },
          mutate,
          `Scale ${summary.name}`,
        );
      }
      return null;
    }

    if (gesture.kind === 'rotate') {
      if (gesture.phase === 'cancel') {
        cancelActiveGesture();
        return null;
      }
      if (gesture.phase === 'start' || !state.dragBaseline[baseKey]) {
        state.dragBaseline[baseKey] = { ...eff };
      }
      const base = state.dragBaseline[baseKey]!;
      const nextRotation = wrapAngle180(
        base.rotation + (Number.isFinite(gesture.deltaDeg) ? gesture.deltaDeg : 0),
      );
      setLive({ rotation: nextRotation });
      if (gesture.phase === 'end') {
        delete state.dragBaseline[baseKey];
        upsertLottieLayerOverride(
          scene,
          summary.name,
          { rotation: nextRotation },
          mutate,
          `Rotate ${summary.name}`,
        );
      }
      return null;
    }

    if (gesture.kind === 'nudge') {
      const dxPx = typeof gesture.dxPx === 'number' ? gesture.dxPx : gesture.dxNorm * viewport.width;
      const dyPx = typeof gesture.dyPx === 'number' ? gesture.dyPx : gesture.dyNorm * viewport.height;
      const nextX = clamp(
        Math.round((eff.x + dxPx / Math.max(0.01, t.scaleX)) * 10) / 10,
        -doc.w,
        doc.w * 2,
      );
      const nextY = clamp(
        Math.round((eff.y + dyPx / Math.max(0.01, t.scaleY)) * 10) / 10,
        -doc.h,
        doc.h * 2,
      );
      setLive({ x: nextX, y: nextY });
      upsertLottieLayerOverride(
        scene,
        summary.name,
        { x: nextX, y: nextY },
        mutate,
        `Nudge ${summary.name}`,
      );
      return null;
    }

    return null;
  },

  getPlaytestState(
    _scene: WebEngineScene,
    state: LottieEngineState,
  ): PlaytestStateSnapshot | null {
    const doc = state.compiled.json;
    const fps = Math.max(1, doc.fr || 60);
    const durationSeconds = Math.max(0.01, state.compiled.durationSeconds || (doc.op - doc.ip) / fps);
    const currentTimeSeconds =
      state.scrubTimeSeconds !== null
        ? clamp(state.scrubTimeSeconds, 0, durationSeconds)
        : clamp((state.lastFrame - doc.ip) / fps, 0, durationSeconds);
    const markers = state.compiled.markers ?? [];
    const activeMarker = state.runtimeMarkerOverride ?? state.compiled.playback.marker ?? '';
    const timeline = {
      durationSeconds,
      currentTimeSeconds,
      fps,
      markers: markers.map((m) => ({
        id: m.cm,
        label: m.cm,
        timeSeconds: clamp((m.tm - doc.ip) / fps, 0, durationSeconds),
        durationSeconds: Math.max(0, m.dr / fps),
        active: activeMarker === m.cm,
      })),
    };
    if (markers.length === 0) {
      return {
        scenes: [],
        activeSceneIndex: 0,
        cues: [],
        drivers: [],
        calm: false,
        supportsCutout: false,
        supportsExportBundle: false,
        variants: [],
        candidates: [],
        previewCandidateId: null,
        timeline,
      };
    }
    return {
      scenes: [],
      activeSceneIndex: 0,
      cues: [
        { id: '__all__', label: 'All', active: !activeMarker },
        ...markers.map((m) => ({
          id: m.cm,
          label: m.cm,
          active: activeMarker === m.cm,
        })),
      ],
      drivers: [],
      calm: false,
      supportsCutout: false,
      supportsExportBundle: false,
      variants: [],
      candidates: [],
      previewCandidateId: null,
      timeline,
    };
  },

  onFireCue(
    cueId: string,
    _scene: WebEngineScene,
    state: LottieEngineState,
  ) {
    if (cueId === '__all__') {
      state.runtimeMarkerOverride = '';
      state.runtimeProgressOverride = 0;
      state.scrubTimeSeconds = null;
      return;
    }
    const marker = (state.compiled.markers ?? []).find((m) => m.cm === cueId);
    if (!marker) return;
    state.runtimeMarkerOverride = marker.cm;
    state.runtimeProgressOverride = 0;
    state.scrubTimeSeconds = Math.max(0, marker.tm / Math.max(1, state.compiled.json.fr));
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
      runtimeLayerTransforms: { ...state.runtimeLayerTransforms },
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
    if (prev.runtimeLayerTransforms) {
      state.runtimeLayerTransforms = { ...prev.runtimeLayerTransforms };
    }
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

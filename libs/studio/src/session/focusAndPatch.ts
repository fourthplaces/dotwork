import type { PlaytestStateSnapshot, StageHost } from '@dotwork/stage-protocol';
import type { DotworkState } from '../app/state.ts';
import { selectInspectorSections, selectNodeDisplayLabel } from '../app/selectors.ts';
import {
  getStageTelemetrySnapshot,
  type StageTelemetrySnapshot,
} from '../app/telemetryBus.ts';
import { resolvePcNodeByRuntimeId } from './pcLayerTree.ts';
import { captureLivePcScreenMap } from './pcSelfHostHmr.ts';
import {
  filterDoodleStrokesForDoc,
  type DesignerPatch,
  type StudioFocus,
  type StudioRecentEdit,
} from './types.ts';

export function waitAnimationFrames(count = 2, maxWaitMs = 180): Promise<void> {
  return new Promise((resolve) => {
    let settled = false;
    let remaining = count;
    const finish = () => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve();
    };
    // Guard against backgrounded/occluded WebView rAF throttling (macOS WKWebView)
    const timer = setTimeout(finish, maxWaitMs);
    const step = () => {
      if (settled) return;
      remaining -= 1;
      if (remaining <= 0) finish();
      else requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
}

export function yieldToMainThread(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

export function captureCanvasPngAsync(canvas: HTMLCanvasElement): Promise<string | null> {
  if (canvas.width === 0 || canvas.height === 0) return Promise.resolve(null);
  if (typeof canvas.toBlob === 'function') {
    return new Promise((resolve) => {
      try {
        canvas.toBlob((blob) => {
          if (!blob) {
            try {
              resolve(canvas.toDataURL('image/png'));
            } catch {
              resolve(null);
            }
            return;
          }
          const reader = new FileReader();
          reader.onloadend = () => {
            resolve(typeof reader.result === 'string' ? reader.result : null);
          };
          reader.onerror = () => resolve(null);
          reader.readAsDataURL(blob);
        }, 'image/png');
      } catch {
        resolve(null);
      }
    });
  }
  try {
    return Promise.resolve(canvas.toDataURL('image/png'));
  } catch {
    return Promise.resolve(null);
  }
}

/** Pure, zero-DOM extraction of currently locked inspector control IDs. */
export function selectLockedParamSet(s: DotworkState): Set<string> {
  const locked = new Set<string>();
  for (const sec of selectInspectorSections(s)) {
    for (const ctrl of sec.controls) {
      if ('locked' in ctrl && ctrl.locked) {
        locked.add(ctrl.id);
      }
    }
  }
  return locked;
}

export function buildStudioFocus(
  s: DotworkState,
  recentEdits: StudioRecentEdit[] = [],
  extras?: {
    activePcPath?: string | null;
    cursor?: [number, number] | null;
    /**
     * When `false`, skips `captureLivePcScreenMap()` (which performs ~72 synchronous
     * `getBoundingClientRect()` DOM reads). Routine presence ticks pass `false`; explicit
     * user prompt/pin/feedback captures pass `true`.
     */
    includeLiveUi?: boolean;
    telemetry?: StageTelemetrySnapshot;
  },
): StudioFocus {
  const includeFullContext = extras?.includeLiveUi !== false;
  const activeCanvas =
    s.stage.canvases.find((c) => c.id === s.stage.activeCanvasId) ?? s.stage.canvases[0] ?? null;
  const layers: Array<Record<string, unknown>> = [];
  let selectedLayerId: string | null = null;
  let selectedLayerName: string | null = null;
  let selectedLayerMeta: Record<string, unknown> | null = null;
  for (const c of s.stage.canvases) {
    for (const l of c.layers ?? []) {
      if (l.selected) {
        selectedLayerId = l.id;
        selectedLayerName = l.name;
      }
      if (includeFullContext) {
        layers.push({
          canvasId: c.id,
          id: l.id,
          name: l.name,
          kind: l.kind,
          badge: l.badge ?? null,
          hidden: Boolean(l.hidden),
          selected: Boolean(l.selected),
        });
      }
    }
  }
  for (const rl of s.stage.runtimeLayers ?? []) {
    const isSelected = Boolean(rl.selected || (s.selection.entityId && rl.id === s.selection.entityId));
    if (isSelected) {
      selectedLayerId = rl.id;
      selectedLayerName = rl.name;
      selectedLayerMeta = rl.meta ?? null;
    }
    if (includeFullContext) {
      layers.push({
        canvasId: activeCanvas?.id ?? 'main',
        id: rl.id,
        parentId: rl.parentId ?? null,
        name: rl.name,
        kind: rl.kind,
        badge: rl.badge ?? null,
        color: rl.color ?? null,
        hidden: Boolean(rl.hidden),
        virtual: Boolean(rl.virtual),
        selected: isSelected,
        ...(rl.normRect ? { normRect: rl.normRect } : {}),
        ...(rl.meta ? { meta: rl.meta } : {}),
      });
    }
  }

  const resolveNodeFocusMeta = (
    selId: string,
  ): {
    sourceId: string;
    label: string;
    meta: Record<string, unknown>;
  } => {
    const pcNode = resolvePcNodeByRuntimeId(s.session.pcTree, selId, s.stage.sceneIndex);
    const runtimeLayer = s.stage.runtimeLayers?.find((rl) => rl.id === selId) ?? null;
    const inspected =
      s.stage.pcInspectedNode &&
      (s.stage.pcInspectedNode.virtId === selId ||
        s.stage.pcInspectedNode.sourceId === selId ||
        (pcNode && s.stage.pcInspectedNode.virtId === pcNode.virtId))
        ? s.stage.pcInspectedNode
        : null;
    const displayLabel = selectNodeDisplayLabel(s, selId) ?? runtimeLayer?.name ?? pcNode?.label ?? selId;

    let ownerComponentName: string | null = null;
    if (s.session.pcTree && pcNode) {
      const containsVirt = (
        node: NonNullable<DotworkState['session']['pcTree']>['nodes'][number],
        targetVirt: string,
      ): boolean => {
        if (node.virtId === targetVirt) return true;
        return (node.children ?? []).some((ch) => containsVirt(ch, targetVirt));
      };
      const ownerComp = s.session.pcTree.nodes.find(
        (n) => n.kind === 'component' && containsVirt(n, pcNode.virtId),
      );
      if (ownerComp?.label) ownerComponentName = ownerComp.label;
    }

    const sourceId = pcNode?.sourceId ?? inspected?.sourceId ?? selId;
    const qualifiedLabel =
      ownerComponentName && displayLabel && displayLabel !== ownerComponentName
        ? `${ownerComponentName} · ${displayLabel}`
        : displayLabel;
    const meta: Record<string, unknown> = {
      ...(runtimeLayer?.meta ?? {}),
      virtId: pcNode?.virtId ?? selId,
      sourceId,
      name: displayLabel,
      ...(pcNode?.tagType || inspected?.tag ? { tag: pcNode?.tagType ?? inspected?.tag } : {}),
      ...(pcNode?.kind || inspected?.kind || runtimeLayer?.kind
        ? { kind: pcNode?.kind ?? inspected?.kind ?? runtimeLayer?.kind }
        : {}),
      ...(ownerComponentName ? { ownerComponentName } : {}),
      ...(pcNode?.componentRef || inspected?.componentRef
        ? { componentRef: pcNode?.componentRef ?? inspected?.componentRef }
        : {}),
      ...(inspected?.sourceFile || pcNode?.sourceFile || extras?.activePcPath
        ? { sourceFile: inspected?.sourceFile ?? pcNode?.sourceFile ?? extras?.activePcPath }
        : {}),
      ...(inspected?.isReadOnly || pcNode?.isFallbackPreview ? { isReadOnly: true } : {}),
      ...(inspected?.slotInfo ? { slotInfo: inspected.slotInfo } : {}),
    };
    return { sourceId, label: qualifiedLabel, meta };
  };

  // Resolve Paperclip (HTML / SwiftUI / Compose / schema-driven) selected node so the server,
  // MCP tools (`session_brief` / `session_observe`), and AI Designer always know the exact
  // component, element name, tag, `sourceId`, `virtId`, and file for what the user selected.
  if (!selectedLayerName && s.selection.entityId) {
    const resolved = resolveNodeFocusMeta(s.selection.entityId);
    selectedLayerId = resolved.sourceId;
    selectedLayerName = resolved.label;
    selectedLayerMeta = resolved.meta;
  }

  // Multi-selection: resolve every selected node cleanly for multiplayer presence & 1-shot AI directing.
  const multiIds = s.selection.entityIds.length > 1 ? s.selection.entityIds : [];
  const selectedNodes: Array<Record<string, unknown>> =
    multiIds.length > 1 ? multiIds.map((id) => resolveNodeFocusMeta(id).meta) : [];
  if (multiIds.length > 1) {
    const names = selectedNodes
      .slice(0, 4)
      .map((m) => String(m.name ?? m.virtId ?? ''))
      .filter(Boolean);
    const suffix = selectedNodes.length > 4 ? `, +${selectedNodes.length - 4}` : '';
    selectedLayerName = `${selectedNodes.length} items: ${names.join(', ')}${suffix}`;
  }

  const lockedParams: string[] = [];
  const controls: Array<Record<string, unknown>> = [];
  if (includeFullContext) {
    for (const sec of selectInspectorSections(s)) {
      for (const ctrl of sec.controls) {
        if ('locked' in ctrl && ctrl.locked) {
          lockedParams.push(ctrl.id);
        }
        controls.push({
          section: sec.title,
          id: ctrl.id,
          label: ctrl.label,
          kind: ctrl.kind,
          value: 'value' in ctrl ? ctrl.value : undefined,
          min: 'min' in ctrl ? ctrl.min : undefined,
          max: 'max' in ctrl ? ctrl.max : undefined,
          options: 'options' in ctrl ? ctrl.options : undefined,
          locked: 'locked' in ctrl ? Boolean(ctrl.locked) : false,
        });
      }
    }
  } else {
    lockedParams.push(...selectLockedParamSet(s));
  }

  const activeVariant = s.stage.playtest?.variants?.find((v) => v.active);

  return {
    activeCanvasId: activeCanvas?.id ?? null,
    activeCanvasTitle: activeCanvas?.title ?? null,
    ...(extras?.activePcPath ? { activePcPath: extras.activePcPath } : {}),
    selectedLayerId,
    selectedLayerName,
    ...(selectedLayerMeta ? { selectedLayerMeta } : {}),
    selectedEntityId: s.selection.entityId ?? null,
    ...(multiIds.length > 1 ? { selectedEntityIds: multiIds } : {}),
    ...(selectedNodes.length > 1 ? { selectedNodes } : {}),
    focusedEntityId: s.selection.focusedEntityId ?? null,
    activeTab: s.workspace.rightPanelTab,
    activeStateLabel: activeVariant?.label ?? null,
    playback: {
      playing: s.stage.playing,
    },
    pin: s.selection.draftPin
      ? {
          x: s.selection.draftPin.x,
          y: s.selection.draftPin.y,
          ...(s.selection.draftPin.entityId ? { entityId: s.selection.draftPin.entityId } : {}),
          ...(s.selection.draftPin.entityName ? { entityName: s.selection.draftPin.entityName } : {}),
          ...(s.selection.draftPin.sourceId ? { sourceId: s.selection.draftPin.sourceId } : {}),
          ...(s.selection.draftPin.sourceFile ? { sourceFile: s.selection.draftPin.sourceFile } : {}),
        }
      : null,
    ...(extras?.cursor ? { cursor: extras.cursor } : {}),
    lockedParams,
    ...(s.session.fieldLocks.length > 0
      ? { lockedFields: s.session.fieldLocks.map((l) => l.path) }
      : {}),
    layers,
    controls,
    viewport: {
      x: s.canvas.transform.x,
      y: s.canvas.transform.y,
      width: s.canvas.size.width,
      height: s.canvas.size.height,
      zoom: s.canvas.transform.z,
    },
    perf: {
      fps: (extras?.telemetry ?? getStageTelemetrySnapshot()).fps || s.stage.fps,
      dotCount: (extras?.telemetry ?? getStageTelemetrySnapshot()).dotCount || s.stage.dotCount,
      entityCount: s.stage.entities.length,
      sceneIndex: s.stage.sceneIndex,
    },
    ...(includeFullContext && Object.keys(s.stage.rects).length > 0 ? { rects: s.stage.rects } : {}),
    ...(s.stage.progressText && !s.stage.loading ? { runtimeErrors: [s.stage.progressText] } : {}),
    ...(() => {
      if (s.session.doodlesDimmed) return {};
      const docStrokes = filterDoodleStrokesForDoc(
        s.session.doodleStrokes,
        s.session.activePcPath,
      ).filter((st) => st.points.length >= 2);
      if (docStrokes.length === 0) return {};
      const w = Math.max(1, s.canvas.size.width);
      const h = Math.max(1, s.canvas.size.height);
      const normPoint = ([x, y]: [number, number]): [number, number] => [
        Math.round(Math.max(0, Math.min(1, x / w)) * 1000) / 1000,
        Math.round(Math.max(0, Math.min(1, y / h)) * 1000) / 1000,
      ];
      const downsample = (pts: Array<[number, number]>, maxPts = 24): Array<[number, number]> => {
        if (pts.length <= maxPts) return pts;
        const out: Array<[number, number]> = [];
        const step = (pts.length - 1) / (maxPts - 1);
        for (let i = 0; i < maxPts; i += 1) {
          out.push(pts[Math.round(i * step)]!);
        }
        return out;
      };
      const doodles = docStrokes.slice(-16).map((st) => {
        const normPts = downsample(st.points).map(normPoint);
        let minX = 1;
        let minY = 1;
        let maxX = 0;
        let maxY = 0;
        for (const [nx, ny] of normPts) {
          if (nx < minX) minX = nx;
          if (ny < minY) minY = ny;
          if (nx > maxX) maxX = nx;
          if (ny > maxY) maxY = ny;
        }
        return {
          id: st.id,
          color: st.color,
          width: st.width,
          ...(st.targetLabel ? { targetLabel: st.targetLabel } : {}),
          bbox: {
            x: minX,
            y: minY,
            width: Math.round(Math.max(0, maxX - minX) * 1000) / 1000,
            height: Math.round(Math.max(0, maxY - minY) * 1000) / 1000,
          },
          points: normPts,
        };
      });
      const latest = doodles[doodles.length - 1]!;
      return { doodles, gesturePath: latest.points };
    })(),
    ...(recentEdits.length > 0 ? { recentEdits: recentEdits.slice(-12) } : {}),
    ...(extras?.includeLiveUi !== false
      ? (() => {
          const liveUi = captureLivePcScreenMap();
          return liveUi.length > 0 ? { liveUi } : {};
        })()
      : {}),
  };
}

export interface PatchPoliteness {
  lockedParams?: ReadonlySet<string>;
  draggingControls?: ReadonlySet<string>;
  heldParams?: Map<string, unknown>;
}

export function setContainsControl(set: ReadonlySet<string> | undefined, key: string): boolean {
  if (!set || set.size === 0) return false;
  if (set.has(key)) return true;
  const bare = key.includes('.') ? (key.split('.').pop() ?? key) : key;
  if (set.has(bare)) return true;
  for (const entry of set) {
    const entryBare = entry.includes('.') ? (entry.split('.').pop() ?? entry) : entry;
    if (entryBare === bare) return true;
  }
  return false;
}

export function applyPatchToHost(
  host: StageHost | null,
  patch: DesignerPatch | null | undefined,
  politeness?: PatchPoliteness,
): void {
  if (!host || !patch) return;
  if (patch.setScene && host.authoring?.setControl) {
    host.authoring.setControl('render.scene', patch.setScene);
  }
  if (patch.setRoles && host.authoring?.setControl) {
    for (const [role, hex] of Object.entries(patch.setRoles)) {
      const cid = `role.${role}`;
      if (setContainsControl(politeness?.lockedParams, cid)) continue;
      host.authoring.setControl(cid, hex);
    }
  }
  if (patch.setParams && host.authoring) {
    for (const [k, v] of Object.entries(patch.setParams)) {
      if (setContainsControl(politeness?.lockedParams, k)) {
        continue;
      }
      if (setContainsControl(politeness?.draggingControls, k)) {
        politeness?.heldParams?.set(k, v);
        continue;
      }
      if ((k.includes('.') || k.includes(':')) && host.authoring.setControl) {
        host.authoring.setControl(k, v as number | string | boolean);
      } else {
        host.authoring.setParam?.(k, v);
      }
    }
  }
  if (patch.fireCue) {
    host.send({ kind: 'fireCue', cueId: patch.fireCue });
  }
}

export type DerivedPlaytestPill = {
  id: string;
  label: string;
  kind: 'cue' | 'variant' | 'scene';
  active?: boolean;
  flashing?: boolean;
};

/**
 * Derive compact floating stage playtest pills from any engine's universal `PlaytestStateSnapshot`.
 * Returns an empty array when fewer than 2 interactive states/markers/cues exist (zero clutter).
 */
export function buildStagePlaytestPills(
  playtest: PlaytestStateSnapshot | null,
  lastCueFlash?: { cueId: string } | null,
  maxPills = 6,
): DerivedPlaytestPill[] {
  if (!playtest) return [];
  if (playtest.cues && playtest.cues.length >= 2) {
    return playtest.cues.slice(0, maxPills).map((cue) => ({
      id: cue.id,
      label: cue.label,
      kind: 'cue',
      active: Boolean(cue.active),
      flashing: lastCueFlash?.cueId === cue.id,
    }));
  }
  const nonEphemeralVariants = (playtest.variants ?? []).filter(
    (v) => v.lifecycle !== 'ephemeral',
  );
  if (nonEphemeralVariants.length >= 2) {
    return nonEphemeralVariants.slice(0, maxPills).map((v) => ({
      id: v.id,
      label: v.label,
      kind: 'variant',
      active: Boolean(v.active),
    }));
  }
  return [];
}

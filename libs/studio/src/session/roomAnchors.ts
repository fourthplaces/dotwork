// Pure spatial pin anchor builder & live world-coordinate resolver for Paperclip HTML canvases.
// Keeps canvas comment pins glued to their component/artboard across window resize, pan, zoom,
// and artboard drags, and falls back gracefully to `worldFallback` when an anchor is orphaned.

import type { Box } from '@dotwork/stage-protocol';
import type { PcGraphInterface, PcLayerNode, ThreadAnchor } from './types.ts';

type HtmlAnchor = Extract<ThreadAnchor, { surface: 'html' }>;

function entryComponentsOf(pcInterface: PcGraphInterface | null) {
  return (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );
}

/** Find the enclosing top-level component name for a nested `entityId` inside `pcTree`. */
function findEnclosingComponent(
  nodes: readonly PcLayerNode[] | null | undefined,
  entityId: string,
  enclosingComponent = '',
): { component: string; sourceId: string | null; sourceFile: string | null; label: string | null } | null {
  if (!nodes) return null;
  for (const node of nodes) {
    const nextComp = node.kind === 'component' ? node.label : enclosingComponent;
    if (node.virtId === entityId || node.sourceId === entityId) {
      return {
        component: nextComp,
        sourceId: node.sourceId ?? null,
        sourceFile: node.sourceFile ?? null,
        label: node.label ?? null,
      };
    }
    if (node.children && node.children.length > 0) {
      const found = findEnclosingComponent(node.children, entityId, nextComp);
      if (found) return found;
    }
  }
  return null;
}

function normalizePcFilePath(path?: string | null): string {
  return (path ?? '')
    .trim()
    .replace(/\\/g, '/')
    .replace(/^\/+/, '')
    .replace(/^pc\//, '');
}

/**
 * Build a durable surface-typed `ThreadAnchor` when a user drops a pin at `(worldX, worldY)`
 * on an infinite Paperclip HTML canvas, anchoring directly to the clicked element when available.
 */
export function buildHtmlPinAnchor(params: {
  worldX: number;
  worldY: number;
  entityId: string | null;
  rects: Record<string, Box>;
  pcInterface: PcGraphInterface | null;
  /** Active canvas entry `.pc` file where the pin was dropped (defaults to `pcInterface?.entry`). */
  entryFile?: string | null;
  sourceId?: string | null;
  sourceFile?: string | null;
  elementLabel?: string | null;
  targetBox?: Box | null;
  pcTree?: readonly PcLayerNode[] | null;
}): HtmlAnchor {
  const {
    worldX,
    worldY,
    entityId,
    rects,
    pcInterface,
    entryFile: explicitEntryFile,
    sourceId,
    sourceFile,
    elementLabel,
    targetBox,
    pcTree,
  } = params;
  const entryComps = entryComponentsOf(pcInterface);
  const entryFile = explicitEntryFile || pcInterface?.entry || '';

  // Helper: find the smallest top-level artboard frame containing `(worldX, worldY)`.
  const findContainingFrame = (): { key: string; box: Box } | null => {
    let bestKey: string | null = null;
    let bestBox: Box | null = null;
    let bestArea = Number.POSITIVE_INFINITY;
    for (const [key, box] of Object.entries(rects)) {
      if (!/^frame:\d+$/.test(key)) continue;
      if (
        worldX >= box.x &&
        worldX <= box.x + box.width &&
        worldY >= box.y &&
        worldY <= box.y + box.height
      ) {
        const area = Math.max(1, box.width * box.height);
        if (area < bestArea) {
          bestArea = area;
          bestKey = key;
          bestBox = box;
        }
      }
    }
    return bestKey && bestBox ? { key: bestKey, box: bestBox } : null;
  };

  // 1. Prefer the exact clicked element (from live hitTest or measured rects), otherwise fall back
  //    to the smallest artboard frame containing the point.
  let matchedKey: string | null = entityId ?? null;
  let anchorBox: Box | null =
    targetBox ?? (entityId && rects[entityId] ? rects[entityId]! : null);
  const containingFrame = findContainingFrame();
  if (!anchorBox && containingFrame) {
    if (!matchedKey) matchedKey = containingFrame.key;
    anchorBox = containingFrame.box;
  }

  // Always scope `anchor.file` to the active canvas entry page where the pin lives so
  // `selectVisiblePins` renders nested-instance pins on the board where they were dropped.
  // Preserve `sourceFile` separately when the pinned element is defined in an imported `.pc` file.
  let component = '';
  let file = entryFile || sourceFile || '';
  let resolvedSourceFile: string | null = sourceFile || null;
  let sourceIdHint: string | null = sourceId ?? null;
  let resolvedLabel: string | null = elementLabel ?? null;
  let localUv: [number, number] = [0.5, 0.5];

  if (anchorBox) {
    const u =
      anchorBox.width > 0
        ? Math.max(0, Math.min(1, (worldX - anchorBox.x) / anchorBox.width))
        : 0.5;
    const v =
      anchorBox.height > 0
        ? Math.max(0, Math.min(1, (worldY - anchorBox.y) / anchorBox.height))
        : 0.5;
    localUv = [Number(u.toFixed(4)), Number(v.toFixed(4))];
  }

  if (matchedKey) {
    const frameMatch = /^frame:(\d+)/.exec(matchedKey);
    if (frameMatch) {
      const comp = entryComps[Number(frameMatch[1])];
      if (comp) {
        component = comp.name;
        if (!file) file = comp.file || entryFile;
        if (!sourceIdHint) sourceIdHint = comp.rootSourceId ?? null;
        if (!resolvedLabel) resolvedLabel = comp.name;
      }
    }
    if ((!component || !sourceIdHint || !resolvedLabel) && pcTree) {
      const treeHit = findEnclosingComponent(pcTree, matchedKey);
      if (treeHit) {
        if (!component && treeHit.component) component = treeHit.component;
        if (!sourceIdHint && treeHit.sourceId) sourceIdHint = treeHit.sourceId;
        if (!resolvedSourceFile && treeHit.sourceFile) resolvedSourceFile = treeHit.sourceFile;
        if (!file && treeHit.sourceFile) file = treeHit.sourceFile;
        if (!resolvedLabel && treeHit.label) resolvedLabel = treeHit.label;
      }
    }
  }

  // For deep nested shadow elements inside imported component instances, resolve `component`
  // from the enclosing entry artboard frame so pins stay resilient across edits.
  if (!component && containingFrame) {
    const frameMatch = /^frame:(\d+)$/.exec(containingFrame.key);
    const comp = frameMatch ? entryComps[Number(frameMatch[1])] : undefined;
    if (comp) {
      component = comp.name;
      if (!file) file = comp.file || entryFile;
    }
  }

  const normFile = normalizePcFilePath(file);
  const normSource = normalizePcFilePath(resolvedSourceFile);
  const distinctSourceFile =
    resolvedSourceFile && normSource && normSource !== normFile ? resolvedSourceFile : null;

  return {
    surface: 'html',
    file,
    ...(distinctSourceFile ? { sourceFile: distinctSourceFile } : {}),
    component,
    sourceIdHint,
    instancePath: matchedKey,
    ...(resolvedLabel ? { elementLabel: resolvedLabel } : {}),
    localUv,
    worldFallback: [Math.round(worldX * 10) / 10, Math.round(worldY * 10) / 10],
    orphaned: false,
  };
}

/**
 * Resolve a stored HTML `ThreadAnchor` back into live infinite-canvas world coordinates using
 * the current measured `rects` and `pcInterface`.
 */
export function resolveHtmlPinWorldPosition(params: {
  anchor: HtmlAnchor;
  rects: Record<string, Box>;
  pcInterface: PcGraphInterface | null;
}): { worldX: number; worldY: number; orphaned: boolean } {
  const { anchor, rects, pcInterface } = params;
  const entryComps = entryComponentsOf(pcInterface);

  let box: Box | null = null;
  if (!anchor.orphaned) {
    // 1. Prefer the exact anchored element's live bounding box (`instancePath` = element virtId/runtimeId)
    //    so element-attached pins stay glued to that specific element as layout shifts.
    if (anchor.instancePath && rects[anchor.instancePath]) {
      box = rects[anchor.instancePath]!;
    }
    // 2. Otherwise fall back to the enclosing component's top-level artboard frame box.
    if (!box && anchor.component) {
      const idx = entryComps.findIndex(
        (c) =>
          c.name === anchor.component ||
          (anchor.sourceIdHint && c.rootSourceId === anchor.sourceIdHint),
      );
      if (idx >= 0 && rects[`frame:${idx}`]) {
        box = rects[`frame:${idx}`]!;
      }
    }
  }

  if (box) {
    return {
      worldX: box.x + anchor.localUv[0] * box.width,
      worldY: box.y + anchor.localUv[1] * box.height,
      orphaned: Boolean(anchor.orphaned),
    };
  }

  return {
    worldX: anchor.worldFallback[0],
    worldY: anchor.worldFallback[1],
    orphaned: Boolean(anchor.orphaned) || Boolean(anchor.component),
  };
}

export interface ThreadAnchorTarget {
  entityId: string | null;
  elementLabel: string | null;
  sourceId: string | null;
  sourceFile: string | null;
  component: string | null;
  localUv: [number, number] | null;
}

/** Target-agnostic projection of a Room `ThreadAnchor` to its attached element metadata. */
export function readThreadAnchorTarget(
  anchor?: ThreadAnchor | null,
): ThreadAnchorTarget | null {
  if (!anchor) return null;
  if ('file' in anchor) {
    return {
      entityId: anchor.instancePath ?? null,
      elementLabel: anchor.elementLabel ?? null,
      sourceId: anchor.sourceIdHint ?? null,
      sourceFile: anchor.sourceFile || anchor.file || null,
      component: anchor.component || null,
      localUv: anchor.localUv ?? null,
    };
  }
  return {
    entityId: anchor.entityId ?? null,
    elementLabel: anchor.elementLabel ?? null,
    sourceId: null,
    sourceFile: null,
    component: null,
    localUv: anchor.localUv ?? null,
  };
}

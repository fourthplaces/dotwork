// Pure spatial pin anchor builder & live world-coordinate resolver for Paperclip HTML canvases.
// Keeps canvas comment pins glued to their component/artboard across window resize, pan, zoom,
// and artboard drags, and falls back gracefully to `worldFallback` when an anchor is orphaned.

import type { Box } from '@dotwork/stage-protocol';
import type { PcGraphInterface, ThreadAnchor } from './types.ts';

type HtmlAnchor = Extract<ThreadAnchor, { surface: 'html' }>;

function entryComponentsOf(pcInterface: PcGraphInterface | null) {
  return (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );
}

/**
 * Build a durable surface-typed `ThreadAnchor` when a user drops a pin at `(worldX, worldY)`
 * on an infinite Paperclip HTML canvas.
 */
export function buildHtmlPinAnchor(params: {
  worldX: number;
  worldY: number;
  entityId: string | null;
  rects: Record<string, Box>;
  pcInterface: PcGraphInterface | null;
}): HtmlAnchor {
  const { worldX, worldY, entityId, rects, pcInterface } = params;
  const entryComps = entryComponentsOf(pcInterface);
  const entryFile = pcInterface?.entry ?? '';

  // 1. Pick the clicked entity rect if valid, otherwise find the smallest artboard frame containing the point.
  let matchedKey: string | null = entityId && rects[entityId] ? entityId : null;
  if (!matchedKey) {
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
          matchedKey = key;
        }
      }
    }
  }

  let component = '';
  let file = entryFile;
  let sourceIdHint: string | null = null;
  let localUv: [number, number] = [0.5, 0.5];

  if (matchedKey && rects[matchedKey]) {
    const box = rects[matchedKey]!;
    const u = box.width > 0 ? Math.max(0, Math.min(1, (worldX - box.x) / box.width)) : 0.5;
    const v = box.height > 0 ? Math.max(0, Math.min(1, (worldY - box.y) / box.height)) : 0.5;
    localUv = [Number(u.toFixed(4)), Number(v.toFixed(4))];

    const frameMatch = /^frame:(\d+)/.exec(matchedKey);
    if (frameMatch) {
      const comp = entryComps[Number(frameMatch[1])];
      if (comp) {
        component = comp.name;
        file = comp.file || entryFile;
        sourceIdHint = comp.rootSourceId ?? null;
      }
    }
  }

  return {
    surface: 'html',
    file,
    component,
    sourceIdHint,
    instancePath: matchedKey,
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
    if (anchor.component) {
      const idx = entryComps.findIndex(
        (c) =>
          c.name === anchor.component ||
          (anchor.sourceIdHint && c.rootSourceId === anchor.sourceIdHint),
      );
      if (idx >= 0 && rects[`frame:${idx}`]) {
        box = rects[`frame:${idx}`]!;
      }
    }
    if (!box && anchor.instancePath && rects[anchor.instancePath]) {
      box = rects[anchor.instancePath]!;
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

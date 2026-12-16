// Backplate bitmap decoding, strict role-colour parity helpers, and JS compiled-frame preview
// management extracted cleanly from `mainHost.ts`.

import type { CompiledBook } from '@dotwork/particle-shapes';
import type { BookBackplate, BookDocument, BookHold } from './protocol.ts';
import { hexToRgbUnit } from './hostHelpers.ts';

export type DecodedBackplatePixels = { pixels: Uint8Array; width: number; height: number };

export type PreviewHoldPatch = { x?: number; y?: number; size?: number; depth?: number };

export type SavedFrame = { x: number; y: number; z: number; size: number };

export type LiveHoldingRef = {
  id: number;
  entity: string;
  frame?: {
    x: number;
    y: number;
    z: number;
    size: number;
    held?: Array<{ x: number; y: number; z: number; size: number; entityName?: string }>;
  };
  made?: {
    sum?: string;
    targetFrames?: Array<{
      x: number;
      y: number;
      z: number;
      entityName?: string;
      offset?: [number, number, number];
    }>;
  };
};

export type CompiledPictureLike = {
  touch?: () => void;
  made?: {
    top?: {
      holdings?: () => LiveHoldingRef[];
      who?: () => Array<{ id: number; entity: string }>;
    };
    things?: CompiledPictureLike[];
  };
};

const STRICT_HEX_RE = /^\s*#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})\s*$/;

/** Strictly parses `#rgb` or `#rrggbb` to unit RGB `[0..1]`, matching Rust `parse_hex_color_strict`. */
export function parseStrictHexRgbUnit(hex: string): [number, number, number] | null {
  if (!STRICT_HEX_RE.test(hex)) return null;
  return hexToRgbUnit(hex.trim());
}

/** Parses strict hex string or finite numeric `[r, g, b]` (`0..=255`) array, matching Rust `parse_color_value`. */
export function colorValueToRgbUnit(val: unknown): [number, number, number] | null {
  if (typeof val === 'string') return parseStrictHexRgbUnit(val);
  if (Array.isArray(val) && val.length >= 3) {
    const [r, g, b] = val;
    if (
      typeof r === 'number' &&
      typeof g === 'number' &&
      typeof b === 'number' &&
      Number.isFinite(r) &&
      Number.isFinite(g) &&
      Number.isFinite(b)
    ) {
      return [
        Math.max(0, Math.min(1, r / 255)),
        Math.max(0, Math.min(1, g / 255)),
        Math.max(0, Math.min(1, b / 255)),
      ];
    }
  }
  return null;
}

/**
 * Unicode scalar value order (identical to Rust `str::cmp` UTF-8 byte order for all valid UTF-8,
 * avoiding UTF-16 surrogate-pair inversions between U+E000..U+FFFF and U+10000+).
 */
export function compareUnicodeScalarOrder(a: string, b: string): number {
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    const ca = a.codePointAt(i)!;
    const cb = b.codePointAt(j)!;
    if (ca !== cb) return ca < cb ? -1 : 1;
    i += ca > 0xffff ? 2 : 1;
    j += cb > 0xffff ? 2 : 1;
  }
  return a.length - b.length;
}

/**
 * Computes up to 8 `(fromRgb, toRgb)` pairs in deterministic UTF-8 scalar order matching Rust
 * `RoleRemapTable` + `BTreeMap`.
 */
export function computeRoleRemapPairsFromBook(
  book: BookDocument | null,
  roleOverrides: ReadonlyMap<string, string>,
  previewRoleOverrides: ReadonlyMap<string, string>,
): Array<[[number, number, number], [number, number, number]]> {
  if ((roleOverrides.size === 0 && previewRoleOverrides.size === 0) || !book) return [];
  const raw = book as Record<string, unknown>;
  const roleDefaults =
    (raw['roleDefaults'] && typeof raw['roleDefaults'] === 'object'
      ? (raw['roleDefaults'] as Record<string, unknown>)
      : null) ??
    (book.palette && typeof book.palette === 'object'
      ? (book.palette as Record<string, unknown>)
      : null);
  if (!roleDefaults) return [];
  const merged = new Map<string, string>(roleOverrides);
  for (const [role, hex] of previewRoleOverrides.entries()) {
    merged.set(role, hex);
  }
  const sortedKeys = Object.keys(roleDefaults).sort(compareUnicodeScalarOrder);
  const pairs: Array<[[number, number, number], [number, number, number]]> = [];
  for (const role of sortedKeys) {
    if (pairs.length >= 8) break;
    const targetHex = merged.get(role);
    if (targetHex === undefined) continue;
    const fromRgb = colorValueToRgbUnit(roleDefaults[role]);
    const toRgb = parseStrictHexRgbUnit(targetHex);
    if (fromRgb && toRgb) pairs.push([fromRgb, toRgb]);
  }
  return pairs;
}

/** Bounded LRU decoder converting remote/blob backplate URLs to RGBA pixel buffers. */
export function createBackplateDecoder(maxEntries = 48) {
  const cache = new Map<string, DecodedBackplatePixels>();
  return async function decodeBackplateUrl(url: string): Promise<DecodedBackplatePixels | null> {
    const cached = cache.get(url);
    if (cached) {
      // Refresh LRU recency order.
      cache.delete(url);
      cache.set(url, cached);
      return cached;
    }
    if (typeof fetch !== 'function' || typeof document === 'undefined') return null;
    try {
      const resp = await fetch(url);
      if (!resp.ok) return null;
      const blob = await resp.blob();
      let width = 0;
      let height = 0;
      let pixels: Uint8Array | null = null;
      if (typeof createImageBitmap === 'function') {
        const bmp = await createImageBitmap(blob);
        width = bmp.width;
        height = bmp.height;
        const c = document.createElement('canvas');
        c.width = width;
        c.height = height;
        const ctx = c.getContext('2d', { willReadFrequently: true });
        if (ctx) {
          ctx.drawImage(bmp, 0, 0);
          const imgData = ctx.getImageData(0, 0, width, height);
          pixels = new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength);
        }
        bmp.close?.();
      }
      if (!pixels || width <= 0 || height <= 0) return null;
      const entry = { pixels, width, height };
      if (cache.size >= maxEntries) {
        const firstKey = cache.keys().next().value;
        if (firstKey !== undefined) cache.delete(firstKey);
      }
      cache.set(url, entry);
      return entry;
    } catch {
      return null;
    }
  };
}

/** Recursively collects leaf compiled pictures (including multi-plane `things` wrappers). */
export function collectCompiledPictures(
  pic: unknown,
  out: CompiledPictureLike[] = [],
): CompiledPictureLike[] {
  if (!pic || typeof pic !== 'object') return out;
  const p = pic as CompiledPictureLike;
  if (typeof p.made?.top?.holdings === 'function') {
    out.push(p);
  }
  if (Array.isArray(p.made?.things)) {
    for (const child of p.made.things) {
      collectCompiledPictures(child, out);
    }
  }
  return out;
}

/** Invalidates compiled scene picture caches without double-touching the root picture. */
export function touchCompiledScene(compiled: CompiledBook | null, sceneIdx: number): void {
  if (!compiled || compiled.count <= 0) return;
  const clampedIdx = Math.max(0, Math.min(sceneIdx, compiled.count - 1));
  const pic = compiled.picture(clampedIdx);
  const innerPics = collectCompiledPictures(pic);
  for (const inner of innerPics) {
    inner.touch?.();
  }
  if (!innerPics.includes(pic as CompiledPictureLike)) {
    (pic as CompiledPictureLike | null)?.touch?.();
  }
}

/** Pure backplate highlight & nested child size-preview state map for JS fallback painters. */
export function computeBackplateHighlightState(
  activeBackplates: readonly BookBackplate[],
  hlSet: ReadonlySet<string> | null,
  previewBackplateSizes: ReadonlyMap<string, number>,
  hasBpSizePreview: boolean,
): Record<string, { dim?: number; size?: number }> | null {
  if ((!hlSet && !hasBpSizePreview) || activeBackplates.length === 0) return null;
  const parentById = new Map<string, string>();
  const bpById = new Map<string, BookBackplate>();
  for (const bp of activeBackplates) {
    bpById.set(bp.id, bp);
    const parentId = (bp as BookBackplate & { parent?: string }).parent;
    if (typeof parentId === 'string' && parentId.length > 0) {
      parentById.set(bp.id, parentId);
    }
  }
  const isHighlightedBackplate = (bpId: string): boolean => {
    if (!hlSet) return true;
    let cur: string | undefined = bpId;
    const seen = new Set<string>();
    while (cur && !seen.has(cur)) {
      if (hlSet.has(cur)) return true;
      seen.add(cur);
      cur = parentById.get(cur);
    }
    return false;
  };
  const previewedBackplateSize = (bp: BookBackplate): number | undefined => {
    const direct = previewBackplateSizes.get(bp.id);
    if (direct !== undefined) return direct;
    let cur = parentById.get(bp.id);
    const seen = new Set<string>([bp.id]);
    let factor = 1;
    let changed = false;
    while (cur && !seen.has(cur)) {
      seen.add(cur);
      const pPreview = previewBackplateSizes.get(cur);
      const pBase = bpById.get(cur)?.size;
      if (pPreview !== undefined && typeof pBase === 'number' && pBase > 0) {
        factor *= pPreview / pBase;
        changed = true;
      }
      cur = parentById.get(cur);
    }
    return changed && typeof bp.size === 'number' && bp.size > 0 ? bp.size * factor : undefined;
  };
  const bpState: Record<string, { dim?: number; size?: number }> = {};
  for (const bp of activeBackplates) {
    const entry: { dim?: number; size?: number } = {};
    if (hlSet) entry.dim = isHighlightedBackplate(bp.id) ? 1 : 0.18;
    const sz = hasBpSizePreview ? previewedBackplateSize(bp) : undefined;
    if (sz !== undefined) entry.size = sz;
    bpState[bp.id] = entry;
  }
  return bpState;
}

/**
 * Manages reversible live placement previews against JS `CompiledBook` holding & thread frames
 * (including multi-plane `things`-wrapped pictures and parent-child subtree propagation).
 */
export function createCompiledFramePreviewManager() {
  const baselineHoldFrames = new Map<object, SavedFrame>();
  const baselineThreadFrames = new Map<object, { x: number; y: number; z: number }>();

  function restoreBaseline(compiled: CompiledBook | null): void {
    if (baselineHoldFrames.size === 0 && baselineThreadFrames.size === 0) return;
    for (const [frameObj, saved] of baselineHoldFrames.entries()) {
      const f = frameObj as SavedFrame;
      f.x = saved.x;
      f.y = saved.y;
      f.z = saved.z;
      f.size = saved.size;
    }
    for (const [tfObj, saved] of baselineThreadFrames.entries()) {
      const tf = tfObj as { x: number; y: number; z: number };
      tf.x = saved.x;
      tf.y = saved.y;
      tf.z = saved.z;
    }
    if (compiled && compiled.count > 0) {
      for (let i = 0; i < compiled.count; i++) {
        touchCompiledScene(compiled, i);
      }
    }
  }

  function clearBaselines(): void {
    baselineHoldFrames.clear();
    baselineThreadFrames.clear();
  }

  function applyTransforms(
    book: BookDocument | null,
    compiled: CompiledBook | null,
    sceneIndex: number,
    previewHoldTransforms: ReadonlyMap<string, PreviewHoldPatch>,
  ): boolean {
    if (!book || !compiled || compiled.count <= 0) return false;
    const clampedIdx = Math.max(0, Math.min(sceneIndex, compiled.count - 1));
    const pic = compiled.picture(clampedIdx);
    const innerPics = collectCompiledPictures(pic);
    const holdings: Array<LiveHoldingRef & { entityName: string }> = [];
    for (const inner of innerPics) {
      const hs = inner.made?.top?.holdings?.();
      const who = inner.made?.top?.who?.();
      if (hs && hs.length > 0) {
        for (let i = 0; i < hs.length; i++) {
          const h = hs[i]!;
          const entityName =
            who?.[i]?.entity ??
            h.entity ??
            (h as { shapeId?: string }).shapeId ??
            '';
          if (entityName) holdings.push({ ...h, entity: entityName, entityName });
        }
      }
    }
    if (holdings.length === 0) return false;

    const sc = book.scenes?.[clampedIdx];
    const sceneWide =
      ((typeof (sc as { wide?: number } | undefined)?.wide === 'number'
        ? (sc as { wide?: number }).wide!
        : 1) || 1) * 2.4;

    for (const h of holdings) {
      if (h.frame && !baselineHoldFrames.has(h.frame)) {
        baselineHoldFrames.set(h.frame, {
          x: h.frame.x,
          y: h.frame.y,
          z: h.frame.z,
          size: h.frame.size,
        });
      }
      if (h.frame?.held) {
        for (const anc of h.frame.held) {
          if (!baselineHoldFrames.has(anc)) {
            baselineHoldFrames.set(anc, { x: anc.x, y: anc.y, z: anc.z, size: anc.size });
          }
        }
      }
      if (h.made?.sum === 'thread' && Array.isArray(h.made.targetFrames)) {
        for (const tf of h.made.targetFrames) {
          if (!baselineThreadFrames.has(tf)) {
            baselineThreadFrames.set(tf, { x: tf.x, y: tf.y, z: tf.z });
          }
        }
      }
    }

    const parentOf = new Map<string, string>();
    const explicitDepthSet = new Set<string>();
    const walkHolds = (holds: Record<string, BookHold> | undefined, parentId: string | null) => {
      if (!holds) return;
      for (const [id, h] of Object.entries(holds)) {
        if (parentId) parentOf.set(id, parentId);
        if (h && typeof h.depth === 'number' && Number.isFinite(h.depth)) {
          explicitDepthSet.add(id);
        }
        if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
          walkHolds(h.children, id);
        }
      }
    };
    walkHolds(sc?.holds, null);

    const baseByEntity = new Map<string, SavedFrame>();
    for (const h of holdings) {
      if (h.frame && !baseByEntity.has(h.entity)) {
        baseByEntity.set(h.entity, baselineHoldFrames.get(h.frame)!);
      }
    }
    const resolvedByEntity = new Map<string, SavedFrame>();
    const resolveEntityFrame = (eid: string): SavedFrame | null => {
      const cached = resolvedByEntity.get(eid);
      if (cached) return cached;
      const base = baseByEntity.get(eid);
      if (!base) return null;
      let x = base.x;
      let y = base.y;
      let z = base.z;
      let size = base.size;
      const pid = parentOf.get(eid);
      if (pid) {
        const pBase = baseByEntity.get(pid);
        const pNow = resolveEntityFrame(pid);
        if (pBase && pNow && pBase.size > 0) {
          const k = pNow.size / pBase.size;
          x = pNow.x + (base.x - pBase.x) * k;
          y = pNow.y + (base.y - pBase.y) * k;
          size = base.size * k;
          if (!explicitDepthSet.has(eid)) {
            z = pNow.z + (base.z - pBase.z) * k;
          }
        }
      }
      const ov = previewHoldTransforms.get(eid);
      if (ov) {
        if (ov.x !== undefined) x = ov.x * sceneWide;
        if (ov.y !== undefined) y = ov.y * sceneWide;
        if (ov.size !== undefined) size = ov.size;
        if (ov.depth !== undefined) z = ov.depth * sceneWide;
      }
      const out = { x, y, z, size };
      resolvedByEntity.set(eid, out);
      return out;
    };

    for (const h of holdings) {
      if (h.frame) {
        const next = resolveEntityFrame(h.entity);
        if (next) {
          h.frame.x = next.x;
          h.frame.y = next.y;
          h.frame.z = next.z;
          h.frame.size = next.size;
        }
        if (h.frame.held) {
          for (const anc of h.frame.held) {
            if (!anc.entityName) continue;
            const ancNext = resolveEntityFrame(anc.entityName);
            if (ancNext) {
              anc.x = ancNext.x;
              anc.y = ancNext.y;
              anc.z = ancNext.z;
              anc.size = ancNext.size;
            }
          }
        }
      }
      if (h.made?.sum === 'thread' && Array.isArray(h.made.targetFrames)) {
        for (const tf of h.made.targetFrames) {
          if (!tf.entityName) continue;
          const next = resolveEntityFrame(tf.entityName);
          const off = tf.offset ?? [0, 0, 0];
          if (next) {
            tf.x = next.x + off[0];
            tf.y = next.y + off[1];
            tf.z = next.z + off[2];
          }
        }
      }
    }

    touchCompiledScene(compiled, clampedIdx);
    return true;
  }

  return { restoreBaseline, clearBaselines, applyTransforms };
}

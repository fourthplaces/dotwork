// Pure Book projection & entity roster derivation (Studio variation branch + op-log -> standard BookDocument).
// Guarantees 100% WYSIWYG parity, full recursive nesting (hold.children + hold.on),
// deterministic op-log replay up to `branch.cursor`, AND keeps hidden/non-focused layers visible in Entities.

import { DEFAULT_STYLE_KNOBS, makeShadedPalette } from '@dotwork/particle-host/protocol';
import type {
  BookDocument,
  BookHold,
  BookScene,
  Box,
  RenderedEntity,
} from '@dotwork/particle-host/protocol';
import type { OpEntry, PatchOp, ProjectOverrides, VariationBranch } from './state.ts';

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function prettyEntityName(id: string): string {
  return String(id || '')
    .replace(/^sk_/, '')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/** Resolve the currently active VariationBranch for a project's overrides (pure, never mutates). */
export function resolveActiveBranch(overrides: ProjectOverrides | undefined): VariationBranch {
  const defaultId = overrides?.activeBranchId || 'crafted';
  const existing = overrides?.branches?.[defaultId];
  if (existing) return existing;

  // Backwards-compatible synthetic branch from flat legacy fields
  const legacyOps: OpEntry[] = [];
  for (const [idx, patch] of (overrides?.designerPatches ?? []).entries()) {
    legacyOps.push({
      id: patch.id ?? `legacy-${idx}`,
      at: '',
      by: 'ai',
      label: patch.summary || 'Edit',
      look: patch.look,
      ops: patch.ops ?? [],
    });
  }
  for (const hid of overrides?.hiddenEntityIds ?? []) {
    legacyOps.push({
      id: `legacy-hide-${hid}`,
      at: '',
      by: 'user',
      label: `Hid ${prettyEntityName(hid)}`,
      ops: [{ op: 'set_visibility', entityId: hid, hidden: true }],
    });
  }

  return {
    id: defaultId,
    label: overrides?.autoImageLabel ?? 'Crafted',
    sourceImageUrl: overrides?.autoImageUrl ?? null,
    baseKind: overrides?.canvasSource === 'auto' ? 'auto-image' : 'crafted',
    look: overrides?.look ?? 'brushed',
    knobs: { ...DEFAULT_STYLE_KNOBS, ...(overrides?.knobs ?? {}) },
    history: legacyOps,
    cursor: legacyOps.length,
  };
}

/** Compute the effective look, style overrides, and hidden entity IDs at the active branch's cursor. */
export function resolveBranchStateAtCursor(
  overrides: ProjectOverrides | undefined,
  sceneIndex?: number,
): {
  branch: VariationBranch;
  activeEntries: OpEntry[];
  look: string;
  styleOverrides: Record<string, unknown>;
  hiddenIds: Set<string>;
} {
  const branch = resolveActiveBranch(overrides);
  const cursor = Math.max(0, Math.min(branch.history.length, branch.cursor));
  const activeEntries = branch.history.slice(0, cursor);
  let look = branch.look || overrides?.look || 'brushed';
  let styleOverrides: Record<string, unknown> = { ...(branch.styleOverrides ?? {}) };
  const hiddenIds = new Set<string>();

  for (const entry of activeEntries) {
    const matchesScene =
      sceneIndex === undefined ||
      entry.sceneIndex === undefined ||
      entry.sceneIndex === sceneIndex;
    if (entry.look && matchesScene) look = entry.look;
    for (const op of entry.ops) {
      if (op.op === 'set_visibility' && matchesScene) {
        if (op.hidden) hiddenIds.add(op.entityId);
        else hiddenIds.delete(op.entityId);
      } else if (op.op === 'remove_entity' && matchesScene) {
        hiddenIds.delete(op.entityId);
      } else if (op.op === 'set_style' && matchesScene) {
        if (op.look) look = op.look;
        if (op.resetOverrides) styleOverrides = {};
        if (op.overrides) styleOverrides = { ...styleOverrides, ...op.overrides };
      }
    }
  }

  return { branch, activeEntries, look, styleOverrides, hiddenIds };
}

function primaryColorOfHold(
  entityId: string,
  hold: BookHold,
  book: BookDocument,
): string {
  const ent = (book.entities?.[entityId] ?? {}) as Record<string, unknown>;
  if (Array.isArray(hold.palette) && hold.palette.length > 0) {
    return String(hold.palette[Math.floor(hold.palette.length * 0.65)]);
  }
  if (Array.isArray(ent.palette) && ent.palette.length > 0) {
    return String(ent.palette[Math.floor(ent.palette.length * 0.65)]);
  }
  const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
  const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
  if (form) {
    if (Array.isArray(form.palette) && form.palette.length > 0) {
      return String(form.palette[Math.floor(form.palette.length * 0.65)]);
    }
    const thread = form.thread as { palette?: string[] } | undefined;
    if (thread?.palette?.length) {
      return String(thread.palette[Math.floor(thread.palette.length * 0.65)]);
    }
    const pObj = form.painting as { colours?: string[]; palette?: string[] } | string | undefined;
    if (typeof pObj === 'string') {
      const paintings = (book as { paintings?: Record<string, { palette?: string[] }> }).paintings;
      const resolved = paintings?.[pObj];
      if (resolved?.palette?.length) {
        return String(resolved.palette[Math.floor(resolved.palette.length * 0.65)]);
      }
    } else if (pObj && Array.isArray(pObj.colours) && pObj.colours.length > 0) {
      return String(pObj.colours[Math.floor(pObj.colours.length * 0.65)]);
    } else if (pObj && Array.isArray(pObj.palette) && pObj.palette.length > 0) {
      return String(pObj.palette[Math.floor(pObj.palette.length * 0.65)]);
    }
  }
  return '#e8c47a';
}

function fallbackNormRect(id: string, at: [number, number], size: number): Box {
  if (/sky|backdrop|background|night/i.test(id)) {
    return { x: 0.02, y: 0.02, width: 0.96, height: 0.96 };
  }
  const cx = Math.max(0.06, Math.min(0.94, 0.5 + at[0] * 0.78));
  const cy = Math.max(0.08, Math.min(0.92, 0.5 + at[1] * 0.96));
  const w = Math.max(0.09, Math.min(0.75, size * 0.34));
  const h = Math.max(0.11, Math.min(0.78, size * 0.44));
  return {
    x: Math.max(0.01, Math.min(1 - w - 0.01, cx - w / 2)),
    y: Math.max(0.01, Math.min(1 - h - 0.01, cy - h / 2)),
    width: w,
    height: h,
  };
}

/** Recursively find a hold anywhere inside a scene's hold tree (including nested hold.children). */
function findHoldContainer(
  holds: Record<string, BookHold>,
  targetId: string,
): Record<string, BookHold> | null {
  if (targetId in holds) return holds;
  for (const hold of Object.values(holds)) {
    if (hold?.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
      const found = findHoldContainer(hold.children, targetId);
      if (found) return found;
    }
  }
  return null;
}

/** Recursively apply tints & transforms across nested hold.children. */
function applyPerHoldOverrides(
  holds: Record<string, BookHold>,
  tints: Record<string, string>,
  transforms: ProjectOverrides['entityTransforms'],
) {
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    const tr = transforms[id];
    if (tr) {
      hold.at = [tr.at[0], tr.at[1]];
      hold.size = tr.size;
    }
    const tint = tints[id];
    if (tint) {
      hold.palette = makeShadedPalette(tint);
    }
    if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
      applyPerHoldOverrides(hold.children, tints, transforms);
    }
  }
}

/** Collect all hold IDs present anywhere in a hold tree. */
function collectHoldIds(holds: Record<string, BookHold>, out: Set<string> = new Set()): Set<string> {
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    out.add(id);
    if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
      collectHoldIds(hold.children, out);
    }
  }
  return out;
}

/** Check whether a live thread's `follows` references any missing entity ID. */
function threadReferencesMissing(hold: BookHold, present: Set<string>): boolean {
  const follows = hold.follows;
  if (!Array.isArray(follows)) return false;
  for (const entry of follows) {
    if (typeof entry === 'string' && !present.has(entry)) return true;
    if (
      entry &&
      typeof entry === 'object' &&
      !Array.isArray(entry) &&
      typeof (entry as { of?: unknown }).of === 'string' &&
      !present.has((entry as { of: string }).of)
    ) {
      return true;
    }
  }
  return false;
}

/** Recursively prune holds whose `on`/`under`/`follows` target is no longer in the scene. */
function pruneDanglingHolds(holds: Record<string, BookHold>): Record<string, BookHold> {
  let current = holds;
  let changed = true;
  while (changed) {
    changed = false;
    const present = collectHoldIds(current);
    const pruneMap = (map: Record<string, BookHold>): Record<string, BookHold> => {
      const next: Record<string, BookHold> = {};
      for (const [id, hold] of Object.entries(map)) {
        if (!hold || typeof hold !== 'object') continue;
        if (typeof hold.on === 'string' && !present.has(hold.on)) {
          changed = true;
          continue;
        }
        if (threadReferencesMissing(hold, present)) {
          changed = true;
          continue;
        }
        const copy: BookHold = { ...hold };
        if (typeof copy.under === 'string' && !present.has(copy.under)) {
          delete copy.under;
        }
        if (copy.children && typeof copy.children === 'object' && !Array.isArray(copy.children)) {
          const nextKids = pruneMap(copy.children);
          if (Object.keys(nextKids).length > 0) copy.children = nextKids;
          else delete copy.children;
        }
        next[id] = copy;
      }
      return next;
    };
    current = pruneMap(current);
  }
  return current;
}

/** Ensure AI-added or edited entity flows always include required engine parameters (e.g. far, angle, ring). */
function normalizeEntityFlows(entity: Record<string, unknown>): Record<string, unknown> {
  const forms = entity.forms as Record<string, Record<string, unknown>> | undefined;
  if (!forms || typeof forms !== 'object') return entity;
  const needsFar = new Set(['wander', 'wave', 'pulse', 'swell', 'curl']);
  for (const form of Object.values(forms)) {
    if (!form || typeof form !== 'object' || !Array.isArray(form.flows)) continue;
    form.flows = form.flows.map((raw) => {
      if (!raw || typeof raw !== 'object') return raw;
      const fl = { ...(raw as Record<string, unknown>) };
      const kind = typeof fl.kind === 'string' ? fl.kind : '';
      if (typeof fl.duration !== 'number' || !Number.isFinite(fl.duration) || fl.duration <= 0) {
        fl.duration = 16;
      }
      if (needsFar.has(kind) && (typeof fl.far !== 'number' || !Number.isFinite(fl.far))) {
        fl.far = 0.08;
      }
      if (kind === 'twist' && (typeof fl.angle !== 'number' || !Number.isFinite(fl.angle))) {
        fl.angle = 0.4;
      }
      if (kind === 'torus' && (typeof fl.ring !== 'number' || !Number.isFinite(fl.ring))) {
        fl.ring = 0.35;
      }
      return fl;
    });
  }
  return entity;
}

function applySingleOp(
  book: BookDocument,
  scene: BookScene,
  op: PatchOp,
  runtimePaintings?: Record<string, Record<string, unknown>>,
) {
  if (!scene.holds) scene.holds = {};
  if (op.op === 'add_entity') {
    book.entities[op.entityId] = normalizeEntityFlows(cloneJson(op.entity));
    scene.holds[op.entityId] = cloneJson(op.hold) as BookHold;
  } else if (op.op === 'update_entity' && book.entities[op.entityId]) {
    const nextEntity: Record<string, unknown> = { ...book.entities[op.entityId] };
    const patch = cloneJson(op.entity) as Record<string, unknown>;
    for (const [k, v] of Object.entries(patch)) {
      if (v === null || v === undefined) delete nextEntity[k];
      else nextEntity[k] = v;
    }
    book.entities[op.entityId] = normalizeEntityFlows(nextEntity);
  } else if (op.op === 'set_entity_painting') {
    const container = findHoldContainer(scene.holds, op.entityId);
    const hold = container?.[op.entityId];
    const entityKey = typeof hold?.of === 'string' ? hold.of : op.entityId;
    const ent = book.entities[entityKey] as { forms?: Record<string, Record<string, unknown>> } | undefined;
    const paintingData = runtimePaintings?.[op.paintingName];
    if (ent && ent.forms && paintingData) {
      const targetForm =
        op.formName && ent.forms[op.formName]
          ? op.formName
          : typeof hold?.as === 'string' && ent.forms[hold.as]
            ? hold.as
            : Object.keys(ent.forms)[0];
      if (targetForm && ent.forms[targetForm]) {
        ent.forms[targetForm] = { ...ent.forms[targetForm], painting: op.paintingName };
        const bookWithPaintings = book as BookDocument & { paintings?: Record<string, unknown> };
          bookWithPaintings.paintings = { ...(bookWithPaintings.paintings ?? {}), [op.paintingName]: paintingData };
      }
    }
  } else if (op.op === 'update_hold') {
    const container = findHoldContainer(scene.holds, op.entityId);
    if (container) {
      const nextHold: Record<string, unknown> = { ...container[op.entityId] };
      const patch = cloneJson(op.hold) as Record<string, unknown>;
      for (const [k, v] of Object.entries(patch)) {
        if (v === null || v === undefined) delete nextHold[k];
        else nextHold[k] = v;
      }
      container[op.entityId] = nextHold as BookHold;
    } else if (Array.isArray(book.backplates)) {
      const bpIdx = book.backplates.findIndex((b) => b.id === op.entityId);
      if (bpIdx >= 0) {
        const bp = book.backplates[bpIdx];
        const patch = op.hold as Record<string, unknown>;
        book.backplates[bpIdx] = {
          ...bp,
          ...(typeof patch.depth === 'number' ? { depth: patch.depth } : {}),
          ...(typeof patch.size === 'number' ? { size: patch.size } : {}),
          ...(typeof patch.opacity === 'number' ? { opacity: patch.opacity } : {}),
        };
      }
    }
  } else if (op.op === 'scale_speed') {
    const scale = Math.max(0.1, Math.min(4.0, Number(op.scale) || 1));
    const scaleKinetic = (obj: Record<string, unknown> | undefined) => {
      if (!obj || typeof obj !== 'object') return;
      if (Array.isArray(obj.flows)) {
        obj.flows = obj.flows.map((fl) => {
          if (!fl || typeof fl !== 'object') return fl;
          const copy = { ...(fl as Record<string, unknown>) };
          if (typeof copy.duration === 'number' && copy.duration > 0) {
            copy.duration = +(copy.duration / scale).toFixed(3);
          }
          return copy;
        });
      }
      if (Array.isArray(obj.arrows)) {
        obj.arrows = obj.arrows.map((ar) => {
          if (!ar || typeof ar !== 'object') return ar;
          const copy = { ...(ar as Record<string, unknown>) };
          if (typeof copy.speed === 'number') copy.speed = +(copy.speed * scale).toFixed(5);
          if (typeof copy.duration === 'number' && copy.duration > 0) {
            copy.duration = +(copy.duration / scale).toFixed(3);
          }
          return copy;
        });
      }
      if (obj.runs && typeof obj.runs === 'object') {
        const r = { ...(obj.runs as Record<string, unknown>) };
        if (typeof r.speed === 'number') r.speed = +(r.speed * scale).toFixed(5);
        obj.runs = r;
      }
      if (obj.spin && typeof obj.spin === 'object') {
        const sp = { ...(obj.spin as Record<string, unknown>) };
        if (typeof sp.duration === 'number' && sp.duration > 0) {
          sp.duration = +(sp.duration / scale).toFixed(3);
        }
        obj.spin = sp;
      }
      if (obj.swing) {
        const scaleSwing = (sw: unknown) => {
          if (!sw || typeof sw !== 'object') return sw;
          const copy = { ...(sw as Record<string, unknown>) };
          if (typeof copy.duration === 'number' && copy.duration > 0) {
            copy.duration = +(copy.duration / scale).toFixed(3);
          }
          return copy;
        };
        obj.swing = Array.isArray(obj.swing) ? obj.swing.map(scaleSwing) : scaleSwing(obj.swing);
      }
      if (Array.isArray(obj.effects)) {
        obj.effects = obj.effects.map((ef) => {
          if (!ef || typeof ef !== 'object') return ef;
          const copy = { ...(ef as Record<string, unknown>) };
          if (typeof copy.duration === 'number' && copy.duration > 0) {
            copy.duration = +(copy.duration / scale).toFixed(3);
          }
          return copy;
        });
      }
      if (obj.thread && typeof obj.thread === 'object') {
        const th = { ...(obj.thread as Record<string, unknown>) };
        if (typeof th.speed === 'number') th.speed = +(th.speed * scale).toFixed(5);
        obj.thread = th;
      }
    };

    const allTargets = !op.entityId || op.entityId === '*';
    const scaledForms = new Set<string>();
    const walkHolds = (map: Record<string, BookHold>) => {
      for (const [hid, hold] of Object.entries(map)) {
        if (!hold || typeof hold !== 'object') continue;
        if (allTargets || hid === op.entityId) {
          scaleKinetic(hold as Record<string, unknown>);
          const entKey = typeof hold.of === 'string' ? hold.of : hid;
          const ent = book.entities?.[entKey] as { forms?: Record<string, Record<string, unknown>> } | undefined;
          const formName = typeof hold.as === 'string' ? hold.as : ent?.forms ? Object.keys(ent.forms)[0] : null;
          const fKey = `${entKey}::${formName ?? ''}`;
          if (ent?.forms && formName && ent.forms[formName] && !scaledForms.has(fKey)) {
            scaledForms.add(fKey);
            scaleKinetic(ent.forms[formName]);
          }
        }
        if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
          walkHolds(hold.children);
        }
      }
    };
    walkHolds(scene.holds);

    if (Array.isArray(book.backplates)) {
      book.backplates = book.backplates.map((bp) => {
        if (!allTargets && bp.id !== op.entityId) return bp;
        return {
          ...bp,
          parallaxDuration: +((bp.parallaxDuration ?? 15) / scale).toFixed(3),
          ...(Array.isArray(bp.drift) && bp.drift.length >= 2
            ? { drift: [+(bp.drift[0] * scale).toFixed(6), +(bp.drift[1] * scale).toFixed(6)] as [number, number] }
            : {}),
        };
      });
    }
  } else if (op.op === 'remove_entity') {
    const container = findHoldContainer(scene.holds, op.entityId);
    if (container) delete container[op.entityId];
    delete book.entities[op.entityId];
    if (Array.isArray(book.backplates)) {
      book.backplates = book.backplates.filter((b) => b.id !== op.entityId);
    }
  }
}

/** Clone BookDocument metadata cleanly WITHOUT deep-copying multi-MB immutable `paintings` or `backplates[].pixels`. */
function cloneBookMetadata(baseBook: BookDocument): BookDocument {
  const { paintings, backplates, ...meta } = baseBook as BookDocument & {
    paintings?: Record<string, unknown>;
  };
  const cloned = cloneJson(meta) as BookDocument & { paintings?: Record<string, unknown> };
  if (paintings) cloned.paintings = paintings;
  if (Array.isArray(backplates)) {
    cloned.backplates = backplates.map((bp) => ({ ...bp }));
  }
  return cloned;
}

/** Resolve `scene.after` inheritance cleanly before cloning a scene into a standalone custom State. */
function resolveInheritedSceneForClone(
  scenes: BookScene[],
  targetIdx: number,
  seen: Set<string> = new Set(),
): BookScene {
  const target = scenes[Math.max(0, Math.min(scenes.length - 1, targetIdx))] ?? { holds: {} };
  const afterName = typeof (target as { after?: unknown }).after === 'string'
    ? (target as { after: string }).after
    : null;
  if (!afterName || seen.has(afterName)) return cloneJson(target);
  const parentIdx = scenes.findIndex((s) => s?.name === afterName);
  if (parentIdx < 0) return cloneJson(target);
  seen.add(afterName);
  const resolvedParent = resolveInheritedSceneForClone(scenes, parentIdx, seen);
  const { after: _a, ...restTarget } = cloneJson(target) as Record<string, unknown>;
  const mergedHolds: Record<string, BookHold> = { ...(resolvedParent.holds ?? {}) };
  for (const [k, v] of Object.entries(target.holds ?? {})) {
    if (v === null) delete mergedHolds[k];
    else if (v && typeof v === 'object' && mergedHolds[k] && typeof mergedHolds[k] === 'object') {
      mergedHolds[k] = { ...mergedHolds[k], ...(cloneJson(v) as BookHold) };
    } else if (v && typeof v === 'object') {
      mergedHolds[k] = cloneJson(v) as BookHold;
    }
  }
  return {
    ...resolvedParent,
    ...restTarget,
    holds: mergedHolds,
  } as BookScene;
}

/** Replay the active branch's op-log up to `branch.cursor` (WITHOUT stripping hidden/non-focused layers). */
function applyAuthoringEdits(
  baseBook: BookDocument,
  sceneIndex: number,
  overrides: ProjectOverrides | undefined,
  runtimePaintings?: Record<string, Record<string, unknown>>,
): {
  book: BookDocument;
  scene: BookScene;
  idx: number;
  hiddenIds: Set<string>;
  hiddenByScene: Map<number, Set<string>>;
} {
  const book = cloneBookMetadata(baseBook);
  if (!book.entities) book.entities = {};
  if (!Array.isArray(book.scenes) || book.scenes.length === 0) {
    book.scenes = [{ name: book.name || 'scene', holds: {} }];
  }

  const { activeEntries } = resolveBranchStateAtCursor(overrides);
  const hiddenByScene = new Map<number, Set<string>>();
  const getHiddenSet = (sIdx: number): Set<string> => {
    let set = hiddenByScene.get(sIdx);
    if (!set) {
      set = new Set<string>();
      hiddenByScene.set(sIdx, set);
    }
    return set;
  };

  // Replay all ops chronologically: book-level scene ops first in order, per-scene child ops scoped to entry.sceneIndex
  for (const entry of activeEntries) {
    for (const op of entry.ops) {
      if (op.op === 'add_scene') {
        const cloned = resolveInheritedSceneForClone(book.scenes, op.fromSceneIndex);
        const created: BookScene & { id?: string; custom?: boolean } = {
          ...cloned,
          id: op.sceneId,
          name: op.label,
          custom: true,
        };
        delete (created as Record<string, unknown>).after;
        book.scenes.push(created);
        continue;
      }
      if (op.op === 'rename_scene') {
        const found = book.scenes.find((s) => (s as { id?: string }).id === op.sceneId);
        if (found) found.name = op.label;
        continue;
      }
      if (op.op === 'remove_scene') {
        if (book.scenes.length > 1) {
          book.scenes = book.scenes.filter((s) => (s as { id?: string }).id !== op.sceneId);
        }
        continue;
      }

      const targetIdx =
        entry.sceneIndex !== undefined
          ? Math.max(0, Math.min(book.scenes.length - 1, entry.sceneIndex))
          : Math.max(0, Math.min(book.scenes.length - 1, sceneIndex));
      const targetScene = book.scenes[targetIdx];
      if (!targetScene) continue;

      if (op.op === 'set_visibility') {
        const hSet = getHiddenSet(targetIdx);
        if (op.hidden) hSet.add(op.entityId);
        else hSet.delete(op.entityId);
        continue;
      }
      if (op.op === 'remove_entity') {
        getHiddenSet(targetIdx).delete(op.entityId);
      }
      applySingleOp(book, targetScene, op, runtimePaintings);
    }
  }

  const idx = Math.max(0, Math.min(book.scenes.length - 1, sceneIndex));
  for (let i = 0; i < book.scenes.length; i++) {
    const sc = book.scenes[i];
    if (!sc.holds) sc.holds = {};
    sc.holds = pruneDanglingHolds(sc.holds);
  }
  const scene: BookScene = book.scenes[idx] ?? { holds: {} };

  applyPerHoldOverrides(
    scene.holds ?? {},
    overrides?.entityTints ?? {},
    overrides?.entityTransforms ?? {},
  );

  const hiddenIds = new Set(hiddenByScene.get(idx) ?? []);
  return { book, scene, idx, hiddenIds, hiddenByScene };
}

/**
 * Derive the full authoring entity roster directly from baseBook + active branch's op-log at cursor.
 * Supports arbitrary-depth nesting via both `hold.children` AND `hold.on`.
 */
let lastListCache: {
  baseBook: BookDocument;
  sceneIndex: number;
  overrides: ProjectOverrides | undefined;
  measuredRects: Record<string, Box>;
  runtimePaintings: Record<string, Record<string, unknown>> | undefined;
  result: RenderedEntity[];
} | null = null;

export function listBookEntities(
  baseBook: BookDocument,
  sceneIndex: number,
  overrides: ProjectOverrides | undefined,
  measuredRects: Record<string, Box> = {},
  runtimePaintings?: Record<string, Record<string, unknown>>,
): RenderedEntity[] {
  if (
    lastListCache &&
    lastListCache.baseBook === baseBook &&
    lastListCache.sceneIndex === sceneIndex &&
    lastListCache.overrides === overrides &&
    lastListCache.measuredRects === measuredRects &&
    lastListCache.runtimePaintings === runtimePaintings
  ) {
    return lastListCache.result;
  }
  const { book, scene } = applyAuthoringEdits(baseBook, sceneIndex, overrides, runtimePaintings);
  const holds = scene.holds ?? {};

  type RawNode = {
    id: string;
    parentId: string | null;
    entity: RenderedEntity;
  };
  const raw: RawNode[] = [];

  const collectHolds = (
    holdsMap: Record<string, BookHold>,
    treeParentId: string | null,
    parentAt: [number, number],
    parentSize: number,
  ) => {
    for (const [id, hold] of Object.entries(holdsMap)) {
      if (!hold || typeof hold !== 'object') continue;
      const entityKey = typeof hold.of === 'string' ? hold.of : id;
      const ent = (book.entities?.[entityKey] ?? {}) as Record<string, unknown>;
      const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
      const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
      const localAt: [number, number] =
        Array.isArray(hold.at) && hold.at.length >= 2
          ? [Number(hold.at[0]) || 0, Number(hold.at[1]) || 0]
          : [0, 0];
      const localSize = typeof hold.size === 'number' && Number.isFinite(hold.size) ? hold.size : 1.0;
      const worldAt: [number, number] = treeParentId
        ? [parentAt[0] + localAt[0] * parentSize, parentAt[1] + localAt[1] * parentSize]
        : localAt;
      const worldSize = treeParentId ? localSize * parentSize : localSize;
      const isBackdrop = /sky|backdrop|background|night/i.test(id);
      const body = form?.body as { shape?: string } | undefined;
      const parentId = treeParentId ?? (typeof hold.on === 'string' ? hold.on : null);

      raw.push({
        id,
        parentId,
        entity: {
          id,
          name: prettyEntityName(id),
          color: primaryColorOfHold(entityKey, hold, book),
          dots: typeof hold.dots === 'number' ? hold.dots : typeof ent.dots === 'number' ? ent.dots : 0,
          indent: 0,
          parentId,
          hasChildren: false,
          bodyShape: body?.shape ?? null,
          at: worldAt,
          size: worldSize,
          isBackdrop,
          normRect: measuredRects[id] ?? fallbackNormRect(id, worldAt, worldSize),
        },
      });

      if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
        collectHolds(hold.children, id, worldAt, worldSize);
      }
    }
  };

  collectHolds(holds, null, [0, 0], 1);

  const byId = new Map(raw.map((r) => [r.id, r]));
  const childrenByParent = new Map<string, RawNode[]>();
  const roots: RawNode[] = [];
  for (const r of raw) {
    if (r.parentId && r.parentId !== r.id && byId.has(r.parentId)) {
      const list = childrenByParent.get(r.parentId) ?? [];
      list.push(r);
      childrenByParent.set(r.parentId, list);
    } else {
      roots.push(r);
    }
  }

  const ordered: RenderedEntity[] = [];
  const visited = new Set<string>();
  const visit = (node: RawNode, depth: number) => {
    if (visited.has(node.id)) return;
    visited.add(node.id);
    const kids = childrenByParent.get(node.id) ?? [];
    ordered.push({
      ...node.entity,
      indent: depth,
      parentId: depth > 0 ? node.parentId : null,
      hasChildren: kids.length > 0,
    });
    for (const child of kids) visit(child, depth + 1);
  };
  for (const r of roots) visit(r, 0);
  for (const r of raw) visit(r, 0);

  // Include painted multiplane backplates (sorted back-to-front) in the authoring entity roster
  const bpRows: RenderedEntity[] = [];
  if (Array.isArray(book.backplates)) {
    const sortedBp = [...book.backplates].sort((a, b) => (b.depth ?? 0) - (a.depth ?? 0));
    for (const bp of sortedBp) {
      if (!bp || !bp.id || visited.has(bp.id)) continue;
      visited.add(bp.id);
      const b = Array.isArray(bp.bbox) && bp.bbox.length >= 4 ? bp.bbox : [0.02, 0.02, 0.98, 0.98];
      bpRows.push({
        id: bp.id,
        name: bp.label || prettyEntityName(bp.id),
        color: bp.color || '#8ec5e8',
        dots: 0,
        indent: 0,
        parentId: null,
        hasChildren: false,
        bodyShape: null,
        at: [0, 0],
        size: bp.size || 1.12,
        isBackdrop: bp.role === 'sky' || bp.role === 'background' || /sky|backdrop|background/i.test(bp.id),
        renderMode: 'plane',
        role: bp.role || 'sky',
        depth: typeof bp.depth === 'number' ? bp.depth : 0.4,
        normRect: measuredRects[bp.id] ?? {
          x: Math.max(0.01, Math.min(0.95, b[0])),
          y: Math.max(0.01, Math.min(0.95, b[1])),
          width: Math.max(0.04, Math.min(0.98, b[2] - b[0])),
          height: Math.max(0.04, Math.min(0.98, b[3] - b[1])),
        },
      });
    }
  }
  const fullOrdered = [...bpRows, ...ordered];
  lastListCache = { baseBook, sceneIndex, overrides, measuredRects, runtimePaintings, result: fullOrdered };
  return fullOrdered;
}

/** Recursively filter hidden entities from a hold tree (hiding a parent hides its subtree). */
function filterHiddenHolds(
  holds: Record<string, BookHold>,
  hidden: Set<string>,
  keptIds: Set<string>,
): Record<string, BookHold> {
  const out: Record<string, BookHold> = {};
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    if (hidden.has(id)) continue;
    if (typeof hold.on === 'string' && hidden.has(hold.on)) continue;
    keptIds.add(id);
    const nextHold: BookHold = { ...hold };
    if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
      const nextChildren = filterHiddenHolds(hold.children, hidden, keptIds);
      if (Object.keys(nextChildren).length > 0) nextHold.children = nextChildren;
      else delete nextHold.children;
    }
    out[id] = nextHold;
  }
  return out;
}

/**
 * Project the active variation branch's op-log up to `cursor` (plus focus isolation)
 * into a clean production BookDocument without mutating inputs.
 */
let lastProjectCache: {
  baseBook: BookDocument;
  sceneIndex: number;
  overrides: ProjectOverrides | undefined;
  focusedEntityId: string | null;
  runtimePaintings: Record<string, Record<string, unknown>> | undefined;
  result: BookDocument;
} | null = null;

export function projectBook(
  baseBook: BookDocument,
  sceneIndex: number,
  overrides: ProjectOverrides | undefined,
  focusedEntityId: string | null,
  runtimePaintings?: Record<string, Record<string, unknown>>,
): BookDocument {
  if (
    lastProjectCache &&
    lastProjectCache.baseBook === baseBook &&
    lastProjectCache.sceneIndex === sceneIndex &&
    lastProjectCache.overrides === overrides &&
    lastProjectCache.focusedEntityId === focusedEntityId &&
    lastProjectCache.runtimePaintings === runtimePaintings
  ) {
    return lastProjectCache.result;
  }
  const { book, scene, idx, hiddenIds, hiddenByScene } = applyAuthoringEdits(
    baseBook,
    sceneIndex,
    overrides,
    runtimePaintings,
  );
  // Filter hidden holds on non-active scenes too so sibling viewports & transitions stay accurate
  for (let i = 0; i < book.scenes.length; i++) {
    if (i === idx) continue;
    const scHidden = hiddenByScene.get(i);
    if (scHidden && scHidden.size > 0 && book.scenes[i]?.holds) {
      book.scenes[i].holds = pruneDanglingHolds(
        filterHiddenHolds(book.scenes[i].holds!, scHidden, new Set<string>()),
      );
    }
  }
  const holds = scene.holds ?? {};

  let nextHolds: Record<string, BookHold> = {};

  if (focusedEntityId) {
    const container = findHoldContainer(holds, focusedEntityId);
    const focusedHold = container?.[focusedEntityId];
    if (focusedHold) {
      const keptIds = new Set<string>();
      const isolatedRoot: BookHold = { ...focusedHold };
      delete isolatedRoot.on;
      if (
        isolatedRoot.children &&
        typeof isolatedRoot.children === 'object' &&
        !Array.isArray(isolatedRoot.children)
      ) {
        const filteredKids = filterHiddenHolds(isolatedRoot.children, hiddenIds, keptIds);
        if (Object.keys(filteredKids).length > 0) isolatedRoot.children = filteredKids;
        else delete isolatedRoot.children;
      }
      nextHolds[focusedEntityId] = isolatedRoot;
      keptIds.add(focusedEntityId);

      // Also include any flat `hold.on` descendants of the focused entity (transitively)
      let added = true;
      while (added) {
        added = false;
        for (const [cid, ch] of Object.entries(holds)) {
          if (
            !keptIds.has(cid) &&
            !hiddenIds.has(cid) &&
            typeof ch?.on === 'string' &&
            keptIds.has(ch.on)
          ) {
            nextHolds[cid] = ch;
            keptIds.add(cid);
            added = true;
          }
        }
      }
    }
  } else {
    nextHolds = filterHiddenHolds(holds, hiddenIds, new Set<string>());
  }

  // Project painted backplates according to hiddenIds & focusedEntityId
  if (Array.isArray(book.backplates)) {
    const focusIsBackplate = Boolean(
      focusedEntityId && book.backplates.some((bp) => bp.id === focusedEntityId),
    );
    book.backplates = book.backplates.map((bp) => ({
      ...bp,
      visible:
        bp.visible !== false &&
        !hiddenIds.has(bp.id) &&
        (!focusedEntityId || bp.id === focusedEntityId),
    }));
    if (focusIsBackplate) {
      // Keep scene holds filtered normally; highlight mask in rendererCore hides foreground particles cleanly
      nextHolds = filterHiddenHolds(holds, hiddenIds, new Set<string>());
    }
  }

  scene.holds = pruneDanglingHolds(nextHolds);
  book.scenes[idx] = scene;
  lastProjectCache = { baseBook, sceneIndex, overrides, focusedEntityId, runtimePaintings, result: book };
  return book;
}

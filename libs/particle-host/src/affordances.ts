// Pure, zero-DOM host affordance helpers for Brushwork books.
// Exposes the generic `DotworkInterface`-aligned contract that external hosts
// (desktop apps, web pages, iOS/SwiftUI hosts, or voice-driven LLMs) use to:
//   1. Introspect named Paperclip entities (`@id`, `label`, `parts`, `forms`), scenes,
//      manners, look knobs, drivers, and cues (`describeBookInterface`).
//   2. Resolve spoken/natural entity & part references to canonical Paperclip `@id`s
//      (`resolveEntityByReference`).
//   3. Evaluate continuous external driver signals (scroll, audio level, wind, proximity...)
//      into live look overrides and per-entity actor transforms (`evaluateDriverBindings`).
//   4. Resolve named cues or ad-hoc partial hold patches into interruptible `book.state()`
//      transitions (`resolveCueTransition`).

import type {
  BookCue,
  BookDocument,
  BookDriverSpec,
  BookDriverTarget,
  BookEntityDescriptor,
  BookHold,
  BookInterfaceSnapshot,
} from './protocol.ts';
import type { BridgeActorTransform } from './behaviorBridge.ts';

export type DriverBindingMap = Record<string, BookDriverSpec>;

export interface EvaluatedDrivers {
  lookOverrides: Record<string, number>;
  entityTransforms: Record<string, BridgeActorTransform>;
  scrubTick: number | null;
  hasEntityTransforms: boolean;
}

export interface ResolvedCueTransition {
  sceneIndex?: number;
  statePatch?: Record<string, unknown>;
  manner?: string;
  durationSecs?: number;
  look?: Record<string, unknown>;
}

export interface ResolvedEntityMatch {
  entityId: string;
  part?: string;
  descriptor: BookEntityDescriptor;
  score: number;
}

const DEFAULT_LOOK_KNOBS: ReadonlyArray<{
  id: string;
  label: string;
  min: number;
  max: number;
  fallback: number;
}> = [
  { id: 'vivid', label: 'Vivid', min: 0, max: 2, fallback: 1 },
  { id: 'fat', label: 'Stroke Weight', min: 0.4, max: 3, fallback: 1.5 },
  { id: 'dab', label: 'Dab Texture', min: 0, max: 1, fallback: 0.65 },
  { id: 'paper', label: 'Paper Tooth', min: 0, max: 1, fallback: 0.2 },
  { id: 'relief', label: 'Relief', min: 0, max: 1, fallback: 0.1 },
  { id: 'grain', label: 'Bristle Grain', min: 0, max: 1, fallback: 0.3 },
  { id: 'glow', label: 'Glow', min: 0, max: 2, fallback: 0 },
  { id: 'twinkle', label: 'Twinkle', min: 0, max: 1, fallback: 0 },
  { id: 'strength', label: 'Strength', min: 0.1, max: 2, fallback: 1 },
];

function applyCurve(t: number, curve?: 'linear' | 'smooth' | 'easeIn' | 'easeOut'): number {
  const u = Math.max(0, Math.min(1, t));
  switch (curve) {
    case 'smooth':
      return u * u * (3 - 2 * u);
    case 'easeIn':
      return u * u;
    case 'easeOut':
      return 1 - (1 - u) * (1 - u);
    default:
      return u;
  }
}

function collectEntityParts(book: BookDocument, entity: Record<string, unknown>): string[] {
  const paintings = (book.paintings ?? {}) as Record<string, { parts?: unknown }>;
  const found = new Set<string>();
  const forms = (entity.forms ?? {}) as Record<string, Record<string, unknown>>;
  for (const form of Object.values(forms)) {
    if (!form || typeof form !== 'object') continue;
    const pName = typeof form.painting === 'string' ? form.painting : null;
    if (pName && Array.isArray(paintings[pName]?.parts)) {
      for (const part of paintings[pName]!.parts as unknown[]) {
        if (typeof part === 'string' && part.trim()) found.add(part.trim());
      }
    }
    const swings = Array.isArray(form.swing) ? form.swing : form.swing ? [form.swing] : [];
    for (const sw of swings) {
      if (sw && typeof sw === 'object' && typeof (sw as { part?: unknown }).part === 'string') {
        found.add((sw as { part: string }).part);
      }
    }
  }
  return Array.from(found);
}

/** Merge declarative `book.drivers` with any live runtime driver bindings. */
export function mergeDriverSpecs(
  book: BookDocument | null | undefined,
  runtimeDrivers?: DriverBindingMap,
): DriverBindingMap {
  const out: DriverBindingMap = {};
  const raw = book?.drivers;
  if (raw && typeof raw === 'object') {
    for (const [id, spec] of Object.entries(raw)) {
      if (!spec || typeof spec !== 'object') continue;
      out[id] = {
        ...spec,
        bindings: Array.isArray(spec.bindings) ? [...spec.bindings] : [],
      };
    }
  }
  if (runtimeDrivers) {
    for (const [id, spec] of Object.entries(runtimeDrivers)) {
      const prev = out[id];
      out[id] = {
        label: spec.label ?? prev?.label ?? id,
        kind: spec.kind ?? prev?.kind ?? 'number',
        default: spec.default ?? prev?.default ?? 0,
        min: spec.min ?? prev?.min ?? 0,
        max: spec.max ?? prev?.max ?? 1,
        bindings: [
          ...(prev?.bindings ?? []),
          ...(Array.isArray(spec.bindings) ? spec.bindings : []),
        ],
      };
    }
  }
  if (!out.scroll) {
    out.scroll = {
      label: 'Scroll',
      kind: 'number',
      default: 0,
      min: 0,
      max: 1,
      bindings: [{ kind: 'time', maxTicks: 360 }],
    };
  }
  return out;
}

/** Extract the complete host-facing `BookInterfaceSnapshot` for external hosts & LLMs. */
export function describeBookInterface(
  book: BookDocument | null | undefined,
  driverValues: Record<string, number> = {},
  runtimeDrivers?: DriverBindingMap,
  liveLook?: Record<string, unknown> | null,
): BookInterfaceSnapshot {
  if (!book) {
    return {
      title: 'Untitled',
      entities: [],
      scenes: [],
      manners: [],
      knobs: [],
      drivers: [],
      cues: [],
    };
  }

  const scenesRaw = Array.isArray(book.scenes) ? book.scenes : [];
  const entitySceneMap = new Map<string, string[]>();
  const scenes = scenesRaw.map((sc, index) => {
    const label = typeof sc?.name === 'string' && sc.name.trim() ? sc.name.trim() : `Scene ${index + 1}`;
    const entityIds = Object.keys(sc?.holds ?? {});
    for (const eid of entityIds) {
      const list = entitySceneMap.get(eid) ?? [];
      list.push(label);
      entitySceneMap.set(eid, list);
    }
    return { id: label, index, label, entityIds };
  });

  const entities: BookEntityDescriptor[] = Object.entries(book.entities ?? {}).map(([id, rawEnt]) => {
    const ent = (rawEnt ?? {}) as Record<string, unknown>;
    const label = typeof ent.label === 'string' && ent.label.trim() ? ent.label.trim() : id;
    const forms =
      ent.forms && typeof ent.forms === 'object' ? Object.keys(ent.forms as Record<string, unknown>) : [];
    const parts = collectEntityParts(book, ent);
    return {
      id,
      label,
      parts,
      forms,
      scenes: entitySceneMap.get(id) ?? [],
    };
  });

  const changes = (book.changes ?? {}) as Record<string, unknown>;
  const manners = typeof changes === 'object' && changes ? Object.keys(changes) : [];

  const bookLook =
    (book.look && typeof book.look === 'object' ? (book.look as Record<string, unknown>) : {}) ?? {};
  const knobs = DEFAULT_LOOK_KNOBS.map((k) => {
    const liveVal = liveLook?.[k.id];
    const bookVal = bookLook[k.id];
    const value =
      typeof liveVal === 'number' && Number.isFinite(liveVal)
        ? liveVal
        : typeof bookVal === 'number' && Number.isFinite(bookVal)
          ? bookVal
          : k.fallback;
    return {
      id: k.id,
      label: k.label,
      group: 'look' as const,
      min: k.min,
      max: k.max,
      value,
    };
  });

  const mergedDrivers = mergeDriverSpecs(book, runtimeDrivers);
  const drivers = Object.entries(mergedDrivers).map(([id, spec]) => ({
    id,
    label: spec.label ?? id,
    value: typeof driverValues[id] === 'number' ? driverValues[id]! : (spec.default ?? 0),
    min: spec.min ?? 0,
    max: spec.max ?? 1,
    bindings: spec.bindings ?? [],
  }));

  const rawCues = book.cues && typeof book.cues === 'object' ? book.cues : {};
  const cues = Object.entries(rawCues).map(([id, cue]) => ({
    id,
    label: cue?.label ?? id,
    scene: cue?.scene,
    manner: cue?.manner,
  }));
  if (cues.length === 0) {
    cues.push({ id: 'pulse', label: 'Pulse', scene: undefined, manner: undefined });
  }

  return {
    title:
      typeof (book as { title?: unknown }).title === 'string'
        ? String((book as { title?: unknown }).title)
        : (book.name ?? 'Untitled'),
    entities,
    scenes,
    manners,
    knobs,
    drivers,
    cues,
  };
}

function tokenize(s: string): string[] {
  return s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim()
    .split(/\s+/)
    .filter((tok) => tok.length > 0 && tok !== 'the' && tok !== 'a' && tok !== 'an' && tok !== 'of');
}

/**
 * Resolve a spoken or natural-language reference (e.g. `"the butterfly"`, `"left wing"`,
 * `"golden thread"`, `"bindu_core"`) to its canonical Paperclip entity `@id` (and optional `part`).
 */
export function resolveEntityByReference(
  book: BookDocument | null | undefined,
  query: string,
): ResolvedEntityMatch | null {
  const clean = query.trim().toLowerCase();
  if (!book || !clean) return null;
  const iface = describeBookInterface(book);
  const qTokens = tokenize(clean);

  let best: ResolvedEntityMatch | null = null;
  for (const desc of iface.entities) {
    const idLow = desc.id.toLowerCase();
    const labelLow = desc.label.toLowerCase();
    let score = 0;
    let matchedPart: string | undefined;

    if (idLow === clean) score = 100;
    else if (labelLow === clean) score = 95;
    else if (idLow.includes(clean) || labelLow.includes(clean)) score = 75;
    else {
      const targetTokens = new Set([...tokenize(desc.id), ...tokenize(desc.label)]);
      let overlap = 0;
      for (const t of qTokens) {
        if (targetTokens.has(t)) overlap++;
      }
      if (overlap > 0 && qTokens.length > 0) {
        score = Math.round((overlap / qTokens.length) * 60) + overlap * 4;
      }
    }

    // Also match sub-parts (e.g. "left wing" -> entity craig_butterfly, part "left_wing")
    for (const part of desc.parts) {
      const partLow = part.toLowerCase();
      const partNorm = partLow.replace(/_/g, ' ');
      if (clean === partLow || clean === partNorm || clean.includes(partNorm)) {
        matchedPart = part;
        score = Math.max(score, 80);
      } else {
        const pTokens = tokenize(part);
        const hits = pTokens.filter((t) => qTokens.includes(t)).length;
        if (hits > 0 && hits === pTokens.length) {
          matchedPart = part;
          score = Math.max(score, 68);
        }
      }
    }

    if (score > 0 && (!best || score > best.score)) {
      best = { entityId: desc.id, part: matchedPart, descriptor: desc, score };
    }
  }
  return best;
}

/**
 * Evaluate all active continuous drivers against their declared/runtime bindings.
 * Produces live look overrides, additive/multiplicative per-entity transforms, and optional time scrub.
 */
export function evaluateDriverBindings(
  driverValues: Record<string, number>,
  driverSpecs: DriverBindingMap,
): EvaluatedDrivers {
  const lookOverrides: Record<string, number> = {};
  const entityTransforms: Record<string, BridgeActorTransform> = {};
  let scrubTick: number | null = null;
  let hasEntityTransforms = false;

  for (const [driverId, spec] of Object.entries(driverSpecs)) {
    const rawVal = driverValues[driverId];
    if (typeof rawVal !== 'number' || !Number.isFinite(rawVal)) continue;
    const min = spec.min ?? 0;
    const max = spec.max ?? 1;
    const span = max - min;
    const norm = span !== 0 ? Math.max(0, Math.min(1, (rawVal - min) / span)) : 0;

    for (const binding of spec.bindings ?? []) {
      if (binding.kind === 'time') {
        const maxTicks = typeof binding.maxTicks === 'number' && binding.maxTicks > 0 ? binding.maxTicks : 360;
        scrubTick = Math.round(norm * maxTicks);
        continue;
      }
      const eased = applyCurve(norm, binding.curve);
      const val = binding.from + (binding.to - binding.from) * eased;

      if (binding.kind === 'look') {
        lookOverrides[binding.key] = val;
      } else if (binding.kind === 'entity') {
        const cur = entityTransforms[binding.entityId] ?? {};
        if (binding.prop === 'x') cur.x = (cur.x ?? 0) + val;
        else if (binding.prop === 'y') cur.y = (cur.y ?? 0) + val;
        else if (binding.prop === 'z') cur.z = (cur.z ?? 0) + val;
        else if (binding.prop === 'scale') cur.scale = (cur.scale ?? 1) * val;
        else if (binding.prop === 'opacity') cur.opacity = (cur.opacity ?? 1) * val;
        entityTransforms[binding.entityId] = cur;
        hasEntityTransforms = true;
      }
    }
  }

  return { lookOverrides, entityTransforms, scrubTick, hasEntityTransforms };
}

function resolveSceneRef(book: BookDocument, ref: string | number): number | undefined {
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  if (typeof ref === 'number' && Number.isInteger(ref) && ref >= 0 && ref < scenes.length) {
    return ref;
  }
  if (typeof ref === 'string') {
    const idx = scenes.findIndex((s) => s?.name === ref);
    if (idx >= 0) return idx;
  }
  return undefined;
}

/**
 * Resolve either a named cue (`book.cues[cueId]`) or an ad-hoc partial hold patch
 * into a concrete scene jump or `book.state()` partial morph target.
 */
export function resolveCueTransition(
  book: BookDocument | null | undefined,
  currentSceneIndex: number,
  cueOrPatch: string | { holds: Record<string, Partial<BookHold>>; after?: string | number; manner?: string; durationSecs?: number },
): ResolvedCueTransition | null {
  if (!book) return null;
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  const clampedCurrent = Math.max(0, Math.min(currentSceneIndex, Math.max(0, scenes.length - 1)));

  let cue: BookCue | undefined;
  if (typeof cueOrPatch === 'string') {
    cue = book.cues?.[cueOrPatch];
    if (!cue) return null;
  } else {
    cue = cueOrPatch;
  }

  const out: ResolvedCueTransition = {
    manner: cue.manner,
    durationSecs: cue.durationSecs,
    look: cue.look && typeof cue.look === 'object' ? { ...cue.look } : undefined,
  };

  if (cue.holds && typeof cue.holds === 'object' && Object.keys(cue.holds).length > 0) {
    const baseIdx =
      cue.after !== undefined ? (resolveSceneRef(book, cue.after) ?? clampedCurrent) : clampedCurrent;
    const baseScene = scenes[baseIdx];
    const baseName =
      typeof baseScene?.name === 'string' && baseScene.name.trim()
        ? baseScene.name
        : `scene-${baseIdx}`;
    const mergedHolds: Record<string, BookHold> = {};
    for (const [eid, patch] of Object.entries(cue.holds)) {
      const existing = (baseScene?.holds?.[eid] ?? {}) as BookHold;
      mergedHolds[eid] = { ...existing, ...patch };
    }
    out.statePatch = {
      after: baseName,
      holds: mergedHolds,
    };
    return out;
  }

  if (cue.scene !== undefined) {
    const idx = resolveSceneRef(book, cue.scene);
    if (idx !== undefined) {
      out.sceneIndex = idx;
      return out;
    }
  }

  return out.look ? out : null;
}

// Pure playback policy for `engines/brushwork` (no DOM, no WASM, no GPU): which books the portable
// Rust renderer may play, the one-copy rule for planes the JS host shows, the portable clock, the
// transition override / restore contract, and opening a GPU runner + engine with cleanup on failure.

import { requiredCapabilities, type DotworkBundleJson } from '../bundle.ts';
import { isDwptRef } from '../dwpt.ts';
import { DotworkError } from '../types.ts';

type Json = Record<string, unknown>;

const isObj = (v: unknown): v is Json => Boolean(v) && typeof v === 'object' && !Array.isArray(v);
const own = (o: Json, k: string) => Object.prototype.hasOwnProperty.call(o, k);

/**
 * Pure capability + plane-coverage gate deciding whether `@dotwork/player` should execute a
 * Brushwork bundle on the Rust WASM + `PortableGpu` engine vs. the JS Brushwork host.
 *
 * Bundles declaring `brushwork-js` (JS-only shapes like `earth`/`curve`, legacy looks, hold `spin`,
 * etc.) MUST stay on the JS host even when compiled `portableGpu` passes are present.
 */
export function shouldUsePortableBrushwork(
  bundle: DotworkBundleJson,
  rawBook: Record<string, unknown> | null,
  hasAsset: (key: string) => boolean,
): boolean {
  if (requiredCapabilities(bundle).includes('brushwork-js')) return false;
  const pg = (bundle as { portableGpu?: { passes?: unknown } }).portableGpu;
  if (!pg || !Array.isArray(pg.passes) || pg.passes.length === 0) return false;
  if (!rawBook || typeof rawBook.entities !== 'object') return false;
  return portablePlaneCoverage(rawBook, hasAsset).ok;
}

/** Book-level planes the JS host draws: an `id`, not `visible: false`, not fully transparent. */
function visiblePlanes(book: Json): Json[] {
  const plates = Array.isArray(book.backplates) ? book.backplates : [];
  return plates.filter(
    (p): p is Json =>
      isObj(p) &&
      typeof p.id === 'string' &&
      p.id.length > 0 &&
      p.visible !== false &&
      !(typeof p.opacity === 'number' && p.opacity <= 0),
  );
}

/** A painting name that resolves to a real painting of the book (a `.dwpt` ref only with its asset). */
function realPainting(book: Json, painting: unknown, hasAsset?: (key: string) => boolean): boolean {
  if (typeof painting !== 'string' || !painting) return false;
  const paintings = isObj(book.paintings) ? book.paintings : null;
  if (!paintings || !own(paintings, painting)) return false;
  const entry = paintings[painting];
  if (isDwptRef(entry)) return hasAsset ? hasAsset(entry.asset) : true;
  return isObj(entry);
}

/** A real painting the plate may stand for: its explicit `painting` binding when it has one. */
function standsFor(book: Json, plate: Json, painting: unknown, hasAsset?: (key: string) => boolean): boolean {
  const bound = typeof plate.painting === 'string' && plate.painting ? plate.painting : undefined;
  return (bound === undefined || painting === bound) && realPainting(book, painting, hasAsset);
}

/** `some` over a scene's visible holds and, recursively, their `children`. */
function someHold(holds: unknown, pred: (key: string, hold: Json) => boolean): boolean {
  if (!isObj(holds)) return false;
  for (const [key, hold] of Object.entries(holds)) {
    if (!isObj(hold)) continue;
    if (hold.visible === false) continue;
    if (typeof hold.alpha === 'number' && hold.alpha <= 0) continue;
    if (pred(key, hold) || someHold(hold.children, pred)) return true;
  }
  return false;
}

/**
 * Whether the Rust decoder (`dotwork-runtime` `BrushworkEngine`) paints this hold from a real
 * painting: its definition is `of` (else its key), and the form it shows is `as` when the
 * definition has it, else `main`, else (order-independent) every form must be painted.
 */
function rustHoldPainted(book: Json, key: string, hold: Json, plate: Json, hasAsset?: (key: string) => boolean): boolean {
  const defs = isObj(book.entities) ? book.entities : {};
  const def = defs[typeof hold.of === 'string' ? hold.of : key];
  if (!isObj(def) || !isObj(def.forms)) return false;
  const forms = Object.entries(def.forms).filter((e): e is [string, Json] => isObj(e[1]));
  if (forms.length === 0) return false;
  const as = typeof hold.as === 'string' ? hold.as : 'main';
  const named = forms.find(([name]) => name === as) ?? forms.find(([name]) => name === 'main');
  return (named ? [named] : forms).every(([, form]) => standsFor(book, plate, form.painting, hasAsset));
}

export interface PlaneCoverage {
  /** Every visible plane is stood in for by a painted hold in every scene. */
  ok: boolean;
  /** Visible plane ids with no painted hold in at least one scene. */
  uncovered: string[];
}

/**
 * The portable renderer never draws a book-level `Backplate` image: it only moves the painted hold
 * whose key is the plane's `id` (nested `children` and `of` definitions included), painted from the
 * plane's `painting` when it binds one. A book is safe to play there only when every visible plane
 * has such a hold in every scene; otherwise an image-only plane would silently vanish.
 */
export function portablePlaneCoverage(book: Json, hasAsset?: (key: string) => boolean): PlaneCoverage {
  const planes = visiblePlanes(book);
  if (planes.length === 0) return { ok: true, uncovered: [] };
  const scenes = (Array.isArray(book.scenes) ? book.scenes : []).filter(isObj);
  const missing = planes.filter(
    (plate) =>
      scenes.length === 0 ||
      !scenes.every((scene) =>
        someHold(scene.holds, (key, hold) => key === plate.id && rustHoldPainted(book, key, hold, plate, hasAsset)),
      ),
  );
  const uncovered = [...new Set(missing.map((p) => p.id as string))];
  return { ok: uncovered.length === 0, uncovered };
}

/** Inline plane imagery that needs no fetch: decoded `pixels`, or a `data:` URL. */
export function hasInlinePlaneImagery(plate: unknown): boolean {
  if (!isObj(plate)) return false;
  if (plate.pixels && Number(plate.width) > 0 && Number(plate.height) > 0) return true;
  return typeof plate.imageUrl === 'string' && plate.imageUrl.trim().startsWith('data:');
}

/** The painting name the JS host (particle-shapes `said.js`) shows this hold from, if any. */
function jsHoldPainting(book: Json, key: string, said: Json): unknown {
  const defs = isObj(book.entities) ? book.entities : {};
  const def = said.is !== undefined ? said.is : defs[typeof said.of === 'string' ? said.of : key];
  if (!isObj(def)) return undefined;
  // A shorthand painted entity (`painting` without `forms`) is lowered to one form by the host.
  if (!isObj(def.forms)) return def.painting;
  const names = Object.keys(def.forms);
  const as = typeof said.as === 'string' ? said.as : names[0];
  const form = as === undefined ? undefined : def.forms[as];
  return isObj(form) ? form.painting : undefined;
}

function mentions(value: unknown, id: string, depth = 0): boolean {
  if (value === id) return true;
  if (depth > 8) return false;
  if (Array.isArray(value)) return value.some((v) => mentions(v, id, depth + 1));
  if (isObj(value)) return Object.values(value).some((v) => mentions(v, id, depth + 1));
  return false;
}

/** A placing names `id` in anything but what it is (`of` / `is` / `as`) or its `children`. */
function placingMentions(hold: Json, id: string): boolean {
  for (const [k, v] of Object.entries(hold)) {
    if (k === 'children' || k === 'of' || k === 'is' || k === 'as') continue;
    if (mentions(v, id)) return true;
  }
  return false;
}

/** Every hold keyed `id` in every scene, at any depth; `derived` when its scene says `after`. */
function occurrences(scenes: readonly unknown[], id: string): Array<{ hold: unknown; derived: boolean }> {
  const out: Array<{ hold: unknown; derived: boolean }> = [];
  for (const scene of scenes) {
    if (!isObj(scene) || !isObj(scene.holds)) continue;
    const derived = scene.after !== undefined && scene.after !== null;
    const stack: Json[] = [scene.holds];
    while (stack.length > 0) {
      const holds = stack.pop()!;
      for (const [key, hold] of Object.entries(holds)) {
        if (key === id) out.push({ hold, derived });
        if (isObj(hold) && isObj(hold.children)) stack.push(hold.children);
      }
    }
  }
  return out;
}

function pruneHolds(holds: Json, drop: { has(key: string): boolean }): Json {
  let changed = false;
  const out: Json = {};
  for (const [key, hold] of Object.entries(holds)) {
    if (drop.has(key)) {
      changed = true;
      continue;
    }
    if (isObj(hold) && isObj(hold.children)) {
      const children = pruneHolds(hold.children, drop);
      if (children !== hold.children) {
        changed = true;
        out[key] = { ...hold, children };
        continue;
      }
    }
    out[key] = hold;
  }
  return changed ? out : holds;
}

export interface PlaneDuplicates {
  /** The book to show (the given one when nothing was removed; never mutated). */
  book: Json;
  /** Painted holds removed because their plane image is shown instead. */
  removed: string[];
  /** Painted duplicates kept, and why removing them was not safe. */
  kept: Array<{
    id: string;
    reason: 'offstage' | 'after' | 'children' | 'not-painted' | 'mismatched' | 'referenced' | 'only-hold';
  }>;
}

/**
 * The JS host draws a book-level plane image AND a painted hold of the same id (the multiplane
 * peel's painted stand-in), so a packed book would show the plane twice. Where the plane's image
 * is available (`imageryAvailable`), drop the painted duplicate and keep the image. Only verified
 * duplicates go: the hold must resolve to a real painting (the plane's `painting` when it binds
 * one), be named by no other hold (`on`, `under`, `follows`, ...), not be a cast actor with an
 * `offstage`, not be restated by an `after` scene, hold only children that are duplicates too (a
 * cottage goes with its window light, never with a pollen actor), and not be all a scene holds.
 * Every other painted actor is kept.
 */
export function withoutPaintedPlaneDuplicates(book: Json, imageryAvailable: (plate: Json) => boolean): PlaneDuplicates {
  const unchanged: PlaneDuplicates = { book, removed: [], kept: [] };
  const plates = visiblePlanes(book).filter(imageryAvailable);
  const ids = new Set(plates.map((p) => p.id as string));
  if (ids.size === 0 || !Array.isArray(book.scenes)) return unchanged;
  const scenes = book.scenes as unknown[];
  const cast = isObj(book.cast) ? book.cast : {};
  const kept: PlaneDuplicates['kept'] = [];
  // Each verified duplicate with its holds (to check their children once every duplicate is known).
  const drop = new Map<string, Json[]>();

  const placings: Json[] = [];
  for (const scene of scenes) {
    if (!isObj(scene)) continue;
    someHold(scene.holds, (_key, hold) => {
      placings.push(hold);
      return false;
    });
  }
  for (const actor of Object.values(cast)) if (isObj(actor)) placings.push(actor);

  for (const id of ids) {
    const actor = isObj(cast[id]) ? cast[id] : null;
    if (actor && actor.offstage !== undefined) {
      kept.push({ id, reason: 'offstage' });
      continue;
    }
    const found = occurrences(scenes, id);
    if (found.length === 0) continue;
    let reason: PlaneDuplicates['kept'][number]['reason'] | null = null;
    for (const { hold, derived } of found) {
      const painting = isObj(hold) ? jsHoldPainting(book, id, actor ? { ...actor, ...hold } : hold) : undefined;
      if (derived) reason = 'after';
      else if (!realPainting(book, painting)) reason = 'not-painted';
      else if (!plates.some((p) => p.id === id && standsFor(book, p, painting))) reason = 'mismatched';
      if (reason) break;
    }
    if (!reason && placings.some((p) => placingMentions(p, id))) reason = 'referenced';
    if (reason) kept.push({ id, reason });
    else drop.set(id, found.map((f) => f.hold as Json));
  }

  // Until stable: a parent goes only with all its children (removing it removes them), and a
  // scene never ends up holding nothing.
  for (let changed = true; changed; ) {
    changed = false;
    for (const [id, holds] of drop) {
      if (holds.some((h) => isObj(h.children) && Object.keys(h.children).some((k) => !drop.has(k)))) {
        drop.delete(id);
        kept.push({ id, reason: 'children' });
        changed = true;
      }
    }
    for (const scene of scenes) {
      if (!isObj(scene) || !isObj(scene.holds) || (scene.after !== undefined && scene.after !== null)) continue;
      const keys = Object.keys(scene.holds);
      if (keys.length > 0 && keys.every((k) => drop.has(k))) {
        for (const k of keys) {
          drop.delete(k);
          kept.push({ id: k, reason: 'only-hold' });
        }
        changed = true;
      }
    }
  }
  if (drop.size === 0) return { ...unchanged, kept };

  const nextScenes = scenes.map((scene) => {
    if (!isObj(scene) || !isObj(scene.holds)) return scene;
    const holds = pruneHolds(scene.holds, drop);
    return holds === scene.holds ? scene : { ...scene, holds };
  });
  return { book: { ...book, scenes: nextScenes }, removed: [...drop.keys()], kept };
}

// ---------------------------------------------------------------------------------------------
// Portable clock

/** The clocks a portable frame reads (`ReaderClock`). */
export interface PortableClock {
  transition_secs: number;
  ambient_secs: number;
  calm: boolean;
}

export interface PortableTick {
  /** Step the engine (false: the same frame again; redraw the last step). */
  step: boolean;
  /** Ambient seconds: idle motion (sway, drift, swirl). */
  time: number;
  /** Transition-clock seconds since the last step: scene passages advance by this. */
  dt: number;
}

const finiteOr = (v: unknown, fallback: number) => (typeof v === 'number' && Number.isFinite(v) ? v : fallback);

/**
 * Steps the portable engine by the player's clocks (`clock.ts`): passages advance on the transition
 * clock (it always runs), idle motion reads ambient time (it stops while paused or calm). The same
 * clock at the same size, with no input since, is the same frame: no step, no forced delta. Time
 * that runs backwards is a discontinuity (dt 0, re-synced), never an absolute value.
 */
export class PortableClockStepper {
  private last: number | null = null;
  private lastAmbient: number | null = null;
  private lastKey = '';
  private dirty = true;

  /** Input changed what the next frame shows (pointer, driver): step it even at the same clock. */
  invalidate(): void {
    this.dirty = true;
  }

  /** A control that starts a passage (scene, reset) at `clock`: its time counts from here. */
  anchor(clock: PortableClock): void {
    const t = finiteOr(clock.transition_secs, 0);
    this.last = this.last === null ? t : Math.max(this.last, t);
    this.dirty = true;
  }

  next(clock: PortableClock, width: number, height: number): PortableTick {
    const t = finiteOr(clock.transition_secs, 0);
    const time = finiteOr(clock.ambient_secs, 0);
    const key = `${width}x${height}:${clock.calm ? 1 : 0}`;
    if (!this.dirty && this.last === t && this.lastAmbient === time && this.lastKey === key) {
      return { step: false, time, dt: 0 };
    }
    const elapsed = this.last === null ? 0 : t - this.last;
    this.last = t;
    this.lastAmbient = time;
    this.lastKey = key;
    this.dirty = false;
    return { step: true, time, dt: elapsed > 0 ? elapsed : 0 };
  }
}

// ---------------------------------------------------------------------------------------------
// Transitions

/**
 * Whether the book authors its passages (`dotwork-runtime` starts such an engine on the authored
 * styles): a book or scene `change`, or a `transition` on a hold or on the definition it is `of`.
 */
export function authoredPassages(book: Json): boolean {
  if (book.change !== undefined && book.change !== null) return true;
  const defs = isObj(book.entities) ? book.entities : {};
  const scenes = (Array.isArray(book.scenes) ? book.scenes : []).filter(isObj);
  return scenes.some(
    (scene) =>
      (scene.change !== undefined && scene.change !== null) ||
      someHold(scene.holds, (key, hold) => {
        if (hold.transition !== undefined && hold.transition !== null) return true;
        const def = defs[typeof hold.of === 'string' ? hold.of : key];
        return isObj(def) && def.transition !== undefined && def.transition !== null;
      }),
  );
}

export interface TransitionTarget {
  setTransition(mode: string, strength: number, fade: number, seed: number): boolean;
}

export interface TransitionControl {
  /** A scene control's `brushwork` options: an explicit wind for this passage, or none. */
  scene(brushwork: Record<string, unknown> | null | undefined): void;
  /** Back to the book's own transitions. */
  reset(): void;
}

/**
 * An explicit `kind` (with its supported `strength`, `fade`, `seed`) overrides one passage; a later
 * scene without one, an unknown kind, or a reset returns to the book's own transitions: the
 * authored styles (`paperclip`) when the book authors any, else the historic morph (`original`).
 */
export function createTransitionControl(engine: TransitionTarget, authored: boolean): TransitionControl {
  let overridden = false;
  const restore = () => {
    if (!overridden) return;
    engine.setTransition(authored ? 'paperclip' : 'original', 1, 0, 0);
    overridden = false;
  };
  return {
    scene(brushwork) {
      const kind = brushwork?.kind;
      if (typeof kind !== 'string' || !kind) return restore();
      const authoredKind = kind === 'paperclip';
      const strength = finiteOr(brushwork?.strength, 1);
      const fade = finiteOr(brushwork?.fade, authoredKind ? 0 : 0.5);
      const rawSeed = brushwork?.seed;
      const seed =
        typeof rawSeed === 'number' && Number.isFinite(rawSeed) && rawSeed >= 0 ? Math.floor(rawSeed) >>> 0 : authoredKind ? 0 : 42;
      if (engine.setTransition(kind, strength, fade, seed)) overridden = true;
      else restore();
    },
    reset: restore,
  };
}

// ---------------------------------------------------------------------------------------------
// Opening a portable session

export function describeError(err: unknown): string {
  if (err instanceof Error) {
    const code = (err as { code?: unknown }).code;
    const msg = err.message || err.name;
    return typeof code === 'string' && code ? `${code}: ${msg}` : msg;
  }
  return String(err);
}

/**
 * Loads the portable renderer's WebAssembly. `false` (with a warning) when it cannot load, so a
 * book that plays on the JS host still plays; an abort is rethrown.
 */
export async function loadPortableRenderer(
  load: () => Promise<unknown>,
  signal: AbortSignal,
  warn: (message: string) => void = console.warn,
): Promise<boolean> {
  try {
    await load();
    return true;
  } catch (err) {
    if (signal.aborted) throw err;
    warn(
      `[dotwork/player] Brushwork could not load its WebAssembly renderer (${describeError(err)}); playing on the JS host instead. Serve \`brushwork_wasm_bg.wasm\` alongside the player as \`application/wasm\`, and allow WebAssembly in the page's Content-Security-Policy.`,
    );
    return false;
  }
}

export interface PortableSessionDeps<C, R extends { dispose(): void }, E extends { free(): void }> {
  makeCanvas(): C;
  /** `null` when WebGPU is unavailable; throws when it is there but fails to start. */
  createWebGpu(canvas: C): Promise<R | null>;
  /** `null` when the canvas has no WebGL2 context; throws when it fails to start. */
  createWebGl2(canvas: C): R | null;
  /** The book's portable engine; throws when it cannot read the book. */
  createEngine(): E;
}

export interface OpenedPortableSession<C, R, E> {
  canvas: C;
  runner: R;
  engine: E;
  backend: 'webgpu' | 'webgl2';
  /** Backends that failed before the one in use (for a diagnostic). */
  failures: string[];
}

/**
 * WebGPU first, then WebGL2 (on a fresh canvas when WebGPU failed after it may have claimed the
 * canvas's context), then the engine. `null` means no GPU at all (use the JS host); a backend that
 * fails unexpectedly with nothing to take over is a `DotworkError('engine')` with what failed; an
 * engine that cannot read the book is a `DotworkError('invalid-bundle')` after the runner is freed.
 */
export async function openPortableSession<C, R extends { dispose(): void }, E extends { free(): void }>(
  deps: PortableSessionDeps<C, R, E>,
): Promise<OpenedPortableSession<C, R, E> | null> {
  const failures: string[] = [];
  let canvas = deps.makeCanvas();
  let runner: R | null = null;
  let backend: 'webgpu' | 'webgl2' = 'webgpu';
  try {
    runner = await deps.createWebGpu(canvas);
  } catch (err) {
    failures.push(`WebGPU (${describeError(err)})`);
    canvas = deps.makeCanvas();
  }
  if (!runner) {
    backend = 'webgl2';
    try {
      runner = deps.createWebGl2(canvas);
    } catch (err) {
      failures.push(`WebGL2 (${describeError(err)})`);
    }
  }
  if (!runner) {
    if (failures.length === 0) return null;
    throw new DotworkError(
      'engine',
      `Brushwork's GPU renderer failed to start: ${failures.join('; ')}. The bundle's compiled portableGpu passes may not suit this browser; re-export the book with \`dotwork export\`, or play it where WebGPU or WebGL2 works.`,
      { failures },
    );
  }
  let engine: E;
  try {
    engine = deps.createEngine();
  } catch (err) {
    runner.dispose();
    throw new DotworkError(
      'invalid-bundle',
      `The portable Brushwork renderer could not read this book: ${describeError(err)}. Re-export it with \`dotwork export\`.`,
      err,
    );
  }
  return { canvas, runner, engine, backend, failures };
}

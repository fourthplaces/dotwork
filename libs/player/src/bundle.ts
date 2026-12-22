// The `.dotwork` bundle as data (dotwork-schema `DotworkBundle`), and what the player reads from it:
// problems that refuse it, required capabilities, the public interface, the reader's render-bundle/v2
// (dotwork-export `published.rs`), and a Brushwork book from a recipe (dotwork-schema `edge.rs`).

import type { ModuleManifest, PublishedBundle, RenderDocument } from '@dotwork/render-host/player-wasm';
import { base64ToBytes, sha256Hex } from './hash.ts';
import type { InterfaceParam, PlayerInterface } from './types.ts';

export interface BundleAssetJson {
  mimeType: string;
  hash: string;
  dataBase64?: string | null;
  chunk?: string | null;
  bytes?: number | null;
  preload?: 'initial' | 'lazy' | 'all' | string | null;
  scene?: string | null;
  [key: string]: unknown;
}

export interface SlotSpecJson {
  id: string;
  kind: string;
  label?: string | null;
  target?: { node: string; port: string } | null;
  fallback?: string | null;
  minChars?: number | null;
  maxChars?: number | null;
  [key: string]: unknown;
}

export type SlotInputJson =
  | { kind: 'text'; text: string }
  | { kind: 'asset'; hash: string }
  | { kind: 'json'; data: unknown }
  | { kind: 'clear' };

export interface RecipePassJson {
  id: string;
  kind: string;
  feedback?: boolean;
  output?: { id?: string; format?: string; scale?: number };
  [key: string]: unknown;
}

export interface RecipeJson {
  format?: string;
  id?: string;
  capabilities?: string[];
  passes?: RecipePassJson[];
  layers?: Array<{ id: string; label?: string; extra?: Record<string, unknown>; [key: string]: unknown }>;
  scenes?: Array<{ id: string; label?: string; extra?: Record<string, unknown>; [key: string]: unknown }>;
  extra?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface DotworkBundleJson {
  format?: string;
  version?: number;
  runtimeClass: string;
  skinHash: string;
  skin: {
    document: RenderDocument;
    modules?: Record<string, ModuleManifest>;
    slots?: SlotSpecJson[];
    stages?: unknown[];
    recipe?: RecipeJson;
    [key: string]: unknown;
  };
  config?: {
    params?: Record<string, Record<string, unknown>>;
    roles?: Record<string, string>;
    scene?: string | null;
    states?: Record<string, Record<string, string>>;
    transition?: { curve?: string; duration?: number; [key: string]: unknown } | null;
    locks?: Array<{ node: string; param: string }>;
    seed?: string | null;
    slots?: Record<string, SlotInputJson>;
    [key: string]: unknown;
  };
  baked?: {
    outputs?: unknown[];
    shaders?: Record<string, { targets: Record<string, unknown>; entry_points?: string[]; [key: string]: unknown }>;
    assets?: Record<string, BundleAssetJson>;
    poster?: string | null;
    platforms?: string[];
    [key: string]: unknown;
  };
  receipt?: unknown;
  capabilities?: unknown;
  [key: string]: unknown;
}

export const DOTWORK_FORMAT = 'dotwork.bundle';
export const DOTWORK_VERSION = 1;
export const PUBLISHED_SCHEMA = 'render-bundle/v2';
export const KNOWN_CAPABILITIES = [
  'wgsl',
  'brushwork-gpu',
  'brushwork-js',
  'web-frame',
  'portable-gpu',
  'gpu-engine-js',
] as const;
const RUNTIME_CLASSES = ['sandboxed-gpu', 'brushwork', 'web-frame', 'portable-gpu'];
const CODE_TYPES = new Set([
  'text/javascript', 'application/javascript', 'application/x-javascript', 'text/ecmascript',
  'application/ecmascript', 'text/html', 'application/xhtml+xml', 'image/svg+xml', 'application/wasm',
]);

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
export const essence = (mime: string) => mime.split(';')[0]!.trim().toLowerCase();
export const isCodeType = (mime: string) => CODE_TYPES.has(essence(mime));
export const isPublishedBundle = (v: unknown): v is PublishedBundle => isObj(v) && v.schema === PUBLISHED_SCHEMA;
export const isDotworkBundle = (v: unknown): v is DotworkBundleJson =>
  isObj(v) &&
  typeof v.runtimeClass === 'string' &&
  (isObj(v.skin) || (v.runtimeClass === 'portable-gpu' && isObj(v.portableGpu)));

/** Why the bundle can't play, one sentence each (the player-relevant part of `problems()`). */
export function bundleProblems(b: DotworkBundleJson): string[] {
  const out: string[] = [];
  if ((b.format ?? DOTWORK_FORMAT) !== DOTWORK_FORMAT) out.push(`The bundle's format is "${b.format}", not "${DOTWORK_FORMAT}".`);
  if ((b.version ?? 1) > DOTWORK_VERSION) {
    out.push(`This bundle was written by a newer Dotwork (bundle version ${b.version}); this player reads version ${DOTWORK_VERSION}.`);
  }
  if (!RUNTIME_CLASSES.includes(b.runtimeClass)) out.push(`Runtime class "${b.runtimeClass}" isn't one this player can run.`);
  if (b.runtimeClass === 'portable-gpu') {
    const pgpu = b.portableGpu;
    if (!isObj(pgpu) || !Array.isArray(pgpu.passes)) {
      out.push('The portable-gpu bundle has no portableGpu.passes array.');
    }
    return out;
  }
  if (!isObj(b.skin) || !isObj(b.skin.document) || !Array.isArray(b.skin.document.nodes)) out.push('The bundle has no skin document.');
  const assets = b.baked?.assets ?? {};
  for (const [key, asset] of Object.entries(assets)) {
    if ((asset.dataBase64 != null) === (asset.chunk != null)) out.push(`Asset "${key}" needs exactly one of dataBase64 or chunk.`);
    if (b.runtimeClass !== 'web-frame' && isCodeType(asset.mimeType)) {
      out.push(`Asset "${key}" is ${asset.mimeType}; only a web-frame bundle may carry scripts or pages.`);
    }
  }
  const poster = b.baked?.poster;
  if (poster && !assets[poster]) out.push(`The poster "${poster}" isn't in baked.assets.`);
  const scene = b.config?.scene;
  if (scene && !(b.skin.document?.scenes ?? []).some((s) => isObj(s) && s.id === scene)) {
    out.push(`The config's scene "${scene}" isn't a scene of the skin.`);
  }
  return out;
}

/** `required_capabilities`: the declaration, the runtime class and the recipe, canonical order. */
export function requiredCapabilities(b: DotworkBundleJson): string[] {
  const words: string[] = [];
  if (Array.isArray(b.capabilities)) for (const w of b.capabilities) if (typeof w === 'string' && w) words.push(w);
  if (b.runtimeClass === 'sandboxed-gpu') words.push('wgsl');
  if (b.runtimeClass === 'web-frame') words.push('web-frame');
  if (b.runtimeClass === 'portable-gpu') words.push('portable-gpu');
  const recipe = b.skin?.recipe;
  if (isObj(recipe)) {
    for (const w of recipe.capabilities ?? []) if (typeof w === 'string' && w) words.push(w);
    for (const pass of recipe.passes ?? []) {
      if (pass.kind === 'wgsl') words.push('wgsl');
      if (pass.kind === 'web-frame') words.push('web-frame');
    }
  }
  const unique = [...new Set(words)];
  const rank = (w: string) => {
    const i = (KNOWN_CAPABILITIES as readonly string[]).indexOf(w);
    return i < 0 ? KNOWN_CAPABILITIES.length : i;
  };
  return unique.map((w, i) => [w, i] as const).sort((a, b2) => rank(a[0]) - rank(b2[0]) || a[1] - b2[1]).map(([w]) => w);
}

/** Which engine plays the bundle. */
export function engineKind(b: DotworkBundleJson): 'wgsl' | 'brushwork' | 'web-frame' | 'portable-gpu' {
  if (b.runtimeClass === 'portable-gpu') return 'portable-gpu';
  if (b.runtimeClass === 'web-frame') return 'web-frame';
  if (b.runtimeClass === 'brushwork' || b.skin?.recipe?.passes?.some((p) => p.kind === 'brushwork')) return 'brushwork';
  return 'wgsl';
}

/** A legacy render-bundle/v2 as a `.dotwork` (assets hashed now, every one inline). */
export function fromPublished(p: PublishedBundle): DotworkBundleJson {
  const assets: Record<string, BundleAssetJson> = {};
  for (const [key, asset] of Object.entries(p.assets ?? {})) {
    const bytes = base64ToBytes(asset.data_base64);
    assets[key] = { mimeType: asset.mime_type, hash: `sha256:${sha256Hex(bytes)}`, dataBase64: asset.data_base64, bytes: bytes.length };
  }
  const slots: SlotSpecJson[] = (p.document.interface?.slots ?? []).map((s) => ({
    id: s.id,
    kind: s.kind,
    label: s.label ?? null,
    target: s.target,
    fallback: p.slot_assets?.[s.id] ?? null,
  }));
  return {
    format: DOTWORK_FORMAT,
    version: 1,
    runtimeClass: 'sandboxed-gpu',
    skinHash: '',
    skin: { document: p.document, modules: p.modules, slots },
    config: {},
    baked: { shaders: p.shaders as never, assets, poster: p.poster ?? null },
  };
}

function tunedDocument(b: DotworkBundleJson, warnings: string[]): RenderDocument {
  const document = structuredClone(b.skin.document);
  const set = (nodeId: string, param: string, value: unknown) => {
    const node = document.nodes.find((n) => n.id === nodeId);
    if (node) node.params = { ...(node.params ?? {}), [param]: value };
    else warnings.push(`${nodeId}.${param} is tuned, and the document has no node "${nodeId}".`);
  };
  for (const [node, values] of Object.entries(b.config?.params ?? {})) {
    for (const [param, value] of Object.entries(values)) set(node, param, value);
  }
  for (const [role, colour] of Object.entries(b.config?.roles ?? {})) {
    const pub = document.interface.roles.find((r) => r.role === role);
    if (pub) for (const t of pub.targets) set(t.node, t.param, colour);
    else warnings.push(`Colour role "${role}" isn't in the public interface; ${colour} was left out.`);
  }
  return document;
}

/** The asset key a slot asset names: a key, or a hash some asset has. */
export function assetKeyFor(b: DotworkBundleJson, hashOrKey: string): string | null {
  const assets = b.baked?.assets ?? {};
  if (assets[hashOrKey]) return hashOrKey;
  return Object.keys(assets).find((k) => assets[k]!.hash === hashOrKey) ?? null;
}

/** Each media slot's asset: the config's fill, else the slot's fallback (`published.rs`). */
export function slotAssets(b: DotworkBundleJson): Record<string, string> {
  const out: Record<string, string> = {};
  for (const slot of b.skin.slots ?? []) {
    const media = slot.kind === 'image' || slot.kind === 'mask';
    const fill = b.config?.slots?.[slot.id];
    let key = fill?.kind === 'asset' ? assetKeyFor(b, fill.hash) : null;
    if (!key && media && slot.fallback) key = assetKeyFor(b, slot.fallback);
    if (key && media) out[slot.id] = key;
  }
  return out;
}

/**
 * dotwork-export `published_bundle`: the render-bundle/v2 a `.dotwork` reads as, with `assets` given
 * as `{ key: base64 }` (all of them for parity, none for the reader's own copy), plus what it left out.
 */
export function toPublished(
  b: DotworkBundleJson,
  assetData: Record<string, string> | null = null,
): { bundle: PublishedBundle; warnings: string[] } {
  const warnings: string[] = [];
  const document = tunedDocument(b, warnings);
  const c = b.config ?? {};
  if (c.scene) warnings.push(`The current scene "${c.scene}" was left out: a render-bundle/v2 starts at its document.`);
  for (const [node, layers] of Object.entries(c.states ?? {})) {
    for (const [layer, state] of Object.entries(layers)) warnings.push(`${node}'s layer "${layer}" pinned to "${state}" was left out.`);
  }
  if (c.transition) warnings.push('The transition override was left out.');
  if (c.locks?.length) warnings.push(`${c.locks.length} locked param(s) were left out: a render-bundle/v2 has no locks.`);
  if (c.seed) warnings.push(`The seed "${c.seed}" was left out: a render-bundle/v2 has no bundle seed.`);
  for (const slot of b.skin.slots ?? []) {
    const fill = c.slots?.[slot.id];
    if (fill?.kind === 'text') warnings.push(`Slot "${slot.id}"'s text was left out: a render-bundle/v2 carries media slots only.`);
    if (fill?.kind === 'json') warnings.push(`Slot "${slot.id}"'s JSON was left out: a render-bundle/v2 carries media slots only.`);
  }
  const slots = slotAssets(b);
  const assets: PublishedBundle['assets'] = {};
  if (assetData) {
    for (const [key, asset] of Object.entries(b.baked?.assets ?? {})) {
      assets[key] = { mime_type: asset.mimeType, data_base64: assetData[key] ?? '' };
    }
  }
  return {
    bundle: {
      schema: PUBLISHED_SCHEMA,
      document,
      modules: b.skin.modules ?? {},
      shaders: (b.baked?.shaders ?? {}) as PublishedBundle['shaders'],
      assets,
      ...(assetData && Object.keys(slots).length ? { slot_assets: slots } : {}),
      poster: assetData ? (b.baked?.poster ?? null) : null,
    },
    warnings,
  };
}

/** A dial's sweet range: `press: sweet_range`, or the skin DSL's `sweet: [lo, hi]`. */
function sweetOf(dial: Record<string, unknown> | undefined): [number, number] | null {
  if (!dial) return null;
  const press = dial.press;
  if (isObj(press) && press.policy === 'sweet_range' && typeof press.min === 'number' && typeof press.max === 'number') {
    return [press.min, press.max];
  }
  const s = dial.sweet;
  if (Array.isArray(s) && s.length === 2 && typeof s[0] === 'number' && typeof s[1] === 'number') return [s[0], s[1]];
  return null;
}

const label = (v: unknown): string | null => (isObj(v) && typeof v.label === 'string' ? v.label : null);

/** The public interface as the host sees it. */
export function resolveInterface(b: DotworkBundleJson, supported: string[]): PlayerInterface {
  const engine = engineKind(b);
  const required = requiredCapabilities(b);
  if (engine === 'portable-gpu' && !isObj(b.skin?.document)) {
    return {
      runtimeClass: b.runtimeClass,
      engine,
      skinHash: b.skinHash || null,
      params: [],
      roles: [],
      slots: [],
      scenes: [],
      states: [],
      cues: [],
      drivers: [],
      parts: [],
      capabilities: {
        required,
        supported,
        deterministic: true,
        capture: true,
        parts: false,
        liveMedia: false,
      },
    };
  }
  const doc = b.skin.document;
  const modules = b.skin.modules ?? {};
  const nodeOf = (id: string) => doc.nodes.find((n) => n.id === id);
  const dialOf = (node: string, param: string) => {
    const n = nodeOf(node);
    return (n ? modules[n.module]?.params.find((p) => p.id === param) : undefined) as Record<string, unknown> | undefined;
  };
  const params: InterfaceParam[] = (doc.interface?.params ?? []).map((p) => {
    const dial = dialOf(p.target.node, p.target.param);
    const tuned = b.config?.params?.[p.target.node]?.[p.target.param];
    const num = (k: string) => (dial && typeof dial[k] === 'number' ? (dial[k] as number) : null);
    return {
      id: p.id,
      label: p.label ?? (typeof dial?.label === 'string' ? dial.label : null),
      node: p.target.node,
      param: p.target.param,
      kind: typeof dial?.type === 'string' ? dial.type : 'number',
      default: tuned ?? nodeOf(p.target.node)?.params?.[p.target.param] ?? dial?.default ?? null,
      min: num('min'),
      max: num('max'),
      step: num('step'),
      sweet: sweetOf(dial),
      options: Array.isArray(dial?.options) ? (dial.options as string[]) : null,
    };
  });
  const states = doc.nodes.flatMap((n) =>
    (modules[n.module]?.layers ?? []).map((layer) => ({
      id: layer.id,
      node: n.id,
      layer: layer.id,
      states: (modules[n.module]?.states ?? []).filter((s) => s.layer === layer.id).map((s) => s.id),
    })),
  );
  const parts = engine === 'brushwork'
    ? (b.skin.recipe?.layers ?? []).map((l) => ({ id: l.id, label: l.label ?? label(l.extra) }))
    : [];
  return {
    runtimeClass: b.runtimeClass,
    engine,
    skinHash: b.skinHash || null,
    params,
    roles: doc.interface?.roles ?? [],
    slots: (b.skin.slots?.length
      ? b.skin.slots.map((s) => ({ id: s.id, label: s.label ?? null, kind: s.kind, node: s.target?.node ?? '', port: s.target?.port ?? '', fallback: s.fallback ?? null }))
      : (doc.interface?.slots ?? []).map((s) => ({ id: s.id, label: s.label ?? null, kind: s.kind, node: s.target.node, port: s.target.port, fallback: null }))),
    scenes: (doc.scenes ?? []).filter(isObj).map((s) => ({ id: String(s.id), label: label(s) })),
    states,
    cues: (doc.interface?.cues ?? []).map((c) => ({ id: c.id, label: c.label ?? null })),
    drivers: (doc.interface?.drivers ?? []).map((d) => ({ id: d.id, label: d.label ?? null, kind: d.kind })),
    parts,
    capabilities: {
      required,
      supported,
      deterministic: engine === 'wgsl',
      capture: engine !== 'web-frame',
      parts: engine === 'brushwork',
      liveMedia: engine === 'wgsl',
    },
  };
}

/** Clamp a number into a sweet range unless the host opted out. */
export function guardValue(param: InterfaceParam, value: unknown, allowOutsideSweet: boolean): unknown {
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) throw new RangeError(`Param "${param.id}" needs a finite number.`);
    let v = value;
    if (param.min !== null) v = Math.max(param.min, v);
    if (param.max !== null) v = Math.min(param.max, v);
    if (!allowOutsideSweet && param.sweet) v = Math.min(param.sweet[1], Math.max(param.sweet[0], v));
    return v;
  }
  if (param.kind === 'choice' && param.options && !param.options.includes(String(value))) {
    throw new RangeError(`Param "${param.id}" is one of ${param.options.join(', ')}.`);
  }
  if (param.kind === 'color') return normalizeColor(String(value));
  return value;
}

let _colorCanvasCtx: CanvasRenderingContext2D | null | undefined;
function getColorCanvasCtx(): CanvasRenderingContext2D | null {
  if (_colorCanvasCtx !== undefined) return _colorCanvasCtx;
  if (typeof document === 'undefined' || typeof document.createElement !== 'function') {
    _colorCanvasCtx = null;
    return null;
  }
  const c = document.createElement('canvas');
  c.width = 1;
  c.height = 1;
  _colorCanvasCtx = c.getContext('2d', { willReadFrequently: true });
  return _colorCanvasCtx;
}

function byteHex(n: number): string {
  return Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0');
}

/**
 * Normalize `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()`, or any browser-supported CSS
 * color (`oklch()`, `hsl()`, `color-mix()`, named colors) into lowercase `#rrggbb` (when opaque)
 * or `#rrggbbaa` (preserving alpha!). Throws on invalid colors.
 */
export function normalizeColor(input: string): string {
  const s = input.trim().toLowerCase();
  let m = /^#([0-9a-f]{3})$/.exec(s);
  if (m) return `#${[...m[1]!].map((c) => c + c).join('')}`;
  m = /^#([0-9a-f]{4})$/.exec(s);
  if (m) {
    const exp = [...m[1]!].map((c) => c + c).join('');
    return exp.endsWith('ff') ? `#${exp.slice(0, 6)}` : `#${exp}`;
  }
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/.exec(s);
  if (m) {
    const a = m[2];
    return !a || a === 'ff' ? `#${m[1]}` : `#${m[1]}${a}`;
  }
  m = /^rgba?\(\s*([\d.]+)(%?)[,\s]+([\d.]+)(%?)[,\s]+([\d.]+)(%?)(?:\s*[,/]\s*([\d.]+)(%?))?\s*\)$/.exec(s);
  if (m) {
    const ch = (v: string, pct: string) => (pct ? (Number(v) / 100) * 255 : Number(v));
    const r = byteHex(ch(m[1]!, m[2]!));
    const g = byteHex(ch(m[3]!, m[4]!));
    const b = byteHex(ch(m[5]!, m[6]!));
    if (m[7] !== undefined) {
      const aNum = m[8] ? Number(m[7]) / 100 : Number(m[7]);
      const aByte = Math.max(0, Math.min(255, Math.round(aNum * 255)));
      if (aByte < 255) return `#${r}${g}${b}${byteHex(aByte)}`;
    }
    return `#${r}${g}${b}`;
  }
  // Browser fallback for `oklch()`, `hsl()`, `color-mix()`, `light-dark()`, named CSS colors
  const ctx = getColorCanvasCtx();
  if (ctx && s.length > 0) {
    const sentinel = 'rgba(1, 2, 3, 0.004)';
    ctx.fillStyle = sentinel;
    const before = ctx.fillStyle;
    ctx.fillStyle = input.trim();
    if (ctx.fillStyle !== before || s === 'transparent') {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillRect(0, 0, 1, 1);
      const px = ctx.getImageData(0, 0, 1, 1).data;
      const hex = `#${byteHex(px[0]!)}${byteHex(px[1]!)}${byteHex(px[2]!)}`;
      return px[3]! < 255 ? `${hex}${byteHex(px[3]!)}` : hex;
    }
  }
  throw new RangeError(`"${input}" isn't a colour (use #rrggbb, #rrggbbaa, rgb(), or CSS colour).`);
}

function pairsToObject(value: unknown): unknown {
  if (Array.isArray(value) && value.every((p) => Array.isArray(p) && p.length === 2 && typeof p[0] === 'string')) {
    return Object.fromEntries((value as Array<[string, unknown]>).map(([k, v]) => [k, holdOf(v)]));
  }
  return value;
}

function holdOf(v: unknown): unknown {
  return isObj(v) && 'children' in v ? { ...v, children: pairsToObject(v.children) } : v;
}

/** A Brushwork book from the recipe `edge.rs from_book` wrote, or the bundle's own `book`. */
export function bookFromRecipe(b: DotworkBundleJson): Record<string, unknown> | null {
  const own = b.skin.book ?? b.skin.recipe?.book;
  if (isObj(own)) return own;
  const recipe = b.skin.recipe;
  if (!isObj(recipe) || !Array.isArray(recipe.layers)) return null;
  const entities: Record<string, unknown> = {};
  for (const layer of recipe.layers) entities[layer.id] = isObj(layer.extra) ? layer.extra : {};
  const scenes = (recipe.scenes ?? []).map((s) => {
    const extra = isObj(s.extra) ? s.extra : {};
    return { ...extra, name: s.label ?? s.id, holds: pairsToObject(extra.holds ?? {}) };
  });
  return { ...(isObj(recipe.extra) ? recipe.extra : {}), name: recipe.id, entities, scenes };
}

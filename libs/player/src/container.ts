// Reading a `.dotwork` manifest first (dotwork-export `container.rs`, `progressive.rs`, `assets.rs`):
// JSON (assets inline, or chunks in `<name>.dotwork.assets/` beside it, fetched relative to the
// manifest only when asked) or ZIP (`bundle.json` + `poster.webp` + `assets/<hex>.<ext>`, each entry
// decoded only when asked). Every asset is checked against its record before it is used: sha256,
// size, and that its bytes are what its media type says.

import {
  bundleProblems,
  DOTWORK_FORMAT,
  essence,
  fromPublished,
  isDotworkBundle,
  isPublishedBundle,
  type BundleAssetJson,
  type DotworkBundleJson,
} from './bundle.ts';
import { base64ToBytes, bytesToBase64, sha256Hex, sha256HexAsync } from './hash.ts';
import { DotworkError, type PreloadPolicy } from './types.ts';
import { isSafeEntryPath, isZip, ZipArchive } from './zip.ts';

export const BUNDLE_ENTRY = 'bundle.json';
export const BEHAVIOR_ENTRY = 'behavior.js';
export const MAX_MANIFEST_BYTES = 16 << 20;
export const MAX_ENTRY_BYTES = 1 << 30;

export interface LoadingPlan {
  firstScene: string | null;
  scenes: string[];
  initial: string[];
  eager: string[];
  byScene: Record<string, string[]>;
  unscened: string[];
}

/** `LoadingPlan::new`. */
export function loadingPlan(b: DotworkBundleJson): LoadingPlan {
  const scenes = (b.skin?.document?.scenes ?? []).map((s) => String((s as { id: unknown }).id));
  const firstScene = b.config?.scene ?? scenes[0] ?? null;
  const poster = b.baked?.poster ?? null;
  const plan: LoadingPlan = { firstScene, scenes, initial: [], eager: [], byScene: {}, unscened: [] };
  const assets = b.baked?.assets ?? {};
  for (const key of Object.keys(assets).sort()) {
    const asset = assets[key]!;
    if (key === poster) {
      plan.initial.unshift(key);
      continue;
    }
    const phase =
      asset.preload === 'initial' ? 'initial'
      : asset.preload === 'all' ? 'eager'
      : asset.preload === 'lazy' ? 'lazy'
      : asset.scene == null || asset.scene === firstScene ? 'initial'
      : 'lazy';
    if (phase === 'initial') plan.initial.push(key);
    else if (phase === 'eager') plan.eager.push(key);
    else if (asset.scene != null && scenes.includes(asset.scene)) (plan.byScene[asset.scene] ??= []).push(key);
    else plan.unscened.push(key);
  }
  return plan;
}

/** `LoadingPlan::keys_for`. */
export function keysFor(plan: LoadingPlan, policy: PreloadPolicy, at: string | null = null): string[] {
  const keys = [...plan.initial];
  if (policy === 'initial') return keys;
  if (policy === 'lazy') {
    keys.push(...plan.eager);
    const current = at ?? plan.firstScene;
    if (current) {
      keys.push(...(plan.byScene[current] ?? []));
      const next = plan.scenes[plan.scenes.indexOf(current) + 1];
      if (plan.scenes.includes(current) && next) keys.push(...(plan.byScene[next] ?? []));
    }
    return keys;
  }
  keys.push(...plan.eager);
  for (const scene of plan.scenes) keys.push(...(plan.byScene[scene] ?? []));
  keys.push(...plan.unscened);
  return keys;
}

const HASH = /^sha256:([0-9a-f]{64})$/;
const starts = (b: Uint8Array, sig: number[], at = 0) => sig.every((v, i) => b[at + i] === v);
const ascii = (s: string) => [...s].map((c) => c.charCodeAt(0));

function mediaProblem(mime: string, bytes: Uint8Array): string | null {
  switch (mime) {
    case 'image/png': return starts(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) ? null : 'png';
    case 'image/jpeg': return starts(bytes, [0xff, 0xd8, 0xff]) ? null : 'jpeg';
    case 'image/gif': return starts(bytes, ascii('GIF87a')) || starts(bytes, ascii('GIF89a')) ? null : 'gif';
    case 'image/webp': return starts(bytes, ascii('RIFF')) && starts(bytes, ascii('WEBP'), 8) ? null : 'webp';
    case 'image/avif':
      return starts(bytes, ascii('ftyp'), 4) && (starts(bytes, ascii('avif'), 8) || starts(bytes, ascii('avis'), 8)) ? null : 'avif';
    case 'application/spirv':
    case 'application/x-spirv':
      return bytes.length % 4 === 0 && starts(bytes, [0x03, 0x02, 0x23, 0x07]) ? null : 'SPIR-V';
    case 'application/vnd.dotwork.painting':
      return bytes.length >= 40 && starts(bytes, ascii('DWPT')) ? null : 'DWPT';
    default: return null;
  }
}

/** `check_asset`: hash, size, then that the bytes are their media type. Throws `integrity`. */
export function checkAsset(key: string, asset: BundleAssetJson, bytes: Uint8Array, runtimeClass: string, digest?: string): void {
  const fail = (why: string) => {
    throw new DotworkError('integrity', `Asset "${key}" ${why}`, { key });
  };
  const m = HASH.exec(asset.hash);
  if (!m) fail(`has hash "${asset.hash}"; a content hash is "sha256:" and 64 lower-case hex digits.`);
  const actual = digest ?? sha256Hex(bytes);
  if (actual !== m![1]) fail(`hashes to sha256:${actual}, not the ${asset.hash} it records.`);
  if (asset.bytes != null && asset.bytes !== bytes.length) fail(`records ${asset.bytes} bytes and has ${bytes.length}.`);
  if (starts(bytes, [0x00, 0x61, 0x73, 0x6d]) && runtimeClass !== 'web-frame') {
    fail('is a WebAssembly module; only a web-frame bundle may carry code.');
  }
  const mime = essence(asset.mimeType);
  const bad = mediaProblem(mime, bytes);
  if (bad) fail(`says it is ${mime}, and its bytes don't start like one.`);
  if (mime === 'application/json') {
    try {
      JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
    } catch {
      fail("says it is JSON and doesn't parse.");
    }
  } else if (mime.startsWith('text/')) {
    try {
      new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    } catch {
      fail(`says it is ${mime} and isn't UTF-8.`);
    }
  }
}

/** Pixel size of a PNG, GIF, JPEG or WebP, read from its header. */
export function imageSize(bytes: Uint8Array): { width: number; height: number } | null {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes.length >= 24 && starts(bytes, [0x89, 0x50, 0x4e, 0x47])) return { width: v.getUint32(16), height: v.getUint32(20) };
  if (bytes.length >= 10 && starts(bytes, ascii('GIF8'))) return { width: v.getUint16(6, true), height: v.getUint16(8, true) };
  if (bytes.length >= 30 && starts(bytes, ascii('RIFF')) && starts(bytes, ascii('WEBP'), 8)) {
    if (starts(bytes, ascii('VP8X'), 12)) {
      return { width: 1 + (v.getUint32(24, true) & 0xffffff), height: 1 + (v.getUint32(27, true) & 0xffffff) };
    }
    if (starts(bytes, ascii('VP8L'), 12)) {
      const bits = v.getUint32(21, true);
      return { width: (bits & 0x3fff) + 1, height: ((bits >> 14) & 0x3fff) + 1 };
    }
    if (starts(bytes, ascii('VP8 '), 12)) return { width: v.getUint16(26, true) & 0x3fff, height: v.getUint16(28, true) & 0x3fff };
  }
  if (bytes.length >= 4 && starts(bytes, [0xff, 0xd8])) {
    let p = 2;
    while (p + 9 < bytes.length) {
      if (bytes[p] !== 0xff) return null;
      const marker = bytes[p + 1]!;
      const len = v.getUint16(p + 2);
      if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
        return { width: v.getUint16(p + 7), height: v.getUint16(p + 5) };
      }
      p += 2 + len;
    }
  }
  return null;
}

/** Where chunk bytes come from: a ZIP's entries or URLs beside the manifest. */
type ChunkSource = (path: string, size: number, signal?: AbortSignal) => Promise<Uint8Array>;

export interface OpenOptions {
  /** Resolve a JSON manifest's chunks against this URL (default: the URL it was fetched from). */
  baseUrl?: string | URL;
  fetch?: typeof fetch;
  signal?: AbortSignal;
  maxManifestBytes?: number;
}

export interface PosterInfo {
  key: string;
  mimeType: string;
  bytes: Uint8Array;
  width: number | null;
  height: number | null;
  /** A `data:` URL: what SSR markup and the first paint use. */
  src: string;
}

/** A `.dotwork` whose manifest is read and checked; assets load on demand, checked, once. */
export class LoadedDotwork {
  readonly plan: LoadingPlan;
  private readonly cache = new Map<string, Promise<Uint8Array>>();
  private readonly ready = new Map<string, Uint8Array>();

  constructor(
    readonly bundle: DotworkBundleJson,
    readonly manifestBytes: number,
    private readonly chunks: ChunkSource | null,
    readonly url: string | null = null,
    private readonly chunksSync: ((path: string) => Uint8Array) | null = null,
    readonly behaviorJs: string | null = null,
    readonly behaviorJsSha256: string | null = null,
  ) {
    this.plan = loadingPlan(bundle);
  }

  get assets(): Record<string, BundleAssetJson> {
    return this.bundle.baked?.assets ?? {};
  }

  /** The bytes of an asset already loaded (or inline and verified), without waiting. */
  peek(key: string): Uint8Array | null {
    return this.ready.get(key) ?? null;
  }

  /** Inline assets, verified now, synchronously (server render, first paint). */
  verifyInlineSync(): void {
    for (const [key, asset] of Object.entries(this.assets)) {
      if (asset.dataBase64 != null && !this.ready.has(key)) {
        const bytes = decode(key, asset.dataBase64);
        checkAsset(key, asset, bytes, this.bundle.runtimeClass);
        this.ready.set(key, bytes);
        this.cache.set(key, Promise.resolve(bytes));
      }
    }
  }

  load(key: string, signal?: AbortSignal): Promise<Uint8Array> {
    let pending = this.cache.get(key);
    if (!pending) {
      pending = this.fetchAsset(key, signal);
      this.cache.set(key, pending);
      pending.then(
        (bytes) => this.ready.set(key, bytes),
        () => this.cache.delete(key),
      );
    }
    return pending;
  }

  loadKeys(keys: readonly string[], signal?: AbortSignal, onProgress?: (done: number, total: number) => void) {
    let done = 0;
    return Promise.all(
      keys.map((k) =>
        this.load(k, signal).then((bytes) => {
          onProgress?.(++done, keys.length);
          return [k, bytes] as const;
        }),
      ),
    ).then((pairs) => new Map(pairs));
  }

  /** Bytes a set of assets reads beyond the manifest, each chunk once. */
  chunkBytes(keys: readonly string[]): number {
    const seen = new Set<string>();
    let total = 0;
    for (const k of keys) {
      const a = this.assets[k];
      if (a?.chunk && a.bytes != null && !seen.has(a.chunk)) {
        seen.add(a.chunk);
        total += a.bytes;
      }
    }
    return total;
  }

  /** The poster, if it is loaded or inline. */
  poster(): PosterInfo | null {
    const key = this.bundle.baked?.poster;
    if (!key) return null;
    const asset = this.assets[key];
    let bytes = this.peek(key);
    if (!bytes && asset && (asset.dataBase64 != null || (asset.chunk && this.chunksSync))) {
      bytes = asset.dataBase64 != null ? decode(key, asset.dataBase64) : this.chunksSync!(asset.chunk!);
      checkAsset(key, asset, bytes, this.bundle.runtimeClass);
      this.ready.set(key, bytes);
      this.cache.set(key, Promise.resolve(bytes));
    }
    if (!asset || !bytes) return null;
    const size = imageSize(bytes);
    return {
      key,
      mimeType: asset.mimeType,
      bytes,
      width: size?.width ?? null,
      height: size?.height ?? null,
      src: `data:${essence(asset.mimeType)};base64,${asset.dataBase64 ?? bytesToBase64(bytes)}`,
    };
  }

  private async fetchAsset(key: string, signal?: AbortSignal): Promise<Uint8Array> {
    const asset = this.assets[key];
    if (!asset) throw new DotworkError('unknown-id', `The bundle has no asset "${key}".`);
    let bytes: Uint8Array;
    if (asset.dataBase64 != null) bytes = decode(key, asset.dataBase64);
    else {
      if (!asset.chunk || asset.bytes == null || !this.chunks) {
        throw new DotworkError('invalid-bundle', `Asset "${key}" is neither inline nor a chunk.`);
      }
      bytes = await this.chunks(asset.chunk, asset.bytes, signal);
      if (bytes.length !== asset.bytes) {
        throw new DotworkError('integrity', `Chunk "${asset.chunk}" gave ${bytes.length} bytes; asset "${key}" declares ${asset.bytes}.`);
      }
    }
    checkAsset(key, asset, bytes, this.bundle.runtimeClass, await sha256HexAsync(bytes));
    return bytes;
  }
}

function decode(key: string, data: string): Uint8Array {
  try {
    return base64ToBytes(data);
  } catch {
    throw new DotworkError('invalid-bundle', `Asset "${key}"'s dataBase64 isn't base64.`);
  }
}

/** `from_bundle`: everything the manifest says, checked without reading a chunk. */
function checkManifest(b: DotworkBundleJson): void {
  const problems = bundleProblems(b);
  if (problems.length) {
    const runtime = problems.some((p) => p.startsWith('Runtime class') || p.startsWith('This bundle was written by a newer'));
    throw new DotworkError(runtime ? 'unsupported-runtime' : 'invalid-bundle', problems.join(' '), problems);
  }
  for (const [key, a] of Object.entries(b.baked?.assets ?? {})) {
    if (!HASH.test(a.hash)) throw new DotworkError('integrity', `Asset "${key}" has hash "${a.hash}"; a content hash is "sha256:" and 64 lower-case hex digits.`);
    if (a.chunk != null) {
      if (!isSafeEntryPath(a.chunk)) {
        throw new DotworkError('integrity', `Asset "${key}" has chunk "${a.chunk}"; a chunk is a relative path inside the bundle.`);
      }
      if (a.bytes == null) throw new DotworkError('invalid-bundle', `Asset "${key}" is a chunk and doesn't declare its bytes.`);
      if (a.bytes > MAX_ENTRY_BYTES) throw new DotworkError('invalid-bundle', `Asset "${key}" is ${a.bytes} bytes; this reader takes at most ${MAX_ENTRY_BYTES}.`);
    }
  }
}

function parseManifest(bytes: Uint8Array, max: number): DotworkBundleJson {
  if (bytes.length > max) throw new DotworkError('invalid-bundle', `The manifest is ${bytes.length} bytes; this reader takes at most ${max}.`);
  let value: unknown;
  try {
    value = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes).replace(/^﻿/, ''));
  } catch {
    throw new DotworkError('invalid-bundle', 'A .dotwork is a ZIP or UTF-8 JSON; this is neither.');
  }
  return asBundle(value);
}

function asBundle(value: unknown): DotworkBundleJson {
  if (isPublishedBundle(value)) return fromPublished(value);
  if (isDotworkBundle(value)) return value;
  throw new DotworkError('invalid-bundle', `This isn't a ${DOTWORK_FORMAT} or render-bundle/v2.`);
}

/** `zip_chunks`: each chunk is an entry of its declared size, no entry is two assets, nothing rides along. */
function zipSource(b: DotworkBundleJson, zip: ZipArchive): ChunkSource {
  const used = new Set([BUNDLE_ENTRY]);
  if (zip.entries.has(BEHAVIOR_ENTRY)) used.add(BEHAVIOR_ENTRY);
  for (const [key, a] of Object.entries(b.baked?.assets ?? {})) {
    if (a.chunk == null) continue;
    const entry = zip.entries.get(a.chunk);
    if (!entry) throw new DotworkError('integrity', `Asset "${key}" is chunk "${a.chunk}", which isn't in the ZIP.`);
    if (entry.size !== a.bytes) throw new DotworkError('integrity', `Asset "${key}" declares ${a.bytes} bytes; its entry "${a.chunk}" holds ${entry.size}.`);
    if (used.has(a.chunk)) throw new DotworkError('integrity', `Two assets are both the entry "${a.chunk}".`);
    used.add(a.chunk);
  }
  const extra = [...zip.entries.keys()].filter((name) => !used.has(name));
  if (extra.length) {
    throw new DotworkError('integrity', `The ZIP holds entries no asset names: ${extra.join(', ')}. A .dotwork carries only its bundle and its assets.`);
  }
  return async (path) => zip.read(path);
}

function urlSource(base: string, doFetch: typeof fetch): ChunkSource {
  return async (path, size, signal) => {
    if (!isSafeEntryPath(path)) throw new DotworkError('integrity', `Chunk "${path}" isn't a path inside the bundle.`);
    let res: Response;
    try {
      res = await doFetch(new URL(path, base), { signal });
    } catch (err) {
      throw new DotworkError('network', `Couldn't fetch chunk "${path}".`, err);
    }
    if (!res.ok) throw new DotworkError('network', `Chunk "${path}" answered ${res.status}.`);
    const bytes = new Uint8Array(await res.arrayBuffer());
    if (bytes.length !== size) throw new DotworkError('integrity', `Chunk "${path}" holds ${bytes.length} bytes, not ${size}.`);
    return bytes;
  };
}

/** Read the manifest of a `.dotwork` from bytes: a ZIP or JSON text. */
export function openBytes(bytes: Uint8Array, opts: OpenOptions & { url?: string | null } = {}): LoadedDotwork {
  const max = opts.maxManifestBytes ?? MAX_MANIFEST_BYTES;
  const base = opts.baseUrl ? String(opts.baseUrl) : (opts.url ?? null);
  if (isZip(bytes)) {
    let zip: ZipArchive;
    try {
      zip = new ZipArchive(bytes);
    } catch (err) {
      throw new DotworkError('invalid-bundle', `The ZIP doesn't read: ${(err as Error).message}`, err);
    }
    const entry = zip.entries.get(BUNDLE_ENTRY);
    if (!entry) throw new DotworkError('invalid-bundle', `The ZIP has no ${BUNDLE_ENTRY}.`);
    if (entry.size > max) throw new DotworkError('invalid-bundle', `The manifest is ${entry.size} bytes; this reader takes at most ${max}.`);
    const bundle = parseManifest(zip.read(BUNDLE_ENTRY), max);
    checkManifest(bundle);
    let behaviorJs: string | null = null;
    let behaviorJsSha256: string | null = null;
    const behaviorEntry = zip.entries.get(BEHAVIOR_ENTRY);
    if (behaviorEntry) {
      if (behaviorEntry.size > max) {
        throw new DotworkError('invalid-bundle', `${BEHAVIOR_ENTRY} is ${behaviorEntry.size} bytes; this reader takes at most ${max}.`);
      }
      const rawBehaviorBytes = zip.read(BEHAVIOR_ENTRY);
      behaviorJsSha256 = sha256Hex(rawBehaviorBytes);
      behaviorJs = new TextDecoder('utf-8', { fatal: true }).decode(rawBehaviorBytes);
    }
    return new LoadedDotwork(
      bundle,
      entry.size,
      zipSource(bundle, zip),
      opts.url ?? null,
      (path) => zip.read(path),
      behaviorJs,
      behaviorJsSha256,
    );
  }
  const bundle = parseManifest(bytes, max);
  checkManifest(bundle);
  return new LoadedDotwork(bundle, bytes.length, base ? urlSource(base, opts.fetch ?? fetch) : null, opts.url ?? null);
}

/** Synchronous open for what needs no I/O: a parsed bundle, JSON text or bytes. */
export function openSync(source: unknown, opts: OpenOptions = {}): LoadedDotwork | null {
  if (source instanceof LoadedDotwork) return source;
  if (source instanceof Uint8Array) return openBytes(source, opts);
  if (source instanceof ArrayBuffer) return openBytes(new Uint8Array(source), opts);
  if (typeof source === 'string') {
    return source.trimStart().startsWith('{') ? openBytes(new TextEncoder().encode(source), opts) : null;
  }
  if (isPublishedBundle(source) || isDotworkBundle(source)) {
    const bundle = asBundle(source);
    checkManifest(bundle);
    const base = opts.baseUrl ? String(opts.baseUrl) : null;
    return new LoadedDotwork(bundle, 0, base ? urlSource(base, opts.fetch ?? fetch) : null);
  }
  return null;
}

/** Open any `.dotwork` source, reading its manifest only. */
export async function openDotwork(source: unknown, opts: OpenOptions = {}): Promise<LoadedDotwork> {
  const sync = openSync(source, opts);
  if (sync) return sync;
  if (typeof Blob !== 'undefined' && source instanceof Blob) {
    return openBytes(new Uint8Array(await source.arrayBuffer()), opts);
  }
  if (typeof Response !== 'undefined' && source instanceof Response) {
    return openBytes(new Uint8Array(await source.arrayBuffer()), { ...opts, url: source.url || null });
  }
  if (typeof source === 'string' || source instanceof URL) {
    const base = typeof location !== 'undefined' ? location.href : undefined;
    const url = new URL(String(source), base).href;
    let res: Response;
    try {
      res = await (opts.fetch ?? fetch)(url, { signal: opts.signal });
    } catch (err) {
      throw new DotworkError('network', `Couldn't fetch ${url}.`, err);
    }
    if (!res.ok) throw new DotworkError('network', `${url} answered ${res.status}.`);
    return openBytes(new Uint8Array(await res.arrayBuffer()), { ...opts, url: res.url || url });
  }
  throw new DotworkError('invalid-bundle', 'Pass a .dotwork URL, its bytes, a Blob/Response or the parsed bundle.');
}

/** The poster of a bundle that needs no I/O to read (SSR); `null` for a URL. */
export function posterOf(source: unknown): PosterInfo | null {
  try {
    return openSync(source)?.poster() ?? null;
  } catch {
    return null;
  }
}

// Typed adapter for `WasmDotworkPlayer` (the Phase 2 `.dotwork` player).
//
// This wraps the WASM class with arena and status view management so the host never touches raw
// pointers. It does NOT import from `./reader.ts` (no dependency cycle); callers must
// `await loadReader()` before constructing an `ArtworkPlayer`.

import { WasmDotworkPlayer } from '../wasm/pkg-reader/runtime_wasm.js';

// Status table constants (mirror artwork.rs).
export const ARTWORK_STATUS = {
  /** u32s per pass in the status table. */
  stride: 4,
  /** Pass flag: params bytes changed (or first frame). */
  paramsDirty: 1,
  /** Pass flag: the pass has feedback. */
  feedback: 2,
  /** Pass flag: clear the feedback texture. */
  feedbackClear: 4,
  /** Pass flag: resample the feedback texture to new size. */
  feedbackResample: 8,
} as const;

/** Preflight result from `ArtworkPlayer.preflight()`. */
export interface ArtworkPreflight {
  playable: boolean;
  required: string[];
  declared: boolean;
  missing: string[];
  poster: {
    key: string;
    mimeType: string;
    hash: string;
    chunk: string;
    inline: boolean;
    bytes?: number;
  } | null;
}

/** One pass in the frame plan from `ArtworkPlayer.framePlan()`. */
export interface ArtworkPassPlan {
  id: string;
  node: string;
  output: string;
  shader: string | null;
  packing: 'std140' | 'float4_per_dial';
  format: 'rgba8_unorm' | 'rgba16_float';
  scale: number;
  colorSpace: 'srgb' | 'linear';
  feedback: { onResize: 'clear' | 'resample'; warmupFrames: number } | null;
  inputs: Array<{
    port: string;
    textureSlot: number | null;
    from:
      | { kind: 'pass'; pass: number; port: string }
      | { kind: 'baked'; pass: string; port: string }
      | { kind: 'slot'; slot: string }
      | { kind: 'feedback' };
  }>;
  frame: { offset: number; size: number };
  params: { offset: number; size: number };
  frameLayoutBytes: number | null;
  packedLayout: unknown;
}

/** The full frame plan from `ArtworkPlayer.framePlan()`. */
export interface ArtworkFramePlan {
  arenaLen: number;
  frameRecordBytes: number;
  status: typeof ARTWORK_STATUS;
  passes: ArtworkPassPlan[];
}

/** Player event from `ArtworkPlayer.takeEvents()`. */
export type ArtworkEvent =
  | { kind: 'cue'; id: string; source: 'host' | 'crossing' }
  | { kind: 'scene'; id: string };

/** A roll result node. */
export interface ArtworkNodeRoll {
  node: string;
  rolled: Array<{ param: string; value: number; exploredOutsideSweet: boolean }>;
}

/** Options for the `ArtworkPlayer` constructor. */
export interface ArtworkPlayerOptions {
  capabilities?: string[];
  sweetGuard?: boolean;
  maxScale?: number;
  historySecs?: number | null;
}

/**
 * The Phase 2 `.dotwork` player: std140 frame arenas, zero-copy status, deterministic seeks,
 * O(1) springs, per-pass mm_per_px, feedback. Same byte-exact core as the native SDKs.
 *
 * Usage:
 *   await loadReader();
 *   const player = new ArtworkPlayer(bundleJson);
 *   player.setSurface(390, 844, 2, 0.2);
 *   player.openFramePlan(-1, 256);
 *   const plan = player.framePlan();
 *   player.advance(1/60);
 *   const dirty = player.evalFrame();
 *   const arena = player.arenaView();   // Uint8Array into WASM memory
 *   const status = player.statusView(); // Uint32Array into WASM memory
 */
export class ArtworkPlayer {
  private inner: WasmDotworkPlayer | null;
  private _arenaView: Uint8Array | null = null;
  private _statusView: Uint32Array | null = null;
  private _memory: WebAssembly.Memory | null = null;

  constructor(bundleJson: string, options?: ArtworkPlayerOptions) {
    const optJson = options !== undefined ? JSON.stringify(options) : undefined;
    this.inner = new WasmDotworkPlayer(bundleJson, optJson);
    this._memory = WasmDotworkPlayer.memory() as WebAssembly.Memory;
  }

  get disposed(): boolean {
    return this.inner === null;
  }

  private get player(): WasmDotworkPlayer {
    if (!this.inner) throw new Error('This artwork player was freed.');
    return this.inner;
  }

  /** Preflight a bundle without loading it. */
  static preflight(bundleJson: string, capabilities?: string[]): ArtworkPreflight {
    const capsJson = capabilities ? JSON.stringify(capabilities) : undefined;
    return JSON.parse(WasmDotworkPlayer.preflightJson(bundleJson, capsJson)) as ArtworkPreflight;
  }

  // Bundle reads.

  interfaceJson(): string {
    return this.player.interfaceJson();
  }

  snapshotJson(): string {
    return this.player.snapshotJson();
  }

  mediaJson(): string {
    return this.player.mediaJson();
  }

  posterJson(): string {
    return this.player.posterJson();
  }

  runtimeClass(): string {
    return this.player.runtimeClass();
  }

  skinHash(): string | undefined {
    return this.player.skinHash() ?? undefined;
  }

  // Controls.

  setParamJson(id: string, valueJson: string): string {
    return this.player.setParamJson(id, valueJson);
  }

  setParamNumber(id: string, value: number): number {
    return this.player.setParamNumber(id, value);
  }

  clearParam(id: string): void {
    this.player.clearParam(id);
  }

  setRole(role: string, hex: string): string {
    return this.player.setRole(role, hex);
  }

  setSlotJson(id: string, inputJson: string): void {
    this.player.setSlotJson(id, inputJson);
  }

  goToScene(id: string, transitionJson?: string): void {
    this.player.goToScene(id, transitionJson);
  }

  activeScene(): string | undefined {
    return this.player.activeScene() ?? undefined;
  }

  setStatesJson(pinsJson: string): void {
    this.player.setStatesJson(pinsJson);
  }

  fireCue(id: string): boolean {
    return this.player.fireCue(id);
  }

  setDriver(id: string, value: number): void {
    this.player.setDriver(id, value);
  }

  driverValue(id: string): number | undefined {
    return this.player.driverValue(id) ?? undefined;
  }

  rollJson(seed?: string, mode = 'sweet_only'): ArtworkNodeRoll[] {
    return JSON.parse(this.player.rollJson(seed, mode)) as ArtworkNodeRoll[];
  }

  seed(): string {
    return this.player.seed();
  }

  takeEvents(): ArtworkEvent[] {
    return JSON.parse(this.player.takeEventsJson()) as ArtworkEvent[];
  }

  // Time and lifecycle.

  advance(dtSecs: number): void {
    this.player.advance(dtSecs);
  }

  setTime(secs: number): void {
    this.player.setTime(secs);
  }

  time(): number {
    return this.player.time();
  }

  earliestTime(): number {
    return this.player.earliestTime();
  }

  play(): void {
    this.player.play();
  }

  pause(): void {
    this.player.pause();
  }

  isPlaying(): boolean {
    return this.player.isPlaying();
  }

  setCalm(calm: boolean): void {
    this.player.setCalm(calm);
  }

  isCalm(): boolean {
    return this.player.isCalm();
  }

  // Surface and scheduling.

  setSurface(widthPts: number, heightPts: number, scale: number, mmPerPoint?: number): void {
    this.player.setSurface(widthPts, heightPts, scale, mmPerPoint);
  }

  drawableSize(): [number, number] {
    const v = this.player.drawableSize();
    return [v[0], v[1]];
  }

  frameRate(): number {
    return this.player.frameRate();
  }

  // Canonical frames (JSON, for brushwork-js and web-frame hosts).

  frameJson(): string {
    return this.player.frameJson();
  }

  renderFrameAtJson(secs: number): string {
    return this.player.renderFrameAtJson(secs);
  }

  // The hot path.

  /**
   * Compile the native frame plan. `ySign` is +1 for WebGL2, -1 for WebGPU.
   * `offsetAlignment` is `device.limits.minUniformBufferOffsetAlignment` (default 256).
   * Returns the arena length in bytes.
   */
  openFramePlan(ySign: number, offsetAlignment = 256): number {
    const len = this.player.openFramePlan(ySign, offsetAlignment);
    this.invalidateViews();
    return len;
  }

  /** The open plan: each pass's place in the arena, format, feedback, inputs, packed layout. */
  framePlan(): ArtworkFramePlan {
    return JSON.parse(this.player.framePlanJson()) as ArtworkFramePlan;
  }

  /**
   * Write the frame into the arena and status table. Returns how many passes' params changed.
   * After this call, `arenaView()` and `statusView()` hold the frame data.
   */
  evalFrame(): number {
    return this.player.evalFrame();
  }

  /**
   * A `Uint8Array` view of the arena in WASM linear memory. The view is reacquired automatically
   * when memory grows (the old `ArrayBuffer` is detached). Invalidated by `openFramePlan` and
   * `free`.
   */
  arenaView(): Uint8Array {
    const mem = WasmDotworkPlayer.memory() as WebAssembly.Memory;
    if (
      !this._arenaView ||
      this._arenaView.buffer !== mem.buffer ||
      this._arenaView.buffer.byteLength === 0
    ) {
      const ptr = this.player.arenaPtr();
      const len = this.player.arenaLen();
      this._arenaView = new Uint8Array(mem.buffer, ptr, len);
      this._memory = mem;
    }
    return this._arenaView;
  }

  /**
   * A `Uint32Array` view of the status table in WASM linear memory. `ARTWORK_STATUS.stride` u32s
   * per pass: `[width, height, flags, warmupFrames]`. Reacquired on memory growth.
   */
  statusView(): Uint32Array {
    const mem = WasmDotworkPlayer.memory() as WebAssembly.Memory;
    if (
      !this._statusView ||
      this._statusView.buffer !== mem.buffer ||
      this._statusView.buffer.byteLength === 0
    ) {
      const ptr = this.player.statusPtr();
      const len = this.player.statusLen();
      this._statusView = new Uint32Array(mem.buffer, ptr, len);
      this._memory = mem;
    }
    return this._statusView;
  }

  free(): void {
    const inner = this.inner;
    this.inner = null;
    this.invalidateViews();
    inner?.free();
  }

  private invalidateViews(): void {
    this._arenaView = null;
    this._statusView = null;
  }
}

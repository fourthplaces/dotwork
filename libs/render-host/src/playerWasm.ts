// Lean consumer player WASM entry (`@dotwork/render-host/player-wasm`):
// Loads `wasm/pkg-player/player_wasm.js` (WasmDotworkPlayer only — zero studio, zero legacy
// WasmRenderPlayer, zero project upgraders). Used by `@dotwork/player`'s shader-only embed.

import initPlayerWasm, { initSync, WasmDotworkPlayer } from '../wasm/pkg-player/player_wasm.js';
import {
  ARTWORK_STATUS,
  type ArtworkEvent,
  type ArtworkFramePlan,
  type ArtworkNodeRoll,
  type ArtworkPassPlan,
  type ArtworkPlayerOptions,
  type ArtworkPreflight,
} from './artworkReader.ts';

export {
  ARTWORK_STATUS,
  type ArtworkEvent,
  type ArtworkFramePlan,
  type ArtworkNodeRoll,
  type ArtworkPassPlan,
  type ArtworkPlayerOptions,
  type ArtworkPreflight,
};

export type PlayerWasmSource =
  | BufferSource
  | WebAssembly.Module
  | URL
  | string
  | Response
  | Promise<Response>;

let readyPromise: Promise<void> | null = null;
let ready = false;

export function isPlayerWasmReady(): boolean {
  return ready;
}

export function initPlayerWasmSync(module: BufferSource | WebAssembly.Module): void {
  if (ready) return;
  initSync({ module });
  ready = true;
  readyPromise = Promise.resolve();
}

export function loadPlayerWasm(source?: PlayerWasmSource): Promise<void> {
  if (ready) return Promise.resolve();
  if (!readyPromise) {
    const pending = (async () => {
      if (source === undefined) await initPlayerWasm();
      else await initPlayerWasm({ module_or_path: source });
      ready = true;
    })().catch((err) => {
      readyPromise = null;
      throw err;
    });
    readyPromise = pending;
  }
  return readyPromise;
}

/**
 * Lean consumer `ArtworkPlayer` backed exclusively by `pkg-player/player_wasm.js`
 * (`dotwork-player-ffi` binary `FrameArena`, zero studio/legacy overhead).
 */
export class PlayerWasmArtwork {
  private inner: WasmDotworkPlayer | null;
  private _arenaView: Uint8Array | null = null;
  private _statusView: Uint32Array | null = null;

  constructor(bundleJson: string, options?: ArtworkPlayerOptions) {
    const optJson = options !== undefined ? JSON.stringify(options) : undefined;
    this.inner = new WasmDotworkPlayer(bundleJson, optJson);
  }

  get disposed(): boolean {
    return this.inner === null;
  }

  private get player(): WasmDotworkPlayer {
    if (!this.inner) throw new Error('This artwork player was freed.');
    return this.inner;
  }

  static preflight(bundleJson: string, capabilities?: string[]): ArtworkPreflight {
    const capsJson = capabilities ? JSON.stringify(capabilities) : undefined;
    return JSON.parse(WasmDotworkPlayer.preflightJson(bundleJson, capsJson)) as ArtworkPreflight;
  }

  setParamJson(id: string, valueJson: string): string { return this.player.setParamJson(id, valueJson); }
  setParamNumber(id: string, value: number): number { return this.player.setParamNumber(id, value); }
  clearParam(id: string): void { this.player.clearParam(id); }
  setRole(role: string, hex: string): string { return this.player.setRole(role, hex); }
  setSlotJson(id: string, inputJson: string): void { this.player.setSlotJson(id, inputJson); }
  goToScene(id: string, transitionJson?: string): void { this.player.goToScene(id, transitionJson); }
  setStatesJson(pinsJson: string): void { this.player.setStatesJson(pinsJson); }
  fireCue(id: string): boolean { return this.player.fireCue(id); }
  setDriver(id: string, value: number): void { this.player.setDriver(id, value); }
  rollJson(seed?: string, mode = 'sweet_only'): ArtworkNodeRoll[] {
    return JSON.parse(this.player.rollJson(seed, mode)) as ArtworkNodeRoll[];
  }
  takeEvents(): ArtworkEvent[] { return JSON.parse(this.player.takeEventsJson()) as ArtworkEvent[]; }
  advance(dtSecs: number): void { this.player.advance(dtSecs); }
  setTime(secs: number): void { this.player.setTime(secs); }
  play(): void { this.player.play(); }
  pause(): void { this.player.pause(); }
  setCalm(calm: boolean): void { this.player.setCalm(calm); }
  setSurface(widthPts: number, heightPts: number, scale: number, mmPerPoint?: number): void {
    this.player.setSurface(widthPts, heightPts, scale, mmPerPoint);
  }
  frameRate(): number { return this.player.frameRate(); }

  openFramePlan(ySign: number, offsetAlignment = 256): number {
    const len = this.player.openFramePlan(ySign, offsetAlignment);
    this._arenaView = null;
    this._statusView = null;
    return len;
  }

  framePlan(): ArtworkFramePlan {
    return JSON.parse(this.player.framePlanJson()) as ArtworkFramePlan;
  }

  evalFrame(): number {
    return this.player.evalFrame();
  }

  arenaView(): Uint8Array {
    const mem = WasmDotworkPlayer.memory() as WebAssembly.Memory;
    if (
      !this._arenaView ||
      this._arenaView.buffer !== mem.buffer ||
      this._arenaView.buffer.byteLength === 0
    ) {
      this._arenaView = new Uint8Array(mem.buffer, this.player.arenaPtr(), this.player.arenaLen());
    }
    return this._arenaView;
  }

  statusView(): Uint32Array {
    const mem = WasmDotworkPlayer.memory() as WebAssembly.Memory;
    if (
      !this._statusView ||
      this._statusView.buffer !== mem.buffer ||
      this._statusView.buffer.byteLength === 0
    ) {
      this._statusView = new Uint32Array(mem.buffer, this.player.statusPtr(), this.player.statusLen());
    }
    return this._statusView;
  }

  free(): void {
    const inner = this.inner;
    this.inner = null;
    this._arenaView = null;
    this._statusView = null;
    inner?.free();
  }
}

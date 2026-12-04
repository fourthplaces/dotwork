// Single-source `<render-canvas>` standalone Web Component compiled directly from `src/runtime/*`.
// Imports ONLY the lean public reader WASM (`/render-reader/runtime_wasm.js`).

import type { CanvasEngine, ModuleManifest, PublishedBundle, RenderPlan } from '../runtime/types.ts';
import { resolveBlendedPass } from '../runtime/utils.ts';
import { createWgslCanvasEngine } from '../runtime/wgsl-engine.ts';
import { createRisoCanvasEngine } from '../runtime/riso-engine.ts';
import { createPopCanvasEngine } from '../runtime/pop-engine.ts';
import { createPosterCanvasEngine } from '../runtime/poster-engine.ts';

interface ReaderModule {
  default: () => Promise<unknown>;
  WasmRenderPlayer: new (bundleJson: string) => {
    free(): void;
    getInterfaceJson(): string;
    setRoleColorJson(role: string, hex: string): string;
    tickJson(viewportJson: string, clockJson: string): string;
    fireCueJson?(cueId: string, clockJson: string): string;
  };
  seedToVec4(seed: string): Float32Array;
}

let readerModPromise: Promise<ReaderModule> | null = null;
async function loadReaderWasm(): Promise<ReaderModule> {
  if (!readerModPromise) {
    readerModPromise = (async () => {
      const url = '/render-reader/runtime_wasm.js';
      const mod = (await import(/* @vite-ignore */ url)) as ReaderModule;
      await mod.default();
      return mod;
    })();
  }
  return readerModPromise;
}

function loadImage(dataUrl: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Failed to decode bundled image asset'));
    img.src = dataUrl;
  });
}

async function createEngineForBundle(
  canvas: HTMLCanvasElement,
  manifest: ModuleManifest,
  bundle: PublishedBundle,
  seedToVec4: (seed: string) => Float32Array,
): Promise<CanvasEngine> {
  if (manifest.targets?.some((t) => t.backend === 'plugin' && t.runtime === 'poster-canvas/v1')) {
    return createPosterCanvasEngine(canvas);
  }
  const glsl = bundle.shaders?.[manifest.id]?.targets?.glsl_es300;
  if (glsl) {
    return createWgslCanvasEngine(canvas, glsl, { useSharedContext: true });
  }
  if (manifest.stages?.includes('separation')) {
    return createRisoCanvasEngine(canvas, seedToVec4);
  }
  return createPopCanvasEngine(canvas, seedToVec4);
}

export class RenderCanvasElement extends HTMLElement {
  private readonly _canvas: HTMLCanvasElement;
  private _player: InstanceType<ReaderModule['WasmRenderPlayer']> | null = null;
  private _engine: CanvasEngine | null = null;
  private _source: HTMLImageElement | null = null;
  private _mask: HTMLImageElement | null = null;
  private _raf: number | null = null;
  private _lastTs = 0;
  private _ambient = 0;
  private _calm = false;

  static get observedAttributes() {
    return ['calm'];
  }

  constructor() {
    super();
    const shadow = this.attachShadow({ mode: 'open' });
    const style = document.createElement('style');
    style.textContent = `
      :host { display: block; position: relative; width: 100%; height: 100%; overflow: hidden; }
      canvas { width: 100%; height: 100%; display: block; object-fit: contain; }
    `;
    this._canvas = document.createElement('canvas');
    shadow.append(style, this._canvas);
  }

  attributeChangedCallback(name: string, _oldVal: string | null, newVal: string | null) {
    if (name === 'calm') {
      this._calm = newVal !== null && newVal !== 'false';
      this._draw();
    }
  }

  disconnectedCallback() {
    if (this._raf !== null) cancelAnimationFrame(this._raf);
    this._raf = null;
    this._engine?.dispose?.();
    this._engine = null;
    this._player?.free();
    this._player = null;
  }

  async loadBundle(bundle: PublishedBundle) {
    const reader = await loadReaderWasm();
    this._engine?.dispose?.();
    this._player?.free();

    this._player = new reader.WasmRenderPlayer(JSON.stringify(bundle));
    const node = bundle.document.nodes[0];
    const manifest = bundle.modules[node.module];
    if (!manifest) throw new Error(`Missing module '${node.module}' in bundle`);

    // Decode bundled source & mask assets if present
    this._source = null;
    this._mask = null;
    const slotAssets = bundle.slot_assets ?? {};
    const decodeSlot = async (slotName: string): Promise<HTMLImageElement | null> => {
      const hash = slotAssets[slotName];
      const asset = hash ? bundle.assets?.[hash] : null;
      if (!asset?.data_base64) return null;
      return loadImage(`data:${asset.mime_type || 'image/png'};base64,${asset.data_base64}`);
    };
    this._source = await decodeSlot('source');
    this._mask = await decodeSlot('mask');

    this._engine = await createEngineForBundle(this._canvas, manifest, bundle, reader.seedToVec4);
    if (this._source) this._engine.setSource?.(this._source);
    if (this._mask) this._engine.setMask?.(this._mask);

    this._draw();
    const tick = (now: number) => {
      const dt = this._lastTs > 0 ? Math.min(0.1, (now - this._lastTs) / 1000) : 0.016;
      this._lastTs = now;
      if (!this._calm) this._ambient += dt;
      this._draw();
      this._raf = requestAnimationFrame(tick);
    };
    this._raf = requestAnimationFrame(tick);
  }

  getInterface(): unknown {
    if (!this._player) return null;
    return JSON.parse(this._player.getInterfaceJson());
  }

  setRoleColor(role: string, hex: string) {
    if (!this._player) return;
    this._player.setRoleColorJson(role, hex);
    this._draw();
  }

  private _draw() {
    if (!this._player || !this._engine) return;
    const rect = this.getBoundingClientRect();
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(320, Math.round((rect.width || 640) * dpr));
    const h = Math.max(200, Math.round((rect.height || 400) * dpr));
    if (this._canvas.width !== w || this._canvas.height !== h) {
      this._canvas.width = w;
      this._canvas.height = h;
    }
    const plan = JSON.parse(
      this._player.tickJson(
        JSON.stringify({ width: w, height: h, backing_scale: dpr }),
        JSON.stringify({
          transition_secs: this._ambient,
          cue_clock: { mode: this._calm ? 'paused' : 'free_running', secs: this._ambient },
          ambient_secs: this._ambient,
          since_last_input_secs: 0,
          calm: this._calm,
        }),
      ),
    ) as RenderPlan;
    const pass = resolveBlendedPass(plan);
    if (pass) {
      this._engine.render({
        plan,
        pass,
        width: w,
        height: h,
        source: this._source,
        mask: this._mask,
      });
    }
  }
}

if (!customElements.get('render-canvas')) {
  customElements.define('render-canvas', RenderCanvasElement);
}

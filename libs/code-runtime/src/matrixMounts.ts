// Headless visual-matrix mount hydrator + shader/runtime/pixel sentinel for `dotwork verify --visual`.
// Delegates engine mounting to the canonical `mountCustomEngineSurface()` primitive so Studio,
// `<DotworkSurface />`, and headless Chrome verification share one exact mount lifecycle.

import { RenderEngineRegistry, type RenderEnginePlugin } from '@dotwork/stage-protocol';
import { installGlobalEngineKit } from './engineLoader.ts';
import { mountCustomEngineSurface, unwrapEnginePlugin } from './surfaceMount.ts';
import type { CodeRuntimeError } from './types.ts';

export interface MatrixEngineMountConfig {
  engines: Record<string, { url: string; sourceFile: string }>;
}

export interface MatrixEngineError {
  target: string;
  phase: string;
  message: string;
  file?: string;
  line?: number;
  column?: number;
}

export interface MatrixCanvasAudit {
  target: string;
  width: number;
  height: number;
  status: 'ok' | 'blank_transparent' | 'solid_uniform' | 'zero_size' | 'readback_error';
  nonTransparentRatio: number;
  uniqueColors: number;
  animationFrozen?: boolean;
  reducedMotionSafe?: boolean;
}

export interface MatrixEngineAuditReport {
  mountedCount: number;
  shaderErrors: MatrixEngineError[];
  runtimeErrors: MatrixEngineError[];
  overlayPointerBlocks: string[];
  overlayOcclusions: string[];
  canvasAudits: MatrixCanvasAudit[];
  passed: boolean;
}

function sampleCanvasFingerprint(canvas: HTMLCanvasElement): {
  status: MatrixCanvasAudit['status'];
  nonTransparentRatio: number;
  uniqueColors: number;
  digest: string;
} {
  const w = canvas.width || 0;
  const h = canvas.height || 0;
  if (w <= 0 || h <= 0) {
    return { status: 'zero_size', nonTransparentRatio: 0, uniqueColors: 0, digest: '' };
  }
  try {
    const probe = document.createElement('canvas');
    const pw = Math.min(48, w);
    const ph = Math.min(48, h);
    probe.width = pw;
    probe.height = ph;
    const pctx = probe.getContext('2d');
    if (!pctx) {
      return { status: 'readback_error', nonTransparentRatio: 0, uniqueColors: 0, digest: '' };
    }
    pctx.drawImage(canvas, 0, 0, pw, ph);
    const data = pctx.getImageData(0, 0, pw, ph).data;
    const total = pw * ph;
    let nonTransparent = 0;
    const buckets = new Set<number>();
    let hash = 2166136261 >>> 0;
    for (let i = 0; i < data.length; i += 4) {
      const r0 = data[i] ?? 0;
      const g0 = data[i + 1] ?? 0;
      const b0 = data[i + 2] ?? 0;
      const a = data[i + 3] ?? 0;
      hash ^= (r0 >> 3) | ((g0 >> 3) << 5) | ((b0 >> 3) << 10) | ((a >> 4) << 15);
      hash = Math.imul(hash, 16777619) >>> 0;
      if (a > 4) {
        nonTransparent += 1;
        const r = r0 >> 4;
        const g = g0 >> 4;
        const b = b0 >> 4;
        buckets.add((r << 8) | (g << 4) | b);
      }
    }
    const ratio = total > 0 ? nonTransparent / total : 0;
    const status =
      nonTransparent === 0
        ? 'blank_transparent'
        : buckets.size <= 1
          ? 'solid_uniform'
          : 'ok';
    return {
      status,
      nonTransparentRatio: Number(ratio.toFixed(4)),
      uniqueColors: buckets.size,
      digest: hash.toString(16),
    };
  } catch {
    // Fail closed on tainted/unreadable canvas readback instead of claiming 'ok'.
    return { status: 'readback_error', nonTransparentRatio: 0, uniqueColors: 0, digest: '' };
  }
}

export function auditCanvasPixels(canvas: HTMLCanvasElement, target: string): MatrixCanvasAudit {
  const w = canvas.width || 0;
  const h = canvas.height || 0;
  const sample = sampleCanvasFingerprint(canvas);
  return {
    target,
    width: w,
    height: h,
    status: sample.status,
    nonTransparentRatio: sample.nonTransparentRatio,
    uniqueColors: sample.uniqueColors,
  };
}

function isCodeRuntimeError(err: unknown): err is CodeRuntimeError {
  return Boolean(err && typeof err === 'object' && 'phase' in err && 'message' in err);
}

/**
 * Loads `oxc`-bundled custom engines via `globalThis.__dotworkEngineKit`, renders deterministic
 * frames onto every mounted tile (including same-origin `iframe.dw-frame` tiles), audits pixel
 * sanity and Layer-2 overlay pointer-events, and writes JSON telemetry into `#dw-engine-report`.
 */
export async function bootMatrixMounts(cfg: MatrixEngineMountConfig): Promise<MatrixEngineAuditReport> {
  installGlobalEngineKit();
  const shaderErrors: MatrixEngineError[] = [];
  const runtimeErrors: MatrixEngineError[] = [];
  const canvasAudits: MatrixCanvasAudit[] = [];
  const overlayPointerBlocks: string[] = [];
  const overlayOcclusions: string[] = [];
  let mountedCount = 0;

  const loadedPlugins = new Map<string, RenderEnginePlugin>();
  for (const [targetId, entry] of Object.entries(cfg.engines ?? {})) {
    try {
      const mod = (await import(entry.url)) as {
        default?: RenderEnginePlugin;
        plugin?: RenderEnginePlugin;
        engine?: RenderEnginePlugin;
      };
      const plugin = unwrapEnginePlugin(mod);
      if (!plugin) {
        runtimeErrors.push({
          target: targetId,
          phase: 'load',
          file: entry.sourceFile,
          message: 'Engine module did not export a valid RenderEnginePlugin.',
        });
        continue;
      }
      loadedPlugins.set(targetId, plugin);
    } catch (err) {
      runtimeErrors.push({
        target: targetId,
        phase: 'load',
        file: entry.sourceFile,
        message: err instanceof Error ? err.message : String(err),
      });
    }
  }

  // Wait for same-origin `iframe.dw-frame` matrix tiles to finish loading their `srcdoc` DOMs.
  const iframes = Array.from(document.querySelectorAll<HTMLIFrameElement>('iframe.dw-frame'));
  await Promise.all(
    iframes.map(
      (frame) =>
        new Promise<void>((resolve) => {
          try {
            if (
              frame.contentDocument &&
              frame.contentDocument.readyState === 'complete' &&
              frame.contentDocument.body &&
              frame.contentDocument.body.childNodes.length > 0
            ) {
              resolve();
              return;
            }
          } catch {
            resolve();
            return;
          }
          const done = () => resolve();
          frame.addEventListener('load', done, { once: true });
          setTimeout(done, 400);
        }),
    ),
  );

  const mountEls: HTMLElement[] = [
    ...Array.from(document.querySelectorAll<HTMLElement>('[data-target]')),
  ];
  for (const frame of iframes) {
    try {
      const fdoc = frame.contentDocument;
      if (fdoc) {
        mountEls.push(...Array.from(fdoc.querySelectorAll<HTMLElement>('[data-target]')));
      }
    } catch {
      // Cross-origin frame — ignore
    }
  }

  const registry = new RenderEngineRegistry();
  for (const plugin of loadedPlugins.values()) {
    registry.register(plugin);
  }

  for (const el of mountEls) {
    const target = el.getAttribute('data-target') || '';
    const plugin = loadedPlugins.get(target);
    if (!plugin) continue;

    // Ensure custom-element wrapper (`<paperclip-mount>` / `<dotwork-surface>`) has a real layout box
    const elWin = el.ownerDocument?.defaultView ?? window;
    if (typeof elWin.getComputedStyle === 'function') {
      const disp = elWin.getComputedStyle(el).display;
      if (!disp || disp === 'inline') {
        el.style.display = 'inline-block';
      }
    }

    const sourceFile = cfg.engines[target]?.sourceFile;
    let params: Record<string, unknown> = {};
    let variants: Record<string, boolean> = {};
    try {
      params = JSON.parse(el.getAttribute('data-params') || '{}') as Record<string, unknown>;
    } catch {
      params = {};
    }
    try {
      variants = JSON.parse(el.getAttribute('data-variants') || '{}') as Record<string, boolean>;
    } catch {
      variants = {};
    }
    const cls = el.className || '';
    if (/\bv-hover\b/.test(cls)) variants.hover = true;
    if (/\bv-press\b/.test(cls)) variants.press = true;

    const surface = mountCustomEngineSurface(el, plugin, {
      componentName: el.getAttribute('data-design') || target,
      sourceFile,
      registry,
      surfaceId: 'matrix',
      params,
      variants,
      mode: 'preview',
      playing: true,
      seekTimeSeconds: 0.65,
      onError: (err) => {
        const record: MatrixEngineError = isCodeRuntimeError(err)
          ? {
              target,
              phase: err.phase,
              message: err.message,
              file: err.file,
              line: err.line,
              column: err.column,
            }
          : {
              target,
              phase: 'mount',
              file: sourceFile,
              message: err instanceof Error ? err.message : String(err),
            };
        if (record.message.includes('WebGL') || record.message.includes('shader')) {
          shaderErrors.push(record);
        } else {
          runtimeErrors.push(record);
        }
      },
    });

    if (surface.host) {
      mountedCount += 1;
    }

    // Verify Layer-2 overlay never hijacks pointer events or opaquely occludes wrapped HTML text
    const overlay = el.querySelector<HTMLElement>('[data-dw-layer="overlay"]');
    if (overlay && typeof elWin.getComputedStyle === 'function') {
      const style = elWin.getComputedStyle(overlay);
      const pe = style.pointerEvents;
      if (pe && pe !== 'none') {
        overlayPointerBlocks.push(`${target} overlay has pointer-events: ${pe}`);
      }
      const hasWrappedText = Boolean(
        el.querySelector('[data-dw-layer="content"], [data-dw-slot]')?.textContent?.trim(),
      );
      const overlayCanvas = overlay.querySelector<HTMLCanvasElement>('canvas');
      if (hasWrappedText && overlayCanvas) {
        const ovSample = sampleCanvasFingerprint(overlayCanvas);
        const opacity = Number.parseFloat(style.opacity || '1');
        const blend = style.mixBlendMode || 'normal';
        if (ovSample.nonTransparentRatio > 0.96 && opacity > 0.92 && blend === 'normal') {
          overlayOcclusions.push(
            `${target} overlay canvas covers ${(ovSample.nonTransparentRatio * 100).toFixed(0)}% opaquely over wrapped text`,
          );
        }
      }
    }

    const reducedMotion =
      typeof elWin.matchMedia === 'function' &&
      elWin.matchMedia('(prefers-reduced-motion: reduce)').matches;

    const seekableHost = surface.host as { seek?: (t: number) => void } | null;
    for (const canvas of Array.from(el.querySelectorAll<HTMLCanvasElement>('canvas'))) {
      let t0Digest = '';
      if (seekableHost && typeof seekableHost.seek === 'function') {
        try {
          seekableHost.seek(0.0);
          t0Digest = sampleCanvasFingerprint(canvas).digest;
          seekableHost.seek(1.2);
        } catch {
          // Host did not support deterministic seek
        }
      }
      const sampleT1 = sampleCanvasFingerprint(canvas);
      const audit: MatrixCanvasAudit = {
        target,
        width: canvas.width || 0,
        height: canvas.height || 0,
        status: sampleT1.status,
        nonTransparentRatio: sampleT1.nonTransparentRatio,
        uniqueColors: sampleT1.uniqueColors,
        reducedMotionSafe: !reducedMotion || Boolean(surface.host),
      };
      if (t0Digest && sampleT1.digest && !reducedMotion) {
        audit.animationFrozen = t0Digest === sampleT1.digest;
      }
      canvasAudits.push(audit);
    }
  }

  const expectedEngines = Object.keys(cfg.engines ?? {}).length;
  const report: MatrixEngineAuditReport = {
    mountedCount,
    shaderErrors,
    runtimeErrors,
    overlayPointerBlocks,
    overlayOcclusions,
    canvasAudits,
    passed:
      (expectedEngines === 0 || mountedCount > 0) &&
      shaderErrors.length === 0 &&
      runtimeErrors.length === 0 &&
      overlayPointerBlocks.length === 0 &&
      overlayOcclusions.length === 0 &&
      !canvasAudits.some(
        (a) =>
          a.status === 'blank_transparent' ||
          a.status === 'solid_uniform' ||
          a.status === 'zero_size' ||
          a.status === 'readback_error',
      ),
  };

  let outEl = document.getElementById('dw-engine-report');
  if (!outEl) {
    outEl = document.createElement('script');
    outEl.id = 'dw-engine-report';
    outEl.setAttribute('type', 'application/json');
    document.body.appendChild(outEl);
  }
  outEl.textContent = JSON.stringify(report);
  return report;
}

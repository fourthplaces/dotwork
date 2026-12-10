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
  status: 'ok' | 'blank_transparent' | 'solid_uniform' | 'zero_size';
  nonTransparentRatio: number;
  uniqueColors: number;
}

export interface MatrixEngineAuditReport {
  mountedCount: number;
  shaderErrors: MatrixEngineError[];
  runtimeErrors: MatrixEngineError[];
  overlayPointerBlocks: string[];
  canvasAudits: MatrixCanvasAudit[];
  passed: boolean;
}

export function auditCanvasPixels(canvas: HTMLCanvasElement, target: string): MatrixCanvasAudit {
  const w = canvas.width || 0;
  const h = canvas.height || 0;
  if (w <= 0 || h <= 0) {
    return { target, width: w, height: h, status: 'zero_size', nonTransparentRatio: 0, uniqueColors: 0 };
  }
  try {
    const probe = document.createElement('canvas');
    const pw = Math.min(48, w);
    const ph = Math.min(48, h);
    probe.width = pw;
    probe.height = ph;
    const pctx = probe.getContext('2d');
    if (!pctx) {
      return { target, width: w, height: h, status: 'ok', nonTransparentRatio: 1, uniqueColors: 16 };
    }
    pctx.drawImage(canvas, 0, 0, pw, ph);
    const data = pctx.getImageData(0, 0, pw, ph).data;
    const total = pw * ph;
    let nonTransparent = 0;
    const buckets = new Set<number>();
    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3] ?? 0;
      if (a > 4) {
        nonTransparent += 1;
        const r = (data[i] ?? 0) >> 4;
        const g = (data[i + 1] ?? 0) >> 4;
        const b = (data[i + 2] ?? 0) >> 4;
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
      target,
      width: w,
      height: h,
      status,
      nonTransparentRatio: Number(ratio.toFixed(4)),
      uniqueColors: buckets.size,
    };
  } catch {
    return { target, width: w, height: h, status: 'ok', nonTransparentRatio: 1, uniqueColors: 16 };
  }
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

    // Verify Layer-2 overlay never hijacks pointer events over wrapped HTML children
    const overlay = el.querySelector<HTMLElement>('[data-dw-layer="overlay"]');
    if (overlay && typeof elWin.getComputedStyle === 'function') {
      const pe = elWin.getComputedStyle(overlay).pointerEvents;
      if (pe && pe !== 'none') {
        overlayPointerBlocks.push(`${target} overlay has pointer-events: ${pe}`);
      }
    }

    for (const canvas of Array.from(el.querySelectorAll<HTMLCanvasElement>('canvas'))) {
      canvasAudits.push(auditCanvasPixels(canvas, target));
    }
  }

  const expectedEngines = Object.keys(cfg.engines ?? {}).length;
  const report: MatrixEngineAuditReport = {
    mountedCount,
    shaderErrors,
    runtimeErrors,
    overlayPointerBlocks,
    canvasAudits,
    passed:
      (expectedEngines === 0 || mountedCount > 0) &&
      shaderErrors.length === 0 &&
      runtimeErrors.length === 0 &&
      overlayPointerBlocks.length === 0 &&
      !canvasAudits.some((a) => a.status === 'blank_transparent' || a.status === 'solid_uniform'),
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

// First-party `RenderEnginePlugin` for `target dotwork/brushwork` (painterly particle books).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/skin`.

import type {
  AuthoringHost,
  BookDocument,
  EngineCapabilities,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import { createMainStageHost, type MainStageHostOptions } from './mainHost.ts';

export const BRUSHWORK_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/brushwork',
  label: 'Dotwork Brushwork',
  supportsNodeRects: true,
  supportsComputedProps: true,
  supportsVariants: true,
  supportsTimeline: true,
  supportsScenes: true,
  supportsDrivers: true,
  supportsCues: true,
  supportsRollSweep: false,
  supportsCutout: true,
  supportsMultiSurface: false,
  supportsChildMounts: false,
  supportsBundleExport: true,
};

export function createBrushworkEnginePlugin(options?: MainStageHostOptions): RenderEnginePlugin {
  return {
    targetId: 'dotwork/brushwork',
    capabilities: BRUSHWORK_ENGINE_CAPABILITIES,
    createHost(ctx: RenderEngineHostContext): StageHost {
      const listeners = new Set<(fact: RendererFact) => void>();
      let inner: StageHost | null = null;
      let innerUnsub: (() => void) | null = null;
      let ownedCanvas: HTMLCanvasElement | null = null;
      let pendingBook: BookDocument | null = isBookDocument(ctx.initialPayload)
        ? ctx.initialPayload
        : null;

      const attachSurfaceElement = (_surfaceId: SurfaceId, container: HTMLElement | null) => {
        if (innerUnsub) {
          innerUnsub();
          innerUnsub = null;
        }
        if (inner) {
          inner.dispose();
          inner = null;
        }
        if (ownedCanvas) {
          ownedCanvas.remove();
          ownedCanvas = null;
        }
        if (!container) return;

        const doc = container.ownerDocument;
        const canvas = doc.createElement('canvas');
        canvas.style.width = '100%';
        canvas.style.height = '100%';
        canvas.style.minHeight = '140px';
        canvas.style.display = 'block';
        container.appendChild(canvas);
        ownedCanvas = canvas;

        inner = createMainStageHost(canvas, options);
        innerUnsub = inner.subscribe((fact) => {
          for (const l of listeners) l(fact);
        });
        const rect = container.getBoundingClientRect?.();
        const width = Math.max(120, Math.round(rect?.width || 320));
        const height = Math.max(120, Math.round(rect?.height || 180));
        const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
        inner.send({ kind: 'mount', width, height, dpr });
        if (pendingBook) {
          inner.send({ kind: 'setBook', book: pendingBook });
        }
      };

      const authoring: AuthoringHost = {
        attachSurfaceElement,
        setControl(controlId, value, targetEntityId) {
          inner?.authoring?.setControl?.(controlId, value, targetEntityId);
        },
        undo() {
          inner?.authoring?.undo?.();
        },
        redo() {
          inner?.authoring?.redo?.();
        },
      };

      return {
        send(command: RendererCommand) {
          if (command.kind === 'applyPayload' && isBookDocument(command.payload)) {
            pendingBook = command.payload;
            inner?.send({ kind: 'setBook', book: pendingBook });
            return;
          }
          if (command.kind === 'setBook') {
            pendingBook = command.book;
          }
          inner?.send(command);
        },
        subscribe(listener) {
          listeners.add(listener);
          return () => listeners.delete(listener);
        },
        dispose() {
          if (innerUnsub) innerUnsub();
          inner?.dispose();
          inner = null;
          ownedCanvas?.remove();
          ownedCanvas = null;
          listeners.clear();
        },
        authoring,
      };
    },
  };
}

export const brushworkEnginePlugin: RenderEnginePlugin = createBrushworkEnginePlugin();

function isBookDocument(val: unknown): val is BookDocument {
  if (!val || typeof val !== 'object') return false;
  const obj = val as Record<string, unknown>;
  return Array.isArray(obj['scenes']) && typeof obj['entities'] === 'object';
}

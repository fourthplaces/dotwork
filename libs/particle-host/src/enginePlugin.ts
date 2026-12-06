// First-party `RenderEnginePlugin` for `target dotwork/brushwork` (painterly particle books).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/skin`.

import type {
  AuthoringHost,
  BookDocument,
  CanvasToolSpec,
  CapturedFrameResult,
  DropActionSpec,
  DropSourceKind,
  EngineAiManifest,
  EngineCapabilities,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import { createMainStageHost, type MainStageHostOptions } from './mainHost.ts';
import { particleInspectorAdapter } from './inspector.ts';

export const BRUSHWORK_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/brushwork',
  label: 'Dotwork Brushwork',
  categoryLabel: 'Brushwork',
  pluralLabel: 'Brushwork',
  surfaceKind: 'canvas',
  defaultEntryFile: 'brushwork.pc',
  clockModel: 'simulation',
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

export const BRUSHWORK_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', shortcut: 'V', cursor: 'default' },
  { id: 'paint', label: 'Brush', shortcut: 'B', cursor: 'crosshair' },
  { id: 'flow-guide', label: 'Flow Guide', shortcut: 'G', cursor: 'crosshair' },
  { id: 'emitter', label: 'Emitter', shortcut: 'E', cursor: 'cell' },
];

export function brushworkDropActions(kind: DropSourceKind): DropActionSpec[] {
  if (kind === 'image' || kind === 'pdf' || kind === 'svg') {
    return [
      {
        id: 'transform-pipeline',
        label: 'Transform into Brushwork',
        description: 'Decompose layers with macOS ML → stylize illustration → live painterly particles',
        defaultAction: true,
        pipelineStages: ['Ingest & Palette', 'macOS ML Layers', 'AI Illustration', 'Live Brushwork'],
        styleId: 'brushwork-painting',
      },
      {
        id: 'embed-layer',
        label: 'Embed as Image Plane',
        description: 'Add directly as a crisp backplate plane without running the ML/AI pipeline',
        styleId: 'brushwork-backplate',
      },
    ];
  }
  if (kind === 'audio') {
    return [
      {
        id: 'bind-audio-driver',
        label: 'Drive Flow with Audio',
        description: 'Map audio intensity onto Brushwork wind & drift drivers',
        defaultAction: true,
      },
    ];
  }
  return [];
}

export const BRUSHWORK_AI_MANIFEST: EngineAiManifest = {
  targetId: 'dotwork/brushwork',
  label: 'Dotwork Brushwork',
  summary:
    'Stateful painterly particle simulation with multi-layer depth decomposition, scenes, holds, spring transitions, and portable behavior.js scripting.',
  exportFormats: ['dotwork', 'portable-html', 'mp4', 'mov', 'gif', 'sprite-sheet', 'png', 'svg-glyph', 'pc'],
};

export function createBrushworkEnginePlugin(options?: MainStageHostOptions): RenderEnginePlugin {
  return {
    targetId: 'dotwork/brushwork',
    capabilities: BRUSHWORK_ENGINE_CAPABILITIES,
    inspectorAdapter: particleInspectorAdapter as RenderEnginePlugin['inspectorAdapter'],
    canvasTools: BRUSHWORK_CANVAS_TOOLS,
    dropActions: brushworkDropActions,
    aiManifest: BRUSHWORK_AI_MANIFEST,
    createHost(ctx: RenderEngineHostContext): StageHost {
      const listeners = new Set<(fact: RendererFact) => void>();
      let inner: StageHost | null = null;
      let innerUnsub: (() => void) | null = null;
      let ownedCanvas: HTMLCanvasElement | null = null;
      let pendingBook: BookDocument | null = isBookDocument(ctx.initialPayload)
        ? ctx.initialPayload
        : null;
      const unsubSignals = ctx.signals?.subscribe('*', () => {
        const snap = ctx.signals?.snapshot() ?? {};
        for (const [driver, value] of Object.entries(snap)) {
          if (typeof value === 'number' || typeof value === 'boolean') {
            inner?.send({ kind: 'setDriver', driver, value });
          }
        }
      });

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

      const captureFrame = async (): Promise<CapturedFrameResult | null> => {
        if (!ownedCanvas || ownedCanvas.width === 0 || ownedCanvas.height === 0) return null;
        try {
          return {
            dataUrl: ownedCanvas.toDataURL('image/png'),
            width: ownedCanvas.width,
            height: ownedCanvas.height,
            format: 'png',
          };
        } catch {
          return null;
        }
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
        captureFrame,
        dispose() {
          unsubSignals?.();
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

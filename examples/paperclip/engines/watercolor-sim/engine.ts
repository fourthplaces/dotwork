import type {
  AuthoringHost,
  GizmoSpec,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
} from '../../../../libs/stage-protocol/src/index.ts';

interface WashBlob {
  id: string;
  x: number;
  y: number;
  radius: number;
  color: string;
  opacity: number;
}

/**
 * Vibe-coded custom rendering engine (`target custom/watercolor`) implementing
 * the full agnostic `RenderEnginePlugin` v2 contract with zero changes to Dotwork Studio.
 */
export const plugin: RenderEnginePlugin = {
  targetId: 'custom/watercolor',
  capabilities: {
    targetId: 'custom/watercolor',
    label: 'Watercolor Pigment Sim',
    clockModel: 'simulation',
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: true,
    supportsScenes: false,
    supportsDrivers: true,
    supportsCues: true,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
  },
  canvasTools: [
    { id: 'select', label: 'Select', shortcut: 'V', cursor: 'default' },
    { id: 'drop-pigment', label: 'Drop Pigment', shortcut: 'B', cursor: 'crosshair' },
    { id: 'wind-arrow', label: 'Wind Vector', shortcut: 'W', cursor: 'alias' },
  ],
  dropActions(kind) {
    if (kind === 'image' || kind === 'pdf') {
      return [
        {
          id: 'absorb-palette',
          label: 'Absorb Watercolor Palette',
          description: 'Turn extracted source pigments into wet blooming watercolor washes',
          defaultAction: true,
          pipelineStages: ['Sample Pigments', 'Wet Paper Bloom'],
        },
        {
          id: 'stamp-wash',
          label: 'Stamp as Under-Drawing',
          description: 'Trace silhouette onto paper grain before pigment diffusion',
        },
      ];
    }
    return [];
  },
  aiManifest: {
    targetId: 'custom/watercolor',
    label: 'Watercolor Pigment Sim',
    summary: 'Custom wet-on-wet watercolor pigment diffusion canvas with Paper, Wash, and Wind nodes.',
    examplePc:
      'target custom/watercolor\npublic component Lagoon {\n  render Paper sheet(tint: "#f7f3ea", wetness: 0.7) {\n    Wash bloom(color: "#38a3a5", x: 0.5, y: 0.5, radius: 0.25)\n    Wind breeze(dx: 0.12, dy: -0.04, strength: 0.4)\n  }\n}\n',
    exportFormats: ['png', 'pc'],
  },
  createHost(ctx: RenderEngineHostContext): StageHost {
    const listeners = new Set<(fact: RendererFact) => void>();
    let canvas: HTMLCanvasElement | null = null;
    let rafId = 0;
    let disposed = false;
    let windDx = 0.08;
    let windDy = -0.03;
    let wetness = 0.65;
    let paperTint = '#f5f0e6';
    const blobs: WashBlob[] = [
      { id: 'wash-1', x: 0.36, y: 0.48, radius: 0.22, color: '#2a9d8f', opacity: 0.42 },
      { id: 'wash-2', x: 0.62, y: 0.44, radius: 0.25, color: '#e76f51', opacity: 0.36 },
      { id: 'wash-3', x: 0.52, y: 0.62, radius: 0.2, color: '#457b9d', opacity: 0.38 },
    ];

    const unsubSignals = ctx.signals?.subscribe('*', () => {
      const w = ctx.signals?.get('wetness');
      if (typeof w === 'number') wetness = Math.max(0.1, Math.min(1, w));
    });

    const draw = () => {
      if (disposed || !canvas) return;
      const c2d = canvas.getContext('2d');
      if (!c2d) return;
      const w = canvas.width;
      const h = canvas.height;
      c2d.fillStyle = paperTint;
      c2d.fillRect(0, 0, w, h);

      for (const b of blobs) {
        b.x = (b.x + windDx * 0.002 * wetness + 1) % 1;
        b.y = (b.y + windDy * 0.002 * wetness + 1) % 1;
        const cx = b.x * w;
        const cy = b.y * h;
        const r = Math.max(12, b.radius * Math.min(w, h));
        const grad = c2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
        grad.addColorStop(0, b.color);
        grad.addColorStop(1, 'rgba(255,255,255,0)');
        c2d.globalAlpha = b.opacity;
        c2d.fillStyle = grad;
        c2d.beginPath();
        c2d.arc(cx, cy, r, 0, Math.PI * 2);
        c2d.fill();
      }
      c2d.globalAlpha = 1;
      rafId = requestAnimationFrame(draw);
    };

    const authoring: AuthoringHost = {
      attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
        if (rafId) cancelAnimationFrame(rafId);
        canvas?.remove();
        canvas = null;
        if (!container || disposed) return;
        const el = container.ownerDocument.createElement('canvas');
        el.style.width = '100%';
        el.style.height = '100%';
        el.style.display = 'block';
        const rect = container.getBoundingClientRect?.();
        el.width = Math.max(240, Math.round(rect?.width || 640));
        el.height = Math.max(180, Math.round(rect?.height || 400));
        container.appendChild(el);
        canvas = el;
        rafId = requestAnimationFrame(draw);
      },
      getGizmos(nodeId: string): GizmoSpec[] {
        const blob = blobs.find((b) => b.id === nodeId) ?? blobs[0];
        if (!blob) return [];
        return [
          { kind: 'radius-ring', id: `${blob.id}:radius`, x: blob.x, y: blob.y, radius: blob.radius, label: 'Bloom Radius' },
          { kind: 'vector-arrow', id: 'wind', x: 0.5, y: 0.5, dx: windDx, dy: windDy, label: 'Wind' },
        ];
      },
      onToolPointer(ev) {
        if (ev.toolId === 'drop-pigment' && ev.phase === 'down') {
          blobs.push({
            id: `wash-${blobs.length + 1}`,
            x: ev.x,
            y: ev.y,
            radius: 0.16,
            color: '#6c5ce7',
            opacity: 0.4,
          });
        } else if (ev.toolId === 'wind-arrow' && ev.phase !== 'up') {
          windDx = (ev.x - 0.5) * 0.5;
          windDy = (ev.y - 0.5) * 0.5;
        }
      },
      onDropAction(actionId, source) {
        if (actionId === 'absorb-palette' && source.palette?.length) {
          blobs.length = 0;
          source.palette.slice(0, 5).forEach((hex, idx) => {
            blobs.push({
              id: `wash-src-${idx}`,
              x: 0.2 + idx * 0.15,
              y: 0.45 + ((idx % 2) * 0.12 - 0.06),
              radius: 0.22,
              color: hex,
              opacity: 0.4,
            });
          });
        }
      },
    };

    return {
      send(command: RendererCommand) {
        if (command.kind === 'setDriver' && command.driver === 'wetness' && typeof command.value === 'number') {
          wetness = Math.max(0.1, Math.min(1, command.value));
        } else if (command.kind === 'applyPayload' && command.payload && typeof command.payload === 'object') {
          const p = command.payload as { tokens?: Record<string, unknown> };
          if (typeof p.tokens?.surface === 'string') paperTint = p.tokens.surface;
        }
      },
      subscribe(listener) {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      async captureFrame() {
        if (!canvas || canvas.width === 0 || canvas.height === 0) return null;
        return {
          dataUrl: canvas.toDataURL('image/png'),
          width: canvas.width,
          height: canvas.height,
          format: 'png',
        };
      },
      dispose() {
        disposed = true;
        unsubSignals?.();
        if (rafId) cancelAnimationFrame(rafId);
        canvas?.remove();
        canvas = null;
        listeners.clear();
      },
      authoring,
    };
  },
};

export default plugin;

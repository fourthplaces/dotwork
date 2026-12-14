// Target-agnostic bidirectional CanvasBridge wire protocol between Studio and any isolated
// compiled target surface (distinct-origin Web iframe, native Simulator/window WS, or phone QR).
// Zero DOM, zero React, zero target-specific dependencies.

import type { Box } from './geom.ts';
import type { HitCandidate, HitIntent } from './interaction.ts';

export const CANVAS_BRIDGE_CHANNEL = 'dotwork.canvas-bridge/v1' as const;

export type CanvasUpdateOutcome = 'hot' | 'restarted' | 'failed';

export type CanvasSurfaceKind = 'web' | 'native' | 'in-process';

export type CanvasRunnerState = 'idle' | 'building' | 'ready' | 'error';

export type CanvasLogLevel = 'log' | 'warn' | 'error';

export type CanvasSurfaceDiagnostic = {
  message: string;
  file?: string;
  line?: number;
  column?: number;
  stack?: string;
};

export type StudioToSurfaceMessage =
  | { type: 'handshake'; mode: 'design' | 'preview'; paused: boolean }
  | { type: 'setMode'; mode: 'design' | 'preview' }
  | { type: 'setPaused'; paused: boolean }
  | { type: 'patchVars'; vars: Record<string, string | number> }
  | { type: 'patchNodeOverrides'; nodeId: string; overrides: Record<string, unknown> }
  | { type: 'selectNode'; nodeId: string | null }
  | { type: 'applyPayload'; payload: unknown; revision: number }
  | { type: 'setVariants'; variants: Record<string, boolean> }
  | { type: 'reset' }
  | {
      type: 'hitTest';
      requestId: number;
      surfaceId: string;
      x: number;
      y: number;
      intent: HitIntent;
      deep?: boolean;
    };

export type SurfaceToStudioMessage =
  | { type: 'ready'; capabilities?: { supportsHotPatch?: boolean } }
  | { type: 'updated'; revision: number; outcome: CanvasUpdateOutcome }
  | { type: 'rectsUpdated'; revision: number; rects: Record<string, Box> }
  | {
      type: 'hitTestResult';
      requestId: number;
      revision: number;
      target: HitCandidate | null;
      path: HitCandidate[];
    }
  | { type: 'log'; level: CanvasLogLevel; text: string }
  | { type: 'error'; diagnostic: CanvasSurfaceDiagnostic; fatal?: boolean }
  | { type: 'requestExit' };

export type CanvasBridgeEnvelope<T = StudioToSurfaceMessage | SurfaceToStudioMessage> = {
  channel: typeof CANVAS_BRIDGE_CHANNEL;
  sessionId: string;
  revision: number;
  token?: string;
  message: T;
};

export function createCanvasBridgeEnvelope<T>(
  sessionId: string,
  revision: number,
  message: T,
  token?: string,
): CanvasBridgeEnvelope<T> {
  return token
    ? { channel: CANVAS_BRIDGE_CHANNEL, sessionId, revision, token, message }
    : { channel: CANVAS_BRIDGE_CHANNEL, sessionId, revision, message };
}

export function isSurfaceToStudioMessage(value: unknown): value is SurfaceToStudioMessage {
  if (!value || typeof value !== 'object') return false;
  const m = value as Record<string, unknown>;
  switch (m.type) {
    case 'ready':
      return m.capabilities === undefined || (typeof m.capabilities === 'object' && m.capabilities !== null && !Array.isArray(m.capabilities));
    case 'updated':
      return (
        typeof m.revision === 'number' &&
        (m.outcome === 'hot' || m.outcome === 'restarted' || m.outcome === 'failed')
      );
    case 'rectsUpdated':
      return typeof m.revision === 'number' && typeof m.rects === 'object' && m.rects !== null && !Array.isArray(m.rects);
    case 'hitTestResult':
      return (
        typeof m.requestId === 'number' &&
        typeof m.revision === 'number' &&
        Array.isArray(m.path)
      );
    case 'log':
      return (
        (m.level === 'log' || m.level === 'warn' || m.level === 'error') &&
        typeof m.text === 'string'
      );
    case 'error':
      return (
        typeof m.diagnostic === 'object' &&
        m.diagnostic !== null &&
        typeof (m.diagnostic as Record<string, unknown>).message === 'string'
      );
    case 'requestExit':
      return true;
    default:
      return false;
  }
}

export function isStudioToSurfaceMessage(value: unknown): value is StudioToSurfaceMessage {
  if (!value || typeof value !== 'object') return false;
  const m = value as Record<string, unknown>;
  switch (m.type) {
    case 'handshake':
      return (m.mode === 'design' || m.mode === 'preview') && typeof m.paused === 'boolean';
    case 'setMode':
      return m.mode === 'design' || m.mode === 'preview';
    case 'setPaused':
      return typeof m.paused === 'boolean';
    case 'patchVars':
      return typeof m.vars === 'object' && m.vars !== null && !Array.isArray(m.vars);
    case 'patchNodeOverrides':
      return (
        typeof m.nodeId === 'string' &&
        m.nodeId.length > 0 &&
        typeof m.overrides === 'object' &&
        m.overrides !== null &&
        !Array.isArray(m.overrides)
      );
    case 'selectNode':
      return m.nodeId === null || typeof m.nodeId === 'string';
    case 'applyPayload':
      return typeof m.revision === 'number';
    case 'setVariants':
      return typeof m.variants === 'object' && m.variants !== null && !Array.isArray(m.variants);
    case 'reset':
      return true;
    case 'hitTest':
      return (
        typeof m.requestId === 'number' &&
        typeof m.surfaceId === 'string' &&
        typeof m.x === 'number' &&
        typeof m.y === 'number' &&
        (m.intent === 'hover' || m.intent === 'select' || m.intent === 'deep-select') &&
        (m.deep === undefined || typeof m.deep === 'boolean')
      );
    default:
      return false;
  }
}

export function isCanvasBridgeEnvelope(
  value: unknown,
  expectedSessionId?: string,
  expectedToken?: string,
): value is CanvasBridgeEnvelope {
  if (!value || typeof value !== 'object') return false;
  const obj = value as Record<string, unknown>;
  if (obj.channel !== CANVAS_BRIDGE_CHANNEL) return false;
  if (typeof obj.sessionId !== 'string' || !obj.sessionId) return false;
  if (expectedSessionId !== undefined && obj.sessionId !== expectedSessionId) return false;
  if (expectedToken !== undefined && obj.token !== expectedToken) return false;
  if (typeof obj.revision !== 'number') return false;
  if (!obj.message || typeof obj.message !== 'object') return false;
  return typeof (obj.message as Record<string, unknown>).type === 'string';
}

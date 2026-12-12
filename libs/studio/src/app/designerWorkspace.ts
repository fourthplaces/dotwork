// Web Studio projections onto the portable Rust workspace shell (`transitionWorkspaceCore`).
//
// Each helper sends ONLY the state slice its event reads (Rust fills every other field with
// `WorkspaceState::default()`), and maps the decided slice back. Reducers run the core offline
// (`sessionId` omitted) so only pure state decisions come back — server effects stay with the
// existing Web fetch paths. Never pass app state, stage trees, `.pc` trees, or per-frame geometry.

import type { Size, Transform } from '@dotwork/stage-protocol';
import {
  createInitialWorkspaceCoreState,
  transitionWorkspaceCore,
  type WorkspaceCoreEffect,
  type WorkspaceCoreEvent,
  type WorkspaceCoreState,
  type WorkspaceCoreInvalidationReason,
  type WorkspaceCorePcFile,
  type WorkspaceCoreZoomDirection,
} from './designerCore.ts';

/** Placeholder session id for host-local decisions that require a "connected" core. */
const WEB_LOCAL_SESSION = 'web-local';
/** Synthetic request id: Web fences these responses elsewhere, so the core fence always matches. */
const LOCAL_REQUEST_ID = 1;

/** Panel visibility toggle. Web narrow-viewport rules are applied by the caller afterwards. */
export function togglePanelCore(side: 'left' | 'right', open: boolean): boolean {
  if (side === 'left') {
    return transitionWorkspaceCore({ leftPanelOpen: open }, { type: 'leftPanelToggled' }).state
      .leftPanelOpen;
  }
  return transitionWorkspaceCore({ rightPanelOpen: open }, { type: 'rightPanelToggled' }).state
    .rightPanelOpen;
}

/** Discrete zoom step about the viewport center (Web `ui/canvasZoomStepped`). */
export function stepZoomCore(
  transform: Transform,
  size: Size,
  direction: WorkspaceCoreZoomDirection,
): Transform {
  const { state } = transitionWorkspaceCore(
    {
      stageZoom: transform.z,
      stagePan: { x: transform.x, y: transform.y },
      stageViewport: { width: size.width, height: size.height },
    },
    { type: 'stageZoomStepped', direction },
  );
  return { x: state.stagePan.x, y: state.stagePan.y, z: state.stageZoom };
}

/** Active `.pc` file selection. Empty/unchanged paths are no-ops in the core. */
export function selectPcFileCore(activePcPath: string | null, path: string): string | null {
  return transitionWorkspaceCore({ activePcPath }, { type: 'pcFileSelected', path }).state
    .activePcPath;
}

/**
 * File-list sync fallback when no `.pc` file is active yet. The core picks the first non-empty
 * path; Web prefers the server-flagged `active` page, so it is ordered first.
 * Returns the unchanged `activePcPath` without crossing the seam when one is already set.
 */
export function syncPcFilesActivePathCore(
  activePcPath: string | null,
  entries: ReadonlyArray<WorkspaceCorePcFile & { active?: boolean }>,
): string | null {
  if (activePcPath || entries.length === 0) return activePcPath;
  const active = entries.find((e) => e.active);
  const ordered = active ? [active, ...entries.filter((e) => e !== active)] : entries;
  const files: WorkspaceCorePcFile[] = ordered.map((e) => ({
    path: e.path,
    label: e.label ?? '',
    target: e.target ?? '',
  }));
  return transitionWorkspaceCore(
    { inflight: { files: LOCAL_REQUEST_ID } },
    { type: 'pcFilesSynced', requestId: LOCAL_REQUEST_ID, files },
  ).state.activePcPath;
}

/** Server undo/redo availability (Web `stage/historySynced`). */
export function syncHistoryCore(
  canUndo: boolean,
  canRedo: boolean,
): { canUndo: boolean; canRedo: boolean } {
  const { state } = transitionWorkspaceCore(
    { inflight: { history: LOCAL_REQUEST_ID } },
    { type: 'historySynced', requestId: LOCAL_REQUEST_ID, canUndo, canRedo },
  );
  return { canUndo: state.canUndo, canRedo: state.canRedo };
}

/**
 * Preview/surface revision after a document invalidation (Web `session/previewRevisionBumped`).
 * Revision fencing already happened host-side (see {@link createServerInvalidationFence}).
 */
export function bumpPreviewRevisionCore(previewRevision: number): number {
  return transitionWorkspaceCore(
    { sessionId: WEB_LOCAL_SESSION, surfaceRevision: previewRevision },
    { type: 'serverInvalidated', reason: 'pc_updated' },
  ).state.surfaceRevision;
}

function wireRev(rev: unknown): number | null {
  return typeof rev === 'number' && Number.isFinite(rev) && rev >= 0 ? Math.floor(rev) : null;
}

/**
 * Per-connection server invalidation fence keyed on the genuine server session id and the
 * channel event `rev`. `accept` is `true` when the core decides the event invalidates the document
 * and `rev` (if any) is newer than the last accepted one; a new session id resets the fence.
 * Events without a session id are accepted unfenced (legacy behavior).
 */
export function createServerInvalidationFence(): {
  accept: (
    sessionId: string | null | undefined,
    reason: WorkspaceCoreInvalidationReason,
    rev?: number | null,
  ) => boolean;
} {
  let fenceSession: string | null = null;
  let serverRev = 0;
  return {
    accept(sessionId, reason, rev) {
      if (!sessionId) {
        return transitionWorkspaceCore(
          { sessionId: WEB_LOCAL_SESSION },
          { type: 'serverInvalidated', reason },
        ).state.surfaceRevision !== 0;
      }
      if (sessionId !== fenceSession) {
        fenceSession = sessionId;
        serverRev = 0;
      }
      const res = transitionWorkspaceCore(
        { sessionId, serverRev },
        { type: 'serverInvalidated', reason, rev: wireRev(rev) },
      );
      serverRev = res.state.serverRev;
      return res.state.surfaceRevision !== 0;
    },
  };
}

// --- Inspector style-edit orchestration (optimistic edit, rollback, stale-refresh fence) ---

/** Host-side inspected node facts the core needs (styles flattened to display strings). */
export type InspectedStyleSnapshot = {
  virtId: string;
  sourceId?: string | null;
  sourceFile?: string | null;
  name?: string | null;
  isReadOnly?: boolean;
  styles: Record<string, string>;
};

/** Flattens evaluated `.pc` style values (`{ value, origin }`) into the core's string map. */
export function flattenEvaluatedStyles(
  styles: Record<string, { value?: unknown } | null | undefined> | null | undefined,
): Record<string, string> {
  const out: Record<string, string> = {};
  if (!styles) return out;
  for (const [key, ev] of Object.entries(styles)) {
    const v = ev?.value;
    if (v === undefined || v === null) continue;
    out[key] = typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean'
      ? String(v)
      : JSON.stringify(v);
  }
  return out;
}

/** CSS property bookkeeping key for a style control id (`pc.style:color` → `color`). */
export function stylePropertyForControl(controlId: string): string {
  return controlId.slice(controlId.lastIndexOf(':') + 1);
}

function toCoreNode(node: InspectedStyleSnapshot) {
  return {
    virtId: node.virtId,
    sourceId: node.sourceId ?? null,
    sourceFile: node.sourceFile ?? null,
    name: node.name ?? '',
    kind: 'element',
    isReadOnly: Boolean(node.isReadOnly),
    activeStyles: node.styles,
    authoredStyles: node.styles,
  };
}

export type PcStyleEditCoordinator = {
  /** Records the genuine server session id (from snapshots / channel events). */
  noteSession: (sessionId: string | null | undefined) => void;
  /**
   * Registers an optimistic discrete style edit. Returns the core request id, or `null` when the
   * core declines (no session yet, read-only node, unchanged value) — callers keep legacy behavior.
   */
  begin: (input: {
    pcPath: string;
    node: InspectedStyleSnapshot;
    property: string;
    value: string;
  }) => number | null;
  /** Server ack. Returns the inspect fence id to gate the refresh result, or `null` if stale. */
  commit: (requestId: number, rev: number | null | undefined) => number | null;
  /** Server failure. Returns `true` when the core decided a rollback (`styleEditReverted`). */
  fail: (requestId: number, message?: string | null) => boolean;
  /**
   * Fences an inspector refresh result: rejected when superseded, or when the host selection
   * (`currentVirtId`) moved away from the edited node while the request was in flight.
   */
  acceptInspected: (
    requestId: number,
    currentVirtId: string | null,
    node: InspectedStyleSnapshot | null,
  ) => boolean;
  /** Read-only view for tests/diagnostics. */
  peek: () => WorkspaceCoreState;
};

export function createPcStyleEditCoordinator(): PcStyleEditCoordinator {
  let state: WorkspaceCoreState = createInitialWorkspaceCoreState();
  let knownSession: string | null = null;
  const run = (event: WorkspaceCoreEvent): WorkspaceCoreEffect[] => {
    const res = transitionWorkspaceCore(state, event);
    state = res.state;
    return res.effects;
  };
  return {
    noteSession(sessionId) {
      if (sessionId) knownSession = sessionId;
    },
    begin({ pcPath, node, property, value }) {
      if (!knownSession || !pcPath || !node.virtId || !property) return null;
      if (state.sessionId !== knownSession) {
        // Effects (refresh requests) are intentionally not executed: Web already owns those fetches.
        run({ type: 'sessionConnected', sessionId: knownSession, rev: 0, activePcPath: pcPath, target: 'html' });
      } else if (state.activePcPath !== pcPath) {
        run({ type: 'pcFileSelected', path: pcPath });
      }
      if (state.inspectTarget !== node.virtId || !state.inspectedNode) {
        // Reuse an inspect the core already has in flight for this target (e.g. after a session
        // reset); otherwise let the core issue one. The host's current node answers it, so no
        // request is ever sent for it.
        let requestId = state.inspectTarget === node.virtId ? state.inflight.inspect : null;
        if (requestId === null) {
          const inspect = run({ type: 'inspectTargetChanged', virtId: node.virtId }).find(
            (e) => e.kind === 'inspectPcNode',
          );
          requestId = inspect ? inspect.requestId : null;
        }
        if (requestId === null) return null;
        run({ type: 'inspectedNodeSynced', requestId, node: toCoreNode(node) });
      }
      const mutate = run({ type: 'pcStyleEdited', property, value }).find(
        (e) => e.kind === 'mutatePcStyle',
      );
      return mutate ? mutate.requestId : null;
    },
    commit(requestId, rev) {
      const inspect = run({ type: 'pcStyleEditCommitted', requestId, rev: wireRev(rev) }).find(
        (e) => e.kind === 'inspectPcNode',
      );
      return inspect ? inspect.requestId : null;
    },
    fail(requestId, message) {
      return run({ type: 'pcStyleEditFailed', requestId, message: message ?? null }).some(
        (e) => e.kind === 'styleEditReverted',
      );
    },
    acceptInspected(requestId, currentVirtId, node) {
      if ((currentVirtId || null) !== state.inspectTarget) {
        run({ type: 'inspectTargetChanged', virtId: currentVirtId });
      }
      if (state.inflight.inspect !== requestId) return false;
      run({ type: 'inspectedNodeSynced', requestId, node: node ? toCoreNode(node) : null });
      return state.inflight.inspect === null;
    },
    peek: () => state,
  };
}

const coordinators = new WeakMap<object, PcStyleEditCoordinator>();

/** One coordinator per session client (no React hook needed; GC'd with the client). */
export function pcStyleEditCoordinatorFor(owner: object): PcStyleEditCoordinator {
  let c = coordinators.get(owner);
  if (!c) {
    c = createPcStyleEditCoordinator();
    coordinators.set(owner, c);
  }
  return c;
}

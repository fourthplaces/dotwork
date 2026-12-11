import type { CompiledMountArtifact, RendererCommand } from '@dotwork/stage-protocol';

/**
 * Extract an atomic `updateMountedArtifacts` command from a server `pc_updated` payload
 * whenever cross-target child artifacts were recompiled alongside HTML patches.
 */
export function selectMountedArtifactsCommand(
  payload: Record<string, unknown>,
): Extract<RendererCommand, { kind: 'updateMountedArtifacts' }> | null {
  const updated = payload.mountedArtifactsUpdated as
    | Record<string, CompiledMountArtifact>
    | undefined;
  if (!updated || typeof updated !== 'object' || Object.keys(updated).length === 0) {
    return null;
  }
  return {
    kind: 'updateMountedArtifacts',
    artifacts: updated,
  };
}

/**
 * Returns `true` when the server `pc_updated` payload can affect `preferredPc`.
 * When `dotwork-server` includes dependency-pruned `htmlPatchesByCanvas` / `htmlOutputsByCanvas`
 * maps and `preferredPc` is absent from both (and not the directly edited `path`, nor accompanied
 * by updated mounted child artifacts), the edit belongs strictly to an off-screen `.pc` file so
 * the active canvas can skip recompile, diagnostics churn, and Shadow DOM teardown.
 */
export function doesPcUpdateAffectCanvas(
  payload: Record<string, unknown>,
  preferredPc?: string,
): boolean {
  if (!preferredPc) return true;
  if (payload.path === preferredPc) return true;
  const byCanvas = payload.htmlPatchesByCanvas as Record<string, unknown> | undefined;
  const outputsByCanvas = payload.htmlOutputsByCanvas as Record<string, unknown> | undefined;
  if (byCanvas && Object.prototype.hasOwnProperty.call(byCanvas, preferredPc)) return true;
  if (outputsByCanvas && Object.prototype.hasOwnProperty.call(outputsByCanvas, preferredPc)) {
    return true;
  }
  const mounted = payload.mountedArtifactsUpdated as Record<string, unknown> | undefined;
  if (mounted && typeof mounted === 'object' && Object.keys(mounted).length > 0) return true;
  if (Array.isArray(payload.liveEnvelopes)) {
    for (const env of payload.liveEnvelopes) {
      if (env && typeof env === 'object' && (env as { file?: unknown }).file === preferredPc) {
        return true;
      }
    }
  }
  // If the server explicitly emitted canvas maps and `preferredPc` is in neither, it is off-screen.
  if (
    Object.prototype.hasOwnProperty.call(payload, 'htmlPatchesByCanvas') ||
    Object.prototype.hasOwnProperty.call(payload, 'htmlOutputsByCanvas')
  ) {
    return false;
  }
  return true;
}

/**
 * Returns `true` when the server explicitly evaluated `preferredPc` and emitted an empty patch
 * array (`htmlPatchesByCanvas[preferredPc] === []`), proving the client DOM is already in exact
 * sync (e.g. final commit matched the last streamed preview) so no full `compilePcFile` fallback
 * should be fired.
 */
export function isHtmlCanvasNoOpUpdate(
  payload: Record<string, unknown>,
  preferredPc?: string,
): boolean {
  if (!preferredPc) return false;
  const byCanvas = payload.htmlPatchesByCanvas as Record<string, unknown[]> | undefined;
  if (byCanvas && Object.prototype.hasOwnProperty.call(byCanvas, preferredPc)) {
    const patches = byCanvas[preferredPc];
    const outputsByCanvas = payload.htmlOutputsByCanvas as Record<string, unknown> | undefined;
    const hasOutput = Boolean(outputsByCanvas && outputsByCanvas[preferredPc]);
    return Array.isArray(patches) && patches.length === 0 && !hasOutput;
  }
  return false;
}

/**
 * Pure, stateless mapping from a server `pc_updated` event payload to the explicit
 * `RendererCommand` for an HTML StageHost. Hydration vs incremental patching is owned
 * solely by `HtmlStageHost` via `fallbackPayload`.
 */
export function selectHtmlCanvasCommand(
  payload: Record<string, unknown>,
  preferredPc?: string,
): RendererCommand | null {
  const byCanvas = payload.htmlPatchesByCanvas as Record<string, unknown[]> | undefined;
  const outputsByCanvas = payload.htmlOutputsByCanvas as Record<string, unknown> | undefined;
  // When the stage is bound to an explicit `preferredPc` (e.g. `studio-showcase.pc`), NEVER
  // fall back to an unrelated sibling canvas (e.g. a newly created `inspector-board.pc`) —
  // doing so would clobber the active stage DOM and break subsequent patch-only updates!
  const targetPc = preferredPc
    ? preferredPc
    : Object.keys(outputsByCanvas ?? {})[0] ?? Object.keys(byCanvas ?? {})[0];
  if (!targetPc) return null;

  const canvasPatches = byCanvas?.[targetPc];
  const canvasOutput = outputsByCanvas?.[targetPc];
  if (canvasPatches && canvasPatches.length > 0) {
    return {
      kind: 'applyPatches',
      patches: canvasPatches,
      ...(canvasOutput ? { fallbackPayload: canvasOutput } : {}),
    };
  }
  if (canvasOutput) {
    return { kind: 'applyPayload', payload: canvasOutput };
  }
  const directPatches = Array.isArray(payload.htmlPatches)
    ? (payload.htmlPatches as unknown[])
    : null;
  if (directPatches && directPatches.length > 0 && payload.path === targetPc) {
    return {
      kind: 'applyPatches',
      patches: directPatches,
      ...(payload.htmlOutput ? { fallbackPayload: payload.htmlOutput } : {}),
    };
  }
  if (payload.htmlOutput && payload.path === targetPc) {
    return { kind: 'applyPayload', payload: payload.htmlOutput };
  }
  return null;
}

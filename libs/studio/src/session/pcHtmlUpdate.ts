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

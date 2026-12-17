// Pure helper mapping a StudioSessionSnapshot to `stage.in.sessionSynced` input.

import type { StudioSessionSnapshot } from '../../session/types.ts';

export type StageSessionSyncPayload = {
  readonly rev: number;
  readonly history: Array<{ readonly id: string; readonly label: string; readonly by: 'user' | 'ai' }>;
  readonly cursor: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly sources: Array<{
    readonly id: string;
    readonly filename: string;
    readonly thumbUrl: string | null;
  }>;
};

export function buildStageSessionSyncEvent(
  snap: StudioSessionSnapshot,
  endpoint: string,
): StageSessionSyncPayload {
  const rawHistory = snap.history ?? [];
  const steps = rawHistory.slice(1).map((h) => ({
    id: h.id,
    label: h.label,
    by: h.by === 'ai' ? ('ai' as const) : ('user' as const),
  }));
  const cursor = typeof snap.historyCursor === 'number' ? snap.historyCursor : steps.length;
  const sources = (snap.sources ?? []).map((src) => {
    const thumbPath =
      src.derived?.find((d) => d.kind === 'cutout')?.path ??
      src.derived?.find((d) => d.kind === 'thumbnail' || d.kind === 'keyframe')?.path ??
      (src.mediaType.startsWith('image/') ? src.embeddedPath : null);
    return {
      id: src.id,
      filename: src.filename,
      thumbUrl:
        endpoint && thumbPath ? `${endpoint}/source-files/${encodeURI(thumbPath)}` : null,
    };
  });
  return {
    rev: typeof snap.rev === 'number' ? snap.rev : 0,
    history: steps,
    cursor,
    canUndo: Boolean(snap.canUndo),
    canRedo: Boolean(snap.canRedo),
    sources,
  };
}

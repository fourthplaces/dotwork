import type { DesignerPatch, StagingSet, VariationProposal } from './types.ts';

export interface ProjectedStagingState {
  proposals: VariationProposal[];
  previewingId: string | null;
}

export type StagingProjectionAction =
  | {
      kind: 'replace';
      staging: ProjectedStagingState;
      restoreBaseline: boolean;
      previewPatch: DesignerPatch | null;
    }
  | {
      kind: 'preview';
      previewingId: string | null;
      restoreBaseline: boolean;
      previewPatch: DesignerPatch | null;
    }
  | {
      kind: 'apply';
      target: VariationProposal | null;
      restoreBaseline: boolean;
    }
  | {
      kind: 'clear';
      restoreBaseline: true;
    }
  | {
      kind: 'noop';
    };

export interface StagingProjectorEvent {
  seq?: number;
  rev?: number;
  eventType: string;
  payload: Record<string, unknown>;
}

function normalizeAuthorizedPublicProposals(raw: unknown): VariationProposal[] {
  if (!Array.isArray(raw)) return [];
  const out: VariationProposal[] = [];
  for (let idx = 0; idx < raw.length; idx += 1) {
    const item = raw[idx];
    if (!item || typeof item !== 'object') continue;
    const rec = item as VariationProposal;
    // Defensive privacy guard: public Studio projector never surfaces `private: true` proposals.
    if (rec.private === true) continue;
    out.push({
      ...rec,
      id: typeof rec.id === 'string' && rec.id.length > 0 ? rec.id : `var-${idx + 1}`,
      label: typeof rec.label === 'string' ? rec.label : '',
      patch: rec.patch && typeof rec.patch === 'object' ? rec.patch : {},
    });
  }
  return out;
}

function fingerprintStaging(proposals: readonly VariationProposal[], previewingId: string | null): string {
  return JSON.stringify({
    previewingId,
    proposals: proposals.map((p) => ({
      id: p.id,
      label: p.label,
      patch: p.patch,
      status: p.status ?? null,
      codeWrites: p.codeWrites ?? null,
      assetWrites: p.assetWrites ?? null,
    })),
  });
}

export interface LosslessStagingProjector {
  project(ev: StagingProjectorEvent, current: StagingSet): StagingProjectionAction;
}

/**
 * Lossless Studio staging compatibility projector (Contract 4.3, Gate G11).
 *
 * - Preserves full authorized public proposal payloads (including `patch`, `codeWrites`, `assetWrites`).
 * - Applies replacement public snapshots on `staging_updated` / `staging.updated` (including
 *   public -> private removal) without globally wiping sibling public proposals.
 * - Supports canonical `staging.*` events alongside legacy `command_applied` (`variations.*`)
 *   and deduplicates back-to-back canonical/legacy deliveries for the same staging state.
 */
export function createLosslessStagingProjector(): LosslessStagingProjector {
  const state = {
    lastCanonicalFingerprint: null as string | null,
    lastCanonicalRev: -1,
    lastLegacySeq: -1,
  };

  const applyReplacementSnapshot = (
    rawStaging: Record<string, unknown>,
    current: StagingSet,
    evRev: number | undefined,
    isCanonical: boolean,
  ): StagingProjectionAction => {
    const proposals = normalizeAuthorizedPublicProposals(rawStaging.proposals);
    const rawPreviewId =
      typeof rawStaging.previewingId === 'string' && rawStaging.previewingId.length > 0
        ? rawStaging.previewingId
        : null;
    const previewingId =
      rawPreviewId && proposals.some((p) => p.id === rawPreviewId) ? rawPreviewId : null;
    const fp = fingerprintStaging(proposals, previewingId);

    if (
      isCanonical &&
      state.lastCanonicalFingerprint === fp &&
      typeof evRev === 'number' &&
      evRev === state.lastCanonicalRev
    ) {
      return { kind: 'noop' };
    }
    if (isCanonical) {
      state.lastCanonicalFingerprint = fp;
      state.lastCanonicalRev = typeof evRev === 'number' ? evRev : state.lastCanonicalRev;
    }

    const prevPreviewId = current.previewingId ?? null;
    const previewTarget = previewingId
      ? proposals.find((p) => p.id === previewingId) ?? null
      : null;
    const prevPreviewRemoved =
      prevPreviewId !== null && !proposals.some((p) => p.id === prevPreviewId);
    const restoreBaseline = prevPreviewRemoved || (prevPreviewId !== null && previewingId === null);

    return {
      kind: 'replace',
      staging: { proposals, previewingId },
      restoreBaseline,
      previewPatch: previewTarget ? previewTarget.patch : null,
    };
  };

  return {
    project(ev: StagingProjectorEvent, current: StagingSet): StagingProjectionAction {
      const { eventType, payload } = ev;

      // 1. Canonical snapshot delivery (`staging_updated`, `staging.updated`).
      if (eventType === 'staging_updated' || eventType === 'staging.updated') {
        const rawStaging =
          payload.staging && typeof payload.staging === 'object'
            ? (payload.staging as Record<string, unknown>)
            : payload;
        return applyReplacementSnapshot(rawStaging, current, ev.rev, true);
      }

      // 2. Canonical action events (`staging.proposed`, `staging.previewed`, `staging.applied`, `staging.discarded`).
      if (eventType === 'staging.proposed') {
        const proposals = normalizeAuthorizedPublicProposals(
          payload.proposals ?? payload.variations,
        );
        const fp = fingerprintStaging(proposals, null);
        state.lastCanonicalFingerprint = fp;
        state.lastCanonicalRev = typeof ev.rev === 'number' ? ev.rev : state.lastCanonicalRev;
        return {
          kind: 'replace',
          staging: { proposals, previewingId: null },
          restoreBaseline: true,
          previewPatch: null,
        };
      }
      if (eventType === 'staging.previewed') {
        const vid =
          typeof payload.variationId === 'string' && payload.variationId.length > 0
            ? payload.variationId
            : typeof payload.previewingId === 'string' && payload.previewingId.length > 0
              ? payload.previewingId
              : null;
        const target = vid ? current.proposals.find((p) => p.id === vid) ?? null : null;
        const nextPreviewId = target ? target.id : null;
        state.lastCanonicalFingerprint = fingerprintStaging(current.proposals, nextPreviewId);
        state.lastCanonicalRev = typeof ev.rev === 'number' ? ev.rev : state.lastCanonicalRev;
        return {
          kind: 'preview',
          previewingId: nextPreviewId,
          restoreBaseline: !target,
          previewPatch: target ? target.patch : null,
        };
      }
      if (eventType === 'staging.applied') {
        const vid = typeof payload.variationId === 'string' ? payload.variationId : '';
        const target = vid ? current.proposals.find((p) => p.id === vid) ?? null : null;
        state.lastCanonicalFingerprint = fingerprintStaging([], null);
        state.lastCanonicalRev = typeof ev.rev === 'number' ? ev.rev : state.lastCanonicalRev;
        return {
          kind: 'apply',
          target,
          restoreBaseline: !target,
        };
      }
      if (eventType === 'staging.discarded') {
        if (payload.staging && typeof payload.staging === 'object') {
          return applyReplacementSnapshot(
            payload.staging as Record<string, unknown>,
            current,
            ev.rev,
            true,
          );
        }
        const vid =
          typeof payload.variationId === 'string' && payload.variationId.length > 0
            ? payload.variationId
            : null;
        if (vid) {
          const remaining = current.proposals.filter((p) => p.id !== vid);
          const nextPreviewId = current.previewingId === vid ? null : current.previewingId ?? null;
          state.lastCanonicalFingerprint = fingerprintStaging(remaining, nextPreviewId);
          state.lastCanonicalRev = typeof ev.rev === 'number' ? ev.rev : state.lastCanonicalRev;
          return {
            kind: 'replace',
            staging: { proposals: remaining, previewingId: nextPreviewId },
            restoreBaseline: current.previewingId === vid,
            previewPatch: null,
          };
        }
        state.lastCanonicalFingerprint = fingerprintStaging([], null);
        state.lastCanonicalRev = typeof ev.rev === 'number' ? ev.rev : state.lastCanonicalRev;
        return { kind: 'clear', restoreBaseline: true };
      }

      // 3. Legacy `command_applied` variations.* compatibility path with canonical deduplication.
      if (eventType !== 'command_applied') {
        return { kind: 'noop' };
      }
      if (typeof ev.seq === 'number' && ev.seq === state.lastLegacySeq) {
        return { kind: 'noop' };
      }
      const cmd = typeof payload.command === 'string' ? payload.command : '';
      const p = (payload.params ?? {}) as Record<string, unknown>;
      if (typeof ev.seq === 'number') {
        state.lastLegacySeq = ev.seq;
      }

      if (cmd === 'variations.propose') {
        const proposals = normalizeAuthorizedPublicProposals(p.variations);
        const fp = fingerprintStaging(proposals, null);
        if (
          state.lastCanonicalFingerprint === fp &&
          typeof ev.rev === 'number' &&
          ev.rev <= state.lastCanonicalRev
        ) {
          return { kind: 'noop' };
        }
        return {
          kind: 'replace',
          staging: { proposals, previewingId: null },
          restoreBaseline: true,
          previewPatch: null,
        };
      }
      if (cmd === 'variations.preview') {
        const vid =
          typeof p.variationId === 'string' && p.variationId.length > 0 ? p.variationId : null;
        const target = vid ? current.proposals.find((item) => item.id === vid) ?? null : null;
        const nextPreviewId = target ? target.id : null;
        const fp = fingerprintStaging(current.proposals, nextPreviewId);
        if (
          state.lastCanonicalFingerprint === fp &&
          typeof ev.rev === 'number' &&
          ev.rev <= state.lastCanonicalRev
        ) {
          return { kind: 'noop' };
        }
        return {
          kind: 'preview',
          previewingId: nextPreviewId,
          restoreBaseline: !target,
          previewPatch: target ? target.patch : null,
        };
      }
      if (cmd === 'variations.apply') {
        const vid = typeof p.variationId === 'string' ? p.variationId : '';
        const target = vid ? current.proposals.find((item) => item.id === vid) ?? null : null;
        if (
          !target &&
          state.lastCanonicalFingerprint === fingerprintStaging([], null) &&
          typeof ev.rev === 'number' &&
          ev.rev <= state.lastCanonicalRev
        ) {
          return { kind: 'noop' };
        }
        return {
          kind: 'apply',
          target,
          restoreBaseline: !target,
        };
      }
      if (cmd === 'variations.discard') {
        const vid =
          typeof p.variationId === 'string' && p.variationId.length > 0 ? p.variationId : null;
        if (vid) {
          const remaining = current.proposals.filter((item) => item.id !== vid);
          const nextPreviewId = current.previewingId === vid ? null : current.previewingId ?? null;
          const fp = fingerprintStaging(remaining, nextPreviewId);
          if (
            state.lastCanonicalFingerprint === fp &&
            typeof ev.rev === 'number' &&
            ev.rev <= state.lastCanonicalRev
          ) {
            return { kind: 'noop' };
          }
          return {
            kind: 'replace',
            staging: { proposals: remaining, previewingId: nextPreviewId },
            restoreBaseline: current.previewingId === vid,
            previewPatch: null,
          };
        }
        if (
          state.lastCanonicalFingerprint === fingerprintStaging([], null) &&
          typeof ev.rev === 'number' &&
          ev.rev <= state.lastCanonicalRev
        ) {
          return { kind: 'noop' };
        }
        return { kind: 'clear', restoreBaseline: true };
      }

      return { kind: 'noop' };
    },
  };
}

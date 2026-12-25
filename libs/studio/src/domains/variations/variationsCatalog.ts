// Pure, target-agnostic Side-by-Side Live Variations ("Try 3 Directions") domain helpers.
// Unifies Universal Exploration candidates (`html`, `dotwork/brushwork`, `SchemaAgent` custom
// engines) and staged AI `VariationProposal` sets into one side-by-side tile model with zero
// target-specific branching in Studio core.

import type {
  EngineOffer,
  ExplorationCandidate,
  ExplorationSlotRecord,
} from '@dotwork/stage-protocol';
import { summarizeVariationChanges } from '../../session/agentUi.ts';
import type { StagingSet } from '../../session/types.ts';

export type VariationTileOrigin = 'exploration' | 'staging';
export type VariationTileStatus = 'queued' | 'running' | 'ready' | 'failed';

export interface VariationTileCheckpoint {
  readonly ref: string;
  readonly label: string;
}

export interface VariationTileModel {
  readonly id: string;
  readonly slot: number;
  readonly origin: VariationTileOrigin;
  readonly status: VariationTileStatus;
  readonly label: string;
  readonly subtitle: string;
  readonly previewUrl: string;
  readonly hasPreviewImage: boolean;
  readonly previewing: boolean;
  readonly favorited: boolean;
  readonly canRetry: boolean;
  readonly canDismiss: boolean;
  readonly errorText: string;
  readonly candidateId: string;
  readonly candidateRevision: number;
  readonly draftTakeRef: string;
  readonly activePcPath: string | null;
  readonly checkpointA?: VariationTileCheckpoint;
  readonly checkpointB?: VariationTileCheckpoint;
}

export interface ExplorationSnapshotLike {
  readonly explorationId?: string;
  readonly runs?: ReadonlyArray<{
    readonly runId: string;
    readonly generation?: number;
    readonly slots?: ReadonlyArray<ExplorationSlotRecord>;
  }>;
  readonly candidates?: Readonly<Record<string, ReadonlyArray<ExplorationCandidate>>>;
  readonly favorites?: ReadonlyArray<string>;
}

function escapeXml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

const CSS_COLOR_LITERAL_RE =
  /^(?:#[0-9a-fA-F]{3,8}|(?:rgb|rgba|hsl|hsla)\(\s*[^)]+\))$/;

function parsePcColorToken(pc: string, names: readonly string[], fallback: string): string {
  for (const name of names) {
    const re = new RegExp(`\\b${name}\\s*:\\s*([^\\n;{}]+)`, 'gi');
    let match: RegExpExecArray | null;
    while ((match = re.exec(pc)) !== null) {
      const cleaned = match[1]!.trim().replace(/["']/g, '');
      if (CSS_COLOR_LITERAL_RE.test(cleaned)) return cleaned;
    }
  }
  return fallback;
}

function parsePcLengthToken(pc: string, names: readonly string[], fallbackPx: number): number {
  for (const name of names) {
    const re = new RegExp(`\\b${name}\\s*:\\s*([0-9]+(?:\\.[0-9]+)?)px\\b`, 'i');
    const match = re.exec(pc);
    if (match?.[1]) {
      const num = Number.parseFloat(match[1]);
      if (Number.isFinite(num)) return num;
    }
  }
  return fallbackPx;
}

function parseFirstStringLiteral(pc: string, fallback: string): string {
  const match = /\btext\s+"([^"]{2,64})"/i.exec(pc);
  return match?.[1]?.trim() || fallback;
}

/**
 * Render a crisp miniature SVG preview directly from an exploration candidate's `playable`
 * Paperclip JSON (`{ "theme.pc": "...", "screen.pc": "..." }`), reflecting the candidate's
 * real theme tokens (background, surface, ink, accent, border, radius) and layout archetype.
 */
export function parsePlayableThemePreviewSvg(
  playableJsonText: string,
  label: string,
): string | null {
  let files: Record<string, unknown>;
  try {
    const parsed = JSON.parse(playableJsonText);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
    files = parsed as Record<string, unknown>;
  } catch {
    return null;
  }

  const themePc = typeof files['theme.pc'] === 'string' ? files['theme.pc'] : '';
  const screenPc =
    typeof files['screen.pc'] === 'string'
      ? files['screen.pc']
      : Object.entries(files).find(([k, v]) => k.endsWith('.pc') && k !== 'theme.pc' && typeof v === 'string')?.[1] as string ?? '';
  if (!themePc && !screenPc) return null;

  const tokenSource = themePc || screenPc;
  const bg = parsePcColorToken(tokenSource, ['bg', 'bgCanvas', 'canvas', 'pageBg', 'background'], '#14171f');
  const surface = parsePcColorToken(tokenSource, ['surface', 'cardBg', 'bgPanel', 'panel', 'card'], '#1c212c');
  const ink = parsePcColorToken(tokenSource, ['ink', 'inkPrimary', 'fg', 'textPrimary', 'text'], '#eef2f6');
  const muted = parsePcColorToken(tokenSource, ['muted', 'inkMuted', 'inkSecondary', 'prose'], '#8b95a5');
  const accent = parsePcColorToken(tokenSource, ['accent', 'primary', 'brand', 'cta'], '#85aed1');
  const border = parsePcColorToken(tokenSource, ['border', 'borderStrong', 'hairline'], 'rgba(255,255,255,0.14)');
  const radiusNum = Math.max(
    2,
    Math.min(18, parsePcLengthToken(tokenSource, ['radius', 'radiusMd', 'radiusCard', 'radiusLg'], 10)),
  );

  const lowerLabel = `${label} ${screenPc}`.toLowerCase();
  const isBento = lowerLabel.includes('bento') || lowerLabel.includes('grid');
  const isSplit = lowerLabel.includes('split') || lowerLabel.includes('sidebar') || lowerLabel.includes('two');
  const heading = parseFirstStringLiteral(screenPc, label.replace(/^\d+\s*·\s*/, '')).slice(0, 32);

  let layoutSvg = '';
  if (isBento) {
    layoutSvg = `
      <rect x="20" y="54" width="166" height="72" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="32" y="68" width="92" height="10" rx="4" fill="${escapeXml(ink)}" opacity="0.88"/>
      <rect x="32" y="86" width="130" height="6" rx="3" fill="${escapeXml(muted)}" opacity="0.55"/>
      <rect x="32" y="102" width="54" height="14" rx="${Math.min(7, radiusNum)}" fill="${escapeXml(accent)}"/>
      <rect x="196" y="54" width="104" height="72" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <circle cx="248" cy="84" r="16" fill="${escapeXml(accent)}" opacity="0.28"/>
      <rect x="220" y="108" width="56" height="6" rx="3" fill="${escapeXml(muted)}" opacity="0.6"/>
      <rect x="20" y="136" width="90" height="46" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="118" y="136" width="90" height="46" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="216" y="136" width="84" height="46" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
    `;
  } else if (isSplit) {
    layoutSvg = `
      <rect x="20" y="54" width="136" height="128" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="34" y="72" width="94" height="11" rx="4" fill="${escapeXml(ink)}" opacity="0.9"/>
      <rect x="34" y="92" width="104" height="6" rx="3" fill="${escapeXml(muted)}" opacity="0.6"/>
      <rect x="34" y="104" width="82" height="6" rx="3" fill="${escapeXml(muted)}" opacity="0.45"/>
      <rect x="34" y="142" width="68" height="22" rx="${Math.min(11, radiusNum)}" fill="${escapeXml(accent)}"/>
      <rect x="166" y="54" width="134" height="128" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="180" y="68" width="106" height="62" rx="${Math.max(4, radiusNum - 3)}" fill="${escapeXml(accent)}" opacity="0.22"/>
      <rect x="180" y="142" width="76" height="7" rx="3" fill="${escapeXml(ink)}" opacity="0.72"/>
      <rect x="180" y="156" width="98" height="6" rx="3" fill="${escapeXml(muted)}" opacity="0.48"/>
    `;
  } else {
    layoutSvg = `
      <rect x="20" y="54" width="280" height="84" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="38" y="72" width="144" height="12" rx="4" fill="${escapeXml(ink)}" opacity="0.9"/>
      <rect x="38" y="92" width="198" height="7" rx="3" fill="${escapeXml(muted)}" opacity="0.58"/>
      <rect x="38" y="108" width="76" height="18" rx="${Math.min(9, radiusNum)}" fill="${escapeXml(accent)}"/>
      <rect x="20" y="148" width="135" height="34" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
      <rect x="165" y="148" width="135" height="34" rx="${radiusNum}" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
    `;
  }

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200" width="320" height="200">
    <rect width="320" height="200" fill="${escapeXml(bg)}"/>
    <rect x="20" y="18" width="280" height="24" rx="6" fill="${escapeXml(surface)}" stroke="${escapeXml(border)}" stroke-width="1"/>
    <circle cx="34" cy="30" r="4" fill="${escapeXml(accent)}"/>
    <text x="46" y="34" font-family="-apple-system, BlinkMacSystemFont, sans-serif" font-size="10" font-weight="600" fill="${escapeXml(ink)}">${escapeXml(heading)}</text>
    <circle cx="268" cy="30" r="4" fill="${escapeXml(accent)}"/>
    <circle cx="280" cy="30" r="4" fill="${escapeXml(ink)}" opacity="0.7"/>
    <circle cx="292" cy="30" r="4" fill="${escapeXml(muted)}" opacity="0.7"/>
    ${layoutSvg}
  </svg>`;

  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export function resolveExplorationTargetId(
  projectTargetId: string | null | undefined,
  offers: readonly EngineOffer[] | null | undefined,
): string {
  const cleanTarget = projectTargetId?.trim() || '';
  if (offers && offers.length > 0) {
    const exact = offers.find(
      (o) => o.targetId === cleanTarget && o.availability !== 'unavailable',
    );
    if (exact) return exact.targetId;
    const firstAvailable = offers.find((o) => o.availability !== 'unavailable');
    if (firstAvailable) return firstAvailable.targetId;
  }
  return cleanTarget || 'html';
}

export function extractExplorationImageArtifactUrl(
  candidate: ExplorationCandidate,
  artifactUrl: (digest: string) => string,
): string | null {
  const preferred =
    candidate.artifacts.find(
      (a) => (a.role === 'poster' || a.role === 'study') && a.mediaType.startsWith('image/'),
    ) ?? candidate.artifacts.find((a) => a.mediaType.startsWith('image/'));
  return preferred ? artifactUrl(preferred.digest) : null;
}

export function buildVariationTilesFromExploration(
  snapshot: ExplorationSnapshotLike,
  opts: {
    readonly previewingId: string | null;
    readonly resolvedPreviewUrls: ReadonlyMap<string, string>;
    readonly artifactUrl: (digest: string) => string;
  },
): { tiles: VariationTileModel[]; allSettled: boolean } {
  const runs = snapshot.runs ?? [];
  const latestRun = runs.length > 0 ? runs[runs.length - 1] : null;
  const slots = latestRun?.slots ?? [];
  const candidatesById = snapshot.candidates ?? {};
  const favorites = new Set(snapshot.favorites ?? []);

  const tiles: VariationTileModel[] = [];
  let allSettled = slots.length > 0;

  for (const slotRec of slots) {
    const revs = slotRec.candidateId ? candidatesById[slotRec.candidateId] ?? [] : [];
    const candidate = revs.length > 0 ? revs[revs.length - 1] : null;
    const status: VariationTileStatus =
      slotRec.status === 'ready' && candidate
        ? 'ready'
        : slotRec.status === 'failed'
          ? 'failed'
          : slotRec.status === 'running'
            ? 'running'
            : slotRec.status === 'cancelled'
              ? 'failed'
              : 'queued';

    if (status === 'queued' || status === 'running') {
      allSettled = false;
    }

    const tileId = candidate ? `${candidate.id}@${candidate.revision}` : `slot:${slotRec.slot}`;
    const previewUrl =
      (candidate ? opts.resolvedPreviewUrls.get(tileId) : undefined) ??
      (candidate ? extractExplorationImageArtifactUrl(candidate, opts.artifactUrl) : null) ??
      '';
    const cp0 = candidate?.checkpoints?.[0];
    const cp1 = candidate?.checkpoints?.[1];

    tiles.push({
      id: tileId,
      slot: slotRec.slot,
      origin: 'exploration',
      status,
      label: candidate?.label || `Direction ${slotRec.slot + 1}`,
      subtitle:
        status === 'ready'
          ? candidate?.targetId || 'Ready'
          : status === 'failed'
            ? slotRec.errorMessage || 'Generation failed'
            : 'Synthesizing direction…',
      previewUrl,
      hasPreviewImage: Boolean(previewUrl),
      previewing: opts.previewingId === tileId,
      favorited: Boolean(candidate && favorites.has(candidate.id)),
      canRetry: status === 'failed',
      canDismiss: false,
      errorText: slotRec.errorMessage ?? '',
      candidateId: candidate?.id ?? '',
      candidateRevision: candidate?.revision ?? 0,
      draftTakeRef: candidate?.draftTakeRef ?? '',
      activePcPath: candidate?.activePcPath ?? null,
      checkpointA: cp0 ? { ref: cp0.ref, label: cp0.label } : undefined,
      checkpointB: cp1 ? { ref: cp1.ref, label: cp1.label } : undefined,
    });
  }

  return { tiles, allSettled };
}

export function buildVariationTilesFromStaging(staging: StagingSet): VariationTileModel[] {
  const publicProposals = staging.proposals.filter((p) => !p.private);
  return publicProposals.map((prop, idx) => {
    const changes = summarizeVariationChanges(prop);
    const subtitle = prop.rationale?.trim() || changes.slice(0, 3).join(' · ') || 'Staged direction';
    const previewUrl = prop.previewDataUrl ?? '';
    return {
      id: prop.id,
      slot: idx,
      origin: 'staging',
      status: 'ready',
      label: `${idx + 1}. ${prop.label}`,
      subtitle,
      previewUrl,
      hasPreviewImage: Boolean(previewUrl),
      previewing: staging.previewingId === prop.id,
      favorited: false,
      canRetry: false,
      canDismiss: true,
      errorText: '',
      candidateId: prop.id,
      candidateRevision: 1,
      draftTakeRef: '',
      activePcPath: null,
    };
  });
}

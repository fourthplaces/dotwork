// Pure translator from backend LLM designer patch JSON into canonical DesignerPatch ops.

import { makeShadedPalette } from '@dotwork/particle-host/protocol';
import type { PersistedBoardSnapshot } from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';

type DesignerPatch = DotworkState['stage']['overridesByProject'][string]['designerPatches'][number];

export type RawHoldPatch = {
  color?: string;
  palette?: string[];
  hidden?: boolean;
  size?: number;
  at?: [number, number];
  depth?: number;
  brush?: number;
  density?: number;
  stroke?: number;
  dots?: number;
  speedScale?: number;
  spin?: Record<string, unknown> | null;
  swing?: Record<string, unknown> | Array<Record<string, unknown>> | null;
  flows?: Array<Record<string, unknown>>;
};

export type RawAddEntity = {
  id: string;
  shape?: string;
  dots?: number;
  color?: string;
  at?: [number, number];
  size?: number;
  depth?: number;
  brush?: number;
  spin?: Record<string, unknown> | null;
  flows?: Array<Record<string, unknown>>;
  body?: Record<string, unknown>;
  across?: string;
  down?: string;
  deep?: string;
};

export type BackendPatch = {
  look?: string;
  summary?: string;
  speedScale?: number;
  ops?: DesignerPatch['ops'];
  holds?: Record<string, RawHoldPatch>;
  addEntities?: RawAddEntity[];
  removeEntities?: string[];
};

export function translateBackendPatch(raw: BackendPatch | null | undefined): DesignerPatch | null {
  if (!raw || typeof raw !== 'object') return null;

  if (Array.isArray(raw.ops) && raw.ops.length > 0) {
    return {
      summary: raw.summary,
      look: typeof raw.look === 'string' ? raw.look : undefined,
      ops: raw.ops,
    };
  }

  const ops: DesignerPatch['ops'] = [];
  const look = typeof raw.look === 'string' && raw.look.trim() ? raw.look.trim() : undefined;

  if (typeof raw.speedScale === 'number' && Number.isFinite(raw.speedScale) && raw.speedScale > 0) {
    ops.push({ op: 'scale_speed', scale: raw.speedScale });
  }

  if (raw.holds && typeof raw.holds === 'object') {
    for (const [entityId, hp] of Object.entries(raw.holds)) {
      if (!hp || typeof hp !== 'object') continue;
      if (typeof hp.hidden === 'boolean') {
        ops.push({ op: 'set_visibility', entityId, hidden: hp.hidden });
      }
      if (typeof hp.speedScale === 'number' && Number.isFinite(hp.speedScale) && hp.speedScale > 0) {
        ops.push({ op: 'scale_speed', entityId, scale: hp.speedScale });
      }
      const hold: Record<string, unknown> = {};
      if (typeof hp.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(hp.color.trim())) {
        hold.palette = makeShadedPalette(hp.color.trim());
      } else if (Array.isArray(hp.palette) && hp.palette.length > 0) {
        hold.palette = hp.palette.filter((c) => typeof c === 'string');
      }
      if (typeof hp.size === 'number' && Number.isFinite(hp.size) && hp.size > 0) hold.size = hp.size;
      if (
        Array.isArray(hp.at) &&
        hp.at.length >= 2 &&
        typeof hp.at[0] === 'number' &&
        typeof hp.at[1] === 'number'
      ) {
        hold.at = [hp.at[0], hp.at[1]];
      }
      if (typeof hp.depth === 'number' && Number.isFinite(hp.depth)) hold.depth = hp.depth;
      if (typeof hp.brush === 'number' && Number.isFinite(hp.brush)) hold.brush = hp.brush;
      if (typeof hp.density === 'number' && Number.isFinite(hp.density)) hold.density = hp.density;
      if (typeof hp.stroke === 'number' && Number.isFinite(hp.stroke)) hold.stroke = hp.stroke;
      if (typeof hp.dots === 'number' && Number.isFinite(hp.dots) && hp.dots > 0) {
        hold.dots = Math.round(hp.dots);
      }
      if (hp.spin === null || (hp.spin && typeof hp.spin === 'object')) {
        hold.spin = hp.spin;
      }
      if (hp.swing === null || (hp.swing && typeof hp.swing === 'object')) {
        hold.swing = hp.swing;
      }
      if (Array.isArray(hp.flows)) {
        const sanitized = hp.flows.slice(0, 4).flatMap((fl) => {
          if (!fl || typeof fl !== 'object' || typeof fl.kind !== 'string') return [];
          const kind = fl.kind;
          const out: Record<string, unknown> = { ...fl };
          if (typeof out.duration !== 'number' || !Number.isFinite(out.duration) || out.duration <= 0) {
            out.duration = 8.0;
          }
          if (['wander', 'curl', 'wave', 'pulse', 'swell'].includes(kind)) {
            if (typeof out.far !== 'number' || !Number.isFinite(out.far)) out.far = 0.01;
          }
          if (kind === 'twist' && (typeof out.angle !== 'number' || !Number.isFinite(out.angle))) {
            out.angle = 0.25;
          }
          return [out];
        });
        if (sanitized.length > 0) hold.flows = sanitized;
      }
      if (Object.keys(hold).length > 0) {
        ops.push({ op: 'update_hold', entityId, hold });
      }
    }
  }

  if (Array.isArray(raw.addEntities)) {
    for (const item of raw.addEntities.slice(0, 4)) {
      if (!item || typeof item !== 'object' || !item.id) continue;
      const entityId = String(item.id).replace(/[^a-zA-Z0-9_]/g, '_');
      const painting: Record<string, unknown> = {
        shape: item.shape || 'ball',
      };
      if (item.across) painting.across = item.across;
      if (item.down) painting.down = item.down;
      if (item.deep) painting.deep = item.deep;

      const form: Record<string, unknown> = { painting };
      if (item.body && typeof item.body === 'object') form.body = item.body;
      if (item.spin && typeof item.spin === 'object') form.spin = item.spin;
      if (Array.isArray(item.flows)) form.flows = item.flows.slice(0, 4);

      const hold: Record<string, unknown> = {
        as: 'main',
        at: Array.isArray(item.at) && item.at.length >= 2 ? [item.at[0], item.at[1]] : [0, 0],
        size: typeof item.size === 'number' && Number.isFinite(item.size) ? item.size : 0.35,
      };
      if (typeof item.depth === 'number' && Number.isFinite(item.depth)) hold.depth = item.depth;
      if (typeof item.brush === 'number' && Number.isFinite(item.brush)) hold.brush = item.brush;
      if (typeof item.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(item.color.trim())) {
        hold.palette = makeShadedPalette(item.color.trim());
      }

      const entity: Record<string, unknown> = {
        dots: typeof item.dots === 'number' && item.dots > 0 ? Math.round(item.dots) : 2400,
        forms: { main: form },
      };

      ops.push({ op: 'add_entity', entityId, entity, hold });
    }
  }

  if (Array.isArray(raw.removeEntities)) {
    for (const entityId of raw.removeEntities) {
      if (typeof entityId === 'string' && entityId.trim()) {
        ops.push({ op: 'remove_entity', entityId: entityId.trim() });
      }
    }
  }

  if (ops.length === 0 && !look) return null;
  return { summary: raw.summary, look, ops };
}

export type AiHostPatchProposal = {
  readonly setScene?: string | null;
  readonly setRoles?: Readonly<Record<string, string>>;
  readonly setParams?: Readonly<Record<string, unknown>>;
  readonly fireCue?: string | null;
};

export type HeldAiParamEntry = {
  readonly key: string;
  readonly value: unknown;
  readonly projectId: string | null;
  readonly hostGeneration: number;
};

export type FilteredAiHostCommand = {
  readonly callId: string;
  readonly hostGeneration: number;
  readonly hydrateBaseline?: PersistedBoardSnapshot | null;
  readonly setScene: string | null;
  readonly setControls: ReadonlyArray<{
    readonly id: string;
    readonly value: number | string | boolean;
  }>;
  readonly setParams: ReadonlyArray<{ readonly key: string; readonly value: unknown }>;
  readonly fireCue: string | null;
};

export type CutoutAssetApply = {
  readonly projectId: string | null;
  readonly hostGeneration: number;
  readonly docRevision: number;
  readonly maskDataUrl: string | null;
  readonly cutoutDataUrl: string | null;
};

/**
 * Pure lock- and drag-filtering helper evaluated inside `stage.machine` against CURRENT
 * `renderInspectorSections` at commit time (never pre-await in `designer/hostPort.ts` or WS sync).
 */
export function filterAiHostPatchWithHold(
  callId: string,
  projectId: string | null,
  hostGeneration: number,
  proposal: AiHostPatchProposal,
  sections: ReadonlyArray<{ readonly controls: ReadonlyArray<{ readonly id: string; readonly locked?: boolean }> }>,
  draggingControls: ReadonlyArray<string> = [],
  hydrateBaseline: PersistedBoardSnapshot | null = null,
): {
  readonly cmd: FilteredAiHostCommand | null;
  readonly held: ReadonlyArray<HeldAiParamEntry>;
} {
  const lockedBare = new Set<string>();
  for (const sec of sections) {
    for (const c of sec.controls) {
      if (c.locked) {
        lockedBare.add(c.id);
        const bare = c.id.includes('.') ? (c.id.split('.').pop() ?? c.id) : c.id;
        lockedBare.add(bare);
      }
    }
  }
  const draggingBare = new Set<string>();
  for (const d of draggingControls) {
    draggingBare.add(d);
    const bare = d.includes('.') ? (d.split('.').pop() ?? d) : d;
    draggingBare.add(bare);
  }
  const sceneLocked = lockedBare.has('render.scene') || lockedBare.has('scene');
  const setScene =
    !sceneLocked && typeof proposal.setScene === 'string' && proposal.setScene.length > 0
      ? proposal.setScene
      : null;
  const setControls: Array<{ readonly id: string; readonly value: number | string | boolean }> = [];
  const setParams: Array<{ readonly key: string; readonly value: unknown }> = [];
  const held: HeldAiParamEntry[] = [];

  if (proposal.setRoles) {
    for (const [role, hex] of Object.entries(proposal.setRoles)) {
      const cid = `role.${role}`;
      if (lockedBare.has(cid) || lockedBare.has(role)) continue;
      if (draggingBare.has(cid) || draggingBare.has(role)) {
        held.push({ key: cid, value: hex, projectId, hostGeneration });
        continue;
      }
      setControls.push({ id: cid, value: hex });
    }
  }
  if (proposal.setParams) {
    for (const [k, v] of Object.entries(proposal.setParams)) {
      const bare = k.includes('.') ? (k.split('.').pop() ?? k) : k;
      if (lockedBare.has(k) || lockedBare.has(bare)) continue;
      if (draggingBare.has(k) || draggingBare.has(bare)) {
        held.push({ key: k, value: v, projectId, hostGeneration });
        continue;
      }
      if (
        (k.includes('.') || k.includes(':')) &&
        (typeof v === 'number' || typeof v === 'string' || typeof v === 'boolean')
      ) {
        setControls.push({ id: k, value: v });
      } else {
        setParams.push({ key: k, value: v });
      }
    }
  }
  const fireCue =
    typeof proposal.fireCue === 'string' && proposal.fireCue.length > 0 ? proposal.fireCue : null;

  if (!hydrateBaseline && !setScene && setControls.length === 0 && setParams.length === 0 && !fireCue) {
    return { cmd: null, held };
  }
  return {
    cmd: {
      callId,
      hostGeneration,
      ...(hydrateBaseline ? { hydrateBaseline } : {}),
      setScene,
      setControls,
      setParams,
      fireCue,
    },
    held,
  };
}

export function filterAiHostPatchByLocks(
  callId: string,
  hostGeneration: number,
  proposal: AiHostPatchProposal,
  sections: ReadonlyArray<{ readonly controls: ReadonlyArray<{ readonly id: string; readonly locked?: boolean }> }>,
): FilteredAiHostCommand | null {
  return filterAiHostPatchWithHold(callId, null, hostGeneration, proposal, sections).cmd;
}

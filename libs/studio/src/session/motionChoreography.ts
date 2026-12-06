import type { PcExpr, PcMutationOp } from './types.ts';

export interface MotionFeelPreset {
  id: string;
  label: string;
  kind: 'breathe' | 'wander' | 'wave' | 'pulse' | 'curl' | 'calm';
  far: number;
  duration: number;
  description: string;
}

export const MOTION_FEEL_PRESETS: readonly MotionFeelPreset[] = [
  {
    id: 'breathe-gentle',
    label: 'Breathe',
    kind: 'breathe',
    far: 0.012,
    duration: 4.5,
    description: 'Soft organic inhale/exhale drift',
  },
  {
    id: 'wander-float',
    label: 'Float',
    kind: 'wander',
    far: 0.022,
    duration: 6.0,
    description: 'Weightless ambient wandering arc',
  },
  {
    id: 'wave-sway',
    label: 'Sway',
    kind: 'wave',
    far: 0.018,
    duration: 3.6,
    description: 'Rhythmic breeze-like sway',
  },
  {
    id: 'pulse-crisp',
    label: 'Pulse',
    kind: 'pulse',
    far: 0.016,
    duration: 2.2,
    description: 'Crisp rhythmic heartbeat pulse',
  },
  {
    id: 'curl-swirl',
    label: 'Swirl',
    kind: 'curl',
    far: 0.026,
    duration: 5.2,
    description: 'Flowing curl-field turbulence',
  },
  {
    id: 'calm-still',
    label: 'Still',
    kind: 'calm',
    far: 0.0,
    duration: 8.0,
    description: 'Hold steady with minimal motion',
  },
];

/** Compute evenly spaced timestamps for a live Filmstrip Scrubber capture. */
export function buildFilmstripTimes(durationSecs = 2.4, frameCount = 6): number[] {
  const count = Math.max(2, Math.min(12, Math.round(frameCount)));
  const span = Math.max(0.2, Number.isFinite(durationSecs) ? durationSecs : 2.4);
  const out: number[] = [];
  for (let i = 0; i < count; i += 1) {
    const t = (span * i) / (count - 1);
    out.push(Math.round(t * 100) / 100);
  }
  return out;
}

/** Build an invertible Paperclip AST mutation inserting a `Flow` child on an entity/component node. */
export function buildInsertMotionFlowOp(
  parentId: string,
  preset: MotionFeelPreset,
): Extract<PcMutationOp, { op: 'insertChildElement' }> {
  const args: Array<[string, PcExpr]> = [
    ['kind', { kind: 'str', value: preset.kind === 'calm' ? 'breathe' : preset.kind }],
    ['far', { kind: 'number', value: preset.far }],
    ['duration', { kind: 'number', value: preset.duration }],
  ];
  return {
    op: 'insertChildElement',
    parentId,
    element: {
      id: '',
      tag: 'Flow',
      name: preset.id.replace(/-/g, '_'),
      args,
      styles: [],
      overrides: [],
      children: [],
    },
  };
}

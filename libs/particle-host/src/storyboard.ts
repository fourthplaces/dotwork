// Reversible multi-scene storyboard timeline for continuous scroll-scrubbed Brushwork playback.
// Pre-taps every adjacent scene transition onto a deterministic `createShow` timeline so
// `driver: 'storyboard'` (`0..1`) scrubs smoothly forward and backward mid-morph at 60fps.

import {
  createShow,
  PLAIN,
  type CompiledBook,
  type ShowHandle,
} from '@dotwork/particle-shapes';
import type { BookDocument } from './protocol.ts';
import {
  buildParticleTransitionManner,
  compileBookEntityTransitions,
  getParticleTransitionStroke,
  type ParticleTransitionConfig,
} from './inspector.ts';

export const STORYBOARD_HOLD_TICKS = 24;
export const STORYBOARD_TRANSITION_SECS = 3.0;
export const STORYBOARD_SEGMENT_TICKS = 240; // 4.0s per scene step at 60Hz
export const STORYBOARD_DETERMINISTIC_CHANCE = 0x51a7beef;

export interface StoryboardTimeline {
  show: ShowHandle;
  totalTicks: number;
  sceneCount: number;
}

export function buildStoryboardTimeline(opts: {
  compiled: CompiledBook;
  book: BookDocument | null;
  transitionConfig: ParticleTransitionConfig;
  strokes?: unknown;
  resolveTransitionForScene?: (idx: number) => ParticleTransitionConfig;
  resolveNamedManner?: (sceneIdx: number) => Record<string, unknown>;
}): StoryboardTimeline {
  const { compiled, book, transitionConfig, strokes } = opts;
  const sceneCount = Math.max(1, compiled.count);
  const baseCfg = opts.resolveTransitionForScene?.(0) ?? transitionConfig;
  const show = createShow(compiled, {
    page: 0,
    chance: STORYBOARD_DETERMINISTIC_CHANCE,
    ...(strokes ? { strokes } : {}),
  }) as ShowHandle;

  const defaults: Record<string, unknown> = {
    ...PLAIN,
    ...buildParticleTransitionManner(baseCfg, STORYBOARD_TRANSITION_SECS),
    stroke: getParticleTransitionStroke(baseCfg),
  };
  for (const k of Object.keys(defaults)) show.set(k, defaults[k]);

  if (sceneCount <= 1 || typeof show.tap !== 'function') {
    return { show, totalTicks: 360, sceneCount };
  }

  for (let i = 0; i < sceneCount - 1; i++) {
    const targetIdx = i + 1;
    const cfg = opts.resolveTransitionForScene?.(targetIdx) ?? transitionConfig;
    const byEntity = compileBookEntityTransitions(book, compiled, i, targetIdx);
    const named = opts.resolveNamedManner?.(targetIdx) ?? {};
    const manner = {
      ...buildParticleTransitionManner(cfg, STORYBOARD_TRANSITION_SECS),
      ...named,
      ...(byEntity ? { byEntity } : {}),
    };
    const tapTick = i * STORYBOARD_SEGMENT_TICKS + STORYBOARD_HOLD_TICKS;
    show.tap(targetIdx, tapTick, manner);
  }

  return {
    show,
    totalTicks: (sceneCount - 1) * STORYBOARD_SEGMENT_TICKS,
    sceneCount,
  };
}

export function storyboardTickForProgress(progress: number, totalTicks: number): number {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(progress) ? progress : 0));
  return Math.round(clamped * Math.max(1, totalTicks));
}

// Pure look composition, native transition resolution, and variant/inspector builders
// extracted cleanly from `mainHost.ts`.

import { PLAIN, type ShowHandle } from '@dotwork/particle-shapes';
import {
  DEFAULT_STYLE_KNOBS,
  type BookDocument,
  type BookHold,
  type RenderStyle,
  type VariantComboItem,
} from './protocol.ts';
import {
  buildParticleTransitionManner,
  getParticleTransitionStroke,
  type ParticleTransitionConfig,
} from './inspector.ts';
import {
  applyStyleDelta,
  canonicalComboKey,
  cloneJson,
  countStyleDeltaKeys,
  type ParticleSavedVariant,
  type ParticleSurfaceSlot,
  type StyleDelta,
} from './hostHelpers.ts';

export const NATIVE_WIND_MODES = new Set(['starry', 'vortices', 'tide', 'trade', 'gather', 'still']);
export const NATIVE_RIVER_MODES = new Set(['wind', 'swirl', 'loops']);

export interface NativeTransitionArgs {
  mode: string;
  strength: number;
  fade: number;
  seed: number;
  durationSecs?: number;
}

/** Maps a Studio `ParticleTransitionConfig` to native Rust `setTransition(...)` args, or `null` if JS-only. */
export function resolveNativeTransitionArgs(cfg: ParticleTransitionConfig): NativeTransitionArgs | null {
  const vals = cfg.values ?? {};
  const rawDuration = Number(vals.duration);
  const durationSecs = Number.isFinite(rawDuration) && rawDuration > 0 ? rawDuration : undefined;
  const rawSeed = Number(vals.seed ?? 1);
  const seed = Number.isFinite(rawSeed) ? Math.max(0, Math.round(rawSeed)) : 1;
  if (cfg.kind === 'wind') {
    const windMode = String(vals.windMode ?? 'starry');
    if (!NATIVE_WIND_MODES.has(windMode)) return null;
    const rawStrength = Number(vals.wind ?? vals.strength ?? 1.0);
    return {
      mode: windMode,
      strength: Number.isFinite(rawStrength) ? rawStrength : 1.0,
      fade: 0.0,
      seed,
      durationSecs,
    };
  }
  if (cfg.kind === 'river') {
    const river = String(vals.river ?? 'wind');
    if (!NATIVE_RIVER_MODES.has(river)) return null;
    return { mode: river, strength: 1.0, fade: 0.0, seed, durationSecs };
  }
  if (cfg.kind === 'whirl') {
    const rawStrength = Number(vals.strength ?? 1.0);
    return {
      mode: 'swirl',
      strength: Number.isFinite(rawStrength) ? rawStrength : 1.0,
      fade: 0.0,
      seed,
      durationSecs,
    };
  }
  if (cfg.kind === 'morph') {
    return { mode: 'original', strength: 0.0, fade: 0.0, seed: 0, durationSecs };
  }
  return null;
}

export function sceneKeyForBook(idx: number, sourceBook: BookDocument | null): string {
  const raw = sourceBook?.scenes?.[idx] as { id?: string } | undefined;
  return typeof raw?.id === 'string' && raw.id ? raw.id : String(idx);
}

export function sceneHasEntity(holds: Record<string, BookHold> | undefined, targetId: string): boolean {
  if (!holds || typeof holds !== 'object') return false;
  if (targetId in holds) return true;
  for (const hold of Object.values(holds)) {
    if (hold?.children && sceneHasEntity(hold.children, targetId)) return true;
  }
  return false;
}

export function applyShowDefaultsToSlot(targetShow: ShowHandle, cfg: ParticleTransitionConfig): void {
  const defaults: Record<string, unknown> = {
    ...PLAIN,
    ...buildParticleTransitionManner(cfg),
    stroke: getParticleTransitionStroke(cfg),
  };
  for (const k of Object.keys(defaults)) targetShow.set(k, defaults[k]);
}

export function composeStyleForSlot(
  canonicalStyle: RenderStyle,
  savedVariants: readonly ParticleSavedVariant[],
  comboOverrides: Record<string, StyleDelta>,
  slot: Pick<ParticleSurfaceSlot, 'activeVariantIds'>,
): RenderStyle {
  let composed = cloneJson(canonicalStyle);
  const activeSet = new Set(slot.activeVariantIds);
  for (const sv of savedVariants) {
    if (activeSet.has(sv.id)) {
      composed = applyStyleDelta(composed, sv.delta);
    }
  }
  const matchingCombos = Object.entries(comboOverrides)
    .map(([key, delta]) => ({ key, ids: key.split('+').filter(Boolean), delta }))
    .filter((entry) => entry.ids.length >= 2 && entry.ids.every((id) => activeSet.has(id)))
    .sort((a, b) => a.ids.length - b.ids.length || a.key.localeCompare(b.key));
  for (const combo of matchingCombos) {
    composed = applyStyleDelta(composed, combo.delta);
  }
  return composed;
}

export function buildVariantCombosForSlot(
  savedVariants: readonly ParticleSavedVariant[],
  comboOverrides: Record<string, StyleDelta>,
  slot: Pick<ParticleSurfaceSlot, 'activeVariantIds'>,
): VariantComboItem[] {
  const labelById = new Map(savedVariants.map((sv) => [sv.id, sv.label]));
  const activeComboKey =
    slot.activeVariantIds.length >= 2 ? canonicalComboKey(slot.activeVariantIds) : '';
  const out: VariantComboItem[] = [];
  for (const [id, delta] of Object.entries(comboOverrides)) {
    const ids = id.split('+').filter((vid) => labelById.has(vid));
    const overrideCount = countStyleDeltaKeys(delta);
    if (ids.length < 2 || overrideCount === 0) continue;
    out.push({
      id,
      variantIds: ids,
      label: ids.map((vid) => labelById.get(vid) ?? vid).join(' + '),
      overrideCount,
      active: activeComboKey === id,
    });
  }
  return out;
}

export function composeEffectiveBookLook(
  book: BookDocument | null,
  hostLookOverrides: Record<string, unknown> | null,
  cueLookOverrides: Record<string, unknown> | null,
  driverLookOverrides: Record<string, number>,
): unknown {
  const rawBookLook = (book as { look?: unknown } | null)?.look;
  const baseObj =
    rawBookLook && typeof rawBookLook === 'object'
      ? { ...(rawBookLook as Record<string, unknown>) }
      : typeof rawBookLook === 'string'
        ? { preset: rawBookLook }
        : {};
  const hasExtra =
    Boolean(hostLookOverrides && Object.keys(hostLookOverrides).length > 0) ||
    Boolean(cueLookOverrides && Object.keys(cueLookOverrides).length > 0) ||
    Object.keys(driverLookOverrides).length > 0;
  if (!hasExtra) return rawBookLook;
  return {
    ...baseObj,
    ...(hostLookOverrides ?? {}),
    ...(cueLookOverrides ?? {}),
    ...driverLookOverrides,
  };
}

export function composeNativeLookForSlot(params: {
  book: BookDocument | null;
  slot?: ParticleSurfaceSlot | null;
  isActiveSlot: boolean;
  hostLookOverrides: Record<string, unknown> | null;
  cueLookOverrides: Record<string, unknown> | null;
  driverLookOverrides: Record<string, number>;
  hasPreviewStyleControls: boolean;
  ephemeralPreviewBaseline: RenderStyle | null;
}): Record<string, unknown> | null {
  const {
    book,
    slot,
    isActiveSlot,
    hostLookOverrides,
    cueLookOverrides,
    driverLookOverrides,
    hasPreviewStyleControls,
    ephemeralPreviewBaseline,
  } = params;
  const out: Record<string, unknown> = {};
  if (hostLookOverrides) Object.assign(out, hostLookOverrides);
  if (cueLookOverrides) Object.assign(out, cueLookOverrides);
  for (const [k, v] of Object.entries(driverLookOverrides)) out[k] = v;
  const rawBookLook = (book as { look?: Record<string, unknown> } | null)?.look;
  // When transactional `previewStyleControls` are active on the active native slot, its
  // `previewControl` overlay owns those entries; base look stays anchored to the durable baseline.
  const effectiveSlotStyle =
    isActiveSlot && hasPreviewStyleControls && ephemeralPreviewBaseline
      ? ephemeralPreviewBaseline
      : slot?.style;
  if (effectiveSlotStyle) {
    if (effectiveSlotStyle.overrides) {
      Object.assign(out, effectiveSlotStyle.overrides);
    }
    if (
      typeof effectiveSlotStyle.knobs?.vivid === 'number' &&
      Number.isFinite(effectiveSlotStyle.knobs.vivid) &&
      Math.abs(effectiveSlotStyle.knobs.vivid - DEFAULT_STYLE_KNOBS.vivid) > 1e-4
    ) {
      const authoredVivid =
        typeof out.vivid === 'number'
          ? out.vivid
          : typeof rawBookLook?.vivid === 'number'
            ? rawBookLook.vivid
            : 1.0;
      out.vivid = authoredVivid * effectiveSlotStyle.knobs.vivid;
    }
    if (
      typeof effectiveSlotStyle.knobs?.fat === 'number' &&
      Number.isFinite(effectiveSlotStyle.knobs.fat) &&
      Math.abs(effectiveSlotStyle.knobs.fat - DEFAULT_STYLE_KNOBS.fat) > 1e-4
    ) {
      const authoredWide =
        typeof out.wideBy === 'number'
          ? out.wideBy
          : typeof rawBookLook?.wideBy === 'number'
            ? rawBookLook.wideBy
            : 1.0;
      out.wideBy = authoredWide * effectiveSlotStyle.knobs.fat;
    }
  }
  return Object.keys(out).length > 0 ? out : null;
}

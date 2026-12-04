// Pure style resolution mapping RenderStyle (look + knobs) onto @dotwork/particle-shapes STYLES.

import { STYLES } from '@dotwork/particle-shapes';
import type { RenderStyle } from './protocol.ts';

export function resolveRenderStyle(style: RenderStyle): Record<string, unknown> {
  const k = style.knobs;
  const look = style.look || 'brushed';
  const base: Record<string, unknown> =
    look === 'brushed'
      ? { ...(STYLES.painted ?? {}), ...(STYLES.brushed ?? {}) }
      : (STYLES as Record<string, Record<string, unknown>>)[look]
        ? { ...(STYLES as Record<string, Record<string, unknown>>)[look] }
        : { ...(STYLES.painted ?? {}), ...(STYLES.brushed ?? {}) };

  const out: Record<string, unknown> = { ...base };
  if (typeof k.fat === 'number' && Number.isFinite(k.fat)) {
    out.fat = Number(base.fat ?? 1.5) * k.fat;
  }
  if (typeof k.vivid === 'number' && Number.isFinite(k.vivid)) {
    out.vivid = Number(base.vivid ?? 1.0) * k.vivid;
  }
  if (style.overrides) {
    Object.assign(out, style.overrides);
  }
  return out;
}

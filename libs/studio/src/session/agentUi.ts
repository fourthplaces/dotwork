import type { DesignerAgentStep, VariationProposal } from './types.ts';

export interface AgentStepBadge {
  step: number;
  action: string;
  label: string;
  detail?: string;
  ok: boolean;
}

const ACTION_LABELS: Record<string, string> = {
  pc_outline: 'Inspected AST',
  pc_mutate: 'Edited Paperclip AST',
  read_code: 'Read code',
  write_code: 'Updated code',
  paint_asset: 'Painted illustration',
  simulate_input: 'Simulated live input',
  watch_motion: 'Watched motion',
  propose_variations: 'Staged variations',
  set_patch: 'Adjusted dials',
};

export function formatAgentStepBadge(step: DesignerAgentStep): AgentStepBadge {
  const baseLabel = ACTION_LABELS[step.action] ?? step.action.replace(/_/g, ' ');
  const res =
    step.result && typeof step.result === 'object'
      ? (step.result as Record<string, unknown>)
      : null;

  let detail = step.thought?.trim() || undefined;
  if (!step.ok && res && typeof res.error === 'string') {
    detail = res.error;
  } else if (step.action === 'paint_asset' && res && typeof res.componentName === 'string') {
    const dots = typeof res.dotCount === 'number' ? ` · ${res.dotCount} dots` : '';
    detail = `${res.componentName}${dots}`;
  } else if (step.action === 'write_code' && res && typeof res.path === 'string') {
    detail = res.path;
  } else if (step.action === 'simulate_input' && res && typeof res.frameCount === 'number') {
    detail = `${res.frameCount} frame${res.frameCount === 1 ? '' : 's'} captured`;
  } else if (step.action === 'watch_motion' && res && typeof res.frameCount === 'number') {
    detail = `${res.frameCount} frame${res.frameCount === 1 ? '' : 's'} captured`;
  }

  return {
    step: step.step,
    action: step.action,
    label: baseLabel,
    detail,
    ok: step.ok,
  };
}

export function summarizeVariationChanges(proposal: VariationProposal): string[] {
  const badges: string[] = [];
  const pcCount = Array.isArray(proposal.pcOps) ? proposal.pcOps.length : 0;
  if (pcCount > 0) {
    badges.push(`${pcCount} AST edit${pcCount === 1 ? '' : 's'}`);
  }
  const codePaths = proposal.codeWrites ? Object.keys(proposal.codeWrites) : [];
  for (const p of codePaths.slice(0, 2)) {
    const base = p.split('/').pop() ?? p;
    badges.push(base);
  }
  if (codePaths.length > 2) {
    badges.push(`+${codePaths.length - 2} files`);
  }
  const paramCount = proposal.patch?.setParams ? Object.keys(proposal.patch.setParams).length : 0;
  const roleCount = proposal.patch?.setRoles ? Object.keys(proposal.patch.setRoles).length : 0;
  const dialCount = paramCount + roleCount;
  if (dialCount > 0) {
    badges.push(`${dialCount} dial${dialCount === 1 ? '' : 's'}`);
  }
  if (proposal.patch?.setScene) {
    badges.push(`scene:${proposal.patch.setScene}`);
  }
  if (proposal.patch?.fireCue) {
    badges.push(`cue:${proposal.patch.fireCue}`);
  }
  return badges;
}

const clamp01 = (v: number): number => Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0));
const round3 = (v: number): number => Math.round(v * 1000) / 1000;

/**
 * Resample & lightly smooth a drawn normalized canvas gesture path `[0..1, 0..1]`
 * into at most `maxPoints` evenly spaced waypoints suitable for `focus.gesturePath`.
 */
export function simplifyGesturePath(
  points: ReadonlyArray<readonly [number, number]>,
  maxPoints = 24,
): Array<[number, number]> {
  if (points.length === 0) return [];
  const clean: Array<[number, number]> = [];
  for (const pt of points) {
    const x = clamp01(pt[0]);
    const y = clamp01(pt[1]);
    const prev = clean[clean.length - 1];
    if (!prev || Math.hypot(x - prev[0], y - prev[1]) >= 0.004) {
      clean.push([x, y]);
    }
  }
  if (clean.length <= 1) {
    return clean.map(([x, y]) => [round3(x), round3(y)]);
  }

  const limit = Math.max(2, Math.floor(maxPoints));
  let sampled: Array<[number, number]>;
  if (clean.length <= limit) {
    sampled = clean;
  } else {
    // Arc-length uniform resampling preserving endpoints exactly.
    const cum: number[] = [0];
    for (let i = 1; i < clean.length; i += 1) {
      const a = clean[i - 1]!;
      const b = clean[i]!;
      cum.push(cum[i - 1]! + Math.hypot(b[0] - a[0], b[1] - a[1]));
    }
    const totalLen = cum[cum.length - 1] ?? 0;
    if (totalLen <= 1e-6) {
      return [[round3(clean[0]![0]), round3(clean[0]![1])]];
    }
    sampled = [clean[0]!];
    for (let k = 1; k < limit - 1; k += 1) {
      const target = (totalLen * k) / (limit - 1);
      let idx = 1;
      while (idx < cum.length - 1 && cum[idx]! < target) idx += 1;
      const prevLen = cum[idx - 1]!;
      const segLen = Math.max(1e-6, cum[idx]! - prevLen);
      const t = (target - prevLen) / segLen;
      const p0 = clean[idx - 1]!;
      const p1 = clean[idx]!;
      sampled.push([p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t]);
    }
    sampled.push(clean[clean.length - 1]!);
  }

  // One light Chaikin-style interior smoothing pass to remove hand jitter.
  if (sampled.length >= 3) {
    const smoothed: Array<[number, number]> = [sampled[0]!];
    for (let i = 1; i < sampled.length - 1; i += 1) {
      const prev = sampled[i - 1]!;
      const cur = sampled[i]!;
      const next = sampled[i + 1]!;
      smoothed.push([
        prev[0] * 0.2 + cur[0] * 0.6 + next[0] * 0.2,
        prev[1] * 0.2 + cur[1] * 0.6 + next[1] * 0.2,
      ]);
    }
    smoothed.push(sampled[sampled.length - 1]!);
    sampled = smoothed;
  }

  return sampled.map(([x, y]) => [round3(x), round3(y)]);
}

/** Build a smooth quadratic SVG path `d` string in pixel coordinates from a normalized path. */
export function gesturePathToSvgD(
  points: ReadonlyArray<readonly [number, number]>,
  width: number,
  height: number,
): string {
  if (points.length === 0 || width <= 0 || height <= 0) return '';
  const px = (pt: readonly [number, number]) => `${(pt[0] * width).toFixed(1)} ${(pt[1] * height).toFixed(1)}`;
  if (points.length === 1) {
    return `M ${px(points[0]!)}`;
  }
  const parts = [`M ${px(points[0]!)}`];
  for (let i = 1; i < points.length - 1; i += 1) {
    const cur = points[i]!;
    const next = points[i + 1]!;
    const mx = ((cur[0] + next[0]) * 0.5 * width).toFixed(1);
    const my = ((cur[1] + next[1]) * 0.5 * height).toFixed(1);
    parts.push(`Q ${px(cur)} ${mx} ${my}`);
  }
  parts.push(`L ${px(points[points.length - 1]!)}`);
  return parts.join(' ');
}

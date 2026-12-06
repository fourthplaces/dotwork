// Typed machine hooks for Dotwork containers ONLY (enforced by scripts/check-walls.mjs).

import { useDispatch, useSelector } from '@fourthplaces/machine/react';
import type { DotworkState } from './state.ts';
import type { DotworkEvent } from './events.ts';

export function useDotwork<T>(
  select: (state: DotworkState) => T,
  same?: (a: T, b: T) => boolean,
): T {
  return useSelector<DotworkState, T>(select, same);
}

export function useSend() {
  return useDispatch<DotworkEvent>();
}

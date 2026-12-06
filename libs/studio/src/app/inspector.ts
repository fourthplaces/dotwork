// Engine-agnostic inspector adapter registry.
// Rendering-engine plugins register their optional document inspector adapter here at startup,
// keeping Studio selectors and UI 100% free of concrete rendering-engine imports.

import type { InspectorAdapter } from '@dotwork/stage-protocol';

const adaptersByTarget = new Map<string, InspectorAdapter<unknown>>();
let defaultAdapter: InspectorAdapter<unknown> | null = null;

export function registerInspectorAdapter<T = unknown>(
  targetId: string,
  adapter: InspectorAdapter<T>,
  options?: { isDefault?: boolean },
): void {
  const erased = adapter as InspectorAdapter<unknown>;
  adaptersByTarget.set(targetId, erased);
  if (options?.isDefault || !defaultAdapter) {
    defaultAdapter = erased;
  }
}

export function getInspectorAdapter(targetId?: string | null): InspectorAdapter<unknown> | null {
  if (targetId && adaptersByTarget.has(targetId)) {
    return adaptersByTarget.get(targetId) ?? null;
  }
  return defaultAdapter;
}

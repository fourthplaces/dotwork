// Engine-agnostic inspector & plugin metadata registry.
// Rendering-engine plugins register their optional document inspector adapter and Paperclip style
// schema here at startup, keeping Studio selectors, reducers, and UI 100% free of concrete
// rendering-engine imports or hardcoded prefix checks.

import type {
  EngineCapabilities,
  EnginePcStyleSchema,
  InspectorAdapter,
  RenderEnginePlugin,
} from '@dotwork/stage-protocol';

const adaptersByTarget = new Map<string, InspectorAdapter<unknown>>();
const styleSchemasByTarget = new Map<string, EnginePcStyleSchema>();
const capabilitiesByTarget = new Map<string, EngineCapabilities>();
let defaultAdapter: InspectorAdapter<unknown> | null = null;
let registryVersion = 0;

/** Monotonic version incremented whenever an engine adapter, schema, or capability is registered. */
export function getInspectorRegistryVersion(): number {
  return registryVersion;
}

export function registerInspectorAdapter<T = unknown, S = unknown>(
  targetId: string,
  adapter: InspectorAdapter<T, S>,
  options?: { isDefault?: boolean },
): void {
  const erased = adapter as InspectorAdapter<unknown, unknown>;
  adaptersByTarget.set(targetId, erased);
  if (options?.isDefault || !defaultAdapter) {
    defaultAdapter = erased;
  }
  registryVersion += 1;
}

/** Register an engine plugin's optional inspector adapter and Paperclip style schema. */
export function registerEnginePluginMeta(
  plugin: RenderEnginePlugin,
  options?: { isDefaultAdapter?: boolean },
): void {
  if (plugin.inspectorAdapter) {
    registerInspectorAdapter(plugin.targetId, plugin.inspectorAdapter, {
      isDefault: options?.isDefaultAdapter,
    });
  }
  if (plugin.pcStyleSchema) {
    styleSchemasByTarget.set(plugin.targetId, plugin.pcStyleSchema);
  }
  capabilitiesByTarget.set(plugin.targetId, plugin.capabilities);
  registryVersion += 1;
}

export function getEngineCapabilities(targetId?: string | null): EngineCapabilities | null {
  if (targetId && capabilitiesByTarget.has(targetId)) {
    return capabilitiesByTarget.get(targetId) ?? null;
  }
  return null;
}

export function registerPcStyleSchema(targetId: string, schema: EnginePcStyleSchema): void {
  styleSchemasByTarget.set(targetId, schema);
  registryVersion += 1;
}

export function getInspectorAdapter(targetId?: string | null): InspectorAdapter<unknown> | null {
  if (targetId && adaptersByTarget.has(targetId)) {
    return adaptersByTarget.get(targetId) ?? null;
  }
  return defaultAdapter;
}

export function getPcStyleSchema(targetId?: string | null): EnginePcStyleSchema | null {
  if (targetId && styleSchemasByTarget.has(targetId)) {
    return styleSchemasByTarget.get(targetId) ?? null;
  }
  return null;
}

/** Locate whichever registered engine style schema owns `controlId` (checking `targetId` first). */
export function findStyleSchemaForControl(
  controlId: string,
  targetId?: string | null,
): EnginePcStyleSchema | null {
  if (targetId) {
    const preferred = styleSchemasByTarget.get(targetId);
    if (preferred?.ownsControl(controlId)) return preferred;
  }
  for (const schema of styleSchemasByTarget.values()) {
    if (schema.ownsControl(controlId)) return schema;
  }
  return null;
}

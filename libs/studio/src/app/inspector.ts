// Engine-agnostic inspector & plugin metadata registry.
// Rendering-engine plugins register their optional document inspector adapter, Paperclip style
// schema, and document root tag metadata here at startup, keeping Studio selectors, reducers,
// and UI 100% free of concrete rendering-engine imports or hardcoded tag/prefix checks.

import type {
  EnginePcStyleSchema,
  InspectorAdapter,
  RenderEnginePlugin,
} from '@dotwork/stage-protocol';

const adaptersByTarget = new Map<string, InspectorAdapter<unknown>>();
const styleSchemasByTarget = new Map<string, EnginePcStyleSchema>();
const documentRootTags = new Set<string>();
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

/** Register an engine plugin's optional inspector adapter, Paperclip style schema, and document root tag. */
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
  if (plugin.capabilities.documentRootTag) {
    documentRootTags.add(plugin.capabilities.documentRootTag);
  }
}

export function registerPcStyleSchema(targetId: string, schema: EnginePcStyleSchema): void {
  styleSchemasByTarget.set(targetId, schema);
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

/** Check whether `tag` is registered as a document-level wrapper tag by any registered engine. */
export function isRegisteredDocumentRootTag(tag?: string | null): boolean {
  return Boolean(tag && documentRootTags.has(tag));
}

export function getDocumentRootTags(): ReadonlySet<string> {
  return documentRootTags;
}

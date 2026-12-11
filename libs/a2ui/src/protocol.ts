/**
 * Spec-accurate A2UI v1.0 wire protocol subset types & JSONL stream parser.
 *
 * Covers the core v1.0 surface lifecycle:
 * - `createSurface`
 * - `updateComponents`
 * - `updateDataModel`
 * - `deleteSurface`
 * - `userAction`
 *
 * Strictly host-agnostic: knows nothing about concrete design systems, Paperclip ASTs,
 * or 60fps GPU/Metal surface streams (which stay on Dotwork's native protocols).
 */

export const A2UI_PROTOCOL_VERSION = '1.0' as const;

export interface A2uiPathBinding {
  path: string;
}

export interface A2uiCallBinding {
  call: string;
  args?: Record<string, unknown>;
}

export type DynamicValue<T> = T | A2uiPathBinding | A2uiCallBinding;
export type DynamicString = DynamicValue<string>;
export type DynamicNumber = DynamicValue<number>;
export type DynamicBoolean = DynamicValue<boolean>;

export interface A2uiChildListTemplate {
  path: string;
  componentId: string;
}

export type ChildListValue = string[] | A2uiChildListTemplate;

export interface A2uiComponentNode {
  id: string;
  component: string;
  props?: Record<string, unknown>;
  /** Optional explicit child IDs or template binding (in addition to named slot props). */
  children?: ChildListValue;
  /** Optional semantic text summary used by plain-text fallback renderers. */
  fallbackText?: string;
}

export interface CreateSurfaceMessage {
  type: 'createSurface';
  surfaceId: string;
  catalogId: string;
  rootId?: string;
  dataModel?: Record<string, unknown>;
}

export interface UpdateComponentsMessage {
  type: 'updateComponents';
  surfaceId: string;
  rootId?: string;
  components: A2uiComponentNode[];
}

export interface UpdateDataModelMessage {
  type: 'updateDataModel';
  surfaceId: string;
  /** RFC 6901 JSON Pointer (`"/"` or `""` replaces root object). */
  path: string;
  value?: unknown;
  delete?: boolean;
}

export interface DeleteSurfaceMessage {
  type: 'deleteSurface';
  surfaceId: string;
}

export type A2uiServerMessage =
  | CreateSurfaceMessage
  | UpdateComponentsMessage
  | UpdateDataModelMessage
  | DeleteSurfaceMessage;

export interface UserActionEvent {
  type: 'userAction';
  surfaceId: string;
  componentId: string;
  action: string;
  payload?: Record<string, unknown>;
  timestampMs: number;
}

export type A2uiFunctionCaller = 'model' | 'user' | 'host';

export interface A2uiFunctionSpec {
  description: string;
  parameters: Record<string, unknown>;
  allowedCallers: A2uiFunctionCaller[];
  requiresUserActivation: boolean;
}

export interface A2uiCatalogComponentMeta {
  description: string;
  contract?: string;
  sourceFile?: string;
  targets?: string[];
  props: Record<string, unknown>;
  variants?: Record<string, unknown>;
  slots?: string[];
  allowedParents?: string[];
  allowedChildren?: string[];
  promptGuidance?: string;
}

export interface A2uiCatalogManifest {
  $schema: string;
  protocolVersion: '1.0';
  catalogId: string;
  title: string;
  description: string;
  instructions: string;
  $defs?: Record<string, unknown>;
  components: Record<string, A2uiCatalogComponentMeta>;
  functions: Record<string, A2uiFunctionSpec>;
}

export function isPathBinding(value: unknown): value is A2uiPathBinding {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    typeof (value as { path?: unknown }).path === 'string' &&
    Object.keys(value).length === 1
  );
}

export function isCallBinding(value: unknown): value is A2uiCallBinding {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    typeof (value as { call?: unknown }).call === 'string'
  );
}

export function isChildListTemplate(value: unknown): value is A2uiChildListTemplate {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    typeof (value as { path?: unknown }).path === 'string' &&
    typeof (value as { componentId?: unknown }).componentId === 'string'
  );
}

/**
 * Parses a single A2UI v1.0 JSON line into a validated server message.
 * Supports both flat `{ type: "createSurface", ... }` and envelope `{ createSurface: { ... } }` forms.
 */
export function parseA2uiLine(line: string): A2uiServerMessage | null {
  const trimmed = line.trim();
  if (!trimmed || trimmed.startsWith('//')) return null;
  const raw = JSON.parse(trimmed) as Record<string, unknown>;
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('A2UI message must be a JSON object.');
  }
  if (typeof raw.type === 'string') {
    if (
      raw.type === 'createSurface' ||
      raw.type === 'updateComponents' ||
      raw.type === 'updateDataModel' ||
      raw.type === 'deleteSurface'
    ) {
      return raw as unknown as A2uiServerMessage;
    }
    throw new Error(`Unsupported A2UI message type "${raw.type}".`);
  }
  for (const key of [
    'createSurface',
    'updateComponents',
    'updateDataModel',
    'deleteSurface',
  ] as const) {
    if (raw[key] && typeof raw[key] === 'object' && !Array.isArray(raw[key])) {
      return {
        type: key,
        ...(raw[key] as Record<string, unknown>),
      } as unknown as A2uiServerMessage;
    }
  }
  throw new Error('Unrecognized A2UI v1.0 message envelope.');
}

/** Parses an A2UI v1.0 JSONL payload into an ordered sequence of server messages. */
export function parseA2uiJsonl(jsonl: string): A2uiServerMessage[] {
  const messages: A2uiServerMessage[] = [];
  for (const line of jsonl.split(/\r?\n/)) {
    const parsed = parseA2uiLine(line);
    if (parsed) messages.push(parsed);
  }
  return messages;
}

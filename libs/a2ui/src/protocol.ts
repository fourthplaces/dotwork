/**
 * Spec-accurate A2UI v1.0 wire protocol subset types & strict JSONL stream parser.
 *
 * Covers the core v1.0 surface lifecycle:
 * - `createSurface`
 * - `updateComponents`
 * - `updateDataModel`
 * - `deleteSurface`
 * - `userAction`
 *
 * Strictly host-agnostic and React-free: knows nothing about concrete design systems,
 * Paperclip ASTs, or 60fps GPU/Metal surface streams (which stay on Dotwork's native protocols).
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
export type DynamicInteger = DynamicValue<number>;
export type DynamicBoolean = DynamicValue<boolean>;

export type ChildValue = string;

export interface A2uiChildListTemplate {
  path: string;
  componentId: string;
}

export type ChildListValue = string | string[] | A2uiChildListTemplate;

export interface A2uiComponentNode {
  id: string;
  component: string;
  props?: Record<string, unknown>;
  /** Optional explicit child ID, child ID list, or template binding (in addition to named slot props). */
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
  /** Unique rendered instance key (distinguishes repeated items inside a `ChildList` template). */
  instanceKey?: string;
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

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Matches `{ path: string }` strictly (additionalProperties: false). */
export function isPathBinding(value: unknown): value is A2uiPathBinding {
  if (!isPlainObject(value)) return false;
  const keys = Object.keys(value);
  return keys.length === 1 && keys[0] === 'path' && typeof value.path === 'string';
}

/** Matches `{ call: string, args?: object }` strictly (additionalProperties: false). */
export function isCallBinding(value: unknown): value is A2uiCallBinding {
  if (!isPlainObject(value)) return false;
  const keys = Object.keys(value);
  if (keys.length < 1 || keys.length > 2) return false;
  if (typeof value.call !== 'string') return false;
  for (const k of keys) {
    if (k !== 'call' && k !== 'args') return false;
  }
  if ('args' in value && value.args !== undefined && !isPlainObject(value.args)) {
    return false;
  }
  return true;
}

/** Matches `{ path: string, componentId: string }` strictly (additionalProperties: false). */
export function isChildListTemplate(value: unknown): value is A2uiChildListTemplate {
  if (!isPlainObject(value)) return false;
  const keys = Object.keys(value);
  return (
    keys.length === 2 &&
    Object.prototype.hasOwnProperty.call(value, 'path') &&
    Object.prototype.hasOwnProperty.call(value, 'componentId') &&
    typeof value.path === 'string' &&
    typeof value.componentId === 'string'
  );
}

function isValidComponentNode(node: unknown): node is A2uiComponentNode {
  if (!isPlainObject(node)) return false;
  if (typeof node.id !== 'string' || node.id.length === 0) return false;
  if (typeof node.component !== 'string' || node.component.length === 0) return false;
  if (node.props !== undefined && !isPlainObject(node.props)) return false;
  if (node.fallbackText !== undefined && typeof node.fallbackText !== 'string') return false;
  if (node.children !== undefined) {
    const c = node.children;
    const validChildren =
      typeof c === 'string' ||
      (Array.isArray(c) && c.every((id) => typeof id === 'string')) ||
      isChildListTemplate(c);
    if (!validChildren) return false;
  }
  return true;
}

const SERVER_MSG_TYPES = [
  'createSurface',
  'updateComponents',
  'updateDataModel',
  'deleteSurface',
] as const;

type ServerMsgType = (typeof SERVER_MSG_TYPES)[number];

function validateServerMessage(type: ServerMsgType, body: Record<string, unknown>): A2uiServerMessage {
  const surfaceId = body.surfaceId;
  if (typeof surfaceId !== 'string' || surfaceId.length === 0) {
    throw new Error(`A2UI "${type}" requires a non-empty string "surfaceId".`);
  }
  switch (type) {
    case 'createSurface': {
      if (typeof body.catalogId !== 'string' || body.catalogId.length === 0) {
        throw new Error('A2UI "createSurface" requires a non-empty string "catalogId".');
      }
      if (body.rootId !== undefined && (typeof body.rootId !== 'string' || body.rootId.length === 0)) {
        throw new Error('A2UI "createSurface" "rootId" must be a non-empty string.');
      }
      if (body.dataModel !== undefined && !isPlainObject(body.dataModel)) {
        throw new Error('A2UI "createSurface" "dataModel" must be a JSON object.');
      }
      return {
        type: 'createSurface',
        surfaceId,
        catalogId: body.catalogId,
        rootId: body.rootId,
        dataModel: body.dataModel as Record<string, unknown> | undefined,
      };
    }
    case 'updateComponents': {
      if (body.rootId !== undefined && (typeof body.rootId !== 'string' || body.rootId.length === 0)) {
        throw new Error('A2UI "updateComponents" "rootId" must be a non-empty string.');
      }
      if (!Array.isArray(body.components) || !body.components.every(isValidComponentNode)) {
        throw new Error(
          'A2UI "updateComponents" requires a "components" array of valid { id, component } nodes.',
        );
      }
      return {
        type: 'updateComponents',
        surfaceId,
        rootId: body.rootId,
        components: body.components,
      };
    }
    case 'updateDataModel': {
      if (typeof body.path !== 'string') {
        throw new Error('A2UI "updateDataModel" requires a string RFC 6901 "path".');
      }
      if (body.delete !== undefined && typeof body.delete !== 'boolean') {
        throw new Error('A2UI "updateDataModel" "delete" must be a boolean.');
      }
      return {
        type: 'updateDataModel',
        surfaceId,
        path: body.path,
        value: body.value,
        delete: body.delete,
      };
    }
    case 'deleteSurface':
      return {
        type: 'deleteSurface',
        surfaceId,
      };
  }
}

/**
 * Parses a single A2UI v1.0 JSON line into a strictly validated server message.
 * Supports both flat `{ type: "createSurface", ... }` and single-key envelope `{ createSurface: { ... } }` forms.
 */
export function parseA2uiLine(line: string): A2uiServerMessage | null {
  const trimmed = line.trim();
  if (!trimmed || trimmed.startsWith('//')) return null;
  const raw: unknown = JSON.parse(trimmed);
  if (!isPlainObject(raw)) {
    throw new Error('A2UI message must be a JSON object.');
  }
  if (typeof raw.type === 'string') {
    if ((SERVER_MSG_TYPES as readonly string[]).includes(raw.type)) {
      return validateServerMessage(raw.type as ServerMsgType, raw);
    }
    throw new Error(`Unsupported A2UI message type "${raw.type}".`);
  }
  const keys = Object.keys(raw);
  if (keys.length === 1) {
    const key = keys[0]!;
    if ((SERVER_MSG_TYPES as readonly string[]).includes(key)) {
      const inner = raw[key];
      if (!isPlainObject(inner)) {
        throw new Error(`A2UI "${key}" envelope payload must be a JSON object.`);
      }
      // `type` is locked to the envelope key and can never be overwritten by `inner.type`.
      return validateServerMessage(key as ServerMsgType, inner);
    }
  }
  throw new Error('Unrecognized A2UI v1.0 message envelope.');
}

/** Parses an A2UI v1.0 JSONL payload into an ordered sequence of validated server messages. */
export function parseA2uiJsonl(jsonl: string): A2uiServerMessage[] {
  const messages: A2uiServerMessage[] = [];
  for (const line of jsonl.split(/\r?\n/)) {
    const parsed = parseA2uiLine(line);
    if (parsed) messages.push(parsed);
  }
  return messages;
}

/**
 * Minimal React A2UI v1.0 surface renderer + curated catalog adapter builder.
 *
 * Enforces T66's Layer 2 / Layer 3 boundary:
 * - Only own-property components registered in the curated allowlist render natively
 *   (immune to prototype-chain names like `"constructor"` / `"toString"` / `"valueOf"`).
 * - Enforces `allowedParents` and `allowedChildren` (including empty `[]` for strict leaf nodes).
 * - Strips hidden LLM props BEFORE both component rendering AND plain-text fallback.
 * - Host-injected props ALWAYS override any LLM-supplied keys.
 * - Verifies `surface.catalogId === catalog.catalogId` and subscribes per-surface.
 */

import React, { useCallback, useSyncExternalStore } from 'react';

import type { A2uiFunctionSpec, UserActionEvent } from './protocol.ts';
import {
  type A2uiStore,
  type ResolvedA2uiNode,
  isForbiddenObjectKey,
  renderNodePlainText,
} from './store.ts';

export const h = React.createElement;

function hasOwn(obj: object | undefined, key: string): boolean {
  return (
    obj !== undefined &&
    !isForbiddenObjectKey(key) &&
    Object.prototype.hasOwnProperty.call(obj, key)
  );
}

function defineSafeProp(obj: Record<string, unknown>, key: string, value: unknown): void {
  if (isForbiddenObjectKey(key)) return;
  Object.defineProperty(obj, key, {
    value,
    enumerable: true,
    writable: true,
    configurable: true,
  });
}

export interface A2uiComponentRenderProps<THostContext = Record<string, unknown>> {
  id: string;
  /** Unique rendered instance key (distinguishes repeated items inside a `ChildList` template). */
  instanceKey: string;
  props: Record<string, unknown>;
  children: React.ReactNode;
  /** Rendered named `Child` / `ChildList` slots declared on this component. */
  slots: Record<string, React.ReactNode>;
  hostContext: THostContext;
  emitAction: (action: string, payload?: Record<string, unknown>) => void;
}

export type A2uiComponentRenderer<THostContext = Record<string, unknown>> = (
  ctx: A2uiComponentRenderProps<THostContext>,
) => React.ReactNode;

export interface CuratedCatalogConfig<THostContext = Record<string, unknown>> {
  catalogId: string;
  /** Explicit allowlist of curated components exposed to LLMs. */
  components: Record<string, A2uiComponentRenderer<THostContext>>;
  /** Global prop names stripped from LLM payloads before reaching components. */
  hiddenProps?: string[];
  /** Per-component prop names stripped from LLM payloads (e.g. host-injected colors). */
  hiddenPropsByComponent?: Record<string, string[]>;
  /** Optional per-component allowed parent component names (A2UI v1.0 structural guard). */
  allowedParents?: Record<string, string[]>;
  /** Optional per-component allowed child component names (`[]` forbids all children). */
  allowedChildren?: Record<string, string[]>;
  /** Optional declared user-callable catalog functions enforced on `emitAction`. */
  functions?: Record<string, Pick<A2uiFunctionSpec, 'allowedCallers' | 'requiresUserActivation'>>;
  /** Optional host-injected prop resolver merged AFTER stripping hidden LLM props. */
  injectHostProps?: (
    componentName: string,
    sanitizedProps: Record<string, unknown>,
    hostContext: THostContext,
  ) => Record<string, unknown>;
}

export interface CuratedCatalogAdapter<THostContext = Record<string, unknown>> {
  catalogId: string;
  allowlist: string[];
  isActionAllowed: (action: string) => boolean;
  sanitizeForFallback: (
    componentName: string,
    rawProps: Record<string, unknown>,
  ) => Record<string, unknown>;
  renderNode: (
    node: ResolvedA2uiNode,
    hostContext: THostContext,
    emitAction: (
      componentId: string,
      action: string,
      payload?: Record<string, unknown>,
      instanceKey?: string,
    ) => void,
    parentComponent?: string,
  ) => React.ReactNode;
}

/** Creates a curated Layer 2 catalog adapter enforcing allowlist, slots & host-injected prop protection. */
export function createCuratedCatalogAdapter<THostContext = Record<string, unknown>>(
  config: CuratedCatalogConfig<THostContext>,
): CuratedCatalogAdapter<THostContext> {
  const globalHidden = new Set(config.hiddenProps ?? []);
  const allowlist = Object.keys(config.components).filter((k) => !isForbiddenObjectKey(k));

  const stripHiddenProps = (
    componentName: string,
    rawProps: Record<string, unknown>,
  ): Record<string, unknown> => {
    const compHiddenList = hasOwn(config.hiddenPropsByComponent, componentName)
      ? config.hiddenPropsByComponent![componentName]!
      : [];
    const compHidden = new Set(compHiddenList);
    const clean: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(rawProps)) {
      if (isForbiddenObjectKey(k) || globalHidden.has(k) || compHidden.has(k)) continue;
      defineSafeProp(clean, k, v);
    }
    return clean;
  };

  const sanitizeProps = (
    componentName: string,
    rawProps: Record<string, unknown>,
    hostContext: THostContext,
  ): Record<string, unknown> => {
    const clean = stripHiddenProps(componentName, rawProps);
    if (!config.injectHostProps) return clean;
    const injected = config.injectHostProps(componentName, clean, hostContext);
    for (const [k, v] of Object.entries(injected)) {
      if (!isForbiddenObjectKey(k)) {
        defineSafeProp(clean, k, v);
      }
    }
    return clean;
  };

  const isActionAllowed = (action: string): boolean => {
    if (!config.functions) return true;
    if (!hasOwn(config.functions, action)) return false;
    const spec = config.functions[action]!;
    // Fail-closed: empty `allowedCallers: []` permits no caller.
    return spec.allowedCallers.includes('user');
  };

  const renderFallbackPre = (
    node: ResolvedA2uiNode,
    reason: 'unregistered' | 'disallowed-parent' | 'disallowed-child' | 'render-error',
  ): React.ReactNode =>
    React.createElement(
      'pre',
      {
        key: node.instanceKey,
        'data-a2ui-fallback': node.component,
        'data-a2ui-fallback-reason': reason,
        style: {
          margin: 0,
          whiteSpace: 'pre-wrap',
          fontFamily: 'inherit',
          fontSize: 'inherit',
        },
      },
      renderNodePlainText(node, 0, stripHiddenProps),
    );

  const renderNode = (
    node: ResolvedA2uiNode,
    hostContext: THostContext,
    emitAction: (
      componentId: string,
      action: string,
      payload?: Record<string, unknown>,
      instanceKey?: string,
    ) => void,
    parentComponent?: string,
  ): React.ReactNode => {
    const renderer = hasOwn(config.components, node.component)
      ? config.components[node.component]
      : undefined;

    const allowedParentList = hasOwn(config.allowedParents, node.component)
      ? config.allowedParents![node.component]
      : undefined;
    const parentDisallowed =
      allowedParentList !== undefined &&
      (!parentComponent || !allowedParentList.includes(parentComponent));

    const parentAllowedChildList =
      parentComponent && hasOwn(config.allowedChildren, parentComponent)
        ? config.allowedChildren![parentComponent]
        : undefined;
    // Note: an empty array `[]` explicitly declares a leaf component that forbids ALL children!
    const childDisallowed =
      parentAllowedChildList !== undefined && !parentAllowedChildList.includes(node.component);

    if (!renderer || parentDisallowed || childDisallowed) {
      return renderFallbackPre(
        node,
        !renderer ? 'unregistered' : parentDisallowed ? 'disallowed-parent' : 'disallowed-child',
      );
    }

    const renderedChildren = node.children.map((child) =>
      renderNode(child, hostContext, emitAction, node.component),
    );
    const renderedSlots: Record<string, React.ReactNode> = {};
    for (const [slotName, slotNodes] of Object.entries(node.slots)) {
      if (isForbiddenObjectKey(slotName)) continue;
      defineSafeProp(
        renderedSlots,
        slotName,
        slotNodes.map((child) => renderNode(child, hostContext, emitAction, node.component)),
      );
    }
    const finalProps = sanitizeProps(node.component, node.props, hostContext);

    try {
      return React.createElement(
        React.Fragment,
        { key: node.instanceKey },
        renderer({
          id: node.id,
          instanceKey: node.instanceKey,
          props: finalProps,
          children: renderedChildren.length > 0 ? renderedChildren : null,
          slots: renderedSlots,
          hostContext,
          emitAction: (action, payload) => {
            if (isActionAllowed(action)) {
              emitAction(node.id, action, payload, node.instanceKey);
            }
          },
        }),
      );
    } catch {
      return renderFallbackPre(node, 'render-error');
    }
  };

  return {
    catalogId: config.catalogId,
    allowlist,
    isActionAllowed,
    sanitizeForFallback: stripHiddenProps,
    renderNode,
  };
}

export interface A2uiSurfaceProps<THostContext = Record<string, unknown>> {
  surfaceId: string;
  store: A2uiStore;
  catalog: CuratedCatalogAdapter<THostContext>;
  hostContext: THostContext;
  onUserAction?: (event: UserActionEvent) => void;
  /** When true, bypasses visual components and emits plain-text fallback directly. */
  plainTextFallback?: boolean;
}

/**
 * Shared React A2UI v1.0 surface renderer.
 * Subscribes strictly to `surfaceId` mutations and verifies catalog ID parity.
 */
export function A2uiSurface<THostContext = Record<string, unknown>>({
  surfaceId,
  store,
  catalog,
  hostContext,
  onUserAction,
  plainTextFallback = false,
}: A2uiSurfaceProps<THostContext>): React.ReactElement | null {
  const subscribe = useCallback(
    (onStoreChange: () => void) => store.subscribeSurface(surfaceId, onStoreChange),
    [store, surfaceId],
  );
  const getSnapshot = useCallback(() => store.getSurfaceRevision(surfaceId), [store, surfaceId]);
  useSyncExternalStore(subscribe, getSnapshot, getSnapshot);

  const surface = store.getSurface(surfaceId);
  const tree = store.resolveTree(surfaceId);
  if (!surface || !tree) return null;

  const catalogMismatch = surface.catalogId !== catalog.catalogId;
  if (plainTextFallback || catalogMismatch) {
    return React.createElement(
      'pre',
      {
        'data-a2ui-surface': surfaceId,
        'data-a2ui-mode': 'plain-text',
        ...(catalogMismatch
          ? {
              'data-a2ui-catalog-mismatch': `${surface.catalogId}!=${catalog.catalogId}`,
            }
          : {}),
      },
      renderNodePlainText(tree, 0, catalog.sanitizeForFallback),
    );
  }

  const emitAction = (
    componentId: string,
    action: string,
    payload?: Record<string, unknown>,
    instanceKey?: string,
  ) => {
    onUserAction?.({
      type: 'userAction',
      surfaceId,
      componentId,
      ...(instanceKey ? { instanceKey } : {}),
      action,
      payload,
      timestampMs: Date.now(),
    });
  };

  return React.createElement(
    'div',
    {
      'data-a2ui-surface': surfaceId,
      'data-a2ui-catalog': catalog.catalogId,
    },
    catalog.renderNode(tree, hostContext, emitAction),
  );
}

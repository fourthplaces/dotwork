/**
 * Minimal React A2UI v1.0 surface renderer + curated catalog adapter builder.
 *
 * Enforces T66's Layer 2 / Layer 3 boundary:
 * - Only components registered in the curated allowlist render natively.
 * - Host-injected props (e.g. active theme tokens/colors) ALWAYS override any LLM-supplied keys.
 * - Unknown/unlisted components gracefully degrade to readable plain-text fallback.
 */

import React, { useSyncExternalStore } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

export const h = React.createElement;

import type { UserActionEvent } from './protocol.ts';
import { type A2uiStore, type ResolvedA2uiNode, renderNodePlainText } from './store.ts';

export interface A2uiComponentRenderProps<THostContext = Record<string, unknown>> {
  id: string;
  props: Record<string, unknown>;
  children: React.ReactNode;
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
  renderNode: (
    node: ResolvedA2uiNode,
    hostContext: THostContext,
    emitAction: (componentId: string, action: string, payload?: Record<string, unknown>) => void,
  ) => React.ReactNode;
}

/** Creates a curated Layer 2 catalog adapter enforcing allowlist & host-injected prop protection. */
export function createCuratedCatalogAdapter<THostContext = Record<string, unknown>>(
  config: CuratedCatalogConfig<THostContext>,
): CuratedCatalogAdapter<THostContext> {
  const globalHidden = new Set(config.hiddenProps ?? []);
  const allowlist = Object.keys(config.components);

  const sanitizeProps = (
    componentName: string,
    rawProps: Record<string, unknown>,
    hostContext: THostContext,
  ): Record<string, unknown> => {
    const compHidden = new Set(config.hiddenPropsByComponent?.[componentName] ?? []);
    const clean: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(rawProps)) {
      if (globalHidden.has(k) || compHidden.has(k)) continue;
      clean[k] = v;
    }
    return config.injectHostProps
      ? { ...clean, ...config.injectHostProps(componentName, clean, hostContext) }
      : clean;
  };

  const renderNode = (
    node: ResolvedA2uiNode,
    hostContext: THostContext,
    emitAction: (componentId: string, action: string, payload?: Record<string, unknown>) => void,
  ): React.ReactNode => {
    const renderer = config.components[node.component];
    if (!renderer) {
      return React.createElement(
        'pre',
        {
          key: node.id,
          'data-a2ui-fallback': node.component,
          style: {
            margin: 0,
            whiteSpace: 'pre-wrap',
            fontFamily: 'inherit',
            fontSize: 'inherit',
          },
        },
        renderNodePlainText(node),
      );
    }

    const renderedChildren = node.children.map((child) =>
      renderNode(child, hostContext, emitAction),
    );
    const finalProps = sanitizeProps(node.component, node.props, hostContext);

    return React.createElement(
      React.Fragment,
      { key: node.id },
      renderer({
        id: node.id,
        props: finalProps,
        children: renderedChildren.length > 0 ? renderedChildren : null,
        hostContext,
        emitAction: (action, payload) => emitAction(node.id, action, payload),
      }),
    );
  };

  return {
    catalogId: config.catalogId,
    allowlist,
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
 * Re-renders reactively on every `updateComponents` / `updateDataModel` / `deleteSurface`.
 */
export function A2uiSurface<THostContext = Record<string, unknown>>({
  surfaceId,
  store,
  catalog,
  hostContext,
  onUserAction,
  plainTextFallback = false,
}: A2uiSurfaceProps<THostContext>): React.ReactElement | null {
  useSyncExternalStore(store.subscribe, store.getRevision, store.getRevision);
  const tree = store.resolveTree(surfaceId);
  if (!tree) return null;

  if (plainTextFallback) {
    return React.createElement(
      'pre',
      { 'data-a2ui-surface': surfaceId, 'data-a2ui-mode': 'plain-text' },
      renderNodePlainText(tree),
    );
  }

  const emitAction = (componentId: string, action: string, payload?: Record<string, unknown>) => {
    onUserAction?.({
      type: 'userAction',
      surfaceId,
      componentId,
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

/** Server-side static HTML rendering helper for tests, SSR, and headless catalog QA. */
export function renderA2uiSurfaceToStaticMarkup<THostContext = Record<string, unknown>>(
  props: A2uiSurfaceProps<THostContext>,
): string {
  return renderToStaticMarkup(React.createElement(A2uiSurface<THostContext>, props));
}

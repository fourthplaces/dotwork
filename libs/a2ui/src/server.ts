/**
 * Server-side / SSR / headless QA entry point for `@fourthplaces/a2ui/server`.
 *
 * Kept strictly separate from `@fourthplaces/a2ui` so browser bundles never pull
 * `react-dom/server` into client code.
 */

import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

import { A2uiSurface, type A2uiSurfaceProps } from './react.tsx';

/** Server-side static HTML rendering helper for tests, SSR, and headless catalog QA. */
export function renderA2uiSurfaceToStaticMarkup<THostContext = Record<string, unknown>>(
  props: A2uiSurfaceProps<THostContext>,
): string {
  return renderToStaticMarkup(React.createElement(A2uiSurface<THostContext>, props));
}

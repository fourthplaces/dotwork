import test from 'node:test';
import assert from 'node:assert/strict';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { defineWebEngine } from '@dotwork/code-runtime';
import { DotworkSurface } from '../src/react.ts';

test('DotworkSurface renders SSR-safe semantic HTML with zero window/WebGL access', () => {
  const engine = defineWebEngine({
    targetId: 'custom/ssr-test',
    surface: 'webgl2',
    animate: false,
    render() {
      throw new Error('render() must never execute during SSR');
    },
  });

  const html = renderToStaticMarkup(
    createElement(
      DotworkSurface,
      {
        engine,
        className: 'liquid-btn',
        params: { viscosity: 0.45 },
      },
      createElement('button', { type: 'button' }, 'Launch'),
    ),
  );

  assert.match(html, /data-dw-wrapper="true"/);
  assert.match(html, /class="liquid-btn"/);
  assert.match(html, /data-dw-layer="content"/);
  assert.match(html, /<button type="button">Launch<\/button>/);
});

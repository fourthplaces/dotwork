import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { BackingComponentModule } from '@dotwork/code-runtime';
import { RenderEngineRegistry } from '@dotwork/stage-protocol';
import { createHtmlStageHost, type HtmlCssOutput } from '../src/index.ts';

class FakeEl {
  nodeType = 1;
  tagName: string;
  attributes = new Map<string, string>();
  children: FakeEl[] = [];
  parentNode: FakeEl | null = null;
  style: Record<string, string> = {};
  textContent = '';
  ownerDocument: FakeDoc;
  className = '';
  constructor(tag: string, doc: FakeDoc) {
    this.tagName = tag.toUpperCase();
    this.ownerDocument = doc;
  }
  setAttribute(k: string, v: string) {
    this.attributes.set(k, v);
  }
  getAttribute(k: string) {
    return this.attributes.get(k) ?? null;
  }
  removeAttribute(k: string) {
    this.attributes.delete(k);
  }
  appendChild(child: FakeEl) {
    child.parentNode = this;
    this.children.push(child);
    return child;
  }
  removeChild(child: FakeEl) {
    const idx = this.children.indexOf(child);
    if (idx >= 0) this.children.splice(idx, 1);
    child.parentNode = null;
    return child;
  }
  remove() {
    this.parentNode?.removeChild(this);
  }
  get firstChild() {
    return this.children[0] ?? null;
  }
  get childNodes() {
    return this.children;
  }
  querySelectorAll() {
    return [];
  }
  getBoundingClientRect() {
    return { left: 0, top: 0, width: 200, height: 100, right: 200, bottom: 100 };
  }
}

class FakeDoc {
  head = new FakeEl('head', this);
  createElement(tag: string) {
    return new FakeEl(tag, this);
  }
  createTextNode(text: string) {
    const el = new FakeEl('#text', this);
    el.nodeType = 3;
    el.textContent = text;
    return el;
  }
}

const DROPDOWN_OUTPUT: HtmlCssOutput = {
  components: [
    {
      name: 'DropdownMenu',
      frame: { x: 0, y: 0, width: 240, height: 120 },
      scripts: [{ src: './code/dropdown.ts', target: 'web' }],
      root: {
        kind: 'element',
        sourceId: 'root-1',
        virtId: 'v-root-1',
        tag: 'div',
        className: 'dw-dd',
        attrs: {},
        children: [],
      },
    },
  ],
  frames: [],
  rules: [],
  fonts: [],
} as unknown as HtmlCssOutput;

describe('HtmlStageHost hash-keyed backing controller & snapshot/restore', () => {
  it('skips redundant remounts on identical scriptHash and preserves open state via snapshot/restore on script swap', () => {
    const doc = new FakeDoc();
    const container = new FakeEl('div', doc) as unknown as HTMLElement;
    const registry = new RenderEngineRegistry();

    const events: string[] = [];
    let isOpen = false;
    let restoredStates: unknown[] = [];
    const seenAssetUrls: string[] = [];

    const makeMod = (ver: string, throwOnRestore = false): BackingComponentModule => ({
      mount(ctx) {
        events.push(`mount:${ver}`);
        if (ctx.assetUrl) {
          seenAssetUrls.push(ctx.assetUrl('hero.png'));
        }
        return {
          snapshot() {
            events.push(`snapshot:${ver}`);
            return { open: isOpen };
          },
          restore(state) {
            events.push(`restore:${ver}`);
            if (throwOnRestore) throw new Error('schema drift');
            restoredStates.push(state);
            if (state && typeof state === 'object' && 'open' in state) {
              isOpen = Boolean((state as { open: boolean }).open);
            }
          },
          unmount() {
            events.push(`unmount:${ver}`);
          },
        };
      },
    });

    const host = createHtmlStageHost(
      { registry, surfaceId: 'main' } as never,
      {
        useShadowDom: false,
        resolveBackingModule: (_src, _target, opts) => {
          if (opts?.scriptHash === 'sha-v2') return makeMod('v2');
          if (opts?.scriptHash === 'sha-v3-drift') return makeMod('v3', true);
          return makeMod('v1');
        },
        resolveAssetUrl: (rel, beatId) => `/assets/${rel}${beatId ? `?beatId=${beatId}` : ''}`,
      },
    );

    host.authoring?.attachSurfaceElement?.('main', container);
    host.send({ kind: 'applyPayload', payload: DROPDOWN_OUTPUT });
    // First context pin with sha-v1 (initial mount had undefined hash -> swaps once to sha-v1)
    host.send({
      kind: 'applyPayload',
      payload: {
        __dwScriptContext: true,
        historyBeatId: 'b-1',
        scriptHashes: { 'dropdown.ts': 'sha-v1' },
      },
    });
    // User opens dropdown
    isOpen = true;
    events.length = 0;
    restoredStates.length = 0;

    // Scrubbing to another beat with the EXACT SAME script hash must NOT remount!
    host.send({
      kind: 'applyPayload',
      payload: {
        __dwScriptContext: true,
        historyBeatId: 'b-2',
        scriptHashes: { 'dropdown.ts': 'sha-v1' },
      },
    });
    assert.deepEqual(events, [], 'identical scriptHash must keep controller mounted (zero remounts)');

    // Scrubbing to a beat where dropdown.ts changed to sha-v2 swaps & restores open state!
    host.send({
      kind: 'applyPayload',
      payload: {
        __dwScriptContext: true,
        historyBeatId: 'b-3',
        scriptHashes: { 'dropdown.ts': 'sha-v2' },
      },
    });
    assert.deepEqual(events, ['snapshot:v1', 'unmount:v1', 'mount:v2', 'restore:v2']);
    assert.deepEqual(restoredStates, [{ open: true }]);
    assert.equal(isOpen, true, 'open dropdown state preserved across script swap');
    assert.equal(seenAssetUrls.at(-1), '/assets/hero.png?beatId=b-3');

    // Schema drift throw inside restore() is cleanly swallowed (zero crash!)
    events.length = 0;
    host.send({
      kind: 'applyPayload',
      payload: {
        __dwScriptContext: true,
        historyBeatId: 'b-4',
        scriptHashes: { 'dropdown.ts': 'sha-v3-drift' },
      },
    });
    assert.deepEqual(events, ['snapshot:v2', 'unmount:v2', 'mount:v3', 'restore:v3']);

    host.send({ kind: 'dispose' });
  });
});

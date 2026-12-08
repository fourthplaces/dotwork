import assert from 'node:assert/strict';
import test from 'node:test';

import {
  buildHtmlOutputFragment,
  morphHtmlContainer,
  resolveImportErrorDiagnostic,
  seedPcAttrBaseline,
} from '../src/surfaceRuntime.ts';

interface MiniAttr {
  name: string;
  value: string;
}

class MiniNode {
  nodeType: number;
  parentNode: MiniNode | null = null;
  childNodes: MiniNode[] = [];
  nodeValue: string | null = null;

  constructor(nodeType: number) {
    this.nodeType = nodeType;
  }

  get textContent(): string {
    if (this.nodeType === 3) return this.nodeValue ?? '';
    return this.childNodes.map((c) => c.textContent).join('');
  }

  set textContent(val: string) {
    if (this.nodeType === 3) {
      this.nodeValue = val;
      return;
    }
    this.childNodes = [];
    if (val.length > 0) {
      const t = new MiniText(val);
      this.appendChild(t);
    }
  }

  appendChild<T extends MiniNode>(child: T): T {
    if (child.nodeType === 11) {
      for (const ch of [...child.childNodes]) {
        this.appendChild(ch);
      }
      child.childNodes = [];
      return child;
    }
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.childNodes.push(child);
    return child;
  }

  insertBefore<T extends MiniNode>(child: T, ref: MiniNode | null): T {
    if (child.nodeType === 11) {
      for (const ch of [...child.childNodes]) {
        this.insertBefore(ch, ref);
      }
      child.childNodes = [];
      return child;
    }
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    if (!ref) {
      this.childNodes.push(child);
      return child;
    }
    const idx = this.childNodes.indexOf(ref);
    if (idx < 0) this.childNodes.push(child);
    else this.childNodes.splice(idx, 0, child);
    return child;
  }

  removeChild<T extends MiniNode>(child: T): T {
    const idx = this.childNodes.indexOf(child);
    if (idx >= 0) {
      this.childNodes.splice(idx, 1);
      child.parentNode = null;
    }
    return child;
  }
}

class MiniText extends MiniNode {
  constructor(val: string) {
    super(3);
    this.nodeValue = val;
  }
}

class MiniFragment extends MiniNode {
  constructor() {
    super(11);
  }
}

class MiniElement extends MiniNode {
  tagName: string;
  private attrMap = new Map<string, string>();
  runtimeMarker?: string;

  constructor(tag: string) {
    super(1);
    this.tagName = tag.toUpperCase();
  }

  get attributes(): MiniAttr[] {
    return Array.from(this.attrMap.entries()).map(([name, value]) => ({ name, value }));
  }

  setAttribute(name: string, value: string): void {
    this.attrMap.set(name, value);
  }

  getAttribute(name: string): string | null {
    return this.attrMap.get(name) ?? null;
  }

  hasAttribute(name: string): boolean {
    return this.attrMap.has(name);
  }

  removeAttribute(name: string): void {
    this.attrMap.delete(name);
  }
}

function createMiniDoc(): Document {
  return {
    createElement: (tag: string) => new MiniElement(tag) as unknown as HTMLElement,
    createTextNode: (val: string) => new MiniText(val) as unknown as Text,
    createDocumentFragment: () => new MiniFragment() as unknown as DocumentFragment,
  } as unknown as Document;
}

test('resolveImportErrorDiagnostic extracts exact oxc file:line:column diagnostics from 422 JSON', async () => {
  const fakeFetch = (async () =>
    ({
      ok: false,
      status: 422,
      text: async () =>
        JSON.stringify({
          ok: false,
          error: 'Failed to bundle custom engine module',
          bundler: 'oxc',
          diagnostics: [
            {
              severity: 'error',
              file: 'engines/star-drifter/controller.ts',
              line: 20,
              column: 30,
              message: 'Unexpected token `{`',
            },
          ],
        }),
    }) as unknown as Response) as typeof fetch;

  const diag = await resolveImportErrorDiagnostic(
    '/api/dotwork/sessions/sess-1/engines-esm/star-drifter/engine.ts?v=1',
    'star-drifter/engine.ts',
    new TypeError('Failed to fetch dynamically imported module'),
    fakeFetch,
  );
  assert.equal(diag.file, 'engines/star-drifter/controller.ts');
  assert.equal(diag.line, 20);
  assert.equal(diag.column, 30);
  assert.equal(diag.message, 'Unexpected token `{`');

  // Falls back to top-level `error` when `diagnostics` is empty
  const errOnlyFetch = (async () =>
    ({
      ok: false,
      status: 400,
      text: async () => JSON.stringify({ ok: false, error: 'Engine file not found' }),
    }) as unknown as Response) as typeof fetch;
  const diag2 = await resolveImportErrorDiagnostic(
    '/api/dotwork/sessions/sess-1/engines-esm/missing.ts',
    'missing.ts',
    new Error('import failed'),
    errOnlyFetch,
  );
  assert.equal(diag2.file, 'missing.ts');
  assert.equal(diag2.message, 'Engine file not found');

  // Falls back to original error when fetch fails
  const throwingFetch = (async () => {
    throw new Error('network down');
  }) as unknown as typeof fetch;
  const diag3 = await resolveImportErrorDiagnostic(
    '/api/dotwork/sessions/sess-1/engines-esm/broken.ts',
    'broken.ts',
    new Error('Original import fault'),
    throwingFetch,
  );
  assert.equal(diag3.file, 'broken.ts');
  assert.equal(diag3.message, 'Original import fault');
});

test('buildHtmlOutputFragment strips XSS vectors while preserving slots and cross-target mounts', () => {
  const doc = createMiniDoc();
  const frag = buildHtmlOutputFragment(doc, {
    frames: [
      [
        'main',
        {
          kind: 'element',
          tag: 'script',
          sourceId: 'root-1',
          virtId: 'v-root',
          className: 'shell',
          attrs: {
            id: 'app-shell',
            onclick: 'alert(1)',
            srcdoc: '<script>evil()</script>',
            href: 'javascript:alert(2)',
            'data-safe': 'ok',
          },
          children: [
            {
              kind: 'element',
              tag: 'a',
              sourceId: 'link-1',
              virtId: 'v-link',
              attrs: { href: 'https://dotwork.dev', onerror: 'boom()' },
              children: [{ kind: 'text', sourceId: 't-1', value: 'Safe Link' }],
            },
            { kind: 'slotStart', name: 'header', virtId: 'v-slot', sourceId: 's-1' },
            { kind: 'text', sourceId: 't-2', value: 'Inside Slot' },
            { kind: 'slotEnd', name: 'header', virtId: 'v-slot' },
            {
              kind: 'mountedTarget',
              sourceId: 'm-1',
              virtId: 'v-mount',
              target: 'custom/star-drifter',
              componentName: 'StarDrifter',
              sourceFile: 'engines/star-drifter/scene.pc',
              className: 'arena-box',
            },
          ],
        },
      ],
    ],
  });

  assert.ok(frag);
  const root = (frag as unknown as MiniFragment).childNodes[0] as MiniElement;
  // Dangerous <script> tag neutralized to <div>
  assert.equal(root.tagName, 'DIV');
  assert.equal(root.getAttribute('id'), 'app-shell');
  assert.equal(root.getAttribute('data-safe'), 'ok');
  assert.equal(root.getAttribute('onclick'), null);
  assert.equal(root.getAttribute('srcdoc'), null);
  assert.equal(root.getAttribute('href'), null);

  const link = root.childNodes[0] as MiniElement;
  assert.equal(link.tagName, 'A');
  assert.equal(link.getAttribute('href'), 'https://dotwork.dev');
  assert.equal(link.getAttribute('onerror'), null);
  assert.equal(link.textContent, 'Safe Link');

  const slot = root.childNodes[1] as MiniElement;
  assert.equal(slot.tagName, 'SPAN');
  assert.equal(slot.getAttribute('data-pc-slot'), 'header');
  assert.equal(slot.textContent, 'Inside Slot');

  const mount = root.childNodes[2] as MiniElement;
  assert.equal(mount.tagName, 'DIV');
  assert.equal(mount.getAttribute('data-pc-mount'), 'StarDrifter');
  assert.equal(mount.getAttribute('data-pc-target'), 'custom/star-drifter');
  assert.equal(mount.getAttribute('data-pc-source-file'), 'engines/star-drifter/scene.pc');
});

test('morphHtmlContainer patches text/classes in-place while preserving SPA tab state and live mounted canvases', () => {
  const doc = createMiniDoc();
  const tracker = new WeakMap<Element, Map<string, string>>();

  const buildTree = (title: string, headerClass: string, includeExtraBadge: boolean) => {
    const frag = buildHtmlOutputFragment(doc, {
      frames: [
        [
          'main',
          {
            kind: 'element',
            tag: 'div',
            sourceId: 'root',
            virtId: 'v-root',
            className: 'spa-root',
            children: [
              {
                kind: 'element',
                tag: 'span',
                sourceId: 'title',
                virtId: 'v-title',
                className: headerClass,
                children: [{ kind: 'text', sourceId: 'title-txt', value: title }],
              },
              {
                kind: 'element',
                tag: 'button',
                sourceId: 'tab-lab',
                virtId: 'v-tab-lab',
                className: 'pc-tab',
                attrs: { id: 'spa-tab-lab' },
                children: [{ kind: 'text', sourceId: 'tab-txt', value: 'Ship Lab' }],
              },
              {
                kind: 'mountedTarget',
                sourceId: 'game',
                virtId: 'v-game',
                target: 'custom/star-drifter',
                componentName: 'StarDrifter',
                sourceFile: 'engines/star-drifter/scene.pc',
                className: 'arena',
              },
              ...(includeExtraBadge
                ? [
                    {
                      kind: 'element',
                      tag: 'span',
                      sourceId: 'badge',
                      virtId: 'v-badge',
                      className: 'live-badge',
                      children: [{ kind: 'text', sourceId: 'badge-txt', value: 'NEW' }],
                    },
                  ]
                : []),
            ],
          },
        ],
      ],
    });
    const host = new MiniElement('div');
    host.appendChild(frag as unknown as MiniNode);
    return host;
  };

  // 1. Initial SSR render + baseline attribute seeding
  const liveRoot = buildTree('STAR DRIFTER', 'brand-v1', false);
  seedPcAttrBaseline(liveRoot as unknown as Node, tracker);

  const liveSpaRoot = liveRoot.childNodes[0] as MiniElement;
  const liveTitle = liveSpaRoot.childNodes[0] as MiniElement;
  const liveTabBtn = liveSpaRoot.childNodes[1] as MiniElement;
  const liveMount = liveSpaRoot.childNodes[2] as MiniElement;

  // Simulate Preview SPA controller runtime mutations + live mounted game <canvas>
  liveTabBtn.runtimeMarker = 'listener-attached';
  liveTabBtn.setAttribute('data-active', 'true');
  liveTabBtn.setAttribute('style', 'display: flex');
  liveTabBtn.setAttribute('class', 'pc-tab is-selected-by-runtime');

  const liveCanvas = new MiniElement('canvas');
  liveCanvas.runtimeMarker = 'live-60fps-canvas';
  liveMount.appendChild(liveCanvas);

  // 2. Live `.pc` edit: title text changes, header class changes, and a new badge is added
  const nextRoot = buildTree('IN-PLACE MORPH LIVE', 'brand-v2', true);
  morphHtmlContainer(liveRoot as unknown as Node, nextRoot as unknown as Node, tracker);

  // Exact live DOM node identities preserved!
  assert.strictEqual(liveRoot.childNodes[0], liveSpaRoot);
  assert.strictEqual(liveSpaRoot.childNodes[0], liveTitle);
  assert.strictEqual(liveSpaRoot.childNodes[1], liveTabBtn);
  assert.strictEqual(liveSpaRoot.childNodes[2], liveMount);

  // Text and Paperclip class updated in-place
  assert.equal(liveTitle.textContent, 'IN-PLACE MORPH LIVE');
  assert.equal(liveTitle.getAttribute('class'), 'brand-v2');

  // SPA tab controller state (listener identity, data-active, inline style, runtime class) preserved!
  assert.equal(liveTabBtn.runtimeMarker, 'listener-attached');
  assert.equal(liveTabBtn.getAttribute('data-active'), 'true');
  assert.equal(liveTabBtn.getAttribute('style'), 'display: flex');
  assert.equal(liveTabBtn.getAttribute('class'), 'pc-tab is-selected-by-runtime');

  // Mounted cross-target <canvas> was NOT disturbed or torn down!
  assert.equal(liveMount.childNodes.length, 1);
  assert.strictEqual(liveMount.childNodes[0], liveCanvas);
  assert.equal((liveMount.childNodes[0] as MiniElement).runtimeMarker, 'live-60fps-canvas');

  // New `.pc` badge element was inserted cleanly
  assert.equal(liveSpaRoot.childNodes.length, 4);
  assert.equal((liveSpaRoot.childNodes[3] as MiniElement).textContent, 'NEW');

  // 3. Removing the badge in a subsequent `.pc` edit removes only the deleted node
  const nextRoot2 = buildTree('STAR DRIFTER', 'brand-v1', false);
  morphHtmlContainer(liveRoot as unknown as Node, nextRoot2 as unknown as Node, tracker);
  assert.equal(liveSpaRoot.childNodes.length, 3);
  assert.equal(liveTitle.textContent, 'STAR DRIFTER');
  assert.strictEqual(liveMount.childNodes[0], liveCanvas);
});

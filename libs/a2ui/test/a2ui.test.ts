import assert from 'node:assert/strict';
import test from 'node:test';
import React from 'react';

import {
  A2uiStore,
  createCuratedCatalogAdapter,
  deletePointer,
  isCallBinding,
  isChildListTemplate,
  parseA2uiJsonl,
  parseA2uiLine,
  renderSurfacePlainText,
  resolvePointer,
  setPointer,
  type UserActionEvent,
} from '../src/index.ts';
import { renderA2uiSurfaceToStaticMarkup } from '../src/server.ts';

test('RFC 6901 JSON Pointer handles arrays, append "-", escapes, template scope, and prototype defense', () => {
  const base = { story: { title: 'Initial', 'a/b': 1, 'x~y': 2 }, items: ['a', 'b'] };
  assert.equal(resolvePointer(base, '/story/title'), 'Initial');
  assert.equal(resolvePointer(base, '/story/a~1b'), 1);
  assert.equal(resolvePointer(base, '/story/x~0y'), 2);
  assert.equal(resolvePointer(base, '/items/1'), 'b');

  // Strict RFC 6901 array grammar: "" and "01" MUST NOT match index 0/1!
  assert.equal(resolvePointer(base, '/items/'), undefined);
  assert.equal(resolvePointer(base, '/items/01'), undefined);
  const untouched = deletePointer(base, '/items/');
  assert.deepEqual(untouched.items, ['a', 'b']);

  // Creating indexed paths on empty dataModel MUST create a real Array (not an object)!
  const created = setPointer({}, '/stories/0/title', 'First');
  assert.ok(Array.isArray(created.stories), '/stories/0/title must create an Array');
  assert.equal(resolvePointer(created, '/stories/0/title'), 'First');

  // RFC 6901 "-" appends to arrays
  const appended = setPointer(created, '/stories/-', { title: 'Second' });
  assert.equal((appended.stories as unknown[]).length, 2);
  assert.equal(resolvePointer(appended, '/stories/1/title'), 'Second');

  // Leading "/" ALWAYS addresses root even inside template scopeData
  assert.deepEqual(resolvePointer(base, '/', { local: 1 }), base);
  assert.equal(resolvePointer(base, 'local', { local: 1 }), 1);

  const deleted = deletePointer(base, '/items/0');
  assert.deepEqual(deleted.items, ['b']);

  // Prototype-pollution & inherited property reads are strictly blocked
  assert.equal(resolvePointer(base, '/toString'), undefined);
  assert.equal(resolvePointer(base, '/__proto__/polluted'), undefined);
  const safeSet = setPointer(base, '/__proto__/polluted', true);
  assert.equal(({} as Record<string, unknown>).polluted, undefined);
  assert.equal(resolvePointer(safeSet, '/story/title'), 'Initial');
  deletePointer(base, '/constructor/prototype');
});

test('parseA2uiLine strictly validates required fields and blocks envelope type overwrite', () => {
  assert.throws(() => parseA2uiLine('{"type":"createSurface"}'));
  assert.throws(() =>
    parseA2uiLine('{"type":"createSurface","surfaceId":"s1","catalogId":"c1","dataModel":"bad"}'),
  );
  assert.throws(() => parseA2uiLine('{"type":"updateComponents","surfaceId":"s1"}'));
  assert.throws(() =>
    parseA2uiLine('{"type":"updateComponents","surfaceId":"s1","components":[null]}'),
  );
  assert.throws(() => parseA2uiLine('{"type":"updateDataModel","surfaceId":"s1"}'));
  assert.throws(() => parseA2uiLine('{"type":"deleteSurface"}'));
  assert.throws(() =>
    parseA2uiLine('{"createSurface":{"surfaceId":"s1","catalogId":"c1"},"deleteSurface":{"surfaceId":"s1"}}'),
  );

  // Inner `type` field in envelope MUST NOT overwrite envelope key!
  const msg = parseA2uiLine(
    '{"createSurface":{"surfaceId":"s1","catalogId":"c1","type":"deleteSurface"}}',
  );
  assert.equal(msg?.type, 'createSurface');

  // Strict call-binding guard: legitimate `{ call, label }` object is NOT intercepted
  assert.equal(isCallBinding({ call: '911', label: 'Emergency' }), false);
  assert.equal(isCallBinding({ call: 'fmt', args: 'not-an-object' }), false);
  assert.equal(isCallBinding({ call: 'fmt', args: { count: 3 } }), true);
});

test('A2uiStore streams JSONL, resolves named slots, enforces function policies, and isolates cycles', () => {
  const store = new A2uiStore({
    slotPropsByComponent: {
      Card: ['header'],
    },
    functions: {
      formatClaims: {
        evaluate: (args) => `${String(args.count ?? 0)} claims verified`,
        spec: { allowedCallers: ['model'], requiresUserActivation: false },
      },
      userOnlyDelete: {
        evaluate: () => 'SHOULD_NOT_RUN_FROM_MODEL',
        spec: { allowedCallers: ['user'], requiresUserActivation: true },
      },
      explodingFn: () => {
        throw new Error('boom');
      },
    },
  });

  const jsonl = [
    JSON.stringify({
      type: 'createSurface',
      surfaceId: 'feed-1',
      catalogId: 'test/editorial-v1',
      rootId: 'root',
      dataModel: {
        banner: { status: 'Cross-checking primary sources...' },
      },
    }),
    // Populate array lazily via RFC 6901 indexed pointers on empty array!
    JSON.stringify({
      type: 'updateDataModel',
      surfaceId: 'feed-1',
      path: '/stories/0',
      value: { title: 'Alpha Brief', count: 3 },
    }),
    JSON.stringify({
      type: 'updateDataModel',
      surfaceId: 'feed-1',
      path: '/stories/-',
      value: { title: 'Beta Brief', count: 7 },
    }),
    JSON.stringify({
      updateComponents: {
        surfaceId: 'feed-1',
        components: [
          { id: 'root', component: 'Stack', children: ['card-1', 'list'] },
          { id: 'hdr-1', component: 'Badge', props: { label: 'Verified Header' } },
          {
            id: 'card-1',
            component: 'Card',
            props: {
              header: 'hdr-1',
              status: { path: '/banner/status' },
              blocked: { call: 'userOnlyDelete' },
              broken: { call: 'explodingFn' },
              protoCall: { call: 'hasOwnProperty' },
              emergency: { call: '911', label: 'Emergency' },
            },
          },
          {
            id: 'list',
            component: 'Stack',
            children: { path: '/stories', componentId: 'story-tpl' },
          },
          {
            id: 'story-tpl',
            component: 'StoryCard',
            props: {
              title: { path: 'title' },
              subtitle: { call: 'formatClaims', args: { count: { path: 'count' } } },
            },
          },
        ],
      },
    }),
  ].join('\n');

  assert.equal(parseA2uiJsonl(jsonl).length, 4);
  store.applyJsonl(jsonl);

  const tree = store.resolveTree('feed-1');
  assert.ok(tree);
  const card = tree.children[0]!;
  // Named `header` slot resolved into `card.slots.header` instead of leaving raw ID string!
  assert.equal(card.slots.header?.length, 1);
  assert.equal(card.slots.header?.[0]?.props.label, 'Verified Header');
  assert.equal(card.props.header, undefined);
  // Function security & isolation enforced
  assert.equal(card.props.blocked, undefined);
  assert.equal(card.props.broken, undefined);
  assert.equal(card.props.protoCall, undefined);
  // Legitimate `{ call, label }` prop object preserved untouched
  assert.equal((card.props.emergency as Record<string, unknown>).label, 'Emergency');

  // Array created via `/stories/0` and `/stories/-` expanded by ChildList template!
  const listNode = tree.children[1]!;
  assert.equal(listNode.children.length, 2);
  assert.equal(listNode.children[0]?.props.title, 'Alpha Brief');
  assert.equal(listNode.children[1]?.props.subtitle, '7 claims verified');

  // Plain-text fallback includes named slot subtrees cleanly
  const text = renderSurfacePlainText(store, 'feed-1');
  assert.match(text, /Verified Header/);
  assert.match(text, /Alpha Brief/);

  // Cycle guard prevents infinite recursion on malformed adjacency lists
  store.apply({
    type: 'updateComponents',
    surfaceId: 'feed-1',
    components: [{ id: 'root', component: 'Stack', children: ['root'] }],
  });
  assert.deepEqual(store.resolveTree('feed-1')?.children, []);

  store.apply({ type: 'deleteSurface', surfaceId: 'feed-1' });
  assert.equal(store.resolveTree('feed-1'), null);
});

test('A2uiSurface defends against prototype component names, __proto__ props, leaf violations & catalog mismatch', () => {
  interface HostTheme {
    accentHex: string;
    groundHex: string;
  }

  const actions: UserActionEvent[] = [];
  const catalog = createCuratedCatalogAdapter<HostTheme>({
    catalogId: 'test/curated-v1',
    allowedParents: {
      ChipOnlyInBar: ['Stack'],
    },
    allowedChildren: {
      StrictLeaf: [],
    },
    hiddenPropsByComponent: {
      Banner: ['accentHex', 'groundHex', 'secretToken'],
    },
    functions: {
      inspectBanner: { allowedCallers: ['user'], requiresUserActivation: true },
    },
    injectHostProps: (name, _props, theme) =>
      name === 'Banner'
        ? { accentHex: theme.accentHex, groundHex: theme.groundHex }
        : {},
    components: {
      Stack: ({ children }) => React.createElement('section', null, children),
      Box: ({ children }) => React.createElement('div', null, children),
      StrictLeaf: ({ props, children }) =>
        React.createElement('span', null, String(props.label ?? ''), children),
      ChipOnlyInBar: ({ props }) => React.createElement('span', null, String(props.label ?? '')),
      Banner: ({ props, emitAction }) => {
        // Verify `__proto__` injection from JSON.parse did NOT pollute props prototype!
        assert.equal((props as Record<string, unknown>).isAdmin, undefined);
        if (props.autoTrigger) {
          emitAction('inspectBanner', { status: props.statusText });
          emitAction('undeclaredAction', {});
        }
        return React.createElement(
          'div',
          {
            'data-accent': String(props.accentHex),
            'data-ground': String(props.groundHex),
          },
          String(props.statusText ?? ''),
        );
      },
    },
  });

  const store = new A2uiStore();
  // Simulate untrusted JSON.parse with `__proto__` own property and prototype component names!
  const hostileJsonl = [
    '{"type":"createSurface","surfaceId":"s1","catalogId":"test/curated-v1"}',
    '{"type":"updateComponents","surfaceId":"s1","components":[' +
      '{"id":"root","component":"Stack","children":["b1","proto-1","proto-2","bad-parent-box","leaf-1"]},' +
      '{"id":"b1","component":"Banner","props":{"statusText":"Synthesizing","accentHex":"#ff00ff","groundHex":"#00ff00","autoTrigger":true,"__proto__":{"isAdmin":true}}},' +
      '{"id":"proto-1","component":"constructor","props":{"title":"Hostile Constructor"}},' +
      '{"id":"proto-2","component":"toString","props":{"title":"Hostile ToString"}},' +
      '{"id":"bad-parent-box","component":"Box","children":["disallowed-chip"]},' +
      '{"id":"disallowed-chip","component":"ChipOnlyInBar","props":{"label":"Misplaced Chip"}},' +
      '{"id":"leaf-1","component":"StrictLeaf","props":{"label":"Leaf"},"children":["illegal-leaf-child"]},' +
      '{"id":"illegal-leaf-child","component":"Box","props":{"title":"Forbidden Under Leaf"}}' +
      ']}',
  ].join('\n');
  store.applyJsonl(hostileJsonl);

  const html = renderA2uiSurfaceToStaticMarkup<HostTheme>({
    surfaceId: 's1',
    store,
    catalog,
    hostContext: { accentHex: '#2563eb', groundHex: '#f8fafc' },
    onUserAction: (ev) => actions.push(ev),
  });

  assert.match(html, /data-accent="#2563eb"/);
  assert.match(html, /data-ground="#f8fafc"/);
  assert.doesNotMatch(html, /#ff00ff/);
  // Prototype-chain component names MUST degrade safely to unregistered fallback!
  assert.match(html, /data-a2ui-fallback="constructor"/);
  assert.match(html, /data-a2ui-fallback="toString"/);
  // Structural `allowedParents` & empty leaf `allowedChildren: []` enforced!
  assert.match(html, /data-a2ui-fallback="ChipOnlyInBar"/);
  assert.match(html, /data-a2ui-fallback-reason="disallowed-parent"/);
  assert.match(html, /data-a2ui-fallback="Box"/);
  assert.match(html, /data-a2ui-fallback-reason="disallowed-child"/);
  // Declared user action dispatched; undeclared action suppressed!
  assert.equal(actions.length, 1);
  assert.equal(actions[0]?.action, 'inspectBanner');

  // Catalog mismatch degrades safely to plain-text fallback without stamping wrong catalog ID
  store.apply({
    type: 'createSurface',
    surfaceId: 'wrong-cat',
    catalogId: 'other/catalog-v2',
  });
  store.apply({
    type: 'updateComponents',
    surfaceId: 'wrong-cat',
    components: [
      {
        id: 'root',
        component: 'Banner',
        props: { title: 'Visible Text', secretToken: 'MUST_NOT_LEAK' },
      },
    ],
  });
  const mismatchHtml = renderA2uiSurfaceToStaticMarkup<HostTheme>({
    surfaceId: 'wrong-cat',
    store,
    catalog,
    hostContext: { accentHex: '#2563eb', groundHex: '#f8fafc' },
  });
  assert.match(mismatchHtml, /data-a2ui-mode="plain-text"/);
  assert.match(mismatchHtml, /data-a2ui-catalog-mismatch/);
  assert.match(mismatchHtml, /Visible Text/);
  assert.doesNotMatch(mismatchHtml, /MUST_NOT_LEAK/);
});

test('Pass-2 hardening: object coercion safety, numeric-key objects, DoS bounds, monotonic reset, fail-closed callers & instanceKey', () => {
  // 1. Numeric-keyed plain objects are NEVER wiped into sparse arrays by setPointer
  const byYear = setPointer(
    { byYear: { '2025': { rev: 10 }, '2026': { rev: 20 } } },
    '/byYear/2026/rev',
    99,
  );
  assert.equal(Array.isArray(byYear.byYear), false);
  assert.equal(resolvePointer(byYear, '/byYear/2025/rev'), 10);
  assert.equal(resolvePointer(byYear, '/byYear/2026/rev'), 99);

  // 2. Sparse-array DoS writes are rejected & forbidden path segments create zero partial branches
  const bounded = setPointer({}, '/items/1000000', 'boom');
  assert.equal(Array.isArray(bounded.items), false);
  const noPartial = setPointer({}, '/newBranch/__proto__/x', 1);
  assert.equal(Object.prototype.hasOwnProperty.call(noPartial, 'newBranch'), false);

  // 3. Empty rootId rejected & prototype-inherited isChildListTemplate rejected
  assert.throws(() =>
    parseA2uiLine('{"type":"createSurface","surfaceId":"s1","catalogId":"c1","rootId":""}'),
  );
  assert.throws(() =>
    parseA2uiLine(
      '{"type":"updateComponents","surfaceId":"s1","rootId":"","components":[]}',
    ),
  );
  const fakeTpl = Object.assign(Object.create({ path: '/a', componentId: 'b' }), { x: 1, y: 2 });
  assert.equal(isChildListTemplate(fakeTpl), false);

  // 4. Constructor accepts a function literally named `functions` and enforces fail-closed `allowedCallers: []`
  const fnStore = new A2uiStore({
    functions: () => 'fn-named-functions',
    disabled: {
      evaluate: () => 'SHOULD_NOT_RUN',
      spec: { allowedCallers: [], requiresUserActivation: false },
    },
    allowed: {
      evaluate: () => 'ALLOWED_OK',
      spec: { allowedCallers: ['model'], requiresUserActivation: false },
    },
  });
  fnStore.apply({ type: 'createSurface', surfaceId: 'fn-s', catalogId: 'test/v1' });
  fnStore.apply({
    type: 'updateComponents',
    surfaceId: 'fn-s',
    components: [
      {
        id: 'root',
        component: 'Box',
        props: {
          a: { call: 'functions' },
          b: { call: 'disabled' },
          c: { call: 'allowed' },
        },
      },
    ],
  });
  const fnTree = fnStore.resolveTree('fn-s');
  assert.equal(fnTree?.props.a, 'fn-named-functions');
  assert.equal(fnTree?.props.b, undefined);
  assert.equal(fnTree?.props.c, 'ALLOWED_OK');

  // 5. Monotonic surface revision on `createSurface` reset (prevents useSyncExternalStore skipped updates)
  const resetStore = new A2uiStore({ maxResolvedNodes: 100 });
  resetStore.apply({ type: 'createSurface', surfaceId: 's-reset', catalogId: 'test/v1' });
  const rev1 = resetStore.getSurfaceRevision('s-reset');
  resetStore.apply({ type: 'createSurface', surfaceId: 's-reset', catalogId: 'test/v1' });
  const rev2 = resetStore.getSurfaceRevision('s-reset');
  assert.notEqual(rev1, rev2);
  assert.ok(rev2 > rev1);

  // 6. Diamond DAG amplification is strictly bounded by maxResolvedNodes
  const dagComps = [];
  for (let i = 0; i < 20; i += 1) {
    dagComps.push({
      id: i === 0 ? 'root' : `n${i}`,
      component: 'Box',
      children: i < 19 ? [`n${i + 1}`, `n${i + 1}`] : undefined,
    });
  }
  resetStore.apply({ type: 'updateComponents', surfaceId: 's-reset', components: dagComps });
  const countNodes = (node: ReturnType<A2uiStore['resolveTree']>): number => {
    if (!node) return 0;
    return 1 + node.children.reduce((acc, c) => acc + countNodes(c), 0);
  };
  assert.ok(countNodes(resetStore.resolveTree('s-reset')) <= 100);

  // 7. Object props do NOT throw `Cannot convert object to primitive value`, throwing renderers degrade cleanly,
  //    and `allowedCallers: []` fails closed for user actions while ChildList exposes unique `instanceKey`.
  const seenKeys: string[] = [];
  const actions: UserActionEvent[] = [];
  const catalog = createCuratedCatalogAdapter<Record<string, never>>({
    catalogId: 'test/v1',
    functions: {
      pick: { allowedCallers: ['user'], requiresUserActivation: true },
      locked: { allowedCallers: [], requiresUserActivation: true },
    },
    components: {
      Stack: ({ children }) => React.createElement('div', null, children),
      SafeCard: ({ instanceKey, props, emitAction }) => {
        // Stringifying an object prop must NOT throw TypeError!
        const coerced = String(props.nestedObj ?? '');
        seenKeys.push(instanceKey);
        emitAction('pick', { item: props.title });
        emitAction('locked', { item: props.title });
        return React.createElement('article', { 'data-coerced': coerced }, String(props.title ?? ''));
      },
      ExplodingCard: () => {
        throw new Error('intentional renderer boom');
      },
    },
  });
  const s = new A2uiStore();
  s.apply({
    type: 'createSurface',
    surfaceId: 's-render',
    catalogId: 'test/v1',
    dataModel: {
      items: [
        { title: 'First', nested: { a: 1 } },
        { title: 'Second', nested: { a: 2 } },
      ],
    },
  });
  s.apply({
    type: 'updateComponents',
    surfaceId: 's-render',
    components: [
      { id: 'root', component: 'Stack', children: ['list', 'boom'] },
      { id: 'list', component: 'Stack', children: { path: '/items', componentId: 'tpl' } },
      {
        id: 'tpl',
        component: 'SafeCard',
        props: { title: { path: 'title' }, nestedObj: { path: 'nested' } },
      },
      { id: 'boom', component: 'ExplodingCard', props: { title: 'Still Visible Fallback' } },
    ],
  });
  const html = renderA2uiSurfaceToStaticMarkup({
    surfaceId: 's-render',
    store: s,
    catalog,
    hostContext: {},
    onUserAction: (ev) => actions.push(ev),
  });
  assert.match(html, /First/);
  assert.match(html, /Second/);
  assert.match(html, /data-a2ui-fallback="ExplodingCard"/);
  assert.match(html, /data-a2ui-fallback-reason="render-error"/);
  assert.match(html, /Still Visible Fallback/);
  assert.equal(seenKeys.length, 2);
  assert.notEqual(seenKeys[0], seenKeys[1]);
  assert.equal(actions.length, 2);
  assert.equal(actions.every((a) => a.action === 'pick'), true);
  assert.notEqual(actions[0]?.instanceKey, actions[1]?.instanceKey);
});

import assert from 'node:assert/strict';
import test from 'node:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

import {
  A2uiStore,
  A2uiSurface,
  createCuratedCatalogAdapter,
  deletePointer,
  parseA2uiJsonl,
  renderSurfacePlainText,
  resolvePointer,
  setPointer,
  type UserActionEvent,
} from '../src/index.ts';

test('RFC 6901 JSON Pointer reads, writes, escapes (~0/~1), and deletes immutably', () => {
  const base = { story: { title: 'Initial', 'a/b': 1, 'x~y': 2 }, items: ['a', 'b'] };
  assert.equal(resolvePointer(base, '/story/title'), 'Initial');
  assert.equal(resolvePointer(base, '/story/a~1b'), 1);
  assert.equal(resolvePointer(base, '/story/x~0y'), 2);
  assert.equal(resolvePointer(base, '/items/1'), 'b');

  const updated = setPointer(base, '/story/title', 'Updated');
  assert.equal(resolvePointer(updated, '/story/title'), 'Updated');
  assert.equal(resolvePointer(base, '/story/title'), 'Initial');

  const deleted = deletePointer(updated, '/items/0');
  assert.deepEqual(deleted.items, ['b']);

  // Prototype-pollution & inherited property reads are strictly blocked
  assert.equal(resolvePointer(base, '/toString'), undefined);
  assert.equal(resolvePointer(base, '/__proto__/polluted'), undefined);
  const safeSet = setPointer(base, '/__proto__/polluted', true);
  assert.equal(({} as Record<string, unknown>).polluted, undefined);
  assert.equal(resolvePointer(safeSet, '/story/title'), 'Initial');
  deletePointer(base, '/constructor/prototype');
});

test('A2uiStore streams JSONL lifecycle, @path reactivity, @call functions, ChildList templates, and cycle safety', () => {
  const store = new A2uiStore({
    formatClaims: (args) => `${String(args.count ?? 0)} claims verified`,
  });

  const jsonl = [
    JSON.stringify({
      type: 'createSurface',
      surfaceId: 'feed-1',
      catalogId: 'test/editorial-v1',
      rootId: 'root',
      dataModel: {
        banner: { status: 'Cross-checking primary sources...' },
        stories: [
          { title: 'Alpha Brief', count: 3 },
          { title: 'Beta Brief', count: 7 },
        ],
      },
    }),
    JSON.stringify({
      updateComponents: {
        surfaceId: 'feed-1',
        components: [
          { id: 'root', component: 'Stack', children: ['banner', 'list'] },
          {
            id: 'banner',
            component: 'Banner',
            props: { statusText: { path: '/banner/status' }, accentHex: '#ff0000' },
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

  assert.equal(parseA2uiJsonl(jsonl).length, 2);
  store.applyJsonl(jsonl);

  const tree = store.resolveTree('feed-1');
  assert.ok(tree);
  assert.equal(tree.children.length, 2);
  assert.equal(tree.children[0]?.props.statusText, 'Cross-checking primary sources...');
  const listNode = tree.children[1];
  assert.equal(listNode?.children.length, 2);
  assert.equal(listNode?.children[0]?.props.title, 'Alpha Brief');
  assert.equal(listNode?.children[1]?.props.subtitle, '7 claims verified');

  // Reactive updateDataModel patch updates resolved tree immediately
  store.apply({
    type: 'updateDataModel',
    surfaceId: 'feed-1',
    path: '/banner/status',
    value: 'Ready — 10 claims linked',
  });
  assert.equal(
    store.resolveTree('feed-1')?.children[0]?.props.statusText,
    'Ready — 10 claims linked',
  );

  // Plain-text fallback captures hierarchy cleanly
  const text = renderSurfacePlainText(store, 'feed-1');
  assert.match(text, /Ready — 10 claims linked/);
  assert.match(text, /Alpha Brief/);

  // Cycle guard prevents infinite recursion on malformed adjacency lists
  store.apply({
    type: 'updateComponents',
    surfaceId: 'feed-1',
    components: [{ id: 'root', component: 'Stack', children: ['root'] }],
  });
  assert.deepEqual(store.resolveTree('feed-1')?.children, []);

  // deleteSurface cleans up completely
  store.apply({ type: 'deleteSurface', surfaceId: 'feed-1' });
  assert.equal(store.resolveTree('feed-1'), null);
});

test('A2uiSurface enforces curated allowlist, host-injected props, userAction, and plain-text fallback', () => {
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
    hiddenPropsByComponent: {
      Banner: ['accentHex', 'groundHex'],
    },
    injectHostProps: (name, _props, theme) =>
      name === 'Banner'
        ? { accentHex: theme.accentHex, groundHex: theme.groundHex }
        : {},
    components: {
      Stack: ({ children }) => React.createElement('section', null, children),
      Box: ({ children }) => React.createElement('div', null, children),
      ChipOnlyInBar: ({ props }) => React.createElement('span', null, String(props.label ?? '')),
      Banner: ({ props, emitAction }) => {
        // Trigger action synchronously in test helper to prove wiring
        if (props.autoTrigger) emitAction('inspectBanner', { status: props.statusText });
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
  store.apply({
    type: 'createSurface',
    surfaceId: 's1',
    catalogId: 'test/curated-v1',
  });
  store.apply({
    type: 'updateComponents',
    surfaceId: 's1',
    components: [
      { id: 'root', component: 'Stack', children: ['b1', 'u1', 'bad-parent-box'] },
      { id: 'bad-parent-box', component: 'Box', children: ['disallowed-chip'] },
      { id: 'disallowed-chip', component: 'ChipOnlyInBar', props: { label: 'Misplaced Chip' } },
      {
        id: 'b1',
        component: 'Banner',
        props: {
          statusText: 'Synthesizing',
          // Malicious/hallucinated LLM theme props must be stripped and replaced by host theme!
          accentHex: '#ff00ff',
          groundHex: '#00ff00',
          autoTrigger: true,
        },
      },
      {
        id: 'u1',
        component: 'UnregisteredRawWidget',
        props: { title: 'Fallback Content' },
      },
    ],
  });

  const html = renderToStaticMarkup(
    React.createElement(A2uiSurface<HostTheme>, {
      surfaceId: 's1',
      store,
      catalog,
      hostContext: { accentHex: '#2563eb', groundHex: '#f8fafc' },
      onUserAction: (ev) => actions.push(ev),
    }),
  );

  // Host-injected OKLCH colors win over LLM-supplied hex values
  assert.match(html, /data-accent="#2563eb"/);
  assert.match(html, /data-ground="#f8fafc"/);
  assert.doesNotMatch(html, /#ff00ff/);
  // Unregistered component & disallowed parent placement degrade cleanly to plain-text fallback
  assert.match(html, /data-a2ui-fallback="UnregisteredRawWidget"/);
  assert.match(html, /Fallback Content/);
  assert.match(html, /data-a2ui-fallback="ChipOnlyInBar"/);
  assert.match(html, /data-a2ui-fallback-reason="disallowed-parent"/);
  // UserAction dispatched cleanly
  assert.equal(actions.length, 1);
  assert.equal(actions[0]?.action, 'inspectBanner');
  assert.equal(actions[0]?.componentId, 'b1');

  // Explicit plainTextFallback mode renders pure text
  const plainHtml = renderToStaticMarkup(
    React.createElement(A2uiSurface<HostTheme>, {
      surfaceId: 's1',
      store,
      catalog,
      hostContext: { accentHex: '#2563eb', groundHex: '#f8fafc' },
      plainTextFallback: true,
    }),
  );
  assert.match(plainHtml, /data-a2ui-mode="plain-text"/);
  assert.match(plainHtml, /Synthesizing/);
});

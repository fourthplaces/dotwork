import assert from 'node:assert/strict';
import test from 'node:test';

import { A2uiStore, renderSurfacePlainText } from '@fourthplaces/a2ui';
import { renderA2uiSurfaceToStaticMarkup } from '@fourthplaces/a2ui/server';
import {
  PRISM_A2UI_ALLOWLIST,
  PRISM_OKLCH_THEMES,
  createPrismCatalogAdapter,
} from './prismCatalog.tsx';

test('Prism curated A2UI v1.0 catalog renders streaming JSONL with host-injected OKLCH theming', () => {
  const store = new A2uiStore();
  const catalog = createPrismCatalogAdapter();
  assert.deepEqual(catalog.allowlist, [...PRISM_A2UI_ALLOWLIST]);

  store.applyJsonl(
    [
      JSON.stringify({
        type: 'createSurface',
        surfaceId: 'prism-briefing',
        catalogId: 'prism/editorial-v1',
        rootId: 'root',
        dataModel: {
          status: 'Triangulating 14 claims across 4 sources…',
          stories: [
            {
              title: 'Solid-state battery yield crosses 92% pilot threshold',
              summary: 'Independent pilot line reports sub-8% scrap rate on 40Ah cells.',
              source: 'Materials Wire',
              timestamp: '8m',
              claimCount: 6,
              saved: true,
            },
          ],
        },
      }),
      JSON.stringify({
        type: 'updateComponents',
        surfaceId: 'prism-briefing',
        components: [
          {
            id: 'root',
            component: 'Stack',
            props: { gap: 'not-a-number' },
            children: ['thinking', 'chips', 'stories', 'callout', 'gate', 'composer', 'viz'],
          },
          {
            id: 'thinking',
            component: 'AgentThinkingBanner',
            props: {
              statusText: { path: '/status' },
              active: true,
              // Attempted LLM override of host-injected theme props must be stripped!
              accentHex: '#ff00aa',
              groundHex: '#00ffaa',
            },
          },
          {
            id: 'chips',
            component: 'Stack',
            props: { direction: 'row', gap: 8 },
            children: ['chip-all', 'chip-energy'],
          },
          {
            id: 'chip-all',
            component: 'FilterChip',
            props: { label: 'All', count: 14, selected: true, size: 'sm' },
          },
          {
            id: 'chip-energy',
            component: 'FilterChip',
            props: { label: 'Energy', count: 6, selected: false, size: 'sm' },
          },
          {
            id: 'stories',
            component: 'Stack',
            children: { path: '/stories', componentId: 'story-tpl' },
          },
          {
            id: 'story-tpl',
            component: 'FeedStoryCard',
            props: {
              title: { path: 'title' },
              summary: { path: 'summary' },
              source: { path: 'source' },
              timestamp: { path: 'timestamp' },
              claimCount: { path: 'claimCount' },
              saved: { path: 'saved' },
            },
          },
          {
            id: 'callout',
            component: 'StoryCallout',
            props: {
              eyebrow: 'FIELD NOTE',
              heading: 'Verify cathode supplier',
              notePlaceholder: 'Add analyst note…',
              noteText: 'Check Q3 pilot yield audit',
              actionLabel: 'Save Note',
            },
          },
          {
            id: 'gate',
            component: 'ConfirmGate',
            props: {
              title: 'Publish briefing to team digest?',
              summary: 'Includes 6 verified claims and 1 field note.',
              confirmLabel: 'Publish',
              cancelLabel: 'Dismiss',
              actionId: 'publish-digest',
            },
          },
          {
            id: 'composer',
            component: 'AskComposerBar',
            props: { prompt: 'Compare pilot yields', placeholder: 'Ask a follow-up…', thinking: false },
          },
          {
            id: 'viz',
            component: 'DotworkSurface',
            props: { bundle: 'agent-thinking', accentHex: '#deadbe' },
          },
        ],
      }),
    ].join('\n'),
  );

  // Render under Light Paper+Cobalt OKLCH theme
  const lightHtml = renderA2uiSurfaceToStaticMarkup({
    surfaceId: 'prism-briefing',
    store,
    catalog,
    hostContext: PRISM_OKLCH_THEMES.paperCobaltLight!,
  });
  assert.match(lightHtml, /data-a2ui-catalog="prism\/editorial-v1"/);
  assert.match(lightHtml, /data-accent-hex="#2563eb"/);
  assert.match(lightHtml, /data-ground-hex="#faf8f5"/);
  assert.doesNotMatch(lightHtml, /#ff00aa/);
  assert.doesNotMatch(lightHtml, /#deadbe/);
  assert.doesNotMatch(lightHtml, /NaN/);
  assert.match(lightHtml, /Solid-state battery yield crosses 92% pilot threshold/);
  assert.match(lightHtml, /Dismiss/);
  assert.match(lightHtml, /data-prism-escape-hatch="DotworkSurface"/);

  // Switch host theme to Dark Slate+Amber OKLCH without touching A2UI payload!
  const darkHtml = renderA2uiSurfaceToStaticMarkup({
    surfaceId: 'prism-briefing',
    store,
    catalog,
    hostContext: PRISM_OKLCH_THEMES.slateAmberDark!,
  });
  assert.match(darkHtml, /data-accent-hex="#f59e0b"/);
  assert.match(darkHtml, /data-ground-hex="#13161f"/);
  assert.match(darkHtml, /data-oklch-theme="slate-amber-dark"/);

  // Plain-text fallback captures complete briefing cleanly
  const plain = renderSurfacePlainText(store, 'prism-briefing');
  assert.match(plain, /Triangulating 14 claims/);
  assert.match(plain, /Solid-state battery yield/);
});

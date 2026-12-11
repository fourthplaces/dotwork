/**
 * Layer 2 Curated Prism UI A2UI v1.0 Catalog Adapter (`prism/editorial-v1`).
 *
 * Lives strictly OUTSIDE Paperclip core and `@fourthplaces/a2ui`:
 * - Exposes a taste-locked two-tier catalog:
 *   - Tier 1 (6 high-level semantic blocks): `FeedStoryCard`, `FilterChip`, `StoryCallout`,
 *     `AskComposerBar`, `AgentThinkingBanner`, `ConfirmGate`
 *   - Tier 2 (4 restrained layout primitives + 1 escape hatch): `Stack`, `Grid`, `Section`,
 *     `Tabs`, `DotworkSurface`
 * - Enforces structural placement (`allowedParents`, `allowedChildren` leaf guards) and explicit
 *   user-callable `functions`.
 * - Hides host-injected OKLCH theme props (`accentHex`, `groundHex`) from LLM payloads and
 *   injects them reactively from the host's active Prism 12x12 OKLCH theme environment.
 */

import {
  createCuratedCatalogAdapter,
  h,
  type CuratedCatalogAdapter,
} from '@fourthplaces/a2ui';

export interface PrismOklchTheme {
  id: string;
  pageName: string;
  accentName: string;
  mode: 'light' | 'dark';
  pageBg: string;
  blockBg: string;
  text: string;
  textSecondary: string;
  borderSubtle: string;
  accentHex: string;
  groundHex: string;
}

export const PRISM_OKLCH_THEMES: Record<string, PrismOklchTheme> = {
  paperCobaltLight: {
    id: 'paper-cobalt-light',
    pageName: 'Paper',
    accentName: 'Cobalt',
    mode: 'light',
    pageBg: 'oklch(0.985 0.004 85)',
    blockBg: 'oklch(0.965 0.006 85)',
    text: 'oklch(0.205 0.012 260)',
    textSecondary: 'oklch(0.45 0.014 260)',
    borderSubtle: 'oklch(0.88 0.008 85)',
    accentHex: '#2563eb',
    groundHex: '#faf8f5',
  },
  slateAmberDark: {
    id: 'slate-amber-dark',
    pageName: 'Slate',
    accentName: 'Amber',
    mode: 'dark',
    pageBg: 'oklch(0.17 0.012 255)',
    blockBg: 'oklch(0.22 0.014 255)',
    text: 'oklch(0.95 0.006 85)',
    textSecondary: 'oklch(0.72 0.01 255)',
    borderSubtle: 'oklch(0.32 0.014 255)',
    accentHex: '#f59e0b',
    groundHex: '#13161f',
  },
};

export const PRISM_A2UI_ALLOWLIST = [
  // Tier 1: High-level semantic Prism / calm editorial blocks
  'FeedStoryCard',
  'FilterChip',
  'StoryCallout',
  'AskComposerBar',
  'AgentThinkingBanner',
  'ConfirmGate',
  // Tier 2: Restrained layout primitives + 1 sandboxed escape hatch
  'Stack',
  'Grid',
  'Section',
  'Tabs',
  'DotworkSurface',
] as const;

export const PRISM_A2UI_HIDDEN_PROPS: Record<string, string[]> = {
  AgentThinkingBanner: ['accentHex', 'groundHex'],
  DotworkSurface: ['accentHex', 'groundHex'],
};

function safeText(raw: unknown, fallback = ''): string {
  if (typeof raw === 'string') return raw;
  if (typeof raw === 'number' || typeof raw === 'boolean') return String(raw);
  return fallback;
}

function clampFiniteInt(raw: unknown, fallback: number, min: number, max: number): number {
  if (typeof raw === 'number') {
    if (!Number.isFinite(raw)) return fallback;
    return Math.max(min, Math.min(max, Math.round(raw)));
  }
  if (typeof raw === 'string' && raw.trim().length > 0) {
    const n = Number(raw);
    if (Number.isFinite(n)) {
      return Math.max(min, Math.min(max, Math.round(n)));
    }
  }
  return fallback;
}

export function createPrismCatalogAdapter(): CuratedCatalogAdapter<PrismOklchTheme> {
  return createCuratedCatalogAdapter<PrismOklchTheme>({
    catalogId: 'prism/editorial-v1',
    hiddenPropsByComponent: PRISM_A2UI_HIDDEN_PROPS,
    allowedParents: {
      FilterChip: ['Stack', 'Section', 'Tabs'],
    },
    allowedChildren: {
      FeedStoryCard: [],
      FilterChip: [],
      StoryCallout: [],
      AskComposerBar: [],
      AgentThinkingBanner: [],
      ConfirmGate: [],
      DotworkSurface: [],
    },
    functions: {
      bookmarkStory: { allowedCallers: ['user'], requiresUserActivation: true },
      selectFilter: { allowedCallers: ['user'], requiresUserActivation: true },
      submitNote: { allowedCallers: ['user'], requiresUserActivation: true },
      submitPrompt: { allowedCallers: ['user'], requiresUserActivation: true },
      confirmAction: { allowedCallers: ['user'], requiresUserActivation: true },
      selectTab: { allowedCallers: ['user'], requiresUserActivation: true },
    },
    injectHostProps: (componentName, _props, theme) => {
      if (componentName === 'AgentThinkingBanner' || componentName === 'DotworkSurface') {
        return {
          accentHex: theme.accentHex,
          groundHex: theme.groundHex,
        };
      }
      return {};
    },
    components: {
      // ── Tier 1: High-level semantic blocks ────────────────────────────
      FeedStoryCard: ({ id, instanceKey, props, hostContext, emitAction }) =>
        h(
          'article',
          {
            'data-prism-component': 'FeedStoryCard',
            'data-node-id': id,
            'data-instance-key': instanceKey,
            'data-saved': String(Boolean(props.saved)),
            style: {
              background: hostContext.blockBg,
              color: hostContext.text,
              border: `1px solid ${hostContext.borderSubtle}`,
              borderRadius: '14px',
              padding: '16px',
            },
          },
          h(
            'div',
            { style: { color: hostContext.accentHex, fontSize: '12px', fontWeight: 600 } },
            `${safeText(props.source)} · ${safeText(props.timestamp)}`,
          ),
          h('h3', { style: { margin: '6px 0' } }, safeText(props.title)),
          h(
            'p',
            { style: { color: hostContext.textSecondary, margin: '0 0 8px' } },
            safeText(props.summary),
          ),
          h(
            'button',
            {
              type: 'button',
              onClick: () =>
                emitAction('bookmarkStory', {
                  storyId: safeText(props.storyId, instanceKey),
                  instanceKey,
                  saved: !props.saved,
                }),
            },
            `${safeText(props.claimCount, '0')} claims · ${props.saved ? 'Saved' : 'Save'}`,
          ),
        ),

      FilterChip: ({ id, instanceKey, props, hostContext, emitAction }) =>
        h(
          'button',
          {
            type: 'button',
            'data-prism-component': 'FilterChip',
            'data-selected': String(Boolean(props.selected)),
            'data-size': safeText(props.size, 'md'),
            style: {
              borderRadius: '999px',
              border: `1px solid ${props.selected ? hostContext.accentHex : hostContext.borderSubtle}`,
              color: props.selected ? hostContext.accentHex : hostContext.text,
              background: hostContext.blockBg,
              padding: props.size === 'sm' ? '4px 10px' : '6px 14px',
            },
            onClick: () =>
              emitAction('selectFilter', {
                chipId: id,
                instanceKey,
                label: safeText(props.label),
              }),
          },
          `${safeText(props.label)} (${safeText(props.count, '0')})`,
        ),

      StoryCallout: ({ id, props, hostContext, emitAction }) => {
        const noteVal = safeText(props.noteText);
        return h(
          'aside',
          {
            'data-prism-component': 'StoryCallout',
            style: {
              background: hostContext.blockBg,
              borderLeft: `3px solid ${hostContext.accentHex}`,
              padding: '14px 16px',
              borderRadius: '10px',
            },
          },
          h('div', { style: { fontSize: '11px' } }, safeText(props.eyebrow)),
          h('strong', null, safeText(props.heading)),
          h('input', {
            type: 'text',
            value: noteVal,
            placeholder: safeText(props.notePlaceholder, 'Add note…'),
            onChange: (e: { target: { value: string } }) =>
              emitAction('submitNote', { calloutId: id, note: e.target.value, draft: true }),
          }),
          h(
            'button',
            {
              type: 'button',
              onClick: () => emitAction('submitNote', { calloutId: id, note: noteVal }),
            },
            safeText(props.actionLabel, 'Save Note'),
          ),
        );
      },

      AskComposerBar: ({ id, props, hostContext, emitAction }) =>
        h(
          'form',
          {
            'data-prism-component': 'AskComposerBar',
            'data-thinking': String(Boolean(props.thinking)),
            style: {
              display: 'flex',
              gap: '8px',
              background: hostContext.blockBg,
              border: `1px solid ${hostContext.borderSubtle}`,
              borderRadius: '999px',
              padding: '8px 14px',
            },
            onSubmit: (e: { preventDefault: () => void }) => {
              e.preventDefault();
              emitAction('submitPrompt', { composerId: id, prompt: safeText(props.prompt) });
            },
          },
          h('input', {
            type: 'text',
            value: safeText(props.prompt),
            placeholder: safeText(props.placeholder, 'Ask Prism...'),
            onChange: (e: { target: { value: string } }) =>
              emitAction('submitPrompt', { composerId: id, prompt: e.target.value, draft: true }),
          }),
          h('button', { type: 'submit' }, props.thinking ? 'Thinking…' : 'Ask'),
        ),

      AgentThinkingBanner: ({ props, hostContext }) =>
        h(
          'div',
          {
            'data-prism-component': 'AgentThinkingBanner',
            'data-active': String(Boolean(props.active)),
            'data-accent-hex': safeText(props.accentHex),
            'data-ground-hex': safeText(props.groundHex),
            'data-oklch-theme': hostContext.id,
            style: {
              background: safeText(props.groundHex),
              color: hostContext.text,
              border: `1px solid ${safeText(props.accentHex)}`,
              borderRadius: '12px',
              padding: '10px 14px',
            },
          },
          safeText(props.statusText),
        ),

      ConfirmGate: ({ id, props, hostContext, emitAction }) =>
        h(
          'div',
          {
            'data-prism-component': 'ConfirmGate',
            style: {
              background: hostContext.blockBg,
              border: `1px solid ${hostContext.accentHex}`,
              borderRadius: '12px',
              padding: '14px',
            },
          },
          h('strong', null, safeText(props.title, 'Confirm action')),
          h('p', null, safeText(props.summary)),
          h(
            'div',
            { style: { display: 'flex', gap: '8px' } },
            h(
              'button',
              {
                type: 'button',
                onClick: () =>
                  emitAction('confirmAction', {
                    gateId: id,
                    actionId: props.actionId,
                    approved: true,
                  }),
              },
              safeText(props.confirmLabel, 'Approve'),
            ),
            h(
              'button',
              {
                type: 'button',
                onClick: () =>
                  emitAction('confirmAction', {
                    gateId: id,
                    actionId: props.actionId,
                    approved: false,
                  }),
              },
              safeText(props.cancelLabel, 'Cancel'),
            ),
          ),
        ),

      // ── Tier 2: Restrained layout primitives + 1 escape hatch ─────────
      Stack: ({ props, children }) =>
        h(
          'div',
          {
            'data-prism-layout': 'Stack',
            style: {
              display: 'flex',
              flexDirection: props.direction === 'row' ? 'row' : 'column',
              gap: `${clampFiniteInt(props.gap, 12, 0, 64)}px`,
            },
          },
          children,
        ),

      Grid: ({ props, children }) =>
        h(
          'div',
          {
            'data-prism-layout': 'Grid',
            style: {
              display: 'grid',
              gridTemplateColumns: `repeat(${clampFiniteInt(props.columns, 2, 1, 6)}, minmax(0, 1fr))`,
              gap: `${clampFiniteInt(props.gap, 12, 0, 64)}px`,
            },
          },
          children,
        ),

      Section: ({ props, children }) => {
        const title = safeText(props.title);
        return h(
          'section',
          { 'data-prism-layout': 'Section' },
          title ? h('h2', null, title) : null,
          children,
        );
      },

      Tabs: ({ id, props, children, emitAction }) => {
        const tabs = Array.isArray(props.tabs) ? props.tabs.map((t) => safeText(t)) : [];
        const activeTab = safeText(props.activeTab, tabs[0] ?? '');
        return h(
          'div',
          { 'data-prism-layout': 'Tabs', 'data-active-tab': activeTab },
          tabs.length > 0
            ? h(
                'div',
                { role: 'tablist', style: { display: 'flex', gap: '8px' } },
                tabs.map((tab, idx) =>
                  h(
                    'button',
                    {
                      key: `${tab}#${idx}`,
                      type: 'button',
                      role: 'tab',
                      'aria-selected': String(tab === activeTab),
                      onClick: () => emitAction('selectTab', { tabsId: id, tab }),
                    },
                    tab,
                  ),
                ),
              )
            : null,
          children,
        );
      },

      DotworkSurface: ({ props, hostContext }) =>
        h('div', {
          'data-prism-escape-hatch': 'DotworkSurface',
          'data-bundle': safeText(props.bundle),
          'data-accent-hex': safeText(props.accentHex),
          'data-ground-hex': safeText(props.groundHex),
          'data-fallback': 'metal,webgpu,webgl2,static-svg,calm',
          'data-theme': hostContext.id,
        }),
    },
  });
}

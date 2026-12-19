import type { AiStandardSwitchKey, AiStandardsConfig, QuickFindItem } from '@dotwork/ui/models';
import type { QuickFindKernel } from '../kernels.ts';
import {
  defineQuickFindPure,
  type QfChildFileItem,
  type QfExportItem,
  type QfPreviewView,
  type QfPropGroupRow,
  type QfPropTokenRow,
  type QfRow,
  type QfSwitchRow,
  type QuickFindFlowData,
} from './quickFind.gen.ts';

function isCssColor(value?: string | null): boolean {
  if (!value) return false;
  const v = value.trim().toLowerCase();
  return (
    v.startsWith('#') ||
    v.startsWith('rgb(') ||
    v.startsWith('rgba(') ||
    v.startsWith('hsl(') ||
    v.startsWith('hsla(') ||
    v.startsWith('oklch(')
  );
}

function computeSwatchContrast(
  rawColor: string | undefined,
  isLightTheme: boolean,
  kernel: QuickFindKernel,
): { fg: string; fgMuted: string; badgeBg: string; contrastLabel: string } {
  const parsed = rawColor ? kernel.parseCssColor(rawColor) : null;
  if (!parsed) {
    return {
      fg: isLightTheme ? '#11151a' : '#ffffff',
      fgMuted: isLightTheme ? 'rgba(17, 21, 26, 0.72)' : 'rgba(255, 255, 255, 0.78)',
      badgeBg: isLightTheme ? 'rgba(255, 255, 255, 0.36)' : 'rgba(0, 0, 0, 0.22)',
      contrastLabel: '—',
    };
  }
  const bg = isLightTheme ? { r: 245, g: 246, b: 248, a: 1 } : { r: 20, g: 23, b: 28, a: 1 };
  const composited = {
    r: parsed.r * parsed.a + bg.r * (1 - parsed.a),
    g: parsed.g * parsed.a + bg.g * (1 - parsed.a),
    b: parsed.b * parsed.a + bg.b * (1 - parsed.a),
    a: 1,
  };
  const onWhite = kernel.wcagContrastRatio(composited, { r: 255, g: 255, b: 255, a: 1 });
  const onInk = kernel.wcagContrastRatio(composited, { r: 17, g: 21, b: 26, a: 1 });
  const useLightText = onWhite >= onInk;
  const ratio = Math.max(onWhite, onInk);
  const alphaPct = Math.round(parsed.a * 100);
  return {
    fg: useLightText ? '#ffffff' : '#11151a',
    fgMuted: useLightText ? 'rgba(255, 255, 255, 0.78)' : 'rgba(17, 21, 26, 0.72)',
    badgeBg: useLightText ? 'rgba(0, 0, 0, 0.22)' : 'rgba(255, 255, 255, 0.36)',
    contrastLabel: parsed.a < 0.98 ? `${alphaPct}% · ${ratio.toFixed(1)}:1` : `${ratio.toFixed(1)}:1`,
  };
}

interface SectionBucket {
  id: string;
  title: string;
  items: QuickFindItem[];
}

interface RankedCache {
  items: ReadonlyArray<QuickFindItem> | null;
  query: string;
  sections: SectionBucket[];
  flat: QuickFindItem[];
}

function computeSections(
  items: ReadonlyArray<QuickFindItem>,
  query: string,
  kernel: QuickFindKernel,
): SectionBucket[] {
  const scored = kernel.rankItems(items, query);
  const commands = scored.filter((i) => i.kind === 'command').slice(0, query.trim() ? 10 : 4);
  const components = scored.filter((i) => i.kind === 'component').slice(0, 14);
  const foldersAndFiles = scored
    .filter((i) => i.kind === 'folder' || i.kind === 'file')
    .slice(0, 14);
  const tokens = scored.filter((i) => i.kind === 'token').slice(0, 14);

  const out: SectionBucket[] = [];
  if (query.trim() && commands.length > 0) {
    out.push({ id: 'commands', title: 'AI STANDARDS & COMMANDS', items: commands });
  }
  if (components.length > 0) out.push({ id: 'components', title: 'COMPONENTS', items: components });
  if (foldersAndFiles.length > 0) {
    out.push({ id: 'files', title: 'FOLDERS & FILES', items: foldersAndFiles });
  }
  if (tokens.length > 0) out.push({ id: 'tokens', title: 'TOKENS', items: tokens });
  if (!query.trim() && commands.length > 0) {
    out.push({ id: 'commands', title: 'AI STANDARDS & COMMANDS', items: commands });
  }
  return out;
}

function canUseItemKind(item: QuickFindItem | null, hostCanUse: boolean): boolean {
  return Boolean(hostCanUse && item && (item.kind === 'component' || item.kind === 'token'));
}

function patchStandards(
  data: QuickFindFlowData,
  partial: Partial<AiStandardsConfig>,
  kernel: QuickFindKernel,
) {
  const cur = data.standards ?? kernel.defaultStandards;
  const nextStandards: AiStandardsConfig = { ...cur, ...partial };
  data.standards = nextStandards;
  data.emitStandards = nextStandards;
}

function emptyPreview(kind: QfPreviewView['kind']): QfPreviewView {
  return {
    kind,
    itemId: '',
    targetId: 'html',
    previewKey: '',
    name: '',
    path: '',
    usageLabel: '',
    previewImageUrl: '',
    hasPreviewImage: false,
    canUse: false,
    targetBadge: '',
    hasTarget: false,
    exportsHeading: 'EXPORTS · 0',
    exports: [],
    countBadge: '0 files',
    children: [],
    tokenValue: '',
    contrastLabel: '',
    swatchBg: 'transparent',
    swatchFg: '#ffffff',
    swatchFgMuted: 'rgba(255,255,255,0.75)',
    swatchBadgeBg: 'rgba(0,0,0,0.2)',
    statusBadge: '',
    hasBadge: false,
    statusActive: false,
    description: '',
    snippet: '',
    hasSnippet: false,
    hintText: 'Press ↵ to run',
    promptText: '',
    buttonLabel: 'Send to AI Designer',
    standardsTitle: 'AI Standards',
    syncLabel: 'AI Auto',
    tomlText: '',
    tomlBtnLabel: 'View TOML',
    postureFreeform: false,
    postureCrafted: true,
    postureStrict: false,
    readOff: false,
    readAa: false,
    readAaPlus: true,
    readAaa: false,
    showToml: false,
    showPosture: true,
    hasHiddenStandards: false,
    switches: [],
    propHeading: 'Paperclip & CSS Properties',
    propGroups: [],
    propTokens: [],
  };
}

export function createQuickFindPure(kernel: QuickFindKernel) {
  // Memoize workspace-wide ranking per `(items, query)` so hovering/stepping never re-ranks!
  const cache: RankedCache = { items: null, query: '', sections: [], flat: [] };

  const resolveActiveItem = (
    data: QuickFindFlowData,
  ): {
    sections: SectionBucket[];
    flat: QuickFindItem[];
    active: QuickFindItem | null;
    activeIdx: number;
  } => {
    if (cache.items !== data.items || cache.query !== data.query) {
      cache.items = data.items;
      cache.query = data.query;
      cache.sections = computeSections(data.items, data.query, kernel);
      cache.flat = cache.sections.flatMap((s) => s.items);
    }
    const { sections, flat } = cache;
    if (flat.length === 0) return { sections, flat, active: null, activeIdx: -1 };
    let idx = data.activeItemId ? flat.findIndex((i) => i.id === data.activeItemId) : -1;
    if (idx < 0) idx = 0;
    return { sections, flat, active: flat[idx] ?? null, activeIdx: idx };
  };

  const applySynced = (
    ev: {
      readonly items: ReadonlyArray<QuickFindItem>;
      readonly standards: AiStandardsConfig;
      readonly tomlSnippet: string | null;
      readonly saving: boolean;
      readonly syncedToDisk: boolean;
      readonly isLightTheme: boolean;
      readonly canUse: boolean;
      readonly initialQuery: string | null;
      readonly previewRevision: number;
      readonly previewProviderEpoch: number;
      readonly defaultTargetId: string;
    },
    data: QuickFindFlowData,
  ) => {
    data.items = ev.items;
    data.standards = ev.standards;
    data.tomlSnippet = ev.tomlSnippet;
    data.saving = ev.saving;
    data.syncedToDisk = ev.syncedToDisk;
    data.isLightTheme = ev.isLightTheme;
    data.canUse = ev.canUse;
    data.previewRevision = ev.previewRevision;
    data.previewProviderEpoch = ev.previewProviderEpoch;
    data.defaultTargetId = ev.defaultTargetId || 'html';
    if (!data.initialized) {
      data.initialized = true;
      data.query = ev.initialQuery ?? '';
      const { flat } = resolveActiveItem(data);
      data.activeItemId = flat[0]?.id ?? '';
    } else {
      const { active } = resolveActiveItem(data);
      data.activeItemId = active?.id ?? '';
    }
  };

  const jumpToSettings = (data: QuickFindFlowData) => {
    data.query = 'AI Standards';
    const { flat } = resolveActiveItem(data);
    const stdItem = flat.find((i) => i.id === 'cmd:project-settings');
    data.activeItemId = stdItem?.id ?? flat[0]?.id ?? '';
  };

  return defineQuickFindPure({
    flow: {
      search: {
        synced(_st, ev, data) {
          applySynced(ev, data);
        },
        queryChanged(_st, ev, data) {
          data.query = ev.value;
          const { flat } = resolveActiveItem(data);
          data.activeItemId = flat[0]?.id ?? '';
        },
        closed(_st, _ev, next) {
          return next.stay();
        },
        settingsShortcutPressed(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data);
          if (active?.id === 'cmd:project-settings') {
            return next.closing();
          }
          jumpToSettings(data);
          return next.stay();
        },
        dragStateChanged(_st, ev, data) {
          data.dragging = ev.dragging;
        },
        dragEnded(_st, _ev, next, data) {
          data.dragging = false;
          return next.closing();
        },
        movedNext(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data);
          if (flat.length === 0) return;
          const nextIdx = (activeIdx + 1) % flat.length;
          data.activeItemId = flat[nextIdx]?.id ?? '';
        },
        movedPrev(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data);
          if (flat.length === 0) return;
          const prevIdx = (activeIdx - 1 + flat.length) % flat.length;
          data.activeItemId = flat[prevIdx]?.id ?? '';
        },
        hoveredItem(_st, ev, data) {
          data.activeItemId = ev.id;
        },
        selectedItem(_st, ev, next, data) {
          const item = data.items.find((i) => i.id === ev.id) ?? null;
          data.activeItemId = ev.id;
          data.emitItem = item;
          data.emitKeepOpen = Boolean(item?.keepOpenOnSelect);
          return next.stay();
        },
        usedItem(_st, ev, next, data) {
          const item = data.items.find((i) => i.id === ev.id) ?? null;
          data.activeItemId = ev.id;
          const usable = Boolean(item && canUseItemKind(item, data.canUse));
          data.emitItem = item;
          data.emitFallbackNav = !usable;
          data.emitKeepOpen = usable ? false : Boolean(item?.keepOpenOnSelect);
          return next.stay();
        },
        itemActivated(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data);
          if (!active && data.query.trim()) {
            data.emitItem = null;
            data.emitKeepOpen = true;
            return next.stay();
          }
          data.emitItem = active;
          data.emitKeepOpen = Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        itemUsed(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data);
          const usable = Boolean(active && canUseItemKind(active, data.canUse));
          data.emitItem = active;
          data.emitFallbackNav = !usable;
          data.emitKeepOpen = usable ? false : Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        askAiToggled(_st, _ev, next) {
          return next.askAi();
        },
        goToActiveSource(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data);
          data.emitItem = active;
          data.emitKeepOpen = Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        useActiveItem(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data);
          const usable = Boolean(active && canUseItemKind(active, data.canUse));
          data.emitItem = active;
          data.emitFallbackNav = !usable;
          data.emitKeepOpen = usable ? false : Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        selectFreeform(_st, _ev, next, data) {
          patchStandards(data, { posture: 'freeform' }, kernel);
          return next.stay();
        },
        selectCrafted(_st, _ev, next, data) {
          patchStandards(data, { posture: 'crafted' }, kernel);
          return next.stay();
        },
        selectStrict(_st, _ev, next, data) {
          patchStandards(data, { posture: 'strict' }, kernel);
          return next.stay();
        },
        selectReadOff(_st, _ev, next, data) {
          patchStandards(data, { readability: 'off' }, kernel);
          return next.stay();
        },
        selectReadAa(_st, _ev, next, data) {
          patchStandards(data, { readability: 'wcag-aa' }, kernel);
          return next.stay();
        },
        selectReadAaPlus(_st, _ev, next, data) {
          patchStandards(data, { readability: 'wcag-aa+apca' }, kernel);
          return next.stay();
        },
        selectReadAaa(_st, _ev, next, data) {
          patchStandards(data, { readability: 'wcag-aaa' }, kernel);
          return next.stay();
        },
        standardSwitchToggled(_st, ev, next, data) {
          const cur = data.standards ?? kernel.defaultStandards;
          const key = ev.id as AiStandardSwitchKey;
          if (key in cur && typeof cur[key] === 'boolean') {
            patchStandards(data, { [key]: !cur[key] }, kernel);
          } else {
            data.emitStandards = null;
          }
          return next.stay();
        },
        showAllStandardsPressed(_st, _ev, data) {
          data.showAllStandardsForQuery = data.query;
        },
        tomlToggled(_st, _ev, data) {
          data.showToml = !data.showToml;
        },
        openInspectorPressed(_st, _ev, next) {
          return next.stay();
        },
        selectTokenItem(_st, ev, next, data) {
          const item = data.items.find((i) => i.id === ev.id) ?? null;
          data.emitItem = item;
          data.emitKeepOpen = false;
          return next.stay();
        },
        previewImageReady(_st, ev, data) {
          const url = typeof ev.dataUrl === 'string' ? ev.dataUrl.trim() : '';
          const safeRaster =
            /^data:image\/(png|jpe?g|webp|gif|avif);base64,/i.test(url) ||
            /^https?:\/\//i.test(url) ||
            (url.startsWith('/') && !/^\/[/\\]/.test(url));
          data.previewImageKey = safeRaster ? ev.key : '';
          data.previewImageUrl = safeRaster ? url : '';
        },
      },
      askAi: {
        synced(_st, ev, data) {
          applySynced(ev, data);
        },
        queryChanged(_st, ev, data) {
          data.query = ev.value;
        },
        closed(_st, _ev, next) {
          return next.stay();
        },
        settingsShortcutPressed(_st, _ev, next, data) {
          jumpToSettings(data);
          return next.search();
        },
        dragStateChanged(_st, ev, data) {
          data.dragging = ev.dragging;
        },
        dragEnded(_st, _ev, next, data) {
          data.dragging = false;
          return next.closing();
        },
        askAiToggled(_st, _ev, next) {
          return next.search();
        },
        itemActivated(_st, ev, next, data) {
          data.emitPrompt = (ev.value || data.query).trim();
          return next.stay();
        },
        itemUsed(_st, ev, next, data) {
          data.emitPrompt = (ev.value || data.query).trim();
          return next.stay();
        },
        sendAiPrompt(_st, _ev, next, data) {
          data.emitPrompt = data.query.trim();
          return next.stay();
        },
      },
      closing: {
        synced(_st, ev, data) {
          applySynced(ev, data);
        },
        dragEnded(_st, _ev, data) {
          data.dragging = false;
        },
        closed() {},
      },
      properties: {
        'askAiToggled always flips between search and askAi'(before, after, ev) {
          if (ev.type !== 'askAiToggled') return true;
          return before.flow.state !== after.flow.state;
        },
      },
    },
    views: {
      ui(st, data) {
        const aiMode = st.state === 'askAi';
        const { active } = resolveActiveItem(data);
        const primaryActionLabel = aiMode
          ? 'Ask AI'
          : active?.kind === 'folder'
            ? 'Reveal folder'
            : active?.kind === 'file'
              ? 'Go to file'
              : active?.kind === 'token'
                ? 'Go to token'
                : active?.kind === 'command'
                  ? 'Run command'
                  : 'Go to definition';
        const showSecondary = !aiMode && canUseItemKind(active, data.canUse);
        const secondaryActionLabel =
          active?.kind === 'token' ? 'Apply to selection' : 'Insert instance';
        return {
          placeholder: aiMode
            ? 'Ask AI to design, refactor, or explain…'
            : 'Search components, files, tokens, commands…',
          primaryActionLabel,
          secondaryKeyLabel: '⌘↵',
          secondaryActionLabel,
          aiMode,
          dragging: data.dragging,
          showSecondary,
        };
      },
      draft(_st, data) {
        return { query: data.query };
      },
      list(_st, data) {
        const { sections, active } = resolveActiveItem(data);
        const rows: QfRow[] = [];
        for (const sec of sections) {
          rows.push({
            id: `sec:${sec.id}`,
            kind: { kind: 'section' },
            title: sec.title,
            name: '',
            subtitle: '',
            valueLabel: '',
            swatchBg: 'transparent',
            statusBadge: '',
            active: false,
            hasColor: false,
            canUse: false,
            hasBadge: false,
            statusActive: false,
          });
          for (const item of sec.items) {
            const isAct = active?.id === item.id;
            const isColor = item.kind === 'token' && isCssColor(item.tokenValue);
            rows.push({
              id: item.id,
              kind: { kind: item.kind },
              title: '',
              name: item.name,
              subtitle: item.subtitle ?? '',
              valueLabel: item.tokenValue ?? '',
              swatchBg: isColor ? item.tokenValue! : 'transparent',
              statusBadge: item.statusBadge ?? '',
              active: isAct,
              hasColor: isColor,
              canUse: canUseItemKind(item, data.canUse),
              hasBadge: Boolean(item.statusBadge),
              statusActive: Boolean(item.statusActive),
            });
          }
        }
        return { rows };
      },
      preview(st, data) {
        if (st.state === 'askAi') {
          const trimmed = data.query.trim();
          return {
            ...emptyPreview({ kind: 'ai' }),
            promptText: trimmed
              ? `"${trimmed}"`
              : 'Type a design direction, refactor, or question and press Enter to open it in the AI Designer.',
            buttonLabel: trimmed ? 'Send to AI Designer (↵)' : 'Type a prompt above…',
          };
        }
        const { active } = resolveActiveItem(data);
        if (!active) return emptyPreview({ kind: 'empty' });

        if (active.kind === 'component') {
          const usages = active.usageCount ?? 0;
          const targetId = active.target || data.defaultTargetId || 'html';
          const envKey = data.isLightTheme ? 'light' : 'dark';
          const previewKey = `${active.id}::${data.previewRevision}::${data.previewProviderEpoch}::${envKey}::${targetId}`;
          const hasImg = Boolean(data.previewImageKey === previewKey && data.previewImageUrl);
          return {
            ...emptyPreview({ kind: 'component' }),
            itemId: active.id,
            targetId,
            previewKey,
            name: active.name,
            path: active.path,
            usageLabel:
              usages > 0
                ? `${usages} usage${usages === 1 ? '' : 's'} in project`
                : 'Reusable Paperclip component',
            previewImageUrl: hasImg ? data.previewImageUrl : '',
            hasPreviewImage: hasImg,
            canUse: canUseItemKind(active, data.canUse),
          };
        }

        if (active.kind === 'file') {
          const exps: QfExportItem[] = (active.fileExports ?? []).slice(0, 6).map((e) => ({
            id: `${e.kind}:${e.name}`,
            name: e.name,
            detail: e.detail ?? '',
            isComponent: e.kind === 'component',
          }));
          return {
            ...emptyPreview({ kind: 'file' }),
            name: active.name,
            path: active.path,
            targetBadge: active.target ?? '',
            hasTarget: Boolean(active.target),
            exportsHeading: `EXPORTS · ${active.fileExports?.length ?? 0}`,
            exports: exps,
          };
        }

        if (active.kind === 'folder') {
          const kids: QfChildFileItem[] = (active.folderChildren ?? []).slice(0, 6).map((c) => ({
            id: c.path,
            name: c.name,
            countLabel: c.countLabel ?? '',
          }));
          return {
            ...emptyPreview({ kind: 'folder' }),
            name: active.name,
            path: active.path,
            countBadge: `${active.folderChildren?.length ?? 0} files`,
            children: kids,
          };
        }

        if (active.kind === 'token') {
          if (isCssColor(active.tokenValue)) {
            const sw = computeSwatchContrast(active.tokenValue, data.isLightTheme, kernel);
            return {
              ...emptyPreview({ kind: 'colorToken' }),
              name: active.name,
              path: active.path,
              tokenValue: active.tokenValue ?? '',
              contrastLabel: sw.contrastLabel,
              swatchBg: active.tokenValue ?? 'transparent',
              swatchFg: sw.fg,
              swatchFgMuted: sw.fgMuted,
              swatchBadgeBg: sw.badgeBg,
              canUse: canUseItemKind(active, data.canUse),
            };
          }
          return {
            ...emptyPreview({ kind: 'valueToken' }),
            name: active.name,
            path: active.path,
            tokenValue: active.tokenValue ?? '—',
            canUse: canUseItemKind(active, data.canUse),
          };
        }

        const isStandards =
          active.id === 'cmd:project-settings' ||
          active.id === 'cmd:a11y-standards' ||
          active.id === 'cmd:readability' ||
          active.id === 'cmd:media-scrims' ||
          active.id === 'cmd:focus-ergonomics' ||
          active.id === 'cmd:optical-craft' ||
          active.id === 'cmd:tokens-restraint' ||
          active.id === 'cmd:rtl-stress';
        if (isStandards) {
          const scope = active.id === 'cmd:a11y-standards' ? 'a11y' : 'all';
          const std = data.standards ?? kernel.defaultStandards;
          const scopedRows =
            scope === 'a11y' ? kernel.standardRows.filter((r) => r.isA11y) : kernel.standardRows;
          const showAllOverride = data.showAllStandardsForQuery === data.query;
          const { rows: filteredRows, isFiltered } = showAllOverride
            ? { rows: scopedRows, isFiltered: false }
            : kernel.filterStandardRows(scopedRows, data.query);
          const switches: QfSwitchRow[] = filteredRows.map((r) => ({
            id: r.key,
            label: r.title,
            detail: r.description,
            enabled: Boolean(std[r.key]),
          }));
          const renderedToml = data.tomlSnippet?.trim() || kernel.formatStandardsToml(std);
          return {
            ...emptyPreview({ kind: 'standards' }),
            standardsTitle: scope === 'a11y' ? 'Accessibility (a11y)' : 'AI Standards',
            syncLabel: data.saving ? 'Saving…' : data.syncedToDisk ? 'dotwork.toml' : 'AI Auto',
            tomlText: renderedToml,
            tomlBtnLabel: data.showToml ? 'Hide TOML' : 'View TOML',
            postureFreeform: std.posture === 'freeform',
            postureCrafted: std.posture === 'crafted',
            postureStrict: std.posture === 'strict',
            readOff: std.readability === 'off',
            readAa: std.readability === 'wcag-aa',
            readAaPlus: std.readability === 'wcag-aa+apca' || std.readability === 'apca',
            readAaa: std.readability === 'wcag-aaa',
            showToml: data.showToml,
            showPosture: scope === 'all',
            hasHiddenStandards: isFiltered && filteredRows.length < scopedRows.length,
            switches,
          };
        }

        if (active.id === 'cmd:toggle-properties') {
          const terms = data.query
            .trim()
            .toLowerCase()
            .split(/\s+/)
            .filter(
              (t) =>
                t &&
                t !== 'properties' &&
                t !== 'property' &&
                t !== 'props' &&
                t !== 'prop' &&
                t !== 'inspector' &&
                t !== 'styles' &&
                t !== 'style' &&
                t !== 'css' &&
                t !== 'tokens' &&
                t !== 'token',
            );
          const groups: QfPropGroupRow[] = kernel.propertyGroups
            .filter((g) => {
              if (terms.length === 0) return true;
              const hay = `${g.title} ${g.props.join(' ')}`.toLowerCase();
              return terms.every((t) => hay.includes(t));
            })
            .map((g) => ({
              id: g.title,
              title: g.title,
              keywords: g.props.join(' · '),
            }));
          const propTokens: QfPropTokenRow[] = data.items
            .filter((i) => {
              if (i.kind !== 'token') return false;
              if (terms.length === 0) return true;
              const hay = `${i.name} ${i.tokenValue ?? ''} ${i.path}`.toLowerCase();
              return terms.every((t) => hay.includes(t));
            })
            .slice(0, 12)
            .map((t) => {
              const isColor = isCssColor(t.tokenValue);
              return {
                id: t.id,
                name: t.name,
                valueLabel: t.tokenValue ?? '',
                swatchBg: isColor ? t.tokenValue! : 'transparent',
                hasColor: isColor,
              };
            });
          return {
            ...emptyPreview({ kind: 'properties' }),
            propHeading: 'Paperclip & CSS Properties',
            propGroups: groups.length > 0 ? groups : kernel.propertyGroups.map((g) => ({
              id: g.title,
              title: g.title,
              keywords: g.props.join(' · '),
            })),
            propTokens,
          };
        }

        return {
          ...emptyPreview({ kind: 'command' }),
          name: active.name,
          statusBadge: active.statusBadge ?? '',
          hasBadge: Boolean(active.statusBadge),
          statusActive: Boolean(active.statusActive),
          description: active.description ?? '',
          snippet: active.tokenValue ?? '',
          hasSnippet: Boolean(active.tokenValue),
          hintText: active.keepOpenOnSelect ? 'Press ↵ to cycle or toggle' : 'Press ↵ to run',
        };
      },
    },
  });
}

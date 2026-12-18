import type { AiStandardSwitchKey, AiStandardsConfig, QuickFindItem } from '@dotwork/ui/models';
import type { QuickFindKernel } from '../kernels.ts';
import {
  defineQuickFindPure,
  type QfChildFileItem,
  type QfExportItem,
  type QfPreviewView,
  type QfPropGroupRow,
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

function parseHexOrRgb(raw: string): { r: number; g: number; b: number; a: number } | null {
  const s = raw.trim().toLowerCase();
  if (s.startsWith('#')) {
    const h = s.slice(1);
    if (h.length === 3 || h.length === 4) {
      const r = parseInt(h[0]! + h[0]!, 16);
      const g = parseInt(h[1]! + h[1]!, 16);
      const b = parseInt(h[2]! + h[2]!, 16);
      const a = h.length === 4 ? parseInt(h[3]! + h[3]!, 16) / 255 : 1;
      return { r, g, b, a };
    }
    if (h.length === 6 || h.length === 8) {
      const r = parseInt(h.slice(0, 2), 16);
      const g = parseInt(h.slice(2, 4), 16);
      const b = parseInt(h.slice(4, 6), 16);
      const a = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
      return { r, g, b, a };
    }
  }
  const m = /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/.exec(s);
  if (m) {
    const aRaw = m[4];
    const a = aRaw ? (aRaw.endsWith('%') ? parseFloat(aRaw) / 100 : parseFloat(aRaw)) : 1;
    return { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]), a: Number.isFinite(a) ? a : 1 };
  }
  return null;
}

function relLuminance(r: number, g: number, b: number): number {
  const lin = (c: number) => {
    const v = Math.max(0, Math.min(255, c)) / 255;
    return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(l1: number, l2: number): number {
  const hi = Math.max(l1, l2);
  const lo = Math.min(l1, l2);
  return (hi + 0.05) / (lo + 0.05);
}

function computeSwatchContrast(
  rawColor: string | undefined,
  isLightTheme: boolean,
): { fg: string; fgMuted: string; badgeBg: string; contrastLabel: string } {
  const parsed = rawColor ? parseHexOrRgb(rawColor) : null;
  if (!parsed) {
    return {
      fg: '#ffffff',
      fgMuted: 'rgba(255, 255, 255, 0.78)',
      badgeBg: 'rgba(0, 0, 0, 0.22)',
      contrastLabel: 'AA',
    };
  }
  const bg = isLightTheme ? { r: 245, g: 246, b: 248 } : { r: 20, g: 23, b: 28 };
  const r = parsed.r * parsed.a + bg.r * (1 - parsed.a);
  const g = parsed.g * parsed.a + bg.g * (1 - parsed.a);
  const b = parsed.b * parsed.a + bg.b * (1 - parsed.a);
  const lum = relLuminance(r, g, b);
  const onWhite = contrastRatio(lum, 1);
  const onInk = contrastRatio(lum, relLuminance(17, 21, 26));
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

function resolveActiveItem(data: QuickFindFlowData, kernel: QuickFindKernel): {
  sections: SectionBucket[];
  flat: QuickFindItem[];
  active: QuickFindItem | null;
  activeIdx: number;
} {
  const sections = computeSections(data.items, data.query, kernel);
  const flat = sections.flatMap((s) => s.items);
  if (flat.length === 0) return { sections, flat, active: null, activeIdx: -1 };
  let idx = data.activeItemId ? flat.findIndex((i) => i.id === data.activeItemId) : -1;
  if (idx < 0) idx = 0;
  return { sections, flat, active: flat[idx] ?? null, activeIdx: idx };
}

function canUseItemKind(item: QuickFindItem | null, hostCanUse: boolean): boolean {
  return Boolean(hostCanUse && item && (item.kind === 'component' || item.kind === 'token'));
}

function applySynced(
  ev: {
    readonly items: ReadonlyArray<QuickFindItem>;
    readonly standards: AiStandardsConfig;
    readonly tomlSnippet: string | null;
    readonly saving: boolean;
    readonly syncedToDisk: boolean;
    readonly isLightTheme: boolean;
    readonly canUse: boolean;
    readonly initialQuery: string | null;
  },
  data: QuickFindFlowData,
  kernel: QuickFindKernel,
) {
  data.items = ev.items;
  data.standards = ev.standards;
  data.tomlSnippet = ev.tomlSnippet;
  data.saving = ev.saving;
  data.syncedToDisk = ev.syncedToDisk;
  data.isLightTheme = ev.isLightTheme;
  data.canUse = ev.canUse;
  if (!data.initialized) {
    data.initialized = true;
    data.query = ev.initialQuery ?? '';
    const { flat } = resolveActiveItem(data, kernel);
    data.activeItemId = flat[0]?.id ?? '';
  } else {
    const { active } = resolveActiveItem(data, kernel);
    data.activeItemId = active?.id ?? '';
  }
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
    switches: [],
    propHeading: 'Paperclip & CSS Properties',
    propGroups: [],
  };
}

export function createQuickFindPure(kernel: QuickFindKernel) {
  return defineQuickFindPure({
    flow: {
      search: {
        synced(_st, ev, data) {
          applySynced(ev, data, kernel);
        },
        queryChanged(_st, ev, data) {
          data.query = ev.value;
          const { flat } = resolveActiveItem(data, kernel);
          data.activeItemId = flat[0]?.id ?? '';
        },
        closed(_st, _ev, next) {
          return next.stay();
        },
        movedNext(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data, kernel);
          if (flat.length === 0) return;
          const nextIdx = (activeIdx + 1) % flat.length;
          data.activeItemId = flat[nextIdx]?.id ?? '';
        },
        movedPrev(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data, kernel);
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
          data.emitItem = item && canUseItemKind(item, data.canUse) ? item : null;
          data.emitKeepOpen = false;
          return next.stay();
        },
        itemActivated(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data, kernel);
          data.emitItem = active;
          data.emitKeepOpen = Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        itemUsed(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data, kernel);
          data.emitItem = active && canUseItemKind(active, data.canUse) ? active : null;
          data.emitKeepOpen = false;
          return next.stay();
        },
        askAiToggled(_st, _ev, next) {
          return next.askAi();
        },
        goToActiveSource(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data, kernel);
          data.emitItem = active;
          data.emitKeepOpen = Boolean(active?.keepOpenOnSelect);
          return next.stay();
        },
        useActiveItem(_st, _ev, next, data) {
          const { active } = resolveActiveItem(data, kernel);
          data.emitItem = active && canUseItemKind(active, data.canUse) ? active : null;
          data.emitKeepOpen = false;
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
        tomlToggled(_st, _ev, data) {
          data.showToml = !data.showToml;
        },
        previewImageReady(_st, ev, data) {
          data.previewImageId = ev.id;
          data.previewImageUrl = ev.dataUrl;
        },
      },
      askAi: {
        synced(_st, ev, data) {
          applySynced(ev, data, kernel);
        },
        queryChanged(_st, ev, data) {
          data.query = ev.value;
        },
        closed(_st, _ev, next) {
          return next.stay();
        },
        askAiToggled(_st, _ev, next) {
          return next.search();
        },
        itemActivated(_st, ev, next, data) {
          data.emitPrompt = (ev.value || data.query).trim();
          return next.stay();
        },
        sendAiPrompt(_st, _ev, next, data) {
          data.emitPrompt = data.query.trim();
          return next.stay();
        },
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
        const { active } = resolveActiveItem(data, kernel);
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
          showSecondary,
        };
      },
      draft(_st, data) {
        return { query: data.query };
      },
      list(_st, data) {
        const { sections, active } = resolveActiveItem(data, kernel);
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
        const { active } = resolveActiveItem(data, kernel);
        if (!active) return emptyPreview({ kind: 'empty' });

        if (active.kind === 'component') {
          const usages = active.usageCount ?? 0;
          const hasImg = Boolean(data.previewImageId === active.id && data.previewImageUrl);
          return {
            ...emptyPreview({ kind: 'component' }),
            itemId: active.id,
            targetId: active.target ?? 'html',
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
            const sw = computeSwatchContrast(active.tokenValue, data.isLightTheme);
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
          const { rows: filteredRows } = kernel.filterStandardRows(scopedRows, data.query);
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
            switches,
          };
        }

        if (active.id === 'cmd:toggle-properties') {
          const q = data.query.trim().toLowerCase();
          const groups: QfPropGroupRow[] = kernel.propertyGroups
            .filter((g) => {
              if (!q || q === 'properties' || q === 'property' || q === 'css') return true;
              return (
                g.title.toLowerCase().includes(q) ||
                g.props.some((k) => k.toLowerCase().includes(q))
              );
            })
            .map((g) => ({
              id: g.title,
              title: g.title,
              keywords: g.props.join(' · '),
            }));
          return {
            ...emptyPreview({ kind: 'properties' }),
            propHeading: 'Paperclip & CSS Properties',
            propGroups: groups,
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

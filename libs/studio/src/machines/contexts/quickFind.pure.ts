import type {
  AiStandardSwitchKey,
  AiStandardsConfig,
  QuickFindItem,
} from '@dotwork/ui';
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

function isCssColor(value?: string): boolean {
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

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, n));
}

function parseHexRgba(value?: string): { r: number; g: number; b: number; a: number } | null {
  if (!value) return null;
  const v = value.trim();
  const hexMatch = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(v);
  if (hexMatch) {
    const raw = hexMatch[1]!;
    if (raw.length === 3 || raw.length === 4) {
      const r = parseInt(`${raw[0]}${raw[0]}`, 16);
      const g = parseInt(`${raw[1]}${raw[1]}`, 16);
      const b = parseInt(`${raw[2]}${raw[2]}`, 16);
      const a = raw.length === 4 ? parseInt(`${raw[3]}${raw[3]}`, 16) / 255 : 1;
      return { r, g, b, a };
    }
    const r = parseInt(raw.slice(0, 2), 16);
    const g = parseInt(raw.slice(2, 4), 16);
    const b = parseInt(raw.slice(4, 6), 16);
    const a = raw.length === 8 ? parseInt(raw.slice(6, 8), 16) / 255 : 1;
    return { r, g, b, a };
  }
  const rgbMatch = /^rgba?\(\s*([^)]+)\s*\)$/i.exec(v);
  if (rgbMatch) {
    const inner = rgbMatch[1]!.replace(/\s*\/\s*/, ',');
    const parts = inner.includes(',')
      ? inner.split(',').map((s) => s.trim())
      : inner.split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const r = clampByte(Number(parts[0]));
      const g = clampByte(Number(parts[1]));
      const b = clampByte(Number(parts[2]));
      const a = parts[3] ? Math.max(0, Math.min(1, Number(parts[3]))) : 1;
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return { r, g, b, a: Number.isFinite(a) ? a : 1 };
      }
    }
  }
  return null;
}

function relativeLuminance(r: number, g: number, b: number): number {
  const toLinear = (c255: number) => {
    const c = clampByte(c255) / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
}

function computeSwatchContrast(value?: string, isLightTheme = false) {
  const backdrop = isLightTheme ? { r: 244, g: 246, b: 249 } : { r: 20, g: 23, b: 28 };
  const parsed = parseHexRgba(value);
  if (!parsed) {
    return {
      fg: isLightTheme ? '#11151a' : '#f4f7fb',
      fgMuted: isLightTheme ? 'rgba(17, 21, 26, 0.72)' : 'rgba(244, 247, 251, 0.76)',
      badgeBg: isLightTheme ? 'rgba(17, 21, 26, 0.08)' : 'rgba(255, 255, 255, 0.12)',
      contrastLabel: 'AA',
    };
  }
  const cr = parsed.r * parsed.a + backdrop.r * (1 - parsed.a);
  const cg = parsed.g * parsed.a + backdrop.g * (1 - parsed.a);
  const cb = parsed.b * parsed.a + backdrop.b * (1 - parsed.a);
  const lum = relativeLuminance(cr, cg, cb);
  const contrastWhite = 1.05 / (lum + 0.05);
  const contrastDark = (lum + 0.05) / (relativeLuminance(17, 21, 26) + 0.05);
  const useLightText = contrastWhite >= contrastDark;
  const ratio = Math.max(contrastWhite, contrastDark);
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

function emitAction(
  data: QuickFindFlowData,
  kind: QuickFindFlowData['actionKind'],
  patch: {
    item?: QuickFindItem | null;
    prompt?: string | null;
    standards?: AiStandardsConfig | null;
    keepOpen?: boolean;
  } = {},
) {
  data.actionSeq += 1;
  data.actionKind = kind;
  data.actionItem = patch.item ?? null;
  data.actionPrompt = patch.prompt ?? null;
  data.actionStandards = patch.standards ?? null;
  data.actionKeepOpen = Boolean(patch.keepOpen);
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
  emitAction(data, 'standardsChanged', { standards: nextStandards, keepOpen: true });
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
    postureCrafted: false,
    postureStrict: false,
    readOff: false,
    readAa: false,
    readAaPlus: false,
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
      open: {
        synced(_st, ev, data) {
          data.items = [...ev.items];
          data.standards = ev.standards;
          data.tomlSnippet = ev.tomlSnippet;
          data.saving = ev.saving;
          data.syncedToDisk = ev.syncedToDisk;
          data.isLightTheme = ev.isLightTheme;
          data.canUse = ev.canUse;
          if (!data.initialized) {
            data.initialized = true;
            data.query = ev.initialQuery ?? '';
            data.aiMode = false;
            data.activeItemId = '';
          }
        },
        queryChanged(_st, ev, data) {
          data.query = ev.value;
          data.activeItemId = '';
        },
        movedNext(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data, kernel);
          if (flat.length === 0) return;
          const nextIdx = (activeIdx + 1) % flat.length;
          data.activeItemId = flat[nextIdx]!.id;
        },
        movedPrev(_st, _ev, data) {
          const { flat, activeIdx } = resolveActiveItem(data, kernel);
          if (flat.length === 0) return;
          const prevIdx = (activeIdx - 1 + flat.length) % flat.length;
          data.activeItemId = flat[prevIdx]!.id;
        },
        hoveredItem(_st, ev, data) {
          if (data.activeItemId !== ev.id) {
            data.activeItemId = ev.id;
          }
        },
        selectedItem(_st, ev, data) {
          const found = data.items.find((i) => i.id === ev.id) ?? null;
          if (!found) return;
          data.activeItemId = found.id;
          emitAction(data, 'goToSource', { item: found, keepOpen: Boolean(found.keepOpenOnSelect) });
        },
        usedItem(_st, ev, data) {
          const found = data.items.find((i) => i.id === ev.id) ?? null;
          if (!found || !canUseItemKind(found, data.canUse)) return;
          emitAction(data, 'useItem', { item: found, keepOpen: false });
        },
        itemActivated(_st, _ev, data) {
          if (data.aiMode && data.query.trim()) {
            emitAction(data, 'askAi', { prompt: data.query.trim(), keepOpen: false });
            return;
          }
          const { active } = resolveActiveItem(data, kernel);
          if (active) {
            emitAction(data, 'goToSource', {
              item: active,
              keepOpen: Boolean(active.keepOpenOnSelect),
            });
          } else if (data.query.trim()) {
            emitAction(data, 'askAi', { prompt: data.query.trim(), keepOpen: false });
          }
        },
        itemUsed(_st, _ev, data) {
          const { active } = resolveActiveItem(data, kernel);
          if (active && canUseItemKind(active, data.canUse)) {
            emitAction(data, 'useItem', { item: active, keepOpen: false });
          }
        },
        askAiToggled(_st, _ev, data) {
          const trimmed = data.query.trim();
          if (data.aiMode && trimmed) {
            emitAction(data, 'askAi', { prompt: trimmed, keepOpen: false });
            return;
          }
          data.aiMode = !data.aiMode;
        },
        sendAiPrompt(_st, _ev, data) {
          const trimmed = data.query.trim();
          if (trimmed) {
            emitAction(data, 'askAi', { prompt: trimmed, keepOpen: false });
          }
        },
        goToActiveSource(_st, _ev, data) {
          const { active } = resolveActiveItem(data, kernel);
          if (active) {
            emitAction(data, 'goToSource', {
              item: active,
              keepOpen: Boolean(active.keepOpenOnSelect),
            });
          }
        },
        useActiveItem(_st, _ev, data) {
          const { active } = resolveActiveItem(data, kernel);
          if (active && canUseItemKind(active, data.canUse)) {
            emitAction(data, 'useItem', { item: active, keepOpen: false });
          }
        },
        selectFreeform(_st, _ev, data) {
          patchStandards(data, { posture: 'freeform' }, kernel);
        },
        selectCrafted(_st, _ev, data) {
          patchStandards(data, { posture: 'crafted' }, kernel);
        },
        selectStrict(_st, _ev, data) {
          patchStandards(data, { posture: 'strict' }, kernel);
        },
        selectReadOff(_st, _ev, data) {
          patchStandards(data, { readability: 'off' }, kernel);
        },
        selectReadAa(_st, _ev, data) {
          patchStandards(data, { readability: 'wcag-aa' }, kernel);
        },
        selectReadAaPlus(_st, _ev, data) {
          patchStandards(data, { readability: 'wcag-aa+apca' }, kernel);
        },
        selectReadAaa(_st, _ev, data) {
          patchStandards(data, { readability: 'wcag-aaa' }, kernel);
        },
        standardSwitchToggled(_st, ev, data) {
          const cur = data.standards ?? kernel.defaultStandards;
          const key = ev.id as AiStandardSwitchKey;
          if (key in cur && typeof cur[key] === 'boolean') {
            patchStandards(data, { [key]: !cur[key] }, kernel);
          }
        },
        tomlToggled(_st, _ev, data) {
          data.showToml = !data.showToml;
        },
        previewImageReady(_st, ev, data) {
          data.previewImageId = ev.id;
          data.previewImageUrl = ev.dataUrl;
        },
        closed(_st, _ev, data) {
          emitAction(data, 'close', { keepOpen: false });
        },
      },
    },
    views: {
      ui(_st, data) {
        const { active } = resolveActiveItem(data, kernel);
        const primaryActionLabel = data.aiMode
          ? 'Ask AI'
          : active?.kind === 'folder'
            ? 'Reveal folder'
            : active?.kind === 'file'
              ? 'Go to file'
              : active?.kind === 'token'
                ? 'Go to token'
                : active?.kind === 'command'
                  ? 'Run command'
                  : 'Go to source';
        const showSecondary = !data.aiMode && canUseItemKind(active, data.canUse);
        return {
          placeholder: data.aiMode
            ? 'Ask AI to design, refactor, or inspect anything…'
            : 'Search components, files, tokens, commands…',
          primaryActionLabel,
          secondaryKeyLabel: '⌘↵',
          secondaryActionLabel:
            active?.kind === 'component' ? 'Insert instance' : 'Apply to selection',
          aiMode: data.aiMode,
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
            activeAttr: 'false',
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
              activeAttr: isAct ? 'true' : 'false',
              hasColor: isColor,
              canUse: canUseItemKind(item, data.canUse),
              hasBadge: Boolean(item.statusBadge),
              statusActive: Boolean(item.statusActive),
            });
          }
        }
        return { rows };
      },
      preview(_st, data) {
        if (data.aiMode) {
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
      action(_st, d) {
        return {
          seq: d.actionSeq,
          kind: d.actionKind,
          item: d.actionItem,
          prompt: d.actionPrompt,
          standards: d.actionStandards,
          keepOpen: d.actionKeepOpen,
        };
      },
    },
  });
}

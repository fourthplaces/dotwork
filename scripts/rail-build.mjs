#!/usr/bin/env node
// Compiles (or drift-checks) Studio `.pc` + `.machine` + `.pcm` panels end-to-end via Wave 4:
//   dotwork ui-manifest -> machine inspect --json -> dotwork mount (.pcm -> .mount.dom.ts + binding.evidence.v1)
//   -> rail check --binding <evidence> --require-binding-evidence (closed-mode SHA-256 provenance & taint audit)
//
// Emits thin, zero-duplication strict TypeScript mounts importing directly from the shared
// `pc:dom` / `pc:build` outputs in `libs/ui/src/studio-ui.dotproj/pc/`.
//
// Usage:
//   node scripts/rail-build.mjs           # compile and write generated mounts into libs/ui/src/mounts/*
//   node scripts/rail-build.mjs --check   # verify committed mounts match freshly compiled output + closed Air Rail check

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { resolveMachineBinary } from './machine-build.mjs';
import { resolvePrebuiltBin } from './pc-bin.mjs';

const ROOT = resolve(import.meta.dirname, '..');
const CHECK_MODE = process.argv.includes('--check');

export const PANELS = [
  {
    name: 'quickFind',
    rootComponent: 'QuickFindModalView',
    exportFn: 'mountQuickFindModalView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/quick-find.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/quick-find.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/quick-find.pc.css',
    machines: ['libs/studio/machines/quickFind.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/quickFind.pcm',
    rail: 'libs/studio/rails/quickFind.rail',
    outDir: 'libs/ui/src/mounts/quickFind',
  },
  {
    name: 'filesNav',
    rootComponent: 'FilesNavPanel',
    exportFn: 'mountFilesNavPanel',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/files-nav.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/files-nav.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/files-nav.pc.css',
    machines: ['libs/studio/machines/filesNav.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/filesNav.pcm',
    rail: 'libs/studio/rails/filesNav.rail',
    outDir: 'libs/ui/src/mounts/filesNav',
  },
  {
    name: 'homeLibrary',
    rootComponent: 'HomeLibraryView',
    exportFn: 'mountHomeLibraryView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/home-library.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/home-library.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/home-library.pc.css',
    machines: ['libs/studio/machines/homeLibrary.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/homeLibrary.pcm',
    rail: 'libs/studio/rails/homeLibrary.rail',
    outDir: 'libs/ui/src/mounts/homeLibrary',
  },
  {
    name: 'studioModals',
    rootComponent: 'StudioModalsView',
    exportFn: 'mountStudioModalsView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/studio-modals.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/studio-modals.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/studio-modals.pc.css',
    machines: ['libs/studio/machines/studioModals.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/studioModals.pcm',
    rail: 'libs/studio/rails/studioModals.rail',
    outDir: 'libs/ui/src/mounts/studioModals',
  },
  {
    name: 'previewHud',
    rootComponent: 'PreviewHudView',
    exportFn: 'mountPreviewHudView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/preview-hud-panel.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/preview-hud-panel.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/preview-hud-panel.pc.css',
    machines: ['libs/studio/machines/previewHud.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/previewHud.pcm',
    rail: 'libs/studio/rails/previewHud.rail',
    outDir: 'libs/ui/src/mounts/previewHud',
  },
  {
    name: 'workshopBar',
    rootComponent: 'WorkshopBarView',
    exportFn: 'mountWorkshopBarView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/workshop-bar.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/workshop-bar.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/workshop-bar.pc.css',
    machines: ['libs/studio/machines/workshopBar.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/workshopBar.pcm',
    rail: 'libs/studio/rails/workshopBar.rail',
    outDir: 'libs/ui/src/mounts/workshopBar',
  },
  {
    name: 'pipelineUi',
    rootComponent: 'PipelineUiView',
    exportFn: 'mountPipelineUiView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/pipeline-ui.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/pipeline-ui.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/pipeline-ui.pc.css',
    machines: ['libs/studio/machines/pipelineUi.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/pipelineUi.pcm',
    rail: 'libs/studio/rails/pipelineUi.rail',
    outDir: 'libs/ui/src/mounts/pipelineUi',
  },
  {
    name: 'historyTopBanner',
    rootComponent: 'HistoryTopBannerView',
    exportFn: 'mountHistoryTopBannerView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/history-ui.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/history-ui.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/history-ui.pc.css',
    machines: ['libs/studio/machines/historyTopBanner.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/historyTopBanner.pcm',
    rail: 'libs/studio/rails/historyTopBanner.rail',
    outDir: 'libs/ui/src/mounts/historyTopBanner',
  },
  {
    name: 'historyReelBar',
    rootComponent: 'HistoryReelBarView',
    exportFn: 'mountHistoryReelBarView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/history-ui.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/history-ui.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/history-ui.pc.css',
    machines: ['libs/studio/machines/historyReelBar.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/historyReelBar.pcm',
    rail: 'libs/studio/rails/historyReelBar.rail',
    outDir: 'libs/ui/src/mounts/historyReelBar',
  },
  {
    name: 'impactGallery',
    rootComponent: 'ImpactGalleryView',
    exportFn: 'mountImpactGalleryView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/impact-gallery.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/impact-gallery.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/impact-gallery.pc.css',
    machines: ['libs/studio/machines/impactGallery.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/impactGallery.pcm',
    rail: 'libs/studio/rails/impactGallery.rail',
    outDir: 'libs/ui/src/mounts/impactGallery',
  },
  {
    name: 'threadView',
    rootComponent: 'ThreadViewRoot',
    exportFn: 'mountThreadViewRoot',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/thread-view.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/thread-view.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/thread-view.pc.css',
    machines: ['libs/studio/machines/threadView.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/threadView.pcm',
    rail: 'libs/studio/rails/threadView.rail',
    outDir: 'libs/ui/src/mounts/threadView',
  },
  {
    name: 'leftSidebar',
    rootComponent: 'LeftSidebarView',
    exportFn: 'mountLeftSidebarView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/left-sidebar-panel.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/left-sidebar-panel.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/left-sidebar-panel.pc.css',
    machines: ['libs/studio/machines/leftSidebar.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/leftSidebar.pcm',
    rail: 'libs/studio/rails/leftSidebar.rail',
    outDir: 'libs/ui/src/mounts/leftSidebar',
  },
  {
    name: 'multiSelection',
    rootComponent: 'MultiSelectionView',
    exportFn: 'mountMultiSelectionView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-sections.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-sections.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-sections.pc.css',
    machines: ['libs/studio/machines/multiSelection.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/multiSelection.pcm',
    rail: 'libs/studio/rails/multiSelection.rail',
    outDir: 'libs/ui/src/mounts/multiSelection',
  },
  {
    name: 'transitionSection',
    rootComponent: 'TransitionSectionView',
    exportFn: 'mountTransitionSectionView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-sections.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-sections.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-sections.pc.css',
    machines: ['libs/studio/machines/transitionSection.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/transitionSection.pcm',
    rail: 'libs/studio/rails/transitionSection.rail',
    outDir: 'libs/ui/src/mounts/transitionSection',
  },
  {
    name: 'triggersPlayback',
    rootComponent: 'TriggersPlaybackView',
    exportFn: 'mountTriggersPlaybackView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-sections.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-sections.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-sections.pc.css',
    machines: ['libs/studio/machines/triggersPlayback.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/triggersPlayback.pcm',
    rail: 'libs/studio/rails/triggersPlayback.rail',
    outDir: 'libs/ui/src/mounts/triggersPlayback',
  },
  {
    name: 'designPopover',
    rootComponent: 'DesignPopoverView',
    exportFn: 'mountDesignPopoverView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-sections.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-sections.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-sections.pc.css',
    machines: ['libs/studio/machines/designPopover.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/designPopover.pcm',
    rail: 'libs/studio/rails/designPopover.rail',
    outDir: 'libs/ui/src/mounts/designPopover',
  },
  {
    name: 'statesSection',
    rootComponent: 'StatesSectionView',
    exportFn: 'mountStatesSectionView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-sections.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-sections.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-sections.pc.css',
    machines: ['libs/studio/machines/statesSection.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/statesSection.pcm',
    rail: 'libs/studio/rails/statesSection.rail',
    outDir: 'libs/ui/src/mounts/statesSection',
  },
  {
    name: 'rightPanel',
    rootComponent: 'RightPanelView',
    exportFn: 'mountRightPanelView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/right-panel-view.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/right-panel-view.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/right-panel-view.pc.css',
    machines: ['libs/studio/machines/rightPanel.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/rightPanel.pcm',
    rail: 'libs/studio/rails/rightPanel.rail',
    outDir: 'libs/ui/src/mounts/rightPanel',
  },
  {
    name: 'attentionOverlay',
    rootComponent: 'AttentionOverlayView',
    exportFn: 'mountAttentionOverlayView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/attention-overlay.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/attention-overlay.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/attention-overlay.pc.css',
    machines: ['libs/studio/machines/attentionOverlay.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/attentionOverlay.pcm',
    rail: 'libs/studio/rails/attentionOverlay.rail',
    outDir: 'libs/ui/src/mounts/attentionOverlay',
  },
  {
    name: 'stageChrome',
    rootComponent: 'StageChromeView',
    exportFn: 'mountStageChromeView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/stage-chrome-panel.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/stage-chrome-panel.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/stage-chrome-panel.pc.css',
    machines: ['libs/studio/machines/stageChrome.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/stageChrome.pcm',
    rail: 'libs/studio/rails/stageChrome.rail',
    outDir: 'libs/ui/src/mounts/stageChrome',
  },
  {
    name: 'stageTopBar',
    rootComponent: 'StageTopBarView',
    exportFn: 'mountStageTopBarView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/stage-top-bar.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/stage-top-bar.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/stage-top-bar.pc.css',
    machines: ['libs/studio/machines/stageTopBar.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/stageTopBar.pcm',
    rail: 'libs/studio/rails/stageTopBar.rail',
    outDir: 'libs/ui/src/mounts/stageTopBar',
  },
  {
    name: 'stageContextMenu',
    rootComponent: 'StageContextMenuView',
    exportFn: 'mountStageContextMenuView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/stage-overlays.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.css',
    machines: ['libs/studio/machines/stageContextMenu.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/stageContextMenu.pcm',
    rail: 'libs/studio/rails/stageContextMenu.rail',
    outDir: 'libs/ui/src/mounts/stageContextMenu',
  },
  {
    name: 'inlineSelectionPrompt',
    rootComponent: 'InlineSelectionPromptView',
    exportFn: 'mountInlineSelectionPromptView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/stage-overlays.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.css',
    machines: ['libs/studio/machines/inlineSelectionPrompt.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/inlineSelectionPrompt.pcm',
    rail: 'libs/studio/rails/inlineSelectionPrompt.rail',
    outDir: 'libs/ui/src/mounts/inlineSelectionPrompt',
  },
  {
    name: 'codeExportDrawer',
    rootComponent: 'CodeExportDrawerView',
    exportFn: 'mountCodeExportDrawerView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/code-export-drawer.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/code-export-drawer.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/code-export-drawer.pc.css',
    machines: ['libs/studio/machines/codeExportDrawer.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/codeExportDrawer.pcm',
    rail: 'libs/studio/rails/codeExportDrawer.rail',
    outDir: 'libs/ui/src/mounts/codeExportDrawer',
  },
  {
    name: 'variationsGallery',
    rootComponent: 'VariationsGalleryView',
    exportFn: 'mountVariationsGalleryView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/variations-gallery.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/variations-gallery.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/variations-gallery.pc.css',
    machines: ['libs/studio/machines/variationsGallery.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/variationsGallery.pcm',
    rail: 'libs/studio/rails/variationsGallery.rail',
    outDir: 'libs/ui/src/mounts/variationsGallery',
  },
  {
    name: 'stageDockTrays',
    rootComponent: 'StageDockTraysView',
    exportFn: 'mountStageDockTraysView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/stage-overlays.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/stage-overlays.pc.css',
    machines: ['libs/studio/machines/stageDockTrays.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/stageDockTrays.pcm',
    rail: 'libs/studio/rails/stageDockTrays.rail',
    outDir: 'libs/ui/src/mounts/stageDockTrays',
  },
  {
    name: 'pcProperties',
    rootComponent: 'PcPropertiesView',
    exportFn: 'mountPcPropertiesView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/pc-properties-panel.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/pc-properties-panel.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/pc-properties-panel.pc.css',
    machines: ['libs/studio/machines/pcProperties.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/pcProperties.pcm',
    rail: 'libs/studio/rails/pcProperties.rail',
    outDir: 'libs/ui/src/mounts/pcProperties',
  },
  {
    name: 'inspectorEngine',
    rootComponent: 'InspectorEngineView',
    exportFn: 'mountInspectorEngineView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/inspector-engine-panel.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/inspector-engine-panel.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/inspector-engine-panel.pc.css',
    machines: ['libs/studio/machines/inspectorEngine.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/inspectorEngine.pcm',
    rail: 'libs/studio/rails/inspectorEngine.rail',
    outDir: 'libs/ui/src/mounts/inspectorEngine',
  },
  {
    name: 'chatThreadStream',
    rootComponent: 'ChatThreadStreamView',
    exportFn: 'mountChatThreadStreamView',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/thread-view.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/thread-view.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/thread-view.pc.css',
    machines: ['libs/studio/machines/chatThreadStream.machine', 'libs/studio/machines/types.machine'],
    pcm: 'libs/studio/mounts/chatThreadStream.pcm',
    rail: 'libs/studio/rails/chatThreadStream.rail',
    outDir: 'libs/ui/src/mounts/chatThreadStream',
  },
];

function findRailBin() {
  if (process.env.RAIL_BIN && existsSync(process.env.RAIL_BIN)) return process.env.RAIL_BIN;
  for (const rel of ['../airail/target/release/rail', '../airail/target/debug/rail']) {
    const p = resolve(ROOT, rel);
    if (existsSync(p)) return p;
  }
  const which = spawnSync('which', ['rail'], { encoding: 'utf8' });
  if (which.status === 0 && which.stdout?.trim()) return which.stdout.trim();
  return null;
}

function warnIfAirailRevDrifted() {
  const revPath = join(ROOT, '.airail-rev');
  const airailDir = resolve(ROOT, '../airail');
  if (!existsSync(revPath) || !existsSync(airailDir) || process.env.RAIL_ALLOW_UNPINNED === '1') return;
  const pinned = readFileSync(revPath, 'utf8').trim();
  const res = spawnSync('git', ['-C', airailDir, 'rev-parse', 'HEAD'], { encoding: 'utf8' });
  const actual = (res.stdout ?? '').trim();
  if (pinned && actual && actual !== pinned) {
    console.warn(`[rail-build] Warning: ../airail is at ${actual.slice(0, 12)}, but .airail-rev pins ${pinned.slice(0, 12)}.`);
  }
}

function run(cmd, args, opts = {}) {
  const res = spawnSync(cmd, args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    ...opts,
  });
  if (res.error) throw res.error;
  if (res.status !== 0) {
    console.error(`[rail-build] failed: ${cmd} ${args.join(' ')}`);
    if (res.stdout) console.error(res.stdout);
    if (res.stderr) console.error(res.stderr);
    process.exit(res.status ?? 1);
  }
  return res.stdout ?? '';
}

function renderPanelIndexTs(panel, componentNames) {
  const stem = panel.pcm.split('/').pop().replace(/\.pcm$/, '');
  const mountDomFn = `mount${panel.rootComponent}Dom`;
  const entries = componentNames
    .map((c) => `  ${c}: _PcDom.create${c},`)
    .join('\n');
  return [
    '// Auto-generated by `scripts/rail-build.mjs` from `.pcm` + `ui.manifest.v1` — DO NOT EDIT BY HAND.',
    "import { mountPcmPanel, type PcmDomComponentFactory, type PcmMachineCtxLike, type PcmPanelMountOptions } from '@dotwork/pc-dom';",
    `import * as _PcDom from '${panel.pcDomImport}';`,
    `import '${panel.cssImport}';`,
    `import { ${mountDomFn} } from './${stem}.mount.dom.ts';`,
    '',
    'const COMPONENTS: Readonly<Record<string, PcmDomComponentFactory>> = {',
    entries,
    '};',
    '',
    `export function ${panel.exportFn}(`,
    '  rootEl: Element,',
    '  ctxOrMap: PcmMachineCtxLike | Readonly<Record<string, PcmMachineCtxLike>>,',
    '  opts?: PcmPanelMountOptions,',
    ') {',
    '  return mountPcmPanel(',
    '    rootEl,',
    `    ${mountDomFn} as unknown as Parameters<typeof mountPcmPanel>[1],`,
    `    COMPONENTS.${panel.rootComponent} as unknown as Parameters<typeof mountPcmPanel>[2],`,
    '    ctxOrMap,',
    '    COMPONENTS as unknown as Parameters<typeof mountPcmPanel>[4],',
    '    opts,',
    '  );',
    '}',
    '',
  ].join('\n');
}

const dotworkBin = resolvePrebuiltBin(ROOT, 'dotwork');
const railBin = findRailBin();

if (!dotworkBin || !railBin) {
  if (CHECK_MODE && process.env.RAIL_ALLOW_SKIP === '1') {
    for (const panel of PANELS) {
      const outAbs = join(ROOT, panel.outDir);
      if (!existsSync(outAbs) || readdirSync(outAbs).length === 0) {
        console.error(`[rail-check] missing generated mounts in ${panel.outDir}`);
        process.exit(1);
      }
    }
    console.warn('[rail-check] RAIL_ALLOW_SKIP=1: skipped recompilation check.');
    process.exit(0);
  }
  console.error(
    `[rail-build] missing required binary: ${!dotworkBin ? 'dotwork (run cargo build --bin dotwork)' : 'rail (build ../airail or set RAIL_BIN; set RAIL_ALLOW_SKIP=1 to skip in offline CI)'}`,
  );
  process.exit(1);
}

warnIfAirailRevDrifted();
const { bin: machineBin } = resolveMachineBinary(ROOT);

const tmp = mkdtempSync(join(tmpdir(), 'dotwork-pcm-build-'));
try {
  let drifted = 0;
  for (const panel of PANELS) {
    const work = join(tmp, panel.name);
    mkdirSync(work, { recursive: true });
    const uiManifestPath = join(work, 'ui.manifest.json');
    const machineManifestPath = join(work, 'machine.manifest.json');
    const mountWorkDir = join(work, 'pcm-out');
    mkdirSync(mountWorkDir, { recursive: true });

    const uiJson = run(dotworkBin, ['ui-manifest', panel.pc]);
    writeFileSync(uiManifestPath, uiJson, 'utf8');

    const machineJson = run(machineBin, ['inspect', ...panel.machines, '--json']);
    writeFileSync(machineManifestPath, machineJson, 'utf8');

    // 1. Compile `.pcm` -> strict TS `.mount.dom.ts` + SHA-256 `binding.evidence.v1.json`
    run(dotworkBin, [
      'mount',
      panel.pcm,
      '--ui',
      uiManifestPath,
      '--machine',
      machineManifestPath,
      '--target',
      'dom',
      '--dom-runtime-import',
      '@dotwork/pc-dom',
      '--out',
      mountWorkDir,
    ]);

    const evidencePath = join(mountWorkDir, `${panel.rootComponent}.dom.binding.evidence.v1.json`);
    if (!existsSync(evidencePath)) {
      console.error(`[rail-build] missing expected binding evidence: ${evidencePath}`);
      process.exit(1);
    }

    // 2. Independently verify in Air Rail closed mode with `--require-binding-evidence`!
    run(railBin, [
      'check',
      panel.rail,
      '--ui',
      uiManifestPath,
      '--machine',
      machineManifestPath,
      '--binding',
      evidencePath,
      '--require-binding-evidence',
    ]);

    // 3. Stage the committed strict TS files (`.mount.dom.ts` + thin `index.ts` wrapper)
    const evidence = JSON.parse(readFileSync(evidencePath, 'utf8'));
    const compSet = new Set([panel.rootComponent]);
    for (const inst of evidence.mounted_instances ?? []) {
      if (inst?.component) compSet.add(inst.component);
    }
    const stem = panel.pcm.split('/').pop().replace(/\.pcm$/, '');
    const mountDomFile = `${stem}.mount.dom.ts`;
    const mountDomCode = readFileSync(join(mountWorkDir, mountDomFile), 'utf8');
    const indexCode = renderPanelIndexTs(panel, [...compSet].sort());

    const freshMap = new Map([
      [mountDomFile, mountDomCode],
      ['index.ts', indexCode],
    ]);

    const committedDir = join(ROOT, panel.outDir);
    if (CHECK_MODE) {
      const freshFiles = [...freshMap.keys()].sort();
      const committedFiles = existsSync(committedDir) ? readdirSync(committedDir).sort() : [];
      if (JSON.stringify(freshFiles) !== JSON.stringify(committedFiles)) {
        console.error(
          `[rail-check] DRIFT ${panel.name}: file set mismatch in ${panel.outDir}\n  expected: ${freshFiles.join(', ')}\n  actual:   ${committedFiles.join(', ')}`,
        );
        drifted++;
        continue;
      }
      let panelDrifted = false;
      for (const [f, fresh] of freshMap.entries()) {
        const committed = readFileSync(join(committedDir, f), 'utf8');
        if (fresh !== committed) {
          console.error(`[rail-check] DRIFT ${panel.name}: ${join(panel.outDir, f)} differs from compiled output`);
          panelDrifted = true;
        }
      }
      if (panelDrifted) {
        drifted++;
      } else {
        console.log(`[rail-check] OK ${panel.name} (${freshFiles.length} files up to date, Air Rail binding.evidence.v1 PASS)`);
      }
    } else {
      if (existsSync(committedDir)) {
        rmSync(committedDir, { recursive: true, force: true });
      }
      mkdirSync(committedDir, { recursive: true });
      for (const [f, content] of freshMap.entries()) {
        writeFileSync(join(committedDir, f), content, 'utf8');
      }
      console.log(`[rail-build] OK ${panel.name} -> ${panel.outDir} (Air Rail binding.evidence.v1 PASS)`);
    }
  }
  if (CHECK_MODE && drifted > 0) {
    console.error(`[rail-check] FAILED: ${drifted} panel(s) out of date. Run: pnpm rail:build`);
    process.exit(1);
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}

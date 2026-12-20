// Zero-React Desktop MediaStylePickerModal & ProjectContextDrawer mounted on
// compiled Paperclip `desktop-media-panels.pc.dom.ts` and `desktop-shell.pc.dom.ts`.

import { htmlEnginePlugin } from '@dotwork/html-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import { skinEnginePlugin } from '@dotwork/render-host';
import type { EngineCapabilities, RenderEnginePlugin } from '@dotwork/stage-protocol';
import {
  createDesktopFormatChip,
  createDesktopHistoryRow,
  createDesktopLogEntryRow,
  createDesktopMiniPill,
  createDesktopPcDiagRow,
  createDesktopProjectDrawer,
  createDesktopSourceRow,
  createDesktopStyleCard,
  createDesktopStylePickerModal,
  createDesktopSynthesisModal,
  createDesktopSynthStepRow,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import type {
  ConversationMessage,
  CreatedFromMediaReply,
  DerivedArtifact,
  HistoryCheckpointItem,
  OpenedTabInfo,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  SourceRole,
  StyleOption,
  StyleSuggestionSet,
  SynthesisProgressState,
} from './machine/mediaTypes.ts';
import {
  createProjectDrawerMachine,
  selectActivePcTarget,
} from './machine/projectDrawerMachine.ts';

export type {
  ConversationMessage,
  CreatedFromMediaReply,
  DerivedArtifact,
  HistoryCheckpointItem,
  OpenedTabInfo,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  SourceRole,
  StyleOption,
  StyleSuggestionSet,
  SynthesisProgressState,
};

function previewUrlForSource(endpoint: string, src: ProjectSourceItem): string | null {
  const sheet = src.derived.find((d) => d.kind === 'contact-sheet');
  if (sheet) return `${endpoint}/source-files/${sheet.path}`;
  const thumb = src.derived.find((d) => d.kind === 'thumbnail');
  if (thumb) return `${endpoint}/source-files/${thumb.path}`;
  if (src.embeddedPath && src.mediaType.startsWith('image/')) {
    return `${endpoint}/source-files/${src.embeddedPath}`;
  }
  return null;
}

function formatBytes(n: number | undefined | null): string {
  if (typeof n !== 'number' || !Number.isFinite(n) || n < 0) return '0 B';
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${Math.round(n)} B`;
}

/** Bounded per-list handle/listener pool: guarantees zero retained handles or listeners across updates. */
function createListPool() {
  let handles: PcDomHandle[] = [];
  let cleanups: Array<() => void> = [];
  return {
    add(handle: PcDomHandle, cleanup?: (() => void) | null) {
      handles.push(handle);
      if (cleanup) cleanups.push(cleanup);
    },
    clear(host?: Element | null) {
      for (const c of cleanups) c();
      cleanups = [];
      for (const h of handles) h.destroy();
      handles = [];
      host?.replaceChildren();
    },
  };
}

export interface MediaStylePickerArgs {
  pending: CreatedFromMediaReply;
  selectedStyleId: string | null;
  busy: boolean;
  synthesisProgress?: SynthesisProgressState | null;
  onSelectStyle: (styleId: string) => void;
  onApplyStyle: (styleId: string) => void;
  onBack?: () => void;
  onClose: () => void;
}

export function mountMediaStylePickerModal(
  hostEl: HTMLElement,
  initial: MediaStylePickerArgs,
): { update(next: MediaStylePickerArgs): void; destroy(): void } {
  let args = initial;
  let mode: 'none' | 'synth' | 'picker' = 'none';
  let modalHandle: PcDomHandle | null = null;
  let cleanups: Array<() => void> = [];
  const childPool = createListPool();
  let lastGridSig = '';
  let lastStepsSig = '';

  const teardown = () => {
    for (const c of cleanups) c();
    cleanups = [];
    childPool.clear();
    modalHandle?.destroy();
    modalHandle = null;
    hostEl.replaceChildren();
    mode = 'none';
    lastGridSig = '';
    lastStepsSig = '';
  };

  const render = () => {
    const { pending, selectedStyleId, busy, synthesisProgress } = args;
    const { opened, sources, styleSuggestions } = pending;
    const recommended =
      styleSuggestions.options.find((o) => o.recommended)?.id ??
      styleSuggestions.options[0]?.id ??
      '';
    const selectedStyle =
      selectedStyleId && styleSuggestions.options.some((o) => o.id === selectedStyleId)
        ? selectedStyleId
        : recommended;
    const thumbUrls = sources
      .map((src) => previewUrlForSource(opened.endpoint, src))
      .filter((u): u is string => Boolean(u));
    const primaryThumb = thumbUrls[0] ?? null;
    const primaryFile = sources[0]?.filename ?? opened.title;
    const palette = styleSuggestions.palette;
    const c0 = palette[0] ?? '#58c7e8';
    const c1 = palette[1] ?? '#8f9bff';

    if (synthesisProgress || busy) {
      const prog = synthesisProgress ?? {
        styleId: selectedStyle,
        styleLabel:
          styleSuggestions.options.find((o) => o.id === selectedStyle)?.label ?? 'Project',
        stages: ['Connecting to engine…'],
        activeIdx: 0,
        progress: 0.1,
      };
      const liveThumb = prog.previewDataUrl ?? primaryThumb ?? '';

      if (mode !== 'synth') {
        teardown();
        modalHandle = createDesktopSynthesisModal();
        hostEl.replaceChildren(modalHandle.root);
        mode = 'synth';
      }
      if (!modalHandle) return;

      modalHandle.update({
        title: `Synthesizing ${prog.styleLabel}…`,
        subtitle: prog.detail ?? primaryFile,
        thumbUrl: liveThumb,
        thumbAlt: primaryFile,
        hasThumb: Boolean(liveThumb),
      });
      const fill = modalHandle.nodes.barFill as HTMLDivElement;
      fill.style.width = `${Math.round(Math.max(8, Math.min(100, prog.progress * 100)))}%`;

      const stepsSig = `${prog.stages.join('|')}::${prog.activeIdx}`;
      if (stepsSig !== lastStepsSig) {
        lastStepsSig = stepsSig;
        const stepsHost = modalHandle.nodes.stepsHost as HTMLDivElement;
        childPool.clear(stepsHost);
        prog.stages.forEach((stage, idx) => {
          const row = createDesktopSynthStepRow({
            label: stage,
            done: idx < prog.activeIdx,
            active: idx === prog.activeIdx,
          });
          stepsHost.appendChild(row.root);
          childPool.add(row);
        });
      }
      return;
    }

    if (mode !== 'picker') {
      teardown();
      modalHandle = createDesktopStylePickerModal();
      const card = modalHandle.nodes.card as HTMLDivElement;
      const stopProp = (e: Event) => e.stopPropagation();
      card.addEventListener('click', stopProp);
      cleanups.push(() => card.removeEventListener('click', stopProp));

      const onSig = (name: string, fn: () => void) => {
        const u = modalHandle?.onSignal?.(name, fn);
        if (u) cleanups.push(u);
      };
      onSig('backdropClicked', () => args.onClose());
      onSig('closeClicked', () => args.onClose());
      onSig('backClicked', () => (args.onBack ?? args.onClose)());
      onSig('applyClicked', () => {
        const curSel =
          args.selectedStyleId &&
          args.pending.styleSuggestions.options.some((o) => o.id === args.selectedStyleId)
            ? args.selectedStyleId
            : (args.pending.styleSuggestions.options.find((o) => o.recommended)?.id ??
              args.pending.styleSuggestions.options[0]?.id ??
              '');
        args.onApplyStyle(curSel);
      });
      hostEl.replaceChildren(modalHandle.root);
      mode = 'picker';
    }
    if (!modalHandle) return;

    const gridSig = `${styleSuggestions.options.map((o) => o.id).join('|')}::${selectedStyle}::${primaryThumb ?? ''}`;
    if (gridSig !== lastGridSig) {
      lastGridSig = gridSig;
      const grid = modalHandle.nodes.grid as HTMLDivElement;
      childPool.clear(grid);
      for (const opt of styleSuggestions.options) {
        const card = createDesktopStyleCard({
          label: opt.label,
          description: opt.description,
          heroUrl: primaryThumb ?? '',
          hasHero: Boolean(primaryThumb),
          selected: selectedStyle === opt.id,
          recommended: Boolean(opt.recommended),
        });
        const aura = card.nodes.auraBg as HTMLDivElement;
        aura.style.background = `radial-gradient(circle at 50% 45%, ${c0}44 0%, ${c1}22 45%, rgba(10,13,22,0.96) 80%)`;
        const u = card.onSignal?.('clicked', () => args.onSelectStyle(opt.id));
        grid.appendChild(card.root);
        childPool.add(card, u);
      }
    }
  };

  render();

  return {
    update(next) {
      args = next;
      render();
    },
    destroy: teardown,
  };
}

export interface ProjectContextDrawerArgs {
  tab: OpenedTabInfo;
  engines?: EngineCapabilities[];
  customPlugins?: readonly RenderEnginePlugin[];
  refreshToken: number;
  onStyleApplied: (updated: OpenedTabInfo) => void;
  onHistoryRestored?: (snapshot: Record<string, unknown>) => void;
  onPcHotReloaded: () => void;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
  onClose: () => void;
}

export function mountProjectContextDrawer(
  hostEl: HTMLElement,
  initial: ProjectContextDrawerArgs,
): { update(next: ProjectContextDrawerArgs): void; destroy(): void } {
  let args = initial;
  let lastRefreshToken = initial.refreshToken;

  const drawer = createDesktopProjectDrawer();
  const drawerEl = drawer.nodes.drawer as HTMLElement;
  const htmlSurfaceHost = drawer.nodes.htmlSurfaceHost as HTMLDivElement;
  const pcEditor = drawer.nodes.pcEditor as HTMLTextAreaElement;
  const noteForm = drawer.nodes.noteForm as HTMLFormElement;
  const noteInput = drawer.nodes.noteInput as HTMLInputElement;

  const cleanups: Array<() => void> = [];
  const sourcesPool = createListPool();
  const synthPool = createListPool();
  const targetsPool = createListPool();
  const pcFilesPool = createListPool();
  const htmlVarPool = createListPool();
  const diagsPool = createListPool();
  const historyPool = createListPool();
  const logPool = createListPool();
  const allPools = [
    sourcesPool,
    synthPool,
    targetsPool,
    pcFilesPool,
    htmlVarPool,
    diagsPool,
    historyPool,
    logPool,
  ];
  let lastSourcesSig = '';
  let lastSynthSig = '';
  let lastTargetsSig = '';
  let lastPcFilesSig = '';
  let lastHtmlVarSig = '';
  let lastDiagsSig = '';
  let lastHistSig = '';
  let lastLogSig = '';

  const machine = createProjectDrawerMachine({
    getTab: () => args.tab,
    getCustomPlugins: () => args.customPlugins ?? [],
    getHtmlContainer: () => htmlSurfaceHost,
    onStyleApplied: (updated) => args.onStyleApplied(updated),
    onHistoryRestored: (snap) => args.onHistoryRestored?.(snap),
    onPcHotReloaded: () => args.onPcHotReloaded(),
    onNotify: (msg) => args.onNotify(msg),
    onError: (msg) => args.onError(msg),
  });

  const stopProp = (e: Event) => e.stopPropagation();
  drawerEl.addEventListener('click', stopProp);
  cleanups.push(() => drawerEl.removeEventListener('click', stopProp));

  const onSig = (name: string, fn: () => void) => {
    const u = drawer.onSignal?.(name, fn);
    if (u) cleanups.push(u);
  };
  onSig('backdropClicked', () => args.onClose());
  onSig('closeClicked', () => args.onClose());
  onSig('sourcesTabClicked', () => machine.context.in.sectionSelected({ section: 'sources' }));
  onSig('pcTabClicked', () => machine.context.in.sectionSelected({ section: 'pc' }));
  onSig('logTabClicked', () => machine.context.in.sectionSelected({ section: 'log' }));
  onSig('addMediaClicked', () =>
    machine.context.in.mutationRequested({ mutation: { kind: 'addMedia' } }),
  );
  onSig('savePcClicked', () => machine.context.in.pcSaveRequested());
  onSig('undoClicked', () =>
    machine.context.in.mutationRequested({
      mutation: { kind: 'historyAction', action: 'undo', checkpointId: null },
    }),
  );
  onSig('redoClicked', () =>
    machine.context.in.mutationRequested({
      mutation: { kind: 'historyAction', action: 'redo', checkpointId: null },
    }),
  );

  const onPcInput = () => machine.context.in.pcDraftEdited({ draft: pcEditor.value });
  pcEditor.addEventListener('input', onPcInput);
  cleanups.push(() => pcEditor.removeEventListener('input', onPcInput));

  const onNoteInput = () => machine.context.in.noteEdited({ text: noteInput.value });
  const onNoteSubmit = (e: Event) => {
    e.preventDefault();
    machine.context.in.mutationRequested({
      mutation: { kind: 'submitNote', text: noteInput.value },
    });
  };
  noteInput.addEventListener('input', onNoteInput);
  noteForm.addEventListener('submit', onNoteSubmit);
  cleanups.push(() => {
    noteInput.removeEventListener('input', onNoteInput);
    noteForm.removeEventListener('submit', onNoteSubmit);
  });

  hostEl.replaceChildren(drawer.root);

  const render = () => {
    const state = machine.context.views.state();
    const activePcTarget = selectActivePcTarget(state);
    const {
      section,
      sources,
      suggestions,
      pcEntries,
      pcFiles,
      pcIndex,
      activePcPath,
      pcDraft,
      pcDirty,
      pcDiagnostics,
      messages,
      historyEntries,
      historyCursor,
      canUndo,
      canRedo,
      noteText,
      busy,
      htmlRects,
      htmlVariants,
      htmlVariantNames,
      htmlPatchCount,
    } = state;

    const availableEngines: EngineCapabilities[] =
      args.engines && args.engines.length > 0
        ? args.engines
        : [
            brushworkEnginePlugin.capabilities,
            skinEnginePlugin.capabilities,
            htmlEnginePlugin.capabilities,
          ];
    const engineByTarget = new Map(availableEngines.map((e) => [e.targetId, e]));
    const pcKeys = Object.keys(pcFiles);
    const showHtmlStage = Boolean(
      activePcTarget && engineByTarget.get(activePcTarget)?.surfaceKind === 'dom',
    );

    drawer.update({
      title: args.tab.title,
      subtitle: `${sources.length} source${sources.length === 1 ? '' : 's'} · ${pcKeys.length} .pc · ${messages.length} log entries`,
      sourcesTabLabel: `Sources (${sources.length})`,
      pcTabLabel: `Paperclip (${pcKeys.length})`,
      logTabLabel: `History & Log (${Math.max(0, historyEntries.length - 1)})`,
      pcIndexLabel: pcIndex
        ? `${pcIndex.tokenFiles.length} Token · ${pcIndex.canvases.length} Canvas${pcIndex.canvases.length === 1 ? '' : 'es'}`
        : 'Paperclip Files',
      htmlStageLabel: `Live Shadow DOM · ${Object.keys(htmlRects).length} rects${htmlPatchCount > 0 ? ` · ${htmlPatchCount} patched` : ''}`,
      activePcTargetLabel: pcEntries.find((e) => e.path === activePcPath)?.target ?? 'any',
      savePcLabel: `Save pc/${activePcPath ?? ''}`,
      historyHeading: `Project History (${historyCursor}/${Math.max(0, historyEntries.length - 1)})`,
      tabSources: section === 'sources',
      tabPc: section === 'pc',
      tabLog: section === 'log',
      sourcesEmpty: sources.length === 0,
      hasSuggestions: Boolean(suggestions && suggestions.options.length > 0),
      pcEmpty: pcKeys.length === 0,
      showHtmlStage,
      hasPcDiags: pcDiagnostics.length > 0,
      savePcDisabled: !pcDirty || busy,
      hasHistory: historyEntries.length > 0,
      canUndo: canUndo && !busy,
      canRedo: canRedo && !busy,
      logEmpty: messages.length === 0,
    });

    (drawer.nodes.addMediaBtn as HTMLButtonElement).disabled = busy;
    (drawer.nodes.savePcBtn as HTMLButtonElement).disabled = !pcDirty || busy;
    (drawer.nodes.undoBtn as HTMLButtonElement).disabled = !canUndo || busy;
    (drawer.nodes.redoBtn as HTMLButtonElement).disabled = !canRedo || busy;

    if (document.activeElement !== pcEditor && pcEditor.value !== pcDraft) {
      pcEditor.value = pcDraft;
    }
    if (document.activeElement !== noteInput && noteInput.value !== noteText) {
      noteInput.value = noteText;
    }

    // Sources list
    const sourcesSig = sources.map((s) => `${s.id}:${s.role}:${s.bytesLen}`).join('|');
    if (sourcesSig !== lastSourcesSig) {
      lastSourcesSig = sourcesSig;
      const list = drawer.nodes.sourcesList as HTMLDivElement;
      sourcesPool.clear(list);
      for (const src of sources) {
        const thumb = previewUrlForSource(args.tab.endpoint, src);
        const row = createDesktopSourceRow({
          filename: src.filename,
          infoText: `${src.storage === 'linked' ? 'Linked · ' : ''}${formatBytes(src.bytesLen)}`,
          extLabel: src.filename.split('.').pop()?.toUpperCase() ?? 'FILE',
          thumbUrl: thumb ?? '',
          hasThumb: Boolean(thumb),
        });
        const sel = row.nodes.roleSelect as HTMLSelectElement;
        sel.value = src.role;
        const onRole = () =>
          machine.context.in.mutationRequested({
            mutation: { kind: 'setRole', sourceId: src.id, role: sel.value as SourceRole },
          });
        sel.addEventListener('change', onRole);
        sourcesPool.add(row, () => sel.removeEventListener('change', onRole));
        list.appendChild(row.root);
      }
    }

    // Suggestions grid
    const synthOpts = suggestions?.options ?? [];
    const synthSig = `${synthOpts.map((o) => o.id).join('|')}::${busy ? 1 : 0}`;
    if (synthSig !== lastSynthSig) {
      lastSynthSig = synthSig;
      const grid = drawer.nodes.synthGrid as HTMLDivElement;
      synthPool.clear(grid);
      for (const opt of synthOpts) {
        const chip = createDesktopFormatChip({ label: opt.label, titleText: opt.description });
        (chip.root as HTMLButtonElement).disabled = busy;
        const u = chip.onSignal?.('clicked', () =>
          machine.context.in.mutationRequested({ mutation: { kind: 'applyStyle', styleId: opt.id } }),
        );
        synthPool.add(chip, u);
        grid.appendChild(chip.root);
      }
    }

    // Create canvas target buttons
    const targetsSig = `${availableEngines.map((e) => e.targetId).join('|')}::${busy ? 1 : 0}`;
    if (targetsSig !== lastTargetsSig) {
      lastTargetsSig = targetsSig;
      const host = drawer.nodes.createTargetsHost as HTMLDivElement;
      targetsPool.clear(host);
      for (const eng of availableEngines) {
        const pill = createDesktopMiniPill({
          label: `+ ${eng.categoryLabel ?? eng.label}`,
          disabled: busy,
        });
        (pill.root as HTMLButtonElement).disabled = busy;
        const u = pill.onSignal?.('clicked', () =>
          machine.context.in.mutationRequested({
            mutation: { kind: 'createCanvas', target: eng.targetId },
          }),
        );
        targetsPool.add(pill, u);
        host.appendChild(pill.root);
      }
    }

    // PC files list
    const pcFilesSig = `${pcKeys.join('|')}::${activePcPath ?? ''}`;
    if (pcFilesSig !== lastPcFilesSig) {
      lastPcFilesSig = pcFilesSig;
      const host = drawer.nodes.pcFilesHost as HTMLDivElement;
      pcFilesPool.clear(host);
      for (const p of pcKeys) {
        const entry = pcEntries.find((e) => e.path === p);
        const isToken = pcIndex?.tokenFiles.some((tf) => tf.path === p);
        const cap = entry?.target ? engineByTarget.get(entry.target) : undefined;
        const badge = isToken
          ? 'tokens'
          : (cap?.categoryLabel?.toLowerCase() ?? entry?.target ?? '');
        const pill = createDesktopMiniPill({
          label: p,
          tag: badge,
          hasTag: Boolean(badge),
          active: activePcPath === p,
        });
        const u = pill.onSignal?.('clicked', () => machine.context.in.pcFileSelected({ path: p }));
        pcFilesPool.add(pill, u);
        host.appendChild(pill.root);
      }
    }

    // HTML variants
    const htmlVarSig = htmlVariantNames.map((v) => `${v}:${htmlVariants[v] ? 1 : 0}`).join('|');
    if (htmlVarSig !== lastHtmlVarSig) {
      lastHtmlVarSig = htmlVarSig;
      const host = drawer.nodes.htmlVariantsHost as HTMLDivElement;
      htmlVarPool.clear(host);
      for (const v of htmlVariantNames) {
        const pill = createDesktopMiniPill({ label: v, active: Boolean(htmlVariants[v]) });
        const u = pill.onSignal?.('clicked', () => machine.context.in.htmlVariantToggled({ name: v }));
        htmlVarPool.add(pill, u);
        host.appendChild(pill.root);
      }
    }

    // PC diagnostics
    const diagsSig = pcDiagnostics.map((d) => `${d.code}:${d.line}:${d.message}`).join('|');
    if (diagsSig !== lastDiagsSig) {
      lastDiagsSig = diagsSig;
      const host = drawer.nodes.pcDiagsHost as HTMLDivElement;
      diagsPool.clear(host);
      for (const d of pcDiagnostics) {
        const row = createDesktopPcDiagRow({
          locText: `${d.severity.toUpperCase()} L${d.line}:${d.col}`,
          message: d.message,
          hintText: d.hint ?? '',
          isError: d.severity === 'error',
          hasHint: Boolean(d.hint),
        });
        diagsPool.add(row);
        host.appendChild(row.root);
      }
    }

    // History list
    const histSig = `${historyEntries.map((h) => h.id).join('|')}::${historyCursor}::${busy ? 1 : 0}`;
    if (histSig !== lastHistSig) {
      lastHistSig = histSig;
      const host = drawer.nodes.historyList as HTMLDivElement;
      historyPool.clear(host);
      historyEntries.forEach((cp, idx) => {
        const row = createDesktopHistoryRow({
          idxText: String(idx),
          label: cp.label,
          active: idx === historyCursor,
          future: idx > historyCursor,
          isAi: cp.by === 'ai',
          disabled: busy,
        });
        (row.nodes.restoreBtn as HTMLButtonElement).disabled = busy;
        const u = row.onSignal?.('restoreClicked', () =>
          machine.context.in.mutationRequested({
            mutation: { kind: 'historyAction', action: 'restore', checkpointId: cp.id },
          }),
        );
        historyPool.add(row, u);
        host.appendChild(row.root);
      });
    }

    // Conversation log
    const logSig = messages.map((m) => `${m.id}:${m.text}`).join('|');
    if (logSig !== lastLogSig) {
      lastLogSig = logSig;
      const host = drawer.nodes.logList as HTMLDivElement;
      logPool.clear(host);
      for (const m of messages) {
        const row = createDesktopLogEntryRow({
          author: m.author,
          styleTag: m.styleId ?? '',
          filesText: m.pcFilesTouched?.join(', ') ?? '',
          bodyText: m.text,
          hasStyle: Boolean(m.styleId),
          hasFiles: Boolean(m.pcFilesTouched && m.pcFilesTouched.length > 0),
        });
        logPool.add(row);
        host.appendChild(row.root);
      }
    }
  };

  const unsub = machine.context.subscribe(render);
  machine.boot();
  machine.context.in.htmlSurfaceChanged({ mounted: true });
  render();

  return {
    update(next) {
      args = next;
      if (next.refreshToken !== lastRefreshToken) {
        lastRefreshToken = next.refreshToken;
        machine.context.in.refreshRequested();
      }
      render();
    },
    destroy() {
      unsub();
      machine.context.in.htmlSurfaceChanged({ mounted: false });
      machine.dispose();
      for (const c of cleanups) c();
      for (const pool of allPools) pool.clear();
      drawer.destroy();
      hostEl.replaceChildren();
    },
  };
}

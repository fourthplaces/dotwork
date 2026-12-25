import { createLiveBarCoreState, reduceLiveBarCore, shouldAcceptLiveBarManifest } from './liveBarState.ts';
import {
  createIconArrowUpRight,
  createIconClose,
  createIconComment,
  createIconSparkles,
  createIconSplit,
  createIconUndo,
  createKitButton,
  createKitDot,
  createKitFloatingPill,
  createKitIconButton,
  createKitText,
  createStatusToast,
  mountAttentionOverlayView,
  mountImpactGalleryView,
  mountPinOverlayStandalone,
  type AttentionHaloSpec,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
  type PcDomHandle,
  type PinOverlayData,
  type PinOverlayStandaloneCtx,
  type StageDraftPin,
  type StagePinItem,
} from '@dotwork/ui/live-bar';
import {
  resolveEditorHandoffUrl,
  type EditorHandoffSpec,
} from '@dotwork/stage-protocol';
import {
  commitLiveDraftSave,
  discardLiveDraft,
  prepareLiveDraftSave,
  toggleCompareMode,
} from './draftActions.ts';
import {
  applyFlightCssPatch,
  buildHitForElement,
  clearFlightCssPatch,
  inspectElementAtPoint,
  isEditableElement,
  toLiveHitTarget,
  type LiveDomHit,
  type PcSourceMap,
} from './domTarget.ts';

interface LiveDraftManifest {
  authorityInstanceId?: string;
  sessionIncarnation?: number;
  sessionId: string;
  refName: string;
  hasDraft: boolean;
  unsavedBeats: number;
  mainBeatId?: string;
  mainTreeSha256: string;
  draftBeatId?: string | null;
  draftTreeSha256?: string | null;
  changedPaths: Array<{ path: string; changeKind: string; sha256: string }>;
  designerReady: boolean;
  designerProvider: string;
  designerModel: string;
}

interface BarConfigResponse {
  sessionId: string;
  refName: string;
  mode: 'draft' | 'disk';
  projectRoot?: string;
  mcpEndpoint?: string;
  hmrEpoch?: string;
  editorHandoff?: EditorHandoffSpec | null;
  manifest: LiveDraftManifest;
}

interface LivePinEntry {
  id: string;
  author: 'user' | 'designer';
  text: string;
  atMs: number;
}

interface LivePinRecord {
  id: string;
  threadId?: string;
  hit: LiveDomHit;
  prompt: string;
  status: 'working' | 'applied' | 'mcp_queued' | 'error';
  reply?: string;
  entries?: LivePinEntry[];
  resolved?: boolean;
  createdAt: number;
}

interface PreparedSaveState {
  open: boolean;
  preparing: boolean;
  sessionId: string;
  refName: string;
  compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
  changedPaths: string[];
  affectedComponentCount: number;
  strategy: ImpactGraftStrategy;
  gateVerdict: ImpactGateBanner | null;
  cards: ImpactGalleryCardItem[];
  lockedConflicts: string[];
  compositionConflicts: Array<{ path: string; reason: string }>;
  missingDependencyPaths: string[];
  diagnostics: Array<{ message: string; file?: string }>;
  elementScopeLabel?: string | null;
  scopeFile?: string;
  scopeElementId?: string;
  scopeComponentName?: string;
  preparedBeatId?: string;
  preparedTreeSha256?: string;
  preparedMainTreeSha256?: string;
}

export interface LiveDesignBarHandle {
  destroy(): void;
}

const IDENTITY_TRANSFORM = { x: 0, y: 0, z: 1 } as const;

const LIVE_BAR_IMPACT_STRATEGIES: ReadonlyArray<{
  readonly id: string;
  readonly label: string;
  readonly hint: string;
  readonly value: ImpactGraftStrategy;
}> = [
  {
    id: 'detach',
    label: 'Detach',
    hint: 'Isolate changes onto this instance only (zero blast radius)',
    value: { kind: 'detach', preserveHeadProps: true },
  },
  {
    id: 'fork',
    label: 'Fork Component',
    hint: 'Create a sibling variant component and swap only this instance',
    value: { kind: 'fork' },
  },
  {
    id: 'upstream',
    label: 'Upstream',
    hint: 'Update the shared component definition for all callers',
    value: { kind: 'upstream', includeSharedTokens: false },
  },
  {
    id: 'upstream-tokens',
    label: 'Upstream + Tokens',
    hint: 'Update the shared component and its referenced design tokens',
    value: { kind: 'upstream', includeSharedTokens: true },
  },
];

const LIVE_BAR_COMPAT_LABELS: Readonly<Record<string, string>> = {
  clean: 'Clean',
  needsDependencies: 'Needs Dependencies',
  blockedByLock: 'Blocked by Lock',
  hasConflicts: 'Symbol Conflicts',
  hasDiagnostics: 'Validation Warnings',
};

function makeDivider(): HTMLSpanElement {
  const el = document.createElement('span');
  el.style.width = '1px';
  el.style.height = '16px';
  el.style.background = 'var(--dw-borderHairline, rgba(255,255,255,0.08))';
  return el;
}

function makeIconButton(
  iconFactory: (props: Record<string, unknown>) => PcDomHandle,
  opts: {
    size?: string;
    iconSize?: string;
    tone?: string;
    title: string;
    ariaLabel: string;
    onClick: (e: MouseEvent) => void;
  },
): { handle: PcDomHandle; icon: PcDomHandle; button: HTMLButtonElement; destroy(): void } {
  const icon = iconFactory({ size: opts.iconSize ?? 'sm' });
  const handle = createKitIconButton({
    size: opts.size ?? 'pill',
    tone: opts.tone ?? 'ghost',
    children: icon.root,
  });
  const button = handle.root as HTMLButtonElement;
  button.title = opts.title;
  button.setAttribute('aria-label', opts.ariaLabel);
  button.addEventListener('click', opts.onClick);
  return {
    handle,
    icon,
    button,
    destroy() {
      button.removeEventListener('click', opts.onClick);
      icon.destroy();
      handle.destroy();
    },
  };
}

function makeButton(opts: {
  tone?: string;
  size?: string;
  label: string;
  title?: string;
  disabled?: boolean;
  onClick: (e: MouseEvent) => void;
}): { handle: PcDomHandle; button: HTMLButtonElement; setLabel(text: string): void; destroy(): void } {
  const textNode = document.createTextNode(opts.label);
  const handle = createKitButton({
    tone: opts.tone ?? 'solid',
    size: opts.size ?? 'bar',
    children: textNode,
  });
  const button = handle.root as HTMLButtonElement;
  if (opts.title) button.title = opts.title;
  if (opts.disabled !== undefined) button.disabled = opts.disabled;
  button.addEventListener('click', opts.onClick);
  return {
    handle,
    button,
    setLabel(text: string) {
      if (textNode.data !== text) textNode.data = text;
    },
    destroy() {
      button.removeEventListener('click', opts.onClick);
      handle.destroy();
    },
  };
}

function mountLiveBarPinThreadCard(
  hostEl: Element,
  initialPin: StagePinItem,
  callbacks: {
    onReply?: (text: string) => void;
    onToggleResolve?: (nextResolved: boolean) => void;
    onClose?: () => void;
  },
): { update(nextPin: StagePinItem): void; destroy(): void } {
  let currentPin = initialPin;

  const card = document.createElement('div');
  card.setAttribute('data-testid', 'live-bar-pin-thread');
  card.style.cssText = [
    'display:flex',
    'flex-direction:column',
    'gap:8px',
    'padding:11px',
    'border-radius:var(--dw-radiusMd, 12px)',
    'background:var(--dw-bgPanel, #151920)',
    'border:1px solid var(--dw-borderStrong, rgba(255,255,255,0.16))',
    'box-shadow:0 14px 36px var(--dw-shadowOverlay, rgba(0,0,0,0.58))',
    'color:var(--dw-inkPrimary, #eef2f6)',
  ].join(';');
  const stopProp = (e: Event) => e.stopPropagation();
  card.addEventListener('click', stopProp);
  card.addEventListener('pointerdown', stopProp);

  // Header
  const header = document.createElement('div');
  header.style.cssText = 'display:flex;align-items:center;justify-content:space-between;gap:6px;';
  const headerLeft = document.createElement('div');
  headerLeft.style.cssText = 'display:inline-flex;align-items:center;gap:6px;min-width:0;';
  const titleTextNode = document.createTextNode(`Comment #${initialPin.index}`);
  const titleHandle = createKitText({
    role: 'caption',
    tone: 'primary',
    weight: 'semibold',
    children: titleTextNode,
  });
  headerLeft.appendChild(titleHandle.root);

  const entityChip = document.createElement('span');
  entityChip.style.cssText = [
    'padding:1px 6px',
    'border-radius:4px',
    'background:var(--dw-bgWell, rgba(255,255,255,0.06))',
    'color:var(--dw-inkMuted, #84909e)',
    'font-size:10px',
    'overflow:hidden',
    'text-overflow:ellipsis',
    'white-space:nowrap',
  ].join(';');
  headerLeft.appendChild(entityChip);

  const headerRight = document.createElement('div');
  headerRight.style.cssText = 'display:inline-flex;align-items:center;gap:4px;';

  const resolveBtn = callbacks.onToggleResolve
    ? makeButton({
        tone: initialPin.resolved ? 'accent' : 'ghost',
        size: 'bar',
        label: initialPin.resolved ? 'Reopen' : 'Resolve',
        title: initialPin.resolved ? 'Reopen comment' : 'Resolve comment',
        onClick: (e) => {
          e.stopPropagation();
          callbacks.onToggleResolve?.(!currentPin.resolved);
        },
      })
    : null;
  if (resolveBtn) headerRight.appendChild(resolveBtn.handle.root);

  const closeBtn = callbacks.onClose
    ? makeIconButton(createIconClose, {
        size: 'pill',
        iconSize: 'xs',
        tone: 'ghost',
        title: 'Close (Esc)',
        ariaLabel: 'Close comment thread',
        onClick: (e) => {
          e.stopPropagation();
          callbacks.onClose?.();
        },
      })
    : null;
  if (closeBtn) headerRight.appendChild(closeBtn.handle.root);

  header.appendChild(headerLeft);
  header.appendChild(headerRight);
  card.appendChild(header);

  // Entries list
  const entriesBox = document.createElement('div');
  entriesBox.style.cssText = 'display:flex;flex-direction:column;gap:6px;max-height:200px;overflow-y:auto;';
  card.appendChild(entriesBox);

  const activityRow = document.createElement('div');
  activityRow.style.cssText =
    'display:none;align-items:center;gap:6px;font-size:11px;color:var(--dw-accent, #85aed1);';
  const activityDot = createKitDot({ tone: 'prop' });
  const activitySpan = document.createElement('span');
  activityRow.appendChild(activityDot.root);
  activityRow.appendChild(activitySpan);
  entriesBox.appendChild(activityRow);

  // Reply composer
  let replyInput: HTMLInputElement | null = null;
  let sendBtn: ReturnType<typeof makeButton> | null = null;
  const submitReply = () => {
    if (!replyInput) return;
    const clean = replyInput.value.trim();
    if (!clean) return;
    replyInput.value = '';
    if (sendBtn) sendBtn.button.disabled = true;
    callbacks.onReply?.(clean);
  };

  if (callbacks.onReply) {
    const composer = document.createElement('div');
    composer.style.cssText = 'display:flex;gap:6px;align-items:center;';
    replyInput = document.createElement('input');
    replyInput.type = 'text';
    replyInput.placeholder = 'Follow up…';
    replyInput.style.cssText = [
      'flex:1',
      'min-width:0',
      'height:28px',
      'padding:0 8px',
      'border-radius:var(--dw-radiusSm, 6px)',
      'border:1px solid var(--dw-border, rgba(255,255,255,0.1))',
      'background:var(--dw-bgWell, rgba(255,255,255,0.045))',
      'color:var(--dw-inkPrimary, #eef2f6)',
      'font-family:inherit',
      'font-size:12px',
      'outline:none',
    ].join(';');
    sendBtn = makeButton({
      tone: 'solid',
      size: 'bar',
      label: 'Send',
      disabled: true,
      onClick: (e) => {
        e.stopPropagation();
        submitReply();
      },
    });
    replyInput.addEventListener('input', () => {
      if (sendBtn && replyInput) sendBtn.button.disabled = !replyInput.value.trim();
    });
    replyInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        submitReply();
      } else if (e.key === 'Escape') {
        e.stopPropagation();
        callbacks.onClose?.();
      }
    });
    composer.appendChild(replyInput);
    composer.appendChild(sendBtn.handle.root);
    card.appendChild(composer);
  }

  let lastEntriesKey = '';
  const syncPin = (pin: StagePinItem) => {
    currentPin = pin;
    titleTextNode.data = `Comment #${pin.index}`;
    if (pin.entityName) {
      entityChip.textContent = pin.entityName;
      entityChip.style.display = '';
    } else {
      entityChip.style.display = 'none';
    }
    if (resolveBtn) {
      resolveBtn.handle.update({ tone: pin.resolved ? 'accent' : 'ghost' });
      resolveBtn.setLabel(pin.resolved ? 'Reopen' : 'Resolve');
      resolveBtn.button.title = pin.resolved ? 'Reopen comment' : 'Resolve comment';
    }

    const list = pin.entries ?? [];
    const key = list.map((e) => `${e.id}:${e.author}:${e.text}`).join('|');
    if (key !== lastEntriesKey) {
      lastEntriesKey = key;
      while (entriesBox.firstChild && entriesBox.firstChild !== activityRow) {
        entriesBox.removeChild(entriesBox.firstChild);
      }
      for (const entry of list) {
        const bubble = document.createElement('div');
        bubble.style.cssText = [
          'padding:6px 8px',
          'border-radius:var(--dw-radiusSm, 6px)',
          `background:${
            entry.author === 'designer'
              ? 'var(--dw-accentSoft, rgba(133,174,209,0.14))'
              : 'var(--dw-bgWell, rgba(255,255,255,0.045))'
          }`,
          'font-size:12px',
          'line-height:1.4',
        ].join(';');
        const who = document.createElement('div');
        who.style.cssText = 'font-size:10px;font-weight:600;color:var(--dw-inkMuted, #84909e);margin-bottom:2px;';
        who.textContent = entry.author === 'designer' ? 'Dotwork' : 'You';
        const body = document.createElement('div');
        body.textContent = entry.text;
        bubble.appendChild(who);
        bubble.appendChild(body);
        entriesBox.insertBefore(bubble, activityRow);
      }
    }

    if (pin.activityLabel) {
      activitySpan.textContent = pin.activityLabel;
      activityRow.style.display = 'inline-flex';
    } else {
      activityRow.style.display = 'none';
    }
  };

  syncPin(initialPin);
  hostEl.appendChild(card);

  return {
    update(nextPin: StagePinItem) {
      syncPin(nextPin);
    },
    destroy() {
      card.removeEventListener('click', stopProp);
      card.removeEventListener('pointerdown', stopProp);
      titleHandle.destroy();
      resolveBtn?.destroy();
      closeBtn?.destroy();
      activityDot.destroy();
      sendBtn?.destroy();
      card.remove();
    },
  };
}

export function mountLiveDesignBarApp(
  container: HTMLElement,
  hostElement: HTMLElement,
): LiveDesignBarHandle {
  // ── Reactive state ──
  let config: BarConfigResponse | null = null;
  let sourceMap: PcSourceMap | null = null;
  let armed = false;
  let targeting = false;
  let coreState = createLiveBarCoreState();
  let hoverHit: LiveDomHit | null = null;
  let activeHit: LiveDomHit | null = null;
  let pins: LivePinRecord[] = [];
  let activePinId: string | null = null;
  let viewportSize = {
    width: typeof window !== 'undefined' ? window.innerWidth : 1280,
    height: typeof window !== 'undefined' ? window.innerHeight : 800,
  };
  let workingLabel: string | null = null;
  let halo: AttentionHaloSpec | null = null;
  let toast: { text: string; tone?: 'info' | 'ok' | 'error' } | null = null;
  let toastTimer: number | null = null;
  let haloClearTimer: number | null = null;
  let saveState: PreparedSaveState | null = null;
  let strategyPrepareSeq = 0;
  let saving = false;
  let destroyed = false;

  // ── Root container ──
  const root = document.createElement('div');
  root.style.cssText = [
    'position:fixed',
    'inset:0',
    'z-index:2147483647',
    'pointer-events:none',
    'font-family:var(--dw-fontSans, var(--dw-font-sans, -apple-system, BlinkMacSystemFont, "Inter", sans-serif))',
    'color:var(--dw-inkPrimary, var(--dw-ink, #eef2f6))',
  ].join(';');
  const stopKeyDown = (e: Event) => e.stopPropagation();
  root.addEventListener('keydown', stopKeyDown);
  container.appendChild(root);

  // ── 1. Hover target outline (2-color discipline) ──
  const hoverBox = document.createElement('div');
  hoverBox.style.cssText =
    'display:none;position:fixed;border-radius:6px;box-sizing:border-box;pointer-events:none;';
  const hoverBadge = document.createElement('div');
  hoverBadge.style.cssText = [
    'position:absolute',
    'max-width:min(360px, calc(100vw - 24px))',
    'overflow:hidden',
    'text-overflow:ellipsis',
    'color:var(--dw-inkOnSolid, #11151a)',
    'border-radius:5px',
    'padding:2px 7px',
    'font-size:10.5px',
    'font-weight:600',
    'white-space:nowrap',
    'box-shadow:0 4px 12px rgba(0,0,0,0.35)',
  ].join(';');
  hoverBox.appendChild(hoverBadge);
  root.appendChild(hoverBox);

  // ── 2. AttentionOverlay direct mount ──
  const attentionHost = document.createElement('div');
  root.appendChild(attentionHost);
  const attentionListeners = new Set<() => void>();
  let attentionMounted: { destroy(): void } | null = null;
  const attentionCtx = {
    views: {
      ui: () => {
        const h = halo;
        if (!h) {
          return {
            arrowX: '0px',
            arrowY: '0px',
            arrowText: '',
            haloX: '0px',
            haloY: '0px',
            haloW: '0px',
            haloH: '0px',
            haloAuthor: '',
            haloLabel: '',
            instanceText: '',
            showEdgeArrow: false,
            showHalo: false,
            isGhost: false,
            hasMultipleInstances: false,
          };
        }
        return {
          arrowX: '0px',
          arrowY: '0px',
          arrowText: '',
          haloX: `${Math.round(h.x - 4)}px`,
          haloY: `${Math.round(h.y - 4)}px`,
          haloW: `${Math.round(h.width + 8)}px`,
          haloH: `${Math.round(h.height + 8)}px`,
          haloAuthor: h.authorName,
          haloLabel: `· ${h.label}`,
          instanceText: `${h.instanceIndex + 1}/${h.instanceCount} ›`,
          showEdgeArrow: false,
          showHalo: true,
          isGhost: Boolean(h.hiddenGhost),
          hasMultipleInstances: h.instanceCount > 1,
        };
      },
    },
    in: { centerClicked: () => {}, cycleClicked: () => {}, dismissClicked: () => {} },
    subscribe: (fn: () => void) => {
      attentionListeners.add(fn);
      return () => attentionListeners.delete(fn);
    },
  };

  // ── 3. PinOverlay direct mount ──
  const pinOverlayHost = document.createElement('div');
  root.appendChild(pinOverlayHost);
  const pinOverlayListeners = new Set<() => void>();
  let pinOverlayMounted: { destroy(): void } | null = null;
  let currentPinOverlayData: PinOverlayData;

  const pinOverlayCtx: PinOverlayStandaloneCtx = {
    getOptions: () => ({
      data: currentPinOverlayData,
      mountPinThread: (hostEl: Element, initialPin: StagePinItem) =>
        mountLiveBarPinThreadCard(hostEl, initialPin, {
          onReply: (text) => currentPinOverlayData.onPinReply?.(initialPin.id, text),
          onToggleResolve: (next) =>
            currentPinOverlayData.onPinToggleResolve?.(initialPin.id, next),
          onClose: () => currentPinOverlayData.onPinClose?.(),
        }),
    }),
    subscribe: (fn) => {
      pinOverlayListeners.add(fn);
      return () => pinOverlayListeners.delete(fn);
    },
  };

  // ── 4. ImpactGallery direct mount ──
  const impactHost = document.createElement('div');
  impactHost.style.pointerEvents = 'auto';
  root.appendChild(impactHost);
  const impactListeners = new Set<() => void>();
  let impactMounted: { destroy(): void } | null = null;
  const impactCtx = {
    views: {
      ui: () => {
        const p = saveState;
        if (!p || !p.open) {
          return {
            titleText: '',
            subtitleText: '',
            compatLabel: '',
            gateSummaryText: '',
            commitBtnLabel: 'Commit to Live',
            open: false,
            showStrategies: false,
            showGateBanner: false,
            hasAlerts: false,
            preparing: false,
            hasCards: false,
            hasChangedPaths: false,
            disableCancel: false,
            disableCommit: true,
            strategies: [],
            alerts: [],
            cards: [],
            files: [],
          };
        }
        const isHardBlocked =
          p.compatibility === 'blockedByLock' || p.compatibility === 'hasConflicts';
        const hasSoftWarnings =
          p.compatibility === 'needsDependencies' || p.compatibility === 'hasDiagnostics';
        const activeKey =
          p.strategy.kind === 'detach'
            ? 'detach'
            : p.strategy.kind === 'fork'
              ? 'fork'
              : p.strategy.includeSharedTokens
                ? 'upstream-tokens'
                : 'upstream';
        const showStrategies = Boolean(p.elementScopeLabel && p.scopeFile && p.scopeElementId);
        const showGateBanner = p.gateVerdict?.status === 'requireReview';
        const alerts: Array<{ id: string; textVal: string; isError: boolean }> = [];
        if (p.lockedConflicts.length > 0) {
          alerts.push({
            id: 'locks',
            textVal: `Active FieldLock(s) prevent modifying: ${p.lockedConflicts.join(', ')}`,
            isError: true,
          });
        }
        p.compositionConflicts.forEach((c, idx) =>
          alerts.push({ id: `comp-${idx}`, textVal: `${c.path}: ${c.reason}`, isError: true }),
        );
        if (p.missingDependencyPaths.length > 0) {
          alerts.push({
            id: 'deps',
            textVal: `Missing dependencies: ${p.missingDependencyPaths.join(', ')}`,
            isError: false,
          });
        }
        p.diagnostics.slice(0, 4).forEach((d, idx) =>
          alerts.push({
            id: `diag-${idx}`,
            textVal: d.file ? `${d.file}: ${d.message}` : d.message,
            isError: false,
          }),
        );
        const cards = p.preparing
          ? []
          : p.cards.map((card) => {
              const hasVisualPair = Boolean(card.beforeImageUrl || card.afterImageUrl);
              const changeBadge =
                card.changeKind === 'added'
                  ? 'New'
                  : card.changeKind === 'removed'
                    ? 'Removed'
                    : '';
              return {
                id: `${card.targetId ?? 'default'}::${card.file}::${card.componentName}`,
                componentName: card.componentName,
                filePath: card.file,
                changeBadge,
                targetId: card.targetId ?? '',
                hopLabel: card.hopDepth === 0 ? 'Direct' : `Hop ${card.hopDepth}`,
                beforeUrl: card.beforeImageUrl ?? '',
                afterUrl: card.afterImageUrl ?? '',
                beforePlaceholder: card.changeKind === 'added' ? 'Not in Live' : 'No preview',
                afterPlaceholder: card.changeKind === 'removed' ? 'Removed in Draft' : 'No preview',
                diffSummary: card.diffSummary ?? '',
                visuallyChanged: card.visuallyChanged,
                selectable: false,
                hasChangeBadge: Boolean(changeBadge),
                hasTargetId: Boolean(card.targetId),
                hasVisualPair,
                hasBeforeImg: Boolean(card.beforeImageUrl),
                hasAfterImg: Boolean(card.afterImageUrl),
                hasDiffSummary: !hasVisualPair && Boolean(card.diffSummary),
                hasReasons: card.reasons.length > 0,
                reasons: card.reasons
                  .slice(0, 3)
                  .map((r, i) => ({ id: `${card.componentName}-r-${i}`, reasonText: r })),
              };
            });
        const showChangedPaths = !p.preparing && cards.length === 0 && p.changedPaths.length > 0;
        const gateTokens = p.gateVerdict?.touchedSharedTokens?.length
          ? ` Shared tokens: ${p.gateVerdict.touchedSharedTokens.join(', ')}`
          : '';
        return {
          titleText: p.elementScopeLabel
            ? `Prepare Commit · ${p.elementScopeLabel}`
            : 'Prepare Commit · Shared Component Review',
          subtitleText: `${p.changedPaths.length} ${p.changedPaths.length === 1 ? 'file' : 'files'} · ${p.affectedComponentCount} ${p.affectedComponentCount === 1 ? 'component' : 'components'} in blast radius`,
          compatLabel: LIVE_BAR_COMPAT_LABELS[p.compatibility] ?? p.compatibility,
          gateSummaryText: showGateBanner
            ? `Refactor Radar: ${p.gateVerdict?.surpriseReason || 'This edit reaches beyond the local scope.'}${gateTokens}`
            : '',
          commitBtnLabel: saving
            ? 'Committing…'
            : hasSoftWarnings
              ? 'Commit with Warnings'
              : 'Commit to Live',
          open: p.open,
          showStrategies,
          showGateBanner,
          hasAlerts: alerts.length > 0,
          preparing: p.preparing,
          hasCards: !p.preparing && cards.length > 0,
          hasChangedPaths: showChangedPaths,
          disableCancel: saving,
          disableCommit:
            p.preparing ||
            saving ||
            isHardBlocked ||
            !p.preparedBeatId ||
            !p.preparedTreeSha256 ||
            !p.preparedMainTreeSha256,
          strategies: showStrategies
            ? LIVE_BAR_IMPACT_STRATEGIES.map((o) => ({
                id: o.id,
                label: o.label,
                hint: o.hint,
                testId: `impact-strategy-${o.id}`,
                active: activeKey === o.id,
                disabled: p.preparing || saving,
              }))
            : [],
          alerts,
          cards,
          files: showChangedPaths ? p.changedPaths.map((fp) => ({ id: fp, pathLabel: fp })) : [],
        };
      },
    },
    in: {
      strategySelected: (ev: { id: string }) => {
        const found = LIVE_BAR_IMPACT_STRATEGIES.find((o) => o.id === ev.id);
        if (!found || !saveState || !config?.sessionId) return;
        const nextStrategy = found.value;
        const reqSeq = ++strategyPrepareSeq;
        const currentScope = {
          file: saveState.scopeFile,
          nodeId: saveState.scopeElementId,
          componentName: saveState.scopeComponentName,
        };
        // Immediately invalidate previous review tokens and re-prepare the EXACT chosen strategy
        // so the user never commits an unpreviewed composition!
        saveState = {
          ...saveState,
          strategy: nextStrategy,
          preparing: true,
          preparedBeatId: undefined,
          preparedTreeSha256: undefined,
          preparedMainTreeSha256: undefined,
        };
        render();
        const sid = config.sessionId;
        const refName = config.refName;
        void prepareLiveDraftSave(
          fetch,
          sid,
          refName,
          currentScope.file && currentScope.componentName ? currentScope : undefined,
          nextStrategy,
          currentScope.file,
          currentScope.nodeId,
        )
          .then((prep) => {
            if (
              destroyed ||
              !saveState ||
              reqSeq !== strategyPrepareSeq ||
              config?.sessionId !== sid ||
              config?.refName !== refName ||
              saveState.strategy !== nextStrategy
            ) {
              return;
            }
            if (!prep.ok || !prep.payload) {
              saveState = { ...saveState, preparing: false };
              showToast(prep.error ?? 'Failed to re-prepare chosen strategy', 'error');
              render();
              return;
            }
            saveState = {
              ...saveState,
              preparing: false,
              compatibility: prep.payload.compatibility ?? 'clean',
              changedPaths: prep.payload.changedPaths ?? [],
              affectedComponentCount:
                prep.payload.affectedComponentCount ?? prep.payload.impactGallery?.length ?? 0,
              gateVerdict: prep.payload.gateVerdict ?? null,
              cards: prep.payload.impactGallery ?? [],
              lockedConflicts: prep.payload.lockedConflicts ?? [],
              compositionConflicts: prep.payload.compositionConflicts ?? [],
              missingDependencyPaths: prep.payload.missingDependencyPaths ?? [],
              diagnostics: prep.payload.diagnostics ?? [],
              preparedBeatId: prep.payload.beatId,
              preparedTreeSha256: prep.payload.draftTreeSha256,
              preparedMainTreeSha256: prep.payload.mainTreeSha256,
            };
            render();
          })
          .catch((err) => {
            if (
              destroyed ||
              !saveState ||
              reqSeq !== strategyPrepareSeq ||
              config?.sessionId !== sid ||
              config?.refName !== refName
            ) {
              return;
            }
            saveState = { ...saveState, preparing: false };
            showToast(err instanceof Error ? err.message : 'Failed to prepare strategy', 'error');
            render();
          });
      },
      cardClicked: () => {},
      cancelClicked: () => {
        strategyPrepareSeq += 1;
        saveState = null;
        render();
      },
      commitClicked: () => {
        if (!saveState || saveState.preparing) return;
        const allowWarnings =
          saveState.compatibility === 'needsDependencies' ||
          saveState.compatibility === 'hasDiagnostics';
        void commitSaveToDisk(
          saveState.sessionId,
          saveState.refName,
          saveState.strategy,
          saveState.scopeFile,
          saveState.scopeElementId,
          saveState.preparedBeatId,
          saveState.preparedTreeSha256,
          saveState.preparedMainTreeSha256,
          allowWarnings,
        );
      },
    },
    subscribe: (fn: () => void) => {
      impactListeners.add(fn);
      return () => impactListeners.delete(fn);
    },
  };

  // ── 5. Calm StatusToast ──
  const toastWrap = document.createElement('div');
  toastWrap.style.cssText = 'display:none;position:fixed;right:16px;bottom:72px;pointer-events:auto;';
  const toastHandle = createStatusToast({ kind: 'info', role: 'status', text: '' });
  const onDismissToast = () => {
    toast = null;
    if (toastTimer !== null) {
      window.clearTimeout(toastTimer);
      toastTimer = null;
    }
    render();
  };
  toastHandle.nodes.dismissBtn?.addEventListener('click', onDismissToast);
  toastWrap.appendChild(toastHandle.root);
  root.appendChild(toastWrap);

  // ── 6. Concentric KitFloatingPill ──
  const pillWrap = document.createElement('div');
  pillWrap.style.cssText = [
    'position:fixed',
    'left:50%',
    'bottom:16px',
    'transform:translateX(-50%)',
    'pointer-events:auto',
    'display:flex',
    'align-items:center',
    'gap:8px',
  ].join(';');
  const pillHandle = createKitFloatingPill();
  pillWrap.appendChild(pillHandle.root);
  root.appendChild(pillWrap);

  // Reusable pill children (zero allocations on state sync!)
  const openBtn = makeIconButton(createIconSparkles, {
    size: 'pill',
    iconSize: 'sm',
    tone: 'ghost',
    title: 'Dotwork Live Design (⌘.)',
    ariaLabel: 'Open Dotwork Live Design',
    onClick: () => {
      armed = true;
      targeting = true;
      syncTargetingListeners();
      render();
    },
  });
  const idleWorkingDot = createKitDot({ tone: 'prop' });

  const workingSpan = document.createElement('span');
  workingSpan.style.cssText =
    'display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 8px;white-space:nowrap;';
  const workingDot = createKitDot({ tone: 'prop' });
  const workingTextNode = document.createTextNode('');
  const workingTextHandle = createKitText({
    role: 'caption',
    tone: 'primary',
    weight: 'medium',
    children: workingTextNode,
  });
  workingSpan.appendChild(workingDot.root);
  workingSpan.appendChild(workingTextHandle.root);

  const commentBtn = makeIconButton(createIconComment, {
    size: 'pill',
    iconSize: 'sm',
    tone: 'ghost',
    title: 'Pick element to comment',
    ariaLabel: 'Toggle pin targeting',
    onClick: () => {
      targeting = !targeting;
      if (!targeting) hoverHit = null;
      syncTargetingListeners();
      render();
    },
  });
  const changesDivider = makeDivider();
  const compareBtn = makeIconButton(createIconSplit, {
    size: 'pill',
    iconSize: 'sm',
    tone: 'ghost',
    title: 'Compare against disk',
    ariaLabel: 'Toggle disk compare',
    onClick: () => void handleToggleCompare(),
  });
  const revertBtn = makeIconButton(createIconUndo, {
    size: 'pill',
    iconSize: 'sm',
    tone: 'ghost',
    title: 'Revert changes',
    ariaLabel: 'Revert changes',
    onClick: () => void handleRevertDraft(),
  });
  const keepBtn = makeButton({
    tone: 'solid',
    size: 'bar',
    label: 'Keep',
    title: 'Apply changes to disk',
    onClick: () => void handleKeepDraft(),
  });

  const editorDivider = makeDivider();
  const editorBtn = makeIconButton(createIconArrowUpRight, {
    size: 'pill',
    iconSize: 'sm',
    tone: 'ghost',
    title: 'Open in Studio',
    ariaLabel: 'Open in Studio',
    onClick: () => handleOpenEditor(activeHit),
  });

  const closeDivider = makeDivider();
  const minimizeBtn = makeIconButton(createIconClose, {
    size: 'pill',
    iconSize: 'xs',
    tone: 'ghost',
    title: 'Minimize (Esc)',
    ariaLabel: 'Minimize live bar',
    onClick: () => {
      armed = false;
      targeting = false;
      hoverHit = null;
      activeHit = null;
      activePinId = null;
      syncTargetingListeners();
      render();
    },
  });

  let lastPillLayoutKey = '';

  // ── Helpers & Actions ──
  function showToast(text: string, tone: 'info' | 'ok' | 'error' = 'info') {
    toast = { text, tone };
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast = null;
      toastTimer = null;
      render();
    }, 3200);
    render();
  }

  function handleOpenEditor(hit?: LiveDomHit | null) {
    const handoff = config?.editorHandoff;
    if (!handoff || !config?.sessionId) return;
    const ctx = {
      sessionId: config.sessionId,
      refName: config.refName,
      pcId: hit?.pcId,
      file: hit?.file,
      nodeId: hit?.nodeId,
      componentName: hit?.componentName,
      layerId: hit?.layerId,
    };
    if (handoff.mode === 'event') {
      window.dispatchEvent(
        new CustomEvent(handoff.eventName || 'dotwork:open-editor', {
          detail: { ...ctx, target: hit ? toLiveHitTarget(hit) : null },
        }),
      );
      return;
    }
    if (!handoff.urlTemplate) return;
    const url = resolveEditorHandoffUrl(handoff.urlTemplate, ctx);
    if (handoff.mode === 'deeplink') {
      window.location.assign(url);
    } else {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  }

  let configReqSeq = 0;
  let appliedConfigReqSeq = 0;
  let appliedTreeSha: string | null = null;
  let activeFlightTreeSha: string | null = null;
  let flightSetAtConfigSeq = 0;
  let activeSaveOpSeq = 0;
  let lastSettledHmrGen = 0;
  let lastSettledScopeKey = '';
  let lastSettledEpoch = '';
  let authoritativeHmrEpoch: string | null = null;
  const retiredHmrEpochs = new Set<string>();
  let settlementRaf = 0;
  let lastSettledTreeSha: string | null = null;

  function resetHmrSettlementScope(nextScopeKey: string, nextEpoch = '') {
    if (settlementRaf) {
      cancelAnimationFrame(settlementRaf);
      settlementRaf = 0;
    }
    lastSettledScopeKey = nextScopeKey;
    lastSettledEpoch = nextEpoch;
    lastSettledHmrGen = 0;
    lastSettledTreeSha = null;
  }

  function setFlightCss(treeSha: string, patch: Record<string, string>) {
    // Only skip flight CSS if this EXACT revision is the currently settled tip in
    // the active `(sessionId, refName, epoch)` scope (never permanently suppressing a reverted hash!).
    if (treeSha && lastSettledTreeSha === treeSha) return;
    activeFlightTreeSha = treeSha;
    flightSetAtConfigSeq = configReqSeq;
    applyFlightCssPatch(treeSha, patch);
  }

  function dropFlightCss() {
    activeFlightTreeSha = null;
    clearFlightCssPatch();
  }

  function effectiveTreeShaForConfig(cfg: BarConfigResponse | null): string {
    if (!cfg) return '';
    if (cfg.mode === 'disk' || !cfg.manifest?.hasDraft) {
      return cfg.manifest?.mainTreeSha256 ?? '';
    }
    return cfg.manifest?.draftTreeSha256 ?? cfg.manifest?.mainTreeSha256 ?? '';
  }

  async function refreshConfig(): Promise<boolean> {
    const reqSeq = ++configReqSeq;
    try {
      const res = await fetch('/__dotwork/config', { cache: 'no-store' });
      if (!res.ok || destroyed || reqSeq < appliedConfigReqSeq) return false;
      const data = (await res.json()) as BarConfigResponse;
      if (destroyed || reqSeq < appliedConfigReqSeq) return false;
      const incomingManifest = data.manifest as
        | {
            authorityInstanceId?: string;
            sessionIncarnation?: number | string;
            manifestVersion?: number;
            projectionGen?: number;
            refName?: string;
          }
        | undefined;
      if (
        incomingManifest &&
        !shouldAcceptLiveBarManifest(coreState.lastManifestFence, {
          authorityInstanceId: incomingManifest.authorityInstanceId,
          sessionIncarnation: incomingManifest.sessionIncarnation,
          manifestVersion: incomingManifest.manifestVersion,
          projectionGen: incomingManifest.projectionGen,
          refName: incomingManifest.refName ?? data.refName,
        })
      ) {
        return false;
      }
      if (incomingManifest) {
        coreState = reduceLiveBarCore(coreState, {
          type: 'accept_manifest',
          fence: {
            authorityInstanceId: incomingManifest.authorityInstanceId,
            sessionIncarnation: incomingManifest.sessionIncarnation,
            manifestVersion: incomingManifest.manifestVersion,
            projectionGen: incomingManifest.projectionGen,
            refName: incomingManifest.refName ?? data.refName,
          },
        });
      }
      appliedConfigReqSeq = reqSeq;
      const prevSessionId = config?.sessionId;
      const prevAuthorityId = config?.manifest?.authorityInstanceId;
      const prevIncarnation = config?.manifest?.sessionIncarnation;
      const prevRefName = config?.refName;
      const prevMode = config?.mode;
      const nextTreeSha = effectiveTreeShaForConfig(data);
      const contextChanged =
        (prevSessionId !== undefined && prevSessionId !== data.sessionId) ||
        (prevRefName !== undefined && prevRefName !== data.refName) ||
        (prevMode !== undefined && prevMode !== data.mode) ||
        (appliedTreeSha !== null && appliedTreeSha !== nextTreeSha);
      const nextEpoch = typeof data.hmrEpoch === 'string' ? data.hmrEpoch.trim() : '';
      if (nextEpoch) {
        if (authoritativeHmrEpoch && authoritativeHmrEpoch !== nextEpoch) {
          retiredHmrEpochs.add(authoritativeHmrEpoch);
          resetHmrSettlementScope(`${data.sessionId}|${data.refName}|${nextEpoch}`, nextEpoch);
        }
        authoritativeHmrEpoch = nextEpoch;
      }
      if (
        (prevSessionId !== undefined && prevSessionId !== data.sessionId) ||
        (prevRefName !== undefined && prevRefName !== data.refName)
      ) {
        resetHmrSettlementScope(
          `${data.sessionId}|${data.refName}|${authoritativeHmrEpoch ?? ''}`,
          authoritativeHmrEpoch ?? '',
        );
      } else if (appliedTreeSha !== null && appliedTreeSha !== nextTreeSha) {
        lastSettledTreeSha = null;
      }
      appliedTreeSha = nextTreeSha;
      config = data;
      coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: data.mode });
      // Clear stale sourceMap immediately on (sessionId, refName, mode, treeSha)
      // change so old provenance NEVER leaks across config or revision changes!
      if (contextChanged) {
        sourceMap = null;
      }
      // Invalidate any open review modal if owning session or refName changed!
      if (
        saveState &&
        (saveState.sessionId !== data.sessionId || saveState.refName !== data.refName)
      ) {
        strategyPrepareSeq += 1;
        saveState = null;
      }
      const nextAuthorityId = data.manifest?.authorityInstanceId;
      const nextIncarnation = data.manifest?.sessionIncarnation;
      const authorityChanged =
        (prevAuthorityId !== undefined &&
          nextAuthorityId !== undefined &&
          prevAuthorityId !== nextAuthorityId) ||
        (prevIncarnation !== undefined &&
          nextIncarnation !== undefined &&
          prevIncarnation !== nextIncarnation);
      if (data.sessionId && (data.sessionId !== prevSessionId || authorityChanged)) {
        connectSse(data.sessionId);
      } else if (prevRefName && prevRefName !== data.refName) {
        dropFlightCss();
        if (data.sessionId) {
          coreState = reduceLiveBarCore(coreState, { type: 'reset_cursor' });
          connectLiveManifestSse(data.sessionId);
        }
      }
      // If an authoritative config fetch started strictly AFTER `setFlightCss`
      // reports a different live `treeSha` (or disk/no-draft mode), any delayed older flight CSS
      // patch is obsolete and MUST be dropped immediately!
      if (
        activeFlightTreeSha !== null &&
        (data.mode === 'disk' ||
          !data.manifest?.hasDraft ||
          (reqSeq > flightSetAtConfigSeq &&
            nextTreeSha.length > 0 &&
            activeFlightTreeSha !== nextTreeSha))
      ) {
        dropFlightCss();
      }
      render();
      if (data.sessionId) {
        const smSessionId = data.sessionId;
        const smRefName = data.refName;
        const smMode = data.mode;
        const smEffectiveRef = smMode === 'disk' || !data.manifest?.hasDraft ? 'main' : smRefName;
        const smExpectedTree = nextTreeSha;
        // Request the exact `smEffectiveRef` being rendered (falling back to `main` when
        // there is no active draft), AND require non-empty matching `(refName, treeSha256)`!
        const smRes = await fetch(
          `/__dotwork/api/sessions/${encodeURIComponent(smSessionId)}/draft/source-map?ref=${encodeURIComponent(smEffectiveRef)}`,
          { cache: 'no-store' },
        );
        if (
          smRes.ok &&
          !destroyed &&
          reqSeq === appliedConfigReqSeq &&
          config?.sessionId === smSessionId &&
          config?.refName === smRefName &&
          config?.mode === smMode &&
          appliedTreeSha === smExpectedTree
        ) {
          const smData = (await smRes.json()) as {
            refName?: string;
            treeSha256?: string;
            sourceMap?: PcSourceMap;
          };
          const refMatches = typeof smData.refName === 'string' && smData.refName === smEffectiveRef;
          // Require BOTH a known nonempty expected tree AND an exact match from the daemon!
          const treeMatches =
            smExpectedTree.length > 0 &&
            typeof smData.treeSha256 === 'string' &&
            smData.treeSha256 === smExpectedTree;
          if (
            smData.sourceMap &&
            refMatches &&
            treeMatches &&
            reqSeq === appliedConfigReqSeq &&
            config?.sessionId === smSessionId &&
            config?.refName === smRefName &&
            config?.mode === smMode &&
            appliedTreeSha === smExpectedTree
          ) {
            sourceMap = smData.sourceMap;
          }
        }
      }
      return true;
    } catch {
      // Daemon offline / restarting
      return false;
    }
  }

  async function dispatchPinTurn(pinId: string, hit: LiveDomHit, prompt: string) {
    if (!config?.sessionId) return;
    workingLabel = `Editing ${hit.label}`;
    halo = {
      x: hit.rect.x,
      y: hit.rect.y,
      width: hit.rect.width,
      height: hit.rect.height,
      authorName: 'Dotwork AI',
      authorColor: '#c2ade0',
      label: `Editing ${hit.label}…`,
      instanceIndex: 0,
      instanceCount: Math.max(1, hit.visibleInstances),
    };
    pins = pins.map((p) => (p.id === pinId ? { ...p, status: 'working' } : p));
    render();

    // Capture interaction generation, sessionId, and refName BEFORE dispatching `/draft/pin-turn`
    // so an in-flight pin response can NEVER overwrite disk comparison mode, another Take/session,
    // or a newer review/dismissal!
    const pinReqSeq = ++strategyPrepareSeq;
    const pinSessionId = config.sessionId;
    const pinRefName = config.refName;

    try {
      const res = await fetch(
        `/__dotwork/api/sessions/${encodeURIComponent(pinSessionId)}/draft/pin-turn`,
        {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({
            prompt,
            refName: pinRefName,
            target: {
              pcId: hit.pcId,
              instId: hit.instId,
              layerId: hit.layerId,
              layerLabel: hit.layerLabel,
              engineKind: hit.engineKind,
              file: hit.file,
              nodeId: hit.nodeId,
              componentName: hit.componentName,
              elementName: hit.elementName,
              instancePath: hit.instancePath,
              srcHint: hit.srcHint,
              tagName: hit.tagName,
              textPreview: hit.textPreview,
              x: hit.rect.x,
              y: hit.rect.y,
            },
          }),
        },
      );
      let data: {
        ok?: boolean;
        mode?: 'applied' | 'mcp_queued' | 'error';
        threadId?: string;
        reply?: string;
        error?: string;
        treeSha256?: string;
        liveCssPatch?: Record<string, string>;
        gateVerdict?: ImpactGateBanner;
        impactGallery?: ImpactGalleryCardItem[];
        changedPaths?: Array<{ path: string }>;
        affectedComponentCount?: number;
        compatibility?: PreparedSaveState['compatibility'];
      } = {};
      try {
        const parsed = await res.json();
        if (parsed && typeof parsed === 'object') {
          data = parsed as typeof data;
        }
      } catch {
        data = {};
      }

      if (destroyed) return;

      const appendPinReply = (
        p: LivePinRecord,
        nextStatus: LivePinRecord['status'],
        replyText: string | undefined,
      ): LivePinRecord => {
        const baseEntries: LivePinEntry[] = p.entries ?? [
          { id: `${p.id}-u`, author: 'user', text: p.prompt, atMs: p.createdAt },
        ];
        const nextEntries = replyText
          ? [
              ...baseEntries,
              {
                id: `${p.id}-r-${baseEntries.length}`,
                author: 'designer' as const,
                text: replyText,
                atMs: Date.now(),
              },
            ]
          : baseEntries;
        return {
          ...p,
          threadId: data.threadId ?? p.threadId,
          status: nextStatus,
          reply: replyText ?? p.reply,
          entries: nextEntries,
        };
      };

      const isValidPinSuccess =
        res.ok && data.ok === true && (data.mode === 'applied' || data.mode === 'mcp_queued');
      const pinStillCurrent =
        pinReqSeq === strategyPrepareSeq &&
        config?.sessionId === pinSessionId &&
        config?.refName === pinRefName;
      if (
        isValidPinSuccess &&
        pinStillCurrent &&
        coreState.compareMode !== 'disk' &&
        data.liveCssPatch &&
        data.treeSha256
      ) {
        setFlightCss(data.treeSha256, data.liveCssPatch);
      }

      if (!isValidPinSuccess) {
        const errMsg = data.error ?? `Edit failed (HTTP ${res.status}).`;
        pins = pins.map((p) => (p.id === pinId ? appendPinReply(p, 'error', errMsg) : p));
        showToast(errMsg, 'error');
      } else if (data.mode === 'mcp_queued') {
        pins = pins.map((p) => (p.id === pinId ? appendPinReply(p, 'mcp_queued', data.reply) : p));
        showToast(data.reply ?? 'Sent to connected agent (MCP).', 'info');
      } else {
        pins = pins.map((p) => (p.id === pinId ? appendPinReply(p, 'applied', data.reply) : p));
        showToast(data.reply ?? 'Updated live.', 'ok');
        await refreshConfig();

        // Only open the impact review if no newer interaction (disk-compare toggle, review modal,
        // dismissal, or session/ref switch) occurred while `/draft/pin-turn` or `/draft/prepare`
        // was in flight AND the user is not currently inspecting disk compare mode!
        const isPinModalContextCurrent = () =>
          !destroyed &&
          pinReqSeq === strategyPrepareSeq &&
          coreState.compareMode !== 'disk' &&
          config?.sessionId === pinSessionId &&
          config?.refName === pinRefName;
        if (isPinModalContextCurrent()) {
          const prep = await prepareLiveDraftSave(fetch, pinSessionId, pinRefName, {
            file: hit.file,
            nodeId: hit.nodeId,
            componentName: hit.componentName,
          });
          if (!isPinModalContextCurrent()) {
            return;
          }
          if (prep.ok && prep.payload && prep.needsReview) {
            saveState = {
              open: true,
              preparing: false,
              sessionId: pinSessionId,
              refName: pinRefName,
              compatibility: prep.payload.compatibility ?? 'clean',
              changedPaths: prep.payload.changedPaths ?? [],
              affectedComponentCount:
                prep.payload.affectedComponentCount ?? prep.payload.impactGallery?.length ?? 0,
              strategy: { kind: 'upstream', includeSharedTokens: true },
              gateVerdict: prep.payload.gateVerdict ?? null,
              cards: prep.payload.impactGallery ?? [],
              lockedConflicts: prep.payload.lockedConflicts ?? [],
              compositionConflicts: prep.payload.compositionConflicts ?? [],
              missingDependencyPaths: prep.payload.missingDependencyPaths ?? [],
              diagnostics: prep.payload.diagnostics ?? [],
              elementScopeLabel: hit.badge,
              scopeFile: hit.file,
              scopeElementId: hit.nodeId,
              scopeComponentName: hit.componentName,
              preparedBeatId: prep.payload.beatId,
              preparedTreeSha256: prep.payload.draftTreeSha256,
              preparedMainTreeSha256: prep.payload.mainTreeSha256,
            };
          } else if (!prep.ok) {
            showToast(prep.error ?? 'Failed to prepare impact review', 'error');
          }
        }
      }
    } catch (err) {
      if (destroyed) return;
      showToast(err instanceof Error ? err.message : 'Request failed', 'error');
      pins = pins.map((p) => (p.id === pinId ? { ...p, status: 'error' } : p));
    } finally {
      if (!destroyed) {
        workingLabel = null;
        render();
        if (haloClearTimer !== null) window.clearTimeout(haloClearTimer);
        haloClearTimer = window.setTimeout(() => {
          halo = null;
          haloClearTimer = null;
          render();
        }, 900);
      }
    }
  }

  function handleSubmitDraftPin(text: string) {
    if (!activeHit || !text.trim()) return;
    const hit = activeHit;
    const clean = text.trim();
    const pinId = `pin-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    pins = [
      ...pins,
      {
        id: pinId,
        hit,
        prompt: clean,
        status: 'working',
        createdAt: Date.now(),
      },
    ];
    activeHit = null;
    activePinId = pinId;
    render();
    void dispatchPinTurn(pinId, hit, clean);
  }

  let compareReqSeq = 0;

  async function handleToggleCompare() {
    const reqSeq = ++compareReqSeq;
    const prevMode = coreState.compareMode;
    const nextMode: 'draft' | 'disk' = coreState.compareMode === 'draft' ? 'disk' : 'draft';
    strategyPrepareSeq += 1;
    dropFlightCss();
    coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: nextMode });
    render();
    try {
      const result = await toggleCompareMode(fetch, nextMode);
      // Ignore stale completions from superseded rapid compare toggles!
      if (destroyed || reqSeq !== compareReqSeq) {
        return;
      }
      if (!result.ok) {
        coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: prevMode });
        await refreshConfig().catch(() => {});
        if (!destroyed && reqSeq === compareReqSeq) {
          render();
          showToast(result.error ?? 'Failed to switch compare mode', 'error');
        }
        return;
      }
      showToast(nextMode === 'disk' ? 'Showing original disk files' : 'Showing live state', 'info');
    } catch {
      if (destroyed || reqSeq !== compareReqSeq) {
        return;
      }
      coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: prevMode });
      await refreshConfig().catch(() => {});
      if (!destroyed && reqSeq === compareReqSeq) {
        render();
        showToast('Failed to switch compare mode', 'error');
      }
    }
  }

  async function handleKeepDraft() {
    if (!config?.sessionId || saving) return;
    const keepSeq = ++strategyPrepareSeq;
    activeSaveOpSeq = keepSeq;
    const keepSessionId = config.sessionId;
    const keepRefName = config.refName;
    // Bind auto-Keep to the exact revision the user actually saw when clicking Keep!
    const displayedDraftTreeSha = config.manifest?.draftTreeSha256 ?? '';
    const displayedMainTreeSha = config.manifest?.mainTreeSha256 ?? '';
    const isCurrentKeepContext = () =>
      !destroyed &&
      keepSeq === strategyPrepareSeq &&
      config?.sessionId === keepSessionId &&
      config?.refName === keepRefName;
    saving = true;
    render();
    const latestPin = pins[pins.length - 1];
    const scopeHint = latestPin?.hit
      ? {
          file: latestPin.hit.file,
          nodeId: latestPin.hit.nodeId,
          componentName: latestPin.hit.componentName,
        }
      : undefined;
    try {
      const prep = await prepareLiveDraftSave(
        fetch,
        keepSessionId,
        keepRefName,
        scopeHint,
      );
      if (!isCurrentKeepContext()) {
        return;
      }
      if (!prep.ok || !prep.payload) {
        showToast(prep.error ?? 'Failed to prepare save', 'error');
        return;
      }
      const revisionDrifted =
        (displayedDraftTreeSha.length > 0 &&
          typeof prep.payload.draftTreeSha256 === 'string' &&
          prep.payload.draftTreeSha256.length > 0 &&
          prep.payload.draftTreeSha256 !== displayedDraftTreeSha) ||
        (displayedMainTreeSha.length > 0 &&
          typeof prep.payload.mainTreeSha256 === 'string' &&
          prep.payload.mainTreeSha256.length > 0 &&
          prep.payload.mainTreeSha256 !== displayedMainTreeSha);
      if (prep.needsReview || revisionDrifted) {
        saveState = {
          open: true,
          preparing: false,
          sessionId: keepSessionId,
          refName: keepRefName,
          compatibility: prep.payload.compatibility ?? 'clean',
          changedPaths: prep.payload.changedPaths ?? [],
          affectedComponentCount:
            prep.payload.affectedComponentCount ?? prep.payload.impactGallery?.length ?? 0,
          strategy: { kind: 'upstream', includeSharedTokens: true },
          gateVerdict: prep.payload.gateVerdict ?? null,
          cards: prep.payload.impactGallery ?? [],
          lockedConflicts: prep.payload.lockedConflicts ?? [],
          compositionConflicts: prep.payload.compositionConflicts ?? [],
          missingDependencyPaths: prep.payload.missingDependencyPaths ?? [],
          diagnostics: prep.payload.diagnostics ?? [],
          elementScopeLabel: latestPin?.hit?.badge ?? null,
          scopeFile: latestPin?.hit?.file,
          scopeElementId: latestPin?.hit?.nodeId,
          scopeComponentName: latestPin?.hit?.componentName,
          preparedBeatId: prep.payload.beatId,
          preparedTreeSha256: prep.payload.draftTreeSha256,
          preparedMainTreeSha256: prep.payload.mainTreeSha256,
        };
        if (revisionDrifted && !prep.needsReview) {
          showToast(
            'Draft changed while preparing — review updated changes before saving',
            'info',
          );
        }
        return;
      }
      const autoBeatId = prep.payload.beatId;
      const autoTreeSha = prep.payload.draftTreeSha256;
      const autoMainTreeSha = prep.payload.mainTreeSha256;
      await commitSaveToDisk(
        keepSessionId,
        keepRefName,
        { kind: 'upstream', includeSharedTokens: true },
        undefined,
        undefined,
        autoBeatId,
        autoTreeSha,
        autoMainTreeSha,
        false,
      );
      return;
    } catch (err) {
      if (isCurrentKeepContext()) {
        showToast(err instanceof Error ? err.message : 'Failed to prepare save', 'error');
      }
      return;
    } finally {
      if (activeSaveOpSeq === keepSeq) {
        saving = false;
        render();
      }
    }
  }

  async function commitSaveToDisk(
    targetSessionId: string,
    targetRefName: string,
    strategy?: ImpactGraftStrategy,
    scopeFile?: string,
    scopeElementId?: string,
    expectedBeatId?: string,
    expectedTreeSha256?: string,
    expectedMainTreeSha256?: string,
    allowWarnings = false,
  ) {
    if (!targetSessionId) return;
    const saveOpSeq = ++strategyPrepareSeq;
    activeSaveOpSeq = saveOpSeq;
    saving = true;
    render();
    const isCurrentSaveContext = () =>
      !destroyed &&
      saveOpSeq === strategyPrepareSeq &&
      config?.sessionId === targetSessionId &&
      config?.refName === targetRefName;
    try {
      const result = await commitLiveDraftSave(fetch, {
        sessionId: targetSessionId,
        refName: targetRefName,
        strategy,
        scopeFile,
        scopeElementId,
        expectedBeatId,
        expectedTreeSha256,
        expectedMainTreeSha256,
        allowWarnings,
      });
      // Guard ALL post-Save UI effects (toasts, state clears, busy reset) against
      // stale completions after a session/ref switch or newer interaction!
      if (!isCurrentSaveContext()) {
        return;
      }
      if (!result.ok) {
        showToast(result.error ?? 'Save failed', 'error');
        return;
      }
      dropFlightCss();
      const postRefreshSeq = ++strategyPrepareSeq;
      saveState = null;
      coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: 'draft' });
      await refreshConfig();
      if (
        destroyed ||
        strategyPrepareSeq !== postRefreshSeq ||
        config?.sessionId !== targetSessionId ||
        config?.refName !== targetRefName
      ) {
        return;
      }
      const count = result.diskWrittenPaths?.length ?? 0;
      const warnings = [
        ...(result.regenerationWarnings ?? []),
        ...(result.persistenceWarning ? [result.persistenceWarning] : []),
      ];
      if (warnings.length > 0) {
        showToast(
          `Saved ${count} file${count === 1 ? '' : 's'} with warning: ${warnings[0]}`,
          'info',
        );
      } else {
        showToast(`Saved ${count} file${count === 1 ? '' : 's'}`, 'ok');
      }
    } catch (err) {
      if (isCurrentSaveContext()) {
        showToast(err instanceof Error ? err.message : 'Save failed', 'error');
      }
    } finally {
      if (activeSaveOpSeq === saveOpSeq) {
        saving = false;
        render();
      }
    }
  }

  async function handleRevertDraft() {
    if (!config?.sessionId) return;
    const revertOpSeq = ++strategyPrepareSeq;
    const targetSessionId = config.sessionId;
    const targetRefName = config.refName;
    const isCurrentRevertContext = () =>
      !destroyed &&
      revertOpSeq === strategyPrepareSeq &&
      config?.sessionId === targetSessionId &&
      config?.refName === targetRefName;
    const guards = {
      expectedBeatId: config.manifest?.draftBeatId ?? undefined,
      expectedTreeSha256: config.manifest?.draftTreeSha256 ?? undefined,
    };
    try {
      const result = await discardLiveDraft(fetch, targetSessionId, targetRefName, guards);
      // Guard ALL post-Revert UI effects (including error toasts) against
      // stale completions after session/ref switch or newer interaction!
      if (!isCurrentRevertContext()) {
        return;
      }
      if (!result.ok) {
        showToast(result.error ?? 'Failed to revert changes', 'error');
        return;
      }
      dropFlightCss();
      const postRefreshSeq = ++strategyPrepareSeq;
      saveState = null;
      pins = [];
      activePinId = null;
      coreState = reduceLiveBarCore(coreState, { type: 'set_compare_mode', mode: 'draft' });
      await refreshConfig();
      if (
        !destroyed &&
        strategyPrepareSeq === postRefreshSeq &&
        config?.sessionId === targetSessionId &&
        config?.refName === targetRefName
      ) {
        if (result.durabilityWarnings && result.durabilityWarnings.length > 0) {
          showToast(`Reverted with warning: ${result.durabilityWarnings[0]}`, 'error');
        } else {
          showToast('Reverted changes', 'info');
        }
      }
    } catch {
      if (isCurrentRevertContext()) {
        showToast('Failed to revert changes', 'error');
      }
    }
  }

  // ── Render projection (pure imperative sync onto Direct-DOM handles) ──
  function projectStagePins(): StagePinItem[] {
    return pins.map((pin, idx) => {
      const liveRect = pin.hit.element.isConnected
        ? pin.hit.element.getBoundingClientRect()
        : pin.hit.rect;
      const worldX = liveRect.x + Math.min(liveRect.width - 14, Math.max(14, liveRect.width * 0.85));
      const worldY = liveRect.y + Math.min(20, Math.max(12, liveRect.height * 0.3));
      const entries: LivePinEntry[] =
        pin.entries && pin.entries.length > 0
          ? pin.entries
          : [
              {
                id: `${pin.id}-u`,
                author: 'user' as const,
                text: pin.prompt,
                atMs: pin.createdAt,
              },
              ...(pin.reply
                ? [
                    {
                      id: `${pin.id}-a`,
                      author: 'designer' as const,
                      text: pin.reply,
                      atMs: pin.createdAt + 1,
                    },
                  ]
                : []),
            ];
      return {
        id: pin.id,
        index: idx + 1,
        x: 0,
        y: 0,
        worldX,
        worldY,
        active: activePinId === pin.id,
        label: pin.prompt,
        entityName: pin.hit.label,
        activityLabel: pin.status === 'working' ? `Editing ${pin.hit.label}…` : null,
        replyCount: Math.max(0, entries.length - 1),
        resolved: pin.resolved,
        entries,
      };
    });
  }

  function projectDraftPin(): StageDraftPin | null {
    if (!activeHit) return null;
    const hit = activeHit;
    const rect = hit.element.isConnected ? hit.element.getBoundingClientRect() : hit.rect;
    const parentToChild = hit.breadcrumbs.slice(0, 3).reverse();
    return {
      x: 0,
      y: 0,
      worldX: rect.x + Math.min(rect.width, 240),
      worldY: rect.y + Math.min(rect.height, 28),
      entityName: hit.label,
      breadcrumbs: parentToChild.map((crumb) => ({
        label: crumb.label,
        onSelect: () => {
          activeHit = buildHitForElement(crumb.element, sourceMap);
          render();
        },
      })),
      headerActionLabel: config?.editorHandoff ? (config.editorHandoff.label ?? 'Studio') : undefined,
      onHeaderAction: config?.editorHandoff ? () => handleOpenEditor(hit) : undefined,
      submitLabel: 'Pin',
    };
  }

  function render() {
    if (destroyed) return;

    // 1. Hover target box
    if (targeting && hoverHit && !activeHit) {
      const r = hoverHit.rect;
      hoverBox.style.display = 'block';
      hoverBox.style.left = `${r.x}px`;
      hoverBox.style.top = `${r.y}px`;
      hoverBox.style.width = `${r.width}px`;
      hoverBox.style.height = `${r.height}px`;
      hoverBox.style.border = `1.5px solid ${
        hoverHit.isPaperclip ? 'var(--dw-accent, #85aed1)' : 'var(--dw-prop, #c2ade0)'
      }`;
      hoverBox.style.background = hoverHit.isPaperclip
        ? 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))'
        : 'var(--dw-propSoft, rgba(194, 173, 224, 0.14))';
      hoverBadge.textContent = hoverHit.badge;
      hoverBadge.style.background = hoverHit.isPaperclip
        ? 'var(--dw-accent, #85aed1)'
        : 'var(--dw-prop, #c2ade0)';
      if (r.x + 280 > window.innerWidth) {
        hoverBadge.style.left = '';
        hoverBadge.style.right = '0px';
      } else {
        hoverBadge.style.right = '';
        hoverBadge.style.left = '0px';
      }
      hoverBadge.style.top = r.y > 28 ? '-24px' : `${r.height + 4}px`;
    } else {
      hoverBox.style.display = 'none';
    }

    // 2. AttentionOverlay
    if (halo) {
      if (!attentionMounted) {
        attentionMounted = mountAttentionOverlayView(attentionHost, attentionCtx as never);
      }
      for (const fn of attentionListeners) fn();
    } else if (attentionMounted) {
      attentionMounted.destroy();
      attentionMounted = null;
    }

    // 3. PinOverlay
    if (armed || pins.length > 0) {
      currentPinOverlayData = {
        stageSize: viewportSize,
        transform: IDENTITY_TRANSFORM,
        pins: projectStagePins(),
        draftPin: projectDraftPin(),
        onPinClick: (pinId) => {
          activeHit = null;
          activePinId = activePinId === pinId ? null : pinId;
          render();
        },
        onPinClose: () => {
          activePinId = null;
          render();
        },
        onPinReply: (pinId, text) => {
          const targetPin = pins.find((p) => p.id === pinId);
          if (!targetPin) return;
          const clean = text.trim();
          if (!clean) return;
          pins = pins.map((p) => {
            if (p.id !== pinId) return p;
            const baseEntries: LivePinEntry[] = p.entries ?? [
              { id: `${p.id}-u`, author: 'user', text: p.prompt, atMs: p.createdAt },
              ...(p.reply
                ? [{ id: `${p.id}-a`, author: 'designer' as const, text: p.reply, atMs: p.createdAt + 1 }]
                : []),
            ];
            return {
              ...p,
              status: 'working',
              entries: [
                ...baseEntries,
                {
                  id: `${p.id}-u-${baseEntries.length}`,
                  author: 'user',
                  text: clean,
                  atMs: Date.now(),
                },
              ],
            };
          });
          render();
          void dispatchPinTurn(pinId, targetPin.hit, clean);
        },
        onPinToggleResolve: (pinId, nextResolved) => {
          pins = pins.map((p) => (p.id === pinId ? { ...p, resolved: nextResolved } : p));
          render();
        },
        onDraftPinSubmit: (text) => handleSubmitDraftPin(text),
        onDraftPinDismiss: () => {
          activeHit = null;
          render();
        },
      };
      if (!pinOverlayMounted) {
        pinOverlayMounted = mountPinOverlayStandalone(pinOverlayHost, pinOverlayCtx);
      }
      for (const fn of pinOverlayListeners) fn();
    } else if (pinOverlayMounted) {
      pinOverlayMounted.destroy();
      pinOverlayMounted = null;
    }

    // 4. ImpactGallery
    if (saveState?.open) {
      if (!impactMounted) {
        impactMounted = mountImpactGalleryView(impactHost, impactCtx as never);
      }
      for (const fn of impactListeners) fn();
    } else if (impactMounted) {
      impactMounted.destroy();
      impactMounted = null;
    }

    // 5. StatusToast
    if (toast) {
      toastHandle.update({
        kind: toast.tone === 'error' ? 'error' : 'info',
        role: toast.tone === 'error' ? 'alert' : 'status',
        text: toast.text,
      });
      toastWrap.style.display = '';
    } else {
      toastWrap.style.display = 'none';
    }

    // 6. Floating Pill
    const hasChanges = Boolean(config?.manifest?.hasDraft);
    const hasEditor = Boolean(config?.editorHandoff);
    const layoutKey = !armed
      ? `idle:${workingLabel ? 1 : 0}`
      : workingLabel
        ? 'working'
        : `armed:${hasChanges ? 1 : 0}:${hasEditor ? 1 : 0}`;

    if (layoutKey !== lastPillLayoutKey) {
      lastPillLayoutKey = layoutKey;
      const children: Node[] = [];
      if (!armed) {
        children.push(openBtn.handle.root);
        if (workingLabel) children.push(idleWorkingDot.root);
      } else if (workingLabel) {
        children.push(workingSpan);
      } else {
        children.push(commentBtn.handle.root);
        if (hasChanges) {
          children.push(changesDivider, compareBtn.handle.root, revertBtn.handle.root, keepBtn.handle.root);
        }
        if (hasEditor) {
          children.push(editorDivider, editorBtn.handle.root);
        }
        children.push(closeDivider, minimizeBtn.handle.root);
      }
      pillHandle.update({ children });
    }

    // Update dynamic pill button states in place
    if (workingLabel) {
      workingTextNode.data = workingLabel;
    }
    commentBtn.handle.update({ tone: targeting ? 'accent' : 'ghost' });
    commentBtn.button.title = targeting
      ? 'Click any element to comment (Esc)'
      : 'Pick element to comment';
    compareBtn.handle.update({ tone: coreState.compareMode === 'disk' ? 'accent' : 'ghost' });
    compareBtn.button.title =
      coreState.compareMode === 'disk' ? 'Back to live changes' : 'Compare against disk';
    keepBtn.button.disabled = saving;
    keepBtn.setLabel(saving ? 'Applying…' : 'Keep');
    if (config?.editorHandoff) {
      editorBtn.button.title = `Open in ${config.editorHandoff.label ?? 'Studio'}`;
    }
  }

  // ── SSE subscription (events + cursor-resumable `/draft/live-manifest` LiveView) ──
  let eventSource: EventSource | null = null;
  let eventSourceReconnectTimer: number | null = null;
  let liveManifestSource: EventSource | null = null;
  let liveManifestReconnectTimer: number | null = null;

  function connectLiveManifestSse(sessionId: string) {
    liveManifestSource?.close();
    liveManifestSource = null;
    if (liveManifestReconnectTimer !== null) {
      window.clearTimeout(liveManifestReconnectTimer);
      liveManifestReconnectTimer = null;
    }
    const qs = new URLSearchParams();
    if (config?.refName) qs.set('ref', config.refName);
    if (coreState.liveManifestCursor) qs.set('since', coreState.liveManifestCursor);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    const es = new EventSource(
      `/__dotwork/api/sessions/${encodeURIComponent(sessionId)}/draft/live-manifest${suffix}`,
    );
    es.onmessage = (ev: MessageEvent<string>) => {
      try {
        const frame = JSON.parse(ev.data) as {
          type?: string;
          cursor?: string;
        };
        // Rust `live-view` serializes frames with `#[serde(tag = "type")]`.
        // Advance `liveManifestCursor` ONLY AFTER `refreshConfig()` succeeds (or on `unchanged`).
        if (frame.type === 'revoke') {
          coreState = reduceLiveBarCore(coreState, { type: 'revoke' });
          es.close();
          if (liveManifestSource === es) liveManifestSource = null;
          return;
        }
        const incomingCursor =
          typeof frame.cursor === 'string' && frame.cursor.length > 0 ? frame.cursor : '';
        if (frame.type === 'unchanged') {
          if (incomingCursor) {
            coreState = reduceLiveBarCore(coreState, {
              type: 'advance_cursor',
              cursor: incomingCursor,
            });
          }
          return;
        }
        if (frame.type === 'replace') {
          dropFlightCss();
          void refreshConfig().then((applied) => {
            if (applied && incomingCursor && liveManifestSource === es && !destroyed) {
              coreState = reduceLiveBarCore(coreState, {
                type: 'advance_cursor',
                cursor: incomingCursor,
              });
            }
          });
        }
      } catch {
        // ignore malformed frame
      }
    };
    es.onerror = () => {
      es.close();
      if (liveManifestSource !== es || destroyed || coreState.revoked) return;
      liveManifestSource = null;
      // Reconnect with the latest HMAC-signed `?since=<cursor>` (or fresh stream before first
      // cursor) for gapless resumption — using real `config?.sessionId` (kills C6 audit P1-12!).
      if (liveManifestReconnectTimer === null) {
        liveManifestReconnectTimer = window.setTimeout(() => {
          liveManifestReconnectTimer = null;
          if (!destroyed && config?.sessionId === sessionId) {
            connectLiveManifestSse(sessionId);
          }
        }, 500);
      }
    };
    liveManifestSource = es;
  }

  function connectSse(sessionId: string) {
    eventSource?.close();
    eventSource = null;
    if (eventSourceReconnectTimer !== null) {
      window.clearTimeout(eventSourceReconnectTimer);
      eventSourceReconnectTimer = null;
    }
    coreState = reduceLiveBarCore(coreState, { type: 'reset_session' });
    connectLiveManifestSse(sessionId);
    const es = new EventSource(
      `/__dotwork/api/sessions/${encodeURIComponent(sessionId)}/events`,
    );
    let sseOpenedOnce = false;
    es.addEventListener('open', () => {
      if (sseOpenedOnce) {
        // Reconcile authoritative config, source map, and flight CSS on reconnect!
        dropFlightCss();
        void refreshConfig();
      }
      sseOpenedOnce = true;
    });
    const onMsg = (ev: MessageEvent<string>) => {
      try {
        const parsed = JSON.parse(ev.data) as {
          eventType?: string;
          payload?: {
            treeSha256?: string;
            liveCssPatch?: Record<string, string>;
            threadId?: string;
            message?: {
              id?: string;
              threadId?: string;
              actor?: { kind?: string; name?: string };
              author?: { kind?: string; name?: string };
              text?: string;
              atMs?: number;
              blocks?: Array<{ kind?: string; text?: string }>;
            };
          };
        };
        if (parsed.eventType === 'resync_required' || ev.type === 'resync_required') {
          // Explicitly honor server `resync_required` gap notifications!
          dropFlightCss();
          void refreshConfig();
          return;
        }
        if (parsed.eventType === 'live_draft_updated') {
          const evRef =
            typeof (parsed.payload as { refName?: unknown } | undefined)?.refName === 'string'
              ? ((parsed.payload as { refName?: string }).refName ?? '').trim()
              : '';
          const matchesActiveRef = !config?.refName || (evRef.length > 0 && evRef === config.refName);
          if (!matchesActiveRef) return;
          if (
            coreState.compareMode !== 'disk' &&
            parsed.payload?.liveCssPatch &&
            parsed.payload.treeSha256
          ) {
            setFlightCss(parsed.payload.treeSha256, parsed.payload.liveCssPatch);
          }
          void refreshConfig();
        } else if (
          parsed.eventType === 'live_draft_saved' ||
          parsed.eventType === 'live_draft_discarded'
        ) {
          const evRef =
            typeof (parsed.payload as { refName?: unknown } | undefined)?.refName === 'string'
              ? ((parsed.payload as { refName?: string }).refName ?? '').trim()
              : '';
          const matchesActiveRef = !config?.refName || (evRef.length > 0 && evRef === config.refName);
          if (!matchesActiveRef) return;
          dropFlightCss();
          void refreshConfig();
        } else if (
          parsed.eventType === 'room_message_appended' ||
          parsed.eventType === 'room_message'
        ) {
          const msg = parsed.payload?.message;
          const actor = msg?.actor ?? msg?.author;
          if (actor?.kind === 'agent') {
            const replyText =
              (typeof msg?.text === 'string' ? msg.text.trim() : '') ||
              (msg?.blocks ?? [])
                .map((b) => b.text ?? '')
                .filter(Boolean)
                .join(' ')
                .trim();
            const evThreadId = parsed.payload?.threadId ?? msg?.threadId;
            if (replyText) {
              let idx = evThreadId
                ? pins.findIndex((p) => p.threadId && p.threadId === evThreadId)
                : -1;
              if (idx === -1 && !evThreadId) {
                idx = pins.findIndex((p) => p.status === 'mcp_queued' || p.status === 'working');
              }
              if (idx !== -1) {
                pins = pins.map((p, i) => {
                  if (i !== idx) return p;
                  const entryId = msg?.id ?? `${p.id}-agent-${Date.now()}`;
                  const existingEntries = p.entries ?? [
                    { id: `${p.id}-u`, author: 'user' as const, text: p.prompt, atMs: p.createdAt },
                    ...(p.reply
                      ? [{ id: `${p.id}-a`, author: 'designer' as const, text: p.reply, atMs: p.createdAt + 1 }]
                      : []),
                  ];
                  if (existingEntries.some((e) => e.id === entryId)) return p;
                  return {
                    ...p,
                    status: 'applied',
                    reply: replyText,
                    entries: [
                      ...existingEntries,
                      {
                        id: entryId,
                        author: 'designer' as const,
                        text: replyText,
                        atMs: msg?.atMs ?? Date.now(),
                      },
                    ],
                  };
                });
                render();
              }
              showToast(`${actor.name ?? 'Agent'}: ${replyText.slice(0, 96)}`, 'ok');
            }
          }
        }
      } catch {
        // ignore keepalive
      }
    };
    es.addEventListener('message', onMsg);
    es.addEventListener('resync_required', onMsg as EventListener);
    es.addEventListener('live_draft_updated', onMsg as EventListener);
    es.addEventListener('live_draft_saved', onMsg as EventListener);
    es.addEventListener('live_draft_discarded', onMsg as EventListener);
    es.addEventListener('room_message_appended', onMsg as EventListener);
    es.addEventListener('room_message', onMsg as EventListener);
    es.addEventListener('error', () => {
      if (destroyed || eventSource !== es) return;
      if (es.readyState !== EventSource.CLOSED) return;
      es.close();
      eventSource = null;
      if (eventSourceReconnectTimer === null) {
        eventSourceReconnectTimer = window.setTimeout(() => {
          eventSourceReconnectTimer = null;
          if (destroyed) return;
          void refreshConfig().then(() => {
            if (!destroyed && !eventSource && config?.sessionId) {
              connectSse(config.sessionId);
            }
          });
        }, 1000);
      }
    });
    eventSource = es;
  }

  // ── Window listeners ──
  const isInsideBar = (e: Event): boolean => {
    const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
    return path.includes(hostElement) || hostElement.contains(e.target as Node);
  };

  let layoutRaf = 0;
  const onViewportChange = () => {
    cancelAnimationFrame(layoutRaf);
    layoutRaf = requestAnimationFrame(() => {
      viewportSize = { width: window.innerWidth, height: window.innerHeight };
      render();
    });
  };
  window.addEventListener('resize', onViewportChange, { passive: true });
  window.addEventListener('scroll', onViewportChange, { passive: true, capture: true });

  const onHmrSettled = (ev: Event) => {
    const detail = (
      ev as CustomEvent<{
        kind?: string;
        treeSha256?: string;
        sessionId?: string;
        refName?: string;
        epoch?: string;
        generation?: number;
        awaitsBrowserApply?: boolean;
        browserApplied?: boolean;
      }>
    ).detail;
    // Reject unconfirmed settlements that still await browser module application.
    if (detail?.awaitsBrowserApply === true && detail?.browserApplied !== true) {
      return;
    }
    // Scope HMR settlement tracking by `(sessionId, refName, epoch)` and ignore
    // foreign session/ref settlements; reset generation fence when producer epoch restarts.
    if (
      config &&
      ((typeof detail?.sessionId === 'string' &&
        detail.sessionId &&
        detail.sessionId !== config.sessionId) ||
        (typeof detail?.refName === 'string' &&
          detail.refName &&
          detail.refName !== config.refName))
    ) {
      return;
    }
    const evSession =
      (typeof detail?.sessionId === 'string' && detail.sessionId) || config?.sessionId || '';
    const evRef = (typeof detail?.refName === 'string' && detail.refName) || config?.refName || '';
    const evEpoch = typeof detail?.epoch === 'string' ? detail.epoch.trim() : '';
    // M28/M29 (`P2-06`, `P2-04`): Reject delayed settlements from any retired, foreign, or
    // missing/empty producer epoch once an authoritative epoch has been established so an
    // unversioned event can NEVER reset the scope or generation fence!
    if (evEpoch && retiredHmrEpochs.has(evEpoch)) {
      return;
    }
    if (authoritativeHmrEpoch && evEpoch !== authoritativeHmrEpoch) {
      return;
    }
    if (!evEpoch && lastSettledEpoch) {
      return;
    }
    const scopeKey = `${evSession}|${evRef}|${evEpoch}`;
    if (scopeKey !== lastSettledScopeKey) {
      if (lastSettledEpoch && evEpoch && lastSettledEpoch !== evEpoch) {
        retiredHmrEpochs.add(lastSettledEpoch);
      }
      resetHmrSettlementScope(scopeKey, evEpoch);
    }
    // P1.8 + M30/M31/M32 (`P2-11`, `P2-03`, `P2-04`): Once a versioned producer epoch has been
    // established, require a valid finite monotonic `generation` AND enforce strict equal-generation
    // idempotency (rejecting ANY duplicate generation whose `treeSha256` differs from the accepted
    // `lastSettledTreeSha`, including an empty-tree duplicate that would cancel pending CSS cleanup!).
    const settledTree = typeof detail?.treeSha256 === 'string' ? detail.treeSha256 : '';
    const producerIsVersioned = Boolean(authoritativeHmrEpoch || lastSettledEpoch || evEpoch);
    if (typeof detail?.generation === 'number' && Number.isFinite(detail.generation)) {
      if (detail.generation < lastSettledHmrGen) return;
      if (
        detail.generation === lastSettledHmrGen &&
        lastSettledTreeSha !== null &&
        lastSettledTreeSha.length > 0 &&
        settledTree !== lastSettledTreeSha
      ) {
        return;
      }
      lastSettledHmrGen = detail.generation;
    } else if (producerIsVersioned) {
      return;
    } else if (lastSettledHmrGen > 0) {
      // Unversioned legacy producer after a numbered generation: allow config refresh trigger
      // without mutating `lastSettledTreeSha` or dropping active flight CSS!
      if (detail?.kind) void refreshConfig();
      return;
    }
    if (settledTree.length > 0) {
      lastSettledTreeSha = settledTree;
    }
    if (settlementRaf) {
      cancelAnimationFrame(settlementRaf);
    }
    const scheduledScopeKey = lastSettledScopeKey;
    settlementRaf = requestAnimationFrame(() => {
      settlementRaf = 0;
      if (scheduledScopeKey !== lastSettledScopeKey) return;
      // Only clear in-flight CSS when the confirmed settled tree matches
      // the active flight patch (or no flight patch is active).
      if (
        activeFlightTreeSha === null ||
        (settledTree.length > 0 && settledTree === activeFlightTreeSha)
      ) {
        dropFlightCss();
      }
    });
    if (detail?.kind) void refreshConfig();
  };
  window.addEventListener('dotwork:hmr-settled', onHmrSettled);

  const onHmrOverflow = () => {
    // Pending settlement queue overflowed — clear stale flight CSS and reconcile
    // directly from `/config` instead of staying stuck on an abandoned revision.
    dropFlightCss();
    void refreshConfig();
  };
  window.addEventListener('dotwork:hmr-overflow', onHmrOverflow);

  const onKeyDown = (e: KeyboardEvent) => {
    if ((e.metaKey || e.ctrlKey || e.altKey) && e.key === '.') {
      if (isEditableElement(document.activeElement)) return;
      e.preventDefault();
      armed = !armed;
      targeting = armed;
      if (!armed) {
        hoverHit = null;
        activeHit = null;
        activePinId = null;
      }
      syncTargetingListeners();
      render();
    } else if (
      e.key === 'Escape' &&
      (armed || targeting || activeHit || activePinId || saveState?.open)
    ) {
      if (saveState?.open) {
        strategyPrepareSeq += 1;
        saveState = null;
        render();
        return;
      }
      if (activeHit) {
        activeHit = null;
        render();
        return;
      }
      if (activePinId) {
        activePinId = null;
        render();
        return;
      }
      targeting = false;
      hoverHit = null;
      syncTargetingListeners();
      render();
    }
  };
  window.addEventListener('keydown', onKeyDown, true);

  // Open-state shield: keep host dropdowns/menus open when clicking non-editable bar controls.
  const onBarPointerOrMouseDown = (e: Event) => {
    if (!isInsideBar(e)) return;
    const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
    const leaf = path[0] as Element | undefined;
    if (leaf && isEditableElement(leaf)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  const stopBubbleToHost = (e: Event) => e.stopPropagation();
  const bubbleEvents = [
    'pointerdown',
    'mousedown',
    'pointerup',
    'mouseup',
    'click',
    'contextmenu',
  ] as const;
  window.addEventListener('pointerdown', onBarPointerOrMouseDown, true);
  window.addEventListener('mousedown', onBarPointerOrMouseDown, true);
  for (const ev of bubbleEvents) {
    hostElement.addEventListener(ev, stopBubbleToHost, false);
  }

  // Hover & click targeting listeners (0 overhead when dormant)
  let targetingAttached = false;
  let hoverRaf = 0;
  const onTargetMove = (e: PointerEvent) => {
    if (isInsideBar(e)) return;
    cancelAnimationFrame(hoverRaf);
    hoverRaf = requestAnimationFrame(() => {
      hoverHit = inspectElementAtPoint(e.clientX, e.clientY, hostElement, sourceMap);
      render();
    });
  };
  const onTargetSuppress = (e: Event) => {
    if (isInsideBar(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  const onTargetClick = (e: MouseEvent) => {
    if (isInsideBar(e)) return;
    const hit = inspectElementAtPoint(e.clientX, e.clientY, hostElement, sourceMap);
    if (!hit) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    activePinId = null;
    activeHit = hit;
    render();
  };

  function syncTargetingListeners() {
    if (targeting && !targetingAttached) {
      targetingAttached = true;
      window.addEventListener('pointermove', onTargetMove, { passive: true });
      window.addEventListener('pointerdown', onTargetSuppress, true);
      window.addEventListener('mousedown', onTargetSuppress, true);
      window.addEventListener('pointerup', onTargetSuppress, true);
      window.addEventListener('mouseup', onTargetSuppress, true);
      window.addEventListener('click', onTargetClick, true);
    } else if (!targeting && targetingAttached) {
      targetingAttached = false;
      cancelAnimationFrame(hoverRaf);
      window.removeEventListener('pointermove', onTargetMove);
      window.removeEventListener('pointerdown', onTargetSuppress, true);
      window.removeEventListener('mousedown', onTargetSuppress, true);
      window.removeEventListener('pointerup', onTargetSuppress, true);
      window.removeEventListener('mouseup', onTargetSuppress, true);
      window.removeEventListener('click', onTargetClick, true);
    }
  }

  // Initial render + config fetch
  render();
  void refreshConfig();

  return {
    destroy() {
      destroyed = true;
      if (toastTimer !== null) window.clearTimeout(toastTimer);
      if (haloClearTimer !== null) window.clearTimeout(haloClearTimer);
      cancelAnimationFrame(layoutRaf);
      cancelAnimationFrame(hoverRaf);
      eventSource?.close();
      eventSource = null;
      if (eventSourceReconnectTimer !== null) {
        window.clearTimeout(eventSourceReconnectTimer);
        eventSourceReconnectTimer = null;
      }
      liveManifestSource?.close();
      liveManifestSource = null;
      if (liveManifestReconnectTimer !== null) {
        window.clearTimeout(liveManifestReconnectTimer);
        liveManifestReconnectTimer = null;
      }

      targeting = false;
      syncTargetingListeners();
      window.removeEventListener('resize', onViewportChange);
      window.removeEventListener('scroll', onViewportChange, true);
      window.removeEventListener('dotwork:hmr-settled', onHmrSettled);
      window.removeEventListener('dotwork:hmr-overflow', onHmrOverflow);
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('pointerdown', onBarPointerOrMouseDown, true);
      window.removeEventListener('mousedown', onBarPointerOrMouseDown, true);
      for (const ev of bubbleEvents) {
        hostElement.removeEventListener(ev, stopBubbleToHost, false);
      }

      attentionMounted?.destroy();
      pinOverlayMounted?.destroy();
      impactMounted?.destroy();
      toastHandle.nodes.dismissBtn?.removeEventListener('click', onDismissToast);
      toastHandle.destroy();

      openBtn.destroy();
      idleWorkingDot.destroy();
      workingDot.destroy();
      workingTextHandle.destroy();
      commentBtn.destroy();
      compareBtn.destroy();
      revertBtn.destroy();
      keepBtn.destroy();
      editorBtn.destroy();
      minimizeBtn.destroy();
      pillHandle.destroy();

      root.removeEventListener('keydown', stopKeyDown);
      root.remove();
    },
  };
}

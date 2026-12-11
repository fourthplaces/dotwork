import { useCallback, useMemo, useState } from 'react';
import type { EngineModeSpec, RenderEngineRegistry } from '@dotwork/stage-protocol';
import {
  AttentionOverlay,
  BadgePill,
  ComponentWorkshopBar,
  IconLayout,
  IconPlay,
  KitIconHistory,
  InspectorNoticeActionBtn,
  InspectorNoticeCard,
  PresenceAvatar,
  StageModeBtn,
  StagePresenceGroup,
  StageToolbarPill,
  StageToolSep,
} from '@dotwork/ui';
import { toVariantIdentifier } from '../app/componentWorkshop.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveBranch,
  selectActiveComponentScope,
  selectActiveProject,
} from '../app/selectors.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { buildStagePlaytestPills, type DerivedPlaytestPill } from '../session/focusAndPatch.ts';
import { peerNameColor } from '../session/peerSelection.ts';
import { computeOffscreenEdgeIndicator } from '../session/smartFraming.ts';
import type { PcMutationOp, PcRefactorResult, StudioRecentEdit } from '../session/types.ts';

const DEFAULT_STAGE_MODES: readonly EngineModeSpec[] = [
  { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
  { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
];

function BotGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.45"
      strokeLinecap="round"
      strokeLinejoin="round"
      data-icon="agent-bot"
      aria-hidden="true"
    >
      <path d="M8 2.2v2" />
      <circle cx="8" cy="1.8" r="0.8" fill="currentColor" stroke="none" />
      <rect x="2.6" y="4.3" width="10.8" height="8.4" rx="2.6" />
      <circle cx="6.1" cy="8.4" r="0.95" fill="currentColor" stroke="none" />
      <circle cx="9.9" cy="8.4" r="0.95" fill="currentColor" stroke="none" />
      <path d="M6.2 10.9h3.6" />
    </svg>
  );
}

function peerInitials(name: string, kind: string): string {
  const clean = name.trim();
  if (!clean) return kind === 'agent' ? 'AI' : 'ME';
  const words = clean.split(/[^a-zA-Z0-9]+/).filter(Boolean);
  if (words.length >= 2) {
    const first = words[0]![0] ?? '';
    const second = words[1]!;
    if (/^\d+$/.test(second)) {
      return `${first}${second.slice(-2)}`.toUpperCase();
    }
    return `${first}${second[0] ?? ''}`.toUpperCase();
  }
  return (words[0] ?? clean).slice(0, 2).toUpperCase();
}

/**
 * Top navigation bar mounted inside `StudioWorkspace`'s `topBar` slot (`centerHud`),
 * so it automatically stays equidistantly centered between the left and right sidebars
 * as they open, close, or resize.
 */
export function StageTopBar(props: {
  engineRegistry?: RenderEngineRegistry;
  activePcPagePath?: string | null;
  onSelectPcPage?: (path: string, componentName?: string, nodeId?: string) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  attention?: SessionOverlayAttentionActions;
  onEnterHistoryMode?: () => void;
  activeTakes?: ReadonlyArray<{ refName: string; beatId: string; label?: string; author?: string }>;
  onOpenTake?: (refName: string) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const followMode = useDotwork((s) => s.session.followMode);
  const activeBeacon = useDotwork((s) => s.session.activeBeacon);
  const attentionNudge = useDotwork((s) => s.session.attentionNudge);
  const backStack = useDotwork((s) => s.session.backStack);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const activeCompScope = useDotwork(selectActiveComponentScope);
  const playtest = useDotwork((s) => s.stage.playtest);
  const lastCueFlash = useDotwork((s) => s.stage.lastCueFlash);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const [openPeerId, setOpenPeerId] = useState<string | null>(null);
  const [stateMenuOpen, setStateMenuOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [studioTheme, setStudioTheme] = useState<'dark' | 'light' | 'atelier'>(() => {
    if (typeof document === 'undefined') return 'dark';
    const tokens = (document.documentElement.getAttribute('data-pc-variant') ?? '').split(/\s+/);
    if (tokens.includes('light')) return 'light';
    if (tokens.includes('atelier')) return 'atelier';
    return 'dark';
  });
  const [studioDensity, setStudioDensity] = useState<'default' | 'compact'>(() => {
    if (typeof document === 'undefined') return 'default';
    const tokens = (document.documentElement.getAttribute('data-pc-variant') ?? '').split(/\s+/);
    return tokens.includes('compact') ? 'compact' : 'default';
  });

  const syncDocumentAppearance = useCallback(
    (theme: 'dark' | 'light' | 'atelier', density: 'default' | 'compact') => {
      if (typeof document === 'undefined') return;
      const existing = (document.documentElement.getAttribute('data-pc-variant') ?? '')
        .split(/\s+/)
        .filter((t) => Boolean(t) && t !== 'light' && t !== 'atelier' && t !== 'compact');
      if (theme === 'light') existing.push('light');
      if (theme === 'atelier') existing.push('atelier');
      if (density === 'compact') existing.push('compact');
      if (existing.length > 0) {
        document.documentElement.setAttribute('data-pc-variant', existing.join(' '));
      } else {
        document.documentElement.removeAttribute('data-pc-variant');
      }
    },
    [],
  );

  const applyStudioTheme = useCallback(
    (next: 'dark' | 'light' | 'atelier') => {
      setStudioTheme(next);
      syncDocumentAppearance(next, studioDensity);
    },
    [studioDensity, syncDocumentAppearance],
  );

  const applyStudioDensity = useCallback(
    (next: 'default' | 'compact') => {
      setStudioDensity(next);
      syncDocumentAppearance(studioTheme, next);
    },
    [studioTheme, syncDocumentAppearance],
  );

  const historyItems =
    sessionHistory.length > 0
      ? sessionHistory
      : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }));
  const historyTotal = historyItems.length;
  const historyCursor = Math.max(
    0,
    Math.min(historyTotal, sessionHistory.length > 0 ? sessionHistoryCursor : activeBranch.cursor),
  );

  const playtestPills = useMemo(
    () => buildStagePlaytestPills(playtest, lastCueFlash, 12),
    [lastCueFlash, playtest],
  );
  const activePlaytestPill =
    playtestPills.find((p) => p.active) ?? playtestPills[0] ?? null;

  const handleSelectPlaytestPill = useCallback(
    (pill: DerivedPlaytestPill) => {
      setStateMenuOpen(false);
      if (pill.kind === 'cue') {
        send({ type: 'ui/cueFired', cueId: pill.id });
        return;
      }
      if (pill.kind === 'variant') {
        const matched = playtest?.variants?.find((v) => v.id === pill.id);
        send({
          type: 'ui/variantToggled',
          variantId: pill.id,
          active: !pill.active,
          group: matched?.group ?? null,
        });
        return;
      }
      const idx = Number(pill.id);
      if (Number.isFinite(idx)) {
        send({ type: 'ui/sceneTapped', sceneIndex: idx });
      }
    },
    [playtest?.variants, send],
  );

  const workshopComponent = useMemo(() => {
    if (!activeCompScope || !activeCompScope.componentName) return null;
    const compName = activeCompScope.componentName;
    const compIface =
      pcInterface?.components?.find((c) => c.name === compName && !c.isDocumentRoot) ?? null;
    const exclusiveGroups: Array<{ group: string; states: string[]; derived?: boolean }> = [];
    const flags: Array<{ name: string; derived?: boolean; triggers?: string[] }> = [];
    for (const v of compIface?.variants ?? []) {
      if (v.kind === 'exclusive' && v.states?.length) {
        exclusiveGroups.push({
          group: v.group ?? v.name,
          states: v.states,
          derived: v.derived,
        });
      } else {
        flags.push({ name: v.name, derived: v.derived, triggers: v.triggers });
      }
    }
    return {
      name: compName,
      readOnly: Boolean(activeCompScope.readOnly || compIface?.readOnly),
      exclusiveGroups,
      flags,
      activeVariants: activeCompScope.activeVariants ?? [],
      viewMode: activeCompScope.viewMode ?? 'context',
      usageCount: activeCompScope.usageCount ?? 0,
    };
  }, [activeCompScope, pcInterface]);

  if (previewMode) return null;

  const followedPeer = followingPeerId
    ? collaborators.find((p) => p.id === followingPeerId) ?? null
    : null;
  const isFollowMode = Boolean(followedPeer || followMode.kind === 'auto');

  const activeCaps = project?.targetId
    ? props.engineRegistry?.get(project.targetId)?.capabilities ?? null
    : null;
  const stageModes = activeCaps?.modes?.length ? activeCaps.modes : DEFAULT_STAGE_MODES;

  const topScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
  const isComponentWorkshopActive = Boolean(workshopComponent);
  const activeDrillScope = topScope && topScope.kind !== 'component' ? topScope : null;

  const attentionTour =
    activeBeacon && activeBeacon.stops.length > 1
      ? {
          index: activeBeacon.stopIndex,
          total: activeBeacon.stops.length,
          label: activeBeacon.label,
        }
      : null;

  const attentionNudgeTargetLabel = attentionNudge
    ? attentionNudge.stop.caption ||
      ('id' in attentionNudge.stop.target
        ? attentionNudge.stop.target.id
        : 'file' in attentionNudge.stop.target && attentionNudge.stop.target.file
          ? attentionNudge.stop.target.file
          : 'canvas')
    : null;

  const backLabel = backStack.length > 0 ? backStack[backStack.length - 1]!.label : null;

  const renderTopBarContent = () => {
    // 1. Follow Mode Swap — replaces Top Bar (and hides Bottom Dock while actively watching)
    if (isFollowMode) {
      const followPeer =
        followedPeer ??
        (followMode.kind === 'auto' && followMode.activePeerId
          ? collaborators.find((c) => c.id === followMode.activePeerId) ?? null
          : null);
      const isPaused = followMode.kind !== 'off' && followMode.paused;
      const accent = followPeer
        ? peerNameColor(followPeer.name, followPeer.id)
        : {
            stroke: isPaused ? '#fbbf24' : '#38bdf8',
            chipBg: isPaused ? 'rgba(251, 191, 36, 0.18)' : 'rgba(56, 189, 248, 0.18)',
            chipInk: isPaused ? '#fde68a' : '#bae6fd',
          };
      const isAgent = followPeer?.kind === 'agent';
      const initials = followPeer ? peerInitials(followPeer.name, followPeer.kind) : 'AI';
      return (
        <StageToolbarPill
          root={{
            role: 'status',
            'aria-label': 'Follow mode',
            'data-testid': 'follow-mode-banner',
            className: `dw-top-bar-pill dw-top-mode-bar dw-top-mode-bar--follow${isPaused ? ' dw-top-mode-bar--paused' : ''}`,
            style: {
              position: 'relative',
              zIndex: 36,
              borderColor: accent.stroke,
              boxShadow: isPaused
                ? undefined
                : `0 8px 24px rgba(0, 0, 0, 0.34), 0 0 22px ${accent.stroke}33`,
            },
          }}
        >
          <span
            className={`dw-follow-avatar-glow${isPaused ? ' dw-follow-avatar-glow--paused' : ''}`}
            style={{
              background: accent.chipBg,
              color: accent.chipInk,
              borderColor: accent.stroke,
              ['--dw-follow-glow' as string]: `${accent.stroke}66`,
            }}
          >
            {isAgent ? <BotGlyph size={13} /> : followPeer ? initials : <span className="dw-presence-dot" style={{ background: accent.stroke }} />}
          </span>
          <span className="dw-follow-banner-text">
            {followMode.kind === 'auto' ? (
              isPaused ? (
                <>Auto-Follow <strong>paused</strong></>
              ) : (
                <>
                  Auto-following <strong>{followPeer?.name ?? 'active collaborator'}</strong>
                </>
              )
            ) : (
              <>
                Following <strong>{followedPeer?.name}</strong>
              </>
            )}
          </span>
          {followPeer?.focus?.activePcPath ? (
            <span className="dw-top-mode-file">{followPeer.focus.activePcPath}</span>
          ) : null}
          <StageToolSep root={{ 'aria-hidden': true }} />
          {isPaused ? (
            <StageModeBtn
              active
              root={{
                'data-testid': 'follow-mode-resume-btn',
                onClick: () => send({ type: 'session/followResumed' }),
              }}
            >
              Resume
            </StageModeBtn>
          ) : null}
          <StageModeBtn
            active={!isPaused}
            root={{
              'data-testid': 'follow-mode-stop-btn',
              onClick: () =>
                followMode.kind === 'auto'
                  ? send({ type: 'session/autoFollowToggled' })
                  : send({ type: 'session/followPeerToggled', peerId: null }),
            }}
          >
            {isPaused ? 'Exit' : 'Stop Following'}
          </StageModeBtn>
        </StageToolbarPill>
      );
    }

    // 2. Component Workshop Mode — morphs the single Top Bar (zero second stacked bar)
    if (workshopComponent) {
      return (
        <ComponentWorkshopBar
          inline
          rootLabel={(scopeStack.length > 1 ? scopeStack[0]?.label : null) ?? project?.title ?? 'Scene'}
          componentName={workshopComponent.name}
          usageCount={workshopComponent.usageCount}
          readOnly={workshopComponent.readOnly}
          exclusiveGroups={workshopComponent.exclusiveGroups}
          flags={workshopComponent.flags}
          activeVariants={workshopComponent.activeVariants}
          viewMode={workshopComponent.viewMode}
          supportsViewToggle={Boolean(
            activeCaps?.workshop?.dimInContext || activeCaps?.workshop?.isolate,
          )}
          canAddVariant={Boolean(props.onPcLayerMutate)}
          onBack={() => send({ type: 'ui/scopePopped' })}
          onResetVariants={() => send({ type: 'ui/componentVariantsReset' })}
          onToggleVariant={(name, options) =>
            send({
              type: 'ui/componentVariantToggled',
              name,
              ...(options?.stack ? { stack: true } : {}),
              ...(options?.exclusiveGroupStates
                ? { exclusiveGroupStates: options.exclusiveGroupStates }
                : {}),
            })
          }
          onAddVariant={
            props.onPcLayerMutate
              ? (rawLabel) => {
                  const ident = toVariantIdentifier(
                    rawLabel,
                    workshopComponent.flags.length + workshopComponent.exclusiveGroups.length,
                  );
                  props.onPcLayerMutate!(
                    { op: 'addVariant', component: workshopComponent.name, name: ident },
                    `Add variant ${ident}`,
                  );
                  send({ type: 'ui/componentVariantToggled', name: ident });
                }
              : undefined
          }
          onChangeViewMode={(viewMode) =>
            send({ type: 'ui/componentScopeViewModeChanged', viewMode })
          }
        />
      );
    }

    // 3. Non-Component Drill-In Scope — morphs the single Top Bar
    if (activeDrillScope) {
      return (
        <StageToolbarPill
          root={{
            role: 'toolbar',
            'aria-label': 'Drill-in scope',
            'data-testid': 'drill-in-breadcrumb',
            className: 'dw-top-bar-pill dw-top-mode-bar dw-top-mode-bar--drill',
            style: { position: 'relative', zIndex: 36 },
          }}
        >
          <StageModeBtn
            root={{
              onClick: () => send({ type: 'ui/scopePopped' }),
            }}
          >
            ← Exit (Esc)
          </StageModeBtn>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <span className="dw-follow-banner-text">
            {activeDrillScope.readOnly
              ? `Read-only external component · ${activeDrillScope.label}`
              : `Editing ${activeDrillScope.label} · ${activeDrillScope.usageCount} ${activeDrillScope.usageCount === 1 ? 'usage' : 'usages'}`}
          </span>
          {!activeDrillScope.readOnly &&
          activeDrillScope.sourceFile &&
          props.onSelectPcPage ? (
            <>
              <StageToolSep root={{ 'aria-hidden': true }} />
              <StageModeBtn
                active
                root={{
                  'data-testid': 'drill-in-open-source',
                  onClick: () => {
                    const file = activeDrillScope.sourceFile;
                    send({ type: 'ui/scopePopped' });
                    props.onSelectPcPage?.(file, activeDrillScope.label);
                  },
                }}
              >
                Open {activeDrillScope.sourceFile.split('/').pop()} →
              </StageModeBtn>
            </>
          ) : null}
        </StageToolbarPill>
      );
    }

    // 4. MCP Agent Guided Walkthrough Tour — morphs the single Top Bar
    if (attentionTour) {
      return (
        <StageToolbarPill
          root={{
            role: 'region',
            'aria-label': 'Guided walkthrough',
            'data-testid': 'attention-tour-bar',
            className: 'dw-top-bar-pill dw-top-mode-bar dw-top-mode-bar--attention',
            style: { position: 'relative', zIndex: 36 },
            onMouseEnter: () => props.attention?.setBeaconHover(true),
            onMouseLeave: () => props.attention?.setBeaconHover(false),
          }}
        >
          <span className="dw-follow-banner-text">
            <strong>
              {attentionTour.index + 1} / {attentionTour.total}
            </strong>{' '}
            · {attentionTour.label}
          </span>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <StageModeBtn
            root={{
              'data-testid': 'attention-tour-prev',
              onClick: () => props.attention?.stepTour(-1),
            }}
          >
            ‹ Prev
          </StageModeBtn>
          <StageModeBtn
            root={{
              'data-testid': 'attention-tour-next',
              onClick: () => props.attention?.stepTour(1),
            }}
          >
            Next ›
          </StageModeBtn>
          <StageModeBtn
            active
            root={{
              'data-testid': 'attention-tour-done',
              onClick: () => props.attention?.dismissBeacon(),
            }}
          >
            Done
          </StageModeBtn>
        </StageToolbarPill>
      );
    }

    // 5. MCP Agent "Pointed At" Nudge — morphs the single Top Bar
    if (attentionNudge && attentionNudgeTargetLabel) {
      return (
        <StageToolbarPill
          root={{
            role: 'status',
            'aria-label': 'Agent pointer notification',
            'data-testid': 'attention-nudge-pill',
            className: 'dw-top-bar-pill dw-top-mode-bar dw-top-mode-bar--attention',
            style: {
              position: 'relative',
              zIndex: 36,
              borderColor: attentionNudge.authorColor,
            },
          }}
        >
          <span
            className="dw-attention-caption-dot"
            style={{ background: attentionNudge.authorColor, marginLeft: 4 }}
          />
          <span className="dw-follow-banner-text">
            <strong>{attentionNudge.authorName}</strong> pointed at {attentionNudgeTargetLabel}
          </span>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <StageModeBtn
            active
            root={{
              'data-testid': 'attention-nudge-show-btn',
              onClick: () => props.attention?.acceptNudge(),
            }}
          >
            Show
          </StageModeBtn>
          <StageModeBtn
            root={{
              'data-testid': 'attention-nudge-mute-btn',
              title: `Mute steering from ${attentionNudge.authorName}`,
              onClick: () => props.attention?.mutePeer(attentionNudge.peerId),
            }}
          >
            Mute
          </StageModeBtn>
          <button
            type="button"
            className="dw-top-mode-close"
            aria-label="Dismiss nudge"
            onClick={() => props.attention?.dismissNudge()}
          >
            ×
          </button>
        </StageToolbarPill>
      );
    }

    // 6. Default Stage Top Bar (with optional inline `← Back` breadcrumb)
    return (
      <StageToolbarPill
        root={{
          role: 'toolbar',
          'aria-label': 'Stage navigation',
          'data-testid': 'stage-top-bar',
          className: 'dw-top-bar-pill',
          style: { position: 'relative', zIndex: 36 },
        }}
      >
        {backLabel ? (
          <>
            <span
              role="navigation"
              aria-label="Return to previous view"
              data-testid="attention-back-breadcrumb"
              style={{ display: 'inline-flex', alignItems: 'center' }}
            >
              <StageModeBtn
                root={{
                  'data-testid': 'attention-back-btn',
                  title: 'Return to previous view (Alt+[)',
                  onClick: () => props.attention?.restoreBack(),
                }}
              >
                ← {backLabel}
              </StageModeBtn>
            </span>
            <StageToolSep root={{ 'aria-hidden': true }} />
          </>
        ) : null}
        {!leftPanelOpen && (project?.title || props.activePcPagePath) ? (
            <>
              <div
                data-testid="stage-top-breadcrumb"
                title={
                  props.activePcPagePath
                    ? `${project?.title ?? 'Project'} / ${props.activePcPagePath}`
                    : (project?.title ?? '')
                }
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 5,
                  padding: '0 6px',
                  maxWidth: 210,
                  minWidth: 0,
                  fontSize: 12,
                  color: 'var(--dw-muted, var(--dw-muted))',
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                }}
              >
                <span
                  style={{
                    color: 'var(--dw-ink, var(--dw-ink))',
                    fontWeight: 560,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {project?.title ?? 'Studio'}
                </span>
                {props.activePcPagePath ? (
                  <>
                    <span style={{ opacity: 0.45 }}>/</span>
                    <span
                      style={{
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {props.activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '').replace(/\.pc$/i, '')}
                    </span>
                  </>
                ) : null}
              </div>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}
          {stageModes.length > 1 ? (
            <div
              role="group"
              aria-label="Stage mode"
              data-testid="stage-mode-switcher"
              style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
            >
              {stageModes.map((mode) => {
                const isActive = mode.id === 'preview' ? previewMode : !previewMode;
                const isStandardIconMode = mode.id === 'design' || mode.id === 'preview';
                return (
                  <StageModeBtn
                    key={mode.id}
                    active={isActive}
                    iconOnly={isStandardIconMode}
                    root={{
                      'data-testid': mode.id === 'preview' ? 'stage-preview-btn' : 'stage-design-btn',
                      'aria-label': mode.label,
                      'aria-pressed': isActive,
                      title:
                        mode.id === 'preview'
                          ? 'Interactive Preview Mode (⌘P)'
                          : 'Design Mode (⌘P)',
                      onClick: () =>
                        send({ type: 'ui/previewToggled', active: mode.id === 'preview' }),
                    }}
                  >
                    {mode.id === 'design' ? (
                      <IconLayout size="sm" />
                    ) : mode.id === 'preview' ? (
                      <IconPlay size="sm" />
                    ) : (
                      mode.label
                    )}
                  </StageModeBtn>
                );
              })}
            </div>
          ) : null}

          {stageModes.length > 1 ? <StageToolSep root={{ 'aria-hidden': true }} /> : null}

          {!isComponentWorkshopActive && playtestPills.length >= 2 && activePlaytestPill ? (
            <>
              <div
                style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  className={`dw-top-state-btn${stateMenuOpen ? ' dw-top-state-btn--open' : ''}${activePlaytestPill.flashing ? ' dw-top-state-btn--flash' : ''}`}
                  data-testid="stage-playtest-trigger"
                  aria-haspopup="menu"
                  aria-expanded={stateMenuOpen}
                  title="Switch active state or marker"
                  onClick={() => {
                    setOpenPeerId(null);
                    setHistoryOpen(false);
                    setStateMenuOpen((v) => !v);
                  }}
                >
                  <span className="dw-top-state-dot" aria-hidden="true" />
                  <span>{activePlaytestPill.label}</span>
                  <span className="dw-top-state-caret" aria-hidden="true">▾</span>
                </button>
                {stateMenuOpen ? (
                  <div
                    className="dw-top-state-menu"
                    role="menu"
                    aria-label="States and markers"
                    data-testid="stage-playtest-pills"
                  >
                    {playtestPills.map((pill) => (
                      <button
                        key={`${pill.kind}:${pill.id}`}
                        type="button"
                        role="menuitemradio"
                        aria-checked={Boolean(pill.active)}
                        className={`dw-top-state-item${pill.active ? ' dw-top-state-item--active' : ''}`}
                        data-testid={`playtest-pill-${pill.id}`}
                        onClick={() => handleSelectPlaytestPill(pill)}
                      >
                        <span className="dw-top-state-item-dot" aria-hidden="true" />
                        <span>{pill.label}</span>
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}

          {props.onEnterHistoryMode || historyTotal > 1 || (historyTotal === 1 && historyCursor > 0) ? (
            <>
              <div
                style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <StageModeBtn
                  active={historyOpen}
                  iconOnly
                  root={{
                    title: props.onEnterHistoryMode
                      ? `History Mode (${historyTotal > 0 ? `${historyCursor} of ${historyTotal}` : 'Change Reel'})`
                      : `Revision history (step ${historyCursor} of ${historyTotal})`,
                    'aria-label': props.onEnterHistoryMode
                      ? 'Open History Mode'
                      : `Revision history: step ${historyCursor} of ${historyTotal}`,
                    'data-testid': 'history-toggle',
                    onClick: () => {
                      setOpenPeerId(null);
                      setStateMenuOpen(false);
                      if (props.onEnterHistoryMode) {
                        setHistoryOpen(false);
                        props.onEnterHistoryMode();
                        return;
                      }
                      setHistoryOpen((o) => !o);
                    },
                  }}
                >
                  <KitIconHistory size="sm" />
                </StageModeBtn>
                {historyOpen ? (
                  <div
                    className="dw-history-popover dw-history-popover--top"
                    data-testid="history-popover"
                  >
                    <div className="dw-history-head">
                      <input
                        type="range"
                        className="dw-history-slider"
                        min={0}
                        max={historyTotal}
                        step={1}
                        value={historyCursor}
                        aria-label="Scrub history"
                        onChange={(e) =>
                          send({ type: 'ui/historyScrubbed', cursor: Number(e.target.value) })
                        }
                      />
                      <span className="dw-history-count">
                        {historyCursor}/{historyTotal}
                      </span>
                    </div>
                    <div className="dw-history-list">
                      <button
                        type="button"
                        className={`dw-history-row${historyCursor === 0 ? ' dw-history-row--active' : ''}`}
                        onClick={() => send({ type: 'ui/historyScrubbed', cursor: 0 })}
                      >
                        <span className="dw-history-idx">0</span>
                        <span className="dw-history-lbl">Original</span>
                      </button>
                      {historyItems.map((item, i) => {
                        const step = i + 1;
                        const active = historyCursor === step;
                        const future = step > historyCursor;
                        return (
                          <button
                            key={item.id}
                            type="button"
                            className={`dw-history-row${active ? ' dw-history-row--active' : ''}${future ? ' dw-history-row--future' : ''}`}
                            onClick={() => send({ type: 'ui/historyScrubbed', cursor: step })}
                          >
                            <span className="dw-history-idx">{step}</span>
                            <span className="dw-history-lbl">{item.label}</span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ) : null}
              </div>
              {props.activeTakes && props.activeTakes.length > 0 && props.onOpenTake ? (
                <button
                  type="button"
                  className="dw-history-takes-pill"
                  data-testid="stage-active-takes-pill"
                  title={props.activeTakes
                    .map((t) => `${t.refName}${t.label ? `: ${t.label}` : ''}`)
                    .join('\n')}
                  onClick={() => props.onOpenTake?.(props.activeTakes![props.activeTakes!.length - 1]!.refName)}
                >
                  <span className="dw-history-takes-dot" aria-hidden="true" />
                  <span>
                    {props.activeTakes.length}{' '}
                    {props.activeTakes.length === 1 ? 'Take' : 'Takes'}
                  </span>
                </button>
              ) : null}
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}

          <StagePresenceGroup root={{ 'data-testid': 'presence-cluster', className: 'dw-presence-stack' }}>
            <div
              className={`dw-presence-stack-item${openPeerId === '__self__' ? ' dw-presence-stack-item--open' : ''}`}
            >
              <PresenceAvatar
                self
                root={{
                  'data-testid': 'presence-avatar-self',
                  title: 'You · Online · Studio appearance',
                  'aria-label': 'Profile and Studio appearance',
                  'aria-expanded': openPeerId === '__self__',
                  className: 'dw-presence-avatar-ring',
                  style: { cursor: 'pointer' },
                  onClick: () => {
                    setStateMenuOpen(false);
                    setHistoryOpen(false);
                    setOpenPeerId((cur) => (cur === '__self__' ? null : '__self__'));
                  },
                }}
              >
                <svg
                  width="13"
                  height="13"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  data-icon="user-profile"
                  aria-hidden="true"
                >
                  <circle cx="8" cy="5.4" r="2.6" />
                  <path d="M3.2 13.4c.7-2.2 2.4-3.4 4.8-3.4s4.1 1.2 4.8 3.4" />
                </svg>
              </PresenceAvatar>
              {openPeerId === '__self__' ? (
                <div
                  className="dw-peer-popover"
                  role="dialog"
                  aria-label="Profile and Studio appearance"
                  data-testid="presence-popover-self"
                >
                  <div className="dw-peer-popover-head">
                    <span className="dw-peer-popover-badge">ME</span>
                    <div className="dw-peer-popover-title-wrap">
                      <div className="dw-peer-popover-name">
                        <span>You</span>
                        <span className="dw-peer-popover-kind">Online</span>
                      </div>
                      <div className="dw-peer-popover-status">Studio appearance</div>
                    </div>
                  </div>
                  <div
                    className="dw-theme-segmented"
                    role="group"
                    aria-label="Studio theme"
                    data-testid="studio-theme-toggle"
                  >
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioTheme === 'dark' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-theme-dark"
                      aria-pressed={studioTheme === 'dark'}
                      onClick={() => applyStudioTheme('dark')}
                    >
                      Obsidian
                    </button>
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioTheme === 'light' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-theme-light"
                      aria-pressed={studioTheme === 'light'}
                      onClick={() => applyStudioTheme('light')}
                    >
                      Daylight
                    </button>
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioTheme === 'atelier' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-theme-atelier"
                      aria-pressed={studioTheme === 'atelier'}
                      onClick={() => applyStudioTheme('atelier')}
                    >
                      Atelier
                    </button>
                  </div>
                  <div
                    className="dw-theme-segmented"
                    role="group"
                    aria-label="Studio density"
                    data-testid="studio-density-toggle"
                    style={{ marginTop: 6 }}
                  >
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioDensity === 'default' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-density-default"
                      aria-pressed={studioDensity === 'default'}
                      onClick={() => applyStudioDensity('default')}
                    >
                      Default
                    </button>
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioDensity === 'compact' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-density-compact"
                      aria-pressed={studioDensity === 'compact'}
                      onClick={() => applyStudioDensity('compact')}
                    >
                      Compact
                    </button>
                  </div>
                </div>
              ) : null}
            </div>
            {(() => {
              // Collapse duplicate local-owner tabs (already represented by self avatar) and
              // deduplicate multi-window sessions per principal so the Top Bar stays uncluttered.
              const byKey = new Map<string, (typeof collaborators)[number]>();
              for (const peer of collaborators) {
                if (
                  peer.kind === 'human' &&
                  peer.principalId === 'p:local-owner' &&
                  peer.id !== followingPeerId
                ) {
                  continue;
                }
                const key =
                  peer.principalId && peer.principalId.trim().length > 0
                    ? `${peer.kind}:${peer.principalId}`
                    : `${peer.kind}:${peer.name.trim().toLowerCase() || peer.id}`;
                const prev = byKey.get(key);
                if (!prev) {
                  byKey.set(key, peer);
                } else if (
                  peer.id === followingPeerId ||
                  (prev.id !== followingPeerId && (peer.updatedAtMs ?? 0) > (prev.updatedAtMs ?? 0))
                ) {
                  byKey.set(key, peer);
                }
              }
              return Array.from(byKey.values());
            })().map((peer) => {
              const isFollowing = followingPeerId === peer.id;
              const isMenuOpen = openPeerId === peer.id;
              const isAgent = peer.kind === 'agent';
              const statusText = peer.activity?.label || peer.activity?.status || 'Online';
              const fileText = peer.focus?.activePcPath ?? null;
              const scopeText =
                peer.focus?.selectedLayerName ||
                peer.activity?.targetScope ||
                peer.focus?.activeStateLabel ||
                null;
              const initials = peerInitials(peer.name, peer.kind);
              const accent = peerNameColor(peer.name, peer.id);
              return (
                <div
                  key={`avatar-${peer.id}`}
                  className={`dw-presence-stack-item${isMenuOpen ? ' dw-presence-stack-item--open' : ''}`}
                >
                  <PresenceAvatar
                    agent={isAgent}
                    following={isFollowing}
                    root={{
                      'data-testid': `presence-avatar-${peer.id}`,
                      className: 'dw-presence-avatar-ring',
                      title: isFollowing
                        ? `Following ${peer.name} · ${statusText} (click for options)`
                        : `${peer.name}${isAgent ? ' (Agent)' : ''} · ${statusText} (click to follow)`,
                      'aria-pressed': isFollowing,
                      'aria-expanded': isMenuOpen,
                      style: {
                        background: accent.chipBg,
                        color: accent.chipInk,
                        borderColor: isFollowing ? '#ffffff' : 'var(--dw-panel-strong, #14151a)',
                        boxShadow: isFollowing ? `0 0 0 2px ${accent.stroke}` : undefined,
                      },
                      onClick: () => {
                        setStateMenuOpen(false);
                        setHistoryOpen(false);
                        setOpenPeerId((cur) => (cur === peer.id ? null : peer.id));
                      },
                    }}
                  >
                    {isAgent ? <BotGlyph size={13} /> : initials}
                  </PresenceAvatar>
                  {isMenuOpen ? (
                    <div
                      className="dw-peer-popover"
                      role="dialog"
                      aria-label={`${peer.name} presence`}
                      data-testid={`presence-popover-${peer.id}`}
                    >
                      <div className="dw-peer-popover-head">
                        <span
                          className={`dw-peer-popover-badge${isAgent ? ' dw-peer-popover-badge--agent' : ''}`}
                          style={{
                            background: accent.chipBg,
                            color: accent.chipInk,
                            borderColor: accent.stroke,
                          }}
                        >
                          {isAgent ? <BotGlyph size={13} /> : initials}
                        </span>
                        <div className="dw-peer-popover-title-wrap">
                          <div className="dw-peer-popover-name">
                            <span>{peer.name}</span>
                            <span className="dw-peer-popover-kind">{isAgent ? 'Agent' : 'Human'}</span>
                          </div>
                          <div className="dw-peer-popover-status">{statusText}</div>
                        </div>
                      </div>
                      {fileText || scopeText ? (
                        <div className="dw-peer-popover-meta">
                          {fileText ? <span className="dw-peer-popover-tag">{fileText}</span> : null}
                          {scopeText && scopeText !== fileText ? (
                            <span className="dw-peer-popover-tag">{scopeText}</span>
                          ) : null}
                        </div>
                      ) : null}
                      <button
                        type="button"
                        className={`dw-peer-popover-btn${isFollowing ? ' dw-peer-popover-btn--active' : ''}`}
                        data-testid={`presence-follow-btn-${peer.id}`}
                        onClick={() => {
                          send({ type: 'session/followPeerToggled', peerId: peer.id });
                          setOpenPeerId(null);
                        }}
                      >
                        {isFollowing ? `Stop following ${peer.name}` : `Follow ${peer.name}`}
                      </button>
                    </div>
                  ) : null}
                </div>
              );
            })}
          </StagePresenceGroup>
        </StageToolbarPill>
      );
  };

  return (
    <div className="dw-presence-bar" role="status" aria-live="polite" data-testid="presence-bar">
      {openPeerId || stateMenuOpen || historyOpen ? (
        <div
          style={{ position: 'fixed', inset: 0, zIndex: 35, pointerEvents: 'auto' }}
          onMouseDown={() => {
            setOpenPeerId(null);
            setStateMenuOpen(false);
            setHistoryOpen(false);
          }}
          aria-hidden="true"
        />
      ) : null}

      {renderTopBarContent()}
    </div>
  );
}

export type SessionOverlayAttentionActions = {
  stepTour: (delta: number) => void;
  cycleInstance: (delta: number) => void;
  restoreBack: () => void;
  dismissBeacon: () => void;
  setBeaconHover: (hovering: boolean) => void;
  acceptNudge: () => void;
  dismissNudge: () => void;
  mutePeer: (peerId: string) => void;
  centerBeacon: () => void;
};

function ActiveBeaconOverlay(props: {
  activeBeacon: NonNullable<import('../app/state.ts').DotworkState['session']['activeBeacon']>;
  attention?: SessionOverlayAttentionActions;
  leftPanelOpen: boolean;
  leftPanelWidth: number;
  rightPanelOpen: boolean;
  rightPanelWidth: number;
}) {
  const canvasSize = useDotwork((s) => s.canvas.size);
  const canvasTransform = useDotwork((s) => s.canvas.transform);
  const { activeBeacon, attention, leftPanelOpen, leftPanelWidth, rightPanelOpen, rightPanelWidth } =
    props;

  const z = Math.max(0.05, canvasTransform.z || 1);
  const worldBox = activeBeacon.box
    ? activeBeacon.box
    : activeBeacon.point
      ? {
          x: activeBeacon.point[0] - 18,
          y: activeBeacon.point[1] - 18,
          width: 36,
          height: 36,
        }
      : null;
  const edge = worldBox
    ? computeOffscreenEdgeIndicator({
        worldPoint: [worldBox.x + worldBox.width / 2, worldBox.y + worldBox.height / 2],
        viewportSize: canvasSize,
        currentTransform: canvasTransform,
        panels: {
          leftOpen: leftPanelOpen,
          rightOpen: rightPanelOpen,
          leftWidth: leftPanelWidth,
          rightWidth: rightPanelWidth,
        },
      })
    : null;
  const halo =
    worldBox && !edge
      ? {
          x: Math.round(worldBox.x * z + canvasTransform.x),
          y: Math.round(worldBox.y * z + canvasTransform.y),
          width: Math.max(24, Math.round(worldBox.width * z)),
          height: Math.max(24, Math.round(worldBox.height * z)),
          authorName: activeBeacon.authorName,
          authorColor: activeBeacon.authorColor,
          label: activeBeacon.label,
          hiddenGhost: activeBeacon.hiddenGhost,
          instanceIndex: activeBeacon.instanceIndex,
          instanceCount: activeBeacon.instanceCount,
        }
      : null;
  const edgeArrow = edge
    ? {
        x: edge.x,
        y: edge.y,
        angleDeg: edge.angleDeg,
        authorName: activeBeacon.authorName,
        authorColor: activeBeacon.authorColor,
        label: activeBeacon.label,
      }
    : null;
  if (!halo && !edgeArrow) return null;
  return (
    <AttentionOverlay
      halo={halo}
      edgeArrow={edgeArrow}
      onCenterBeacon={() => attention?.centerBeacon()}
      onCycleInstance={(d) => attention?.cycleInstance(d)}
      onDismissBeacon={() => attention?.dismissBeacon()}
      onBeaconHover={(h) => attention?.setBeaconHover(h)}
    />
  );
}

export function SessionOverlays(props: {
  sessionClient: DotworkSessionClient | null;
  engineRegistry?: RenderEngineRegistry;
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  attention?: SessionOverlayAttentionActions;
}) {
  const send = useSend();
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const leftPanelWidth = useDotwork((s) => s.workspace.leftPanelWidth);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const rightPanelWidth = useDotwork((s) => s.workspace.rightPanelWidth);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const followMode = useDotwork((s) => s.session.followMode);
  const activeBeacon = useDotwork((s) => s.session.activeBeacon);
  const refactorSuggestions = useDotwork((s) => s.session.refactorSuggestions);
  const { sessionClient, attention } = props;

  const followedPeer = followingPeerId
    ? collaborators.find((p) => p.id === followingPeerId) ?? null
    : null;
  const autoFollowActive = followMode.kind === 'auto' && !followMode.paused;
  const followRingColor = followedPeer
    ? peerNameColor(followedPeer.name, followedPeer.id).stroke
    : autoFollowActive
      ? '#38bdf8'
      : null;

  return (
    <>
      {!previewMode && followRingColor ? (
        <div
          className="dw-follow-viewport-ring"
          style={{ boxShadow: `inset 0 0 0 2px ${followRingColor}` }}
          aria-hidden="true"
        />
      ) : null}

      {!previewMode && refactorSuggestions.length > 0 ? (
        <div
          data-testid="refactor-suggestions-stack"
          style={{
            position: 'fixed',
            right: rightPanelOpen ? rightPanelWidth + 24 : 16,
            bottom: 18,
            zIndex: 60,
            width: 320,
            maxWidth: 'calc(100vw - 32px)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            pointerEvents: 'auto',
          }}
        >
          {refactorSuggestions.map((sugg) => {
            const siteCount = sugg.impact?.sites?.length ?? 0;
            const affectedFiles = new Set((sugg.impact?.sites ?? []).map((s) => s.file)).size;
            return (
              <InspectorNoticeCard
                key={sugg.id}
                tone="slot"
                root={{ 'data-testid': `refactor-suggestion-${sugg.id}` }}
                title="Refactor Suggestion"
                badge={
                  siteCount > 0 ? (
                    <BadgePill>
                      {siteCount} ref{siteCount === 1 ? '' : 's'}
                    </BadgePill>
                  ) : null
                }
                body={
                  <div>
                    <div>{sugg.title}</div>
                    {siteCount > 0 ? (
                      <div style={{ opacity: 0.72, marginTop: 2 }}>
                        Updates {siteCount} reference{siteCount === 1 ? '' : 's'} across{' '}
                        {Math.max(1, affectedFiles)} file{affectedFiles === 1 ? '' : 's'}.
                      </div>
                    ) : null}
                  </div>
                }
                action={
                  <div style={{ display: 'flex', gap: 6 }}>
                    <InspectorNoticeActionBtn
                      primary
                      root={{
                        'data-testid': `refactor-suggestion-apply-${sugg.id}`,
                        onClick: () => {
                          send({ type: 'ui/refactorSuggestionDismissed', suggestionId: sugg.id });
                          if (props.onPcRefactor) {
                            void props.onPcRefactor(sugg.suggestedOp);
                          } else if (sessionClient) {
                            void sessionClient
                              .refactorPc(sugg.suggestedOp)
                              .then(() => send({ type: 'session/pcPagesRefreshRequested' }))
                              .catch((err) => console.warn('[SessionOverlays] refactorPc failed', err));
                          }
                        },
                      }}
                    >
                      Apply Refactor
                    </InspectorNoticeActionBtn>
                    <InspectorNoticeActionBtn
                      root={{
                        'data-testid': `refactor-suggestion-dismiss-${sugg.id}`,
                        onClick: () =>
                          send({ type: 'ui/refactorSuggestionDismissed', suggestionId: sugg.id }),
                      }}
                    >
                      Dismiss
                    </InspectorNoticeActionBtn>
                  </div>
                }
              />
            );
          })}
        </div>
      ) : null}

      {/* Pure Platform-Agnostic Spatial Attention Overlay (`@dotwork/ui`) */}
      {activeBeacon ? (
        <ActiveBeaconOverlay
          activeBeacon={activeBeacon}
          attention={attention}
          leftPanelOpen={leftPanelOpen}
          leftPanelWidth={leftPanelWidth}
          rightPanelOpen={rightPanelOpen}
          rightPanelWidth={rightPanelWidth}
        />
      ) : null}

    </>
  );
}

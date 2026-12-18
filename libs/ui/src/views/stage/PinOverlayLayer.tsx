import { memo, useCallback, useMemo, useRef, useState, type ReactNode } from 'react';
import type { Box, Size, Transform } from '@dotwork/stage-protocol';
import { MetalMount } from '../../primitives/MetalMount.tsx';
import { mountThreadViewRoot } from '../../mounts/threadView/index.ts';
import {
  createThreadFileAttachExtern,
  createThreadRichBodyExtern,
} from '../../widgets/threadRichBody.ts';
import type {
  ThreadBlockActionCallbacks,
  ThreadViewActivePeer,
  ThreadViewEntry,
} from '../../models.ts';
import {
  CanvasPinActivityPill,
  CanvasPinComposer,
  CanvasPinMarker,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import {
  KitBadge,
  KitButton,
  KitIconButton,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { KitPinBreadcrumb } from '../../studio-ui.dotproj/pc/kit-chat.pc.tsx';
import {
  IconChevronRight,
  IconClose,
  IconSend,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';

export type StagePinItem = {
  id: string;
  index: number;
  x: number;
  y: number;
  /** Infinite-canvas world coordinates (when present, overrides normalized `x`/`y` * `stageSize`). */
  worldX?: number;
  worldY?: number;
  orphaned?: boolean;
  claimedBy?: string | null;
  /** Live participant/AI activity label projected onto this stage pin (triggers pulsing ring + floating pill). */
  activityLabel?: string | null;
  replyCount?: number;
  resolved?: boolean;
  entries?: ThreadViewEntry[];
  activePeers?: ThreadViewActivePeer[];
  seenBy?: string[];
  active: boolean;
  label: string;
  /** Human-readable attached element / entity name shown in the comment popover header. */
  entityName?: string | null;
};

export type StageDraftPinBreadcrumb = {
  label: string;
  onSelect: () => void;
};

export type StageDraftPin = {
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  entityName: string | null;
  targetBox?: Box | null;
  /** Optional parent->child breadcrumb chain (shared by Studio & Live HMR). */
  breadcrumbs?: StageDraftPinBreadcrumb[];
  /** Optional trailing header action (e.g. `Open in Studio` button in Live HMR). */
  headerAction?: ReactNode;
  /** Optional submit CTA label (defaults to `Pin`). */
  submitLabel?: string;
};

export type PinOverlayLayerProps = {
  stageSize: Size;
  transform: Transform;
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  selectedTargetLabel?: string | null;
  activeSketchCount?: number;
  doodleColor?: string;
  onPinClick: (pinId: string) => void;
  onPinReply?: (pinId: string, text: string) => void;
  onPinToggleResolve?: (pinId: string, nextResolved: boolean) => void;
  onPinClose?: () => void;
  onPinCancelActive?: (pinId: string) => void;
  onPinRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onPinTypingChange?: (pinId: string, typing: boolean) => void;
  onPinAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onPinSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onPinReact?: (entryId: string, emoji: string) => void;
  onPinUploadFile?: (pinId: string, file: File) => void;
  resolveBlobUrl?: (sha256: string) => string;
  onDraftPinSubmit: (text: string, isRule: boolean) => void;
  onDraftPinDismiss: () => void;
};

/**
 * Isolated draft comment bubble leaf so typing a new comment never re-renders
 * existing stage pins or open thread popovers.
 */
const DraftPinBubble = memo(function DraftPinBubble(props: {
  draftPin: StageDraftPin;
  stageSize: Size;
  transform: Transform;
  activeSketchCount?: number;
  onSubmit: (text: string, isRule: boolean) => void;
  onDismiss: () => void;
}) {
  const [pinText, setPinText] = useState('');
  const { draftPin, stageSize, transform } = props;
  const dx =
    draftPin.worldX != null
      ? draftPin.worldX * transform.z + transform.x
      : draftPin.x * stageSize.width * transform.z + transform.x;
  const dy =
    draftPin.worldY != null
      ? draftPin.worldY * transform.z + transform.y
      : draftPin.y * stageSize.height * transform.z + transform.y;
  const flipX = dx + 296 > stageSize.width - 12;
  const flipY = dy + 210 > stageSize.height - 118;

  return (
    <CanvasPinComposer
      className="dw-pin-bubble"
      style={{
        position: 'absolute',
        left: 0,
        top: 0,
        transform: `translate3d(${dx}px, ${dy}px, 0) translate(${flipX ? 'calc(-100% - 10px)' : '10px'}, ${flipY ? 'calc(-100% - 10px)' : '10px'})`,
        pointerEvents: 'auto',
        zIndex: 44,
      }}
      root={{
        role: 'dialog',
        'aria-label': 'Canvas comment bubble',
        onClick: (e) => e.stopPropagation(),
        onPointerDown: (e) => e.stopPropagation(),
        onMouseMove: (e) => e.stopPropagation(),
      }}
      header={
        <>
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              minWidth: 0,
              flexWrap: 'wrap',
              flex: 1,
            }}
          >
            {draftPin.breadcrumbs && draftPin.breadcrumbs.length > 0 ? (
              draftPin.breadcrumbs.map((crumb, idx) => {
                const isLeaf = idx === draftPin.breadcrumbs!.length - 1;
                return (
                  <span
                    key={`${crumb.label}-${idx}`}
                    style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}
                  >
                    {idx > 0 ? <IconChevronRight size="xs" /> : null}
                    <KitPinBreadcrumb
                      active={isLeaf}
                      root={{ onClick: crumb.onSelect }}
                    >
                      {crumb.label}
                    </KitPinBreadcrumb>
                  </span>
                );
              })
            ) : (
              <>
                <KitText role="caption" tone="primary" weight="semibold">
                  Comment
                </KitText>
                {draftPin.entityName ? (
                  <KitBadge tone="accent">{draftPin.entityName}</KitBadge>
                ) : null}
              </>
            )}
          </span>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, flexShrink: 0 }}>
            {draftPin.headerAction}
            <KitIconButton
              size="xs"
              tone="ghost"
              root={{
                'aria-label': 'Dismiss comment bubble',
                title: 'Cancel (Esc)',
                onClick: () => {
                  setPinText('');
                  props.onDismiss();
                },
              }}
            >
              <IconClose size="xs" />
            </KitIconButton>
          </span>
        </>
      }
      body={
        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          {(props.activeSketchCount ?? 0) > 0 ? (
            <div
              data-testid="pin-context-chips"
              style={{
                display: 'flex',
                flexWrap: 'wrap',
                alignItems: 'center',
                gap: 5,
              }}
            >
              <KitBadge tone="prop">
                {props.activeSketchCount}{' '}
                {props.activeSketchCount === 1 ? 'sketch stroke' : 'sketch strokes'}
              </KitBadge>
            </div>
          ) : null}
          <textarea
            autoFocus
            value={pinText}
            placeholder="Add a comment or change request…"
            rows={3}
            style={{
              width: '100%',
              boxSizing: 'border-box',
              resize: 'vertical',
              minHeight: 62,
              padding: '7px 9px',
              borderRadius: 7,
              border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
              background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
              color: 'var(--dw-inkPrimary, var(--dw-ink))',
              fontFamily: 'inherit',
              fontSize: 'var(--dw-textCaption, 13px)',
              lineHeight: 1.45,
              outline: 'none',
            }}
            onChange={(e) => setPinText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                setPinText('');
                props.onDismiss();
                return;
              }
              if (e.key === 'Enter' && !e.shiftKey && pinText.trim()) {
                e.preventDefault();
                props.onSubmit(pinText.trim(), false);
                setPinText('');
              }
            }}
          />
        </div>
      }
      footer={
        <>
          <KitText role="small" tone="faint">
            Enter to pin
          </KitText>
          <KitButton
            tone="solid"
            size="sm"
            icon={<IconSend size="xs" />}
            root={{
              disabled: !pinText.trim(),
              style: !pinText.trim() ? { opacity: 0.4, cursor: 'default' } : undefined,
              onPointerDown: (e) => e.stopPropagation(),
              onClick: (e) => {
                e.stopPropagation();
                if (!pinText.trim()) return;
                props.onSubmit(pinText.trim(), false);
                setPinText('');
              },
            }}
          >
            {draftPin.submitLabel ?? 'Pin'}
          </KitButton>
        </>
      }
    />
  );
});

/**
 * Pure canvas overlay for anchored comment pins, thread popovers, and the draft pin composer.
 */
function PinOverlayLayerInner(props: PinOverlayLayerProps) {
  return (
    <>
      {props.pins.map((pin) => {
        const px =
          pin.worldX != null
            ? pin.worldX * props.transform.z + props.transform.x
            : pin.x * props.stageSize.width * props.transform.z + props.transform.x;
        const py =
          pin.worldY != null
            ? pin.worldY * props.transform.z + props.transform.y
            : pin.y * props.stageSize.height * props.transform.z + props.transform.y;
        const isWorking = Boolean(pin.activityLabel);
        const hasReplies = Boolean(pin.replyCount && pin.replyCount > 0);
        const badgeTitle = [
          pin.label,
          pin.activityLabel ? pin.activityLabel : pin.claimedBy ? `Claimed by ${pin.claimedBy}` : null,
          hasReplies ? `${pin.replyCount} ${pin.replyCount === 1 ? 'reply' : 'replies'}` : null,
          pin.orphaned ? '(orphaned anchor)' : null,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <div key={pin.id}>
            <CanvasPinMarker
              active={pin.active}
              claimed={Boolean(pin.claimedBy)}
              working={isWorking}
              responded={hasReplies}
              orphaned={Boolean(pin.orphaned)}
              style={{
                position: 'absolute',
                left: 0,
                top: 0,
                transform: `translate3d(${px}px, ${py}px, 0) translate(-50%, -50%)`,
                pointerEvents: 'auto',
                zIndex: pin.active ? 26 : isWorking ? 22 : 18,
              }}
              root={{
                'data-testid': `stage-pin-marker-${pin.id}`,
                title: badgeTitle,
                onPointerDown: (e) => e.stopPropagation(),
                onClick: (e) => {
                  e.stopPropagation();
                  props.onPinClick(pin.id);
                },
              }}
            >
              {pin.index}
            </CanvasPinMarker>

            {!pin.active && pin.activityLabel ? (
              <CanvasPinActivityPill
                style={{
                  position: 'absolute',
                  left: 0,
                  top: 0,
                  transform: `translate3d(${px + 18}px, ${py}px, 0) translateY(-50%)`,
                  zIndex: 23,
                }}
                root={{
                  'data-testid': `stage-pin-activity-${pin.id}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    props.onPinClick(pin.id);
                  },
                }}
              >
                {pin.activityLabel}
              </CanvasPinActivityPill>
            ) : null}

            {pin.active ? (() => {
              const bottomSafe = 118;
              const popMaxHeight = Math.min(420, Math.max(180, props.stageSize.height - bottomSafe - 24));
              const estimatedHeight = Math.min(popMaxHeight, hasReplies || isWorking ? 340 : 240);
              const maxTop = Math.max(12, props.stageSize.height - bottomSafe - estimatedHeight);
              const preferredTop = py + 14;
              const topPos =
                preferredTop + estimatedHeight > props.stageSize.height - bottomSafe
                  ? py - estimatedHeight - 14 >= 12
                    ? py - estimatedHeight - 14
                    : maxTop
                  : Math.max(12, preferredTop);
              const leftPos =
                px + 14 + 316 > props.stageSize.width - 12
                  ? Math.max(12, px - 330)
                  : Math.max(12, px + 14);
              return (
              <CanvasPinComposer
                responded={hasReplies || isWorking}
                className="dw-pin-popover"
                style={{
                  position: 'absolute',
                  left: 0,
                  top: 0,
                  transform: `translate3d(${leftPos}px, ${topPos}px, 0)`,
                  width: 316,
                  maxHeight: `${popMaxHeight}px`,
                  overflowY: 'auto',
                  pointerEvents: 'auto',
                  zIndex: 45,
                }}
                root={{
                  role: 'dialog',
                  'data-testid': `stage-pin-popover-${pin.id}`,
                  'aria-label': `Comment thread ${pin.index}`,
                  onClick: (e) => e.stopPropagation(),
                  onPointerDown: (e) => e.stopPropagation(),
                }}
                header={
                  <>
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                      <KitText role="caption" tone="primary" weight="semibold">
                        Comment #{pin.index}
                      </KitText>
                      {pin.entityName ? (
                        <KitBadge tone="neutral">{pin.entityName}</KitBadge>
                      ) : null}
                      {pin.orphaned ? (
                        <KitBadge tone="warn">detached</KitBadge>
                      ) : null}
                    </span>
                    <KitIconButton
                      size="xs"
                      tone="ghost"
                      root={{
                        'aria-label': 'Close comment thread',
                        title: 'Close (Esc)',
                        onClick: (e) => {
                          e.stopPropagation();
                          props.onPinClose?.();
                        },
                      }}
                    >
                      <IconClose size="xs" />
                    </KitIconButton>
                  </>
                }
                body={
                  <PinThreadViewMetal
                    threadId={pin.id}
                    rootText={pin.label}
                    entries={pin.entries ?? []}
                    activePeers={pin.activePeers ?? []}
                    claimedBy={pin.claimedBy}
                    workingLabel={pin.activityLabel}
                    resolved={pin.resolved}
                    onReply={(text) => props.onPinReply?.(pin.id, text)}
                    onTypingChange={
                      props.onPinTypingChange
                        ? (typing) => props.onPinTypingChange?.(pin.id, typing)
                        : undefined
                    }
                    onToggleResolve={
                      props.onPinToggleResolve
                        ? () => props.onPinToggleResolve?.(pin.id, !pin.resolved)
                        : undefined
                    }
                    onCancelActive={
                      props.onPinCancelActive ? () => props.onPinCancelActive?.(pin.id) : undefined
                    }
                    onRevertTx={props.onPinRevertTx}
                    onQuickReply={(prompt) => props.onPinReply?.(pin.id, prompt)}
                    resolveBlobUrl={props.resolveBlobUrl}
                    onAnswerPrompt={props.onPinAnswerPrompt}
                    onSelectGallery={props.onPinSelectGallery}
                    onReact={props.onPinReact}
                    seenBy={pin.seenBy}
                    onUploadFile={
                      props.onPinUploadFile
                        ? (file) => props.onPinUploadFile?.(pin.id, file)
                        : undefined
                    }
                    onClose={props.onPinClose}
                  />
                }
                footer={null}
              />
              );
            })() : null}
          </div>
        );
      })}

      {props.draftPin ? (
        <DraftPinBubble
          key={`${props.draftPin.x}:${props.draftPin.y}:${props.draftPin.worldX ?? ''}:${props.draftPin.worldY ?? ''}`}
          draftPin={props.draftPin}
          stageSize={props.stageSize}
          transform={props.transform}
          activeSketchCount={props.activeSketchCount}
          onSubmit={props.onDraftPinSubmit}
          onDismiss={props.onDraftPinDismiss}
        />
      ) : null}
    </>
  );
}

export const PinOverlayLayer = memo(PinOverlayLayerInner);

function pinInitialsFor(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'P';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[1]![0] ?? ''}`.toUpperCase();
}

function PinThreadViewMetal(
  props: {
    threadId: string;
    rootText: string;
    entries: ThreadViewEntry[];
    activePeers: ThreadViewActivePeer[];
    claimedBy?: string | null;
    workingLabel?: string | null;
    resolved?: boolean;
    seenBy?: string[];
    onReply: (text: string) => void;
    onUploadFile?: (file: File) => void;
    onTypingChange?: (typing: boolean) => void;
    onToggleResolve?: () => void;
    onCancelActive?: () => void;
    onRevertTx?: (txId: string, txGroupId?: string | null) => void;
    onQuickReply?: (prompt: string) => void;
    onClose?: () => void;
  } & ThreadBlockActionCallbacks,
) {
  const propsRef = useRef(props);
  propsRef.current = props;

  const mountOpts = useMemo(
    () => ({
      externs: {
        '@dotwork/ui/ThreadRichBody': createThreadRichBodyExtern(() => ({
          resolveBlobUrl: propsRef.current.resolveBlobUrl,
          onAnswerPrompt: propsRef.current.onAnswerPrompt,
          onSelectGallery: propsRef.current.onSelectGallery,
          onReact: propsRef.current.onReact,
        })),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
          () => propsRef.current.onUploadFile,
        ),
      },
    }),
    [],
  );

  const createRuntime = useCallback(() => {
    let draft = '';
    let stepsExpanded = false;
    const listeners = new Set<() => void>();
    const notify = () => {
      for (const fn of listeners) fn();
    };
    const buildUi = () => {
      const p = propsRef.current;
      const steps: Array<{ id: string; summary: string; detail: string; running: boolean; isError: boolean; hasDetail: boolean }> = [];
      const messages: Array<Record<string, unknown>> = [];
      for (const e of p.entries) {
        if (e.kind === 'step' && e.step) {
          steps.push({
            id: e.id,
            summary: e.step.summary,
            detail: e.step.detail ?? '',
            running: e.step.status === 'running',
            isError: e.step.status === 'error',
            hasDetail: Boolean(e.step.detail),
          });
        } else if (e.kind === 'revision') {
          messages.push({
            id: e.id,
            rowKind: { kind: 'revision' },
            textVal: e.text,
            canUndo: Boolean(p.onRevertTx) && Boolean(e.txId || e.txGroupId),
            txId: e.txId ?? e.id,
            txGroupId: e.txGroupId ?? '',
          });
        } else if (e.author === 'designer') {
          const name = e.authorName || 'Designer';
          const displayBody =
            e.authorName && e.text.startsWith(`${e.authorName}: `)
              ? e.text.slice(e.authorName.length + 2)
              : e.text;
          const qrs =
            p.onQuickReply && e.quickReplies?.length
              ? e.quickReplies.map((qr, idx) => ({ id: `${e.id}-qr-${idx}`, label: qr.label, prompt: qr.prompt }))
              : [];
          messages.push({
            id: e.id,
            rowKind: { kind: 'designer' },
            avatar: pinInitialsFor(name),
            author: name,
            status: e.streaming ? 'Streaming…' : e.rev != null ? `rev ${e.rev}` : 'Replied',
            bodyText: displayBody,
            hasQuickReplies: qrs.length > 0,
            richBody: { entryId: e.id, attachments: e.attachments, blocks: e.blocks, reactions: e.reactions },
            quickReplies: qrs,
          });
        } else {
          messages.push({
            id: e.id,
            rowKind: { kind: 'user' },
            author: e.authorName ?? '',
            bodyText: e.text,
            hasAuthor: Boolean(e.authorName),
            richBody: { entryId: e.id, attachments: e.attachments, blocks: e.blocks, reactions: e.reactions },
          });
        }
      }
      const stepsRunning = steps.some((s) => s.running);
      const errCount = steps.filter((s) => s.isError).length;
      const okCount = steps.filter((s) => !s.running && !s.isError).length;
      const latestStep = steps[steps.length - 1];
      const stepSummary = stepsRunning
        ? latestStep?.summary || 'Working…'
        : errCount > 0
          ? `${steps.length} ${steps.length === 1 ? 'step' : 'steps'} · ${errCount} error`
          : `${okCount} ${okCount === 1 ? 'step' : 'steps'} · ${latestStep?.summary ?? 'Completed'}`;
      const isWorking = Boolean(p.workingLabel || p.activePeers.length > 0);
      const activeStatusLine =
        p.workingLabel ??
        (p.activePeers.length > 0
          ? p.activePeers.map((ap) => `${ap.name} · ${ap.label || (ap.status === 'typing' ? 'Typing…' : ap.status)}`).join(', ')
          : p.claimedBy
            ? `Claimed by ${p.claimedBy}`
            : '');
      return {
        testId: `thread-view-${p.threadId}`,
        rootAuthorName: '',
        rootText: p.rootText,
        stepSummary,
        activeStatusLine,
        draft,
        seenByText: p.seenBy?.length ? `Seen by ${p.seenBy.join(', ')}` : '',
        resolveStateLabel: p.resolved ? 'Resolved' : 'Open thread',
        resolveBtnLabel: p.resolved ? 'Reopen' : 'Resolve',
        canUploadFile: Boolean(p.onUploadFile),
        isPopover: true,
        hasRootAuthor: false,
        hasSteps: steps.length > 0,
        stepsOpen: stepsRunning || stepsExpanded,
        stepsRunning,
        stepsHasError: errCount > 0,
        canCancelSteps: stepsRunning && Boolean(p.onCancelActive),
        hasMessages: messages.length > 0,
        hasActiveStatus: Boolean(activeStatusLine),
        canCancelActive: isWorking && Boolean(p.onCancelActive),
        canSend: draft.trim().length > 0,
        hasSeenBy: Boolean(p.seenBy?.length),
        canToggleResolve: Boolean(p.onToggleResolve),
        resolved: Boolean(p.resolved),
        steps,
        messages,
      };
    };
    return {
      ctx: {
        views: { ui: buildUi },
        in: {
          stepsToggled: () => {
            stepsExpanded = !stepsExpanded;
            notify();
          },
          cancelClicked: () => propsRef.current.onCancelActive?.(),
          draftChanged: (ev: { value: string }) => {
            draft = ev.value;
            propsRef.current.onTypingChange?.(draft.trim().length > 0);
            notify();
          },
          replySubmitted: (ev: { value: string }) => {
            const clean = (ev.value || draft).trim();
            if (!clean) return;
            draft = '';
            propsRef.current.onTypingChange?.(false);
            propsRef.current.onReply(clean);
            notify();
          },
          sendClicked: () => {
            const clean = draft.trim();
            if (!clean) return;
            draft = '';
            propsRef.current.onTypingChange?.(false);
            propsRef.current.onReply(clean);
            notify();
          },
          composerBlurred: () => propsRef.current.onTypingChange?.(false),
          closeRequested: () => propsRef.current.onClose?.(),
          undoClicked: (ev: { txId: string; txGroupId: string }) =>
            propsRef.current.onRevertTx?.(ev.txId, ev.txGroupId || null),
          quickReplyClicked: (ev: { prompt: string }) =>
            propsRef.current.onQuickReply?.(ev.prompt),
          resolveToggled: () => propsRef.current.onToggleResolve?.(),
        },
        notify,
        subscribe: (fn: () => void) => {
          listeners.add(fn);
          return () => listeners.delete(fn);
        },
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: { notify: () => void }) => {
      ctx.notify();
    },
    [props],
  );

  return (
    <MetalMount
      mount={mountThreadViewRoot}
      createRuntime={createRuntime}
      opts={mountOpts}
      onSync={onSync}
    />
  );
}

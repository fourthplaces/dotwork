import { memo, useCallback, useEffect, useRef, useState } from 'react';
import type { ChangeEvent, DragEvent, MutableRefObject, ReactNode } from 'react';
import { useTypingPresence } from '../../primitives/useTypingPresence.ts';
import type {
  InspectorControlValue,
  InspectorSection,
} from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import { MotesSpinner } from '../../primitives/MotesSpinner.tsx';
import {
  IconArrowLeft,
  IconArrowRight,
  IconArrowUp,
  IconCheck,
  IconClose,
  IconExpand,
  IconPlus,
} from '../../primitives/Icons.tsx';
import {
  mountInspectorEngineStandalone,
  type InspectorEngineStandaloneCtx,
} from '../../widgets/inspectorEngine.ts';
import type {
  InspectorViewCallbacks,
  SaveColorTokenRequest,
  SaveColorTokenResult,
} from '../../models.ts';
import { InspectorEmptyState } from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  KitIconButton,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  KitTab,
  KitTabBar,
} from '../../studio-ui.dotproj/pc/kit-chrome.pc.tsx';
import {
  KitAgentMessage,
  KitUserMessage,
} from '../../studio-ui.dotproj/pc/kit-chat.pc.tsx';
import {
  IconPalette,
  IconPanelRight,
  IconSliders,
  IconSparkles,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  QueuedMessageCard,
  QueuedMessageTray,
  QuickReplyChip,
  RoomActionBtn,
  RoomThreadBar,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import { MetalMount } from '../../primitives/MetalMount.tsx';
import {
  mountThreadRichBodyStandalone,
  type ThreadRichBodyStandaloneCtx,
} from '../../widgets/threadRichBody.ts';
import type {
  ThreadBlockActionCallbacks,
  ThreadViewBlobRef,
  ThreadViewBlock,
} from '../../models.ts';

function InspectorEngineMetal(props: {
  sections: readonly InspectorSection[];
  callbacks: InspectorViewCallbacks;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const listenersRef = useRef(new Set<() => void>());
  const ctxRef = useRef<InspectorEngineStandaloneCtx | null>(null);
  if (!ctxRef.current) {
    ctxRef.current = {
      getSections: () => propsRef.current.sections,
      getCallbacks: () => propsRef.current.callbacks,
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }
  const sync = useCallback(() => {
    for (const fn of listenersRef.current) fn();
  }, []);
  const mountFn = useCallback(
    (rootEl: Element, ctx: InspectorEngineStandaloneCtx) =>
      mountInspectorEngineStandalone(rootEl, ctx),
    [],
  );
  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export type ChatAttachmentItem = {
  id: string;
  name: string;
  url: string;
  kind?: string;
};

export type ChatChoiceItem = {
  id: string;
  label: string;
  url: string;
};

export type ChatQuickReplyItem = {
  label: string;
  prompt: string;
};

export type ChatAgentStepItem = {
  step: number;
  action: string;
  label: string;
  detail?: string;
  ok: boolean;
};

export type QueuedMessageItem = {
  id: string;
  text: string;
  attachmentCount?: number;
};

export type ThreadMessage = {
  id: string;
  text: string;
  attachments?: ChatAttachmentItem[];
  blobAttachments?: ThreadViewBlobRef[];
  blocks?: ThreadViewBlock[];
  reactions?: Record<string, string[]>;
  replies: Array<{
    id: string;
    author: 'user' | 'designer';
    text: string;
    images?: Array<{ label: string; url: string }>;
    choices?: ChatChoiceItem[];
    selectedChoiceId?: string | null;
    quickReplies?: ChatQuickReplyItem[];
    attachments?: ThreadViewBlobRef[];
    blocks?: ThreadViewBlock[];
    reactions?: Record<string, string[]>;
    agentSteps?: ChatAgentStepItem[];
  }>;
};

export type ProjectSourceChip = {
  id: string;
  filename: string;
  thumbUrl?: string | null;
};

export type LiveChatOptionItem = {
  id: string;
  label: string;
  rationale?: string;
  badges?: string[];
};

export type LiveChatOptionsProps = {
  items: LiveChatOptionItem[];
  activeId: string | null;
  onToggle: (id: string | null) => void;
  onKeep: (id: string) => void;
  onDismiss: () => void;
};

export type SwarmRunModeView =
  | 'auto'
  | 'divide_and_conquer'
  | 'separate_versions'
  | 'explore_variations';

export type SwarmVariationAxisView = 'layout' | 'style' | 'creative';

export type SwarmRunSettingsView = {
  mode: SwarmRunModeView;
  count: number;
  variationAxis: SwarmVariationAxisView;
  workerModels: string[];
  experimentBold: boolean;
};

export type SwarmModelOptionView = {
  id: string;
  provider: string;
  model: string;
  label: string;
  tier: string;
};

export type ActiveSwarmWorkerView = {
  workerId: string;
  name: string;
  model?: string | null;
  status: 'running' | 'committed' | 'cancelled' | 'failed';
  elapsedMs?: number;
};

export type ActiveSwarmView = {
  runId: string;
  mode: string;
  workers: ActiveSwarmWorkerView[];
};

export type RightPanelTab = 'design' | 'properties' | 'chat';

export type RightDesignerPanelProps = {
  open: boolean;
  width?: number;
  onResize?: (width: number) => void;
  /** Optional card docked below the right inspector panel (with a gap), staying visible when collapsed. */
  belowPanel?: ReactNode;
  activeTab: RightPanelTab;
  /** Hide the Chat tab (a host app supplies its own agent chat); Design & Properties remain available. */
  hideChat?: boolean;
  scopeTitle: string;
  canStepBack: boolean;
  messages: ThreadMessage[];
  pendingAttachments: ChatAttachmentItem[];
  projectSources?: ProjectSourceChip[];
  liveOptions?: LiveChatOptionsProps | null;
  liveAgentSteps?: ChatAgentStepItem[];
  workingPhase: 'drafting' | 'watching' | 'refining' | null;
  agentBusy?: boolean;
  queuedMessages?: QueuedMessageItem[];
  onQueueMessage?: (text: string) => void;
  onRemoveQueuedMessage?: (queueId: string) => void;
  onSteerQueuedMessage?: (queueId: string) => void;
  onCancelTurn?: () => void;
  /** Active parallel Shotgun/Swarm wave for per-worker status & Stop Current controls. */
  activeSwarm?: ActiveSwarmView | null;
  onCancelSwarmWorker?: (runId: string, workerId: string) => void;
  /** Composer Run Settings (mode, worker count, variation axis, per-agent models, bold). */
  runSettings?: SwarmRunSettingsView;
  availableModels?: SwarmModelOptionView[];
  onUpdateRunSettings?: (patch: Partial<SwarmRunSettingsView>) => void;
  /** Explicit composer responder mode (`auto | built-in | external-agent | room-only`). */
  responderMode?: 'auto' | 'built-in' | 'external-agent' | 'room-only';
  /** Honest transport status badge (e.g. "Claude · live-push" or "Built-in Fast" or "Room · queued"). */
  responderStatusLabel?: string;
  onSelectResponderMode?: (mode: 'auto' | 'built-in' | 'external-agent' | 'room-only') => void;
  /** Visual styling sections shown in the Design tab. */
  inspectorSections: InspectorSection[];
  /** Node/component props, inputs, and engine controls shown in the Properties tab. */
  propertiesSections?: InspectorSection[];
  /** Webflow-style top-of-inspector diagnostic summary & step-through bar. */
  diagnosticsBanner?: ReactNode;
  statesSection?: ReactNode;
  transitionSection?: ReactNode;
  designPopover?: ReactNode;
  dialsFooter?: ReactNode;
  propertiesFooter?: ReactNode;
  onSelectTab: (tab: RightPanelTab) => void;
  onInspectorChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
  onInspectorReset?: (targetId: string | null, controlId: string) => void;
  onInspectorLockToggle?: (targetId: string | null, controlId: string, locked: boolean) => void;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  colorTokenTargetLabel?: string | null;
  onToggleOpen: () => void;
  onStepBack: () => void;
  pinResolveAction?: {
    resolved: boolean;
    claimedBy?: string | null;
    onToggle: () => void;
  } | null;
  onSendMessage: (text: string) => void;
  onSendQuickReply?: (prompt: string) => void;
  onResynthesizeFromSources?: (prompt: string) => void;
  onAddAttachment: (file: { name: string; url: string; kind: string }) => void;
  onRemoveAttachment: (id: string) => void;
  onPickChoice: (messageId: string, replyId: string, choiceId: string) => void;
  onFlagRefinement: (text: string) => void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
  /** Shared `<ThreadView variant="panel" />` rendered when focused on a stage comment pin. */
  pinnedThreadView?: ReactNode;
  /** Live participant typing labels scoped to the active thread (e.g. `["Nova is typing…"]`). */
  typingLabels?: string[];
  /** Peer names whose read cursor has reached this thread (`"Seen by …"`). */
  seenBy?: string[];
  /** Upload a binary file directly into the active thread's workspace BlobStore. */
  onUploadFile?: (file: File) => void;
  /** Notifies the WorkspaceChannel of local typing activity (Rust server manages the 3.5s TTL). */
  onComposerTyping?: (typing: boolean) => void;
  /** Number of canvas doodle strokes on the active document (shared with AI & comments). */
  doodleStrokeCount?: number;
  doodleColor?: string;
  doodlesDimmed?: boolean;
  /** Selected layer/component label surfaced as a removable AI targeting chip above the composer. */
  selectedLayerLabel?: string | null;
  onClearSelectedLayer?: () => void;
  onClearDoodles?: () => void;
  onToggleDoodlesDimmed?: () => void;
  canUndoEdit?: boolean;
  onUndoEdit?: () => void;
} & ThreadBlockActionCallbacks;

type LightboxItem = {
  url: string;
  label: string;
  choiceId?: string;
  isSketch?: boolean;
};

type LightboxState = {
  items: LightboxItem[];
  index: number;
  choiceContext?: { messageId: string; replyId: string };
};

const PHASE_COPY: Record<'drafting' | 'watching' | 'refining', string> = {
  drafting: 'Drafting…',
  watching: 'Watching…',
  refining: 'Refining…',
};

const CHOICE_LETTERS = ['A', 'B', 'C', 'D', 'E', 'F'];

function summarizeStepTrail(steps: ChatAgentStepItem[]): string {
  const uniqueLabels: string[] = [];
  for (const s of steps) {
    if (!uniqueLabels.includes(s.label)) uniqueLabels.push(s.label);
  }
  if (uniqueLabels.length === 0) return 'Done';
  if (uniqueLabels.length === 1) {
    return steps.length > 1 ? `${uniqueLabels[0]} ×${steps.length}` : uniqueLabels[0]!;
  }
  if (uniqueLabels.length === 2) {
    return `${uniqueLabels[0]} · ${uniqueLabels[1]}`;
  }
  return `${uniqueLabels[0]} · ${uniqueLabels[1]} +${uniqueLabels.length - 2}`;
}

function renderInlineSpans(line: string, keyPrefix: string): ReactNode[] {
  const tokens = line.split(/(\*\*[^*]+\*\*|`[^`]+`)/g);
  return tokens.map((part, idx) => {
    if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
      return (
        <strong key={`${keyPrefix}-${idx}`} className="dw-prose-strong">
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
      return (
        <code key={`${keyPrefix}-${idx}`} className="dw-prose-code">
          {part.slice(1, -1)}
        </code>
      );
    }
    return part;
  });
}

function renderCleanProse(text: string): ReactNode {
  const blocks = text.trim().split(/\n{2,}/);
  return blocks.map((block, bIdx) => {
    const lines = block.split('\n').map((l) => l.trimEnd());
    const isList = lines.every((l) => /^\s*[-•*]\s+/.test(l));
    if (isList) {
      return (
        <ul key={`b-${bIdx}`} className="dw-prose-list">
          {lines.map((l, lIdx) => (
            <li key={`li-${bIdx}-${lIdx}`}>
              {renderInlineSpans(l.replace(/^\s*[-•*]\s+/, ''), `li-${bIdx}-${lIdx}`)}
            </li>
          ))}
        </ul>
      );
    }
    return (
      <p key={`p-${bIdx}`} className="dw-prose-p">
        {lines.map((l, lIdx) => (
          <span key={`ln-${bIdx}-${lIdx}`}>
            {lIdx > 0 ? <br /> : null}
            {renderInlineSpans(l, `p-${bIdx}-${lIdx}`)}
          </span>
        ))}
      </p>
    );
  });
}

const CHAT_STARTER_PROMPTS: ReadonlyArray<{ label: string; prompt: string }> = [
  {
    label: 'Make the motion feel calmer & dreamier',
    prompt: 'Make the motion feel calmer, slower, and dreamier.',
  },
  {
    label: 'Paint a new glowing element into this scene',
    prompt: 'Paint a small warm glowing accent element that matches this palette and add it to the scene.',
  },
  {
    label: 'Propose 3 fresh mood & palette variations',
    prompt: 'Stage 3 distinct mood and palette variations I can preview live.',
  },
  {
    label: 'Add subtle pointer hover interactivity',
    prompt: 'Add gentle interactive hover response when I move my pointer across the canvas.',
  },
];

type ChatComposerHandle = {
  getDraft: () => string;
  clear: () => void;
  appendText: (text: string) => void;
  focus: () => void;
};

/**
 * Isolated Chat composer leaf so typing in the right-panel chat box never
 * re-renders the 1,800-line `RightDesignerPanel`, past messages, or markdown parsing.
 */
const ChatDraftComposer = memo(function ChatDraftComposer(props: {
  handleRef: MutableRefObject<ChatComposerHandle | null>;
  feedbackMode: boolean;
  isBusy: boolean;
  hasProjectSources: boolean;
  hasPendingAttachments: boolean;
  onSubmitDraft: (rawDraft: string) => boolean;
  onComposerTyping?: (typing: boolean) => void;
  onAttachClick: () => void;
  runSettings?: SwarmRunSettingsView;
  availableModels?: SwarmModelOptionView[];
  onUpdateRunSettings?: (patch: Partial<SwarmRunSettingsView>) => void;
  runSettingsOpen: boolean;
  onToggleRunSettings: () => void;
  onCloseRunSettings: () => void;
  hasFeedbackAction: boolean;
  onToggleFeedbackMode: () => void;
}) {
  const [draft, setDraft] = useState('');
  const draftRef = useRef('');
  draftRef.current = draft;
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const notifyTyping = useTypingPresence(props.onComposerTyping);

  props.handleRef.current = {
    getDraft: () => draftRef.current,
    clear: () => {
      draftRef.current = '';
      setDraft('');
      notifyTyping(false);
    },
    appendText: (text: string) => {
      setDraft((prev) => {
        const next = prev.trim() ? `${prev.trim()}\n${text}` : text;
        draftRef.current = next;
        return next;
      });
    },
    focus: () => {
      textareaRef.current?.focus();
    },
  };

  const canSend = draft.trim().length > 0 || props.hasPendingAttachments;
  const handleSubmit = () => {
    if (!canSend) return;
    if (props.onSubmitDraft(draftRef.current)) {
      draftRef.current = '';
      setDraft('');
      notifyTyping(false);
    }
  };

  return (
    <div className={`dw-composer-card${props.feedbackMode ? ' dw-composer-card--feedback' : ''}`}>
      <textarea
        ref={textareaRef}
        value={draft}
        rows={2}
        placeholder={
          props.feedbackMode
            ? 'Describe what to refine in Dotwork (sent to your dev agent)…'
            : props.isBusy
              ? 'Queue a follow-up while agent works… (Enter to queue)'
              : props.hasProjectSources
                ? 'Refine motion, paint an element, or re-render…'
                : 'Ask Dotwork to edit, animate, or paint…'
        }
        onChange={(e) => {
          const next = e.target.value;
          draftRef.current = next;
          setDraft(next);
          notifyTyping(next.trim().length > 0);
        }}
        onBlur={() => notifyTyping(false)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            handleSubmit();
          }
        }}
      />
      {props.runSettingsOpen && props.runSettings && props.onUpdateRunSettings ? (
        <div className="dw-run-settings-popover" data-testid="chat-run-settings-popover">
          <div className="dw-run-settings-head">
            <span>Run settings</span>
            <button
              type="button"
              className="dw-run-settings-close"
              onClick={props.onCloseRunSettings}
              aria-label="Close run settings"
            >
              ×
            </button>
          </div>
          <div className="dw-run-settings-seg" role="group" aria-label="Swarm mode">
            {(
              [
                ['auto', 'Auto'],
                ['divide_and_conquer', 'Divide'],
                ['separate_versions', 'Versions'],
                ['explore_variations', 'Variations'],
              ] as const
            ).map(([val, label]) => (
              <button
                key={val}
                type="button"
                data-testid={`run-mode-${val}`}
                className={`dw-run-settings-seg-btn${
                  props.runSettings!.mode === val ? ' dw-run-settings-seg-btn--active' : ''
                }`}
                onClick={() => props.onUpdateRunSettings?.({ mode: val })}
              >
                {label}
              </button>
            ))}
          </div>
          {props.runSettings.mode !== 'auto' ? (
            <div className="dw-run-settings-row">
              <span className="dw-run-settings-label">
                {props.runSettings.mode === 'explore_variations' ? 'Frames' : 'Agents'}
              </span>
              <div className="dw-run-settings-counts">
                {[2, 3, 4, 5, 6].map((n) => (
                  <button
                    key={n}
                    type="button"
                    data-testid={`run-count-${n}`}
                    className={`dw-run-settings-count-btn${
                      props.runSettings!.count === n
                        ? ' dw-run-settings-count-btn--active'
                        : ''
                    }`}
                    onClick={() => props.onUpdateRunSettings?.({ count: n })}
                  >
                    {n}
                  </button>
                ))}
              </div>
            </div>
          ) : null}
          {props.runSettings.mode === 'explore_variations' ? (
            <div className="dw-run-settings-row">
              <span className="dw-run-settings-label">Axis</span>
              <div className="dw-run-settings-seg" role="group" aria-label="Variation axis">
                {(
                  [
                    ['layout', 'Layout'],
                    ['style', 'Style'],
                    ['creative', 'Creative'],
                  ] as const
                ).map(([axis, label]) => (
                  <button
                    key={axis}
                    type="button"
                    data-testid={`run-axis-${axis}`}
                    className={`dw-run-settings-seg-btn${
                      props.runSettings!.variationAxis === axis
                        ? ' dw-run-settings-seg-btn--active'
                        : ''
                    }`}
                    onClick={() => props.onUpdateRunSettings?.({ variationAxis: axis })}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
          ) : null}
          {props.runSettings.mode === 'separate_versions' &&
          props.availableModels &&
          props.availableModels.length > 0 ? (
            <div className="dw-run-settings-models">
              <div className="dw-run-settings-row">
                <span className="dw-run-settings-label">Per-agent models</span>
                {props.runSettings.workerModels.some((m) => m.length > 0) ? (
                  <button
                    type="button"
                    className="dw-run-settings-reset"
                    onClick={() => props.onUpdateRunSettings?.({ workerModels: [] })}
                  >
                    Reset
                  </button>
                ) : null}
              </div>
              {Array.from({ length: Math.min(6, Math.max(2, props.runSettings.count)) }).map(
                (_, idx) => (
                  <label key={idx} className="dw-run-settings-model-row">
                    <span>Agent {idx + 1}</span>
                    <select
                      data-testid={`run-model-${idx}`}
                      value={props.runSettings!.workerModels[idx] ?? ''}
                      onChange={(e) => {
                        const next = [...(props.runSettings!.workerModels ?? [])];
                        next[idx] = e.target.value;
                        props.onUpdateRunSettings?.({ workerModels: next });
                      }}
                    >
                      <option value="">Default fast model</option>
                      {props.availableModels!.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.label}
                        </option>
                      ))}
                    </select>
                  </label>
                ),
              )}
            </div>
          ) : null}
          <label className="dw-run-settings-check">
            <input
              type="checkbox"
              data-testid="run-experiment-bold"
              checked={props.runSettings.experimentBold}
              onChange={(e) =>
                props.onUpdateRunSettings?.({ experimentBold: e.target.checked })
              }
            />
            <span>Experiment &amp; surprise me</span>
          </label>
        </div>
      ) : null}
      <div className="dw-composer-foot">
        <button
          type="button"
          className="dw-attach-btn"
          title="Attach reference image or PDF"
          data-testid="chat-attach-btn"
          onClick={props.onAttachClick}
        >
          <IconPlus />
        </button>
        {props.runSettings && props.onUpdateRunSettings ? (
          <button
            type="button"
            className={`dw-feedback-toggle-btn${
              props.runSettingsOpen ||
              props.runSettings.mode !== 'auto' ||
              props.runSettings.experimentBold
                ? ' dw-feedback-toggle-btn--active'
                : ''
            }`}
            title="Parallel swarm & variation run settings"
            data-testid="chat-run-settings-toggle"
            onClick={props.onToggleRunSettings}
          >
            {props.runSettings.mode === 'divide_and_conquer'
              ? `${props.runSettings.count}× Divide`
              : props.runSettings.mode === 'separate_versions'
                ? `${props.runSettings.count}× Versions`
                : props.runSettings.mode === 'explore_variations'
                  ? `${props.runSettings.count}× ${props.runSettings.variationAxis}`
                  : props.runSettings.experimentBold
                    ? 'Swarm · Bold'
                    : 'Swarm'}
          </button>
        ) : null}
        {props.hasFeedbackAction ? (
          <button
            type="button"
            className={`dw-feedback-toggle-btn${props.feedbackMode ? ' dw-feedback-toggle-btn--active' : ''}`}
            title="Send feedback to your sidecar dev agent or GitHub"
            data-testid="chat-feedback-toggle"
            onClick={props.onToggleFeedbackMode}
          >
            Feedback
          </button>
        ) : null}
        <span className="dw-composer-hint">
          ↵ {props.feedbackMode ? 'Send feedback' : props.isBusy ? 'Queue' : 'Send'}
        </span>
        <IconButton
          title={props.feedbackMode ? 'Send feedback' : props.isBusy ? 'Queue draft message' : 'Send'}
          variant="ivory"
          size="sm"
          disabled={!canSend}
          onClick={handleSubmit}
        >
          <IconArrowUp />
        </IconButton>
      </div>
    </div>
  );
});

function RightDesignerPanelInner(props: RightDesignerPanelProps) {
  const activeTab: RightPanelTab =
    props.hideChat && props.activeTab === 'chat' ? 'design' : props.activeTab;
  const [dragOver, setDragOver] = useState(false);
  const [lightbox, setLightbox] = useState<LightboxState | null>(null);
  const [feedbackMode, setFeedbackMode] = useState(false);
  const [feedbackGithub, setFeedbackGithub] = useState(false);
  const [feedbackContext, setFeedbackContext] = useState<string | null>(null);
  const [runSettingsOpen, setRunSettingsOpen] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const threadEndRef = useRef<HTMLDivElement | null>(null);
  const composerHandleRef = useRef<ChatComposerHandle | null>(null);

  useEffect(() => {
    if (activeTab === 'chat') {
      threadEndRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
    }
  }, [activeTab, props.messages.length, props.workingPhase]);

  useEffect(() => {
    if (!lightbox) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        setLightbox(null);
      } else if (e.key === 'ArrowRight' && lightbox.items.length > 1) {
        e.preventDefault();
        setLightbox((cur) =>
          cur ? { ...cur, index: (cur.index + 1) % cur.items.length } : null,
        );
      } else if (e.key === 'ArrowLeft' && lightbox.items.length > 1) {
        e.preventDefault();
        setLightbox((cur) =>
          cur ? { ...cur, index: (cur.index - 1 + cur.items.length) % cur.items.length } : null,
        );
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [lightbox]);

  const activeChoiceSelectedId = (() => {
    if (!lightbox?.choiceContext) return null;
    const msg = props.messages.find((m) => m.id === lightbox.choiceContext?.messageId);
    const rep = msg?.replies.find((r) => r.id === lightbox.choiceContext?.replyId);
    return rep?.selectedChoiceId ?? null;
  })();

  const lightboxModal = lightbox
    ? (() => {
        const current = lightbox.items[lightbox.index] ?? lightbox.items[0];
        if (!current) return null;
        const hasMany = lightbox.items.length > 1;
        const isPicked = Boolean(
          current.choiceId && activeChoiceSelectedId === current.choiceId,
        );
        const letter = current.choiceId ? CHOICE_LETTERS[lightbox.index] ?? '' : '';
        return (
          <div
            className="dw-lightbox-backdrop"
            role="dialog"
            aria-modal="true"
            aria-label={current.label}
            data-testid="image-lightbox"
            onClick={() => setLightbox(null)}
          >
            <div className="dw-lightbox-card" onClick={(e) => e.stopPropagation()}>
              <div className="dw-lightbox-head">
                <span className="dw-lightbox-title">
                  {letter ? <span className="dw-choice-badge">{letter}</span> : null}
                  <span>{current.label}</span>
                  {hasMany ? (
                    <span className="dw-lightbox-counter">
                      {lightbox.index + 1} / {lightbox.items.length}
                    </span>
                  ) : null}
                </span>
                <button
                  type="button"
                  className="dw-panel-collapse"
                  title="Close (Esc)"
                  aria-label="Close preview"
                  onClick={() => setLightbox(null)}
                >
                  <IconClose />
                </button>
              </div>

              <div
                className={`dw-lightbox-stage${current.isSketch ? ' dw-lightbox-stage--sketch' : ''}`}
              >
                {hasMany ? (
                  <button
                    type="button"
                    className="dw-lightbox-nav dw-lightbox-nav--prev"
                    title="Previous (←)"
                    aria-label="Previous"
                    onClick={() =>
                      setLightbox((cur) =>
                        cur
                          ? {
                              ...cur,
                              index: (cur.index - 1 + cur.items.length) % cur.items.length,
                            }
                          : null,
                      )
                    }
                  >
                    <IconArrowLeft />
                  </button>
                ) : null}

                <img src={current.url} alt={current.label} className="dw-lightbox-img" />

                {hasMany ? (
                  <button
                    type="button"
                    className="dw-lightbox-nav dw-lightbox-nav--next"
                    title="Next (→)"
                    aria-label="Next"
                    onClick={() =>
                      setLightbox((cur) =>
                        cur ? { ...cur, index: (cur.index + 1) % cur.items.length } : null,
                      )
                    }
                  >
                    <IconArrowRight />
                  </button>
                ) : null}
              </div>

              {lightbox.choiceContext && current.choiceId ? (
                <div className="dw-lightbox-foot">
                  <button
                    type="button"
                    className={`dw-pill-btn${isPicked ? ' dw-pill-btn--primary' : ''}`}
                    onClick={() => {
                      props.onPickChoice(
                        lightbox.choiceContext!.messageId,
                        lightbox.choiceContext!.replyId,
                        current.choiceId!,
                      );
                    }}
                  >
                    {isPicked ? 'Selected' : 'Pick this direction'}
                  </button>
                </div>
              ) : null}
            </div>
          </div>
        );
      })()
    : null;

  if (!props.open) {
    return (
      <>
        <div className="dw-panel-reveal dw-panel-reveal--right">
          <IconButton title="Show panel (⌘])" onClick={props.onToggleOpen}>
            <IconPanelRight />
          </IconButton>
        </div>
        {props.belowPanel ? (
          <div className="dw-right-rail-minimap-float">{props.belowPanel}</div>
        ) : null}
        {lightboxModal}
      </>
    );
  }

  const readFiles = (files: FileList | null) => {
    if (!files || files.length === 0) return;
    Array.from(files).forEach((file) => {
      if (props.onUploadFile) {
        props.onUploadFile(file);
        return;
      }
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === 'string') {
          props.onAddAttachment({
            name: file.name,
            url: reader.result,
            kind: file.type.includes('pdf') ? 'pdf' : 'image',
          });
        }
      };
      reader.readAsDataURL(file);
    });
  };

  const onFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    readFiles(e.target.files);
    e.target.value = '';
  };

  const onDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDragOver(false);
    readFiles(e.dataTransfer.files);
  };

  const isBusy = Boolean(props.workingPhase || props.agentBusy);

  const submitDraftText = (rawDraft: string): boolean => {
    const raw = rawDraft.trim();
    if (!raw && props.pendingAttachments.length === 0) return false;
    const isSlashFeedback = /^\/feedback\b/i.test(raw);
    if ((feedbackMode || isSlashFeedback) && props.onSendFeedback) {
      const msg = isSlashFeedback ? raw.replace(/^\/feedback\s*/i, '').trim() : raw;
      if (!msg) return false;
      const ctx = feedbackContext ?? undefined;
      const gh = feedbackGithub;
      setFeedbackMode(false);
      setFeedbackContext(null);
      void Promise.resolve(
        props.onSendFeedback(msg, {
          category: ctx ? 'chat-response' : 'studio-feedback',
          fileGithubIssue: gh,
          contextText: ctx,
        }),
      );
      return true;
    }
    const clean = raw || props.pendingAttachments.map((a) => a.name).join(', ');
    if (isBusy && props.onQueueMessage) {
      props.onQueueMessage(clean);
    } else {
      props.onSendMessage(clean);
    }
    return true;
  };

  const propertiesSections = props.propertiesSections ?? [];
  const ariaLabel =
    activeTab === 'design' ? 'Design' : activeTab === 'properties' ? 'Properties' : 'Chat';

  return (
    <>
      <div className="dw-right-rail-stack">
        <FloatingPanel side="right" ariaLabel={ariaLabel} width={props.width} onResize={props.onResize}>
        <KitTabBar
          spread="icons"
          root={{ role: 'tablist', 'aria-label': 'Inspector tabs' }}
          trailing={
            <KitIconButton
              size="xs"
              tone="ghost"
              root={{
                title: 'Hide panel (⌘])',
                'aria-label': 'Hide panel',
                'data-testid': 'toggle-right-panel',
                onClick: props.onToggleOpen,
              }}
            >
              <IconPanelRight />
            </KitIconButton>
          }
        >
          <KitTab
            active={activeTab === 'design'}
            iconOnly
            icon={<IconPalette size="sm" />}
            root={{
              role: 'tab',
              title: 'Design',
              'aria-label': 'Design',
              'aria-selected': activeTab === 'design',
              'data-testid': 'tab-design',
              onClick: () => props.onSelectTab('design'),
            }}
          />
          <KitTab
            active={activeTab === 'properties'}
            iconOnly
            icon={<IconSliders size="sm" />}
            root={{
              role: 'tab',
              title: 'Properties',
              'aria-label': 'Properties',
              'aria-selected': activeTab === 'properties',
              'data-testid': 'tab-properties',
              onClick: () => props.onSelectTab('properties'),
            }}
          />
          {props.hideChat ? null : (
            <KitTab
              active={activeTab === 'chat'}
              iconOnly
              icon={<IconSparkles size="sm" />}
              root={{
                role: 'tab',
                title: 'Chat',
                'aria-label': 'Chat',
                'aria-selected': activeTab === 'chat',
                'data-testid': 'tab-chat',
                onClick: () => props.onSelectTab('chat'),
              }}
            />
          )}
        </KitTabBar>

        {activeTab !== 'chat' && props.diagnosticsBanner ? (
          <div style={{ padding: '8px 10px 0 10px', flexShrink: 0 }}>
            {props.diagnosticsBanner}
          </div>
        ) : null}

        {activeTab === 'design' ? (
          <div className="dw-design-body">
            {props.statesSection ? (
              <div style={{ flexShrink: 0, position: 'relative', zIndex: 12 }}>
                {props.statesSection}
              </div>
            ) : null}
            <div className="dw-design-scroll">
              {props.inspectorSections.length > 0 ? (
                <InspectorEngineMetal
                  sections={props.inspectorSections}
                  callbacks={{
                    onChange: props.onInspectorChange,
                    onReset: props.onInspectorReset,
                    onToggleLock: props.onInspectorLockToggle,
                    onActivateVariant: props.onActivateVariant,
                    onJumpToSource: props.onJumpToSource,
                    onControlDragStateChange: props.onControlDragStateChange,
                    onSaveColorToken: props.onSaveColorToken,
                    colorTokenTargetLabel: props.colorTokenTargetLabel,
                  }}
                />
              ) : !props.dialsFooter ? (
                <InspectorEmptyState root={{ 'data-testid': 'design-tab-empty' }}>
                  <span style={{ opacity: 0.5, marginBottom: 4, display: 'inline-flex' }}>
                    <IconPalette size="md" />
                  </span>
                  <span style={{ fontWeight: 560, color: 'var(--dw-ink, var(--dw-prose))' }}>
                    {propertiesSections.length > 0 ? 'Component properties available' : 'No visual styles'}
                  </span>
                  <span style={{ fontSize: 11, opacity: 0.72, maxWidth: 210, lineHeight: 1.45 }}>
                    {propertiesSections.length > 0
                      ? 'This selection exposes component inputs rather than direct visual styles.'
                      : 'Select a layer on the canvas or in Layers to edit its visual styles.'}
                  </span>
                  {propertiesSections.length > 0 ? (
                    <button
                      type="button"
                      className="dw-notice-btn"
                      data-testid="design-empty-open-properties"
                      style={{ marginTop: 8 }}
                      onClick={() => props.onSelectTab('properties')}
                    >
                      Open Properties
                    </button>
                  ) : null}
                </InspectorEmptyState>
              ) : null}
              {props.dialsFooter}
            </div>
          </div>
        ) : activeTab === 'properties' ? (
          <div className="dw-design-body" data-testid="properties-tab-body">
            <div className="dw-design-scroll">
              {props.transitionSection}
              {propertiesSections.length > 0 ? (
                <InspectorEngineMetal
                  sections={propertiesSections}
                  callbacks={{
                    onChange: props.onInspectorChange,
                    onReset: props.onInspectorReset,
                    onToggleLock: props.onInspectorLockToggle,
                    onActivateVariant: props.onActivateVariant,
                    onJumpToSource: props.onJumpToSource,
                    onControlDragStateChange: props.onControlDragStateChange,
                    onSaveColorToken: props.onSaveColorToken,
                    colorTokenTargetLabel: props.colorTokenTargetLabel,
                  }}
                />
              ) : null}
              {props.propertiesFooter}
              {!props.transitionSection &&
              propertiesSections.length === 0 &&
              !props.propertiesFooter ? (
                <InspectorEmptyState root={{ 'data-testid': 'properties-tab-empty' }}>
                  <span style={{ opacity: 0.5, marginBottom: 4, display: 'inline-flex' }}>
                    <IconSliders size="md" />
                  </span>
                  <span style={{ fontWeight: 560, color: 'var(--dw-ink, var(--dw-prose))' }}>No properties</span>
                  <span style={{ fontSize: 11, opacity: 0.72, maxWidth: 210, lineHeight: 1.45 }}>
                    No component properties, inputs, or attributes on this selection.
                  </span>
                </InspectorEmptyState>
              ) : null}
            </div>
          </div>
        ) : (
          <>
            <div className="dw-thread" data-testid="chat-thread">
          {props.messages.length === 0 && !props.workingPhase ? (
            <div className="dw-chat-empty" data-testid="chat-empty-state">
              <div className="dw-chat-empty-mark" aria-hidden="true">
                <span className="dw-chat-empty-ring" />
                <span className="dw-chat-empty-core" />
              </div>
              <div className="dw-chat-empty-title">Ask Dotwork</div>
              <div className="dw-chat-empty-sub">
                Direct motion, palette, code, or paint new elements into{' '}
                <span className="dw-chat-empty-scope">{props.scopeTitle}</span>.
              </div>
              <div className="dw-chat-starters">
                {CHAT_STARTER_PROMPTS.map((item) => (
                  <button
                    key={item.label}
                    type="button"
                    className="dw-chat-starter-btn"
                    onClick={() => props.onSendMessage(item.prompt)}
                  >
                    <span>{item.label}</span>
                    <span className="dw-chat-starter-arrow" aria-hidden="true">→</span>
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          {props.projectSources && props.projectSources.length > 0 ? (
            <div className="dw-turn dw-turn--sources" data-testid="chat-inline-sources">
              <div className="dw-chat-source-card">
                <div
                  className={`dw-chat-source-grid${props.projectSources.length > 1 ? ' dw-chat-source-grid--multi' : ''}`}
                >
                  {(() => {
                    const thumbSources = props.projectSources!.filter((s) => Boolean(s.thumbUrl));
                    const thumbLightboxItems = thumbSources.map((s) => ({
                      url: s.thumbUrl!,
                      label: s.filename,
                      isSketch: true,
                    }));
                    return props.projectSources!.map((src) => {
                      const thumbIdx = src.thumbUrl
                        ? Math.max(0, thumbSources.findIndex((s) => s.id === src.id))
                        : 0;
                      return src.thumbUrl ? (
                        <div key={src.id} className="dw-media-wrap dw-chat-source-media">
                          <img
                            src={src.thumbUrl}
                            alt={src.filename}
                            className="dw-chat-source-img dw-media-clickable"
                            onClick={() =>
                              setLightbox({
                                items: thumbLightboxItems,
                                index: thumbIdx,
                              })
                            }
                          />
                          <button
                            type="button"
                            className="dw-expand-btn"
                            title="Expand"
                            aria-label={`Expand ${src.filename}`}
                            onClick={() =>
                              setLightbox({
                                items: thumbLightboxItems,
                                index: thumbIdx,
                              })
                            }
                          >
                            <IconExpand />
                          </button>
                        </div>
                      ) : (
                        <div key={src.id} className="dw-msg-file">
                          {src.filename}
                        </div>
                      );
                    });
                  })()}
                </div>
                <div className="dw-chat-source-foot">
                  <span className="dw-chat-source-caption">
                    {props.projectSources.length === 1
                      ? props.projectSources[0].filename
                      : `${props.projectSources.length} source files`}
                  </span>
                  {props.onResynthesizeFromSources ? (
                    <button
                      type="button"
                      className="dw-chat-rerender-btn"
                      disabled={Boolean(props.workingPhase)}
                      title="Re-render from scratch using original sources"
                      onClick={() => {
                        const clean = (composerHandleRef.current?.getDraft() ?? '').trim();
                        const prompt = clean
                          ? `Re-render from scratch: ${clean}`
                          : 'Re-render from scratch';
                        props.onResynthesizeFromSources?.(prompt);
                        composerHandleRef.current?.clear();
                      }}
                    >
                      Re-render
                    </button>
                  ) : null}
                </div>
              </div>
            </div>
          ) : null}

          {props.pinnedThreadView ? (
            <div data-testid="sidebar-pinned-thread-view" style={{ marginBottom: 8 }}>
              {props.pinnedThreadView}
            </div>
          ) : (
            <>
          {props.pinResolveAction ? (
            <RoomThreadBar
              resolved={props.pinResolveAction.resolved}
              style={{ marginBottom: 8 }}
              status={
                props.pinResolveAction.claimedBy
                  ? `Claimed by ${props.pinResolveAction.claimedBy}`
                  : props.pinResolveAction.resolved
                    ? 'Resolved comment'
                    : 'Open comment thread'
              }
              actions={
                <RoomActionBtn
                  accent={!props.pinResolveAction.resolved}
                  root={{
                    'data-testid': 'pin-resolve-toggle',
                    onClick: props.pinResolveAction.onToggle,
                  }}
                >
                  {props.pinResolveAction.resolved ? 'Reopen' : 'Resolve'}
                </RoomActionBtn>
              }
            />
          ) : null}

          {props.messages.map((m, msgIdx) => (
            <div key={m.id} className="dw-turn">
              <KitUserMessage
                root={{ className: 'dw-msg-user' }}
                attachment={
                  m.attachments && m.attachments.length > 0 ? (
                    <div className="dw-msg-attachments">
                      {m.attachments.map((att) =>
                        att.kind === 'pdf' ? (
                          <div key={att.id} className="dw-msg-file">
                            {att.name}
                          </div>
                        ) : (
                          <div key={att.id} className="dw-media-wrap">
                            <img
                              src={att.url}
                              alt={att.name}
                              title="Expand"
                              className="dw-msg-img dw-media-clickable"
                              onClick={() =>
                                setLightbox({
                                  items: [{ url: att.url, label: att.name, isSketch: true }],
                                  index: 0,
                                })
                              }
                            />
                            <button
                              type="button"
                              className="dw-expand-btn"
                              title="Expand"
                              aria-label={`Expand ${att.name}`}
                              onClick={() =>
                                setLightbox({
                                  items: [{ url: att.url, label: att.name, isSketch: true }],
                                  index: 0,
                                })
                              }
                            >
                              <IconExpand />
                            </button>
                          </div>
                        ),
                      )}
                    </div>
                  ) : null
                }
              >
                {m.text ? <div className="dw-msg-user-text">{m.text}</div> : null}
                <EntryRichBodyMetal
                  entryId={m.id}
                  attachments={m.blobAttachments}
                  blocks={m.blocks}
                  reactions={m.reactions}
                  resolveBlobUrl={props.resolveBlobUrl}
                  onAnswerPrompt={props.onAnswerPrompt}
                  onSelectGallery={props.onSelectGallery}
                  onReact={props.onReact}
                />
                <div className="dw-msg-user-meta">
                  <button
                    type="button"
                    className="dw-msg-flag"
                    title="Log for engine refinement"
                    onClick={() => props.onFlagRefinement(m.text)}
                  >
                    Flag
                  </button>
                </div>
              </KitUserMessage>

              {m.replies.map((r, replyIdx) => {
                const isLatestReply =
                  msgIdx === props.messages.length - 1 && replyIdx === m.replies.length - 1;
                return (
                <KitAgentMessage
                  key={r.id}
                  root={{ className: 'dw-msg-ai' }}
                  sender={
                    r.agentSteps && r.agentSteps.length > 0 ? (
                      <details className="dw-activity-rail" data-testid="chat-agent-steps">
                        <summary className="dw-activity-summary">
                          <span className="dw-activity-spark" aria-hidden="true" />
                          <span className="dw-activity-summary-text">
                            {summarizeStepTrail(r.agentSteps)}
                          </span>
                          <span className="dw-activity-chevron" aria-hidden="true">›</span>
                        </summary>
                        <div className="dw-activity-timeline">
                          {r.agentSteps.map((st) => (
                            <div
                              key={`${st.step}:${st.action}`}
                              className={`dw-activity-item${st.ok ? '' : ' dw-activity-item--err'}`}
                            >
                              <span className="dw-activity-node" aria-hidden="true" />
                              <span className="dw-activity-label">{st.label}</span>
                              {st.detail ? (
                                <span className="dw-activity-detail">{st.detail}</span>
                              ) : null}
                            </div>
                          ))}
                        </div>
                      </details>
                    ) : null
                  }
                >
                  {r.text ? <div className="dw-msg-ai-text">{renderCleanProse(r.text)}</div> : null}
                  <EntryRichBodyMetal
                    entryId={r.id}
                    attachments={r.attachments}
                    blocks={r.blocks}
                    reactions={r.reactions}
                    resolveBlobUrl={props.resolveBlobUrl}
                    onAnswerPrompt={props.onAnswerPrompt}
                    onSelectGallery={props.onSelectGallery}
                    onReact={props.onReact}
                  />

                  {props.onSendFeedback ? (
                    <div className="dw-msg-ai-actions">
                      <button
                        type="button"
                        className="dw-msg-action-btn"
                        title="Send feedback about this response to your dev agent / GitHub"
                        onClick={() => {
                          setFeedbackMode(true);
                          setFeedbackContext(r.text.slice(0, 240));
                        }}
                      >
                        Send feedback
                      </button>
                    </div>
                  ) : null}

                  {isLatestReply &&
                  ((r.quickReplies && r.quickReplies.length > 0) ||
                    ((props.doodleStrokeCount ?? 0) > 0 && props.onClearDoodles) ||
                    (props.canUndoEdit && props.onUndoEdit)) ? (
                    <div className="dw-quick-replies" role="group" aria-label="Suggested follow-ups">
                      {(r.quickReplies ?? []).map((opt, optIdx) => (
                        <QuickReplyChip
                          key={`${opt.label}:${optIdx}`}
                          root={{
                            disabled: Boolean(props.workingPhase),
                            title: opt.prompt,
                            onClick: () => (props.onSendQuickReply ?? props.onSendMessage)(opt.prompt),
                          }}
                        >
                          {opt.label}
                        </QuickReplyChip>
                      ))}
                      {(props.doodleStrokeCount ?? 0) > 0 && props.onClearDoodles ? (
                        <QuickReplyChip
                          root={{
                            'data-testid': 'chat-clear-sketch-chip',
                            title: 'Clear canvas sketch strokes',
                            onClick: props.onClearDoodles,
                          }}
                        >
                          Clear sketch
                        </QuickReplyChip>
                      ) : null}
                      {props.canUndoEdit && props.onUndoEdit ? (
                        <QuickReplyChip
                          root={{
                            'data-testid': 'chat-undo-edit-chip',
                            disabled: Boolean(props.workingPhase),
                            title: 'Undo the latest edit',
                            onClick: props.onUndoEdit,
                          }}
                        >
                          Undo edit
                        </QuickReplyChip>
                      ) : null}
                    </div>
                  ) : null}

                  {r.choices && r.choices.length > 0 ? (
                    <div className="dw-choice-list" role="radiogroup" aria-label="Variations">
                      {r.choices.map((ch, idx) => {
                        const picked = r.selectedChoiceId === ch.id;
                        const letter = CHOICE_LETTERS[idx] ?? String(idx + 1);
                        const openChoiceLightbox = () =>
                          setLightbox({
                            items: r.choices!.map((c) => ({
                              url: c.url,
                              label: c.label,
                              choiceId: c.id,
                            })),
                            index: idx,
                            choiceContext: { messageId: m.id, replyId: r.id },
                          });
                        return (
                          <div
                            key={ch.id}
                            role="radio"
                            tabIndex={0}
                            aria-checked={picked}
                            data-testid={`choice-${ch.id}`}
                            className={`dw-choice-card${picked ? ' dw-choice-card--selected' : ''}`}
                            onClick={() => props.onPickChoice(m.id, r.id, ch.id)}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter' || e.key === ' ') {
                                e.preventDefault();
                                props.onPickChoice(m.id, r.id, ch.id);
                              }
                            }}
                          >
                            <div className="dw-media-wrap">
                              <img src={ch.url} alt={ch.label} className="dw-choice-thumb" />
                              <button
                                type="button"
                                className="dw-expand-btn"
                                title="Expand preview"
                                aria-label={`Expand ${ch.label}`}
                                data-testid={`expand-choice-${ch.id}`}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  openChoiceLightbox();
                                }}
                              >
                                <IconExpand />
                              </button>
                            </div>
                            <div className="dw-choice-foot">
                              <span className="dw-choice-badge">{letter}</span>
                              <span className="dw-choice-label">{ch.label}</span>
                              <span className="dw-choice-check" aria-hidden="true">
                                {picked ? <IconCheck /> : null}
                              </span>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  ) : null}

                  {r.images && r.images.length > 0 ? (
                    <div className="dw-filmstrip">
                      {r.images.map((img, idx) => (
                        <button
                          key={img.label}
                          type="button"
                          className="dw-filmstrip-btn"
                          title={`Expand ${img.label}`}
                          onClick={() =>
                            setLightbox({
                              items: r.images!.map((f) => ({ url: f.url, label: f.label })),
                              index: idx,
                            })
                          }
                        >
                          <img src={img.url} alt={img.label} />
                        </button>
                      ))}
                    </div>
                  ) : null}
                </KitAgentMessage>
                );
              })}
            </div>
          ))}
            </>
          )}

          {props.liveOptions && props.liveOptions.items.length > 0 ? (
            <div className="dw-live-options" role="radiogroup" aria-label="Interactive look options">
              <div className="dw-live-options-head">
                <span className="dw-live-options-title">Try a look live</span>
                <button
                  type="button"
                  className="dw-live-options-dismiss"
                  title="Dismiss options"
                  onClick={() => props.liveOptions?.onDismiss()}
                >
                  Dismiss
                </button>
              </div>
              <div className="dw-live-options-list">
                {props.liveOptions.items.map((opt, idx) => {
                  const active = props.liveOptions?.activeId === opt.id;
                  const letter = CHOICE_LETTERS[idx] ?? String(idx + 1);
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      className={`dw-live-option-btn${active ? ' dw-live-option-btn--active' : ''}`}
                      onClick={() => props.liveOptions?.onToggle(active ? null : opt.id)}
                    >
                      <span className="dw-live-option-badge">{letter}</span>
                      <span className="dw-live-option-copy">
                        <span className="dw-live-option-label">{opt.label}</span>
                        {opt.rationale ? (
                          <span className="dw-live-option-rationale">{opt.rationale}</span>
                        ) : null}
                        {opt.badges && opt.badges.length > 0 ? (
                          <span className="dw-live-option-badges">
                            {opt.badges.map((b) => (
                              <span key={b} className="dw-live-option-tag">
                                {b}
                              </span>
                            ))}
                          </span>
                        ) : null}
                      </span>
                      <span className="dw-live-option-check" aria-hidden="true">
                        {active ? <IconCheck /> : null}
                      </span>
                    </button>
                  );
                })}
              </div>
              {props.liveOptions.activeId ? (
                <div className="dw-live-options-actions">
                  <button
                    type="button"
                    className="dw-live-keep-btn"
                    onClick={() => {
                      const id = props.liveOptions?.activeId;
                      if (id) props.liveOptions?.onKeep(id);
                    }}
                  >
                    Keep this look
                  </button>
                </div>
              ) : null}
            </div>
          ) : null}

          {props.workingPhase || (props.activeSwarm && props.activeSwarm.workers.length > 0) ? (
            <div className="dw-live-working" data-testid="live-agent-steps">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <MotesSpinner
                  label={
                    props.activeSwarm && props.activeSwarm.workers.length > 0
                      ? `${
                          props.activeSwarm.workers.filter((w) => w.status === 'running').length
                        }/${props.activeSwarm.workers.length} swarm agents active…`
                      : props.liveAgentSteps && props.liveAgentSteps.length > 0
                        ? `${props.liveAgentSteps[props.liveAgentSteps.length - 1]!.label}…`
                        : PHASE_COPY[props.workingPhase ?? 'drafting']
                  }
                />
                {props.onCancelTurn ? (
                  <RoomActionBtn
                    root={{
                      title:
                        props.activeSwarm && props.activeSwarm.workers.length > 1
                          ? 'Stop all active swarm agents'
                          : 'Stop current agent turn',
                      'data-testid': 'chat-stop-turn',
                      onClick: props.onCancelTurn,
                    }}
                  >
                    {props.activeSwarm && props.activeSwarm.workers.length > 1 ? 'Stop all' : 'Stop'}
                  </RoomActionBtn>
                ) : null}
              </div>
              {props.activeSwarm && props.activeSwarm.workers.length > 0 ? (
                <div className="dw-swarm-workers" data-testid="live-swarm-workers">
                  {props.activeSwarm.workers.map((w) => (
                    <div
                      key={w.workerId}
                      className={`dw-swarm-worker-row dw-swarm-worker-row--${w.status}`}
                      data-testid={`swarm-worker-${w.workerId}`}
                    >
                      <span className="dw-swarm-worker-dot" aria-hidden="true" />
                      <span className="dw-swarm-worker-name">{w.name}</span>
                      {w.model ? <span className="dw-swarm-worker-model">{w.model}</span> : null}
                      {w.status === 'running' && props.onCancelSwarmWorker ? (
                        <button
                          type="button"
                          className="dw-swarm-worker-stop"
                          title={`Stop ${w.name}`}
                          data-testid={`swarm-stop-worker-${w.workerId}`}
                          onClick={() =>
                            props.onCancelSwarmWorker?.(props.activeSwarm!.runId, w.workerId)
                          }
                        >
                          ×
                        </button>
                      ) : (
                        <span className="dw-swarm-worker-status">{w.status}</span>
                      )}
                    </div>
                  ))}
                </div>
              ) : null}
              {props.liveAgentSteps && props.liveAgentSteps.length > 0 ? (
                <div className="dw-activity-timeline dw-activity-timeline--live">
                  {props.liveAgentSteps.map((st) => (
                    <div
                      key={`${st.step}:${st.action}`}
                      className={`dw-activity-item${st.ok ? '' : ' dw-activity-item--err'}`}
                    >
                      <span className="dw-activity-node" aria-hidden="true" />
                      <span className="dw-activity-label">{st.label}</span>
                      {st.detail ? <span className="dw-activity-detail">{st.detail}</span> : null}
                    </div>
                  ))}
                </div>
              ) : null}
            </div>
          ) : null}
          {props.typingLabels && props.typingLabels.length > 0 && !props.pinnedThreadView ? (
            <div className="dw-typing-banner" data-testid="chat-typing-indicator" role="status">
              <MotesSpinner label={props.typingLabels.join(' · ')} />
            </div>
          ) : null}
          {props.seenBy && props.seenBy.length > 0 && !props.pinnedThreadView ? (
            <div
              data-testid="chat-seen-by"
              style={{
                fontSize: 10,
                color: 'var(--dw-muted, #94a3b8)',
                textAlign: 'right',
                padding: '2px 6px',
              }}
            >
              Seen by {props.seenBy.join(', ')}
            </div>
          ) : null}
          <div ref={threadEndRef} />
        </div>

        <div
          className={`dw-composer${dragOver ? ' dw-composer--drag' : ''}`}
          onDragOver={(e) => {
            e.preventDefault();
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={onDrop}
        >
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,.pdf"
            multiple
            hidden
            onChange={onFileChange}
          />

          {feedbackMode ? (
            <div className="dw-feedback-mode-bar" data-testid="chat-feedback-mode">
              <span className="dw-feedback-mode-label">Feedback → Sidecar</span>
              <label className="dw-feedback-gh-toggle">
                <input
                  type="checkbox"
                  checked={feedbackGithub}
                  onChange={(e) => setFeedbackGithub(e.target.checked)}
                />
                <span>+ GitHub issue</span>
              </label>
              <button
                type="button"
                className="dw-attach-chip-x"
                title="Cancel feedback mode"
                onClick={() => {
                  setFeedbackMode(false);
                  setFeedbackContext(null);
                }}
              >
                <IconClose />
              </button>
            </div>
          ) : null}

          {props.selectedLayerLabel && !props.pinnedThreadView ? (
            <div
              data-testid="chat-selected-layer-chip"
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                padding: '4px 9px',
                marginBottom: 6,
                borderRadius: 8,
                background: 'var(--dw-accent-soft)',
                border: '1px solid var(--dw-accent-border)',
                fontSize: 11,
                color: 'var(--dw-component-ink)',
              }}
            >
              <span style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                <span aria-hidden="true">◇</span>
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: 550 }}>
                  Target: {props.selectedLayerLabel}
                </span>
              </span>
              {props.onClearSelectedLayer ? (
                <button
                  type="button"
                  data-testid="chat-clear-layer-btn"
                  title="Clear layer target (direct whole scene)"
                  onClick={props.onClearSelectedLayer}
                  style={{
                    border: 'none',
                    background: 'transparent',
                    color: 'var(--dw-component-ink)',
                    fontSize: 11,
                    cursor: 'pointer',
                    padding: '1px 4px',
                    borderRadius: 4,
                  }}
                >
                  ✕
                </button>
              ) : null}
            </div>
          ) : null}

          {props.onSelectResponderMode && !props.pinnedThreadView ? (
            <div
              data-testid="chat-responder-bar"
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 6,
                padding: '3px 6px',
                marginBottom: 5,
                borderRadius: 7,
                background: 'var(--dw-panel-hover)',
                border: '1px solid var(--dw-border)',
                fontSize: 10.5,
              }}
            >
              <span
                data-testid="chat-responder-status"
                style={{
                  color: 'var(--dw-muted)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {props.responderStatusLabel ?? 'Auto'}
              </span>
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, flexShrink: 0 }}>
                {(
                  [
                    ['auto', 'Auto'],
                    ['built-in', 'Built-in'],
                    ['external-agent', 'External'],
                    ['room-only', 'Room'],
                  ] as const
                ).map(([mode, label]) => {
                  const active = (props.responderMode ?? 'auto') === mode;
                  return (
                    <button
                      key={mode}
                      type="button"
                      data-testid={`responder-mode-${mode}`}
                      onClick={() => props.onSelectResponderMode?.(mode)}
                      style={{
                        border: 'none',
                        borderRadius: 5,
                        padding: '2px 6px',
                        fontSize: 10,
                        fontWeight: active ? 600 : 500,
                        cursor: 'pointer',
                        background: active ? 'var(--dw-accent, #6366f1)' : 'transparent',
                        color: active ? '#ffffff' : 'var(--dw-muted)',
                      }}
                    >
                      {label}
                    </button>
                  );
                })}
              </span>
            </div>
          ) : null}

          {(props.doodleStrokeCount ?? 0) > 0 && !props.pinnedThreadView ? (
            <div
              data-testid="chat-doodle-context"
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                padding: '5px 9px',
                marginBottom: 6,
                borderRadius: 8,
                background: 'var(--dw-panel-hover)',
                border: '1px solid var(--dw-border)',
                fontSize: 11,
                color: props.doodlesDimmed
                  ? 'var(--dw-muted)'
                  : 'var(--dw-prose)',
              }}
            >
              <span style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                <span
                  aria-hidden="true"
                  style={{
                    width: 7,
                    height: 7,
                    borderRadius: '999px',
                    flexShrink: 0,
                    background: props.doodleColor || '#f472b6',
                    opacity: props.doodlesDimmed ? 0.45 : 1,
                  }}
                />
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {props.doodleStrokeCount}{' '}
                  {props.doodleStrokeCount === 1 ? 'sketch stroke' : 'sketch strokes'}
                  {props.doodlesDimmed ? ' (dimmed)' : ' on canvas · shared with AI'}
                </span>
              </span>
              <span style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                {props.onToggleDoodlesDimmed ? (
                  <button
                    type="button"
                    data-testid="chat-doodle-dim-btn"
                    onClick={props.onToggleDoodlesDimmed}
                    style={{
                      border: 'none',
                      background: 'transparent',
                      color: 'var(--dw-muted, #94a3b8)',
                      fontSize: 10.5,
                      fontWeight: 550,
                      cursor: 'pointer',
                      padding: '2px 5px',
                      borderRadius: 5,
                    }}
                  >
                    {props.doodlesDimmed ? 'Show' : 'Dim'}
                  </button>
                ) : null}
                {props.onClearDoodles ? (
                  <button
                    type="button"
                    data-testid="chat-doodle-clear-btn"
                    onClick={props.onClearDoodles}
                    style={{
                      border: 'none',
                      background: 'transparent',
                      color: 'var(--dw-muted, #94a3b8)',
                      fontSize: 10.5,
                      fontWeight: 550,
                      cursor: 'pointer',
                      padding: '2px 5px',
                      borderRadius: 5,
                    }}
                  >
                    Clear
                  </button>
                ) : null}
              </span>
            </div>
          ) : null}

          {props.pendingAttachments.length > 0 ? (
            <div className="dw-attach-chips">
              {props.pendingAttachments.map((att) => (
                <span key={att.id} className="dw-attach-chip">
                  {att.kind !== 'pdf' ? (
                    <img src={att.url} alt={att.name} className="dw-attach-chip-thumb" />
                  ) : null}
                  <span className="dw-attach-chip-name">{att.name}</span>
                  <button
                    type="button"
                    className="dw-attach-chip-x"
                    title="Remove"
                    onClick={() => props.onRemoveAttachment(att.id)}
                  >
                    <IconClose />
                  </button>
                </span>
              ))}
            </div>
          ) : null}

          {props.queuedMessages && props.queuedMessages.length > 0 ? (
            <QueuedMessageTray
              root={{ 'data-testid': 'chat-queued-tray' }}
              heading={
                props.queuedMessages.length > 1
                  ? `Queued (${props.queuedMessages.length}) · auto-coalesces`
                  : 'Queued · sends next'
              }
            >
              {props.queuedMessages.map((qm) => (
                <QueuedMessageCard
                  key={qm.id}
                  root={{ 'data-testid': `chat-queued-item-${qm.id}` }}
                  meta={
                    qm.attachmentCount && qm.attachmentCount > 0
                      ? `${qm.attachmentCount} attachment${qm.attachmentCount > 1 ? 's' : ''}`
                      : undefined
                  }
                  actions={
                    <>
                      {props.onSteerQueuedMessage ? (
                        <RoomActionBtn
                          accent
                          root={{
                            title: 'Send now (steer current turn immediately)',
                            'data-testid': `chat-queued-send-now-${qm.id}`,
                            onClick: () => props.onSteerQueuedMessage?.(qm.id),
                          }}
                        >
                          Send now
                        </RoomActionBtn>
                      ) : null}
                      {props.onRemoveQueuedMessage ? (
                        <RoomActionBtn
                          root={{
                            title: 'Edit draft in composer',
                            onClick: () => {
                              composerHandleRef.current?.appendText(qm.text);
                              props.onRemoveQueuedMessage?.(qm.id);
                              requestAnimationFrame(() => composerHandleRef.current?.focus());
                            },
                          }}
                        >
                          Edit
                        </RoomActionBtn>
                      ) : null}
                      {props.onRemoveQueuedMessage ? (
                        <RoomActionBtn
                          root={{
                            title: 'Remove queued draft',
                            'aria-label': 'Remove queued draft',
                            onClick: () => props.onRemoveQueuedMessage?.(qm.id),
                          }}
                        >
                          ×
                        </RoomActionBtn>
                      ) : null}
                    </>
                  }
                >
                  {qm.text}
                </QueuedMessageCard>
              ))}
            </QueuedMessageTray>
          ) : null}

          <ChatDraftComposer
            handleRef={composerHandleRef}
            feedbackMode={feedbackMode}
            isBusy={isBusy}
            hasProjectSources={Boolean(props.projectSources && props.projectSources.length > 0)}
            hasPendingAttachments={props.pendingAttachments.length > 0}
            onSubmitDraft={submitDraftText}
            onComposerTyping={props.onComposerTyping}
            onAttachClick={() => fileInputRef.current?.click()}
            runSettings={props.runSettings}
            availableModels={props.availableModels}
            onUpdateRunSettings={props.onUpdateRunSettings}
            runSettingsOpen={runSettingsOpen}
            onToggleRunSettings={() => setRunSettingsOpen((v) => !v)}
            onCloseRunSettings={() => setRunSettingsOpen(false)}
            hasFeedbackAction={Boolean(props.onSendFeedback)}
            onToggleFeedbackMode={() => setFeedbackMode((v) => !v)}
          />
        </div>
          </>
        )}
        </FloatingPanel>
        {props.belowPanel}
      </div>
      {activeTab === 'design' ? props.designPopover : null}
      {lightboxModal}
    </>
  );
}

export const RightDesignerPanel = memo(RightDesignerPanelInner);

function EntryRichBodyMetal(
  props: {
    entryId: string;
    attachments?: ThreadViewBlobRef[];
    blocks?: ThreadViewBlock[];
    reactions?: Record<string, string[]>;
  } & ThreadBlockActionCallbacks,
) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const createRuntime = useCallback(() => {
    const listeners = new Set<() => void>();
    const ctx: ThreadRichBodyStandaloneCtx & { notify(): void } = {
      getData: () => ({
        entryId: propsRef.current.entryId,
        attachments: propsRef.current.attachments,
        blocks: propsRef.current.blocks,
        reactions: propsRef.current.reactions,
      }),
      getCallbacks: () => ({
        resolveBlobUrl: propsRef.current.resolveBlobUrl,
        onAnswerPrompt: propsRef.current.onAnswerPrompt,
        onSelectGallery: propsRef.current.onSelectGallery,
        onReact: propsRef.current.onReact,
      }),
      subscribe: (fn) => {
        listeners.add(fn);
        return () => listeners.delete(fn);
      },
      notify: () => {
        for (const fn of listeners) fn();
      },
    };
    return { ctx };
  }, []);
  const onSync = useCallback((ctx: { notify(): void }) => ctx.notify(), [props]);
  const hasAny =
    Boolean(props.attachments?.length) ||
    Boolean(props.blocks?.length) ||
    Boolean(props.reactions && Object.values(props.reactions).some((v) => v.length > 0)) ||
    Boolean(props.onReact);
  if (!hasAny) return null;
  return (
    <MetalMount
      mount={mountThreadRichBodyStandalone}
      createRuntime={createRuntime}
      onSync={onSync}
    />
  );
}

import { useEffect, useRef, useState } from 'react';
import type { ChangeEvent, DragEvent, ReactNode } from 'react';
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
  IconPanelRight,
  IconPlus,
} from '../../primitives/Icons.tsx';
import { InspectorView } from './InspectorView.tsx';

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

export type ThreadMessage = {
  id: string;
  text: string;
  attachments?: ChatAttachmentItem[];
  replies: Array<{
    id: string;
    author: 'user' | 'designer';
    text: string;
    images?: Array<{ label: string; url: string }>;
    choices?: ChatChoiceItem[];
    selectedChoiceId?: string | null;
    quickReplies?: ChatQuickReplyItem[];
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

export type RightDesignerPanelProps = {
  open: boolean;
  activeTab: 'chat' | 'design';
  scopeTitle: string;
  canStepBack: boolean;
  messages: ThreadMessage[];
  pendingAttachments: ChatAttachmentItem[];
  projectSources?: ProjectSourceChip[];
  liveOptions?: LiveChatOptionsProps | null;
  liveAgentSteps?: ChatAgentStepItem[];
  activeGesturePathCount?: number;
  onClearGesturePath?: () => void;
  workingPhase: 'drafting' | 'watching' | 'refining' | null;
  inspectorSections: InspectorSection[];
  statesSection?: ReactNode;
  transitionSection?: ReactNode;
  designPopover?: ReactNode;
  dialsFooter?: ReactNode;
  onSelectTab: (tab: 'chat' | 'design') => void;
  onInspectorChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
  onInspectorReset?: (targetId: string | null, controlId: string) => void;
  onInspectorLockToggle?: (targetId: string | null, controlId: string, locked: boolean) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onToggleOpen: () => void;
  onStepBack: () => void;
  onSendMessage: (text: string) => void;
  onSendQuickReply?: (prompt: string) => void;
  onResynthesizeFromSources?: (prompt: string) => void;
  onAddAttachment: (file: { name: string; url: string; kind: string }) => void;
  onRemoveAttachment: (id: string) => void;
  onPickChoice: (messageId: string, replyId: string, choiceId: string) => void;
  onFlagRefinement: (text: string) => void;
};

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

export function RightDesignerPanel(props: RightDesignerPanelProps) {
  const [draft, setDraft] = useState('');
  const [dragOver, setDragOver] = useState(false);
  const [lightbox, setLightbox] = useState<LightboxState | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const threadEndRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (props.activeTab === 'chat') {
      threadEndRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
    }
  }, [props.activeTab, props.messages.length, props.workingPhase]);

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
          <IconButton title="Show chat (⌘])" onClick={props.onToggleOpen}>
            <IconPanelRight />
          </IconButton>
        </div>
        {lightboxModal}
      </>
    );
  }

  const readFiles = (files: FileList | null) => {
    if (!files || files.length === 0) return;
    Array.from(files).forEach((file) => {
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

  const canSend = (draft.trim().length > 0 || props.pendingAttachments.length > 0) && !props.workingPhase;

  const submit = () => {
    if (!canSend) return;
    const clean = draft.trim() || props.pendingAttachments.map((a) => a.name).join(', ');
    props.onSendMessage(clean);
    setDraft('');
  };

  return (
    <>
      <FloatingPanel side="right" ariaLabel={props.activeTab === 'design' ? 'Design' : 'Chat'}>
        <div className="dw-panel-tabs-head">
          <div className="dw-panel-tabs" role="tablist" aria-label="Right sidebar mode">
            <button
              type="button"
              role="tab"
              aria-selected={props.activeTab === 'design'}
              data-testid="tab-design"
              className={`dw-panel-tab${props.activeTab === 'design' ? ' dw-panel-tab--active' : ''}`}
              onClick={() => props.onSelectTab('design')}
            >
              Design
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={props.activeTab === 'chat'}
              data-testid="tab-chat"
              className={`dw-panel-tab${props.activeTab === 'chat' ? ' dw-panel-tab--active' : ''}`}
              onClick={() => props.onSelectTab('chat')}
            >
              Chat
            </button>
          </div>
          <button
            type="button"
            className="dw-panel-collapse"
            title="Hide panel (⌘])"
            data-testid="toggle-right-panel"
            onClick={props.onToggleOpen}
          >
            <IconPanelRight />
          </button>
        </div>

        {props.activeTab === 'design' ? (
          <div className="dw-design-body">
            <div className="dw-design-scroll">
              {props.statesSection}
              {props.transitionSection}
              <InspectorView
                sections={props.inspectorSections}
                onChange={props.onInspectorChange}
                onReset={props.onInspectorReset}
                onToggleLock={props.onInspectorLockToggle}
                onControlDragStateChange={props.onControlDragStateChange}
              />
              {props.dialsFooter}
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
                        const clean = draft.trim();
                        const prompt = clean
                          ? `Re-render from scratch: ${clean}`
                          : 'Re-render from scratch';
                        props.onResynthesizeFromSources?.(prompt);
                        setDraft('');
                      }}
                    >
                      Re-render
                    </button>
                  ) : null}
                </div>
              </div>
            </div>
          ) : null}

          {props.messages.map((m, msgIdx) => (
            <div key={m.id} className="dw-turn">
              <div className="dw-msg-user">
                {m.attachments && m.attachments.length > 0 ? (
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
                ) : null}
                {m.text ? <div className="dw-msg-user-text">{m.text}</div> : null}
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
              </div>

              {m.replies.map((r, replyIdx) => {
                const isLatestReply =
                  msgIdx === props.messages.length - 1 && replyIdx === m.replies.length - 1;
                return (
                <div key={r.id} className="dw-msg-ai">
                  <div className="dw-msg-ai-head">
                    <span className="dw-msg-ai-dot" aria-hidden="true" />
                    <span className="dw-msg-ai-name">Dotwork</span>
                  </div>
                  {r.agentSteps && r.agentSteps.length > 0 ? (
                    <details className="dw-agent-steps" data-testid="chat-agent-steps">
                      <summary className="dw-agent-steps-summary">
                        {r.agentSteps.length} agent step{r.agentSteps.length === 1 ? '' : 's'}
                      </summary>
                      <div className="dw-agent-steps-list">
                        {r.agentSteps.map((st) => (
                          <div
                            key={`${st.step}:${st.action}`}
                            className={`dw-agent-step-row${st.ok ? '' : ' dw-agent-step-row--err'}`}
                          >
                            <span className="dw-agent-step-dot" aria-hidden="true">
                              {st.ok ? '✓' : '!'}
                            </span>
                            <span className="dw-agent-step-label">{st.label}</span>
                            {st.detail ? (
                              <span className="dw-agent-step-detail">{st.detail}</span>
                            ) : null}
                          </div>
                        ))}
                      </div>
                    </details>
                  ) : null}
                  {r.text ? <div className="dw-msg-ai-text">{r.text}</div> : null}

                  {isLatestReply && r.quickReplies && r.quickReplies.length > 0 ? (
                    <div className="dw-quick-replies" role="group" aria-label="Suggested styles">
                      {r.quickReplies.map((opt, optIdx) => (
                        <button
                          key={`${opt.label}:${optIdx}`}
                          type="button"
                          className="dw-quick-reply-chip"
                          disabled={Boolean(props.workingPhase)}
                          title={opt.prompt}
                          onClick={() => (props.onSendQuickReply ?? props.onSendMessage)(opt.prompt)}
                        >
                          {opt.label}
                        </button>
                      ))}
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
                </div>
                );
              })}
            </div>
          ))}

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

          {props.workingPhase && props.liveAgentSteps && props.liveAgentSteps.length > 0 ? (
            <div className="dw-agent-steps dw-agent-steps--live" data-testid="live-agent-steps">
              <div className="dw-agent-steps-list">
                {props.liveAgentSteps.map((st) => (
                  <div
                    key={`${st.step}:${st.action}`}
                    className={`dw-agent-step-row${st.ok ? '' : ' dw-agent-step-row--err'}`}
                  >
                    <span className="dw-agent-step-dot" aria-hidden="true">
                      {st.ok ? '✓' : '!'}
                    </span>
                    <span className="dw-agent-step-label">{st.label}</span>
                    {st.detail ? <span className="dw-agent-step-detail">{st.detail}</span> : null}
                  </div>
                ))}
              </div>
            </div>
          ) : null}
          {props.workingPhase ? <MotesSpinner label={PHASE_COPY[props.workingPhase]} /> : null}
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

          {props.activeGesturePathCount && props.activeGesturePathCount >= 2 ? (
            <div className="dw-gesture-path-chip" data-testid="chat-gesture-path-chip">
              <span className="dw-gesture-path-dot" aria-hidden="true" />
              <span>Motion path ready · {props.activeGesturePathCount} pts</span>
              {props.onClearGesturePath ? (
                <button
                  type="button"
                  className="dw-attach-chip-x"
                  title="Clear sketched motion path"
                  onClick={props.onClearGesturePath}
                >
                  <IconClose />
                </button>
              ) : null}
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

          <div className="dw-composer-card">
            <textarea
              value={draft}
              rows={2}
              placeholder={
                props.projectSources && props.projectSources.length > 0
                  ? 'Refine motion, paint an element, or re-render…'
                  : 'Ask Dotwork to edit, animate, or paint…'
              }
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey) {
                  e.preventDefault();
                  submit();
                }
              }}
            />
            <div className="dw-composer-foot">
              <button
                type="button"
                className="dw-attach-btn"
                title="Attach reference image or PDF"
                data-testid="chat-attach-btn"
                onClick={() => fileInputRef.current?.click()}
              >
                <IconPlus />
              </button>
              <span className="dw-composer-hint">↵ Send</span>
              <IconButton
                title="Send"
                variant="ivory"
                size="sm"
                disabled={!canSend}
                onClick={submit}
              >
                <IconArrowUp />
              </IconButton>
            </div>
          </div>
        </div>
          </>
        )}
      </FloatingPanel>
      {props.activeTab === 'design' ? props.designPopover : null}
      {lightboxModal}
    </>
  );
}

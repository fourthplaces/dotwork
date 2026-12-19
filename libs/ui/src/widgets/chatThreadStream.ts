// Pure, zero-React Wall-25b DOM Chat Thread Stream widget (`@dotwork/ui/ChatThreadStream`).
// Renders `ThreadMessage[]`, inline project sources, variation choices + lightbox triggers,
// quick replies, agent-step accordions, `mountThreadRichBodyStandalone` blocks/reactions,
// live variation proposals, and undo/clear-sketch chips. Zero React, zero `.machine` imports.

import type {
  LiveChatOptionsProps,
  ProjectSourceChip,
  ThreadBlockActionCallbacks,
  ThreadMessage,
} from '../models.ts';
import { mountThreadRichBodyStandalone } from './threadRichBody.ts';

export interface ChatThreadStreamData {
  messages: readonly ThreadMessage[];
  projectSources?: readonly ProjectSourceChip[];
  liveOptions?: LiveChatOptionsProps | null;
  canUndoEdit?: boolean;
  doodleStrokeCount?: number;
  pinResolveAction?: {
    resolved: boolean;
    claimedBy?: string | null;
  } | null;
}

export interface ChatThreadStreamCallbacks extends ThreadBlockActionCallbacks {
  onPickChoice?: (choiceId: string) => void;
  onQuickReply?: (prompt: string) => void;
  onOpenLightbox?: (url: string, label: string) => void;
  onUndoEdit?: () => void;
  onClearDoodles?: () => void;
  onTogglePinResolve?: () => void;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  }
  return n;
}

export function createChatThreadStreamExtern(
  getData: () => ChatThreadStreamData,
  getCallbacks: () => ChatThreadStreamCallbacks,
) {
  return (_initialSig: unknown) => {
    const root = el('div', { display: 'flex', flexDirection: 'column', gap: '10px', minWidth: '0' });
    let cleanups: Array<() => void> = [];

    const clearCleanups = () => {
      for (const fn of cleanups) fn();
      cleanups = [];
    };

    const mountRich = (
      container: HTMLElement,
      entryId: string,
      attachments: ThreadMessage['blobAttachments'],
      blocks: ThreadMessage['blocks'],
      reactions: ThreadMessage['reactions'],
      cbs: ChatThreadStreamCallbacks,
    ) => {
      if (!attachments?.length && !blocks?.length && !reactions) return;
      const h = mountThreadRichBodyStandalone(container, {
        getData: () => ({ entryId, attachments, blocks, reactions }),
        getCallbacks: () => cbs,
        subscribe: () => () => {},
      });
      cleanups.push(() => h.destroy());
    };

    const render = () => {
      clearCleanups();
      const data = getData();
      const cbs = getCallbacks();
      const frag = document.createDocumentFragment();

      // Pin resolve bar
      if (data.pinResolveAction) {
        const bar = el('div', {
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: '6px',
          padding: '6px 8px',
          borderRadius: '7px',
          background: 'var(--dw-bgWell)',
          border: '1px solid var(--dw-borderHairline)',
        });
        const lbl = el('span', { fontSize: '11px', color: 'var(--dw-inkMuted)' });
        lbl.textContent = data.pinResolveAction.claimedBy
          ? `Claimed by ${data.pinResolveAction.claimedBy}`
          : data.pinResolveAction.resolved
            ? 'Pin resolved'
            : 'Open pin';
        const btn = el(
          'button',
          {
            height: '22px',
            padding: '0 8px',
            borderRadius: '5px',
            border: '1px solid var(--dw-border)',
            background: 'transparent',
            color: 'var(--dw-inkPrimary)',
            fontSize: '11px',
            cursor: 'pointer',
          },
          { type: 'button', 'data-testid': 'pin-resolve-toggle' },
        );
        btn.textContent = data.pinResolveAction.resolved ? 'Reopen' : 'Resolve';
        btn.addEventListener('click', () => cbs.onTogglePinResolve?.());
        bar.append(lbl, btn);
        frag.appendChild(bar);
      }

      // Inline sources
      if (data.projectSources && data.projectSources.length > 0) {
        const srcBox = el(
          'div',
          {
            display: 'flex',
            flexWrap: 'wrap',
            gap: '5px',
            padding: '6px 8px',
            borderRadius: '7px',
            background: 'var(--dw-bgWell)',
            border: '1px solid var(--dw-borderHairline)',
          },
          { 'data-testid': 'chat-inline-sources' },
        );
        for (const s of data.projectSources) {
          const chip = el('span', {
            display: 'inline-flex',
            alignItems: 'center',
            gap: '4px',
            padding: '2px 6px',
            borderRadius: '5px',
            background: 'var(--dw-bgPanelSubtle)',
            fontSize: '11px',
            color: 'var(--dw-inkMuted)',
          });
          chip.textContent = s.filename;
          srcBox.appendChild(chip);
        }
        frag.appendChild(srcBox);
      }

      // Live staging variation options
      if (data.liveOptions && data.liveOptions.items.length > 0) {
        const lo = data.liveOptions;
        const box = el('div', {
          display: 'flex',
          flexDirection: 'column',
          gap: '6px',
          padding: '8px',
          borderRadius: '8px',
          background: 'var(--dw-bgWell)',
          border: '1px solid var(--dw-accentBorder)',
        });
        const head = el('div', { display: 'flex', justifyContent: 'space-between', alignItems: 'center' });
        const title = el('span', { fontSize: '11px', fontWeight: '600', color: 'var(--dw-inkPrimary)' });
        title.textContent = `Proposals (${lo.items.length})`;
        const dismiss = el('button', { border: 'none', background: 'transparent', color: 'var(--dw-inkMuted)', fontSize: '11px', cursor: 'pointer' }, { type: 'button' });
        dismiss.textContent = 'Dismiss';
        dismiss.addEventListener('click', () => lo.onDismiss());
        head.append(title, dismiss);
        box.appendChild(head);
        for (const item of lo.items) {
          const active = lo.activeId === item.id;
          const row = el('div', {
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: '6px',
            padding: '5px 7px',
            borderRadius: '6px',
            border: `1px solid ${active ? 'var(--dw-accent)' : 'var(--dw-borderHairline)'}`,
            background: active ? 'var(--dw-accentSoft)' : 'transparent',
          });
          const pBtn = el('button', { flex: '1', border: 'none', background: 'transparent', color: 'var(--dw-inkPrimary)', fontSize: '12px', textAlign: 'left', cursor: 'pointer' }, { type: 'button' });
          pBtn.textContent = item.label;
          pBtn.addEventListener('click', () => lo.onToggle(active ? null : item.id));
          const kBtn = el('button', { height: '22px', padding: '0 8px', borderRadius: '5px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button' });
          kBtn.textContent = 'Keep';
          kBtn.addEventListener('click', () => lo.onKeep(item.id));
          row.append(pBtn, kBtn);
          box.appendChild(row);
        }
        frag.appendChild(box);
      }

      // Messages
      for (const msg of data.messages) {
        const userCard = el('div', {
          alignSelf: 'flex-end',
          maxWidth: '92%',
          padding: '7px 10px',
          borderRadius: '10px',
          background: 'var(--dw-accentSoft)',
          border: '1px solid var(--dw-accentBorder)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '12px',
          lineHeight: '1.45',
          whiteSpace: 'pre-wrap',
        });
        userCard.textContent = msg.text;
        frag.appendChild(userCard);

        const msgRich = el('div');
        mountRich(msgRich, msg.id, msg.blobAttachments, msg.blocks, msg.reactions, cbs);
        if (msgRich.childElementCount > 0) frag.appendChild(msgRich);

        for (const rep of msg.replies) {
          const repCard = el('div', {
            display: 'flex',
            flexDirection: 'column',
            gap: '6px',
            padding: '8px 10px',
            borderRadius: '10px',
            background: rep.author === 'user' ? 'var(--dw-accentSoft)' : 'var(--dw-bgWell)',
            border: '1px solid var(--dw-borderHairline)',
            color: 'var(--dw-inkPrimary)',
            fontSize: '12px',
            lineHeight: '1.5',
          });

          if (rep.agentSteps && rep.agentSteps.length > 0) {
            const det = el('details', { fontSize: '11px', color: 'var(--dw-inkMuted)' }, { 'data-testid': 'chat-agent-steps' });
            const sum = el('summary', { cursor: 'pointer' });
            sum.textContent = `${rep.agentSteps.length} step${rep.agentSteps.length === 1 ? '' : 's'}`;
            det.appendChild(sum);
            for (const st of rep.agentSteps) {
              const sRow = el('div', { paddingLeft: '10px', paddingTop: '2px' });
              sRow.textContent = `${st.ok ? '✓' : '✕'} ${st.label}${st.detail ? ` — ${st.detail}` : ''}`;
              det.appendChild(sRow);
            }
            repCard.appendChild(det);
          }

          if (rep.text) {
            const body = el('div', { whiteSpace: 'pre-wrap' });
            body.textContent = rep.text;
            repCard.appendChild(body);
          }

          if (rep.choices && rep.choices.length > 0) {
            const cGrid = el('div', { display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: '6px' });
            for (const ch of rep.choices) {
              const selected = rep.selectedChoiceId === ch.id;
              const cWrap = el('div', {
                position: 'relative',
                borderRadius: '7px',
                overflow: 'hidden',
                border: `1px solid ${selected ? 'var(--dw-accent)' : 'var(--dw-border)'}`,
                background: 'var(--dw-bgPanelSubtle)',
              });
              const pickBtn = el('button', { display: 'flex', flexDirection: 'column', width: '100%', padding: '0', border: 'none', background: 'transparent', color: 'var(--dw-inkPrimary)', cursor: 'pointer' }, { type: 'button', 'data-testid': `choice-${ch.id}` });
              if (ch.url) {
                const img = el('img', { width: '100%', height: '72px', objectFit: 'cover', display: 'block' }, { src: ch.url, alt: ch.label });
                pickBtn.appendChild(img);
              }
              const lbl = el('span', { padding: '4px 6px', fontSize: '11px' });
              lbl.textContent = ch.label;
              pickBtn.appendChild(lbl);
              pickBtn.addEventListener('click', () => cbs.onPickChoice?.(ch.id));
              cWrap.appendChild(pickBtn);
              if (ch.url && cbs.onOpenLightbox) {
                const exp = el('button', { position: 'absolute', top: '4px', right: '4px', width: '20px', height: '20px', borderRadius: '4px', border: 'none', background: 'rgba(0,0,0,0.6)', color: '#fff', fontSize: '10px', cursor: 'pointer' }, { type: 'button', 'data-testid': `expand-choice-${ch.id}`, title: 'Expand preview' });
                exp.textContent = '⤢';
                exp.addEventListener('click', (e) => {
                  e.stopPropagation();
                  cbs.onOpenLightbox?.(ch.url, ch.label);
                });
                cWrap.appendChild(exp);
              }
              cGrid.appendChild(cWrap);
            }
            repCard.appendChild(cGrid);
          }

          const repRich = el('div');
          mountRich(repRich, rep.id, rep.attachments, rep.blocks, rep.reactions, cbs);
          if (repRich.childElementCount > 0) repCard.appendChild(repRich);

          if (rep.quickReplies && rep.quickReplies.length > 0) {
            const qrRow = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px' });
            for (const qr of rep.quickReplies) {
              const btn = el('button', { height: '22px', padding: '0 8px', borderRadius: '999px', border: '1px solid var(--dw-border)', background: 'transparent', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button' });
              btn.textContent = qr.label;
              btn.addEventListener('click', () => cbs.onQuickReply?.(qr.prompt));
              qrRow.appendChild(btn);
            }
            repCard.appendChild(qrRow);
          }

          frag.appendChild(repCard);
        }
      }

      // Utility chips (Undo Edit / Clear Sketch)
      if (data.canUndoEdit || (data.doodleStrokeCount ?? 0) > 0) {
        const chipRow = el('div', { display: 'flex', gap: '6px', flexWrap: 'wrap' });
        if ((data.doodleStrokeCount ?? 0) > 0 && cbs.onClearDoodles) {
          const btn = el('button', { height: '22px', padding: '0 8px', borderRadius: '999px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkMuted)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'chat-clear-sketch-chip' });
          btn.textContent = 'Clear sketch';
          btn.addEventListener('click', () => cbs.onClearDoodles?.());
          chipRow.appendChild(btn);
        }
        if (data.canUndoEdit && cbs.onUndoEdit) {
          const btn = el('button', { height: '22px', padding: '0 8px', borderRadius: '999px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkMuted)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'chat-undo-edit-chip' });
          btn.textContent = 'Undo edit';
          btn.addEventListener('click', () => cbs.onUndoEdit?.());
          chipRow.appendChild(btn);
        }
        if (chipRow.childElementCount > 0) frag.appendChild(chipRow);
      }

      root.replaceChildren(frag);
    };

    render();
    return {
      root,
      update() {
        render();
      },
      destroy() {
        clearCleanups();
        root.replaceChildren();
        root.remove();
      },
    };
  };
}

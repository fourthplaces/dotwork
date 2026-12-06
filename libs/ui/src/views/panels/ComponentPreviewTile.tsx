import { useEffect, useRef, useState } from 'react';
import type {
  ComponentPreviewFrame,
  ComponentPreviewProvider,
  DropSource,
} from '@dotwork/stage-protocol';
import { IconPlus } from '../../primitives/Icons.tsx';
import { BadgePill } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  ComponentPreviewCard,
  RowIconAction,
} from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { DOTWORK_COMPONENT_DRAG_MIME } from '../stage/ToolsLayer.tsx';
import type { LeftComponentDefinition } from './LeftEntitiesPanel.tsx';

function fileBasename(path?: string): string | null {
  if (!path) return null;
  const parts = path.split('/');
  return parts[parts.length - 1] || null;
}

export function ComponentPreviewTile(props: {
  comp: LeftComponentDefinition;
  defaultTargetId: string;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  previewEnvironmentKey?: string;
  onInspect: () => void;
  onQuickInsert?: () => void;
  onDragStart?: (source: DropSource) => void;
  onDragEnd?: () => void;
}) {
  const { comp } = props;
  const cardRef = useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [frame, setFrame] = useState<ComponentPreviewFrame | null>(null);

  // Lazy visibility gate: only hold a preview lease while this card is near the viewport.
  useEffect(() => {
    const el = cardRef.current;
    if (!el || typeof IntersectionObserver !== 'function') {
      setVisible(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          setVisible(entry.isIntersecting);
        }
      },
      { rootMargin: '120px' },
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);

  // Acquire/release bounded preview lease reactive to revision + Light/Compact theme variants.
  useEffect(() => {
    if (!visible || !props.previewProvider) return;
    const targetId = comp.targetId ?? props.defaultTargetId;
    const lease = props.previewProvider.acquire(
      {
        componentId: comp.id,
        file: comp.file ?? '',
        name: comp.name,
        targetId,
        compiledRevision: props.previewRevision ?? 0,
        environmentKey: props.previewEnvironmentKey ?? 'dark',
        width: 204,
        height: 76,
        dpr: typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1,
        mode: 'thumbnail',
      },
      (nextFrame) => setFrame(nextFrame),
    );
    return () => {
      lease.release();
    };
  }, [
    visible,
    props.previewProvider,
    comp.id,
    comp.file,
    comp.name,
    comp.targetId,
    props.defaultTargetId,
    props.previewRevision,
    props.previewEnvironmentKey,
  ]);

  const buildDropSource = (): DropSource => ({
    kind: 'component',
    id: comp.id,
    file: comp.file,
    name: comp.name,
    target: comp.targetId ?? props.defaultTargetId,
    isPublic: comp.isPublic ?? true,
  });

  const fileLabel = comp.scope === 'global' ? fileBasename(comp.file) : null;
  const usedInSummary =
    comp.usedIn && comp.usedIn.length > 0
      ? `Used in: ${comp.usedIn
          .slice(0, 3)
          .map((u) => `${u.inComponent || u.file}:${u.line}`)
          .join(', ')}`
      : null;
  const tooltip = [
    comp.name,
    fileLabel,
    comp.docText,
    usedInSummary,
    'Drag onto canvas or slot · Click to inspect',
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <div ref={cardRef}>
      <ComponentPreviewCard
        dragging={dragging}
        global={comp.scope === 'global'}
        root={{
          role: 'button',
          tabIndex: 0,
          draggable: true,
          'data-testid': `component-def-${comp.name}`,
          title: tooltip,
          onClick: props.onInspect,
          onKeyDown: (e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              props.onInspect();
            }
          },
          onDragStart: (e) => {
            const src = buildDropSource();
            setDragging(true);
            try {
              e.dataTransfer.setData(DOTWORK_COMPONENT_DRAG_MIME, JSON.stringify(src));
              e.dataTransfer.setData('text/plain', comp.name);
              e.dataTransfer.effectAllowed = 'copy';
            } catch {
              // Some test environments disallow setData
            }
            props.onDragStart?.(src);
          },
          onDragEnd: () => {
            setDragging(false);
            props.onDragEnd?.();
          },
        }}
        preview={
          frame?.dataUrl ? (
            <img
              src={frame.dataUrl}
              alt={`${comp.name} live preview`}
              draggable={false}
              style={{
                width: '100%',
                height: '100%',
                objectFit: 'contain',
                display: 'block',
                pointerEvents: 'none',
              }}
            />
          ) : (
            <span
              style={{
                fontSize: 10,
                color: 'var(--dw-faint)',
                fontFamily: 'var(--dw-font-mono, monospace)',
                letterSpacing: '0.02em',
              }}
            >
              {`<${comp.name} />`}
            </span>
          )
        }
        icon={
          <span className="dw-layer-icon dw-layer-icon--component" aria-hidden="true">
            <svg width="11" height="11" viewBox="0 0 16 16" fill="currentColor">
              <path d="M8 1.4 10.6 4 8 6.6 5.4 4 8 1.4ZM12 5.4 14.6 8 12 10.6 9.4 8 12 5.4ZM8 9.4 10.6 12 8 14.6 5.4 12 8 9.4ZM4 5.4 6.6 8 4 10.6 1.4 8 4 5.4Z" />
            </svg>
          </span>
        }
        meta={
          <>
            {fileLabel ? <span style={{ opacity: 0.78 }}>{fileLabel}</span> : null}
            {comp.slotNames.length > 0 ? (
              <BadgePill tone="slot" root={{ title: `Slots: ${comp.slotNames.join(', ')}` }}>
                ⬚ {comp.slotNames.length}
              </BadgePill>
            ) : null}
            {comp.usageCount > 0 ? (
              <BadgePill root={{ title: usedInSummary ?? `Used ${comp.usageCount}×` }}>
                {comp.usageCount}×
              </BadgePill>
            ) : null}
          </>
        }
        actions={
          props.onQuickInsert ? (
            <RowIconAction
              root={{
                title: `Insert ${comp.name} into active Canvas`,
                'aria-label': `Insert ${comp.name}`,
                'data-testid': `insert-comp-def-${comp.name}`,
                onClick: (e) => {
                  e.stopPropagation();
                  props.onQuickInsert?.();
                },
              }}
            >
              <IconPlus />
            </RowIconAction>
          ) : null
        }
      >
        {comp.name}
      </ComponentPreviewCard>
    </div>
  );
}

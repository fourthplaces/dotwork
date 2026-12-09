import { useEffect, useRef, useState } from 'react';
import { IconCheck, IconComment } from '../../primitives/Icons.tsx';
import { BadgePill, MenuRow, PopoverSurface } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  PreviewCanvasTrigger,
  PreviewExitBtn,
  PreviewHudBar,
  PreviewIconBtn,
  PreviewSep,
  PreviewViewportGroup,
  PreviewViewportPill,
} from '../../studio-ui.dotproj/pc/preview-hud.pc.tsx';

export type PreviewCanvasOption = {
  id: string;
  label: string;
  sceneIndex: number;
};

export type PreviewViewportOption = 'fill' | '16:9' | 'desktop' | 'mobile';

export type PreviewHudProps = {
  projectTitle: string;
  canvases: PreviewCanvasOption[];
  activeSceneIndex: number;
  viewport: PreviewViewportOption;
  placingComment?: boolean;
  onToggleComment?: () => void;
  onSelectCanvas: (sceneIndex: number) => void;
  onRestart?: () => void;
  onChangeViewport: (viewport: PreviewViewportOption) => void;
  onExitPreview: () => void;
};

export function PreviewHud(props: PreviewHudProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [dimmed, setDimmed] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  const count = props.canvases.length;
  const currentIdx = Math.max(0, Math.min(Math.max(0, count - 1), props.activeSceneIndex));
  const currentCanvas = props.canvases[currentIdx] ?? null;

  // Gently dim the HUD after mouse stillness so games/art run completely unobstructed
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const arm = () => {
      setDimmed(false);
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        if (!menuOpen && !props.placingComment) setDimmed(true);
      }, 2800);
    };
    arm();
    window.addEventListener('pointermove', arm, { passive: true });
    return () => {
      window.removeEventListener('pointermove', arm);
      if (timer) clearTimeout(timer);
    };
  }, [menuOpen, props.placingComment]);

  // Close Canvas switcher dropdown on outside click
  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => window.removeEventListener('mousedown', onPointerDown);
  }, [menuOpen]);

  // Cmd+Left / Cmd+Right steps between Canvases without stealing plain arrow/WASD/Space keys from games
  useEffect(() => {
    if (count <= 1) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      if (e.key === 'ArrowRight') {
        e.preventDefault();
        const next = (currentIdx + 1) % count;
        props.onSelectCanvas(props.canvases[next]!.sceneIndex);
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        const prev = (currentIdx - 1 + count) % count;
        props.onSelectCanvas(props.canvases[prev]!.sceneIndex);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [count, currentIdx, props]);

  const stepPrev = () => {
    if (count <= 1) return;
    const prev = (currentIdx - 1 + count) % count;
    props.onSelectCanvas(props.canvases[prev]!.sceneIndex);
  };

  const stepNext = () => {
    if (count <= 1) return;
    const next = (currentIdx + 1) % count;
    props.onSelectCanvas(props.canvases[next]!.sceneIndex);
  };

  const viewports: Array<{ id: PreviewViewportOption; label: string }> = [
    { id: 'fill', label: 'Fill' },
    { id: '16:9', label: '16:9' },
    { id: 'mobile', label: 'Mobile' },
  ];

  return (
    <PreviewHudBar
      dimmed={dimmed}
      root={{
        role: 'region',
        'aria-label': 'Interactive Preview Controls',
        'data-testid': 'preview-hud',
        onPointerEnter: () => setDimmed(false),
      }}
      liveBadge={{
        title: 'Live interactive preview — all input goes to the engine',
      }}
      dot={{ 'aria-hidden': true }}
      stepper={
        count > 0 ? (
          <>
            <PreviewSep root={{ 'aria-hidden': true }} />
            <div
              ref={menuRef}
              style={{ position: 'relative', display: 'inline-flex', alignItems: 'center', gap: 2 }}
            >
              {count > 1 ? (
                <PreviewIconBtn
                  root={{
                    title: 'Previous Canvas (⌘←)',
                    'aria-label': 'Previous Canvas',
                    'data-testid': 'preview-prev-canvas',
                    onClick: stepPrev,
                  }}
                >
                  ‹
                </PreviewIconBtn>
              ) : null}

              <PreviewCanvasTrigger
                root={{
                  'aria-haspopup': 'listbox',
                  'aria-expanded': menuOpen,
                  'data-testid': 'preview-canvas-switcher',
                  onClick: () => setMenuOpen((o) => !o),
                }}
                index={
                  count > 1 ? (
                    <BadgePill>
                      {currentIdx + 1}/{count}
                    </BadgePill>
                  ) : null
                }
                label={currentCanvas?.label ?? props.projectTitle}
                caret={
                  count > 1 ? (
                    <span style={{ fontSize: 10, opacity: 0.6 }} aria-hidden="true">
                      ▾
                    </span>
                  ) : null
                }
              />

              {count > 1 ? (
                <PreviewIconBtn
                  root={{
                    title: 'Next Canvas (⌘→)',
                    'aria-label': 'Next Canvas',
                    'data-testid': 'preview-next-canvas',
                    onClick: stepNext,
                  }}
                >
                  ›
                </PreviewIconBtn>
              ) : null}

              {menuOpen && count > 1 ? (
                <PopoverSurface
                  placement="centered"
                  root={{
                    role: 'listbox',
                    'data-testid': 'preview-canvas-menu',
                  }}
                >
                  {props.canvases.map((c, idx) => {
                    const active = idx === currentIdx;
                    return (
                      <MenuRow
                        key={c.id}
                        active={active}
                        root={{
                          role: 'option',
                          'aria-selected': active,
                          onClick: () => {
                            props.onSelectCanvas(c.sceneIndex);
                            setMenuOpen(false);
                          },
                        }}
                        icon={<BadgePill tone={active ? 'active' : 'neutral'}>{idx + 1}</BadgePill>}
                        meta={
                          active ? (
                            <span style={{ color: '#6ee7b7', display: 'inline-flex' }}>
                              <IconCheck />
                            </span>
                          ) : null
                        }
                      >
                        {c.label}
                      </MenuRow>
                    );
                  })}
                </PopoverSurface>
              ) : null}
            </div>
          </>
        ) : null
      }
      viewport={
        <>
          <PreviewSep root={{ 'aria-hidden': true }} />
          <PreviewViewportGroup
            root={{ role: 'group', 'aria-label': 'Preview viewport' }}
          >
            {viewports.map((vp) => (
              <PreviewViewportPill
                key={vp.id}
                active={props.viewport === vp.id}
                root={{
                  'data-testid': `preview-vp-${vp.id}`,
                  onClick: () => props.onChangeViewport(vp.id),
                }}
              >
                {vp.label}
              </PreviewViewportPill>
            ))}
          </PreviewViewportGroup>
        </>
      }
      controls={
        <>
          {props.onToggleComment ? (
            <PreviewViewportPill
              active={Boolean(props.placingComment)}
              root={{
                title: props.placingComment
                  ? 'Click any element to drop a comment pin (Esc to cancel)'
                  : 'Comment on an element in Preview',
                'aria-label': 'Comment on Preview',
                'aria-pressed': Boolean(props.placingComment),
                'data-testid': 'preview-comment-btn',
                onClick: props.onToggleComment,
                style: props.placingComment
                  ? {
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      color: '#6ee7b7',
                      background: 'rgba(110, 231, 183, 0.16)',
                      borderColor: 'rgba(110, 231, 183, 0.36)',
                    }
                  : { display: 'inline-flex', alignItems: 'center', gap: 5 },
              }}
            >
              <IconComment />
              <span>{props.placingComment ? 'Pinning…' : 'Comment'}</span>
            </PreviewViewportPill>
          ) : null}
          {props.onRestart ? (
            <PreviewIconBtn
              root={{
                title: 'Restart Preview',
                'aria-label': 'Restart Preview',
                'data-testid': 'preview-restart',
                onClick: props.onRestart,
              }}
            >
              ↺
            </PreviewIconBtn>
          ) : null}
        </>
      }
      exit={
        <>
          <PreviewSep root={{ 'aria-hidden': true }} />
          <PreviewExitBtn
            root={{
              title: 'Exit Preview (Esc or ⌘P)',
              'data-testid': 'preview-exit-btn',
              onClick: props.onExitPreview,
            }}
          >
            <span>Edit</span>
            <BadgePill>Esc</BadgePill>
          </PreviewExitBtn>
        </>
      }
    />
  );
}

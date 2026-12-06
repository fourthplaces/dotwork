import { useEffect, useRef, useState } from 'react';
import { IconCheck, IconPlay } from '../../primitives/Icons.tsx';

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
        if (!menuOpen) setDimmed(true);
      }, 2800);
    };
    arm();
    window.addEventListener('pointermove', arm, { passive: true });
    return () => {
      window.removeEventListener('pointermove', arm);
      if (timer) clearTimeout(timer);
    };
  }, [menuOpen]);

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
    <div
      className={`dw-preview-hud${dimmed ? ' dw-preview-hud--dim' : ''}`}
      role="region"
      aria-label="Interactive Preview Controls"
      data-testid="preview-hud"
      onPointerEnter={() => setDimmed(false)}
    >
      <span className="dw-preview-live-pill" title="Live interactive preview — all input goes to the engine">
        <span className="dw-preview-live-dot" aria-hidden="true" />
        <span>Preview</span>
      </span>

      {count > 0 ? (
        <>
          <span className="dw-preview-sep" aria-hidden="true" />
          <div className="dw-preview-stepper" ref={menuRef}>
            {count > 1 ? (
              <button
                type="button"
                className="dw-preview-icon-btn"
                title="Previous Canvas (⌘←)"
                aria-label="Previous Canvas"
                data-testid="preview-prev-canvas"
                onClick={stepPrev}
              >
                ‹
              </button>
            ) : null}

            <button
              type="button"
              className="dw-preview-canvas-trigger"
              aria-haspopup="listbox"
              aria-expanded={menuOpen}
              data-testid="preview-canvas-switcher"
              onClick={() => setMenuOpen((o) => !o)}
            >
              {count > 1 ? (
                <span className="dw-preview-canvas-index">
                  {currentIdx + 1}/{count}
                </span>
              ) : null}
              <span className="dw-preview-canvas-label">
                {currentCanvas?.label ?? props.projectTitle}
              </span>
              {count > 1 ? <span className="dw-preview-caret">▾</span> : null}
            </button>

            {count > 1 ? (
              <button
                type="button"
                className="dw-preview-icon-btn"
                title="Next Canvas (⌘→)"
                aria-label="Next Canvas"
                data-testid="preview-next-canvas"
                onClick={stepNext}
              >
                ›
              </button>
            ) : null}

            {menuOpen && count > 1 ? (
              <div className="dw-preview-canvas-menu" role="listbox" data-testid="preview-canvas-menu">
                {props.canvases.map((c, idx) => {
                  const active = idx === currentIdx;
                  return (
                    <button
                      key={c.id}
                      type="button"
                      role="option"
                      aria-selected={active}
                      className={`dw-preview-canvas-option${active ? ' dw-preview-canvas-option--active' : ''}`}
                      onClick={() => {
                        props.onSelectCanvas(c.sceneIndex);
                        setMenuOpen(false);
                      }}
                    >
                      <span className="dw-preview-canvas-opt-idx">{idx + 1}</span>
                      <span className="dw-preview-canvas-opt-label">{c.label}</span>
                      {active ? (
                        <span className="dw-preview-canvas-opt-check">
                          <IconCheck />
                        </span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            ) : null}
          </div>
        </>
      ) : null}

      <span className="dw-preview-sep" aria-hidden="true" />

      <div className="dw-preview-vp-group" role="group" aria-label="Preview viewport">
        {viewports.map((vp) => (
          <button
            key={vp.id}
            type="button"
            className={`dw-preview-vp-btn${props.viewport === vp.id ? ' dw-preview-vp-btn--active' : ''}`}
            data-testid={`preview-vp-${vp.id}`}
            onClick={() => props.onChangeViewport(vp.id)}
          >
            {vp.label}
          </button>
        ))}
      </div>

      {props.onRestart ? (
        <button
          type="button"
          className="dw-preview-icon-btn"
          title="Restart Preview"
          aria-label="Restart Preview"
          data-testid="preview-restart"
          onClick={props.onRestart}
        >
          ↺
        </button>
      ) : null}

      <span className="dw-preview-sep" aria-hidden="true" />

      <button
        type="button"
        className="dw-preview-exit-btn"
        title="Exit Preview (Esc or ⌘P)"
        data-testid="preview-exit-btn"
        onClick={props.onExitPreview}
      >
        <IconPlay />
        <span>Edit</span>
        <kbd>Esc</kbd>
      </button>
    </div>
  );
}

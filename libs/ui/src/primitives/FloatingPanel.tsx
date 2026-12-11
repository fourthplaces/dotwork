import { useRef, useState } from 'react';
import type { PointerEvent, ReactNode } from 'react';
import { PanelResizeHandle } from '../studio-ui.dotproj/pc/primitives.pc.tsx';
import { KitPanel } from '../studio-ui.dotproj/pc/kit-chrome.pc.tsx';

export type FloatingPanelProps = {
  side: 'left' | 'right';
  children: ReactNode;
  ariaLabel: string;
  /** Live panel width in pixels (equal default 280px for left & right sidebars). */
  width?: number;
  /** Width restored on double-clicking the resize edge (defaults to 280px). */
  defaultWidth?: number;
  /** Called continuously while dragging the panel's inner resize edge. */
  onResize?: (width: number) => void;
};

const DEFAULT_LEFT_WIDTH = 256;
const DEFAULT_RIGHT_WIDTH = 280;

/**
 * Shared floating sidebar shell backed by the unified `Panel` primitive (Rule U2).
 * Lives inside `StudioWorkspace`'s 3-column Flexbox HUD overlay with an optional
 * inner-edge pointer-captured drag resizer (zero `useEffect`, Wall 21 compliant).
 */
export function FloatingPanel({
  side,
  children,
  ariaLabel,
  width,
  defaultWidth,
  onResize,
}: FloatingPanelProps) {
  const resolvedDefaultWidth = defaultWidth ?? (side === 'left' ? DEFAULT_LEFT_WIDTH : DEFAULT_RIGHT_WIDTH);
  const panelRef = useRef<HTMLElement | null>(null);
  const dragRef = useRef<{ pointerId: number; startX: number; startWidth: number } | null>(null);
  const [resizing, setResizing] = useState(false);

  const handleEdge = side === 'left' ? 'right' : 'left';

  const handlePointerDown = (e: PointerEvent<HTMLElement>) => {
    if (!onResize || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const measured = panelRef.current?.getBoundingClientRect().width;
    const startWidth =
      typeof measured === 'number' && measured > 0 ? measured : (width ?? resolvedDefaultWidth);
    dragRef.current = { pointerId: e.pointerId, startX: e.clientX, startWidth };
    setResizing(true);
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // Synthetic pointer events in unit tests may not support capture.
    }
  };

  const handlePointerMove = (e: PointerEvent<HTMLElement>) => {
    const drag = dragRef.current;
    if (!drag || !onResize || drag.pointerId !== e.pointerId) return;
    const dx = e.clientX - drag.startX;
    const nextWidth = side === 'left' ? drag.startWidth + dx : drag.startWidth - dx;
    onResize(Math.round(nextWidth));
  };

  const finishDrag = (e: PointerEvent<HTMLElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    dragRef.current = null;
    setResizing(false);
    try {
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore synthetic release errors.
    }
  };

  return (
    <KitPanel
      ref={panelRef}
      placement={side}
      className="dw-floating-panel"
      style={typeof width === 'number' ? { width: `${width}px` } : undefined}
      root={{
        'aria-label': ariaLabel,
        'data-floating-panel': side,
        'data-resizing': resizing ? 'true' : undefined,
      }}
    >
      {children}
      {onResize ? (
        <PanelResizeHandle
          edge={handleEdge}
          active={resizing}
          root={{
            role: 'separator',
            'aria-orientation': 'vertical',
            'aria-label': `Resize ${side} sidebar`,
            'data-testid': `panel-resize-${side}`,
            title: 'Drag to resize · Double-click to reset',
            onPointerDown: handlePointerDown,
            onPointerMove: handlePointerMove,
            onPointerUp: finishDrag,
            onPointerCancel: finishDrag,
            onDoubleClick: (e) => {
              e.stopPropagation();
              onResize(resolvedDefaultWidth);
            },
          }}
        />
      ) : null}
    </KitPanel>
  );
}

import { useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { KitButton } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';

export function DoodleOverlay(props: {
  onSave: (title: string, dataUrl: string) => void;
  onClose: () => void;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const drawingRef = useRef(false);
  const [title, setTitle] = useState('Quick Sketch');

  const getPt = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return {
      x: ((e.clientX - r.left) / Math.max(1, r.width)) * e.currentTarget.width,
      y: ((e.clientY - r.top) / Math.max(1, r.height)) * e.currentTarget.height,
    };
  };

  const onPointerDown = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const ctx = canvasRef.current?.getContext('2d');
    if (!ctx) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drawingRef.current = true;
    const pt = getPt(e);
    ctx.strokeStyle = '#ecebe6';
    ctx.lineWidth = 3;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(pt.x, pt.y);
  };

  const onPointerMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!drawingRef.current) return;
    const ctx = canvasRef.current?.getContext('2d');
    if (!ctx) return;
    const pt = getPt(e);
    ctx.lineTo(pt.x, pt.y);
    ctx.stroke();
  };

  const onPointerUp = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    drawingRef.current = false;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const clear = () => {
    const c = canvasRef.current;
    const ctx = c?.getContext('2d');
    if (c && ctx) ctx.clearRect(0, 0, c.width, c.height);
  };

  return (
    <Modal title="Doodle" onClose={props.onClose}>
      <canvas
        ref={canvasRef}
        width={640}
        height={380}
        style={{
          width: '100%',
          height: 240,
          marginTop: 12,
          borderRadius: 8,
          background: '#0e1015',
          border: '1px solid var(--dw-border)',
          touchAction: 'none',
          cursor: 'crosshair',
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
      />
      <div style={{ display: 'flex', gap: 8, marginTop: 12, alignItems: 'center' }}>
        <input
          type="text"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          style={{
            flex: 1,
            height: 26,
            padding: '0 10px',
            borderRadius: 'var(--dw-radiusInput, 7px)',
            background: 'var(--dw-bgWell)',
            border: '1px solid var(--dw-borderHairline)',
            color: 'var(--dw-inkPrimary, var(--dw-ink))',
            fontSize: 'var(--dw-textCaption, 13px)',
            outline: 'none',
          }}
        />
        <KitButton tone="subtle" size="sm" root={{ onClick: clear }}>
          Clear
        </KitButton>
        <KitButton
          tone="solid"
          size="sm"
          root={{
            onClick: () => {
              const url = canvasRef.current?.toDataURL('image/png') ?? '';
              if (url) props.onSave(title.trim() || 'Doodle', url);
            },
          }}
        >
          Attach to chat
        </KitButton>
      </div>
    </Modal>
  );
}

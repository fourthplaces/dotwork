// Pure, zero-React DOM freehand doodle canvas widget (`slot ... extern "@dotwork/ui/DoodleCanvas"`).
// Wall 25b compliant: zero React, zero `.machine` imports, zero Studio state sidecars.

export interface DoodleCanvasController {
  toDataUrl(): string;
  clear(): void;
}

export interface DoodleCanvasHandle {
  readonly root: HTMLCanvasElement;
  update(clearSeq: unknown): void;
  destroy(): void;
}

export function createDoodleCanvasExtern(
  onController?: (ctrl: DoodleCanvasController | null) => void,
): (initialClearSeq: unknown) => DoodleCanvasHandle {
  return (initialClearSeq: unknown) => {
    const canvas = document.createElement('canvas');
    canvas.width = 640;
    canvas.height = 380;
    canvas.style.width = '100%';
    canvas.style.height = '240px';
    canvas.style.marginTop = '12px';
    canvas.style.borderRadius = '8px';
    canvas.style.background = '#0e1015';
    canvas.style.border = '1px solid var(--dw-border)';
    canvas.style.touchAction = 'none';
    canvas.style.cursor = 'crosshair';
    canvas.style.display = 'block';

    let drawing = false;
    let lastClearSeq = Number(initialClearSeq ?? 0);

    const getPt = (e: PointerEvent) => {
      const r = canvas.getBoundingClientRect();
      return {
        x: ((e.clientX - r.left) / Math.max(1, r.width)) * canvas.width,
        y: ((e.clientY - r.top) / Math.max(1, r.height)) * canvas.height,
      };
    };

    const onPointerDown = (e: PointerEvent) => {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      canvas.setPointerCapture(e.pointerId);
      drawing = true;
      const pt = getPt(e);
      ctx.strokeStyle = '#ecebe6';
      ctx.lineWidth = 3;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(pt.x, pt.y);
    };

    const onPointerMove = (e: PointerEvent) => {
      if (!drawing) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const pt = getPt(e);
      ctx.lineTo(pt.x, pt.y);
      ctx.stroke();
    };

    const onPointerUp = (e: PointerEvent) => {
      drawing = false;
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    };

    const clear = () => {
      const ctx = canvas.getContext('2d');
      if (ctx) ctx.clearRect(0, 0, canvas.width, canvas.height);
    };

    canvas.addEventListener('pointerdown', onPointerDown);
    canvas.addEventListener('pointermove', onPointerMove);
    canvas.addEventListener('pointerup', onPointerUp);
    canvas.addEventListener('pointercancel', onPointerUp);

    onController?.({
      toDataUrl: () => canvas.toDataURL('image/png'),
      clear,
    });

    return {
      root: canvas,
      update(nextClearSeq: unknown) {
        const seq = Number(nextClearSeq ?? 0);
        if (seq !== lastClearSeq) {
          lastClearSeq = seq;
          clear();
        }
      },
      destroy() {
        canvas.removeEventListener('pointerdown', onPointerDown);
        canvas.removeEventListener('pointermove', onPointerMove);
        canvas.removeEventListener('pointerup', onPointerUp);
        canvas.removeEventListener('pointercancel', onPointerUp);
        onController?.(null);
        canvas.remove();
      },
    };
  };
}

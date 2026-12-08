// Scroll-bound backing controller for `examples/paperclip/scroll-stage/app.pc`.
// Drives mounted `GrooveBot` via canonical `ctx.controlMount` in either continuous
// reversible `Scrub` mode (`driver: 'storyboard'`) or live ambient `Flow` mode (`scene`).

interface StageControl {
  kind: string;
  [key: string]: unknown;
}

interface StageBackingContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview' | 'export';
  emit: (event: string, detail?: unknown) => void;
  controlMount?: (target: string | HTMLElement, control: StageControl) => boolean;
}

const SCENES = ['Bounce', 'Disco', 'Spin', 'Zen'] as const;

export function mount(ctx: StageBackingContext) {
  const root = ctx.el;
  const cleanups: Array<() => void> = [];
  const q = <T extends HTMLElement = HTMLElement>(sel: string) => root.querySelector<T>(sel);

  const scroller = q<HTMLElement>('#stage-scroller');
  const fill = q<HTMLElement>('#stage-progress-fill');
  const pctEl = q<HTMLElement>('#stage-scroll-pct');
  const scenePill = q<HTMLElement>('#stage-scene-pill');
  const modeBtn = q<HTMLButtonElement>('#stage-mode-toggle');
  const chapters = SCENES.map((_, i) => q<HTMLElement>(`#stage-ch-${i}`));
  const navBtns = SCENES.map((_, i) => q<HTMLButtonElement>(`#stage-nav-${i}`));

  let scrollMode: 'scrub' | 'flow' = 'scrub';
  let renderMode: string = ctx.renderMode;
  let activeIdx = 0;
  let targetProgress = 0;
  let springVal = 0;
  let springVel = 0;
  let lastMs = performance.now();
  let rafId: number | null = null;
  let disposed = false;

  const sendControl = (control: StageControl) =>
    Boolean(ctx.controlMount?.('GrooveBot', control) || ctx.controlMount?.('*', control));

  const updateHud = (idx: number, progress: number) => {
    const pct = Math.round(Math.max(0, Math.min(1, progress)) * 100);
    if (fill) fill.style.width = `${pct}%`;
    if (pctEl) pctEl.textContent = `${pct}%`;
    if (scenePill) scenePill.textContent = SCENES[idx] ?? 'Bounce';
    navBtns.forEach((btn, i) => {
      if (!btn) return;
      btn.style.opacity = i === idx ? '1' : '0.62';
      btn.style.fontWeight = i === idx ? '700' : '400';
    });
  };

  const stepSpring = (nowMs: number) => {
    rafId = null;
    if (disposed || scrollMode !== 'scrub' || renderMode === 'canvas') return;
    const dt = Math.min(0.05, Math.max(0.004, (nowMs - lastMs) / 1000));
    lastMs = nowMs;
    const omega = 16;
    const f = 1 + 2 * dt * omega;
    const oo = omega * omega;
    const hoo = dt * oo;
    const hhoo = dt * hoo;
    const inv = 1 / (f + hhoo);
    springVal = Math.max(0, Math.min(1, (f * springVal + dt * springVel + hhoo * targetProgress) * inv));
    springVel = (springVel + hoo * (targetProgress - springVal)) * inv;
    sendControl({ kind: 'driver', id: 'storyboard', value: springVal });
    if (Math.abs(targetProgress - springVal) < 0.0006 && Math.abs(springVel) < 0.002) {
      springVal = targetProgress;
      springVel = 0;
      sendControl({ kind: 'driver', id: 'storyboard', value: springVal });
    } else {
      rafId = requestAnimationFrame(stepSpring);
    }
  };

  const sync = () => {
    if (!scroller) return;
    const maxScroll = Math.max(1, scroller.scrollHeight - scroller.clientHeight);
    const progress = Math.max(0, Math.min(1, scroller.scrollTop / maxScroll));
    targetProgress = progress;
    const mid = scroller.scrollTop + scroller.clientHeight * 0.48;
    let best = 0;
    let bestDist = Number.POSITIVE_INFINITY;
    chapters.forEach((el, i) => {
      if (!el) return;
      const dist = Math.abs(el.offsetTop + el.offsetHeight * 0.5 - mid);
      if (dist < bestDist) {
        bestDist = dist;
        best = i;
      }
    });
    updateHud(best, progress);
    if (scrollMode === 'scrub' && renderMode !== 'canvas') {
      activeIdx = best;
      if (rafId === null) {
        lastMs = performance.now();
        rafId = requestAnimationFrame(stepSpring);
      }
    } else if (best !== activeIdx) {
      activeIdx = best;
      sendControl({ kind: 'scene', id: SCENES[best]!, request: { durationSecs: 1.6 } });
    }
  };

  if (scroller) {
    scroller.addEventListener('scroll', sync, { passive: true });
    cleanups.push(() => scroller.removeEventListener('scroll', sync));
  }
  navBtns.forEach((btn, i) => {
    if (!btn) return;
    const onClick = () => chapters[i] && scroller?.scrollTo({ top: chapters[i]!.offsetTop, behavior: 'smooth' });
    btn.addEventListener('click', onClick);
    cleanups.push(() => btn.removeEventListener('click', onClick));
  });
  if (modeBtn) {
    const onToggle = () => {
      scrollMode = scrollMode === 'scrub' ? 'flow' : 'scrub';
      modeBtn.textContent = scrollMode === 'scrub' ? 'Scrub' : 'Flow';
      if (scrollMode === 'flow') {
        sendControl({ kind: 'playing', playing: true });
        sendControl({ kind: 'scene', id: SCENES[activeIdx]!, request: { durationSecs: 1.6 } });
      } else if (renderMode !== 'canvas') {
        springVal = targetProgress;
        springVel = 0;
        sendControl({ kind: 'driver', id: 'storyboard', value: targetProgress });
      }
    };
    modeBtn.addEventListener('click', onToggle);
    cleanups.push(() => modeBtn.removeEventListener('click', onToggle));
  }

  updateHud(0, 0);
  return {
    update(_props: Record<string, unknown>, _variants: Record<string, boolean>, nextMode: string) {
      renderMode = nextMode;
      if (nextMode === 'preview' || nextMode === 'export') {
        sync();
        if (scrollMode === 'scrub') {
          springVal = targetProgress;
          springVel = 0;
          sendControl({ kind: 'driver', id: 'storyboard', value: targetProgress });
        }
      } else {
        sendControl({ kind: 'playing', playing: true });
      }
    },
    unmount() {
      disposed = true;
      if (rafId !== null) cancelAnimationFrame(rafId);
      for (const fn of cleanups) fn();
    },
  };
}

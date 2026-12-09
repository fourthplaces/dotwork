// Scroll-bound controller for `pc/site.pc` ("The Boat & The Gull — Scroll Stage").
// Supports TWO live scroll modes via target-agnostic `ctx.controlMount(...)`:
//   - `scrub` (default in Preview): critically damped spring drives `{ kind: 'driver', id: 'storyboard', value }`
//     so all 42,000 brushstrokes morph continuously forward and backward mid-flight 1:1 with scroll!
//   - `flow`: ambient 60fps waves & wingbeats with chapter-triggered wind transitions + momentum breeze.

interface VoyageMountControl {
  kind: string;
  [key: string]: unknown;
}

interface VoyageBackingContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview' | 'export';
  emit: (event: string, detail?: unknown) => void;
  controlMount?: (target: string | HTMLElement, control: VoyageMountControl) => boolean;
}

const CHAPTERS = [
  { index: 0, scene: 'boat', label: 'boat' },
  { index: 1, scene: 'boat, near', label: 'boat, near' },
  { index: 2, scene: 'gull, lifting', label: 'gull, lifting' },
  { index: 3, scene: 'gull, gliding', label: 'gull, gliding' },
  { index: 4, scene: 'gull, skimming', label: 'gull, skimming' },
  { index: 5, scene: 'both', label: 'both' },
] as const;

export function mount(ctx: VoyageBackingContext) {
  const root = ctx.el;
  const cleanups: Array<() => void> = [];

  const q = <T extends HTMLElement = HTMLElement>(selector: string): T | null =>
    root.querySelector<T>(selector);

  const scroller = q<HTMLElement>('#voyage-scroller');
  const progressFill = q<HTMLElement>('#voyage-progress-fill');
  const progressPct = q<HTMLElement>('#voyage-scroll-pct');
  const scenePill = q<HTMLElement>('#voyage-scene-pill');
  const modeToggleBtn = q<HTMLButtonElement>('#voyage-mode-toggle');
  const navBtns = CHAPTERS.map((ch) => q<HTMLButtonElement>(`#voyage-nav-${ch.index}`));
  const chapterEls = CHAPTERS.map((ch) => q<HTMLElement>(`#voyage-chapter-${ch.index}`));
  const cardEls = CHAPTERS.map((ch) => q<HTMLElement>(`#voyage-card-${ch.index}`));

  let scrollMode: 'scrub' | 'flow' = 'scrub';
  let activeChapter = 0;
  let currentRenderMode: string = ctx.renderMode;
  let targetProgress = 0;
  let springValue = 0;
  let springVel = 0;
  let lastSpringMs = performance.now();
  let lastScrollTop = scroller?.scrollTop ?? 0;
  let lastScrollMs = performance.now();
  let speedBoost = 0;
  let lastPushedSpeed = 1.0;
  let rafId: number | null = null;
  let disposed = false;

  const sendControl = (control: VoyageMountControl): boolean =>
    Boolean(
      ctx.controlMount?.('TheBoatAndTheGull', control) ||
        ctx.controlMount?.('*', control),
    );

  const updateModeButton = () => {
    if (!modeToggleBtn) return;
    if (scrollMode === 'scrub') {
      modeToggleBtn.textContent = 'Scrub';
      modeToggleBtn.style.borderColor = 'rgba(200, 90, 58, 0.6)';
      modeToggleBtn.style.background = 'rgba(200, 90, 58, 0.22)';
      modeToggleBtn.style.color = '#f6d3c4';
    } else {
      modeToggleBtn.textContent = 'Flow';
      modeToggleBtn.style.borderColor = 'rgba(78, 122, 158, 0.6)';
      modeToggleBtn.style.background = 'rgba(78, 122, 158, 0.24)';
      modeToggleBtn.style.color = '#c6e2f7';
    }
  };

  const updateNavVisuals = (idx: number, progress: number) => {
    const pct = Math.round(Math.max(0, Math.min(1, progress)) * 100);
    if (progressFill) progressFill.style.width = `${pct}%`;
    if (progressPct) progressPct.textContent = `${pct}%`;
    if (scenePill) scenePill.textContent = CHAPTERS[idx]?.label ?? 'boat';

    navBtns.forEach((btn, i) => {
      if (!btn) return;
      const isActive = i === idx;
      btn.style.borderColor = isActive
        ? 'rgba(232, 196, 122, 0.65)'
        : 'rgba(246, 241, 230, 0.14)';
      btn.style.background = isActive ? 'rgba(232, 196, 122, 0.22)' : 'transparent';
      btn.style.color = isActive ? '#e8c47a' : 'rgba(246, 241, 230, 0.72)';
      btn.style.fontWeight = isActive ? '600' : '400';
    });

    cardEls.forEach((card, i) => {
      if (!card) return;
      const isActive = i === idx;
      card.style.borderColor = isActive
        ? 'rgba(232, 196, 122, 0.36)'
        : 'rgba(246, 241, 230, 0.14)';
      card.style.transition = 'border-color 260ms ease, transform 320ms ease';
    });
  };

  const pushScene = (idx: number) => {
    const ch = CHAPTERS[idx];
    if (!ch) return;
    if (
      sendControl({
        kind: 'scene',
        id: ch.scene,
        request: { durationSecs: 2.0 },
      })
    ) {
      ctx.emit('voyageSceneChanged', { index: idx, scene: ch.scene });
    }
  };

  const stepSpring = (nowMs: number) => {
    rafId = null;
    if (disposed) return;

    if (scrollMode === 'scrub' && currentRenderMode !== 'canvas') {
      const dt = Math.min(0.05, Math.max(0.004, (nowMs - lastSpringMs) / 1000));
      lastSpringMs = nowMs;
      // Critically damped spring (omega = 16 rad/s) for buttery 60fps mid-morph scrubbing
      const omega = 16;
      const f = 1 + 2 * dt * omega;
      const oo = omega * omega;
      const hoo = dt * oo;
      const hhoo = dt * hoo;
      const detInv = 1 / (f + hhoo);
      const nextVal = (f * springValue + dt * springVel + hhoo * targetProgress) * detInv;
      const nextVel = (springVel + hoo * (targetProgress - springValue)) * detInv;
      springValue = Math.max(0, Math.min(1, nextVal));
      springVel = nextVel;

      sendControl({ kind: 'driver', id: 'storyboard', value: springValue });

      const settled = Math.abs(targetProgress - springValue) < 0.0006 && Math.abs(springVel) < 0.002;
      if (settled) {
        springValue = targetProgress;
        springVel = 0;
        sendControl({ kind: 'driver', id: 'storyboard', value: springValue });
      } else {
        rafId = requestAnimationFrame(stepSpring);
      }
      return;
    }

    // Flow mode: decay scroll-velocity breeze boost smoothly back to 1.0
    speedBoost *= 0.88;
    if (speedBoost < 0.015) speedBoost = 0;
    const targetSpeed = Number((1.0 + speedBoost).toFixed(2));
    if (Math.abs(targetSpeed - lastPushedSpeed) >= 0.03) {
      lastPushedSpeed = targetSpeed;
      sendControl({ kind: 'param', id: 'speed', value: targetSpeed });
    }
    if (speedBoost > 0) {
      rafId = requestAnimationFrame(stepSpring);
    }
  };

  const scheduleStep = () => {
    if (rafId === null && !disposed) {
      lastSpringMs = performance.now();
      rafId = requestAnimationFrame(stepSpring);
    }
  };

  const syncFromScroll = () => {
    if (!scroller) return;
    const maxScroll = Math.max(1, scroller.scrollHeight - scroller.clientHeight);
    const curTop = scroller.scrollTop;
    const progress = Math.max(0, Math.min(1, curTop / maxScroll));
    targetProgress = progress;

    // Pick the chapter whose midpoint is closest to the viewport's reading focal band
    const viewportMid = curTop + scroller.clientHeight * 0.48;
    let bestIdx = 0;
    let bestDist = Number.POSITIVE_INFINITY;
    chapterEls.forEach((el, idx) => {
      if (!el) return;
      const center = el.offsetTop + el.offsetHeight * 0.5;
      const dist = Math.abs(center - viewportMid);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = idx;
      }
    });

    updateNavVisuals(bestIdx, progress);

    if (scrollMode === 'scrub' && currentRenderMode !== 'canvas') {
      activeChapter = bestIdx;
      scheduleStep();
      return;
    }

    // Flow mode: measure scroll velocity to energize waves & trigger wind transitions on chapter crossing
    const now = performance.now();
    const dt = Math.max(16, now - lastScrollMs);
    const dy = Math.abs(curTop - lastScrollTop);
    lastScrollTop = curTop;
    lastScrollMs = now;
    const pxPerSec = (dy / dt) * 1000;
    const boost = Math.min(0.85, pxPerSec / 2200);
    if (boost > speedBoost) {
      speedBoost = boost;
      scheduleStep();
    }

    if (bestIdx !== activeChapter) {
      activeChapter = bestIdx;
      pushScene(bestIdx);
    }
  };

  const toggleMode = () => {
    scrollMode = scrollMode === 'scrub' ? 'flow' : 'scrub';
    updateModeButton();
    if (scrollMode === 'flow') {
      sendControl({ kind: 'playing', playing: true });
      pushScene(activeChapter);
    } else if (currentRenderMode !== 'canvas') {
      springValue = targetProgress;
      springVel = 0;
      sendControl({ kind: 'driver', id: 'storyboard', value: targetProgress });
    }
    ctx.emit('voyageModeChanged', { mode: scrollMode });
  };

  const scrollToChapter = (idx: number) => {
    const targetEl = chapterEls[idx];
    if (!scroller || !targetEl) return;
    scroller.scrollTo({ top: targetEl.offsetTop, behavior: 'smooth' });
  };

  if (scroller) {
    scroller.addEventListener('scroll', syncFromScroll, { passive: true });
    cleanups.push(() => scroller.removeEventListener('scroll', syncFromScroll));
  }

  if (modeToggleBtn) {
    modeToggleBtn.addEventListener('click', toggleMode);
    cleanups.push(() => modeToggleBtn.removeEventListener('click', toggleMode));
  }

  navBtns.forEach((btn, idx) => {
    if (!btn) return;
    const handler = () => scrollToChapter(idx);
    btn.addEventListener('click', handler);
    cleanups.push(() => btn.removeEventListener('click', handler));
  });

  const beginBtn = q<HTMLButtonElement>('#voyage-scroll-cta');
  if (beginBtn) {
    const onBegin = () => scrollToChapter(1);
    beginBtn.addEventListener('click', onBegin);
    cleanups.push(() => beginBtn.removeEventListener('click', onBegin));
  }

  const topBtn = q<HTMLButtonElement>('#voyage-back-top');
  if (topBtn) {
    const onTop = () => scrollToChapter(0);
    topBtn.addEventListener('click', onTop);
    cleanups.push(() => topBtn.removeEventListener('click', onTop));
  }

  updateModeButton();
  updateNavVisuals(0, 0);

  return {
    update(_props: Record<string, unknown>, _variants: Record<string, boolean>, nextMode: string) {
      currentRenderMode = nextMode;
      if (nextMode === 'preview' || nextMode === 'export') {
        syncFromScroll();
        if (scrollMode === 'scrub') {
          springValue = targetProgress;
          springVel = 0;
          sendControl({ kind: 'driver', id: 'storyboard', value: targetProgress });
        }
      } else {
        // Exiting Preview back to Design mode restores ambient live sailing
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

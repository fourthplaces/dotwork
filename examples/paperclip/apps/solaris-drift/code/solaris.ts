// Interactive backing controller & procedural Web Audio synthesizer for SOLARIS DRIFT.
// Connects the 60fps `custom/solaris-arena` engine telemetry to the Paperclip HTML HUD,
// pipes HUD glass button clicks into game commands, and generates zero-asset Web Audio synth SFX.

interface SolarisContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview' | 'export';
}

interface TelemetryDetail {
  mode: 'attract' | 'playing' | 'paused' | 'gameover';
  score: number;
  highScore: number;
  combo: number;
  multiplier: number;
  wave: number;
  kills: number;
  shields: number;
  maxShields: number;
  novaCharge: number;
  dashReady: boolean;
  dashCooldownPct: number;
  bossActive: boolean;
  bossHp: number;
  bossMaxHp: number;
  sfx: string[];
}

const THEMES = [
  { id: 'nebula', label: 'ARENA: NEBULA' },
  { id: 'cyber-grid', label: 'ARENA: CYBER GRID' },
  { id: 'solar-flare', label: 'ARENA: SOLAR FLARE' },
  { id: 'void-prism', label: 'ARENA: VOID PRISM' },
];

class SolarisSynth {
  private ctx: AudioContext | null = null;
  enabled = true;
  private lastFireAt = 0;

  private ensure(): AudioContext | null {
    if (!this.enabled || typeof window === 'undefined') return null;
    if (!this.ctx) {
      const Ctor =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctor) return null;
      try {
        this.ctx = new Ctor();
      } catch {
        return null;
      }
    }
    if (this.ctx.state === 'suspended') {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  play(name: string, combo = 1): void {
    const ac = this.ensure();
    if (!ac) return;
    const now = ac.currentTime;
    if (name === 'fire') {
      if (now - this.lastFireAt < 0.065) return;
      this.lastFireAt = now;
      this.tone(ac, 'triangle', 740, 290, 0.055, 0.035);
    } else if (name === 'shard') {
      const base = 520 * Math.pow(1.06, Math.min(14, combo));
      this.tone(ac, 'sine', base, base * 1.48, 0.09, 0.055);
    } else if (name === 'kill') {
      this.tone(ac, 'sawtooth', 240, 68, 0.12, 0.05);
    } else if (name === 'dash') {
      this.tone(ac, 'sine', 280, 920, 0.14, 0.065);
    } else if (name === 'nova') {
      this.tone(ac, 'sawtooth', 140, 32, 0.45, 0.11);
      this.tone(ac, 'sine', 440, 880, 0.34, 0.06);
    } else if (name === 'hit') {
      this.tone(ac, 'square', 150, 48, 0.22, 0.09);
    } else if (name === 'wave' || name === 'start') {
      const notes = [440, 554.37, 659.25, 880];
      notes.forEach((f, idx) => {
        this.tone(ac, 'triangle', f, f * 1.02, 0.12, 0.05, now + idx * 0.065);
      });
    } else if (name === 'boss') {
      this.tone(ac, 'sawtooth', 120, 92, 0.32, 0.08);
      this.tone(ac, 'sawtooth', 120, 86, 0.32, 0.08, now + 0.35);
    } else if (name === 'gameover') {
      [330, 277.18, 220, 146.83].forEach((f, idx) => {
        this.tone(ac, 'sawtooth', f, f * 0.96, 0.18, 0.06, now + idx * 0.11);
      });
    }
  }

  private tone(
    ac: AudioContext,
    type: OscillatorType,
    f0: number,
    f1: number,
    dur: number,
    gainVal: number,
    startAt?: number,
  ): void {
    const t0 = startAt ?? ac.currentTime;
    const osc = ac.createOscillator();
    const g = ac.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(f0, t0);
    osc.frequency.exponentialRampToValueAtTime(Math.max(24, f1), t0 + dur);
    g.gain.setValueAtTime(0.0001, t0);
    g.gain.linearRampToValueAtTime(gainVal, t0 + 0.008);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    osc.connect(g);
    g.connect(ac.destination);
    osc.start(t0);
    osc.stop(t0 + dur + 0.02);
  }
}

function sendCommand(
  command: string,
  extra?: { value?: string; moveX?: number; moveY?: number },
): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(
    new CustomEvent('dotwork:solaris-command', { detail: { command, ...extra } }),
  );
}

function formatScore(n: number): string {
  return Math.max(0, Math.floor(n)).toLocaleString('en-US').padStart(6, '0');
}

export function mount(ctx: SolarisContext): () => void {
  const root = ctx.el;
  const synth = new SolarisSynth();
  let themeIdx = 0;
  let currentMode: TelemetryDetail['mode'] = 'attract';

  const byId = (id: string) => root.querySelector<HTMLElement>(`#${id}`);

  const scoreEl = byId('hudScore');
  const comboEl = byId('hudCombo');
  const waveEl = byId('hudWave');
  const bestEl = byId('hudBest');
  const modeBadgeEl = byId('hudModeBadge');
  const novaPctEl = byId('hudNovaPct');
  const novaFillEl = byId('hudNovaFill');
  const bossWrapEl = byId('bossBarWrap');
  const bossHpTextEl = byId('bossHpText');
  const bossHpFillEl = byId('bossHpFill');
  const titleOverlayEl = byId('titleOverlay');
  const statusOverlayEl = byId('statusOverlay');
  const statusEyebrowEl = byId('statusEyebrow');
  const statusHeadingEl = byId('statusHeading');
  const finalScoreEl = byId('finalScore');
  const finalWaveEl = byId('finalWave');
  const finalKillsEl = byId('finalKills');

  const btnLaunch = byId('btnLaunch');
  const btnStatusPrimary = byId('btnStatusPrimary');
  const btnNova = byId('btnNova');
  const btnDash = byId('btnDash');
  const btnTheme = byId('btnTheme');
  const btnAudio = byId('btnAudio');
  const btnPause = byId('btnPause');

  const pips = [1, 2, 3, 4].map((i) => byId(`shieldPip${i}`));

  const onLaunch = () => sendCommand('start');
  const onStatusPrimary = () => sendCommand(currentMode === 'paused' ? 'resume' : 'restart');
  const onNova = () => sendCommand('nova');
  const onDash = () => sendCommand('dash');
  const onTheme = () => {
    themeIdx = (themeIdx + 1) % THEMES.length;
    const next = THEMES[themeIdx]!;
    if (btnTheme) btnTheme.textContent = next.label;
    sendCommand('setTheme', { value: next.id });
  };
  const onAudio = () => {
    synth.enabled = !synth.enabled;
    if (btnAudio) {
      btnAudio.textContent = synth.enabled ? 'SFX: ON' : 'SFX: OFF';
      btnAudio.style.color = synth.enabled ? '#34d399' : '#64748b';
    }
  };
  const onPause = () => {
    if (currentMode === 'playing') sendCommand('pause');
    else if (currentMode === 'paused') sendCommand('resume');
  };

  btnLaunch?.addEventListener('click', onLaunch);
  btnStatusPrimary?.addEventListener('click', onStatusPrimary);
  btnNova?.addEventListener('click', onNova);
  btnDash?.addEventListener('click', onDash);
  btnTheme?.addEventListener('click', onTheme);
  btnAudio?.addEventListener('click', onAudio);
  btnPause?.addEventListener('click', onPause);

  const onTelemetry = (ev: Event) => {
    const d = (ev as CustomEvent<TelemetryDetail>).detail;
    if (!d) return;
    currentMode = d.mode;

    if (scoreEl) scoreEl.textContent = formatScore(d.score);
    if (bestEl) bestEl.textContent = formatScore(d.highScore);
    if (comboEl) comboEl.textContent = d.combo > 1 ? `×${d.multiplier} (${d.combo})` : `×${d.multiplier}`;
    if (waveEl) waveEl.textContent = String(d.wave).padStart(2, '0');
    if (modeBadgeEl) {
      modeBadgeEl.textContent =
        d.mode === 'playing'
          ? 'COMBAT LIVE'
          : d.mode === 'paused'
            ? 'PAUSED'
            : d.mode === 'gameover'
              ? 'RUN ENDED'
              : 'DEMO AUTOPILOT';
    }

    pips.forEach((pip, idx) => {
      if (!pip) return;
      const active = idx < d.shields;
      pip.style.opacity = active ? '1' : '0.18';
      pip.style.background = d.shields === 1 && active ? '#fb7185' : '#34d399';
    });

    const pct = Math.max(0, Math.min(100, d.novaCharge));
    if (novaPctEl) novaPctEl.textContent = pct >= 100 ? 'READY!' : `${pct}%`;
    if (novaFillEl) novaFillEl.style.width = `${pct}%`;
    if (btnNova) btnNova.style.opacity = pct >= 100 ? '1' : '0.52';
    if (btnDash) btnDash.style.opacity = d.dashReady ? '1' : '0.52';

    if (bossWrapEl) {
      bossWrapEl.style.display = d.bossActive ? 'flex' : 'none';
      if (d.bossActive && d.bossMaxHp > 0) {
        const bp = Math.max(0, Math.min(100, Math.round((d.bossHp / d.bossMaxHp) * 100)));
        if (bossHpTextEl) bossHpTextEl.textContent = `${bp}%`;
        if (bossHpFillEl) bossHpFillEl.style.width = `${bp}%`;
      }
    }

    if (titleOverlayEl) {
      titleOverlayEl.style.display = d.mode === 'attract' ? 'flex' : 'none';
    }
    if (statusOverlayEl) {
      const showStatus = d.mode === 'paused' || d.mode === 'gameover';
      statusOverlayEl.style.display = showStatus ? 'flex' : 'none';
      if (showStatus) {
        if (statusEyebrowEl) {
          statusEyebrowEl.textContent = d.mode === 'paused' ? 'TACTICAL PAUSE' : 'SHIELDS DEPLETED';
          statusEyebrowEl.style.color = d.mode === 'paused' ? '#38bdf8' : '#fb7185';
        }
        if (statusHeadingEl) {
          statusHeadingEl.textContent = d.mode === 'paused' ? 'SYSTEM PAUSED' : 'RUN TERMINATED';
        }
        if (finalScoreEl) finalScoreEl.textContent = formatScore(d.score);
        if (finalWaveEl) finalWaveEl.textContent = String(d.wave).padStart(2, '0');
        if (finalKillsEl) finalKillsEl.textContent = String(d.kills);
        const primaryText = btnStatusPrimary?.querySelector('span');
        if (primaryText) {
          primaryText.textContent = d.mode === 'paused' ? 'RESUME' : 'PLAY AGAIN';
        }
      }
    }

    if (btnPause) {
      btnPause.textContent = d.mode === 'paused' ? 'RESUME [P]' : 'PAUSE [P]';
    }

    for (const s of d.sfx ?? []) {
      synth.play(s, d.combo);
    }
  };

  const heldKeys = new Set<string>();
  const syncHeldKeys = () => {
    const moveX =
      (heldKeys.has('KeyD') || heldKeys.has('ArrowRight') ? 1 : 0) -
      (heldKeys.has('KeyA') || heldKeys.has('ArrowLeft') ? 1 : 0);
    const moveY =
      (heldKeys.has('KeyS') || heldKeys.has('ArrowDown') ? 1 : 0) -
      (heldKeys.has('KeyW') || heldKeys.has('ArrowUp') ? 1 : 0);
    sendCommand('keys', { moveX, moveY });
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const target = e.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
    ) {
      return;
    }
    if (
      ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(
        e.code,
      )
    ) {
      heldKeys.add(e.code);
      syncHeldKeys();
      return;
    }
    if (e.code === 'Space') {
      e.preventDefault();
      sendCommand('nova');
    } else if (e.code === 'ShiftLeft' || e.code === 'ShiftRight') {
      sendCommand('dash');
    } else if (e.code === 'KeyP') {
      sendCommand('togglePause');
    } else if (e.code === 'Enter' && (currentMode === 'attract' || currentMode === 'gameover')) {
      sendCommand('start');
    }
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (heldKeys.delete(e.code)) {
      syncHeldKeys();
    }
  };
  const onBlur = () => {
    if (heldKeys.size > 0) {
      heldKeys.clear();
      syncHeldKeys();
    }
  };

  window.addEventListener('dotwork:solaris-telemetry', onTelemetry);
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  window.addEventListener('blur', onBlur);

  return () => {
    btnLaunch?.removeEventListener('click', onLaunch);
    btnStatusPrimary?.removeEventListener('click', onStatusPrimary);
    btnNova?.removeEventListener('click', onNova);
    btnDash?.removeEventListener('click', onDash);
    btnTheme?.removeEventListener('click', onTheme);
    btnAudio?.removeEventListener('click', onAudio);
    btnPause?.removeEventListener('click', onPause);
    window.removeEventListener('dotwork:solaris-telemetry', onTelemetry);
    window.removeEventListener('keydown', onKeyDown);
    window.removeEventListener('keyup', onKeyUp);
    window.removeEventListener('blur', onBlur);
  };
}

export default { mount };

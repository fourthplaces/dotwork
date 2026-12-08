// Preview-only SPA controller for `examples/paperclip/arcade-spa/app.pc`.
// Zero logic inside `.pc`: this module hydrates navigation tabs, L0 CSS token themes,
// mission switching, ship loadout tuning, and live telemetry/leaderboard sync in Preview mode,
// and tears down every listener cleanly on exit to Design mode.

interface SpaMountContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview';
  emit: (event: string, detail?: unknown) => void;
}

interface TelemetryDetail {
  score: number;
  highScore: number;
  wave: number;
  combo: number;
  hull: number;
  maxHull: number;
  novaCharge: number;
  status: 'playing' | 'gameover';
  missionId: string;
}

const THEMES: Record<string, Record<string, string>> = {
  midnight: {
    '--bg': '#070a14',
    '--surface': '#0e1424',
    '--surfaceAlt': '#151e34',
    '--border': '#233052',
    '--accent': '#52ffd8',
    '--accent2': '#a78bfa',
  },
  solar: {
    '--bg': '#120b07',
    '--surface': '#1c120b',
    '--surfaceAlt': '#2a1a10',
    '--border': '#52341f',
    '--accent': '#fbbf24',
    '--accent2': '#fb7185',
  },
  cyber: {
    '--bg': '#0e0717',
    '--surface': '#170d26',
    '--surfaceAlt': '#24143b',
    '--border': '#482673',
    '--accent': '#f472b6',
    '--accent2': '#38bdf8',
  },
};

export function mount(ctx: SpaMountContext) {
  const root = ctx.el;
  const doc = root.ownerDocument;
  const cleanups: Array<() => void> = [];

  let activeTab: 'play' | 'lab' | 'leaderboard' | 'settings' = 'play';
  let activeMission = 'nebula';
  let activeHullLabel = 'Mint Cyan';
  let activePresetLabel = 'Balanced';
  let shakeEnabled = true;

  const leaderboard: Array<{ pilot: string; mission: string; score: number; isYou?: boolean }> = [
    { pilot: 'NOVA-01', mission: 'Dreadnought Boss', score: 24800 },
    { pilot: 'KESTREL', mission: 'Asteroid Gauntlet', score: 16450 },
    { pilot: 'ORION-X', mission: 'Nebula Run', score: 9200 },
  ];

  const on = (id: string, type: string, fn: (ev: Event) => void) => {
    const el = doc.getElementById(id);
    if (!el) return;
    el.addEventListener(type, fn);
    cleanups.push(() => el.removeEventListener(type, fn));
  };

  const dispatchGameConfig = (detail: Record<string, unknown>) => {
    window.dispatchEvent(new CustomEvent('dotwork:arcade-config', { detail }));
  };

  const setTab = (next: 'play' | 'lab' | 'leaderboard' | 'settings') => {
    activeTab = next;
    const views: Record<typeof activeTab, string> = {
      play: 'spa-view-play',
      lab: 'spa-view-lab',
      leaderboard: 'spa-view-leaderboard',
      settings: 'spa-view-settings',
    };
    const tabs: Record<typeof activeTab, string> = {
      play: 'spa-tab-play',
      lab: 'spa-tab-lab',
      leaderboard: 'spa-tab-leaderboard',
      settings: 'spa-tab-settings',
    };
    for (const k of ['play', 'lab', 'leaderboard', 'settings'] as const) {
      const viewEl = doc.getElementById(views[k]);
      if (viewEl) viewEl.style.display = k === activeTab ? 'flex' : 'none';
      const tabEl = doc.getElementById(tabs[k]);
      if (tabEl) {
        tabEl.style.background = k === activeTab ? 'var(--accent, #52ffd8)' : 'transparent';
        tabEl.style.color = k === activeTab ? '#060913' : 'var(--muted, #94a3b8)';
      }
    }
    ctx.emit('spaTabChanged', { tab: next });
  };

  const setMission = (id: 'nebula' | 'asteroids' | 'boss') => {
    activeMission = id;
    const map = {
      nebula: 'spa-mission-nebula',
      asteroids: 'spa-mission-asteroids',
      boss: 'spa-mission-boss',
    };
    for (const [k, domId] of Object.entries(map)) {
      const el = doc.getElementById(domId);
      if (!el) continue;
      el.style.borderColor = k === id ? 'var(--accent, #52ffd8)' : 'var(--border, #233052)';
      el.style.background = k === id ? 'var(--surfaceAlt, #151e34)' : 'var(--bg, #070a14)';
    }
    setTab('play');
    dispatchGameConfig({ missionId: id });
  };

  const applyTheme = (name: keyof typeof THEMES) => {
    const vars = THEMES[name];
    if (!vars) return;
    // L0 instant CSS custom-property patching on `:root` (0ms rebuild!)
    for (const [k, v] of Object.entries(vars)) {
      doc.documentElement.style.setProperty(k, v);
      // Also patch Paperclip's prefixed token var format (`--theme-*` / `--pc-*`) if emitted
      const bare = k.slice(2);
      doc.documentElement.style.setProperty(`--theme-${bare}`, v);
      doc.documentElement.style.setProperty(`--tokens-${bare}`, v);
    }
    ctx.emit('themeChanged', { theme: name });
  };

  const renderLeaderboard = () => {
    const list = doc.getElementById('spa-leaderboard-rows');
    if (!list) return;
    const sorted = [...leaderboard].sort((a, b) => b.score - a.score).slice(0, 6);
    list.textContent = '';
    sorted.forEach((row, idx) => {
      const item = doc.createElement('div');
      item.style.padding = '12px 16px';
      item.style.borderRadius = '12px';
      item.style.background = 'var(--surface, #0e1424)';
      item.style.border = row.isYou
        ? '1px solid var(--accent, #52ffd8)'
        : '1px solid var(--border, #233052)';
      item.style.display = 'flex';
      item.style.justifyContent = 'space-between';
      item.style.fontFamily = 'ui-monospace, monospace';
      item.style.fontSize = '13px';

      const left = doc.createElement('span');
      left.textContent = `#${idx + 1}  ${row.pilot}  ·  ${row.mission}`;
      const right = doc.createElement('span');
      right.style.fontWeight = '700';
      right.style.color = idx === 0 || row.isYou ? 'var(--accent, #52ffd8)' : 'var(--warm, #ffd93d)';
      right.textContent = String(row.score).padStart(6, '0');
      item.appendChild(left);
      item.appendChild(right);
      list.appendChild(item);
    });
  };

  const updateLabFeedback = () => {
    const el = doc.getElementById('spa-lab-feedback');
    if (el) el.textContent = `Active: ${activeHullLabel} · ${activePresetLabel} flight profile`;
  };

  // Wire SPA Tabs
  on('spa-tab-play', 'click', () => setTab('play'));
  on('spa-tab-lab', 'click', () => setTab('lab'));
  on('spa-tab-leaderboard', 'click', () => {
    renderLeaderboard();
    setTab('leaderboard');
  });
  on('spa-tab-settings', 'click', () => setTab('settings'));

  // Wire Missions & Quick Actions
  on('spa-mission-nebula', 'click', () => setMission('nebula'));
  on('spa-mission-asteroids', 'click', () => setMission('asteroids'));
  on('spa-mission-boss', 'click', () => setMission('boss'));
  on('spa-btn-nova', 'click', () => dispatchGameConfig({ action: 'nova' }));
  on('spa-btn-restart', 'click', () => dispatchGameConfig({ action: 'reset' }));

  // Wire Ship Lab Swatches & Flight Presets
  on('spa-hull-mint', 'click', () => {
    activeHullLabel = 'Mint Cyan';
    dispatchGameConfig({ hullColor: '#52ffd8' });
    updateLabFeedback();
  });
  on('spa-hull-pink', 'click', () => {
    activeHullLabel = 'Plasma Rose';
    dispatchGameConfig({ hullColor: '#ff5c7a' });
    updateLabFeedback();
  });
  on('spa-hull-gold', 'click', () => {
    activeHullLabel = 'Solar Gold';
    dispatchGameConfig({ hullColor: '#ffd93d' });
    updateLabFeedback();
  });
  on('spa-hull-violet', 'click', () => {
    activeHullLabel = 'Nebula Violet';
    dispatchGameConfig({ hullColor: '#a78bfa' });
    updateLabFeedback();
  });

  on('spa-preset-balanced', 'click', () => {
    activePresetLabel = 'Balanced';
    dispatchGameConfig({ speedMultiplier: 1.0, fireRateMultiplier: 1.0 });
    updateLabFeedback();
  });
  on('spa-preset-interceptor', 'click', () => {
    activePresetLabel = 'Interceptor';
    dispatchGameConfig({ speedMultiplier: 1.35, fireRateMultiplier: 1.2 });
    updateLabFeedback();
  });
  on('spa-preset-gunship', 'click', () => {
    activePresetLabel = 'Overclocked Cannon';
    dispatchGameConfig({ speedMultiplier: 0.9, fireRateMultiplier: 1.6 });
    updateLabFeedback();
  });

  // Wire Settings L0 Theme Switcher & Shake Toggle
  on('spa-theme-midnight', 'click', () => applyTheme('midnight'));
  on('spa-theme-solar', 'click', () => applyTheme('solar'));
  on('spa-theme-cyber', 'click', () => applyTheme('cyber'));
  on('spa-toggle-shake', 'click', () => {
    shakeEnabled = !shakeEnabled;
    const btn = doc.getElementById('spa-toggle-shake');
    if (btn) btn.textContent = shakeEnabled ? 'Enabled' : 'Disabled';
    dispatchGameConfig({ shakeEnabled });
  });

  // Live Telemetry Bridge from Mounted `StarDrifter` Game -> SPA HUD + Leaderboard
  const onTelemetry = (ev: Event) => {
    const d = (ev as CustomEvent<TelemetryDetail>).detail;
    if (!d) return;
    const scoreEl = doc.getElementById('spa-hud-score');
    if (scoreEl) scoreEl.textContent = String(d.score).padStart(6, '0');
    const waveEl = doc.getElementById('spa-hud-wave');
    if (waveEl) waveEl.textContent = `W${d.wave}`;
    const hullEl = doc.getElementById('spa-hud-hull');
    if (hullEl) hullEl.textContent = `${d.hull} / ${d.maxHull}`;
    const comboEl = doc.getElementById('spa-hud-combo');
    if (comboEl) comboEl.textContent = `${d.combo}×`;
    const novaEl = doc.getElementById('spa-hud-nova');
    if (novaEl) novaEl.textContent = `${d.novaCharge}%`;
    const statusEl = doc.getElementById('spa-status-pill');
    if (statusEl) {
      statusEl.textContent =
        d.status === 'gameover'
          ? 'HULL BREACHED · PRESS R'
          : d.novaCharge >= 100
            ? 'NOVA PULSE CHARGED [E]'
            : 'CROSS-TARGET MOUNT LIVE';
    }
    if (d.score > 0) {
      const existing = leaderboard.find((r) => r.isYou);
      const missionLabel =
        d.missionId === 'boss'
          ? 'Dreadnought Boss'
          : d.missionId === 'asteroids'
            ? 'Asteroid Gauntlet'
            : 'Nebula Run';
      if (existing) {
        existing.score = Math.max(existing.score, d.score);
        existing.mission = missionLabel;
      } else {
        leaderboard.push({ pilot: 'YOU (LIVE)', mission: missionLabel, score: d.score, isYou: true });
      }
      if (activeTab === 'leaderboard') renderLeaderboard();
    }
  };
  window.addEventListener('dotwork:arcade-telemetry', onTelemetry);
  cleanups.push(() => window.removeEventListener('dotwork:arcade-telemetry', onTelemetry));

  setTab('play');
  renderLeaderboard();

  return {
    update() {},
    unmount() {
      while (cleanups.length > 0) {
        cleanups.pop()?.();
      }
    },
  };
}

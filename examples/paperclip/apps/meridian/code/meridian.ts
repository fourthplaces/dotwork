// Interactive backing controller for `examples/paperclip/apps/meridian/app.pc`.
// Zero logic inside `.pc`: wires hub selection -> smooth 3D WebGL2 globe flight (`controlMount`),
// solar day/night toggle, orbital arc visibility, spin lock, deploy pulse, and live UTC clock.

interface MountControl {
  kind: string;
  [key: string]: unknown;
}

interface MeridianBackingContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview' | 'export';
  emit: (event: string, detail?: unknown) => void;
  controlMount?: (target: string | HTMLElement, control: MountControl) => boolean;
}

interface GlobalHub {
  id: string;
  code: string;
  city: string;
  region: string;
  coords: string;
  lon: number;
  lat: number;
  latency: string;
  throughput: string;
  elevation: string;
  routeNote: string;
}

const HUBS: GlobalHub[] = [
  {
    id: 'tyo',
    code: 'TYO-04',
    city: 'Tokyo Orbital',
    region: 'Asia-Pacific',
    coords: '35.68° N · 139.65° E',
    lon: 139.65,
    lat: 35.68,
    latency: '14.2 ms',
    throughput: '942 Gbps',
    elevation: '542 km',
    routeNote: 'SFO → TYO · 14.2 ms · OPTIMAL',
  },
  {
    id: 'sfo',
    code: 'SFO-01',
    city: 'San Francisco',
    region: 'Americas',
    coords: '37.77° N · 122.42° W',
    lon: -122.42,
    lat: 37.77,
    latency: '11.6 ms',
    throughput: '1.18 Tbps',
    elevation: '538 km',
    routeNote: 'SFO → LDN · 64.1 ms · LOCKED',
  },
  {
    id: 'ldn',
    code: 'LDN-02',
    city: 'London Docklands',
    region: 'Europe',
    coords: '51.51° N · 0.12° W',
    lon: -0.12,
    lat: 51.51,
    latency: '18.4 ms',
    throughput: '886 Gbps',
    elevation: '551 km',
    routeNote: 'LDN → ZRH · 6.8 ms · LOCKED',
  },
  {
    id: 'zrh',
    code: 'ZRH-07',
    city: 'Zurich Alpine',
    region: 'Europe',
    coords: '47.37° N · 8.54° E',
    lon: 8.54,
    lat: 47.37,
    latency: '9.1 ms',
    throughput: '764 Gbps',
    elevation: '549 km',
    routeNote: 'ZRH → SIN · 41.3 ms · OPTIMAL',
  },
  {
    id: 'sin',
    code: 'SIN-03',
    city: 'Singapore Strait',
    region: 'Asia-Pacific',
    coords: '1.35° N · 103.82° E',
    lon: 103.82,
    lat: 1.35,
    latency: '22.8 ms',
    throughput: '815 Gbps',
    elevation: '540 km',
    routeNote: 'SIN → TYO · 28.4 ms · OPTIMAL',
  },
  {
    id: 'gru',
    code: 'GRU-05',
    city: 'São Paulo South',
    region: 'Americas',
    coords: '23.55° S · 46.63° W',
    lon: -46.63,
    lat: -23.55,
    latency: '31.5 ms',
    throughput: '528 Gbps',
    elevation: '546 km',
    routeNote: 'SFO → GRU · 52.1 ms · REROUTED',
  },
];

const SOLAR_PRESETS = [
  { label: 'Solar: Dawn', angle: 0.65 },
  { label: 'Solar: Night', angle: -2.45 },
  { label: 'Solar: Zenith', angle: 1.55 },
] as const;

export function mount(ctx: MeridianBackingContext) {
  const root = ctx.el;
  const cleanups: Array<() => void> = [];
  const q = <T extends HTMLElement = HTMLElement>(sel: string) => root.querySelector<T>(sel);

  let activeHubId = 'tyo';
  let solarIdx = 0;
  let arcsOn = true;
  let autoSpin = true;

  const setGlobeParam = (id: string, value: number | string | boolean) => {
    ctx.controlMount?.('MeridianGlobe', { kind: 'param', id, value });
  };

  const applyHub = (hub: GlobalHub, flyCamera: boolean) => {
    activeHubId = hub.id;
    if (flyCamera) {
      setGlobeParam('targetLon', hub.lon);
      setGlobeParam('targetLat', hub.lat);
    }

    const hudTitle = q('#hud-node-title');
    const hudCoords = q('#hud-node-coords');
    const hudLatency = q('#hud-node-latency');
    const detailLatency = q('#detail-latency');
    const detailThroughput = q('#detail-throughput');
    const detailElevation = q('#detail-elevation');
    const detailNodeLabel = q('#detail-node-label');

    if (hudTitle) hudTitle.textContent = `${hub.code} · ${hub.city}`;
    if (hudCoords) hudCoords.textContent = hub.coords;
    if (hudLatency) hudLatency.textContent = hub.latency;
    if (detailLatency) detailLatency.textContent = hub.latency;
    if (detailThroughput) detailThroughput.textContent = hub.throughput;
    if (detailElevation) detailElevation.textContent = hub.elevation;
    if (detailNodeLabel) detailNodeLabel.textContent = `${hub.code} · ${hub.region}`;

    for (const h of HUBS) {
      const btn = q<HTMLElement>(`#hub-${h.id}`);
      if (!btn) continue;
      const isActive = h.id === activeHubId;
      btn.style.background = isActive ? 'rgba(77, 168, 255, 0.12)' : 'rgba(255, 255, 255, 0.02)';
      btn.style.borderColor = isActive ? 'rgba(77, 168, 255, 0.42)' : 'rgba(255, 255, 255, 0.06)';
    }

    const regionMap: Array<[string, string]> = [
      ['#cam-americas', 'Americas'],
      ['#cam-europe', 'Europe'],
      ['#cam-apac', 'Asia-Pacific'],
    ];
    for (const [sel, regionName] of regionMap) {
      const pill = q<HTMLElement>(sel);
      if (!pill) continue;
      const match = hub.region === regionName;
      pill.style.background = match ? 'rgba(77, 168, 255, 0.18)' : 'transparent';
      pill.style.color = match ? '#f3f1eb' : '#939cad';
    }
  };

  const bindClick = (selector: string, handler: () => void) => {
    const el = q(selector);
    if (!el) return;
    const fn = (e: Event) => {
      e.stopPropagation();
      handler();
    };
    el.addEventListener('click', fn);
    cleanups.push(() => el.removeEventListener('click', fn));
  };

  for (const hub of HUBS) {
    bindClick(`#hub-${hub.id}`, () => applyHub(hub, true));
  }

  bindClick('#cam-americas', () => applyHub(HUBS[1]!, true));
  bindClick('#cam-europe', () => applyHub(HUBS[2]!, true));
  bindClick('#cam-apac', () => applyHub(HUBS[0]!, true));

  bindClick('#btn-solar', () => {
    solarIdx = (solarIdx + 1) % SOLAR_PRESETS.length;
    const preset = SOLAR_PRESETS[solarIdx]!;
    setGlobeParam('sunAngle', preset.angle);
    const btn = q('#btn-solar');
    if (btn) btn.textContent = preset.label;
    const stat = q('#optics-solar');
    if (stat) stat.textContent = preset.label.replace('Solar: ', '');
  });

  bindClick('#btn-arcs', () => {
    arcsOn = !arcsOn;
    setGlobeParam('arcIntensity', arcsOn ? 1.15 : 0.0);
    const btn = q('#btn-arcs');
    if (btn) btn.textContent = arcsOn ? 'Arcs: Live' : 'Arcs: Hidden';
    const stat = q('#optics-arcs');
    if (stat) stat.textContent = arcsOn ? '6 Active' : 'Muted';
  });

  bindClick('#btn-spin', () => {
    autoSpin = !autoSpin;
    setGlobeParam('spinSpeed', autoSpin ? 0.14 : 0.0);
    const btn = q('#btn-spin');
    if (btn) btn.textContent = autoSpin ? 'Orbit: Auto' : 'Orbit: Locked';
  });

  bindClick('#btn-deploy', () => {
    const status = q('#deploy-status');
    setGlobeParam('atmosphere', 1.45);
    setGlobeParam('arcIntensity', 1.65);
    if (status) status.textContent = `ROUTE SYNCED · ${activeHubId.toUpperCase()}`;
    const t = window.setTimeout(() => {
      setGlobeParam('atmosphere', 1.05);
      setGlobeParam('arcIntensity', arcsOn ? 1.15 : 0.0);
      if (status) status.textContent = 'GLOBAL MESH · 99.98%';
    }, 1600);
    cleanups.push(() => window.clearTimeout(t));
  });

  // Live UTC clock in Preview mode (starts cleanly even when transitioning Design -> Preview!)
  const clockEl = q('#utc-clock');
  let clockTimer: number | null = null;
  const updateClock = () => {
    if (!clockEl) return;
    const now = new Date();
    const hh = String(now.getUTCHours()).padStart(2, '0');
    const mm = String(now.getUTCMinutes()).padStart(2, '0');
    const ss = String(now.getUTCSeconds()).padStart(2, '0');
    clockEl.textContent = `${hh}:${mm}:${ss} UTC`;
  };
  const syncClockForMode = (mode: string) => {
    if (mode === 'canvas') {
      if (clockTimer !== null) {
        window.clearInterval(clockTimer);
        clockTimer = null;
      }
      return;
    }
    updateClock();
    if (clockTimer === null) {
      clockTimer = window.setInterval(updateClock, 1000);
    }
  };
  syncClockForMode(ctx.renderMode);

  return {
    update(_props: Record<string, unknown>, _variants: Record<string, boolean>, nextMode: string) {
      syncClockForMode(nextMode);
    },
    unmount() {
      if (clockTimer !== null) {
        window.clearInterval(clockTimer);
        clockTimer = null;
      }
      for (const fn of cleanups.splice(0)) {
        try {
          fn();
        } catch {
          // Ignore teardown errors
        }
      }
    },
  };
}

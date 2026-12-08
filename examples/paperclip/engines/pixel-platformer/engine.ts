import {
  defineWebEngine,
  type WebEngineMode,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import schema from './schema.json';

interface SolidBox {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  kind: 'ground' | 'brick' | 'stone' | 'pipe' | 'qblock';
}

interface QBlock {
  id: string;
  x: number;
  y: number;
  size: number;
  reward: 'coin' | 'mushroom';
  used: boolean;
  bumpOffset: number;
}

interface EnemyState {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  vx: number;
  patrolMin: number;
  patrolMax: number;
  alive: boolean;
  squishTimer: number;
}

interface CoinState {
  id: string;
  x: number;
  y: number;
  collected: boolean;
}

interface MushroomState {
  x: number;
  y: number;
  vx: number;
  vy: number;
  active: boolean;
}

interface PopParticle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  color: string;
  text?: string;
}

interface PlatformerState {
  gravity: number;
  skyTop: string;
  skyBottom: string;
  worldWidth: number;
  spawnX: number;
  spawnY: number;
  moveSpeed: number;
  jumpVel: number;
  capColor: string;

  // Live player physics
  px: number;
  py: number;
  vx: number;
  vy: number;
  facing: 1 | -1;
  grounded: boolean;
  coyoteTimer: number;
  jumpBufferTimer: number;
  big: boolean;
  invulnTimer: number;
  walkPhase: number;
  status: 'playing' | 'won';
  flagSlideY: number;
  score: number;
  coinsCollected: number;
  cameraX: number;

  solids: SolidBox[];
  qblocks: QBlock[];
  enemies: EnemyState[];
  coins: CoinState[];
  mushrooms: MushroomState[];
  particles: PopParticle[];
  goal: { x: number; y: number; height: number } | null;

  keys: Set<string>;
  jumpWasDown: boolean;
  mode: WebEngineMode;
  sceneKey: string;
  audioCtx: AudioContext | null;
  cleanupKeys: (() => void) | null;
}

const VIRTUAL_H = 440;

function num(v: unknown, fallback: number): number {
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  if (typeof v === 'string') {
    const n = Number.parseFloat(v);
    if (Number.isFinite(n)) return n;
  }
  return fallback;
}

function str(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v.trim() : fallback;
}

function playTone(
  state: PlatformerState,
  freqStart: number,
  freqEnd: number,
  duration: number,
  type: OscillatorType = 'square',
  gainPeak = 0.06,
): void {
  if (typeof window === 'undefined') return;
  try {
    const AC = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AC) return;
    if (!state.audioCtx) state.audioCtx = new AC();
    if (state.audioCtx.state === 'suspended') {
      void state.audioCtx.resume();
    }
    const now = state.audioCtx.currentTime;
    const osc = state.audioCtx.createOscillator();
    const gain = state.audioCtx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freqStart, now);
    osc.frequency.exponentialRampToValueAtTime(Math.max(40, freqEnd), now + duration);
    gain.gain.setValueAtTime(gainPeak, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + duration);
    osc.connect(gain);
    gain.connect(state.audioCtx.destination);
    osc.start(now);
    osc.stop(now + duration);
  } catch {
    /* ignore audio errors in headless browsers */
  }
}

function buildSceneKey(scene: WebEngineScene): string {
  const parts: string[] = [];
  const walk = (nodes: WebEngineScene['nodes']) => {
    for (const n of nodes) {
      parts.push(`${n.tag}:${n.id}:${JSON.stringify(n.args)}`);
      if (n.children.length > 0) walk(n.children);
    }
  };
  walk(scene.nodes);
  return parts.join('|');
}

function syncFromScene(scene: WebEngineScene, state: PlatformerState, resetPlayer = false): void {
  const key = buildSceneKey(scene);
  if (!resetPlayer && key === state.sceneKey) return;
  const firstSync = state.sceneKey === '';
  state.sceneKey = key;

  const level = scene.firstTag('Level');
  state.gravity = num(level?.args.gravity, 1650);
  state.skyTop = str(level?.args.skyTop, '#5c94fc');
  state.skyBottom = str(level?.args.skyBottom, '#a4d4ff');
  state.worldWidth = Math.max(960, num(level?.args.worldWidth, 2240));

  const hero = scene.firstTag('Player');
  state.spawnX = num(hero?.args.x, 88);
  state.spawnY = num(hero?.args.y, 280);
  state.moveSpeed = num(hero?.args.speed, 245);
  state.jumpVel = num(hero?.args.jump, 600);
  state.capColor = str(hero?.args.capColor, '#e52521');

  const solids: SolidBox[] = [];
  for (const p of scene.byTag('Platform')) {
    const rawKind = str(p.args.kind, 'brick');
    const kind = rawKind === 'ground' || rawKind === 'stone' ? rawKind : 'brick';
    solids.push({
      id: p.id,
      x: num(p.args.x, 0),
      y: num(p.args.y, 368),
      w: Math.max(24, num(p.args.width, 128)),
      h: Math.max(20, num(p.args.height, 32)),
      kind,
    });
  }
  for (const pipe of scene.byTag('Pipe')) {
    solids.push({
      id: pipe.id,
      x: num(pipe.args.x, 500),
      y: num(pipe.args.y, 304),
      w: 52,
      h: Math.max(36, num(pipe.args.height, 64)),
      kind: 'pipe',
    });
  }

  const prevUsed = new Set(state.qblocks.filter((q) => q.used).map((q) => q.id));
  const qblocks: QBlock[] = [];
  for (const qb of scene.byTag('QuestionBlock')) {
    const x = num(qb.args.x, 260);
    const y = num(qb.args.y, 240);
    const reward = str(qb.args.reward, 'coin') === 'mushroom' ? 'mushroom' : 'coin';
    const used = resetPlayer ? false : prevUsed.has(qb.id);
    qblocks.push({ id: qb.id, x, y, size: 32, reward, used, bumpOffset: 0 });
    solids.push({ id: qb.id, x, y, w: 32, h: 32, kind: 'qblock' });
  }
  state.solids = solids;
  state.qblocks = qblocks;

  const prevDead = new Set(state.enemies.filter((e) => !e.alive).map((e) => e.id));
  state.enemies = scene.byTag('Enemy').map((en) => {
    const x = num(en.args.x, 420);
    const y = num(en.args.y, 338);
    const spd = Math.max(16, num(en.args.speed, 72));
    return {
      id: en.id,
      x,
      y,
      w: 28,
      h: 28,
      vx: -spd,
      patrolMin: num(en.args.patrolMin, Math.max(0, x - 120)),
      patrolMax: num(en.args.patrolMax, x + 120),
      alive: resetPlayer ? true : !prevDead.has(en.id),
      squishTimer: 0,
    };
  });

  const prevCoins = new Set(state.coins.filter((c) => c.collected).map((c) => c.id));
  state.coins = scene.byTag('Coin').map((c) => ({
    id: c.id,
    x: num(c.args.x, 280),
    y: num(c.args.y, 200),
    collected: resetPlayer ? false : prevCoins.has(c.id),
  }));

  const fp = scene.firstTag('Flagpole');
  state.goal = fp
    ? {
        x: num(fp.args.x, 1968),
        y: num(fp.args.y, 136),
        height: num(fp.args.height, 232),
      }
    : null;

  if (firstSync || resetPlayer) {
    state.px = state.spawnX;
    state.py = state.spawnY;
    state.vx = 0;
    state.vy = 0;
    state.facing = 1;
    state.grounded = false;
    state.coyoteTimer = 0;
    state.jumpBufferTimer = 0;
    state.big = false;
    state.invulnTimer = 0;
    state.status = 'playing';
    state.flagSlideY = 0;
    state.mushrooms = [];
    state.particles = [];
    if (resetPlayer) {
      state.score = 0;
      state.coinsCollected = 0;
      state.cameraX = 0;
    }
  }
}

function overlaps(ax: number, ay: number, aw: number, ah: number, bx: number, by: number, bw: number, bh: number): boolean {
  return ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by;
}

function spawnParticles(
  state: PlatformerState,
  x: number,
  y: number,
  color: string,
  count: number,
  text?: string,
): void {
  for (let i = 0; i < count; i += 1) {
    const angle = (Math.PI * 2 * i) / count - Math.PI / 2;
    const speed = 70 + (i % 3) * 45;
    state.particles.push({
      x,
      y,
      vx: Math.cos(angle) * speed,
      vy: Math.sin(angle) * speed - 90,
      life: 0.65,
      color,
    });
  }
  if (text) {
    state.particles.push({
      x,
      y: y - 10,
      vx: 0,
      vy: -65,
      life: 0.9,
      color: '#ffffff',
      text,
    });
  }
}

function stepPhysics(state: PlatformerState, scene: WebEngineScene, dt: number, viewW: number): void {
  const stepDt = Math.min(0.033, Math.max(0.001, dt));
  const pw = 24;
  const ph = state.big ? 44 : 30;

  if (state.keys.has('KeyR')) {
    state.keys.delete('KeyR');
    syncFromScene(scene, state, true);
    return;
  }

  for (const q of state.qblocks) {
    if (q.bumpOffset < 0) q.bumpOffset = Math.min(0, q.bumpOffset + 90 * stepDt);
  }
  for (let i = state.particles.length - 1; i >= 0; i -= 1) {
    const p = state.particles[i]!;
    p.x += p.vx * stepDt;
    p.y += p.vy * stepDt;
    if (!p.text) p.vy += 460 * stepDt;
    p.life -= stepDt;
    if (p.life <= 0) state.particles.splice(i, 1);
  }

  if (state.status === 'won') {
    if (state.goal) {
      const targetY = state.goal.y + state.goal.height - ph;
      state.py = Math.min(targetY, state.py + 180 * stepDt);
    }
    return;
  }

  if (state.invulnTimer > 0) state.invulnTimer = Math.max(0, state.invulnTimer - stepDt);

  const left = state.keys.has('ArrowLeft') || state.keys.has('KeyA');
  const right = state.keys.has('ArrowRight') || state.keys.has('KeyD');
  const jumpDown =
    state.keys.has('Space') || state.keys.has('ArrowUp') || state.keys.has('KeyW');
  const jumpJustPressed = jumpDown && !state.jumpWasDown;
  state.jumpWasDown = jumpDown;

  const targetVx = (right ? 1 : 0) * state.moveSpeed - (left ? 1 : 0) * state.moveSpeed;
  const accel = state.grounded ? 18 : 10;
  state.vx += (targetVx - state.vx) * Math.min(1, accel * stepDt);
  if (Math.abs(state.vx) < 3 && targetVx === 0) state.vx = 0;
  if (targetVx !== 0) state.facing = targetVx > 0 ? 1 : -1;

  if (state.grounded) state.coyoteTimer = 0.11;
  else state.coyoteTimer = Math.max(0, state.coyoteTimer - stepDt);

  if (jumpJustPressed) state.jumpBufferTimer = 0.12;
  else state.jumpBufferTimer = Math.max(0, state.jumpBufferTimer - stepDt);

  if (state.jumpBufferTimer > 0 && state.coyoteTimer > 0) {
    state.vy = -state.jumpVel;
    state.grounded = false;
    state.coyoteTimer = 0;
    state.jumpBufferTimer = 0;
    playTone(state, 280, 580, 0.13, 'square', 0.055);
  }
  // Variable jump height when releasing jump early
  if (!jumpDown && state.vy < -220) {
    state.vy *= 0.88;
  }

  state.vy = Math.min(920, state.vy + state.gravity * stepDt);

  // Horizontal move & collide
  state.px += state.vx * stepDt;
  if (state.px < 4) {
    state.px = 4;
    state.vx = 0;
  } else if (state.px + pw > state.worldWidth - 4) {
    state.px = state.worldWidth - 4 - pw;
    state.vx = 0;
  }
  for (const s of state.solids) {
    if (overlaps(state.px, state.py, pw, ph, s.x, s.y, s.w, s.h)) {
      if (state.vx > 0) state.px = s.x - pw;
      else if (state.vx < 0) state.px = s.x + s.w;
      state.vx = 0;
    }
  }

  // Vertical move & collide
  state.py += state.vy * stepDt;
  state.grounded = false;
  for (const s of state.solids) {
    if (overlaps(state.px, state.py, pw, ph, s.x, s.y, s.w, s.h)) {
      if (state.vy > 0) {
        state.py = s.y - ph;
        state.vy = 0;
        state.grounded = true;
      } else if (state.vy < 0) {
        state.py = s.y + s.h;
        state.vy = 0;
        if (s.kind === 'qblock') {
          const qb = state.qblocks.find((q) => q.id === s.id);
          if (qb && !qb.used) {
            qb.used = true;
            qb.bumpOffset = -10;
            if (qb.reward === 'mushroom') {
              state.mushrooms.push({ x: qb.x + 4, y: qb.y - 26, vx: 92, vy: -120, active: true });
              playTone(state, 320, 740, 0.22, 'triangle', 0.08);
            } else {
              state.score += 200;
              state.coinsCollected += 1;
              spawnParticles(state, qb.x + 16, qb.y - 8, '#ffd93d', 6, '+200');
              playTone(state, 987, 1318, 0.14, 'square', 0.055);
            }
          } else {
            playTone(state, 150, 110, 0.07, 'square', 0.04);
          }
        }
      }
    }
  }

  if (state.grounded && Math.abs(state.vx) > 15) {
    state.walkPhase += Math.abs(state.vx) * stepDt * 0.065;
  } else if (state.grounded) {
    state.walkPhase = 0;
  }

  // Fell into a pit -> respawn cleanly
  if (state.py > VIRTUAL_H + 90) {
    playTone(state, 340, 95, 0.28, 'sawtooth', 0.06);
    state.px = state.spawnX;
    state.py = state.spawnY;
    state.vx = 0;
    state.vy = 0;
    state.big = false;
    state.invulnTimer = 1.0;
    state.cameraX = 0;
  }

  // Collect coins
  for (const c of state.coins) {
    if (!c.collected && overlaps(state.px, state.py, pw, ph, c.x - 10, c.y - 10, 20, 20)) {
      c.collected = true;
      state.score += 100;
      state.coinsCollected += 1;
      spawnParticles(state, c.x, c.y, '#ffd93d', 5, '+100');
      playTone(state, 987, 1318, 0.12, 'square', 0.05);
    }
  }

  // Update power-up mushrooms
  for (const m of state.mushrooms) {
    if (!m.active) continue;
    m.vy = Math.min(600, m.vy + state.gravity * 0.75 * stepDt);
    m.x += m.vx * stepDt;
    for (const s of state.solids) {
      if (overlaps(m.x, m.y, 24, 24, s.x, s.y, s.w, s.h)) {
        m.vx = -m.vx;
        m.x += m.vx * stepDt * 2;
      }
    }
    m.y += m.vy * stepDt;
    for (const s of state.solids) {
      if (overlaps(m.x, m.y, 24, 24, s.x, s.y, s.w, s.h) && m.vy > 0) {
        m.y = s.y - 24;
        m.vy = 0;
      }
    }
    if (overlaps(state.px, state.py, pw, ph, m.x, m.y, 24, 24)) {
      m.active = false;
      if (!state.big) {
        state.py -= 14;
        state.big = true;
      }
      state.score += 1000;
      spawnParticles(state, state.px + 12, state.py, '#ff6b6b', 10, 'SUPER!');
      playTone(state, 392, 1046, 0.28, 'triangle', 0.08);
    }
  }

  // Update patrolling enemies
  for (const e of state.enemies) {
    if (!e.alive) {
      if (e.squishTimer > 0) e.squishTimer = Math.max(0, e.squishTimer - stepDt);
      continue;
    }
    e.x += e.vx * stepDt;
    if (e.x <= e.patrolMin) {
      e.x = e.patrolMin;
      e.vx = Math.abs(e.vx);
    } else if (e.x + e.w >= e.patrolMax) {
      e.x = e.patrolMax - e.w;
      e.vx = -Math.abs(e.vx);
    }
    if (overlaps(state.px, state.py, pw, ph, e.x, e.y, e.w, e.h)) {
      const stomping = state.vy > 0 && state.py + ph - state.vy * stepDt <= e.y + 14;
      if (stomping) {
        e.alive = false;
        e.squishTimer = 0.45;
        state.vy = -380;
        state.score += 200;
        spawnParticles(state, e.x + 14, e.y + 10, '#c87d4b', 7, '+200');
        playTone(state, 220, 480, 0.11, 'square', 0.06);
      } else if (state.invulnTimer <= 0) {
        if (state.big) {
          state.big = false;
          state.invulnTimer = 1.4;
          state.vy = -260;
          playTone(state, 420, 140, 0.22, 'sawtooth', 0.06);
        } else {
          playTone(state, 340, 95, 0.28, 'sawtooth', 0.06);
          state.px = state.spawnX;
          state.py = state.spawnY;
          state.vx = 0;
          state.vy = 0;
          state.invulnTimer = 1.0;
          state.cameraX = 0;
        }
      }
    }
  }

  // Flagpole win condition
  if (state.goal && overlaps(state.px, state.py, pw, ph, state.goal.x - 8, state.goal.y, 24, state.goal.height)) {
    state.status = 'won';
    state.vx = 0;
    state.vy = 0;
    state.score += 2000;
    spawnParticles(state, state.goal.x, state.py, '#ffd93d', 16, 'CLEAR! +2000');
    playTone(state, 523, 1046, 0.38, 'triangle', 0.09);
  }

  // Smooth side-scrolling camera
  const targetCam = Math.max(0, Math.min(state.worldWidth - viewW, state.px - viewW * 0.36));
  state.cameraX += (targetCam - state.cameraX) * Math.min(1, 8 * stepDt);
}

function drawHero(ctx: CanvasRenderingContext2D, state: PlatformerState): void {
  if (state.invulnTimer > 0 && Math.floor(state.invulnTimer * 16) % 2 === 0) return;
  const pw = 24;
  const ph = state.big ? 44 : 30;
  const x = Math.round(state.px);
  const y = Math.round(state.py);
  const stride = state.grounded ? Math.sin(state.walkPhase * 2) * 3 : 4;

  ctx.save();
  ctx.translate(x + pw / 2, y);
  ctx.scale(state.facing, 1);
  ctx.translate(-pw / 2, 0);

  // Cap
  ctx.fillStyle = state.capColor;
  ctx.fillRect(3, 0, 18, 6);
  ctx.fillRect(1, 4, 23, 4);
  // Face
  ctx.fillStyle = '#ffcc99';
  ctx.fillRect(4, 8, 16, 9);
  // Eye + mustache
  ctx.fillStyle = '#241814';
  ctx.fillRect(14, 10, 3, 3);
  ctx.fillRect(13, 14, 7, 2);
  // Shirt + Overalls
  const bodyH = state.big ? 21 : 10;
  ctx.fillStyle = state.capColor;
  ctx.fillRect(3, 17, 18, bodyH);
  ctx.fillStyle = '#1e57c8';
  ctx.fillRect(5, 19, 14, bodyH - 2);
  ctx.fillStyle = '#ffd93d';
  ctx.fillRect(7, 21, 3, 3);
  ctx.fillRect(14, 21, 3, 3);
  // Boots
  ctx.fillStyle = '#6b3a1d';
  const footY = ph - 5;
  ctx.fillRect(3 - stride * 0.4, footY, 8, 5);
  ctx.fillRect(13 + stride * 0.4, footY, 9, 5);
  ctx.restore();
}

export const plugin = defineWebEngine<PlatformerState>({
  schema,
  animate: true,
  init(scene) {
    const state: PlatformerState = {
      gravity: 1650,
      skyTop: '#5c94fc',
      skyBottom: '#a4d4ff',
      worldWidth: 2240,
      spawnX: 88,
      spawnY: 280,
      moveSpeed: 245,
      jumpVel: 600,
      capColor: '#e52521',
      px: 88,
      py: 280,
      vx: 0,
      vy: 0,
      facing: 1,
      grounded: false,
      coyoteTimer: 0,
      jumpBufferTimer: 0,
      big: false,
      invulnTimer: 0,
      walkPhase: 0,
      status: 'playing',
      flagSlideY: 0,
      score: 0,
      coinsCollected: 0,
      cameraX: 0,
      solids: [],
      qblocks: [],
      enemies: [],
      coins: [],
      mushrooms: [],
      particles: [],
      goal: null,
      keys: new Set<string>(),
      jumpWasDown: false,
      mode: 'design',
      sceneKey: '',
      audioCtx: null,
      cleanupKeys: null,
    };

    if (typeof window !== 'undefined') {
      const isTyping = (target: EventTarget | null) => {
        const el = target as HTMLElement | null;
        if (!el) return false;
        const tag = el.tagName;
        return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable;
      };
      const onKeyDown = (e: KeyboardEvent) => {
        if (state.mode !== 'preview' || isTyping(e.target)) return;
        if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'Space', 'KeyA', 'KeyD', 'KeyW', 'KeyR'].includes(e.code)) {
          if (!state.keys.has(e.code) && (e.code === 'Space' || e.code === 'ArrowUp' || e.code === 'KeyW')) {
            state.jumpBufferTimer = 0.14;
          }
          state.keys.add(e.code);
          if (e.code === 'Space' || e.code === 'ArrowUp' || e.code === 'ArrowLeft' || e.code === 'ArrowRight') {
            e.preventDefault();
          }
        }
      };
      const onKeyUp = (e: KeyboardEvent) => {
        state.keys.delete(e.code);
      };
      const onBlur = () => state.keys.clear();
      window.addEventListener('keydown', onKeyDown, { passive: false });
      window.addEventListener('keyup', onKeyUp);
      window.addEventListener('blur', onBlur);
      state.cleanupKeys = () => {
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('keyup', onKeyUp);
        window.removeEventListener('blur', onBlur);
      };
    }

    syncFromScene(scene, state, true);
    return state;
  },
  onModeChange(mode, scene, state) {
    state.mode = mode;
    state.keys.clear();
    state.jumpWasDown = false;
    syncFromScene(scene, state, true);
  },
  onSceneUpdate(scene, state) {
    syncFromScene(scene, state, state.mode === 'design');
  },
  getNodeBounds(scene: WebEngineScene, state: PlatformerState, viewport: WebEngineViewport) {
    const cssScale = Math.max(0.01, viewport.height / VIRTUAL_H);
    const camX = state.mode === 'preview' ? state.cameraX : 0;
    const toBox = (wx: number, wy: number, ww: number, wh: number) => ({
      x: (wx - camX) * cssScale,
      y: wy * cssScale,
      width: ww * cssScale,
      height: wh * cssScale,
    });
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
    const hero = scene.firstTag('Player');
    if (hero) {
      const px = state.mode === 'preview' ? state.px : num(hero.args.x, 88);
      const py = state.mode === 'preview' ? state.py : num(hero.args.y, 338);
      const ph = state.mode === 'preview' && state.big ? 44 : 30;
      out[hero.sourceId] = toBox(px, py, 24, ph);
    }
    for (const p of scene.byTag('Platform')) {
      out[p.sourceId] = toBox(
        num(p.args.x, 0),
        num(p.args.y, 368),
        Math.max(24, num(p.args.width, 128)),
        Math.max(20, num(p.args.height, 32)),
      );
    }
    for (const qb of scene.byTag('QuestionBlock')) {
      out[qb.sourceId] = toBox(num(qb.args.x, 260), num(qb.args.y, 240), 32, 32);
    }
    for (const pipe of scene.byTag('Pipe')) {
      out[pipe.sourceId] = toBox(
        num(pipe.args.x, 500),
        num(pipe.args.y, 304),
        52,
        Math.max(36, num(pipe.args.height, 64)),
      );
    }
    for (const en of scene.byTag('Enemy')) {
      out[en.sourceId] = toBox(num(en.args.x, 420), num(en.args.y, 338), 28, 28);
    }
    for (const c of scene.byTag('Coin')) {
      out[c.sourceId] = toBox(num(c.args.x, 280) - 10, num(c.args.y, 200) - 10, 20, 20);
    }
    const fp = scene.firstTag('Flagpole');
    if (fp) {
      out[fp.sourceId] = toBox(
        num(fp.args.x, 1968) - 12,
        num(fp.args.y, 136),
        30,
        Math.max(60, num(fp.args.height, 232)),
      );
    }
    return out;
  },
  describeNodeTransform(node: WebEngineNode) {
    const movable =
      node.tag === 'Player' ||
      node.tag === 'Platform' ||
      node.tag === 'QuestionBlock' ||
      node.tag === 'Pipe' ||
      node.tag === 'Enemy' ||
      node.tag === 'Coin' ||
      node.tag === 'Flagpole';
    const resizable = node.tag === 'Platform' || node.tag === 'Pipe' || node.tag === 'Flagpole';
    return { canMove: movable, canResizeBox: resizable, canScale: false };
  },
  planNodeTransform(gesture, node, _scene, _state, viewport) {
    const cssScale = Math.max(0.01, viewport.height / VIRTUAL_H);
    const zoom = Math.max(0.1, viewport.zoom ?? 1);
    const numArg = (arg: string, value: number) => ({
      op: 'setElementArg' as const,
      elementId: node.sourceId,
      arg,
      value: { kind: 'number' as const, value: Math.round(value) },
    });
    const curX = num(node.args.x, 0);
    const curY = num(node.args.y, 0);
    const labelName = node.name ?? node.tag;

    if (gesture.kind === 'move') {
      if (gesture.phase !== 'end') return null;
      const dxWorld = gesture.dxScreen / (cssScale * zoom);
      const dyWorld = gesture.dyScreen / (cssScale * zoom);
      const nextX = Math.max(0, Math.round(curX + dxWorld));
      const nextY = Math.max(0, Math.round(curY + dyWorld));
      const ops = [numArg('x', nextX), numArg('y', nextY)];
      if (node.tag === 'Enemy') {
        const deltaX = nextX - curX;
        const pMin = num(node.args.patrolMin, Math.max(0, curX - 120));
        const pMax = num(node.args.patrolMax, curX + 120);
        ops.push(numArg('patrolMin', Math.max(0, pMin + deltaX)));
        ops.push(numArg('patrolMax', Math.max(nextX + 28, pMax + deltaX)));
      }
      return { kind: 'pcMutate', label: `Move ${labelName}`, ops };
    }

    if (gesture.kind === 'nudge') {
      const dxPx = typeof gesture.dxPx === 'number' ? gesture.dxPx : 0;
      const dyPx = typeof gesture.dyPx === 'number' ? gesture.dyPx : 0;
      const dxWorld = Math.round(dxPx / cssScale) || Math.sign(dxPx) * 4;
      const dyWorld = Math.round(dyPx / cssScale) || Math.sign(dyPx) * 4;
      const nextX = Math.max(0, curX + dxWorld);
      const nextY = Math.max(0, curY + dyWorld);
      return {
        kind: 'pcMutate',
        label: `Nudge ${labelName}`,
        ops: [numArg('x', nextX), numArg('y', nextY)],
      };
    }

    if (gesture.kind === 'resizeBox') {
      if (gesture.phase !== 'end') return null;
      const nextX = Math.max(0, Math.round(gesture.nextBox.x / cssScale));
      const nextY = Math.max(0, Math.round(gesture.nextBox.y / cssScale));
      const nextW = Math.max(24, Math.round(gesture.nextBox.width / cssScale));
      const nextH = Math.max(20, Math.round(gesture.nextBox.height / cssScale));
      const ops = [numArg('x', nextX), numArg('y', nextY)];
      if (node.tag === 'Platform') {
        ops.push(numArg('width', nextW), numArg('height', nextH));
      } else if (node.tag === 'Pipe' || node.tag === 'Flagpole') {
        ops.push(numArg('height', Math.max(36, nextH)));
      }
      return { kind: 'pcMutate', label: `Resize ${labelName}`, ops };
    }

    return null;
  },
  render({ ctx2d, width, height, time, dt, mode, scene, state }) {
    if (!ctx2d) return;
    state.mode = mode;
    syncFromScene(scene, state, mode === 'design');

    const scale = height / VIRTUAL_H;
    const viewW = Math.max(480, width / Math.max(scale, 0.01));
    if (mode === 'preview') {
      stepPhysics(state, scene, dt, viewW);
    } else {
      state.px = state.spawnX;
      state.py = state.spawnY;
      state.cameraX = 0;
      state.walkPhase = 0;
      state.grounded = true;
    }

    ctx2d.save();
    ctx2d.scale(scale, scale);

    // Sky gradient
    const sky = ctx2d.createLinearGradient(0, 0, 0, VIRTUAL_H);
    sky.addColorStop(0, state.skyTop);
    sky.addColorStop(1, state.skyBottom);
    ctx2d.fillStyle = sky;
    ctx2d.fillRect(0, 0, viewW, VIRTUAL_H);

    // Parallax hills & clouds
    ctx2d.save();
    const hillShift = -(state.cameraX * 0.25) % 420;
    for (let hx = hillShift - 420; hx < viewW + 420; hx += 420) {
      ctx2d.fillStyle = '#3cb043';
      ctx2d.beginPath();
      ctx2d.arc(hx + 110, 385, 115, Math.PI, 0);
      ctx2d.fill();
      ctx2d.fillStyle = '#2d8f34';
      ctx2d.beginPath();
      ctx2d.arc(hx + 310, 392, 82, Math.PI, 0);
      ctx2d.fill();
      // Clouds
      ctx2d.fillStyle = 'rgba(255,255,255,0.92)';
      ctx2d.beginPath();
      ctx2d.arc(hx + 90, 86, 20, 0, Math.PI * 2);
      ctx2d.arc(hx + 114, 78, 24, 0, Math.PI * 2);
      ctx2d.arc(hx + 138, 86, 18, 0, Math.PI * 2);
      ctx2d.fill();
      ctx2d.beginPath();
      ctx2d.arc(hx + 300, 118, 16, 0, Math.PI * 2);
      ctx2d.arc(hx + 320, 112, 20, 0, Math.PI * 2);
      ctx2d.arc(hx + 338, 118, 15, 0, Math.PI * 2);
      ctx2d.fill();
    }
    ctx2d.restore();

    // World space camera transform
    ctx2d.save();
    ctx2d.translate(-Math.round(state.cameraX), 0);

    // Draw platforms & pipes
    for (const s of state.solids) {
      if (s.kind === 'qblock') continue;
      if (s.kind === 'ground') {
        ctx2d.fillStyle = '#c85b2c';
        ctx2d.fillRect(s.x, s.y, s.w, s.h);
        ctx2d.fillStyle = '#34b233';
        ctx2d.fillRect(s.x, s.y, s.w, 8);
        ctx2d.fillStyle = '#923d1b';
        for (let bx = s.x; bx < s.x + s.w; bx += 32) {
          ctx2d.fillRect(bx, s.y + 8, 2, s.h - 8);
          ctx2d.fillRect(bx, s.y + 28, 32, 2);
        }
      } else if (s.kind === 'brick') {
        ctx2d.fillStyle = '#c95c2b';
        ctx2d.fillRect(s.x, s.y, s.w, s.h);
        ctx2d.strokeStyle = '#6d2b11';
        ctx2d.lineWidth = 2;
        ctx2d.strokeRect(s.x + 1, s.y + 1, s.w - 2, s.h - 2);
        ctx2d.fillStyle = '#6d2b11';
        ctx2d.fillRect(s.x, s.y + Math.floor(s.h / 2), s.w, 2);
        for (let bx = s.x + 32; bx < s.x + s.w; bx += 32) {
          ctx2d.fillRect(bx, s.y, 2, s.h);
        }
      } else if (s.kind === 'stone') {
        ctx2d.fillStyle = '#8b6f5c';
        ctx2d.fillRect(s.x, s.y, s.w, s.h);
        ctx2d.fillStyle = '#b49a86';
        ctx2d.fillRect(s.x, s.y, s.w, 4);
        ctx2d.strokeStyle = '#4e3c30';
        ctx2d.lineWidth = 2;
        ctx2d.strokeRect(s.x + 1, s.y + 1, s.w - 2, s.h - 2);
      } else if (s.kind === 'pipe') {
        ctx2d.fillStyle = '#1f9e36';
        ctx2d.fillRect(s.x + 4, s.y + 18, s.w - 8, s.h - 18);
        ctx2d.fillStyle = '#4cd964';
        ctx2d.fillRect(s.x + 9, s.y + 18, 9, s.h - 18);
        ctx2d.fillStyle = '#167527';
        ctx2d.fillRect(s.x + s.w - 13, s.y + 18, 9, s.h - 18);
        // Pipe lip
        ctx2d.fillStyle = '#25b53f';
        ctx2d.fillRect(s.x - 4, s.y, s.w + 8, 20);
        ctx2d.fillStyle = '#62eb78';
        ctx2d.fillRect(s.x + 3, s.y + 2, 10, 16);
        ctx2d.strokeStyle = '#0f4f1a';
        ctx2d.lineWidth = 2;
        ctx2d.strokeRect(s.x - 4, s.y, s.w + 8, 20);
        ctx2d.strokeRect(s.x + 4, s.y + 20, s.w - 8, s.h - 20);
      }
    }

    // Draw ? blocks
    const animTime = mode === 'preview' ? time : 0;
    const pulse = mode === 'preview' ? 0.5 + 0.5 * Math.sin(animTime * 6) : 1;
    for (const qb of state.qblocks) {
      const qy = qb.y + qb.bumpOffset;
      ctx2d.fillStyle = qb.used ? '#8a6c52' : pulse > 0.5 ? '#f5b82e' : '#e69d18';
      ctx2d.fillRect(qb.x, qy, qb.size, qb.size);
      ctx2d.strokeStyle = '#5a3914';
      ctx2d.lineWidth = 2;
      ctx2d.strokeRect(qb.x + 1, qy + 1, qb.size - 2, qb.size - 2);
      if (!qb.used) {
        ctx2d.fillStyle = '#fff8dc';
        ctx2d.font = 'bold 20px monospace';
        ctx2d.textAlign = 'center';
        ctx2d.fillText('?', qb.x + qb.size / 2, qy + 23);
      }
    }

    // Draw coins
    const coinSpin = Math.max(0.25, Math.abs(Math.cos(animTime * 5)));
    for (const c of state.coins) {
      if (c.collected) continue;
      ctx2d.save();
      ctx2d.translate(c.x, c.y + Math.sin(animTime * 4 + c.x * 0.05) * (mode === 'preview' ? 3 : 0));
      ctx2d.scale(coinSpin, 1);
      ctx2d.fillStyle = '#ffd93d';
      ctx2d.beginPath();
      ctx2d.arc(0, 0, 10, 0, Math.PI * 2);
      ctx2d.fill();
      ctx2d.strokeStyle = '#b88200';
      ctx2d.lineWidth = 2;
      ctx2d.stroke();
      ctx2d.fillStyle = '#fff5b5';
      ctx2d.fillRect(-2, -5, 4, 10);
      ctx2d.restore();
    }

    // Draw mushrooms
    for (const m of state.mushrooms) {
      if (!m.active) continue;
      ctx2d.fillStyle = '#ffe4b5';
      ctx2d.fillRect(m.x + 5, m.y + 12, 14, 12);
      ctx2d.fillStyle = '#e52521';
      ctx2d.beginPath();
      ctx2d.arc(m.x + 12, m.y + 12, 12, Math.PI, 0);
      ctx2d.fill();
      ctx2d.fillStyle = '#ffffff';
      ctx2d.beginPath();
      ctx2d.arc(m.x + 8, m.y + 7, 3, 0, Math.PI * 2);
      ctx2d.arc(m.x + 16, m.y + 7, 3, 0, Math.PI * 2);
      ctx2d.fill();
    }

    // Draw enemies
    for (const e of state.enemies) {
      if (!e.alive && e.squishTimer <= 0) continue;
      const eh = e.alive ? e.h : 10;
      const ey = e.alive ? e.y : e.y + e.h - 10;
      ctx2d.fillStyle = '#8d4b24';
      ctx2d.beginPath();
      ctx2d.roundRect(e.x, ey, e.w, eh, 6);
      ctx2d.fill();
      if (e.alive) {
        ctx2d.fillStyle = '#ffffff';
        ctx2d.fillRect(e.x + 6, ey + 7, 5, 6);
        ctx2d.fillRect(e.x + 17, ey + 7, 5, 6);
        ctx2d.fillStyle = '#1b110d';
        ctx2d.fillRect(e.x + 8, ey + 9, 2, 4);
        ctx2d.fillRect(e.x + 18, ey + 9, 2, 4);
        const step = mode === 'preview' ? (Math.sin(animTime * 12) > 0 ? 1 : -1) : 0;
        ctx2d.fillRect(e.x + 3 + step, ey + eh - 4, 8, 4);
        ctx2d.fillRect(e.x + 17 - step, ey + eh - 4, 8, 4);
      }
    }

    // Draw flagpole + little castle
    if (state.goal) {
      const g = state.goal;
      ctx2d.fillStyle = '#e8eef5';
      ctx2d.fillRect(g.x, g.y, 6, g.height);
      ctx2d.fillStyle = '#ffd93d';
      ctx2d.beginPath();
      ctx2d.arc(g.x + 3, g.y, 7, 0, Math.PI * 2);
      ctx2d.fill();
      // Pennant flag
      const flagY = state.status === 'won' ? g.y + g.height - 40 : g.y + 12;
      ctx2d.fillStyle = '#2ecc71';
      ctx2d.beginPath();
      ctx2d.moveTo(g.x, flagY);
      ctx2d.lineTo(g.x - 36, flagY + 12);
      ctx2d.lineTo(g.x, flagY + 24);
      ctx2d.closePath();
      ctx2d.fill();
      // Mini brick castle beyond flagpole
      const cx = g.x + 76;
      const cy = g.y + g.height - 92;
      ctx2d.fillStyle = '#b94e28';
      ctx2d.fillRect(cx, cy, 92, 92);
      for (let b = 0; b < 4; b += 1) {
        ctx2d.fillRect(cx + b * 24, cy - 12, 16, 12);
      }
      ctx2d.fillStyle = '#1d1310';
      ctx2d.beginPath();
      ctx2d.arc(cx + 46, cy + 92, 18, Math.PI, 0);
      ctx2d.fill();
    }

    // Draw player
    drawHero(ctx2d, state);

    // Draw particles & score popups
    for (const p of state.particles) {
      ctx2d.globalAlpha = Math.max(0, Math.min(1, p.life * 1.5));
      if (p.text) {
        ctx2d.fillStyle = '#ffffff';
        ctx2d.font = 'bold 13px monospace';
        ctx2d.textAlign = 'center';
        ctx2d.fillText(p.text, p.x, p.y);
      } else {
        ctx2d.fillStyle = p.color;
        ctx2d.fillRect(p.x - 3, p.y - 3, 6, 6);
      }
    }
    ctx2d.globalAlpha = 1;
    ctx2d.restore();

    // Retro HUD overlay (Preview / Play mode only — Design mode stays clean for level editing!)
    if (mode === 'preview') {
      ctx2d.fillStyle = 'rgba(14, 18, 28, 0.58)';
      ctx2d.beginPath();
      ctx2d.roundRect(viewW / 2 - 142, 48, 284, 24, 12);
      ctx2d.fill();
      ctx2d.fillStyle = '#ffffff';
      ctx2d.font = 'bold 10.5px monospace';
      ctx2d.textAlign = 'center';
      ctx2d.fillText(
        `SCORE ${String(state.score).padStart(5, '0')} · COINS ×${state.coinsCollected} · ←→ SPACE R`,
        viewW / 2,
        64,
      );

      if (state.status === 'won') {
        ctx2d.fillStyle = 'rgba(16, 20, 32, 0.82)';
        ctx2d.beginPath();
        ctx2d.roundRect(viewW / 2 - 150, VIRTUAL_H / 2 - 44, 300, 88, 14);
        ctx2d.fill();
        ctx2d.fillStyle = '#ffd93d';
        ctx2d.font = 'bold 22px monospace';
        ctx2d.fillText('STAGE CLEAR!', viewW / 2, VIRTUAL_H / 2 - 6);
        ctx2d.fillStyle = '#e5ebf5';
        ctx2d.font = '13px monospace';
        ctx2d.fillText('Press R to play again', viewW / 2, VIRTUAL_H / 2 + 22);
      }
    }

    ctx2d.restore();
  },
  snapshot(state) {
    return {
      px: state.px,
      py: state.py,
      big: state.big,
      score: state.score,
      coinsCollected: state.coinsCollected,
    };
  },
  restore(saved, state) {
    if (!saved || typeof saved !== 'object') return;
    const prev = saved as Partial<PlatformerState>;
    if (typeof prev.px === 'number') state.px = prev.px;
    if (typeof prev.py === 'number') state.py = prev.py;
    if (typeof prev.big === 'boolean') state.big = prev.big;
    if (typeof prev.score === 'number') state.score = prev.score;
    if (typeof prev.coinsCollected === 'number') state.coinsCollected = prev.coinsCollected;
  },
  dispose(state) {
    state.cleanupKeys?.();
    state.cleanupKeys = null;
  },
});

export default plugin;

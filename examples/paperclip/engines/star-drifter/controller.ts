import type {
  WebEngineController,
  WebEngineInput,
  WebEngineScene,
  WebEngineViewport,
} from '@dotwork/engine-kit';
import {
  ARENA_H,
  ARENA_W,
  syncStarDrifterBlueprint,
  type BeaconKind,
  type DroneTier,
  type LiveAsteroid,
  type LiveDrone,
  type StarDrifterBlueprint,
  type StarDrifterRuntime,
} from './model.ts';

function droneMaxHp(tier: DroneTier, wave: number): number {
  if (tier === 'boss') return 26 + wave * 6;
  if (tier === 'striker') return 4 + Math.floor(wave / 2);
  return 2;
}

function playSynth(
  rt: StarDrifterRuntime,
  f0: number,
  f1: number,
  dur: number,
  type: OscillatorType = 'triangle',
  gain = 0.05,
): void {
  if (typeof window === 'undefined') return;
  try {
    const AC =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AC) return;
    if (!rt.audioCtx) rt.audioCtx = new AC();
    if (rt.audioCtx.state === 'suspended') void rt.audioCtx.resume();
    const now = rt.audioCtx.currentTime;
    const osc = rt.audioCtx.createOscillator();
    const g = rt.audioCtx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(f0, now);
    osc.frequency.exponentialRampToValueAtTime(Math.max(40, f1), now + dur);
    g.gain.setValueAtTime(gain, now);
    g.gain.exponentialRampToValueAtTime(0.001, now + dur);
    osc.connect(g);
    g.connect(rt.audioCtx.destination);
    osc.start(now);
    osc.stop(now + dur);
  } catch {
    // Ignore audio errors in headless environments
  }
}

function emitTelemetry(rt: StarDrifterRuntime, force = false): void {
  if (typeof window === 'undefined') return;
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  if (!force && now - rt.lastTelemetryAt < 120) return;
  rt.lastTelemetryAt = now;
  try {
    window.dispatchEvent(
      new CustomEvent('dotwork:arcade-telemetry', {
        detail: {
          score: rt.score,
          highScore: rt.highScore,
          wave: rt.wave,
          combo: rt.combo,
          hull: rt.hull,
          maxHull: rt.maxHull,
          novaCharge: Math.round(rt.novaCharge),
          status: rt.status,
          missionId: rt.missionId,
        },
      }),
    );
  } catch {
    // Ignore
  }
}

function spawnBurst(
  rt: StarDrifterRuntime,
  x: number,
  y: number,
  color: string,
  count: number,
  text?: string,
): void {
  for (let i = 0; i < count; i += 1) {
    const angle = (Math.PI * 2 * i) / count + (i % 3) * 0.21;
    const speed = 60 + ((i * 37) % 140);
    rt.sparks.push({
      x,
      y,
      vx: Math.cos(angle) * speed,
      vy: Math.sin(angle) * speed,
      life: 0.45 + (i % 4) * 0.08,
      maxLife: 0.7,
      color,
      size: 2.5 + (i % 3),
    });
  }
  rt.rings.push({ x, y, radius: 6, maxRadius: 42, life: 0.35, color });
  if (text) {
    rt.sparks.push({
      x,
      y: y - 10,
      vx: 0,
      vy: -52,
      life: 0.85,
      maxLife: 0.85,
      color: '#ffffff',
      size: 12,
      text,
    });
  }
}

function spawnWave(rt: StarDrifterRuntime, bp: StarDrifterBlueprint, wave: number): void {
  rt.wave = wave;
  rt.waveBannerTimer = 1.8;

  if (wave === 1 && rt.missionId === 'nebula') {
    rt.asteroids = bp.asteroids.map((a, idx) => ({
      id: a.id,
      x: a.x,
      y: a.y,
      vx: ((idx % 2 === 0 ? 1 : -1) * (24 + idx * 9)) * bp.difficulty,
      vy: (18 + (idx % 3) * 10) * bp.difficulty,
      radius: a.radius,
      rot: idx * 0.8,
      rotSpeed: idx % 2 === 0 ? 0.9 : -1.1,
      hp: Math.max(1, Math.round(a.radius / 12)),
    }));
    rt.drones = bp.drones.map((d, idx) => ({
      id: d.id,
      x: d.x,
      y: d.y,
      vx: (idx % 2 === 0 ? 64 : -64) * bp.difficulty,
      vy: 14,
      tier: d.tier,
      hp: droneMaxHp(d.tier, wave),
      maxHp: droneMaxHp(d.tier, wave),
      fireCooldown: 1.0 + idx * 0.35,
      phase: idx * 1.4,
    }));
    rt.beacons = bp.beacons.map((b) => ({
      x: b.x,
      y: b.y,
      vy: 16,
      kind: b.kind,
      life: 14,
    }));
    return;
  }

  const isBossWave = rt.missionId === 'boss' || wave % 3 === 0;
  const rockCount = rt.missionId === 'asteroids' ? 6 + wave * 2 : 3 + wave;
  const asteroids: LiveAsteroid[] = [];
  for (let i = 0; i < rockCount; i += 1) {
    const r = 18 + ((i * 7) % 16);
    asteroids.push({
      id: `w${wave}-rock-${i}`,
      x: 60 + ((i * 127) % (ARENA_W - 120)),
      y: 42 + ((i * 43) % 120),
      vx: (i % 2 === 0 ? 1 : -1) * (28 + (i % 4) * 14) * bp.difficulty,
      vy: (24 + (i % 3) * 14) * bp.difficulty,
      radius: r,
      rot: i * 0.6,
      rotSpeed: i % 2 === 0 ? 1.2 : -1.0,
      hp: Math.max(1, Math.round(r / 12)),
    });
  }
  rt.asteroids = asteroids;

  const drones: LiveDrone[] = [];
  if (isBossWave) {
    drones.push({
      id: `w${wave}-boss`,
      x: ARENA_W / 2,
      y: 92,
      vx: 76 * bp.difficulty,
      vy: 0,
      tier: 'boss',
      hp: droneMaxHp('boss', wave),
      maxHp: droneMaxHp('boss', wave),
      fireCooldown: 0.9,
      phase: 0,
    });
  }
  const droneCount = isBossWave ? 2 : Math.min(8, 2 + wave);
  for (let i = 0; i < droneCount; i += 1) {
    const tier: DroneTier = i % 3 === 0 ? 'striker' : 'scout';
    drones.push({
      id: `w${wave}-drone-${i}`,
      x: 90 + ((i * 150) % (ARENA_W - 180)),
      y: 64 + (i % 2) * 52,
      vx: (i % 2 === 0 ? 74 : -74) * bp.difficulty,
      vy: 14,
      tier,
      hp: droneMaxHp(tier, wave),
      maxHp: droneMaxHp(tier, wave),
      fireCooldown: 0.9 + i * 0.28,
      phase: i * 1.1,
    });
  }
  rt.drones = drones;
}

function buildFreshRuntime(bp: StarDrifterBlueprint, prevHighScore = 0): StarDrifterRuntime {
  const rt: StarDrifterRuntime = {
    x: bp.shipX,
    y: bp.shipY,
    vx: 0,
    vy: 0,
    hull: 5,
    maxHull: 5,
    shieldTimer: 2.0,
    tripleTimer: 0,
    dashTimer: 0,
    dashCooldown: 0,
    novaCharge: 50,
    fireCooldown: 0,
    invulnTimer: 0,
    shakeTimer: 0,
    wave: 1,
    waveBannerTimer: 1.6,
    score: 0,
    highScore: prevHighScore,
    combo: 1,
    comboTimer: 0,
    status: 'playing',
    hullColorOverride: null,
    speedMultiplier: 1.0,
    fireRateMultiplier: 1.0,
    missionId: 'nebula',
    shakeEnabled: true,
    bullets: [],
    asteroids: [],
    drones: [],
    beacons: [],
    sparks: [],
    rings: [],
    audioCtx: null,
    lastTelemetryAt: 0,
    cleanupConfigListener: null,
  };
  spawnWave(rt, bp, 1);
  return rt;
}

function resetRuntimeInPlace(rt: StarDrifterRuntime, bp: StarDrifterBlueprint): void {
  const keepAudio = rt.audioCtx;
  const keepHigh = Math.max(rt.highScore, rt.score);
  const keepHullColor = rt.hullColorOverride;
  const keepSpeed = rt.speedMultiplier;
  const keepFire = rt.fireRateMultiplier;
  const keepMission = rt.missionId;
  const keepShake = rt.shakeEnabled;
  const keepCleanup = rt.cleanupConfigListener;

  const fresh = buildFreshRuntime(bp, keepHigh);
  Object.assign(rt, fresh);
  rt.audioCtx = keepAudio;
  rt.hullColorOverride = keepHullColor;
  rt.speedMultiplier = keepSpeed;
  rt.fireRateMultiplier = keepFire;
  rt.missionId = keepMission;
  rt.shakeEnabled = keepShake;
  rt.cleanupConfigListener = keepCleanup;
  spawnWave(rt, bp, 1);
  emitTelemetry(rt, true);
}

function maybeDropBeacon(rt: StarDrifterRuntime, x: number, y: number, seed: number): void {
  if (seed % 4 !== 0) return;
  const kinds: BeaconKind[] = ['triple', 'shield', 'nova'];
  rt.beacons.push({
    x,
    y,
    vy: 38,
    kind: kinds[seed % kinds.length]!,
    life: 11,
  });
}

function damageShip(rt: StarDrifterRuntime): void {
  if (rt.invulnTimer > 0 || rt.dashTimer > 0 || rt.status === 'gameover') return;
  if (rt.shieldTimer > 0) {
    rt.shieldTimer = 0;
    rt.invulnTimer = 0.85;
    rt.rings.push({ x: rt.x, y: rt.y, radius: 14, maxRadius: 68, life: 0.4, color: '#52ffd8' });
    playSynth(rt, 520, 180, 0.2, 'sine', 0.06);
    emitTelemetry(rt, true);
    return;
  }
  rt.hull = Math.max(0, rt.hull - 1);
  rt.invulnTimer = 1.25;
  rt.combo = 1;
  rt.comboTimer = 0;
  if (rt.shakeEnabled) rt.shakeTimer = 0.28;
  spawnBurst(rt, rt.x, rt.y, '#ff5c7a', 12);
  playSynth(rt, 240, 68, 0.26, 'sawtooth', 0.07);
  if (rt.hull <= 0) {
    rt.status = 'gameover';
    rt.highScore = Math.max(rt.highScore, rt.score);
    spawnBurst(rt, rt.x, rt.y, '#ffd93d', 22, 'HULL BREACHED');
  }
  emitTelemetry(rt, true);
}

export const starDrifterController: WebEngineController<StarDrifterBlueprint, StarDrifterRuntime> = {
  create(scene, bp) {
    syncStarDrifterBlueprint(scene, bp);
    const rt = buildFreshRuntime(bp);

    if (typeof window !== 'undefined') {
      const onConfig = (ev: Event) => {
        const detail = (ev as CustomEvent<Record<string, unknown>>).detail;
        if (!detail || typeof detail !== 'object') return;
        if (typeof detail.hullColor === 'string') rt.hullColorOverride = detail.hullColor;
        if (typeof detail.speedMultiplier === 'number') rt.speedMultiplier = detail.speedMultiplier;
        if (typeof detail.fireRateMultiplier === 'number') rt.fireRateMultiplier = detail.fireRateMultiplier;
        if (typeof detail.shakeEnabled === 'boolean') rt.shakeEnabled = detail.shakeEnabled;
        if (typeof detail.missionId === 'string' && detail.missionId !== rt.missionId) {
          rt.missionId = detail.missionId;
          resetRuntimeInPlace(rt, bp);
        }
        if (detail.action === 'reset') {
          resetRuntimeInPlace(rt, bp);
        } else if (detail.action === 'nova' && rt.novaCharge >= 100 && rt.status === 'playing') {
          rt.novaCharge = 0;
          rt.rings.push({ x: rt.x, y: rt.y, radius: 18, maxRadius: 340, life: 0.55, color: '#a78bfa' });
          for (const d of rt.drones) d.hp -= 12;
          for (const a of rt.asteroids) a.hp -= 6;
          rt.bullets = rt.bullets.filter((b) => b.friendly);
          playSynth(rt, 180, 740, 0.35, 'sawtooth', 0.07);
          emitTelemetry(rt, true);
        }
      };
      window.addEventListener('dotwork:arcade-config', onConfig);
      rt.cleanupConfigListener = () => {
        window.removeEventListener('dotwork:arcade-config', onConfig);
      };
    }

    emitTelemetry(rt, true);
    return rt;
  },

  onSceneUpdate(rt, scene, bp) {
    syncStarDrifterBlueprint(scene, bp);
    if (rt.wave === 1 && rt.score === 0 && rt.missionId === 'nebula') {
      rt.x = bp.shipX;
      rt.y = bp.shipY;
    }
  },

  step(
    rt: StarDrifterRuntime,
    _scene: WebEngineScene,
    bp: StarDrifterBlueprint,
    dt: number,
    input: WebEngineInput,
    _viewport: WebEngineViewport,
  ) {
    const stepDt = Math.min(0.033, Math.max(0.001, dt));

    if (input.justPressed.has('KeyR')) {
      resetRuntimeInPlace(rt, bp);
      return;
    }

    // Update particles & shockwave rings even on gameover
    for (let i = rt.sparks.length - 1; i >= 0; i -= 1) {
      const s = rt.sparks[i]!;
      s.x += s.vx * stepDt;
      s.y += s.vy * stepDt;
      s.life -= stepDt;
      if (s.life <= 0) rt.sparks.splice(i, 1);
    }
    for (let i = rt.rings.length - 1; i >= 0; i -= 1) {
      const ring = rt.rings[i]!;
      ring.radius += (ring.maxRadius - ring.radius) * Math.min(1, 9 * stepDt);
      ring.life -= stepDt;
      if (ring.life <= 0) rt.rings.splice(i, 1);
    }

    if (rt.shakeTimer > 0) rt.shakeTimer = Math.max(0, rt.shakeTimer - stepDt);
    if (rt.waveBannerTimer > 0) rt.waveBannerTimer = Math.max(0, rt.waveBannerTimer - stepDt);

    if (rt.status === 'gameover') {
      if (input.justPressed.has('Space') || input.justPressed.has('Enter')) {
        resetRuntimeInPlace(rt, bp);
      }
      return;
    }

    if (rt.invulnTimer > 0) rt.invulnTimer = Math.max(0, rt.invulnTimer - stepDt);
    if (rt.shieldTimer > 0) rt.shieldTimer = Math.max(0, rt.shieldTimer - stepDt);
    if (rt.tripleTimer > 0) rt.tripleTimer = Math.max(0, rt.tripleTimer - stepDt);
    if (rt.dashTimer > 0) rt.dashTimer = Math.max(0, rt.dashTimer - stepDt);
    if (rt.dashCooldown > 0) rt.dashCooldown = Math.max(0, rt.dashCooldown - stepDt);
    if (rt.fireCooldown > 0) rt.fireCooldown = Math.max(0, rt.fireCooldown - stepDt);
    if (rt.comboTimer > 0) {
      rt.comboTimer = Math.max(0, rt.comboTimer - stepDt);
      if (rt.comboTimer === 0) rt.combo = 1;
    }

    // Ship 8-way thrust
    const moveX =
      (input.keys.has('ArrowRight') || input.keys.has('KeyD') ? 1 : 0) -
      (input.keys.has('ArrowLeft') || input.keys.has('KeyA') ? 1 : 0);
    const moveY =
      (input.keys.has('ArrowDown') || input.keys.has('KeyS') ? 1 : 0) -
      (input.keys.has('ArrowUp') || input.keys.has('KeyW') ? 1 : 0);

    if ((input.justPressed.has('ShiftLeft') || input.justPressed.has('ShiftRight')) && rt.dashCooldown <= 0) {
      rt.dashTimer = 0.18;
      rt.dashCooldown = 1.1;
      rt.rings.push({ x: rt.x, y: rt.y, radius: 8, maxRadius: 48, life: 0.28, color: '#52ffd8' });
      playSynth(rt, 360, 880, 0.12, 'sine', 0.05);
    }

    if (input.justPressed.has('KeyE') && rt.novaCharge >= 100) {
      rt.novaCharge = 0;
      rt.rings.push({ x: rt.x, y: rt.y, radius: 18, maxRadius: 340, life: 0.55, color: '#a78bfa' });
      for (const d of rt.drones) d.hp -= 12;
      for (const a of rt.asteroids) a.hp -= 6;
      rt.bullets = rt.bullets.filter((b) => b.friendly);
      if (rt.shakeEnabled) rt.shakeTimer = 0.25;
      playSynth(rt, 180, 740, 0.35, 'sawtooth', 0.07);
    }

    const len = Math.hypot(moveX, moveY) || 1;
    const speed = bp.shipSpeed * rt.speedMultiplier * (rt.dashTimer > 0 ? 2.15 : 1.0);
    const targetVx = (moveX / len) * speed;
    const targetVy = (moveY / len) * speed;
    rt.vx += (targetVx - rt.vx) * Math.min(1, 14 * stepDt);
    rt.vy += (targetVy - rt.vy) * Math.min(1, 14 * stepDt);
    rt.x = Math.max(22, Math.min(ARENA_W - 22, rt.x + rt.vx * stepDt));
    rt.y = Math.max(28, Math.min(ARENA_H - 24, rt.y + rt.vy * stepDt));

    // Fire plasma cannon (Space held or tapped)
    const firing = input.keys.has('Space') || input.justPressed.has('Space');
    if (firing && rt.fireCooldown <= 0) {
      const rate = Math.max(2, bp.fireRate * rt.fireRateMultiplier);
      rt.fireCooldown = 1 / rate;
      const color = rt.hullColorOverride ?? bp.hullColor;
      rt.bullets.push({ x: rt.x, y: rt.y - 16, vx: 0, vy: -560, friendly: true, color, radius: 3.5 });
      if (rt.tripleTimer > 0) {
        rt.bullets.push({ x: rt.x - 10, y: rt.y - 10, vx: -110, vy: -540, friendly: true, color: '#ffd93d', radius: 3 });
        rt.bullets.push({ x: rt.x + 10, y: rt.y - 10, vx: 110, vy: -540, friendly: true, color: '#ffd93d', radius: 3 });
      }
      playSynth(rt, 760, 320, 0.065, 'square', 0.032);
    }

    // Move bullets
    for (let i = rt.bullets.length - 1; i >= 0; i -= 1) {
      const b = rt.bullets[i]!;
      b.x += b.vx * stepDt;
      b.y += b.vy * stepDt;
      if (b.x < -20 || b.x > ARENA_W + 20 || b.y < -20 || b.y > ARENA_H + 20) {
        rt.bullets.splice(i, 1);
        continue;
      }
      if (!b.friendly && Math.hypot(b.x - rt.x, b.y - rt.y) < 16 + b.radius) {
        rt.bullets.splice(i, 1);
        damageShip(rt);
      }
    }

    // Update beacons
    for (let i = rt.beacons.length - 1; i >= 0; i -= 1) {
      const bc = rt.beacons[i]!;
      bc.y += bc.vy * stepDt;
      bc.life -= stepDt;
      if (Math.hypot(bc.x - rt.x, bc.y - rt.y) < 26) {
        rt.beacons.splice(i, 1);
        if (bc.kind === 'triple') {
          rt.tripleTimer = 9.0;
          spawnBurst(rt, rt.x, rt.y, '#ffd93d', 10, 'TRIPLE SHOT!');
        } else if (bc.kind === 'shield') {
          rt.shieldTimer = 10.0;
          rt.hull = Math.min(rt.maxHull, rt.hull + 1);
          spawnBurst(rt, rt.x, rt.y, '#52ffd8', 10, 'SHIELD UP!');
        } else {
          rt.novaCharge = 100;
          spawnBurst(rt, rt.x, rt.y, '#a78bfa', 10, 'NOVA READY [E]');
        }
        rt.score += 150 * rt.combo;
        playSynth(rt, 440, 1046, 0.22, 'triangle', 0.06);
        emitTelemetry(rt, true);
        continue;
      }
      if (bc.life <= 0 || bc.y > ARENA_H + 24) rt.beacons.splice(i, 1);
    }

    // Update asteroids & bullet hits
    for (let i = rt.asteroids.length - 1; i >= 0; i -= 1) {
      const a = rt.asteroids[i]!;
      a.x += a.vx * stepDt;
      a.y += a.vy * stepDt;
      a.rot += a.rotSpeed * stepDt;
      if (a.x < -a.radius) a.x = ARENA_W + a.radius;
      if (a.x > ARENA_W + a.radius) a.x = -a.radius;
      if (a.y < -a.radius) a.y = ARENA_H + a.radius;
      if (a.y > ARENA_H + a.radius) a.y = -a.radius;

      for (let bi = rt.bullets.length - 1; bi >= 0; bi -= 1) {
        const b = rt.bullets[bi]!;
        if (!b.friendly) continue;
        if (Math.hypot(b.x - a.x, b.y - a.y) < a.radius + b.radius) {
          rt.bullets.splice(bi, 1);
          a.hp -= 1;
          rt.sparks.push({ x: b.x, y: b.y, vx: (bi % 2 ? 45 : -45), vy: -40, life: 0.2, maxLife: 0.2, color: '#ffd93d', size: 3 });
          break;
        }
      }

      if (a.hp <= 0) {
        rt.asteroids.splice(i, 1);
        rt.combo = Math.min(8, rt.combo + 1);
        rt.comboTimer = 3.2;
        const pts = 100 * rt.combo;
        rt.score += pts;
        rt.highScore = Math.max(rt.highScore, rt.score);
        rt.novaCharge = Math.min(100, rt.novaCharge + 8);
        spawnBurst(rt, a.x, a.y, '#f59e0b', 10, `+${pts}`);
        playSynth(rt, 180, 62, 0.16, 'sawtooth', 0.05);
        if (a.radius >= 24) {
          for (const dir of [-1, 1]) {
            rt.asteroids.push({
              id: `${a.id}-s${dir}`,
              x: a.x + dir * 10,
              y: a.y,
              vx: a.vx + dir * 55,
              vy: a.vy + 22,
              radius: Math.round(a.radius * 0.56),
              rot: a.rot,
              rotSpeed: -a.rotSpeed * 1.4,
              hp: 1,
            });
          }
        } else {
          maybeDropBeacon(rt, a.x, a.y, Math.round(rt.score / 100));
        }
        continue;
      }

      if (Math.hypot(a.x - rt.x, a.y - rt.y) < a.radius + 13) {
        damageShip(rt);
      }
    }

    // Update drones & bullet hits
    for (let i = rt.drones.length - 1; i >= 0; i -= 1) {
      const d = rt.drones[i]!;
      d.phase += stepDt * (d.tier === 'boss' ? 1.8 : 3.2);
      d.x += d.vx * stepDt;
      d.y += Math.sin(d.phase) * (d.tier === 'boss' ? 28 : 42) * stepDt;
      const margin = d.tier === 'boss' ? 68 : 26;
      if (d.x < margin) {
        d.x = margin;
        d.vx = Math.abs(d.vx);
      } else if (d.x > ARENA_W - margin) {
        d.x = ARENA_W - margin;
        d.vx = -Math.abs(d.vx);
      }
      d.y = Math.max(44, Math.min(ARENA_H * 0.62, d.y));

      d.fireCooldown -= stepDt;
      if (d.fireCooldown <= 0) {
        const dx = rt.x - d.x;
        const dy = rt.y - d.y;
        const dist = Math.hypot(dx, dy) || 1;
        if (d.tier === 'boss') {
          d.fireCooldown = Math.max(0.55, 1.15 / bp.difficulty);
          for (const spread of [-0.28, 0, 0.28]) {
            const baseAngle = Math.atan2(dy, dx) + spread;
            rt.bullets.push({
              x: d.x,
              y: d.y + 24,
              vx: Math.cos(baseAngle) * 240,
              vy: Math.sin(baseAngle) * 240,
              friendly: false,
              color: '#ff5c7a',
              radius: 4.5,
            });
          }
        } else {
          d.fireCooldown = (d.tier === 'striker' ? 1.35 : 1.95) / bp.difficulty;
          const boltSpd = d.tier === 'striker' ? 250 : 195;
          rt.bullets.push({
            x: d.x,
            y: d.y + 12,
            vx: (dx / dist) * boltSpd,
            vy: (dy / dist) * boltSpd,
            friendly: false,
            color: d.tier === 'striker' ? '#fb7185' : '#f43f5e',
            radius: 3.5,
          });
        }
      }

      const hitR = d.tier === 'boss' ? 38 : d.tier === 'striker' ? 18 : 15;
      for (let bi = rt.bullets.length - 1; bi >= 0; bi -= 1) {
        const b = rt.bullets[bi]!;
        if (!b.friendly) continue;
        if (Math.hypot(b.x - d.x, b.y - d.y) < hitR + b.radius) {
          rt.bullets.splice(bi, 1);
          d.hp -= 1;
          rt.sparks.push({ x: b.x, y: b.y, vx: 0, vy: 30, life: 0.18, maxLife: 0.18, color: '#ffffff', size: 3 });
          break;
        }
      }

      if (d.hp <= 0) {
        rt.drones.splice(i, 1);
        rt.combo = Math.min(8, rt.combo + 1);
        rt.comboTimer = 3.5;
        const basePts = d.tier === 'boss' ? 1500 : d.tier === 'striker' ? 300 : 180;
        const pts = basePts * rt.combo;
        rt.score += pts;
        rt.highScore = Math.max(rt.highScore, rt.score);
        rt.novaCharge = Math.min(100, rt.novaCharge + (d.tier === 'boss' ? 40 : 14));
        if (rt.shakeEnabled) rt.shakeTimer = d.tier === 'boss' ? 0.36 : 0.12;
        spawnBurst(rt, d.x, d.y, d.tier === 'boss' ? '#a78bfa' : '#ff5c7a', d.tier === 'boss' ? 24 : 12, `+${pts}`);
        playSynth(rt, d.tier === 'boss' ? 140 : 280, 52, d.tier === 'boss' ? 0.38 : 0.18, 'sawtooth', 0.065);
        maybeDropBeacon(rt, d.x, d.y, Math.round(rt.score / 50));
        continue;
      }

      if (Math.hypot(d.x - rt.x, d.y - rt.y) < hitR + 12) {
        damageShip(rt);
      }
    }

    // Advance wave when arena cleared
    if (rt.asteroids.length === 0 && rt.drones.length === 0) {
      rt.score += 500 * rt.wave;
      rt.highScore = Math.max(rt.highScore, rt.score);
      playSynth(rt, 440, 880, 0.28, 'triangle', 0.065);
      spawnWave(rt, bp, rt.wave + 1);
      emitTelemetry(rt, true);
    }

    emitTelemetry(rt, false);
  },

  dispose(rt) {
    rt.cleanupConfigListener?.();
    rt.cleanupConfigListener = null;
    if (rt.audioCtx && typeof rt.audioCtx.close === 'function') {
      void rt.audioCtx.close().catch(() => {});
    }
    rt.audioCtx = null;
  },
};

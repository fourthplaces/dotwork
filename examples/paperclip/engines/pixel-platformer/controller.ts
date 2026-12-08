import type {
  WebEngineController,
  WebEngineInput,
  WebEngineScene,
  WebEngineViewport,
} from '@dotwork/engine-kit';
import {
  ENTITY_DEFAULTS,
  syncBlueprintFromScene,
  VIRTUAL_H,
  type PlatformerBlueprint,
  type PlatformerRuntime,
} from './model.ts';

function createRuntimeFromBlueprint(bp: PlatformerBlueprint): PlatformerRuntime {
  return {
    px: bp.spawnX,
    py: bp.spawnY,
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
    score: 0,
    coinsCollected: 0,
    cameraX: 0,
    qblocks: bp.qblocks.map((q) => ({ ...q, used: false, bumpOffset: 0 })),
    enemies: bp.enemies.map((e) => ({
      id: e.id,
      x: e.x,
      y: e.y,
      w: e.w,
      h: e.h,
      vx: -e.speed,
      patrolMin: e.patrolMin,
      patrolMax: e.patrolMax,
      alive: true,
      squishTimer: 0,
    })),
    coins: bp.coins.map((c) => ({ ...c, collected: false })),
    mushrooms: [],
    particles: [],
    audioCtx: null,
  };
}

function resetRuntimeInPlace(rt: PlatformerRuntime, bp: PlatformerBlueprint): void {
  const fresh = createRuntimeFromBlueprint(bp);
  const prevAudio = rt.audioCtx;
  Object.assign(rt, fresh);
  rt.audioCtx = prevAudio;
}

function playTone(
  rt: PlatformerRuntime,
  freqStart: number,
  freqEnd: number,
  duration: number,
  type: OscillatorType = 'square',
  gainPeak = 0.06,
): void {
  if (typeof window === 'undefined') return;
  try {
    const AC =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AC) return;
    if (!rt.audioCtx) rt.audioCtx = new AC();
    if (rt.audioCtx.state === 'suspended') {
      void rt.audioCtx.resume();
    }
    const now = rt.audioCtx.currentTime;
    const osc = rt.audioCtx.createOscillator();
    const gain = rt.audioCtx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freqStart, now);
    osc.frequency.exponentialRampToValueAtTime(Math.max(40, freqEnd), now + duration);
    gain.gain.setValueAtTime(gainPeak, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + duration);
    osc.connect(gain);
    gain.connect(rt.audioCtx.destination);
    osc.start(now);
    osc.stop(now + duration);
  } catch {
    /* ignore audio errors in headless browsers */
  }
}

function overlaps(
  ax: number,
  ay: number,
  aw: number,
  ah: number,
  bx: number,
  by: number,
  bw: number,
  bh: number,
): boolean {
  return ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by;
}

function spawnParticles(
  rt: PlatformerRuntime,
  x: number,
  y: number,
  color: string,
  count: number,
  text?: string,
): void {
  for (let i = 0; i < count; i += 1) {
    const angle = (Math.PI * 2 * i) / count - Math.PI / 2;
    const speed = 70 + (i % 3) * 45;
    rt.particles.push({
      x,
      y,
      vx: Math.cos(angle) * speed,
      vy: Math.sin(angle) * speed - 90,
      life: 0.65,
      color,
    });
  }
  if (text) {
    rt.particles.push({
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

export const platformerController: WebEngineController<PlatformerBlueprint, PlatformerRuntime> = {
  create(scene, bp) {
    syncBlueprintFromScene(scene, bp);
    return createRuntimeFromBlueprint(bp);
  },

  onSceneUpdate(rt, scene, bp) {
    syncBlueprintFromScene(scene, bp);
    const prevQBlocks = new Map(rt.qblocks.map((q) => [q.id, q]));
    rt.qblocks = bp.qblocks.map((q) => {
      const prev = prevQBlocks.get(q.id);
      return {
        ...q,
        used: prev?.used ?? false,
        bumpOffset: prev?.bumpOffset ?? 0,
      };
    });

    // Preserve live patrol positions and velocities for surviving enemies during L1 scene edits!
    const prevEnemies = new Map(rt.enemies.map((e) => [e.id, e]));
    rt.enemies = bp.enemies.map((e) => {
      const prev = prevEnemies.get(e.id);
      if (prev) {
        const clampedX = Math.max(e.patrolMin, Math.min(e.patrolMax - e.w, prev.x));
        const dir = prev.vx >= 0 ? 1 : -1;
        return {
          ...prev,
          x: clampedX,
          y: e.y,
          vx: dir * e.speed,
          patrolMin: e.patrolMin,
          patrolMax: e.patrolMax,
        };
      }
      return {
        id: e.id,
        x: e.x,
        y: e.y,
        w: e.w,
        h: e.h,
        vx: -e.speed,
        patrolMin: e.patrolMin,
        patrolMax: e.patrolMax,
        alive: true,
        squishTimer: 0,
      };
    });

    const collectedIds = new Set(rt.coins.filter((c) => c.collected).map((c) => c.id));
    rt.coins = bp.coins.map((c) => ({ ...c, collected: collectedIds.has(c.id) }));
  },

  step(
    rt: PlatformerRuntime,
    _scene: WebEngineScene,
    bp: PlatformerBlueprint,
    dt: number,
    input: WebEngineInput,
    viewport: WebEngineViewport,
  ) {
    const stepDt = Math.min(0.033, Math.max(0.001, dt));
    const scale = Math.max(0.01, viewport.height / VIRTUAL_H);
    const viewW = Math.max(480, viewport.width / scale);
    const pw = ENTITY_DEFAULTS.player.w;
    const ph = rt.big ? ENTITY_DEFAULTS.player.bigH : ENTITY_DEFAULTS.player.h;

    if (input.justPressed.has('KeyR')) {
      resetRuntimeInPlace(rt, bp);
      return;
    }

    for (const q of rt.qblocks) {
      if (q.bumpOffset < 0) q.bumpOffset = Math.min(0, q.bumpOffset + 90 * stepDt);
    }
    for (let i = rt.particles.length - 1; i >= 0; i -= 1) {
      const p = rt.particles[i]!;
      p.x += p.vx * stepDt;
      p.y += p.vy * stepDt;
      if (!p.text) p.vy += 460 * stepDt;
      p.life -= stepDt;
      if (p.life <= 0) rt.particles.splice(i, 1);
    }

    if (rt.status === 'won') {
      if (bp.goal) {
        const targetY = bp.goal.y + bp.goal.height - ph;
        rt.py = Math.min(targetY, rt.py + 180 * stepDt);
      }
      return;
    }

    if (rt.invulnTimer > 0) rt.invulnTimer = Math.max(0, rt.invulnTimer - stepDt);

    const left = input.keys.has('ArrowLeft') || input.keys.has('KeyA');
    const right = input.keys.has('ArrowRight') || input.keys.has('KeyD');
    const jumpDown =
      input.keys.has('Space') || input.keys.has('ArrowUp') || input.keys.has('KeyW');
    const jumpJustPressed =
      input.justPressed.has('Space') ||
      input.justPressed.has('ArrowUp') ||
      input.justPressed.has('KeyW');

    const targetVx = (right ? 1 : 0) * bp.moveSpeed - (left ? 1 : 0) * bp.moveSpeed;
    const accel = rt.grounded ? 18 : 10;
    rt.vx += (targetVx - rt.vx) * Math.min(1, accel * stepDt);
    if (Math.abs(rt.vx) < 3 && targetVx === 0) rt.vx = 0;
    if (targetVx !== 0) rt.facing = targetVx > 0 ? 1 : -1;

    if (rt.grounded) rt.coyoteTimer = 0.11;
    else rt.coyoteTimer = Math.max(0, rt.coyoteTimer - stepDt);

    if (jumpJustPressed) rt.jumpBufferTimer = 0.14;
    else rt.jumpBufferTimer = Math.max(0, rt.jumpBufferTimer - stepDt);

    if (rt.jumpBufferTimer > 0 && rt.coyoteTimer > 0) {
      rt.vy = -bp.jumpVel;
      rt.grounded = false;
      rt.coyoteTimer = 0;
      rt.jumpBufferTimer = 0;
      playTone(rt, 280, 580, 0.13, 'square', 0.055);
    }
    if (!jumpDown && rt.vy < -220) {
      rt.vy *= 0.88;
    }

    rt.vy = Math.min(920, rt.vy + bp.gravity * stepDt);

    // Horizontal move & collide
    rt.px += rt.vx * stepDt;
    if (rt.px < 4) {
      rt.px = 4;
      rt.vx = 0;
    } else if (rt.px + pw > bp.worldWidth - 4) {
      rt.px = bp.worldWidth - 4 - pw;
      rt.vx = 0;
    }
    for (const s of bp.solids) {
      if (overlaps(rt.px, rt.py, pw, ph, s.x, s.y, s.w, s.h)) {
        if (rt.vx > 0) rt.px = s.x - pw;
        else if (rt.vx < 0) rt.px = s.x + s.w;
        rt.vx = 0;
      }
    }

    // Vertical move & collide
    rt.py += rt.vy * stepDt;
    rt.grounded = false;
    for (const s of bp.solids) {
      if (overlaps(rt.px, rt.py, pw, ph, s.x, s.y, s.w, s.h)) {
        if (rt.vy > 0) {
          rt.py = s.y - ph;
          rt.vy = 0;
          rt.grounded = true;
        } else if (rt.vy < 0) {
          rt.py = s.y + s.h;
          rt.vy = 0;
          if (s.kind === 'qblock') {
            const qb = rt.qblocks.find((q) => q.id === s.id);
            if (qb && !qb.used) {
              qb.used = true;
              qb.bumpOffset = -10;
              if (qb.reward === 'mushroom') {
                rt.mushrooms.push({ x: qb.x + 4, y: qb.y - 26, vx: 92, vy: -120, active: true });
                playTone(rt, 320, 740, 0.22, 'triangle', 0.08);
              } else {
                rt.score += 200;
                rt.coinsCollected += 1;
                spawnParticles(rt, qb.x + 16, qb.y - 8, '#ffd93d', 6, '+200');
                playTone(rt, 987, 1318, 0.14, 'square', 0.055);
              }
            } else {
              playTone(rt, 150, 110, 0.07, 'square', 0.04);
            }
          }
        }
      }
    }

    if (rt.grounded && Math.abs(rt.vx) > 15) {
      rt.walkPhase += Math.abs(rt.vx) * stepDt * 0.065;
    } else if (rt.grounded) {
      rt.walkPhase = 0;
    }

    // Fell into a pit -> respawn cleanly
    if (rt.py > VIRTUAL_H + 90) {
      playTone(rt, 340, 95, 0.28, 'sawtooth', 0.06);
      rt.px = bp.spawnX;
      rt.py = bp.spawnY;
      rt.vx = 0;
      rt.vy = 0;
      rt.big = false;
      rt.invulnTimer = 1.0;
      rt.cameraX = 0;
    }

    // Collect coins
    for (const c of rt.coins) {
      if (!c.collected && overlaps(rt.px, rt.py, pw, ph, c.x - 10, c.y - 10, 20, 20)) {
        c.collected = true;
        rt.score += 100;
        rt.coinsCollected += 1;
        spawnParticles(rt, c.x, c.y, '#ffd93d', 5, '+100');
        playTone(rt, 987, 1318, 0.12, 'square', 0.05);
      }
    }

    // Update power-up mushrooms
    for (const m of rt.mushrooms) {
      if (!m.active) continue;
      m.vy = Math.min(600, m.vy + bp.gravity * 0.75 * stepDt);
      m.x += m.vx * stepDt;
      for (const s of bp.solids) {
        if (overlaps(m.x, m.y, 24, 24, s.x, s.y, s.w, s.h)) {
          m.vx = -m.vx;
          m.x += m.vx * stepDt * 2;
        }
      }
      m.y += m.vy * stepDt;
      for (const s of bp.solids) {
        if (overlaps(m.x, m.y, 24, 24, s.x, s.y, s.w, s.h) && m.vy > 0) {
          m.y = s.y - 24;
          m.vy = 0;
        }
      }
      if (overlaps(rt.px, rt.py, pw, ph, m.x, m.y, 24, 24)) {
        m.active = false;
        if (!rt.big) {
          rt.py -= 14;
          rt.big = true;
        }
        rt.score += 1000;
        spawnParticles(rt, rt.px + 12, rt.py, '#ff6b6b', 10, 'SUPER!');
        playTone(rt, 392, 1046, 0.28, 'triangle', 0.08);
      }
    }

    // Update patrolling enemies
    for (const e of rt.enemies) {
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
      if (overlaps(rt.px, rt.py, pw, ph, e.x, e.y, e.w, e.h)) {
        const stomping = rt.vy > 0 && rt.py + ph - rt.vy * stepDt <= e.y + 14;
        if (stomping) {
          e.alive = false;
          e.squishTimer = 0.45;
          rt.vy = -380;
          rt.score += 200;
          spawnParticles(rt, e.x + 14, e.y + 10, '#c87d4b', 7, '+200');
          playTone(rt, 220, 480, 0.11, 'square', 0.06);
        } else if (rt.invulnTimer <= 0) {
          if (rt.big) {
            rt.big = false;
            rt.invulnTimer = 1.4;
            rt.vy = -260;
            playTone(rt, 420, 140, 0.22, 'sawtooth', 0.06);
          } else {
            playTone(rt, 340, 95, 0.28, 'sawtooth', 0.06);
            rt.px = bp.spawnX;
            rt.py = bp.spawnY;
            rt.vx = 0;
            rt.vy = 0;
            rt.invulnTimer = 1.0;
            rt.cameraX = 0;
          }
        }
      }
    }

    // Flagpole win condition
    if (bp.goal && overlaps(rt.px, rt.py, pw, ph, bp.goal.x - 8, bp.goal.y, 24, bp.goal.height)) {
      rt.status = 'won';
      rt.vx = 0;
      rt.vy = 0;
      rt.score += 2000;
      spawnParticles(rt, bp.goal.x, rt.py, '#ffd93d', 16, 'CLEAR! +2000');
      playTone(rt, 523, 1046, 0.38, 'triangle', 0.09);
    }

    // Smooth side-scrolling camera
    const targetCam = Math.max(0, Math.min(bp.worldWidth - viewW, rt.px - viewW * 0.36));
    rt.cameraX += (targetCam - rt.cameraX) * Math.min(1, 8 * stepDt);
  },

  dispose(rt) {
    if (rt.audioCtx && typeof rt.audioCtx.close === 'function') {
      void rt.audioCtx.close().catch(() => {});
    }
    rt.audioCtx = null;
  },
};

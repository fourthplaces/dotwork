import {
  defineWebEngine,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import { starDrifterController } from './controller.ts';
import {
  ARENA_H,
  ARENA_W,
  createInitialStarDrifterBlueprint,
  getNodeDefaultXY,
  num,
  parseBeaconKind,
  parseDroneTier,
  STAR_DRIFTER_DEFAULTS,
  syncStarDrifterBlueprint,
  type BeaconKind,
  type DroneTier,
  type StarDrifterBlueprint,
  type StarDrifterRuntime,
} from './model.ts';
import schema from './schema.json';

function drawAsteroid(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  rot: number,
): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(rot);
  ctx.beginPath();
  const sides = 7;
  for (let i = 0; i < sides; i += 1) {
    const a = (Math.PI * 2 * i) / sides;
    const rad = r * (0.82 + ((i * 19) % 5) * 0.055);
    const px = Math.cos(a) * rad;
    const py = Math.sin(a) * rad;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
  ctx.fillStyle = '#313956';
  ctx.fill();
  ctx.strokeStyle = '#7c8db8';
  ctx.lineWidth = 2;
  ctx.stroke();
  ctx.fillStyle = 'rgba(13, 18, 34, 0.55)';
  ctx.beginPath();
  ctx.arc(-r * 0.22, -r * 0.14, r * 0.24, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawDrone(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  tier: DroneTier,
  hpRatio: number,
  pulse: number,
): void {
  ctx.save();
  ctx.translate(x, y);
  if (tier === 'boss') {
    // Boss Dreadnought hull
    ctx.fillStyle = '#2d1b4e';
    ctx.strokeStyle = '#c084fc';
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    ctx.moveTo(0, -34);
    ctx.lineTo(54, -8);
    ctx.lineTo(42, 24);
    ctx.lineTo(0, 34);
    ctx.lineTo(-42, 24);
    ctx.lineTo(-54, -8);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    ctx.fillStyle = `rgba(244, 63, 94, ${0.7 + pulse * 0.3})`;
    ctx.beginPath();
    ctx.arc(0, 0, 13, 0, Math.PI * 2);
    ctx.fill();

    // Boss HP bar
    ctx.fillStyle = 'rgba(10, 14, 24, 0.85)';
    ctx.fillRect(-46, -46, 92, 6);
    ctx.fillStyle = '#f43f5e';
    ctx.fillRect(-45, -45, 90 * Math.max(0, Math.min(1, hpRatio)), 4);
  } else if (tier === 'striker') {
    ctx.fillStyle = '#4c1d3d';
    ctx.strokeStyle = '#fb7185';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(0, 18);
    ctx.lineTo(18, -10);
    ctx.lineTo(6, -15);
    ctx.lineTo(0, -6);
    ctx.lineTo(-6, -15);
    ctx.lineTo(-18, -10);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#fde047';
    ctx.beginPath();
    ctx.arc(0, 2, 4, 0, Math.PI * 2);
    ctx.fill();
  } else {
    ctx.fillStyle = '#1f2947';
    ctx.strokeStyle = '#f43f5e';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(0, 14);
    ctx.lineTo(14, -8);
    ctx.lineTo(0, -14);
    ctx.lineTo(-14, -8);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#fb7185';
    ctx.beginPath();
    ctx.arc(0, -1, 3.5, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

function drawBeacon(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  kind: BeaconKind,
  pulse: number,
): void {
  const color = kind === 'triple' ? '#ffd93d' : kind === 'shield' ? '#52ffd8' : '#a78bfa';
  const label = kind === 'triple' ? '3×' : kind === 'shield' ? 'S' : 'N';
  ctx.save();
  ctx.translate(x, y);
  ctx.strokeStyle = color;
  ctx.lineWidth = 2;
  ctx.globalAlpha = 0.45 + pulse * 0.35;
  ctx.beginPath();
  ctx.arc(0, 0, 14 + pulse * 3, 0, Math.PI * 2);
  ctx.stroke();
  ctx.globalAlpha = 1;
  ctx.fillStyle = 'rgba(10, 14, 28, 0.9)';
  ctx.beginPath();
  ctx.arc(0, 0, 11, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = color;
  ctx.font = 'bold 10px monospace';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(label, 0, 0.5);
  ctx.restore();
}

function drawShip(
  ctx: CanvasRenderingContext2D,
  opts: {
    x: number;
    y: number;
    hullColor: string;
    shielded: boolean;
    dashing: boolean;
    invulnTimer: number;
    thrusterPulse: number;
  },
): void {
  if (opts.invulnTimer > 0 && Math.floor(opts.invulnTimer * 18) % 2 === 0) return;
  ctx.save();
  ctx.translate(opts.x, opts.y);

  // Thruster plume
  const flameH = (opts.dashing ? 24 : 11) + opts.thrusterPulse * 6;
  ctx.fillStyle = opts.dashing ? '#a78bfa' : '#38bdf8';
  ctx.beginPath();
  ctx.moveTo(-6, 12);
  ctx.lineTo(0, 14 + flameH);
  ctx.lineTo(6, 12);
  ctx.closePath();
  ctx.fill();

  // Starfighter silhouette
  ctx.fillStyle = '#0f172a';
  ctx.strokeStyle = opts.hullColor;
  ctx.lineWidth = 2.2;
  ctx.beginPath();
  ctx.moveTo(0, -18);
  ctx.lineTo(15, 11);
  ctx.lineTo(5, 8);
  ctx.lineTo(0, 14);
  ctx.lineTo(-5, 8);
  ctx.lineTo(-15, 11);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Cockpit canopy
  ctx.fillStyle = opts.hullColor;
  ctx.beginPath();
  ctx.ellipse(0, -3, 3.5, 6, 0, 0, Math.PI * 2);
  ctx.fill();

  // Energy shield bubble
  if (opts.shielded) {
    ctx.strokeStyle = 'rgba(82, 255, 216, 0.85)';
    ctx.fillStyle = 'rgba(82, 255, 216, 0.12)';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(0, -1, 23, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}

/**
 * Pure visual renderer + Design-mode manipulator for `custom/star-drifter`.
 * Wall 24 pure: zero keyboard listeners, zero AudioContext, zero timers.
 */
export const plugin = defineWebEngine<StarDrifterBlueprint, StarDrifterRuntime>({
  schema,
  animate: true,
  controller: starDrifterController,
  init(scene) {
    return createInitialStarDrifterBlueprint(scene);
  },
  onSceneUpdate(scene, bp) {
    syncStarDrifterBlueprint(scene, bp);
  },
  getNodeBounds(scene: WebEngineScene, _bp: StarDrifterBlueprint, viewport: WebEngineViewport) {
    const sx = Math.max(0.01, viewport.width / ARENA_W);
    const sy = Math.max(0.01, viewport.height / ARENA_H);
    const toBox = (cx: number, cy: number, halfW: number, halfH: number) => ({
      x: (cx - halfW) * sx,
      y: (cy - halfH) * sy,
      width: halfW * 2 * sx,
      height: halfH * 2 * sy,
    });
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
    const ship = scene.firstTag('Ship');
    if (ship) {
      out[ship.sourceId] = toBox(
        num(ship.args.x, STAR_DRIFTER_DEFAULTS.ship.x),
        num(ship.args.y, STAR_DRIFTER_DEFAULTS.ship.y),
        18,
        20,
      );
    }
    for (const a of scene.byTag('Asteroid')) {
      const r = Math.max(12, num(a.args.radius, STAR_DRIFTER_DEFAULTS.asteroid.radius));
      out[a.sourceId] = toBox(
        num(a.args.x, STAR_DRIFTER_DEFAULTS.asteroid.x),
        num(a.args.y, STAR_DRIFTER_DEFAULTS.asteroid.y),
        r,
        r,
      );
    }
    for (const d of scene.byTag('Drone')) {
      const tier = parseDroneTier(d.args.tier);
      const half = tier === 'boss' ? 48 : 18;
      out[d.sourceId] = toBox(
        num(d.args.x, STAR_DRIFTER_DEFAULTS.drone.x),
        num(d.args.y, STAR_DRIFTER_DEFAULTS.drone.y),
        half,
        half,
      );
    }
    for (const b of scene.byTag('Beacon')) {
      out[b.sourceId] = toBox(
        num(b.args.x, STAR_DRIFTER_DEFAULTS.beacon.x),
        num(b.args.y, STAR_DRIFTER_DEFAULTS.beacon.y),
        16,
        16,
      );
    }
    return out;
  },
  describeNodeTransform(node: WebEngineNode) {
    const movable =
      node.tag === 'Ship' ||
      node.tag === 'Asteroid' ||
      node.tag === 'Drone' ||
      node.tag === 'Beacon';
    return { canMove: movable, canResizeBox: node.tag === 'Asteroid', canScale: false };
  },
  planNodeTransform(gesture, node, _scene, _bp, viewport) {
    const sx = Math.max(0.01, viewport.width / ARENA_W);
    const sy = Math.max(0.01, viewport.height / ARENA_H);
    const zoom = Math.max(0.1, viewport.zoom ?? 1);
    const numArg = (arg: string, value: number) => ({
      op: 'setElementArg' as const,
      elementId: node.sourceId,
      arg,
      value: { kind: 'number' as const, value: Math.round(value) },
    });
    const defaults = getNodeDefaultXY(node);
    const curX = num(node.args.x, defaults.x);
    const curY = num(node.args.y, defaults.y);
    const labelName = node.name ?? node.tag;

    if (gesture.kind === 'move' && gesture.phase === 'end') {
      const nextX = Math.max(20, Math.min(ARENA_W - 20, Math.round(curX + gesture.dxScreen / (sx * zoom))));
      const nextY = Math.max(20, Math.min(ARENA_H - 20, Math.round(curY + gesture.dyScreen / (sy * zoom))));
      return {
        kind: 'pcMutate',
        label: `Move ${labelName}`,
        ops: [numArg('x', nextX), numArg('y', nextY)],
      };
    }

    if (gesture.kind === 'resizeBox' && gesture.phase === 'end' && node.tag === 'Asteroid') {
      const nextR = Math.max(12, Math.min(54, Math.round(gesture.nextBox.width / (2 * sx))));
      return {
        kind: 'pcMutate',
        label: `Resize ${labelName}`,
        ops: [numArg('radius', nextR)],
      };
    }
    return null;
  },
  render({ ctx2d, width, height, time, mode, scene, state: bp, runtime: rt }) {
    if (!ctx2d) return;
    syncStarDrifterBlueprint(scene, bp);

    const sx = width / ARENA_W;
    const sy = height / ARENA_H;
    const animTime = rt ? time : 0;
    const pulse = rt ? 0.5 + 0.5 * Math.sin(animTime * 6) : 0.7;

    ctx2d.save();
    ctx2d.scale(sx, sy);

    if (rt && rt.shakeTimer > 0) {
      const mag = rt.shakeTimer * 18;
      ctx2d.translate(Math.sin(animTime * 90) * mag, Math.cos(animTime * 75) * mag);
    }

    // Deep space nebula background
    const bg = ctx2d.createLinearGradient(0, 0, 0, ARENA_H);
    bg.addColorStop(0, bp.bgTop);
    bg.addColorStop(1, bp.bgBottom);
    ctx2d.fillStyle = bg;
    ctx2d.fillRect(0, 0, ARENA_W, ARENA_H);

    // Subtle nebula glow radial accents
    const neb = ctx2d.createRadialGradient(ARENA_W * 0.72, ARENA_H * 0.28, 12, ARENA_W * 0.72, ARENA_H * 0.28, 260);
    neb.addColorStop(0, 'rgba(139, 92, 246, 0.22)');
    neb.addColorStop(1, 'rgba(139, 92, 246, 0)');
    ctx2d.fillStyle = neb;
    ctx2d.fillRect(0, 0, ARENA_W, ARENA_H);

    // Parallax starfield
    for (let i = 0; i < bp.starCount; i += 1) {
      const layer = (i % 3) + 1;
      const sxPos = (i * 173 + 29) % ARENA_W;
      const syBase = (i * 97 + 13) % ARENA_H;
      const syPos = rt ? (syBase + animTime * (18 * layer)) % ARENA_H : syBase;
      ctx2d.fillStyle = layer === 3 ? 'rgba(255,255,255,0.85)' : layer === 2 ? 'rgba(148,163,184,0.6)' : 'rgba(100,116,139,0.4)';
      const size = layer === 3 ? 2 : 1.3;
      ctx2d.fillRect(sxPos, syPos, size, size);
    }

    // Subtle tactical grid in Design mode for crisp level authoring
    if (mode === 'design') {
      ctx2d.strokeStyle = 'rgba(148, 163, 184, 0.08)';
      ctx2d.lineWidth = 1;
      for (let gx = 40; gx < ARENA_W; gx += 40) {
        ctx2d.beginPath();
        ctx2d.moveTo(gx, 0);
        ctx2d.lineTo(gx, ARENA_H);
        ctx2d.stroke();
      }
      for (let gy = 40; gy < ARENA_H; gy += 40) {
        ctx2d.beginPath();
        ctx2d.moveTo(0, gy);
        ctx2d.lineTo(ARENA_W, gy);
        ctx2d.stroke();
      }
    }

    // Shockwave rings
    if (rt) {
      for (const ring of rt.rings) {
        ctx2d.save();
        ctx2d.strokeStyle = ring.color;
        ctx2d.globalAlpha = Math.max(0, Math.min(1, ring.life * 2.5));
        ctx2d.lineWidth = 2.5;
        ctx2d.beginPath();
        ctx2d.arc(ring.x, ring.y, ring.radius, 0, Math.PI * 2);
        ctx2d.stroke();
        ctx2d.restore();
      }
    }

    // Power-up beacons
    const beacons = rt
      ? rt.beacons
      : bp.beacons.map((b) => ({ x: b.x, y: b.y, kind: parseBeaconKind(b.kind) }));
    for (const b of beacons) {
      drawBeacon(ctx2d, b.x, b.y, b.kind, pulse);
    }

    // Asteroids
    const asteroids = rt
      ? rt.asteroids
      : bp.asteroids.map((a, idx) => ({ x: a.x, y: a.y, radius: a.radius, rot: idx * 0.7 }));
    for (const a of asteroids) {
      drawAsteroid(ctx2d, a.x, a.y, a.radius, a.rot);
    }

    // Enemy drones
    const drones = rt
      ? rt.drones
      : bp.drones.map((d) => ({ x: d.x, y: d.y, tier: d.tier, hp: 1, maxHp: 1 }));
    for (const d of drones) {
      drawDrone(ctx2d, d.x, d.y, d.tier, d.hp / Math.max(1, d.maxHp), pulse);
    }

    // Bullets
    if (rt) {
      for (const b of rt.bullets) {
        ctx2d.fillStyle = b.color;
        ctx2d.beginPath();
        ctx2d.arc(b.x, b.y, b.radius, 0, Math.PI * 2);
        ctx2d.fill();
      }
    }

    // Player Starfighter
    drawShip(ctx2d, {
      x: rt ? rt.x : bp.shipX,
      y: rt ? rt.y : bp.shipY,
      hullColor: rt?.hullColorOverride ?? bp.hullColor,
      shielded: rt ? rt.shieldTimer > 0 : false,
      dashing: rt ? rt.dashTimer > 0 : false,
      invulnTimer: rt ? rt.invulnTimer : 0,
      thrusterPulse: pulse,
    });

    // Particles & score popups
    if (rt) {
      for (const s of rt.sparks) {
        ctx2d.globalAlpha = Math.max(0, Math.min(1, s.life / Math.max(0.05, s.maxLife)));
        if (s.text) {
          ctx2d.fillStyle = '#ffffff';
          ctx2d.font = 'bold 12px monospace';
          ctx2d.textAlign = 'center';
          ctx2d.fillText(s.text, s.x, s.y);
        } else {
          ctx2d.fillStyle = s.color;
          ctx2d.fillRect(s.x - s.size / 2, s.y - s.size / 2, s.size, s.size);
        }
      }
      ctx2d.globalAlpha = 1;
    }

    // Preview HUD strip
    if (mode === 'preview' && rt) {
      ctx2d.fillStyle = 'rgba(7, 10, 22, 0.72)';
      ctx2d.beginPath();
      ctx2d.roundRect(14, 12, ARENA_W - 28, 28, 10);
      ctx2d.fill();
      ctx2d.strokeStyle = 'rgba(82, 255, 216, 0.25)';
      ctx2d.lineWidth = 1;
      ctx2d.stroke();

      ctx2d.fillStyle = '#e2e8f0';
      ctx2d.font = 'bold 11px monospace';
      ctx2d.textAlign = 'left';
      ctx2d.fillText(
        `SCORE ${String(rt.score).padStart(6, '0')}  ·  WAVE ${rt.wave}  ·  ${rt.combo}× COMBO`,
        26,
        30,
      );

      // Hull pips + Nova meter on right
      const hullStr = '♦'.repeat(rt.hull) + '◇'.repeat(Math.max(0, rt.maxHull - rt.hull));
      ctx2d.textAlign = 'right';
      ctx2d.fillStyle = rt.novaCharge >= 100 ? '#c084fc' : '#52ffd8';
      ctx2d.fillText(
        `HULL ${hullStr}  ·  NOVA ${Math.round(rt.novaCharge)}%  ·  WASD SPACE SHIFT E`,
        ARENA_W - 26,
        30,
      );

      if (rt.waveBannerTimer > 0 && rt.status === 'playing') {
        ctx2d.save();
        ctx2d.globalAlpha = Math.min(1, rt.waveBannerTimer);
        ctx2d.fillStyle = '#52ffd8';
        ctx2d.font = 'bold 24px monospace';
        ctx2d.textAlign = 'center';
        ctx2d.fillText(
          rt.wave % 3 === 0 || rt.missionId === 'boss'
            ? `WARNING · DREADNOUGHT WAVE ${rt.wave}`
            : `SECTOR WAVE ${rt.wave}`,
          ARENA_W / 2,
          ARENA_H / 2 - 20,
        );
        ctx2d.restore();
      }

      if (rt.status === 'gameover') {
        ctx2d.fillStyle = 'rgba(7, 10, 22, 0.86)';
        ctx2d.beginPath();
        ctx2d.roundRect(ARENA_W / 2 - 165, ARENA_H / 2 - 58, 330, 116, 16);
        ctx2d.fill();
        ctx2d.strokeStyle = '#ff5c7a';
        ctx2d.lineWidth = 1.5;
        ctx2d.stroke();
        ctx2d.fillStyle = '#ff5c7a';
        ctx2d.font = 'bold 22px monospace';
        ctx2d.textAlign = 'center';
        ctx2d.fillText('MISSION FAILED', ARENA_W / 2, ARENA_H / 2 - 18);
        ctx2d.fillStyle = '#f8fafc';
        ctx2d.font = 'bold 14px monospace';
        ctx2d.fillText(`FINAL SCORE ${rt.score}  ·  BEST ${rt.highScore}`, ARENA_W / 2, ARENA_H / 2 + 10);
        ctx2d.fillStyle = '#94a3b8';
        ctx2d.font = '12px monospace';
        ctx2d.fillText('Press SPACE or R to launch again', ARENA_W / 2, ARENA_H / 2 + 38);
      }
    }

    ctx2d.restore();
  },
});

export default plugin;

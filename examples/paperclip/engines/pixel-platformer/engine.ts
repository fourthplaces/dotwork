import {
  defineWebEngine,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import { platformerController } from './controller.ts';
import {
  createInitialBlueprint,
  ENTITY_DEFAULTS,
  FLAGPOLE_HIT_OFFSET_X,
  getNodeDefaultXY,
  num,
  syncBlueprintFromScene,
  VIRTUAL_H,
  type PlatformerBlueprint,
  type PlatformerRuntime,
} from './model.ts';
import schema from './schema.json';

function drawHero(
  ctx: CanvasRenderingContext2D,
  opts: {
    x: number;
    y: number;
    facing: 1 | -1;
    big: boolean;
    grounded: boolean;
    walkPhase: number;
    invulnTimer: number;
    capColor: string;
  },
): void {
  if (opts.invulnTimer > 0 && Math.floor(opts.invulnTimer * 16) % 2 === 0) return;
  const pw = ENTITY_DEFAULTS.player.w;
  const ph = opts.big ? ENTITY_DEFAULTS.player.bigH : ENTITY_DEFAULTS.player.h;
  const x = Math.round(opts.x);
  const y = Math.round(opts.y);
  const stride = opts.grounded ? Math.sin(opts.walkPhase * 2) * 3 : 4;

  ctx.save();
  ctx.translate(x + pw / 2, y);
  ctx.scale(opts.facing, 1);
  ctx.translate(-pw / 2, 0);

  // Cap
  ctx.fillStyle = opts.capColor;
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
  const bodyH = opts.big ? 21 : 10;
  ctx.fillStyle = opts.capColor;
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

/**
 * Pure visual renderer + Design-mode manipulator for `custom/platformer`.
 * Zero keyboard listeners, zero physics, zero audio, zero timers — imports data types &
 * defaults from `./model.ts` and attaches Preview-only `platformerController` from `./controller.ts`.
 */
export const plugin = defineWebEngine<PlatformerBlueprint, PlatformerRuntime>({
  schema,
  animate: true,
  controller: platformerController,
  init(scene) {
    return createInitialBlueprint(scene);
  },
  onSceneUpdate(scene, bp) {
    syncBlueprintFromScene(scene, bp);
  },
  getNodeBounds(scene: WebEngineScene, _bp: PlatformerBlueprint, viewport: WebEngineViewport) {
    const cssScale = Math.max(0.01, viewport.height / VIRTUAL_H);
    const toBox = (wx: number, wy: number, ww: number, wh: number) => ({
      x: wx * cssScale,
      y: wy * cssScale,
      width: ww * cssScale,
      height: wh * cssScale,
    });
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
    const hero = scene.firstTag('Player');
    if (hero) {
      out[hero.sourceId] = toBox(
        num(hero.args.x, ENTITY_DEFAULTS.player.x),
        num(hero.args.y, ENTITY_DEFAULTS.player.y),
        ENTITY_DEFAULTS.player.w,
        ENTITY_DEFAULTS.player.h,
      );
    }
    for (const p of scene.byTag('Platform')) {
      out[p.sourceId] = toBox(
        num(p.args.x, ENTITY_DEFAULTS.platform.x),
        num(p.args.y, ENTITY_DEFAULTS.platform.y),
        Math.max(24, num(p.args.width, ENTITY_DEFAULTS.platform.width)),
        Math.max(20, num(p.args.height, ENTITY_DEFAULTS.platform.height)),
      );
    }
    for (const qb of scene.byTag('QuestionBlock')) {
      out[qb.sourceId] = toBox(
        num(qb.args.x, ENTITY_DEFAULTS.questionBlock.x),
        num(qb.args.y, ENTITY_DEFAULTS.questionBlock.y),
        ENTITY_DEFAULTS.questionBlock.size,
        ENTITY_DEFAULTS.questionBlock.size,
      );
    }
    for (const pipe of scene.byTag('Pipe')) {
      out[pipe.sourceId] = toBox(
        num(pipe.args.x, ENTITY_DEFAULTS.pipe.x),
        num(pipe.args.y, ENTITY_DEFAULTS.pipe.y),
        ENTITY_DEFAULTS.pipe.width,
        Math.max(36, num(pipe.args.height, ENTITY_DEFAULTS.pipe.height)),
      );
    }
    for (const en of scene.byTag('Enemy')) {
      out[en.sourceId] = toBox(
        num(en.args.x, ENTITY_DEFAULTS.enemy.x),
        num(en.args.y, ENTITY_DEFAULTS.enemy.y),
        ENTITY_DEFAULTS.enemy.w,
        ENTITY_DEFAULTS.enemy.h,
      );
    }
    for (const c of scene.byTag('Coin')) {
      const r = ENTITY_DEFAULTS.coin.radius;
      out[c.sourceId] = toBox(
        num(c.args.x, ENTITY_DEFAULTS.coin.x) - r,
        num(c.args.y, ENTITY_DEFAULTS.coin.y) - r,
        r * 2,
        r * 2,
      );
    }
    const fp = scene.firstTag('Flagpole');
    if (fp) {
      out[fp.sourceId] = toBox(
        num(fp.args.x, ENTITY_DEFAULTS.flagpole.x) - FLAGPOLE_HIT_OFFSET_X,
        num(fp.args.y, ENTITY_DEFAULTS.flagpole.y),
        ENTITY_DEFAULTS.flagpole.width,
        Math.max(60, num(fp.args.height, ENTITY_DEFAULTS.flagpole.height)),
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
  planNodeTransform(gesture, node, _scene, _bp, viewport) {
    const cssScale = Math.max(0.01, viewport.height / VIRTUAL_H);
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

    const appendEnemyPatrolOps = (
      ops: ReturnType<typeof numArg>[],
      nextX: number,
    ) => {
      if (node.tag !== 'Enemy') return;
      const deltaX = nextX - curX;
      const pMin = num(node.args.patrolMin, Math.max(0, curX - 120));
      const pMax = num(node.args.patrolMax, curX + 120);
      ops.push(numArg('patrolMin', Math.max(0, pMin + deltaX)));
      ops.push(numArg('patrolMax', Math.max(nextX + ENTITY_DEFAULTS.enemy.w, pMax + deltaX)));
    };

    if (gesture.kind === 'move') {
      if (gesture.phase !== 'end') return null;
      const dxWorld = gesture.dxScreen / (cssScale * zoom);
      const dyWorld = gesture.dyScreen / (cssScale * zoom);
      const nextX = Math.max(0, Math.round(curX + dxWorld));
      const nextY = Math.max(0, Math.round(curY + dyWorld));
      const ops = [numArg('x', nextX), numArg('y', nextY)];
      appendEnemyPatrolOps(ops, nextX);
      return { kind: 'pcMutate', label: `Move ${labelName}`, ops };
    }

    if (gesture.kind === 'nudge') {
      const dxPx = typeof gesture.dxPx === 'number' ? gesture.dxPx : 0;
      const dyPx = typeof gesture.dyPx === 'number' ? gesture.dyPx : 0;
      const dxWorld = Math.round(dxPx / cssScale) || Math.sign(dxPx) * 4;
      const dyWorld = Math.round(dyPx / cssScale) || Math.sign(dyPx) * 4;
      const nextX = Math.max(0, curX + dxWorld);
      const nextY = Math.max(0, curY + dyWorld);
      const ops = [numArg('x', nextX), numArg('y', nextY)];
      appendEnemyPatrolOps(ops, nextX);
      return { kind: 'pcMutate', label: `Nudge ${labelName}`, ops };
    }

    if (gesture.kind === 'resizeBox') {
      if (gesture.phase !== 'end') return null;
      const xOffset = node.tag === 'Flagpole' ? FLAGPOLE_HIT_OFFSET_X : 0;
      const nextX = Math.max(0, Math.round(gesture.nextBox.x / cssScale + xOffset));
      const nextY = Math.max(0, Math.round(gesture.nextBox.y / cssScale));
      const nextW = Math.max(24, Math.round(gesture.nextBox.width / cssScale));
      const nextH = Math.max(20, Math.round(gesture.nextBox.height / cssScale));
      const ops: ReturnType<typeof numArg>[] = [];
      if (nextX !== Math.round(curX)) ops.push(numArg('x', nextX));
      if (nextY !== Math.round(curY)) ops.push(numArg('y', nextY));
      if (node.tag === 'Platform') {
        ops.push(numArg('width', nextW), numArg('height', nextH));
      } else if (node.tag === 'Pipe' || node.tag === 'Flagpole') {
        ops.push(numArg('height', Math.max(36, nextH)));
      }
      return ops.length > 0 ? { kind: 'pcMutate', label: `Resize ${labelName}`, ops } : null;
    }

    return null;
  },
  render({ ctx2d, width, height, time, mode, scene, state: bp, runtime: rt }) {
    if (!ctx2d) return;
    syncBlueprintFromScene(scene, bp);

    const scale = height / VIRTUAL_H;
    const viewW = Math.max(480, width / Math.max(scale, 0.01));
    const cameraX = rt ? rt.cameraX : 0;
    const animTime = rt ? time : 0;

    ctx2d.save();
    ctx2d.scale(scale, scale);

    // Sky gradient
    const sky = ctx2d.createLinearGradient(0, 0, 0, VIRTUAL_H);
    sky.addColorStop(0, bp.skyTop);
    sky.addColorStop(1, bp.skyBottom);
    ctx2d.fillStyle = sky;
    ctx2d.fillRect(0, 0, viewW, VIRTUAL_H);

    // Parallax hills & clouds
    ctx2d.save();
    const hillShift = -(cameraX * 0.25) % 420;
    for (let hx = hillShift - 420; hx < viewW + 420; hx += 420) {
      ctx2d.fillStyle = '#3cb043';
      ctx2d.beginPath();
      ctx2d.arc(hx + 110, 385, 115, Math.PI, 0);
      ctx2d.fill();
      ctx2d.fillStyle = '#2d8f34';
      ctx2d.beginPath();
      ctx2d.arc(hx + 310, 392, 82, Math.PI, 0);
      ctx2d.fill();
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
    ctx2d.translate(-Math.round(cameraX), 0);

    // Platforms & pipes
    for (const s of bp.solids) {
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

    // ? blocks
    const pulse = rt ? 0.5 + 0.5 * Math.sin(animTime * 6) : 1;
    const qblocks = rt
      ? rt.qblocks
      : bp.qblocks.map((q) => ({ ...q, used: false, bumpOffset: 0 }));
    for (const qb of qblocks) {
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

    // Coins
    const coinSpin = Math.max(0.25, Math.abs(Math.cos(animTime * 5)));
    const coins = rt ? rt.coins : bp.coins.map((c) => ({ ...c, collected: false }));
    for (const c of coins) {
      if (c.collected) continue;
      ctx2d.save();
      ctx2d.translate(c.x, c.y + Math.sin(animTime * 4 + c.x * 0.05) * (rt ? 3 : 0));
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

    // Mushrooms (Preview only)
    if (rt) {
      for (const m of rt.mushrooms) {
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
    }

    // Enemies
    const enemies = rt
      ? rt.enemies
      : bp.enemies.map((e) => ({ ...e, alive: true, squishTimer: 0 }));
    for (const e of enemies) {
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
        const step = rt ? (Math.sin(animTime * 12) > 0 ? 1 : -1) : 0;
        ctx2d.fillRect(e.x + 3 + step, ey + eh - 4, 8, 4);
        ctx2d.fillRect(e.x + 17 - step, ey + eh - 4, 8, 4);
      }
    }

    // Flagpole + little castle
    if (bp.goal) {
      const g = bp.goal;
      ctx2d.fillStyle = '#e8eef5';
      ctx2d.fillRect(g.x, g.y, 6, g.height);
      ctx2d.fillStyle = '#ffd93d';
      ctx2d.beginPath();
      ctx2d.arc(g.x + 3, g.y, 7, 0, Math.PI * 2);
      ctx2d.fill();
      const flagY = rt?.status === 'won' ? g.y + g.height - 40 : g.y + 12;
      ctx2d.fillStyle = '#2ecc71';
      ctx2d.beginPath();
      ctx2d.moveTo(g.x, flagY);
      ctx2d.lineTo(g.x - 36, flagY + 12);
      ctx2d.lineTo(g.x, flagY + 24);
      ctx2d.closePath();
      ctx2d.fill();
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

    // Player
    drawHero(ctx2d, {
      x: rt ? rt.px : bp.spawnX,
      y: rt ? rt.py : bp.spawnY,
      facing: rt ? rt.facing : 1,
      big: rt ? rt.big : false,
      grounded: rt ? rt.grounded : true,
      walkPhase: rt ? rt.walkPhase : 0,
      invulnTimer: rt ? rt.invulnTimer : 0,
      capColor: bp.capColor,
    });

    // Particles & score popups (Preview only)
    if (rt) {
      for (const p of rt.particles) {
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
    }
    ctx2d.restore();

    // Retro HUD overlay (Preview mode only)
    if (mode === 'preview' && rt) {
      ctx2d.fillStyle = 'rgba(14, 18, 28, 0.58)';
      ctx2d.beginPath();
      ctx2d.roundRect(viewW / 2 - 142, 48, 284, 24, 12);
      ctx2d.fill();
      ctx2d.fillStyle = '#ffffff';
      ctx2d.font = 'bold 10.5px monospace';
      ctx2d.textAlign = 'center';
      ctx2d.fillText(
        `SCORE ${String(rt.score).padStart(5, '0')} · COINS ×${rt.coinsCollected} · ←→ SPACE R`,
        viewW / 2,
        64,
      );

      if (rt.status === 'won') {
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
});

export default plugin;

import type { WebEngineNode, WebEngineScene } from '@dotwork/engine-kit';

export const VIRTUAL_H = 440;
export const FLAGPOLE_HIT_OFFSET_X = 12;

/** Single source of truth for canonical entity defaults shared across blueprint, bounds, and transforms. */
export const ENTITY_DEFAULTS = {
  level: { gravity: 1650, skyTop: '#5c94fc', skyBottom: '#a4d4ff', worldWidth: 2240 },
  player: { x: 88, y: 338, speed: 245, jump: 600, capColor: '#e52521', w: 24, h: 30, bigH: 44 },
  platform: { x: 0, y: 368, width: 128, height: 32, kind: 'brick' as const },
  questionBlock: { x: 260, y: 240, size: 32, reward: 'coin' as const },
  pipe: { x: 500, y: 304, width: 52, height: 64 },
  enemy: { x: 420, y: 338, w: 28, h: 28, speed: 72 },
  coin: { x: 280, y: 200, radius: 10 },
  flagpole: { x: 1968, y: 136, width: 30, height: 232 },
} as const;

export interface SolidBox {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  kind: 'ground' | 'brick' | 'stone' | 'pipe' | 'qblock';
}

export interface QBlockSpec {
  id: string;
  x: number;
  y: number;
  size: number;
  reward: 'coin' | 'mushroom';
}

export interface QBlockState extends QBlockSpec {
  used: boolean;
  bumpOffset: number;
}

export interface EnemySpec {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  speed: number;
  patrolMin: number;
  patrolMax: number;
}

export interface EnemyState {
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

export interface CoinSpec {
  id: string;
  x: number;
  y: number;
}

export interface CoinState extends CoinSpec {
  collected: boolean;
}

export interface MushroomState {
  x: number;
  y: number;
  vx: number;
  vy: number;
  active: boolean;
}

export interface PopParticle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  color: string;
  text?: string;
}

/**
 * Pure declarative visual blueprint extracted from `.pc` nodes.
 * Leaf data model — imports neither view (`engine.ts`) nor simulation (`controller.ts`).
 */
export interface PlatformerBlueprint {
  gravity: number;
  skyTop: string;
  skyBottom: string;
  worldWidth: number;
  spawnX: number;
  spawnY: number;
  moveSpeed: number;
  jumpVel: number;
  capColor: string;
  solids: SolidBox[];
  qblocks: QBlockSpec[];
  enemies: EnemySpec[];
  coins: CoinSpec[];
  goal: { x: number; y: number; height: number } | null;
  lastNodesRef: WebEngineScene['nodes'] | null;
}

/**
 * Preview-only live gameplay runtime.
 * Created strictly when entering Preview mode and disposed immediately on exit to Design mode.
 */
export interface PlatformerRuntime {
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
  score: number;
  coinsCollected: number;
  cameraX: number;
  qblocks: QBlockState[];
  enemies: EnemyState[];
  coins: CoinState[];
  mushrooms: MushroomState[];
  particles: PopParticle[];
  audioCtx: AudioContext | null;
}

export function num(v: unknown, fallback: number): number {
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  if (typeof v === 'string') {
    const n = Number.parseFloat(v);
    if (Number.isFinite(n)) return n;
  }
  return fallback;
}

export function str(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v.trim() : fallback;
}

export function getNodeDefaultXY(node: WebEngineNode): { x: number; y: number } {
  switch (node.tag) {
    case 'Player':
      return { x: ENTITY_DEFAULTS.player.x, y: ENTITY_DEFAULTS.player.y };
    case 'Platform':
      return { x: ENTITY_DEFAULTS.platform.x, y: ENTITY_DEFAULTS.platform.y };
    case 'QuestionBlock':
      return { x: ENTITY_DEFAULTS.questionBlock.x, y: ENTITY_DEFAULTS.questionBlock.y };
    case 'Pipe':
      return { x: ENTITY_DEFAULTS.pipe.x, y: ENTITY_DEFAULTS.pipe.y };
    case 'Enemy':
      return { x: ENTITY_DEFAULTS.enemy.x, y: ENTITY_DEFAULTS.enemy.y };
    case 'Coin':
      return { x: ENTITY_DEFAULTS.coin.x, y: ENTITY_DEFAULTS.coin.y };
    case 'Flagpole':
      return { x: ENTITY_DEFAULTS.flagpole.x, y: ENTITY_DEFAULTS.flagpole.y };
    default:
      return { x: 0, y: 0 };
  }
}

/**
 * Memoized O(1) reference check so 60fps `render()` never re-parses or stringifies unchanged scenes.
 */
export function syncBlueprintFromScene(scene: WebEngineScene, bp: PlatformerBlueprint): boolean {
  if (bp.lastNodesRef === scene.nodes) return false;
  bp.lastNodesRef = scene.nodes;

  const level = scene.firstTag('Level');
  bp.gravity = num(level?.args.gravity, ENTITY_DEFAULTS.level.gravity);
  bp.skyTop = str(level?.args.skyTop, ENTITY_DEFAULTS.level.skyTop);
  bp.skyBottom = str(level?.args.skyBottom, ENTITY_DEFAULTS.level.skyBottom);
  bp.worldWidth = Math.max(960, num(level?.args.worldWidth, ENTITY_DEFAULTS.level.worldWidth));

  const hero = scene.firstTag('Player');
  bp.spawnX = num(hero?.args.x, ENTITY_DEFAULTS.player.x);
  bp.spawnY = num(hero?.args.y, ENTITY_DEFAULTS.player.y);
  bp.moveSpeed = num(hero?.args.speed, ENTITY_DEFAULTS.player.speed);
  bp.jumpVel = num(hero?.args.jump, ENTITY_DEFAULTS.player.jump);
  bp.capColor = str(hero?.args.capColor, ENTITY_DEFAULTS.player.capColor);

  const solids: SolidBox[] = [];
  for (const p of scene.byTag('Platform')) {
    const rawKind = str(p.args.kind, ENTITY_DEFAULTS.platform.kind);
    const kind = rawKind === 'ground' || rawKind === 'stone' ? rawKind : 'brick';
    solids.push({
      id: p.id,
      x: num(p.args.x, ENTITY_DEFAULTS.platform.x),
      y: num(p.args.y, ENTITY_DEFAULTS.platform.y),
      w: Math.max(24, num(p.args.width, ENTITY_DEFAULTS.platform.width)),
      h: Math.max(20, num(p.args.height, ENTITY_DEFAULTS.platform.height)),
      kind,
    });
  }
  for (const pipe of scene.byTag('Pipe')) {
    solids.push({
      id: pipe.id,
      x: num(pipe.args.x, ENTITY_DEFAULTS.pipe.x),
      y: num(pipe.args.y, ENTITY_DEFAULTS.pipe.y),
      w: ENTITY_DEFAULTS.pipe.width,
      h: Math.max(36, num(pipe.args.height, ENTITY_DEFAULTS.pipe.height)),
      kind: 'pipe',
    });
  }

  const qblocks: QBlockSpec[] = [];
  for (const qb of scene.byTag('QuestionBlock')) {
    const x = num(qb.args.x, ENTITY_DEFAULTS.questionBlock.x);
    const y = num(qb.args.y, ENTITY_DEFAULTS.questionBlock.y);
    const reward = str(qb.args.reward, ENTITY_DEFAULTS.questionBlock.reward) === 'mushroom' ? 'mushroom' : 'coin';
    qblocks.push({ id: qb.id, x, y, size: ENTITY_DEFAULTS.questionBlock.size, reward });
    solids.push({
      id: qb.id,
      x,
      y,
      w: ENTITY_DEFAULTS.questionBlock.size,
      h: ENTITY_DEFAULTS.questionBlock.size,
      kind: 'qblock',
    });
  }
  bp.solids = solids;
  bp.qblocks = qblocks;

  bp.enemies = scene.byTag('Enemy').map((en) => {
    const x = num(en.args.x, ENTITY_DEFAULTS.enemy.x);
    const y = num(en.args.y, ENTITY_DEFAULTS.enemy.y);
    const speed = Math.max(16, num(en.args.speed, ENTITY_DEFAULTS.enemy.speed));
    return {
      id: en.id,
      x,
      y,
      w: ENTITY_DEFAULTS.enemy.w,
      h: ENTITY_DEFAULTS.enemy.h,
      speed,
      patrolMin: num(en.args.patrolMin, Math.max(0, x - 120)),
      patrolMax: num(en.args.patrolMax, x + 120),
    };
  });

  bp.coins = scene.byTag('Coin').map((c) => ({
    id: c.id,
    x: num(c.args.x, ENTITY_DEFAULTS.coin.x),
    y: num(c.args.y, ENTITY_DEFAULTS.coin.y),
  }));

  const fp = scene.firstTag('Flagpole');
  bp.goal = fp
    ? {
        x: num(fp.args.x, ENTITY_DEFAULTS.flagpole.x),
        y: num(fp.args.y, ENTITY_DEFAULTS.flagpole.y),
        height: num(fp.args.height, ENTITY_DEFAULTS.flagpole.height),
      }
    : null;

  return true;
}

export function createInitialBlueprint(scene: WebEngineScene): PlatformerBlueprint {
  const bp: PlatformerBlueprint = {
    gravity: ENTITY_DEFAULTS.level.gravity,
    skyTop: ENTITY_DEFAULTS.level.skyTop,
    skyBottom: ENTITY_DEFAULTS.level.skyBottom,
    worldWidth: ENTITY_DEFAULTS.level.worldWidth,
    spawnX: ENTITY_DEFAULTS.player.x,
    spawnY: ENTITY_DEFAULTS.player.y,
    moveSpeed: ENTITY_DEFAULTS.player.speed,
    jumpVel: ENTITY_DEFAULTS.player.jump,
    capColor: ENTITY_DEFAULTS.player.capColor,
    solids: [],
    qblocks: [],
    enemies: [],
    coins: [],
    goal: null,
    lastNodesRef: null,
  };
  syncBlueprintFromScene(scene, bp);
  return bp;
}

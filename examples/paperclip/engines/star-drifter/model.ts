import type { WebEngineNode, WebEngineScene } from '@dotwork/engine-kit';

export const ARENA_W = 760;
export const ARENA_H = 460;

export const STAR_DRIFTER_DEFAULTS = {
  arena: { bgTop: '#050714', bgBottom: '#121b3d', starCount: 95, difficulty: 1.0 },
  ship: { x: 380, y: 365, speed: 320, fireRate: 8.0, hullColor: '#52ffd8', radius: 16 },
  asteroid: { x: 180, y: 120, radius: 28 },
  drone: { x: 420, y: 120, tier: 'scout' as const },
  beacon: { x: 520, y: 240, kind: 'triple' as const, radius: 14 },
} as const;

export type DroneTier = 'scout' | 'striker' | 'boss';
export type BeaconKind = 'triple' | 'shield' | 'nova';

export interface AsteroidSpec {
  id: string;
  x: number;
  y: number;
  radius: number;
}

export interface DroneSpec {
  id: string;
  x: number;
  y: number;
  tier: DroneTier;
}

export interface BeaconSpec {
  id: string;
  x: number;
  y: number;
  kind: BeaconKind;
}

/** Leaf visual blueprint parsed from `.pc` nodes. Imports neither engine nor controller. */
export interface StarDrifterBlueprint {
  bgTop: string;
  bgBottom: string;
  starCount: number;
  difficulty: number;
  shipX: number;
  shipY: number;
  shipSpeed: number;
  fireRate: number;
  hullColor: string;
  asteroids: AsteroidSpec[];
  drones: DroneSpec[];
  beacons: BeaconSpec[];
  lastNodesRef: WebEngineScene['nodes'] | null;
}

export interface LiveBullet {
  x: number;
  y: number;
  vx: number;
  vy: number;
  friendly: boolean;
  color: string;
  radius: number;
}

export interface LiveAsteroid {
  id: string;
  x: number;
  y: number;
  vx: number;
  vy: number;
  radius: number;
  rot: number;
  rotSpeed: number;
  hp: number;
}

export interface LiveDrone {
  id: string;
  x: number;
  y: number;
  vx: number;
  vy: number;
  tier: DroneTier;
  hp: number;
  maxHp: number;
  fireCooldown: number;
  phase: number;
}

export interface LiveBeacon {
  x: number;
  y: number;
  vy: number;
  kind: BeaconKind;
  life: number;
}

export interface LiveSpark {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  color: string;
  size: number;
  text?: string;
}

export interface LiveRing {
  x: number;
  y: number;
  radius: number;
  maxRadius: number;
  life: number;
  color: string;
}

/** Preview-only live gameplay state owned strictly by `controller.ts`. */
export interface StarDrifterRuntime {
  x: number;
  y: number;
  vx: number;
  vy: number;
  hull: number;
  maxHull: number;
  shieldTimer: number;
  tripleTimer: number;
  dashTimer: number;
  dashCooldown: number;
  novaCharge: number;
  fireCooldown: number;
  invulnTimer: number;
  shakeTimer: number;
  wave: number;
  waveBannerTimer: number;
  score: number;
  highScore: number;
  combo: number;
  comboTimer: number;
  status: 'playing' | 'gameover';
  hullColorOverride: string | null;
  speedMultiplier: number;
  fireRateMultiplier: number;
  missionId: string;
  shakeEnabled: boolean;
  bullets: LiveBullet[];
  asteroids: LiveAsteroid[];
  drones: LiveDrone[];
  beacons: LiveBeacon[];
  sparks: LiveSpark[];
  rings: LiveRing[];
  audioCtx: AudioContext | null;
  lastTelemetryAt: number;
  cleanupConfigListener: (() => void) | null;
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

export function parseDroneTier(v: unknown): DroneTier {
  const s = str(v, 'scout');
  return s === 'striker' || s === 'boss' ? s : 'scout';
}

export function parseBeaconKind(v: unknown): BeaconKind {
  const s = str(v, 'triple');
  return s === 'shield' || s === 'nova' ? s : 'triple';
}

export function getNodeDefaultXY(node: WebEngineNode): { x: number; y: number } {
  switch (node.tag) {
    case 'Ship':
      return { x: STAR_DRIFTER_DEFAULTS.ship.x, y: STAR_DRIFTER_DEFAULTS.ship.y };
    case 'Asteroid':
      return { x: STAR_DRIFTER_DEFAULTS.asteroid.x, y: STAR_DRIFTER_DEFAULTS.asteroid.y };
    case 'Drone':
      return { x: STAR_DRIFTER_DEFAULTS.drone.x, y: STAR_DRIFTER_DEFAULTS.drone.y };
    case 'Beacon':
      return { x: STAR_DRIFTER_DEFAULTS.beacon.x, y: STAR_DRIFTER_DEFAULTS.beacon.y };
    default:
      return { x: 0, y: 0 };
  }
}

export function syncStarDrifterBlueprint(
  scene: WebEngineScene,
  bp: StarDrifterBlueprint,
): boolean {
  if (bp.lastNodesRef === scene.nodes) return false;
  bp.lastNodesRef = scene.nodes;

  const arena = scene.firstTag('Arena');
  bp.bgTop = str(arena?.args.bgTop, STAR_DRIFTER_DEFAULTS.arena.bgTop);
  bp.bgBottom = str(arena?.args.bgBottom, STAR_DRIFTER_DEFAULTS.arena.bgBottom);
  bp.starCount = Math.max(20, Math.min(200, Math.round(num(arena?.args.starCount, STAR_DRIFTER_DEFAULTS.arena.starCount))));
  bp.difficulty = Math.max(0.5, Math.min(2.5, num(arena?.args.difficulty, STAR_DRIFTER_DEFAULTS.arena.difficulty)));

  const ship = scene.firstTag('Ship');
  bp.shipX = num(ship?.args.x, STAR_DRIFTER_DEFAULTS.ship.x);
  bp.shipY = num(ship?.args.y, STAR_DRIFTER_DEFAULTS.ship.y);
  bp.shipSpeed = num(ship?.args.speed, STAR_DRIFTER_DEFAULTS.ship.speed);
  bp.fireRate = num(ship?.args.fireRate, STAR_DRIFTER_DEFAULTS.ship.fireRate);
  bp.hullColor = str(ship?.args.hullColor, STAR_DRIFTER_DEFAULTS.ship.hullColor);

  bp.asteroids = scene.byTag('Asteroid').map((a) => ({
    id: a.id,
    x: num(a.args.x, STAR_DRIFTER_DEFAULTS.asteroid.x),
    y: num(a.args.y, STAR_DRIFTER_DEFAULTS.asteroid.y),
    radius: Math.max(12, Math.min(54, num(a.args.radius, STAR_DRIFTER_DEFAULTS.asteroid.radius))),
  }));

  bp.drones = scene.byTag('Drone').map((d) => ({
    id: d.id,
    x: num(d.args.x, STAR_DRIFTER_DEFAULTS.drone.x),
    y: num(d.args.y, STAR_DRIFTER_DEFAULTS.drone.y),
    tier: parseDroneTier(d.args.tier),
  }));

  bp.beacons = scene.byTag('Beacon').map((b) => ({
    id: b.id,
    x: num(b.args.x, STAR_DRIFTER_DEFAULTS.beacon.x),
    y: num(b.args.y, STAR_DRIFTER_DEFAULTS.beacon.y),
    kind: parseBeaconKind(b.args.kind),
  }));

  return true;
}

export function createInitialStarDrifterBlueprint(scene: WebEngineScene): StarDrifterBlueprint {
  const bp: StarDrifterBlueprint = {
    bgTop: STAR_DRIFTER_DEFAULTS.arena.bgTop,
    bgBottom: STAR_DRIFTER_DEFAULTS.arena.bgBottom,
    starCount: STAR_DRIFTER_DEFAULTS.arena.starCount,
    difficulty: STAR_DRIFTER_DEFAULTS.arena.difficulty,
    shipX: STAR_DRIFTER_DEFAULTS.ship.x,
    shipY: STAR_DRIFTER_DEFAULTS.ship.y,
    shipSpeed: STAR_DRIFTER_DEFAULTS.ship.speed,
    fireRate: STAR_DRIFTER_DEFAULTS.ship.fireRate,
    hullColor: STAR_DRIFTER_DEFAULTS.ship.hullColor,
    asteroids: [],
    drones: [],
    beacons: [],
    lastNodesRef: null,
  };
  syncStarDrifterBlueprint(scene, bp);
  return bp;
}

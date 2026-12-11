import {
  defineWebEngine,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import schema from './schema.json';

const VIRTUAL_W = 1280;
const VIRTUAL_H = 800;

const ARENA_VERT = `#version 300 es
precision highp float;
const vec2 POS[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
out vec2 vUv;
void main() {
  vec2 p = POS[gl_VertexID];
  vUv = p * 0.5 + 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

const ARENA_FRAG = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uTime;
uniform float uTheme;
uniform float uBloom;
uniform float uComboHeat;
uniform vec2 uShipPos;
uniform vec3 uAccent;
uniform vec3 uDanger;
uniform vec4 uShock0;
uniform vec4 uShock1;

float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  float amp = 0.5;
  mat2 m = mat2(0.8, 0.6, -0.6, 0.8);
  for (int i = 0; i < 4; i++) {
    v += amp * noise(p);
    p = m * p * 2.02;
    amp *= 0.5;
  }
  return v;
}

vec2 shockOffset(vec2 uv, vec4 sh, float aspect) {
  if (sh.w <= 0.001) return vec2(0.0);
  vec2 d = (uv - sh.xy) * vec2(aspect, 1.0);
  float dist = length(d);
  float ring = exp(-pow((dist - sh.z) * 18.0, 2.0)) * sh.w;
  vec2 dir = dist > 0.0001 ? d / dist : vec2(0.0);
  return dir * ring * 0.045;
}

float shockRingGlow(vec2 uv, vec4 sh, float aspect) {
  if (sh.w <= 0.001) return 0.0;
  vec2 d = (uv - sh.xy) * vec2(aspect, 1.0);
  float dist = length(d);
  return exp(-pow((dist - sh.z) * 26.0, 2.0)) * sh.w;
}

void main() {
  vec2 res = max(uSize, vec2(1.0));
  float aspect = res.x / res.y;
  vec2 uv = vec2(vUv.x, 1.0 - vUv.y);

  vec2 warp = shockOffset(uv, uShock0, aspect) + shockOffset(uv, uShock1, aspect);
  vec2 toShip = (uv - uShipPos) * vec2(aspect, 1.0);
  float shipDist = length(toShip);
  warp -= toShip * exp(-shipDist * 6.0) * 0.012;

  vec2 wUv = uv + warp;
  vec2 p = (wUv - 0.5) * vec2(aspect, 1.0);
  int theme = int(floor(uTheme + 0.5));

  vec3 bgDeep = vec3(0.015, 0.022, 0.048);
  vec3 nebA = uAccent * 0.36;
  vec3 nebB = mix(uDanger, vec3(0.48, 0.22, 0.92), 0.55) * 0.34;
  float gridGain = 0.22;

  if (theme == 1) {
    bgDeep = vec3(0.010, 0.018, 0.036);
    nebA = uAccent * 0.24;
    nebB = vec3(0.06, 0.38, 0.48) * 0.26;
    gridGain = 0.42;
  } else if (theme == 2) {
    bgDeep = vec3(0.045, 0.016, 0.020);
    nebA = vec3(0.98, 0.52, 0.16) * 0.36;
    nebB = uDanger * 0.42;
    gridGain = 0.26;
  } else if (theme == 3) {
    bgDeep = vec3(0.018, 0.012, 0.040);
    nebA = vec3(0.62, 0.35, 0.98) * 0.35;
    nebB = uAccent * 0.32;
    gridGain = 0.30;
  }

  float n1 = fbm(p * 2.4 + vec2(uTime * 0.045, -uTime * 0.032));
  float n2 = fbm(p * 4.8 - vec2(uTime * 0.03, uTime * 0.05) + n1 * 1.4);
  vec3 col = bgDeep;
  col += nebA * smoothstep(0.28, 0.85, n1) * (0.65 + 0.4 * uBloom);
  col += nebB * smoothstep(0.35, 0.88, n2) * (0.65 + 0.55 * uComboHeat);

  vec2 gCoord = p * 9.5;
  vec2 gFract = abs(fract(gCoord - 0.5) - 0.5) / max(fwidth(gCoord), vec2(0.002));
  float cartLine = 1.0 - min(min(gFract.x, gFract.y), 1.0);

  float rad = length(p);
  float ringF = abs(fract(rad * 4.2 - uTime * 0.06) - 0.5) / max(fwidth(rad * 4.2), 0.004);
  float polarRing = (1.0 - clamp(ringF, 0.0, 1.0)) * smoothstep(0.92, 0.12, rad);

  float gridEnergy = (cartLine * 0.55 + polarRing * 0.85) * gridGain * uBloom;
  vec3 gridTint = mix(uAccent, uDanger, clamp(uComboHeat * 0.55, 0.0, 0.65));
  col += gridTint * gridEnergy * (0.45 + 0.55 * exp(-shipDist * 2.4));

  col += uAccent * exp(-shipDist * shipDist * 26.0) * 0.24 * uBloom;

  vec2 sCell = floor((p + vec2(uTime * 0.012, 0.0)) * 52.0);
  vec2 sLocal = fract((p + vec2(uTime * 0.012, 0.0)) * 52.0) - 0.5;
  float starSeed = hash21(sCell);
  if (starSeed > 0.965) {
    float twinkle = 0.55 + 0.45 * sin(uTime * 3.5 + starSeed * 62.0);
    float star = exp(-dot(sLocal, sLocal) * 65.0) * twinkle;
    col += mix(vec3(0.85, 0.94, 1.0), uAccent, 0.35) * star * 0.95;
  }

  float shGlow = shockRingGlow(uv, uShock0, aspect) + shockRingGlow(uv, uShock1, aspect);
  col += mix(uAccent, vec3(1.0, 0.92, 0.65), 0.45) * shGlow * (0.9 + 0.5 * uBloom);

  float vig = smoothstep(1.08, 0.28, length((vUv - 0.5) * vec2(1.15, 1.0)));
  col *= mix(0.58, 1.0, vig);

  col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
  col = pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2));
  outColor = vec4(col, 1.0);
}
`;

type GameMode = 'attract' | 'playing' | 'paused' | 'gameover';
type EnemyKind = 'swarmer' | 'lancer' | 'pulsar' | 'dreadnought';
type ShipShape = 'viper' | 'interceptor' | 'delta' | 'nova-wing';

interface HeroBlueprint {
  x: number;
  y: number;
  shape: ShipShape;
  hullColor: string;
  coreColor: string;
  scale: number;
  speed: number;
  fireRate: number;
  shields: number;
}

interface DroneBlueprint {
  sourceId: string;
  kind: 'swarmer' | 'lancer' | 'pulsar';
  x: number;
  y: number;
  color: string;
  scale: number;
  hp: number;
  speed: number;
}

interface BossBlueprint {
  sourceId: string;
  x: number;
  y: number;
  color: string;
  coreColor: string;
  scale: number;
  hp: number;
  spreadCount: number;
}

interface ShardBlueprint {
  sourceId: string;
  x: number;
  y: number;
  color: string;
  scale: number;
  value: number;
}

interface ArenaBlueprint {
  arenaTheme: string;
  difficulty: string;
  bloom: number;
  accentColor: string;
  dangerColor: string;
  hero: HeroBlueprint;
  drones: DroneBlueprint[];
  boss: BossBlueprint;
  shards: ShardBlueprint[];
}

interface Bullet {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  friendly: boolean;
  radius: number;
  damage: number;
  color: string;
}

interface Enemy {
  id: number;
  kind: EnemyKind;
  x: number;
  y: number;
  vx: number;
  vy: number;
  angle: number;
  hp: number;
  maxHp: number;
  radius: number;
  scale: number;
  color: string;
  coreColor: string;
  speedMul: number;
  spreadCount: number;
  fireTimer: number;
  phaseTimer: number;
  telegraphing: boolean;
  dashVx: number;
  dashVy: number;
  hitFlash: number;
}

interface Shard {
  x: number;
  y: number;
  vx: number;
  vy: number;
  color: string;
  scale: number;
  value: number;
  life: number;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  size: number;
  color: string;
}

interface FloatingText {
  x: number;
  y: number;
  vy: number;
  text: string;
  color: string;
  life: number;
  maxLife: number;
}

interface GhostTrail {
  x: number;
  y: number;
  angle: number;
  life: number;
}

interface Shockwave {
  nx: number;
  ny: number;
  radius: number;
  strength: number;
  maxRadius: number;
  speed: number;
}

interface SolarisGameState {
  mode: GameMode;
  width: number;
  height: number;
  score: number;
  highScore: number;
  combo: number;
  comboTimer: number;
  multiplier: number;
  wave: number;
  waveTimer: number;
  waveRemaining: number;
  spawnTimer: number;
  kills: number;
  shields: number;
  maxShields: number;
  invulnTimer: number;
  novaCharge: number;
  dashCooldown: number;
  dashTimer: number;
  hitStop: number;
  shake: number;
  shipX: number;
  shipY: number;
  shipVx: number;
  shipVy: number;
  shipAngle: number;
  fireCooldown: number;
  inputMode: 'mouse' | 'keys';
  keyMoveX: number;
  keyMoveY: number;
  mouseX: number;
  mouseY: number;
  mouseActive: boolean;
  mouseDown: boolean;
  nextEnemyId: number;
  enemies: Enemy[];
  bullets: Bullet[];
  shards: Shard[];
  particles: Particle[];
  floats: FloatingText[];
  ghosts: GhostTrail[];
  shocks: Shockwave[];
  overlayCanvas: HTMLCanvasElement | null;
  overlayCtx: CanvasRenderingContext2D | null;
  listenersBound: boolean;
  lastTelemetryAt: number;
  themeOverride: string | null;
  difficultyOverride: string | null;
  pendingSfx: string[];
  bp: ArenaBlueprint;
}

const THEME_MAP: Record<string, number> = {
  nebula: 0,
  'cyber-grid': 1,
  'solar-flare': 2,
  'void-prism': 3,
};

function numArg(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function strArg(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v.trim() : fallback;
}

function parseHexRgb(raw: unknown, fallback: [number, number, number]): [number, number, number] {
  if (typeof raw !== 'string') return fallback;
  const clean = raw.trim().replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(clean)) {
    return [
      parseInt(clean[0]! + clean[0]!, 16) / 255,
      parseInt(clean[1]! + clean[1]!, 16) / 255,
      parseInt(clean[2]! + clean[2]!, 16) / 255,
    ];
  }
  if (/^[0-9a-f]{6,8}$/i.test(clean)) {
    return [
      parseInt(clean.slice(0, 2), 16) / 255,
      parseInt(clean.slice(2, 4), 16) / 255,
      parseInt(clean.slice(4, 6), 16) / 255,
    ];
  }
  return fallback;
}

function rgbToHex(rgb: [number, number, number]): string {
  const c = (n: number) =>
    Math.max(0, Math.min(255, Math.round(n * 255)))
      .toString(16)
      .padStart(2, '0');
  return `#${c(rgb[0])}${c(rgb[1])}${c(rgb[2])}`;
}

function sanitizeColor(raw: unknown, fallbackHex: string): string {
  return rgbToHex(parseHexRgb(raw, parseHexRgb(fallbackHex, [0.22, 0.74, 0.97])));
}

function extractBlueprint(scene: WebEngineScene): ArenaBlueprint {
  const root = scene.firstTag('SolarisArena') ?? scene.nodes[0];
  const rArgs = (root?.args ?? {}) as Record<string, unknown>;
  const accentColor = sanitizeColor(rArgs.accentColor, '#38bdf8');
  const dangerColor = sanitizeColor(rArgs.dangerColor, '#fb7185');

  const heroNode = scene.firstTag('PlayerShip');
  const hArgs = (heroNode?.args ?? {}) as Record<string, unknown>;
  const rawShape = strArg(hArgs.shape, 'viper');
  const shape: ShipShape =
    rawShape === 'interceptor' || rawShape === 'delta' || rawShape === 'nova-wing'
      ? rawShape
      : 'viper';
  const hero: HeroBlueprint = {
    x: numArg(hArgs.x, 640),
    y: numArg(hArgs.y, 420),
    shape,
    hullColor: sanitizeColor(hArgs.hullColor, accentColor),
    coreColor: sanitizeColor(hArgs.coreColor, '#ffffff'),
    scale: Math.max(0.55, Math.min(2.5, numArg(hArgs.scale, 1.0))),
    speed: Math.max(0.4, Math.min(2.5, numArg(hArgs.speed, 1.0))),
    fireRate: Math.max(0.5, Math.min(2.5, numArg(hArgs.fireRate, 1.0))),
    shields: Math.max(1, Math.min(4, Math.round(numArg(hArgs.shields, 4)))),
  };

  const drones: DroneBlueprint[] = scene.byTag('EnemyDrone').map((n) => {
    const a = n.args as Record<string, unknown>;
    const rawKind = strArg(a.kind, 'swarmer');
    const kind: 'swarmer' | 'lancer' | 'pulsar' =
      rawKind === 'lancer' || rawKind === 'pulsar' ? rawKind : 'swarmer';
    const defaultCol = kind === 'pulsar' ? '#c084fc' : kind === 'lancer' ? '#f472b6' : dangerColor;
    return {
      sourceId: n.sourceId,
      kind,
      x: numArg(a.x, 290),
      y: numArg(a.y, 240),
      color: sanitizeColor(a.color, defaultCol),
      scale: Math.max(0.55, Math.min(2.5, numArg(a.scale, 1.0))),
      hp: Math.max(1, Math.round(numArg(a.hp, kind === 'pulsar' ? 5 : kind === 'lancer' ? 3 : 2))),
      speed: Math.max(0.4, Math.min(2.5, numArg(a.speed, 1.0))),
    };
  });

  const bossNode = scene.firstTag('BossShip');
  const bArgs = (bossNode?.args ?? {}) as Record<string, unknown>;
  const boss: BossBlueprint = {
    sourceId: bossNode?.sourceId ?? 'boss',
    x: numArg(bArgs.x, 640),
    y: numArg(bArgs.y, 175),
    color: sanitizeColor(bArgs.color, dangerColor),
    coreColor: sanitizeColor(bArgs.coreColor, '#fcd34d'),
    scale: Math.max(0.65, Math.min(2.2, numArg(bArgs.scale, 1.0))),
    hp: Math.max(12, Math.round(numArg(bArgs.hp, 42))),
    spreadCount: Math.max(3, Math.min(13, Math.round(numArg(bArgs.spreadCount, 7)))),
  };

  const shards: ShardBlueprint[] = scene.byTag('SolarShard').map((n) => {
    const a = n.args as Record<string, unknown>;
    return {
      sourceId: n.sourceId,
      x: numArg(a.x, 470),
      y: numArg(a.y, 530),
      color: sanitizeColor(a.color, '#fcd34d'),
      scale: Math.max(0.55, Math.min(2.5, numArg(a.scale, 1.0))),
      value: Math.max(2, Math.round(numArg(a.value, 10))),
    };
  });

  return {
    arenaTheme: strArg(rArgs.arenaTheme, 'nebula'),
    difficulty: strArg(rArgs.difficulty, 'arcade'),
    bloom: Math.max(0.2, Math.min(1.8, numArg(rArgs.bloom, 1.05))),
    accentColor,
    dangerColor,
    hero,
    drones,
    boss,
    shards,
  };
}

function createInitialState(scene: WebEngineScene): SolarisGameState {
  const bp = extractBlueprint(scene);
  return {
    mode: 'attract',
    width: VIRTUAL_W,
    height: VIRTUAL_H,
    score: 0,
    highScore: 0,
    combo: 0,
    comboTimer: 0,
    multiplier: 1,
    wave: 1,
    waveTimer: 0,
    waveRemaining: 8,
    spawnTimer: 0.4,
    kills: 0,
    shields: bp.hero.shields,
    maxShields: bp.hero.shields,
    invulnTimer: 0,
    novaCharge: 65,
    dashCooldown: 0,
    dashTimer: 0,
    hitStop: 0,
    shake: 0,
    shipX: bp.hero.x,
    shipY: bp.hero.y,
    shipVx: 0,
    shipVy: 0,
    shipAngle: -Math.PI * 0.5,
    fireCooldown: 0,
    inputMode: 'mouse',
    keyMoveX: 0,
    keyMoveY: 0,
    mouseX: bp.hero.x,
    mouseY: bp.hero.y,
    mouseActive: false,
    mouseDown: false,
    nextEnemyId: 1,
    enemies: [],
    bullets: [],
    shards: [],
    particles: [],
    floats: [],
    ghosts: [],
    shocks: [],
    overlayCanvas: null,
    overlayCtx: null,
    listenersBound: false,
    lastTelemetryAt: 0,
    themeOverride: null,
    difficultyOverride: null,
    pendingSfx: [],
    bp,
  };
}

function drawPlayerShip(
  g: CanvasRenderingContext2D,
  opts: {
    x: number;
    y: number;
    angle: number;
    shape: ShipShape;
    hullColor: string;
    coreColor: string;
    scale: number;
    bloom: number;
    novaReady: boolean;
    time: number;
  },
): void {
  g.save();
  g.translate(opts.x, opts.y);
  g.rotate(opts.angle);
  g.scale(opts.scale, opts.scale);
  g.shadowBlur = 18 * opts.bloom;
  g.shadowColor = opts.hullColor;
  g.fillStyle = 'rgba(10, 20, 38, 0.92)';
  g.strokeStyle = opts.novaReady ? '#fcd34d' : opts.hullColor;
  g.lineWidth = 2.4;

  g.beginPath();
  if (opts.shape === 'interceptor') {
    g.moveTo(22, 0);
    g.lineTo(-4, -7);
    g.lineTo(-14, -15);
    g.lineTo(-8, 0);
    g.lineTo(-14, 15);
    g.lineTo(-4, 7);
  } else if (opts.shape === 'delta') {
    g.moveTo(21, 0);
    g.lineTo(-14, -14);
    g.lineTo(-11, 0);
    g.lineTo(-14, 14);
  } else if (opts.shape === 'nova-wing') {
    g.moveTo(18, 0);
    g.lineTo(5, -6);
    g.lineTo(-4, -17);
    g.lineTo(-12, -10);
    g.lineTo(-8, 0);
    g.lineTo(-12, 10);
    g.lineTo(-4, 17);
    g.lineTo(5, 6);
  } else {
    // Classic viper
    g.moveTo(19, 0);
    g.lineTo(-12, -12);
    g.lineTo(-6, 0);
    g.lineTo(-12, 12);
  }
  g.closePath();
  g.fill();
  g.stroke();

  g.fillStyle = opts.coreColor;
  g.beginPath();
  g.arc(3, 0, 3.2, 0, Math.PI * 2);
  g.fill();

  if (opts.novaReady) {
    g.strokeStyle = 'rgba(252, 211, 77, 0.65)';
    g.lineWidth = 1.6;
    g.beginPath();
    g.arc(0, 0, 24 + Math.sin(opts.time * 7) * 2.5, 0, Math.PI * 2);
    g.stroke();
  }
  g.restore();
}

function drawEnemyEntity(
  g: CanvasRenderingContext2D,
  opts: {
    kind: EnemyKind;
    x: number;
    y: number;
    angle: number;
    color: string;
    coreColor: string;
    scale: number;
    bloom: number;
    hitFlash: number;
    telegraphing: boolean;
    time: number;
  },
): void {
  g.save();
  if (opts.kind === 'lancer' && opts.telegraphing) {
    g.strokeStyle = 'rgba(251, 113, 133, 0.55)';
    g.lineWidth = 1.5;
    g.setLineDash([6, 6]);
    g.beginPath();
    g.moveTo(opts.x, opts.y);
    g.lineTo(opts.x + Math.cos(opts.angle) * 340, opts.y + Math.sin(opts.angle) * 340);
    g.stroke();
    g.setLineDash([]);
  }
  g.translate(opts.x, opts.y);
  g.rotate(opts.angle);
  g.scale(opts.scale, opts.scale);
  const col = opts.hitFlash > 0.25 ? '#ffffff' : opts.color;
  g.shadowBlur = (opts.kind === 'dreadnought' ? 24 : 14) * opts.bloom;
  g.shadowColor = col;
  g.strokeStyle = col;
  g.fillStyle = opts.hitFlash > 0.25 ? 'rgba(255,255,255,0.7)' : 'rgba(15, 20, 36, 0.85)';
  g.lineWidth = opts.kind === 'dreadnought' ? 3 : 2.2;

  if (opts.kind === 'swarmer') {
    g.beginPath();
    g.moveTo(14, 0);
    g.lineTo(-10, -9);
    g.lineTo(-5, 0);
    g.lineTo(-10, 9);
    g.closePath();
    g.fill();
    g.stroke();
  } else if (opts.kind === 'lancer') {
    g.beginPath();
    g.moveTo(18, 0);
    g.lineTo(0, -10);
    g.lineTo(-14, 0);
    g.lineTo(0, 10);
    g.closePath();
    g.fill();
    g.stroke();
  } else if (opts.kind === 'pulsar') {
    g.beginPath();
    for (let k = 0; k < 6; k++) {
      const a = (k / 6) * Math.PI * 2;
      const px = Math.cos(a) * 20;
      const py = Math.sin(a) * 20;
      if (k === 0) g.moveTo(px, py);
      else g.lineTo(px, py);
    }
    g.closePath();
    g.fill();
    g.stroke();
    g.fillStyle = col;
    g.beginPath();
    g.arc(0, 0, 5.5, 0, Math.PI * 2);
    g.fill();
  } else {
    g.beginPath();
    for (let k = 0; k < 8; k++) {
      const a = (k / 8) * Math.PI * 2;
      const r = k % 2 === 0 ? 40 : 28;
      const px = Math.cos(a) * r;
      const py = Math.sin(a) * r;
      if (k === 0) g.moveTo(px, py);
      else g.lineTo(px, py);
    }
    g.closePath();
    g.fill();
    g.stroke();
    g.strokeStyle = opts.coreColor;
    g.lineWidth = 2.5;
    g.beginPath();
    g.arc(0, 0, 16, opts.time * 2, opts.time * 2 + Math.PI * 1.35);
    g.stroke();
  }
  g.restore();
}

function drawShardEntity(
  g: CanvasRenderingContext2D,
  x: number,
  y: number,
  color: string,
  scale: number,
  bloom: number,
  time: number,
): void {
  g.save();
  g.translate(x, y);
  g.rotate(time * 4.5 + x * 0.04);
  g.scale(scale, scale);
  g.shadowBlur = 12 * bloom;
  g.shadowColor = color;
  g.fillStyle = color;
  g.beginPath();
  g.moveTo(0, -7);
  g.lineTo(5.5, 0);
  g.lineTo(0, 7);
  g.lineTo(-5.5, 0);
  g.closePath();
  g.fill();
  g.restore();
}

function pushSfx(st: SolarisGameState, name: string): void {
  if (st.mode !== 'playing') return;
  if (st.pendingSfx.length < 8) st.pendingSfx.push(name);
}

function addShock(st: SolarisGameState, x: number, y: number, maxRadius: number, speed: number): void {
  st.shocks.unshift({
    nx: Math.max(0, Math.min(1, x / Math.max(1, st.width))),
    ny: Math.max(0, Math.min(1, y / Math.max(1, st.height))),
    radius: 0.02,
    strength: 1.0,
    maxRadius,
    speed,
  });
  if (st.shocks.length > 2) st.shocks.pop();
}

function spawnParticles(
  st: SolarisGameState,
  x: number,
  y: number,
  color: string,
  count: number,
  speedMin: number,
  speedMax: number,
  sizeBase = 3,
): void {
  for (let i = 0; i < count; i++) {
    if (st.particles.length > 260) break;
    const a = Math.random() * Math.PI * 2;
    const spd = speedMin + Math.random() * (speedMax - speedMin);
    const maxLife = 0.25 + Math.random() * 0.45;
    st.particles.push({
      x,
      y,
      vx: Math.cos(a) * spd,
      vy: Math.sin(a) * spd,
      life: maxLife,
      maxLife,
      size: sizeBase * (0.55 + Math.random() * 0.9),
      color,
    });
  }
}

function addFloat(st: SolarisGameState, x: number, y: number, text: string, color: string): void {
  if (st.floats.length > 24) st.floats.shift();
  st.floats.push({ x, y, vy: -42, text, color, life: 0.85, maxLife: 0.85 });
}

function scalePt(st: SolarisGameState, vx: number, vy: number): [number, number] {
  return [(vx / VIRTUAL_W) * st.width, (vy / VIRTUAL_H) * st.height];
}

function findDroneArchetype(bp: ArenaBlueprint, kind: 'swarmer' | 'lancer' | 'pulsar'): DroneBlueprint | null {
  return bp.drones.find((d) => d.kind === kind) ?? null;
}

function startRun(st: SolarisGameState, mode: GameMode = 'playing'): void {
  const bp = st.bp;
  const [hx, hy] = scalePt(st, bp.hero.x, bp.hero.y);
  st.mode = mode;
  st.score = 0;
  st.combo = 0;
  st.comboTimer = 0;
  st.multiplier = 1;
  st.wave = 1;
  st.waveTimer = 0;
  st.waveRemaining = Math.max(5, 9 - bp.drones.length);
  st.spawnTimer = 0.55;
  st.kills = 0;
  st.shields = bp.hero.shields;
  st.maxShields = bp.hero.shields;
  st.invulnTimer = 1.25;
  st.novaCharge = mode === 'playing' ? 50 : 80;
  st.dashCooldown = 0;
  st.dashTimer = 0;
  st.hitStop = 0;
  st.shake = 0;
  st.shipX = hx;
  st.shipY = hy;
  st.shipVx = 0;
  st.shipVy = 0;
  st.shipAngle = -Math.PI * 0.5;
  st.enemies = [];
  st.bullets = [];
  st.shards = [];
  st.particles = [];
  st.floats = [];
  st.ghosts = [];
  st.shocks = [];

  // Spawn authored opening formation from `scene.pc`!
  for (const d of bp.drones) {
    const [ex, ey] = scalePt(st, d.x, d.y);
    st.enemies.push({
      id: st.nextEnemyId++,
      kind: d.kind,
      x: ex,
      y: ey,
      vx: 0,
      vy: 0,
      angle: Math.atan2(hy - ey, hx - ex),
      hp: d.hp,
      maxHp: d.hp,
      radius: (d.kind === 'pulsar' ? 20 : d.kind === 'lancer' ? 15 : 13) * d.scale,
      scale: d.scale,
      color: d.color,
      coreColor: '#ffffff',
      speedMul: d.speed,
      spreadCount: 6,
      fireTimer: 1.0 + Math.random() * 1.1,
      phaseTimer: 0.8 + Math.random() * 0.8,
      telegraphing: false,
      dashVx: 0,
      dashVy: 0,
      hitFlash: 0,
    });
  }
  for (const s of bp.shards) {
    const [sx, sy] = scalePt(st, s.x, s.y);
    st.shards.push({
      x: sx,
      y: sy,
      vx: 0,
      vy: 0,
      color: s.color,
      scale: s.scale,
      value: s.value,
      life: 14,
    });
  }

  addShock(st, st.shipX, st.shipY, 0.65, 1.3);
  if (mode === 'playing') {
    pushSfx(st, 'start');
    addFloat(st, st.shipX, st.shipY - 38, 'WAVE 1 · ENGAGE', bp.hero.hullColor);
  }
}

function triggerDash(st: SolarisGameState): void {
  if (st.mode !== 'playing' || st.dashCooldown > 0) return;
  let dx = Math.cos(st.shipAngle);
  let dy = Math.sin(st.shipAngle);
  if (st.inputMode === 'keys') {
    const kLen = Math.hypot(st.keyMoveX, st.keyMoveY);
    if (kLen > 0.1) {
      dx = st.keyMoveX / kLen;
      dy = st.keyMoveY / kLen;
    }
  } else {
    const mdx = st.mouseX - st.shipX;
    const mdy = st.mouseY - st.shipY;
    const mLen = Math.hypot(mdx, mdy);
    if (mLen > 8) {
      dx = mdx / mLen;
      dy = mdy / mLen;
    }
  }
  st.shipAngle = Math.atan2(dy, dx);
  st.shipVx = dx * 920;
  st.shipVy = dy * 920;
  st.dashTimer = 0.24;
  st.dashCooldown = 1.65;
  st.invulnTimer = Math.max(st.invulnTimer, 0.34);
  st.shake = Math.max(st.shake, 5);
  spawnParticles(st, st.shipX, st.shipY, st.bp.hero.hullColor, 16, 80, 260, 3.2);
  addShock(st, st.shipX, st.shipY, 0.28, 1.6);
  pushSfx(st, 'dash');
}

function triggerNova(st: SolarisGameState): void {
  if (st.mode !== 'playing' && st.mode !== 'attract') return;
  if (st.novaCharge < 100) return;
  st.novaCharge = 0;
  st.hitStop = 0.04;
  st.shake = 16;
  st.invulnTimer = Math.max(st.invulnTimer, 0.8);
  addShock(st, st.shipX, st.shipY, 1.05, 1.85);
  spawnParticles(st, st.shipX, st.shipY, '#fcd34d', 42, 140, 480, 4.2);
  spawnParticles(st, st.shipX, st.shipY, st.bp.hero.hullColor, 32, 90, 360, 3.4);
  pushSfx(st, 'nova');
  if (st.mode === 'playing') {
    addFloat(st, st.shipX, st.shipY - 46, 'SOLAR NOVA!', '#fcd34d');
  }

  for (let i = st.bullets.length - 1; i >= 0; i--) {
    const b = st.bullets[i]!;
    if (!b.friendly) {
      spawnParticles(st, b.x, b.y, '#fcd34d', 3, 30, 120, 2.0);
      st.bullets.splice(i, 1);
    }
  }

  for (let i = st.enemies.length - 1; i >= 0; i--) {
    const e = st.enemies[i]!;
    const dist = Math.hypot(e.x - st.shipX, e.y - st.shipY);
    if (dist < Math.max(st.width, st.height) * 0.65) {
      e.hp -= e.kind === 'dreadnought' ? 18 : 99;
      e.hitFlash = 1.0;
    }
  }
}

function spawnEnemy(st: SolarisGameState, kind: EnemyKind, diffMult: number): void {
  const bp = st.bp;
  const edge = Math.floor(Math.random() * 4);
  const pad = 34;
  let x = st.width * 0.5;
  let y = -pad;
  if (edge === 0) {
    x = pad + Math.random() * Math.max(40, st.width - pad * 2);
    y = -pad;
  } else if (edge === 1) {
    x = st.width + pad;
    y = pad + Math.random() * Math.max(40, st.height - pad * 2);
  } else if (edge === 2) {
    x = pad + Math.random() * Math.max(40, st.width - pad * 2);
    y = st.height + pad;
  } else {
    x = -pad;
    y = pad + Math.random() * Math.max(40, st.height - pad * 2);
  }

  const waveScale = 1 + (st.wave - 1) * 0.14;
  if (kind === 'dreadnought') {
    const hp = Math.round((bp.boss.hp + st.wave * 6) * diffMult);
    st.enemies.push({
      id: st.nextEnemyId++,
      kind,
      x: st.width * 0.5,
      y: -60,
      vx: 0,
      vy: 60,
      angle: Math.PI * 0.5,
      hp,
      maxHp: hp,
      radius: 40 * bp.boss.scale,
      scale: bp.boss.scale,
      color: bp.boss.color,
      coreColor: bp.boss.coreColor,
      speedMul: 1.0,
      spreadCount: bp.boss.spreadCount,
      fireTimer: 1.4,
      phaseTimer: 0,
      telegraphing: false,
      dashVx: 0,
      dashVy: 0,
      hitFlash: 0,
    });
    pushSfx(st, 'boss');
    if (st.mode === 'playing') {
      addFloat(st, st.width * 0.5, 96, 'WARNING · DREADNOUGHT', bp.boss.color);
    }
    return;
  }

  const arch = findDroneArchetype(bp, kind);
  const baseHp = arch?.hp ?? (kind === 'pulsar' ? 5 : kind === 'lancer' ? 3 : 2);
  const scale = arch?.scale ?? 1.0;
  const color = arch?.color ?? (kind === 'pulsar' ? '#c084fc' : kind === 'lancer' ? '#f472b6' : bp.dangerColor);
  const hp = Math.max(1, Math.round(baseHp * waveScale * diffMult));
  st.enemies.push({
    id: st.nextEnemyId++,
    kind,
    x,
    y,
    vx: 0,
    vy: 0,
    angle: Math.atan2(st.shipY - y, st.shipX - x),
    hp,
    maxHp: hp,
    radius: (kind === 'pulsar' ? 20 : kind === 'lancer' ? 15 : 13) * scale,
    scale,
    color,
    coreColor: '#ffffff',
    speedMul: arch?.speed ?? 1.0,
    spreadCount: 6,
    fireTimer: 1.0 + Math.random() * 1.4,
    phaseTimer: 0.7 + Math.random() * 0.9,
    telegraphing: false,
    dashVx: 0,
    dashVy: 0,
    hitFlash: 0,
  });
}

function emitTelemetry(st: SolarisGameState, nowMs: number, force = false): void {
  if (typeof window === 'undefined') return;
  if (!force && st.pendingSfx.length === 0 && nowMs - st.lastTelemetryAt < 50) return;
  st.lastTelemetryAt = nowMs;
  const boss = st.enemies.find((e) => e.kind === 'dreadnought') ?? null;
  const sfx = st.pendingSfx.length > 0 ? st.pendingSfx.splice(0, st.pendingSfx.length) : [];
  window.dispatchEvent(
    new CustomEvent('dotwork:solaris-telemetry', {
      detail: {
        mode: st.mode,
        score: st.score,
        highScore: st.highScore,
        combo: st.combo,
        multiplier: st.multiplier,
        wave: st.wave,
        kills: st.kills,
        shields: st.shields,
        maxShields: st.maxShields,
        novaCharge: Math.round(st.novaCharge),
        dashReady: st.dashCooldown <= 0.01,
        dashCooldownPct: Math.max(0, Math.min(100, Math.round((1 - st.dashCooldown / 1.65) * 100))),
        bossActive: Boolean(boss),
        bossHp: boss ? Math.max(0, boss.hp) : 0,
        bossMaxHp: boss ? boss.maxHp : 0,
        sfx,
      },
    }),
  );
}

function entityHalfSize(node: WebEngineNode): number {
  const sc = Math.max(0.55, Math.min(2.5, numArg(node.args.scale, 1.0)));
  if (node.tag === 'BossShip') return 48 * sc;
  if (node.tag === 'PlayerShip') return 26 * sc;
  if (node.tag === 'SolarShard') return 16 * sc;
  const kind = strArg(node.args.kind, 'swarmer');
  return (kind === 'pulsar' ? 25 : 21) * sc;
}

export const plugin = defineWebEngine<SolarisGameState>({
  schema,
  surface: 'webgl2',
  sharedPool: true,
  animate: true,
  init(scene) {
    return createInitialState(scene);
  },
  onSceneUpdate(scene, st) {
    st.bp = extractBlueprint(scene);
    st.maxShields = st.bp.hero.shields;
    if (st.shields > st.maxShields) st.shields = st.maxShields;
  },
  onModeChange(mode, scene, st) {
    st.bp = extractBlueprint(scene);
    if (mode === 'preview') {
      startRun(st, 'attract');
      emitTelemetry(st, typeof performance !== 'undefined' ? performance.now() : 0, true);
    }
  },
  getNodeBounds(scene: WebEngineScene, _st: SolarisGameState, viewport: WebEngineViewport) {
    const sx = Math.max(0.01, viewport.width / VIRTUAL_W);
    const sy = Math.max(0.01, viewport.height / VIRTUAL_H);
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
    for (const tag of ['PlayerShip', 'EnemyDrone', 'BossShip', 'SolarShard'] as const) {
      for (const node of scene.byTag(tag)) {
        const cx = numArg(node.args.x, 640);
        const cy = numArg(node.args.y, 400);
        const half = entityHalfSize(node);
        out[node.sourceId] = {
          x: (cx - half) * sx,
          y: (cy - half) * sy,
          width: half * 2 * sx,
          height: half * 2 * sy,
        };
      }
    }
    return out;
  },
  describeNodeTransform(node: WebEngineNode) {
    const isEntity =
      node.tag === 'PlayerShip' ||
      node.tag === 'EnemyDrone' ||
      node.tag === 'BossShip' ||
      node.tag === 'SolarShard';
    return { canMove: isEntity, canResizeBox: false, canScale: isEntity };
  },
  planNodeTransform(gesture, node, _scene, _st, viewport) {
    const sx = Math.max(0.01, viewport.width / VIRTUAL_W);
    const sy = Math.max(0.01, viewport.height / VIRTUAL_H);
    const zoom = Math.max(0.1, viewport.zoom ?? 1);
    const curX = numArg(node.args.x, 640);
    const curY = numArg(node.args.y, 400);
    const curScale = numArg(node.args.scale, 1.0);
    const labelName = node.name ?? node.tag;

    const setNum = (arg: string, value: number) => ({
      op: 'setElementArg' as const,
      elementId: node.sourceId,
      arg,
      value: { kind: 'number' as const, value },
    });

    if (gesture.kind === 'move') {
      if (gesture.phase !== 'end') return null;
      const nextX = Math.max(40, Math.min(VIRTUAL_W - 40, Math.round(curX + gesture.dxScreen / (sx * zoom))));
      const nextY = Math.max(40, Math.min(VIRTUAL_H - 40, Math.round(curY + gesture.dyScreen / (sy * zoom))));
      return {
        kind: 'pcMutate',
        label: `Move ${labelName}`,
        ops: [setNum('x', nextX), setNum('y', nextY)],
      };
    }

    if (gesture.kind === 'nudge') {
      const dxPx = typeof gesture.dxPx === 'number' ? gesture.dxPx : 0;
      const dyPx = typeof gesture.dyPx === 'number' ? gesture.dyPx : 0;
      const nextX = Math.max(40, Math.min(VIRTUAL_W - 40, Math.round(curX + dxPx / sx)));
      const nextY = Math.max(40, Math.min(VIRTUAL_H - 40, Math.round(curY + dyPx / sy)));
      return {
        kind: 'pcMutate',
        label: `Nudge ${labelName}`,
        ops: [setNum('x', nextX), setNum('y', nextY)],
      };
    }

    if (gesture.kind === 'scale') {
      if (gesture.phase !== 'end') return null;
      const ratio = typeof gesture.scaleFactor === 'number' && Number.isFinite(gesture.scaleFactor)
        ? gesture.scaleFactor
        : 1;
      const nextScale = Math.max(0.6, Math.min(2.2, Math.round(curScale * ratio * 100) / 100));
      return {
        kind: 'pcMutate',
        label: `Scale ${labelName}`,
        ops: [setNum('scale', nextScale)],
      };
    }

    return null;
  },
  render(ctx) {
    const st = ctx.state;
    st.bp = extractBlueprint(ctx.scene);
    const bp = st.bp;
    const width = Math.max(240, ctx.width);
    const height = Math.max(180, ctx.height);
    if (Math.abs(st.width - width) > 2 || Math.abs(st.height - height) > 2) {
      const firstResize = st.enemies.length === 0 && st.score === 0;
      st.width = width;
      st.height = height;
      if (firstResize) {
        const [hx, hy] = scalePt(st, bp.hero.x, bp.hero.y);
        st.shipX = hx;
        st.shipY = hy;
      } else {
        st.shipX = Math.max(24, Math.min(width - 24, st.shipX));
        st.shipY = Math.max(24, Math.min(height - 24, st.shipY));
      }
    }

    const rawTheme = st.themeOverride ?? bp.arenaTheme;
    const themeIdx = THEME_MAP[rawTheme] ?? 0;
    const rawDiff = st.difficultyOverride ?? bp.difficulty;
    const diffMult = rawDiff === 'chill' ? 0.72 : rawDiff === 'hyper' ? 1.45 : 1.0;
    const bloom = bp.bloom;
    const accentRgb = parseHexRgb(bp.accentColor, [0.22, 0.74, 0.97]);
    const dangerRgb = parseHexRgb(bp.dangerColor, [0.98, 0.44, 0.52]);

    // Mount crisp DPR-matched 2D overlay canvas once over the WebGL2 shader canvas
    if (!st.overlayCanvas && ctx.canvas.parentElement && typeof document !== 'undefined') {
      const parent = ctx.canvas.parentElement;
      if (getComputedStyle(parent).position === 'static') {
        parent.style.position = 'relative';
      }
      const ov = document.createElement('canvas');
      ov.setAttribute('data-solaris-overlay', 'true');
      ov.style.position = 'absolute';
      ov.style.inset = '0';
      ov.style.width = '100%';
      ov.style.height = '100%';
      ov.style.pointerEvents = 'none';
      ov.style.zIndex = '2';
      parent.appendChild(ov);
      st.overlayCanvas = ov;
      st.overlayCtx = ov.getContext('2d');
      ctx.onDispose(() => {
        ov.remove();
        st.overlayCanvas = null;
        st.overlayCtx = null;
      });
    }

    // Bind command & right-click dash listeners once (keyboard input lives in code/solaris.ts per Wall 24)
    if (!st.listenersBound && typeof window !== 'undefined') {
      st.listenersBound = true;
      const onContextMenu = (e: MouseEvent) => {
        if (st.mode === 'playing') {
          e.preventDefault();
          triggerDash(st);
          emitTelemetry(st, performance.now(), true);
        }
      };
      const onCommand = (ev: Event) => {
        const detail = (
          ev as CustomEvent<{ command?: string; value?: string; moveX?: number; moveY?: number }>
        ).detail;
        const cmd = detail?.command;
        if (cmd === 'keys') {
          const mx = typeof detail?.moveX === 'number' ? detail.moveX : 0;
          const my = typeof detail?.moveY === 'number' ? detail.moveY : 0;
          st.keyMoveX = mx;
          st.keyMoveY = my;
          if (mx !== 0 || my !== 0) st.inputMode = 'keys';
          return;
        }
        if (cmd === 'start' || cmd === 'restart') {
          startRun(st, 'playing');
        } else if (cmd === 'pause') {
          if (st.mode === 'playing') st.mode = 'paused';
        } else if (cmd === 'resume') {
          if (st.mode === 'paused') st.mode = 'playing';
        } else if (cmd === 'togglePause') {
          if (st.mode === 'playing') st.mode = 'paused';
          else if (st.mode === 'paused') st.mode = 'playing';
        } else if (cmd === 'nova') {
          if (st.mode === 'attract' || st.mode === 'gameover') {
            startRun(st, 'playing');
          } else {
            triggerNova(st);
          }
        } else if (cmd === 'dash') {
          triggerDash(st);
        } else if (cmd === 'setTheme' && detail?.value) {
          st.themeOverride = detail.value;
        } else if (cmd === 'setDifficulty' && detail?.value) {
          st.difficultyOverride = detail.value;
        }
        emitTelemetry(st, performance.now(), true);
      };
      window.addEventListener('dotwork:solaris-command', onCommand);
      ctx.canvas.addEventListener('contextmenu', onContextMenu);
      ctx.onDispose(() => {
        window.removeEventListener('dotwork:solaris-command', onCommand);
        ctx.canvas.removeEventListener('contextmenu', onContextMenu);
        st.listenersBound = false;
      });
    }

    // DESIGN-MODE ENTITY EDITOR: when editing `scene.pc` directly in Studio Design mode,
    // freeze gameplay and render every authored `.pc` entity cleanly at its editable (x, y) coords!
    const isDesignEditor = ctx.mode === 'design';
    const sx = width / VIRTUAL_W;
    const sy = height / VIRTUAL_H;

    if (isDesignEditor) {
      const [hx, hy] = scalePt(st, bp.hero.x, bp.hero.y);
      if (ctx.gl) {
        const gl = ctx.gl;
        const prog = ctx.compileProgram(ARENA_VERT, ARENA_FRAG, 'solaris-arena-v1');
        gl.useProgram(prog);
        const u = (name: string) => gl.getUniformLocation(prog, name);
        gl.uniform2f(u('uSize'), width, height);
        gl.uniform1f(u('uTime'), 0.0);
        gl.uniform1f(u('uTheme'), themeIdx);
        gl.uniform1f(u('uBloom'), bloom);
        gl.uniform1f(u('uComboHeat'), 0.12);
        gl.uniform2f(u('uShipPos'), hx / width, hy / height);
        gl.uniform3f(u('uAccent'), accentRgb[0], accentRgb[1], accentRgb[2]);
        gl.uniform3f(u('uDanger'), dangerRgb[0], dangerRgb[1], dangerRgb[2]);
        gl.uniform4f(u('uShock0'), 0.5, 0.5, 0, 0);
        gl.uniform4f(u('uShock1'), 0.5, 0.5, 0, 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }

      if (st.overlayCanvas && st.overlayCtx) {
        const dpr = Math.max(1, Math.min(2, ctx.dpr || 1));
        const bw = Math.round(width * dpr);
        const bh = Math.round(height * dpr);
        if (st.overlayCanvas.width !== bw || st.overlayCanvas.height !== bh) {
          st.overlayCanvas.width = bw;
          st.overlayCanvas.height = bh;
        }
        const g = st.overlayCtx;
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
        g.clearRect(0, 0, width, height);

        const drawLabel = (lx: number, ly: number, text: string, color: string) => {
          g.save();
          g.font = '600 10px "JetBrains Mono", ui-monospace, SFMono-Regular, monospace';
          g.textAlign = 'center';
          g.fillStyle = color;
          g.globalAlpha = 0.82;
          g.fillText(text, lx, ly);
          g.restore();
        };

        // Solar Shards (completely still in Design mode)
        for (const sh of bp.shards) {
          const x = sh.x * sx;
          const y = sh.y * sy;
          drawShardEntity(g, x, y, sh.color, sh.scale, bloom, 0);
          drawLabel(x, y + 20 * sh.scale, 'SHARD', sh.color);
        }

        // Enemy Drones (completely still in Design mode)
        for (const d of bp.drones) {
          const x = d.x * sx;
          const y = d.y * sy;
          const angle = Math.atan2(hy - y, hx - x);
          drawEnemyEntity(g, {
            kind: d.kind,
            x,
            y,
            angle: d.kind === 'pulsar' ? 0 : angle,
            color: d.color,
            coreColor: '#ffffff',
            scale: d.scale,
            bloom,
            hitFlash: 0,
            telegraphing: d.kind === 'lancer',
            time: 0,
          });
          drawLabel(x, y + 28 * d.scale, d.kind.toUpperCase(), d.color);
        }

        // Boss Ship (completely still in Design mode)
        const bx = bp.boss.x * sx;
        const by = bp.boss.y * sy;
        drawEnemyEntity(g, {
          kind: 'dreadnought',
          x: bx,
          y: by,
          angle: Math.PI * 0.5,
          color: bp.boss.color,
          coreColor: bp.boss.coreColor,
          scale: bp.boss.scale,
          bloom,
          hitFlash: 0,
          telegraphing: false,
          time: 0,
        });
        drawLabel(bx, by + 54 * bp.boss.scale, 'DREADNOUGHT BOSS', bp.boss.color);

        // Player Ship (completely still in Design mode)
        drawPlayerShip(g, {
          x: hx,
          y: hy,
          angle: -Math.PI * 0.5,
          shape: bp.hero.shape,
          hullColor: bp.hero.hullColor,
          coreColor: bp.hero.coreColor,
          scale: bp.hero.scale,
          bloom,
          novaReady: false,
          time: 0,
        });
        drawLabel(hx, hy + 30 * bp.hero.scale, `HERO · ${bp.hero.shape.toUpperCase()}`, bp.hero.hullColor);
      }
      return;
    }

    // LIVE PLAYABLE MODE (Preview or mounted inside `app.pc`)
    const ptr = ctx.ui?.pointer;
    if (ptr && ptr.inside) {
      const nextMx = ptr.x * width;
      const nextMy = ptr.y * height;
      if (Math.hypot(nextMx - st.mouseX, nextMy - st.mouseY) > 1.5) {
        st.inputMode = 'mouse';
      }
      st.mouseX = nextMx;
      st.mouseY = nextMy;
      st.mouseActive = true;
      st.mouseDown = Boolean(ptr.pressed);
    } else if (ptr) {
      st.mouseDown = Boolean(ptr.pressed);
    }

    const rawDt = Math.min(0.05, Math.max(0.001, ctx.dt || 0.016));
    if (st.mode !== 'paused') {
      if (st.hitStop > 0) {
        st.hitStop = Math.max(0, st.hitStop - rawDt);
      } else {
        const dt = rawDt;
        const isAttract = st.mode === 'attract';
        const isLive = st.mode === 'playing' || isAttract;

        st.invulnTimer = Math.max(0, st.invulnTimer - dt);
        st.dashCooldown = Math.max(0, st.dashCooldown - dt);
        st.dashTimer = Math.max(0, st.dashTimer - dt);
        st.shake = Math.max(0, st.shake - dt * 28);
        if (st.comboTimer > 0) {
          st.comboTimer -= dt;
          if (st.comboTimer <= 0) {
            st.combo = 0;
            st.multiplier = 1;
          }
        }

        for (let i = st.shocks.length - 1; i >= 0; i--) {
          const sh = st.shocks[i]!;
          sh.radius += dt * sh.speed;
          sh.strength = Math.max(0, 1 - sh.radius / sh.maxRadius);
          if (sh.radius >= sh.maxRadius) st.shocks.splice(i, 1);
        }

        if (isLive) {
          const maxSpd = 380 * bp.hero.speed;
          if (st.dashTimer > 0) {
            st.shipVx *= Math.pow(0.08, dt);
            st.shipVy *= Math.pow(0.08, dt);
            st.ghosts.push({ x: st.shipX, y: st.shipY, angle: st.shipAngle, life: 0.24 });
          } else if (isAttract) {
            let goalX = width * (0.5 + Math.cos(ctx.time * 0.85) * 0.24);
            let goalY = height * (0.5 + Math.sin(ctx.time * 1.15) * 0.22);
            if (st.shards.length > 0) {
              const s0 = st.shards[0]!;
              goalX = s0.x;
              goalY = s0.y;
            }
            for (const e of st.enemies) {
              const d = Math.hypot(st.shipX - e.x, st.shipY - e.y);
              if (d < 150 && d > 1) {
                goalX += ((st.shipX - e.x) / d) * 180;
                goalY += ((st.shipY - e.y) / d) * 180;
              }
            }
            const dx = goalX - st.shipX;
            const dy = goalY - st.shipY;
            st.shipVx += (dx * 3.8 - st.shipVx) * Math.min(1, dt * 6);
            st.shipVy += (dy * 3.8 - st.shipVy) * Math.min(1, dt * 6);
            if (st.novaCharge >= 100 && st.enemies.length >= 4) {
              triggerNova(st);
            }
          } else if (st.inputMode === 'keys') {
            const kx = st.keyMoveX;
            const ky = st.keyMoveY;
            const kLen = Math.hypot(kx, ky) || 1;
            const targetVx = (kx / kLen) * maxSpd * (kx !== 0 || ky !== 0 ? 1 : 0);
            const targetVy = (ky / kLen) * maxSpd * (kx !== 0 || ky !== 0 ? 1 : 0);
            st.shipVx += (targetVx - st.shipVx) * Math.min(1, dt * 11);
            st.shipVy += (targetVy - st.shipVy) * Math.min(1, dt * 11);
          } else if (st.mouseActive) {
            const dx = st.mouseX - st.shipX;
            const dy = st.mouseY - st.shipY;
            const dist = Math.hypot(dx, dy);
            const desiredSpd = Math.min(maxSpd, dist * 5.2);
            const targetVx = dist > 4 ? (dx / dist) * desiredSpd : 0;
            const targetVy = dist > 4 ? (dy / dist) * desiredSpd : 0;
            st.shipVx += (targetVx - st.shipVx) * Math.min(1, dt * 12);
            st.shipVy += (targetVy - st.shipVy) * Math.min(1, dt * 12);
          }

          st.shipX = Math.max(22, Math.min(width - 22, st.shipX + st.shipVx * dt));
          st.shipY = Math.max(22, Math.min(height - 22, st.shipY + st.shipVy * dt));

          let nearest: Enemy | null = null;
          let nearestDist = Infinity;
          for (const e of st.enemies) {
            const d = Math.hypot(e.x - st.shipX, e.y - st.shipY);
            if (d < nearestDist) {
              nearestDist = d;
              nearest = e;
            }
          }
          if (nearest) {
            const targetAngle = Math.atan2(nearest.y - st.shipY, nearest.x - st.shipX);
            let delta = targetAngle - st.shipAngle;
            while (delta > Math.PI) delta -= Math.PI * 2;
            while (delta < -Math.PI) delta += Math.PI * 2;
            st.shipAngle += delta * Math.min(1, dt * 16);
          } else if (Math.hypot(st.shipVx, st.shipVy) > 20) {
            st.shipAngle = Math.atan2(st.shipVy, st.shipVx);
          }

          if (Math.random() < 0.7) {
            const backX = st.shipX - Math.cos(st.shipAngle) * 14 * bp.hero.scale;
            const backY = st.shipY - Math.sin(st.shipAngle) * 14 * bp.hero.scale;
            spawnParticles(st, backX, backY, bp.hero.hullColor, 1, 20, 85, 2.2);
          }

          st.fireCooldown -= dt;
          const wantsFire = nearest !== null || st.mouseDown;
          const baseInterval = (st.mouseDown ? 0.105 : 0.145) / bp.hero.fireRate;
          if (wantsFire && st.fireCooldown <= 0) {
            st.fireCooldown = baseInterval;
            const cos = Math.cos(st.shipAngle);
            const sin = Math.sin(st.shipAngle);
            const perpX = -sin * 7 * bp.hero.scale;
            const perpY = cos * 7 * bp.hero.scale;
            const bSpd = 680;
            for (const side of [-1, 1]) {
              st.bullets.push({
                x: st.shipX + cos * 14 * bp.hero.scale + perpX * side,
                y: st.shipY + sin * 14 * bp.hero.scale + perpY * side,
                vx: cos * bSpd,
                vy: sin * bSpd,
                life: 1.25,
                friendly: true,
                radius: 3.6,
                damage: 1,
                color: bp.hero.hullColor,
              });
            }
            pushSfx(st, 'fire');
          }

          st.waveTimer += dt;
          st.spawnTimer -= dt;
          const hasBoss = st.enemies.some((e) => e.kind === 'dreadnought');
          if (st.waveRemaining > 0 && st.spawnTimer <= 0 && !hasBoss) {
            const cap = isAttract ? 6 : 16 + st.wave * 2;
            if (st.enemies.length < cap) {
              const isBossWave = st.wave % 4 === 0 && st.waveRemaining === 1 && !isAttract;
              if (isBossWave) {
                spawnEnemy(st, 'dreadnought', diffMult);
              } else {
                const r = Math.random();
                const kind: EnemyKind =
                  st.wave >= 3 && r > 0.74
                    ? 'pulsar'
                    : st.wave >= 2 && r > 0.45
                      ? 'lancer'
                      : 'swarmer';
                spawnEnemy(st, kind, diffMult);
              }
              st.waveRemaining -= 1;
              st.spawnTimer = Math.max(0.28, (1.15 - st.wave * 0.06) / diffMult);
            }
          } else if (st.waveRemaining <= 0 && st.enemies.length === 0) {
            st.wave += 1;
            st.waveRemaining = 8 + st.wave * 3;
            st.spawnTimer = 0.85;
            st.shields = Math.min(st.maxShields, st.shields + 1);
            addShock(st, st.shipX, st.shipY, 0.75, 1.35);
            pushSfx(st, 'wave');
            if (st.mode === 'playing') {
              addFloat(st, st.shipX, st.shipY - 44, `WAVE ${st.wave} · SHIELD +1`, '#34d399');
            }
          }
        }

        // Update enemies
        for (let i = st.enemies.length - 1; i >= 0; i--) {
          const e = st.enemies[i]!;
          e.hitFlash = Math.max(0, e.hitFlash - dt * 5);
          const dx = st.shipX - e.x;
          const dy = st.shipY - e.y;
          const dist = Math.hypot(dx, dy) || 1;
          const toShipAngle = Math.atan2(dy, dx);

          if (e.kind === 'swarmer') {
            const spd = (112 + st.wave * 6) * diffMult * e.speedMul;
            e.vx += ((dx / dist) * spd - e.vx) * Math.min(1, dt * 3.8);
            e.vy += ((dy / dist) * spd - e.vy) * Math.min(1, dt * 3.8);
            e.angle = Math.atan2(e.vy, e.vx);
          } else if (e.kind === 'lancer') {
            e.phaseTimer -= dt;
            if (!e.telegraphing && e.phaseTimer <= 0 && dist < 380) {
              e.telegraphing = true;
              e.phaseTimer = 0.62;
              e.angle = toShipAngle;
              e.dashVx = Math.cos(toShipAngle) * 430 * diffMult * e.speedMul;
              e.dashVy = Math.sin(toShipAngle) * 430 * diffMult * e.speedMul;
              e.vx *= 0.2;
              e.vy *= 0.2;
            } else if (e.telegraphing) {
              if (e.phaseTimer <= 0) {
                e.telegraphing = false;
                e.phaseTimer = 1.65;
                e.vx = e.dashVx;
                e.vy = e.dashVy;
              }
            } else {
              e.vx += ((dx / dist) * 85 * diffMult * e.speedMul - e.vx) * Math.min(1, dt * 2.5);
              e.vy += ((dy / dist) * 85 * diffMult * e.speedMul - e.vy) * Math.min(1, dt * 2.5);
              e.angle = toShipAngle;
            }
          } else if (e.kind === 'pulsar') {
            const orbitDist = 210;
            const pull = dist > orbitDist ? 1 : -0.6;
            const tx = ((dx / dist) * pull * 75 - (dy / dist) * 62) * e.speedMul;
            const ty = ((dy / dist) * pull * 75 + (dx / dist) * 62) * e.speedMul;
            e.vx += (tx - e.vx) * Math.min(1, dt * 3.0);
            e.vy += (ty - e.vy) * Math.min(1, dt * 3.0);
            e.angle += dt * 1.4;
            e.fireTimer -= dt;
            if (e.fireTimer <= 0 && st.mode !== 'gameover') {
              e.fireTimer = Math.max(1.2, 2.35 / diffMult);
              for (let k = 0; k < 6; k++) {
                const a = e.angle + (k / 6) * Math.PI * 2;
                st.bullets.push({
                  x: e.x + Math.cos(a) * e.radius,
                  y: e.y + Math.sin(a) * e.radius,
                  vx: Math.cos(a) * 195 * diffMult,
                  vy: Math.sin(a) * 195 * diffMult,
                  life: 3.4,
                  friendly: false,
                  radius: 4.5,
                  damage: 1,
                  color: e.color,
                });
              }
            }
          } else if (e.kind === 'dreadnought') {
            e.phaseTimer += dt;
            const targetX = width * (0.5 + Math.sin(e.phaseTimer * 0.65) * 0.28);
            const targetY = Math.min(155, height * 0.26);
            e.vx += ((targetX - e.x) * 2.4 - e.vx) * Math.min(1, dt * 3);
            e.vy += ((targetY - e.y) * 2.4 - e.vy) * Math.min(1, dt * 3);
            e.angle = toShipAngle;
            e.fireTimer -= dt;
            if (e.fireTimer <= 0 && st.mode !== 'gameover') {
              e.fireTimer = Math.max(0.75, 1.35 / diffMult);
              const spread = e.spreadCount;
              for (let k = 0; k < spread; k++) {
                const a = toShipAngle + (k - (spread - 1) * 0.5) * 0.19;
                st.bullets.push({
                  x: e.x + Math.cos(a) * 34 * e.scale,
                  y: e.y + Math.sin(a) * 34 * e.scale,
                  vx: Math.cos(a) * 240 * diffMult,
                  vy: Math.sin(a) * 240 * diffMult,
                  life: 3.6,
                  friendly: false,
                  radius: 5.5,
                  damage: 1,
                  color: e.color,
                });
              }
            }
          }

          e.x += e.vx * dt;
          e.y += e.vy * dt;

          const shipDist = Math.hypot(e.x - st.shipX, e.y - st.shipY);
          if (shipDist < e.radius + 14 * bp.hero.scale) {
            if (st.dashTimer > 0) {
              e.hp -= 6;
              e.hitFlash = 1.0;
              spawnParticles(st, e.x, e.y, bp.hero.hullColor, 12, 80, 240, 3);
            } else if (st.invulnTimer <= 0 && st.mode === 'playing') {
              st.shields -= 1;
              st.invulnTimer = 1.45;
              st.shake = 14;
              st.combo = 0;
              st.multiplier = 1;
              addShock(st, st.shipX, st.shipY, 0.52, 1.5);
              spawnParticles(st, st.shipX, st.shipY, bp.dangerColor, 26, 90, 320, 3.6);
              pushSfx(st, 'hit');
              if (e.kind !== 'dreadnought') e.hp = 0;
              if (st.shields <= 0) {
                st.mode = 'gameover';
                st.highScore = Math.max(st.highScore, st.score);
                pushSfx(st, 'gameover');
                emitTelemetry(st, performance.now(), true);
              }
            }
          }

          if (e.hp <= 0) {
            const isBoss = e.kind === 'dreadnought';
            const pts =
              (isBoss ? 1500 : e.kind === 'pulsar' ? 220 : e.kind === 'lancer' ? 150 : 90) *
              st.multiplier;
            if (st.mode === 'playing') {
              st.score += pts;
              st.highScore = Math.max(st.highScore, st.score);
              st.kills += 1;
              st.combo += 1;
              st.comboTimer = 3.6;
              st.multiplier = Math.min(12, 1 + Math.floor(st.combo / 4));
              addFloat(st, e.x, e.y - 8, `+${pts}`, isBoss ? '#fcd34d' : '#f8fafc');
            }
            const shardRef = bp.shards[0];
            const shardCount = isBoss ? 14 : e.kind === 'pulsar' ? 3 : 2;
            for (let s = 0; s < shardCount; s++) {
              const a = Math.random() * Math.PI * 2;
              const spd = 45 + Math.random() * 120;
              st.shards.push({
                x: e.x,
                y: e.y,
                vx: Math.cos(a) * spd,
                vy: Math.sin(a) * spd,
                color: shardRef?.color ?? '#fcd34d',
                scale: shardRef?.scale ?? 1.0,
                value: isBoss ? 12 : shardRef?.value ?? 7,
                life: 9.0,
              });
            }
            spawnParticles(
              st,
              e.x,
              e.y,
              isBoss ? e.coreColor : e.color,
              isBoss ? 48 : 16,
              60,
              isBoss ? 360 : 220,
              isBoss ? 4.4 : 3.0,
            );
            if (isBoss) {
              st.hitStop = 0.055;
              st.shake = 18;
              addShock(st, e.x, e.y, 0.95, 1.5);
              pushSfx(st, 'nova');
            } else {
              st.shake = Math.max(st.shake, 3.5);
              pushSfx(st, 'kill');
            }
            st.enemies.splice(i, 1);
          }
        }

        // Bullets
        for (let i = st.bullets.length - 1; i >= 0; i--) {
          const b = st.bullets[i]!;
          b.x += b.vx * dt;
          b.y += b.vy * dt;
          b.life -= dt;
          if (b.life <= 0 || b.x < -30 || b.x > width + 30 || b.y < -30 || b.y > height + 30) {
            st.bullets.splice(i, 1);
            continue;
          }
          if (b.friendly) {
            let hit = false;
            for (const e of st.enemies) {
              if (Math.hypot(e.x - b.x, e.y - b.y) < e.radius + b.radius) {
                e.hp -= b.damage;
                e.hitFlash = 1.0;
                spawnParticles(st, b.x, b.y, b.color, 4, 40, 140, 2.1);
                hit = true;
                break;
              }
            }
            if (hit) st.bullets.splice(i, 1);
          } else if (
            st.mode === 'playing' &&
            st.invulnTimer <= 0 &&
            Math.hypot(st.shipX - b.x, st.shipY - b.y) < 12 * bp.hero.scale + b.radius
          ) {
            st.bullets.splice(i, 1);
            st.shields -= 1;
            st.invulnTimer = 1.45;
            st.shake = 13;
            st.combo = 0;
            st.multiplier = 1;
            addShock(st, st.shipX, st.shipY, 0.45, 1.5);
            spawnParticles(st, st.shipX, st.shipY, bp.dangerColor, 24, 80, 300, 3.5);
            pushSfx(st, 'hit');
            if (st.shields <= 0) {
              st.mode = 'gameover';
              st.highScore = Math.max(st.highScore, st.score);
              pushSfx(st, 'gameover');
              emitTelemetry(st, performance.now(), true);
            }
          }
        }

        // Magnetic Solar Shards
        for (let i = st.shards.length - 1; i >= 0; i--) {
          const sh = st.shards[i]!;
          sh.life -= dt;
          sh.vx *= Math.pow(0.18, dt);
          sh.vy *= Math.pow(0.18, dt);
          const dx = st.shipX - sh.x;
          const dy = st.shipY - sh.y;
          const dist = Math.hypot(dx, dy) || 1;
          if (dist < 175) {
            const pull = (1 - dist / 175) * 920;
            sh.vx += (dx / dist) * pull * dt;
            sh.vy += (dy / dist) * pull * dt;
          }
          sh.x += sh.vx * dt;
          sh.y += sh.vy * dt;
          if (dist < 22 * bp.hero.scale) {
            st.novaCharge = Math.min(100, st.novaCharge + sh.value);
            if (st.mode === 'playing') {
              st.score += 25 * st.multiplier;
              st.highScore = Math.max(st.highScore, st.score);
            }
            spawnParticles(st, sh.x, sh.y, sh.color, 5, 30, 120, 2.2);
            pushSfx(st, 'shard');
            st.shards.splice(i, 1);
          } else if (sh.life <= 0) {
            st.shards.splice(i, 1);
          }
        }

        for (let i = st.particles.length - 1; i >= 0; i--) {
          const pt = st.particles[i]!;
          pt.x += pt.vx * dt;
          pt.y += pt.vy * dt;
          pt.vx *= Math.pow(0.15, dt);
          pt.vy *= Math.pow(0.15, dt);
          pt.life -= dt;
          if (pt.life <= 0) st.particles.splice(i, 1);
        }
        for (let i = st.ghosts.length - 1; i >= 0; i--) {
          st.ghosts[i]!.life -= dt;
          if (st.ghosts[i]!.life <= 0) st.ghosts.splice(i, 1);
        }
        for (let i = st.floats.length - 1; i >= 0; i--) {
          const fl = st.floats[i]!;
          fl.y += fl.vy * dt;
          fl.life -= dt;
          if (fl.life <= 0) st.floats.splice(i, 1);
        }
      }
    }

    // 1) WebGL2 Arena Pass
    if (ctx.gl) {
      const gl = ctx.gl;
      const prog = ctx.compileProgram(ARENA_VERT, ARENA_FRAG, 'solaris-arena-v1');
      gl.useProgram(prog);
      const u = (name: string) => gl.getUniformLocation(prog, name);
      gl.uniform2f(u('uSize'), width, height);
      gl.uniform1f(u('uTime'), ctx.time);
      gl.uniform1f(u('uTheme'), themeIdx);
      gl.uniform1f(u('uBloom'), bloom);
      gl.uniform1f(u('uComboHeat'), Math.min(1, st.combo / 24));
      gl.uniform2f(u('uShipPos'), st.shipX / width, st.shipY / height);
      gl.uniform3f(u('uAccent'), accentRgb[0], accentRgb[1], accentRgb[2]);
      gl.uniform3f(u('uDanger'), dangerRgb[0], dangerRgb[1], dangerRgb[2]);
      const s0 = st.shocks[0];
      const s1 = st.shocks[1];
      gl.uniform4f(u('uShock0'), s0?.nx ?? 0.5, s0?.ny ?? 0.5, s0?.radius ?? 0, s0?.strength ?? 0);
      gl.uniform4f(u('uShock1'), s1?.nx ?? 0.5, s1?.ny ?? 0.5, s1?.radius ?? 0, s1?.strength ?? 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    // 2) Crisp 2D Glow Overlay Pass
    if (st.overlayCanvas && st.overlayCtx) {
      const dpr = Math.max(1, Math.min(2, ctx.dpr || 1));
      const bw = Math.round(width * dpr);
      const bh = Math.round(height * dpr);
      if (st.overlayCanvas.width !== bw || st.overlayCanvas.height !== bh) {
        st.overlayCanvas.width = bw;
        st.overlayCanvas.height = bh;
      }
      const g = st.overlayCtx;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, width, height);

      g.save();
      if (st.shake > 0.2) {
        g.translate((Math.random() - 0.5) * st.shake, (Math.random() - 0.5) * st.shake);
      }

      g.save();
      g.globalCompositeOperation = 'lighter';
      for (const pt of st.particles) {
        const alpha = Math.max(0, pt.life / pt.maxLife);
        g.globalAlpha = alpha * Math.min(1, 0.75 * bloom);
        g.fillStyle = pt.color;
        g.beginPath();
        g.arc(pt.x, pt.y, pt.size * (0.4 + 0.6 * alpha), 0, Math.PI * 2);
        g.fill();
      }
      g.restore();

      for (const sh of st.shards) {
        drawShardEntity(g, sh.x, sh.y, sh.color, sh.scale, bloom, ctx.time);
      }

      for (const b of st.bullets) {
        g.save();
        g.shadowBlur = (b.friendly ? 12 : 10) * bloom;
        g.shadowColor = b.color;
        if (b.friendly) {
          g.strokeStyle = b.color;
          g.lineWidth = 3.2;
          g.lineCap = 'round';
          g.beginPath();
          g.moveTo(b.x, b.y);
          g.lineTo(b.x - b.vx * 0.028, b.y - b.vy * 0.028);
          g.stroke();
          g.fillStyle = '#ffffff';
          g.beginPath();
          g.arc(b.x, b.y, 2.1, 0, Math.PI * 2);
          g.fill();
        } else {
          g.fillStyle = b.color;
          g.beginPath();
          g.arc(b.x, b.y, b.radius, 0, Math.PI * 2);
          g.fill();
          g.fillStyle = '#ffffff';
          g.beginPath();
          g.arc(b.x, b.y, b.radius * 0.45, 0, Math.PI * 2);
          g.fill();
        }
        g.restore();
      }

      for (const e of st.enemies) {
        drawEnemyEntity(g, {
          kind: e.kind,
          x: e.x,
          y: e.y,
          angle: e.angle,
          color: e.color,
          coreColor: e.coreColor,
          scale: e.scale,
          bloom,
          hitFlash: e.hitFlash,
          telegraphing: e.telegraphing,
          time: ctx.time,
        });
      }

      for (const gh of st.ghosts) {
        g.save();
        g.translate(gh.x, gh.y);
        g.rotate(gh.angle);
        g.scale(bp.hero.scale, bp.hero.scale);
        g.globalAlpha = Math.max(0, gh.life / 0.24) * 0.45;
        g.strokeStyle = bp.hero.hullColor;
        g.lineWidth = 2;
        g.beginPath();
        g.moveTo(18, 0);
        g.lineTo(-12, -11);
        g.lineTo(-6, 0);
        g.lineTo(-12, 11);
        g.closePath();
        g.stroke();
        g.restore();
      }

      if (st.mode !== 'gameover') {
        const blinkOff = st.invulnTimer > 0 && Math.floor(ctx.time * 18) % 2 === 0;
        if (!blinkOff) {
          drawPlayerShip(g, {
            x: st.shipX,
            y: st.shipY,
            angle: st.shipAngle,
            shape: bp.hero.shape,
            hullColor: bp.hero.hullColor,
            coreColor: bp.hero.coreColor,
            scale: bp.hero.scale,
            bloom,
            novaReady: st.novaCharge >= 100,
            time: ctx.time,
          });
        }
      }

      g.font = '700 13px "JetBrains Mono", ui-monospace, SFMono-Regular, monospace';
      g.textAlign = 'center';
      for (const fl of st.floats) {
        g.globalAlpha = Math.max(0, fl.life / fl.maxLife);
        g.fillStyle = fl.color;
        g.fillText(fl.text, fl.x, fl.y);
      }
      g.globalAlpha = 1;
      g.restore();
    }

    emitTelemetry(st, typeof performance !== 'undefined' ? performance.now() : ctx.time * 1000);
  },
});

export default plugin;

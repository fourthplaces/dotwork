import { defineShaderEngine } from '@dotwork/code-runtime';
import schema from './schema.json';

const FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform vec2 uSize;
uniform float uTime;
uniform float u_form;
uniform float u_lighting;
uniform vec3 u_accentColor;
uniform vec3 u_baseColor;
uniform float u_metallic;
uniform float u_roughness;
uniform float u_yaw;
uniform float u_pitch;
uniform float u_zoom;

mat2 rot(float a) {
  float c = cos(a), s = sin(a);
  return mat2(c, -s, s, c);
}

float smin(float a, float b, float k) {
  float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
  return mix(b, a, h) - k * h * (1.0 - h);
}

float sdTorus(vec3 p, vec2 t) {
  vec2 q = vec2(length(p.xz) - t.x, p.y);
  return length(q) - t.y;
}

float sdOctahedron(vec3 p, float s) {
  p = abs(p);
  return (p.x + p.y + p.z - s) * 0.57735027;
}

float sdRoundBox(vec3 p, vec3 b, float r) {
  vec3 q = abs(p) - b;
  return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

float mapScene(vec3 p) {
  int form = int(floor(u_form + 0.5));
  if (form == 0) {
    // Sculpted twisted torus-knot ribbon
    vec3 q = p;
    float a = atan(q.z, q.x);
    vec2 ring = vec2(length(q.xz) - 0.68, q.y);
    ring = rot(a * 1.5 + uTime * 0.35) * ring;
    float d1 = length(ring - vec2(0.16, 0.0)) - 0.135;
    float d2 = length(ring + vec2(0.16, 0.0)) - 0.135;
    float core = sdTorus(q.xzy, vec2(0.32, 0.085));
    return smin(min(d1, d2), core, 0.14);
  } else if (form == 1) {
    // Faceted crystal prism floating over a halo ring
    vec3 q = p;
    q.y *= 0.72;
    float oct = sdOctahedron(q, 0.88);
    float cut = abs(p.y) - 0.82;
    float crystal = max(oct, cut);
    float halo = sdTorus(p + vec3(0.0, 0.08 * sin(uTime * 1.4), 0.0), vec2(0.95, 0.03));
    return min(crystal, halo);
  } else if (form == 2) {
    // Sleek bevelled product pod with recessed display bezel
    float body = sdRoundBox(p, vec3(0.54, 0.66, 0.24), 0.18);
    float lens = length(p - vec3(0.0, 0.18, 0.34)) - 0.22;
    float dial = sdTorus((p - vec3(0.0, -0.26, 0.36)).xzy, vec2(0.16, 0.032));
    return smin(min(body, dial), lens, 0.06);
  }
  // Sculpted iridescent harmonic orb
  float disp = 0.095 * sin(5.0 * p.x + uTime * 1.2) * cos(5.0 * p.y - uTime * 0.9) * sin(5.0 * p.z + uTime * 0.7);
  return length(p) - (0.76 + disp);
}

vec3 calcNormal(vec3 p) {
  vec2 e = vec2(0.0018, -0.0018);
  return normalize(
    e.xyy * mapScene(p + e.xyy) +
    e.yyx * mapScene(p + e.yyx) +
    e.yxy * mapScene(p + e.yxy) +
    e.xxx * mapScene(p + e.xxx)
  );
}

void main() {
  vec2 res = max(uSize, vec2(1.0));
  vec2 uv = (vUv - 0.5) * (res / min(res.x, res.y));

  // Studio backdrop gradient
  int preset = int(floor(u_lighting + 0.5));
  vec3 bgTop = vec3(0.055, 0.075, 0.115);
  vec3 bgBot = vec3(0.020, 0.028, 0.045);
  vec3 keyColor = vec3(1.0, 0.97, 0.93);
  vec3 rimColor = u_accentColor;
  if (preset == 1) {
    bgTop = vec3(0.04, 0.03, 0.09);
    bgBot = vec3(0.015, 0.015, 0.035);
    keyColor = vec3(0.85, 0.92, 1.0);
    rimColor = u_accentColor * 1.45;
  } else if (preset == 2) {
    bgTop = vec3(0.12, 0.075, 0.055);
    bgBot = vec3(0.035, 0.022, 0.025);
    keyColor = vec3(1.0, 0.82, 0.62);
    rimColor = mix(u_accentColor, vec3(1.0, 0.62, 0.34), 0.5);
  } else if (preset == 3) {
    bgTop = vec3(0.03, 0.035, 0.042);
    bgBot = vec3(0.01, 0.012, 0.016);
    keyColor = vec3(0.92, 0.95, 1.0);
  }

  float radial = smoothstep(1.15, 0.0, length(uv));
  vec3 col = mix(bgBot, bgTop, clamp(vUv.y * 0.75 + radial * 0.45, 0.0, 1.0));
  col += rimColor * 0.09 * exp(-3.4 * dot(uv, uv));

  // Orbit camera
  float camDist = 2.65 / clamp(u_zoom, 0.65, 1.65);
  vec3 ro = vec3(0.0, 0.0, camDist);
  vec3 rd = normalize(vec3(uv, -1.65));

  ro.yz = rot(u_pitch) * ro.yz;
  rd.yz = rot(u_pitch) * rd.yz;
  ro.xz = rot(u_yaw) * ro.xz;
  rd.xz = rot(u_yaw) * rd.xz;

  // Raymarch
  float t = 0.0;
  bool hit = false;
  for (int i = 0; i < 84; i++) {
    vec3 p = ro + rd * t;
    float d = mapScene(p);
    if (d < 0.0012) {
      hit = true;
      break;
    }
    t += d * 0.85;
    if (t > 8.0) break;
  }

  if (hit) {
    vec3 p = ro + rd * t;
    vec3 n = calcNormal(p);
    vec3 v = normalize(-rd);

    vec3 l1 = normalize(vec3(0.65, 0.85, 0.55));
    vec3 l2 = normalize(vec3(-0.8, 0.25, -0.6));
    vec3 h1 = normalize(l1 + v);
    vec3 h2 = normalize(l2 + v);

    float diff1 = max(dot(n, l1), 0.0);
    float diff2 = max(dot(n, l2), 0.0);
    float rough = clamp(u_roughness, 0.05, 0.95);
    float shininess = mix(160.0, 10.0, rough * rough);
    float spec1 = pow(max(dot(n, h1), 0.0), shininess);
    float spec2 = pow(max(dot(n, h2), 0.0), shininess * 0.65);

    float fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.6);
    vec3 env = mix(bgBot * 1.4, bgTop * 2.1, 0.5 + 0.5 * reflect(-v, n).y);

    vec3 albedo = mix(u_baseColor, u_baseColor * 0.42, u_metallic);
    vec3 specTint = mix(vec3(1.0), u_baseColor, u_metallic);

    vec3 shaded = albedo * (0.14 + 0.82 * diff1 * keyColor + 0.34 * diff2 * rimColor);
    shaded += specTint * (1.25 * spec1 * keyColor + 0.72 * spec2 * rimColor) * (1.0 - 0.5 * rough);
    shaded += env * (0.18 + 0.68 * u_metallic) * (0.35 + 0.65 * fresnel);
    shaded += rimColor * fresnel * (preset == 1 ? 0.95 : 0.58);

    // Subtle soft studio floor bounce
    shaded += mix(vec3(0.06, 0.08, 0.12), rimColor * 0.18, 0.4) * max(-n.y, 0.0);
    col = shaded;
  }

  // Filmic ACES-ish tone map + sRGB
  col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
  col = pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2));
  fragColor = vec4(col, 1.0);
}
`;

const FORM_INDEX: Record<string, number> = {
  'torus-knot': 0,
  'crystal-prism': 1,
  'product-pod': 2,
  'sculpted-orb': 3,
};

const LIGHTING_INDEX: Record<string, number> = {
  studio: 0,
  'rim-neon': 1,
  'golden-hour': 2,
  obsidian: 3,
};

function hexToRgb(hex: unknown, fallback: [number, number, number]): [number, number, number] {
  if (typeof hex !== 'string') return fallback;
  const clean = hex.trim().replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(clean)) {
    const r = parseInt(clean[0]! + clean[0]!, 16) / 255;
    const g = parseInt(clean[1]! + clean[1]!, 16) / 255;
    const b = parseInt(clean[2]! + clean[2]!, 16) / 255;
    return [r, g, b];
  }
  if (/^[0-9a-f]{6,8}$/i.test(clean)) {
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    return [r, g, b];
  }
  return fallback;
}

export default defineShaderEngine({
  schema,
  fragment: FRAGMENT_SHADER,
  uniforms(ctx) {
    const node = ctx.scene.nodes.find((n) => n.tag === 'Scene3D') ?? ctx.scene.nodes[0];
    const args = (node?.args ?? {}) as Record<string, unknown>;
    const form = FORM_INDEX[String(args.form ?? 'torus-knot')] ?? 0;
    const lighting = LIGHTING_INDEX[String(args.lighting ?? 'studio')] ?? 0;
    const spinSpeed = typeof args.spinSpeed === 'number' ? args.spinSpeed : 0.45;
    const elevation = typeof args.elevation === 'number' ? args.elevation : 0.24;
    const ptr = ctx.ui?.pointer;
    const pointerX = ptr?.pressed ? ((ptr.x ?? 0.5) - 0.5) * 4.2 : 0;
    const pointerY = ptr?.pressed ? ((ptr.y ?? 0.5) - 0.5) * 1.4 : 0;
    return {
      u_form: form,
      u_lighting: lighting,
      u_accentColor: hexToRgb(args.accentColor, [0.22, 0.74, 0.97]),
      u_baseColor: hexToRgb(args.baseColor, [0.8, 0.84, 0.88]),
      u_metallic: typeof args.metallic === 'number' ? args.metallic : 0.82,
      u_roughness: typeof args.roughness === 'number' ? args.roughness : 0.22,
      u_yaw: ctx.time * spinSpeed + pointerX,
      u_pitch: Math.max(-1.1, Math.min(1.1, elevation + pointerY)),
      u_zoom: typeof args.zoom === 'number' ? args.zoom : 1.0,
    };
  },
});

import { defineShaderEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

// Living obsidian ferrofluid & anodized-chrome mercury mixed-media wrapper.
// Renders real-time 2.5D normal-mapped Rosensweig magnetic ridges, smooth-minimum (`smin`)
// child-rect metaball wells around real HTML children (`uChildRects[0..7]`), filmic-tonemapped
// thin-film iridescence, and a Layer-2 sapphire prism sweep over real HTML UI!
export const plugin = defineShaderEngine({
  schema,
  bleed: 22,
  fragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uTime;
uniform vec2 uPointer;
uniform vec2 uVelocity;
uniform vec4 uState; // x: hover, y: press, z: focus, w: ripple
uniform int uChildCount;
uniform vec4 uChildRects[8];

uniform float uMagnetism;
uniform float uIridescence;
uniform float uFluidity;
uniform float uDepth;
uniform float uRadius;
uniform vec3 uCoreColor;
uniform vec3 uPlasmaColor;
uniform vec3 uGoldColor;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

float smin(float a, float b, float k) {
  float h = max(k - abs(a - b), 0.0) / max(k, 0.0001);
  return min(a, b) - h * h * k * 0.25;
}

vec3 thinFilm(float phase, vec3 cA, vec3 cB) {
  vec3 spec = 0.5 + 0.5 * cos(6.28318 * (phase + vec3(0.0, 0.33, 0.67)));
  vec3 tint = mix(cA, cB, 0.5 + 0.5 * sin(phase * 6.28318));
  return mix(tint, spec, 0.38);
}

// ACES-inspired filmic tonemap: preserves deep obsidian blacks & jewel-like chromatic highlights
vec3 tonemap(vec3 c) {
  return (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
}

float ferroHeight(vec2 px, vec2 innerSize, vec2 ptrPx, float t) {
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));

  vec2 toPtr = px - ptrPx;
  float ptrLen = length(toPtr);
  float normDist = ptrLen / max(48.0, length(innerSize) * 0.65);

  float angle = atan(toPtr.y, toPtr.x);
  float flow = t * (0.75 + 0.55 * uFluidity);

  // Rosensweig magnetic crown: smooth sculptural spikes that intensify on hover/press
  float spikeEnvelope = exp(-normDist * (3.1 - 0.9 * clamp(uState.x, 0.0, 1.0))) * smoothstep(2.0 * uDpr, 16.0 * uDpr, ptrLen);
  float spikeWave = sin(angle * 7.0 + flow * 1.4) * cos(angle * 4.0 - flow * 0.95);
  float radialSpikes = sin(ptrLen * 0.08 - flow * 2.6 + spikeWave * 1.1) * spikeEnvelope;

  // Flowing dark liquid-mercury currents across the chassis
  float f1 = sin(p.x * 0.022 + flow * 0.9 + sin(p.y * 0.019 - flow * 0.6) * 1.35);
  float f2 = cos(p.y * 0.028 - flow * 0.75 + cos(p.x * 0.024 + flow * 0.65) * 1.15);
  float liquid = (f1 * 0.55 + f2 * 0.45);

  // Click shockwave ring
  float shock = sin(ptrLen * 0.12 - flow * 5.4) * exp(-normDist * 3.0) * uState.w * 1.45;

  // Subtle recessed magnetic wells cradling wrapped HTML child elements (uChildRects)
  float childRidge = 0.0;
  for (int i = 0; i < 8; i++) {
    if (i >= uChildCount) break;
    vec4 cr = uChildRects[i];
    vec2 cCenter = vec2(uBleed) + (cr.xy + cr.zw * 0.5) * innerSize;
    vec2 cHalf = max(vec2(6.0), cr.zw * innerSize * 0.5);
    float cd = sdRoundRect(px - cCenter, cHalf, min(10.0 * uDpr, min(cHalf.x, cHalf.y)));
    childRidge += exp(-abs(cd) * 0.16) * 0.24;
  }

  float baseD = sdRoundRect(p, halfBox, r);
  // Crisp sculpted outer bevel sloping steeply near the perimeter, calm obsidian mesa inside
  float edgeBevel = smoothstep(22.0 * uDpr, -16.0 * uDpr, baseD);

  float h =
    edgeBevel * 1.35 +
    liquid * (0.16 + 0.12 * uMagnetism) +
    radialSpikes * (0.28 + 0.42 * uState.x) * uMagnetism +
    shock +
    childRidge * (0.25 + 0.25 * uMagnetism);

  return h * uDepth;
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(8.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));

  vec2 ptrPx = vec2(uBleed) + uPointer * innerSize;
  float flow = uTime * (0.75 + 0.55 * uFluidity);

  // Organic living ferrofluid contour + subtle magnetic bulge pulling toward cursor
  vec2 toPtr = px - ptrPx;
  float ptrDist = length(toPtr);
  float ptrAngle = atan(toPtr.y, toPtr.x);
  float edgeRipple =
    (sin(p.x * 0.036 + flow * 1.25) + cos(p.y * 0.042 - flow * 1.0)) * 1.45 * uFluidity +
    sin(ptrAngle * 6.0 + flow * 1.8) * exp(-ptrDist / max(48.0, length(innerSize) * 0.42)) * 3.2 * uMagnetism * (0.28 + 0.72 * uState.x);

  float boxSdf = sdRoundRect(p, halfBox, r) + edgeRipple * (1.0 - 0.32 * uState.y);
  float blobRadius = (8.0 + 13.0 * uState.x + 7.0 * uState.w) * uDpr * clamp(uMagnetism, 0.2, 1.6);
  float blobSdf = length(px - mix(uSize * 0.5, ptrPx, 0.88)) - blobRadius;
  float d = smin(boxSdf, blobSdf, (14.0 + 10.0 * uState.x) * uDpr);

  // Central-difference 3D surface normal from height field
  float eps = 1.6 * uDpr;
  float hC = ferroHeight(px, innerSize, ptrPx, uTime);
  float hX = ferroHeight(px + vec2(eps, 0.0), innerSize, ptrPx, uTime);
  float hY = ferroHeight(px + vec2(0.0, eps), innerSize, ptrPx, uTime);
  vec3 N = normalize(vec3((hC - hX) * 2.1, (hC - hY) * 2.1, 1.0));
  vec3 V = vec3(0.0, 0.0, 1.0);

  // Studio rim lights + pointer magnetic spotlight
  vec3 L1 = normalize(vec3(-0.62, 0.72, 0.58));
  vec3 L2 = normalize(vec3(0.75, -0.58, 0.52));
  vec2 ptrDir = (ptrPx - px) / max(42.0, length(innerSize) * 0.45);
  vec3 Lptr = normalize(vec3(ptrDir.x, -ptrDir.y, 0.55));

  vec3 H1 = normalize(L1 + V);
  vec3 H2 = normalize(L2 + V);
  vec3 Hptr = normalize(Lptr + V);

  // Tight mirror-chrome speculars (razor-sharp liquid metal gleams, never flat washed-out white)
  float spec1 = pow(max(dot(N, H1), 0.0), 54.0);
  float spec2 = pow(max(dot(N, H2), 0.0), 42.0);
  float specPtr = pow(max(dot(N, Hptr), 0.0), 36.0) * (0.28 + 0.85 * uState.x + 0.5 * uState.w);
  float fresnel = pow(1.0 - max(dot(N, V), 0.0), 3.2);

  // Edge proximity concentrates chromatic iridescence around the sculpted bezel & liquid ridges
  float bezelBand = exp(-max(-d, 0.0) / max(10.0, 22.0 * uDpr));
  float normalTilt = length(N.xy);

  float filmPhase =
    fresnel * 1.45 +
    hC * 0.22 +
    dot(N.xy, vec2(0.8, -0.6)) * 0.65 +
    uTime * 0.07 * uFluidity;
  vec3 irid = thinFilm(filmPhase, uPlasmaColor, uGoldColor);

  // Deep velvety obsidian mercury core — high contrast for crisp white/cyan HTML typography!
  vec3 obsidian = mix(uCoreColor, uCoreColor * 1.4 + uPlasmaColor * 0.04, clamp(normalTilt * 1.2, 0.0, 1.0));
  vec3 liquidSheen = irid * (fresnel * (0.65 + 0.85 * bezelBand) + normalTilt * 0.26) * uIridescence;
  vec3 chromeGlints =
    mix(vec3(0.95, 0.98, 1.0), uPlasmaColor, 0.45) * spec1 * (0.55 + 0.75 * bezelBand) +
    mix(vec3(1.0, 0.95, 0.98), uGoldColor, 0.55) * spec2 * (0.45 + 0.65 * bezelBand) +
    mix(vec3(1.0), irid, 0.6) * specPtr * 0.95;

  // Fine dark-chrome holographic contour lines along magnetic ridges
  float contour = pow(clamp(1.0 - abs(fract(hC * 1.6) - 0.5) * 2.0, 0.0, 1.0), 10.0);
  vec3 topoGlow = irid * contour * (0.14 + 0.22 * uState.x) * uIridescence;

  // Sharp anodized perimeter bevel + soft luminous magnetic plasma aura bleeding outside the frame
  float bodyMask = 1.0 - smoothstep(-1.15 * uDpr, 1.15 * uDpr, d);
  float rimLine = exp(-abs(d) * (0.34 / max(1.0, uDpr))) * (0.95 + 0.55 * uState.x + 0.4 * uState.z);
  float outerAura = exp(-max(d, 0.0) * (0.125 / max(1.0, uDpr))) * (0.34 + 0.38 * uState.x + 0.28 * uState.w);

  vec3 interior = obsidian + liquidSheen * 0.58 + chromeGlints + topoGlow;
  vec3 rimGlow =
    irid * rimLine * (0.95 + 0.35 * uIridescence) +
    mix(uPlasmaColor, uGoldColor, 0.5 + 0.5 * sin(filmPhase * 3.14159)) * outerAura * 0.62;

  vec3 hdr = (interior * bodyMask + rimGlow) * (1.0 - 0.12 * uState.y);
  vec3 col = tonemap(hdr);
  float alpha = clamp(bodyMask * 0.97 + rimLine * 0.88 + outerAura * 0.68, 0.0, 1.0);
  outColor = vec4(col * alpha, alpha);
}`,
  // Layer 2 foreground pass (`pointer-events: none`): optical sapphire sweep & micro-bevel glint
  overlayFragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uTime;
uniform vec2 uPointer;
uniform vec4 uState;
uniform float uRadius;
uniform float uIridescence;
uniform float uFluidity;
uniform vec3 uPlasmaColor;
uniform vec3 uGoldColor;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(8.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));

  float d = sdRoundRect(p, halfBox, r);
  float inside = 1.0 - smoothstep(-1.0, 1.0, d);

  // Subtle diagonal glass refraction sweep over the wrapped HTML
  vec2 ptrPx = vec2(uBleed) + uPointer * innerSize;
  float sweepAxis = (px.x * 0.65 + px.y * 0.35) / max(60.0, length(innerSize));
  float sweepCenter = fract(uTime * 0.12 * uFluidity + uPointer.x * 0.3);
  float sweep = exp(-pow((sweepAxis - sweepCenter) * 9.0, 2.0)) * 0.09 * inside;

  // Pointer-tracked optical specular glint
  float ptrDist = length(px - ptrPx) / max(40.0, length(innerSize) * 0.55);
  float glint = exp(-ptrDist * 4.8) * (0.04 + 0.16 * uState.x + 0.12 * uState.y) * inside;

  // Razor-thin top-left anodized prism highlight
  float topEdge = exp(-abs(d + 1.2 * uDpr) * (0.65 / max(1.0, uDpr))) * smoothstep(0.25, -0.65, p.y / max(1.0, halfBox.y));
  vec3 prism = mix(uPlasmaColor, uGoldColor, vUv.x) * topEdge * 0.38 * uIridescence;

  vec3 col = mix(vec3(1.0), uPlasmaColor, 0.32) * (sweep + glint) + prism;
  float alpha = clamp(sweep + glint + topEdge * 0.36, 0.0, 0.38);
  outColor = vec4(col * alpha, alpha);
}`,
  onFrame({ mode, ui, state }) {
    if (mode === 'preview' && ui.interaction.pressed && !state.lastPressed) {
      ui.emit('ferroPulse', { nx: state.pointerNx, ny: state.pointerNy });
    }
  },
});

export default plugin;

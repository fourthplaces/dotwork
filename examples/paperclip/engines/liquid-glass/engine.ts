import { defineShaderEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

// ~80 lines of pure GLSL + 3-line press event: auto-binds uSize, uBleed, uDpr, uTime, uPointer,
// uState (hover/press/focus/ripple), and every typed schema.json arg & live token!
export const plugin = defineShaderEngine({
  schema,
  bleed: 14,
  fragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uTime;
uniform float uRadius;
uniform float uViscosity;
uniform float uRefraction;
uniform float uEdgeGlow;
uniform vec2 uPointer;
uniform vec4 uState; // x: hover, y: press, z: focus, w: ripple
uniform vec3 uAccent;
uniform vec3 uSurfaceColor;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(4.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));

  vec2 ptrPx = vec2(uBleed) + uPointer * innerSize;
  float ptrDist = length(px - ptrPx) / max(32.0, length(innerSize));

  float waveSpeed = mix(2.2, 0.7, clamp(uViscosity, 0.0, 1.0));
  float ripple = sin(ptrDist * 18.0 - uTime * (waveSpeed * 2.4)) * exp(-ptrDist * 3.5);
  float wobble = (sin(p.x * 0.06 + uTime * waveSpeed) + cos(p.y * 0.07 - uTime * waveSpeed * 0.8)) * 0.5;
  float deform = (wobble * 1.4 + ripple * (3.2 * uState.w)) * uRefraction * (0.25 + 0.75 * uState.x);

  float d = sdRoundRect(p, halfBox, r) + deform * (1.0 - 0.35 * uState.y);
  float aura = exp(-max(d, 0.0) * 0.14) * (0.28 + 0.45 * uState.x + 0.3 * uState.z) * uEdgeGlow;
  float bodyMask = 1.0 - smoothstep(-1.2, 1.2, d);
  float rim = exp(-abs(d) * 0.34) * (0.6 + 0.65 * uState.x + 0.45 * uState.z) * uEdgeGlow;
  float caustic = (0.5 + 0.5 * sin((p.x + p.y) * 0.05 + uTime * waveSpeed + ripple * 4.0)) * 0.22 * uRefraction;

  vec3 glassBase = mix(uSurfaceColor, uAccent, 0.18 + caustic + 0.16 * uState.x);
  vec3 prism = vec3(
    min(1.0, uAccent.r * (1.0 + 0.18 * sin(uTime + p.x * 0.04))),
    min(1.0, uAccent.g * 1.08),
    min(1.0, uAccent.b * 1.2 + 0.2 * cos(uTime * 1.1 - p.y * 0.04))
  );

  vec3 col = (glassBase * bodyMask + prism * (rim * 1.05 + aura * 0.72)) * (1.0 - 0.14 * uState.y);
  float alpha = clamp(bodyMask * 0.92 + aura * 0.72 + rim * 0.68, 0.0, 1.0);
  outColor = vec4(col * alpha, alpha);
}`,
  // Layer 2 foreground pass (pointer-events: none): subtle glass specular sheen over real HTML text!
  overlayFragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uRadius;
uniform vec2 uPointer;
uniform vec4 uState;
uniform vec3 uAccent;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(4.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));
  float mask = 1.0 - smoothstep(-1.0, 1.0, sdRoundRect(p, halfBox, r));

  vec2 ptrPx = vec2(uBleed) + uPointer * innerSize;
  float ptrDist = length(px - ptrPx) / max(32.0, length(innerSize));
  float sheen = exp(-ptrDist * 4.6) * (0.08 + 0.24 * uState.x + 0.14 * uState.y) * mask;
  vec3 tint = mix(vec3(1.0), uAccent, 0.28);
  outColor = vec4(tint * sheen, sheen);
}`,
  onFrame({ mode, ui, state }) {
    if (mode === 'preview' && ui.interaction.pressed && !state.lastPressed) {
      ui.emit('liquidPress', { nx: state.pointerNx, ny: state.pointerNy });
    }
  },
});

export default plugin;

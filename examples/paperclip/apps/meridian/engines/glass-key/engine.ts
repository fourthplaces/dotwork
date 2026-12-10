import { defineShaderEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

// Restrained smoked optical-glass surface for telemetry tiles & primary buttons.
// Crisp 1px specular top-bevel, subtle pointer-tracked optical refraction, zero neon clutter.
export const plugin = defineShaderEngine({
  schema,
  bleed: 6,
  fragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform vec2 uPointer;
uniform vec4 uState;
uniform vec3 uTintColor;
uniform vec3 uBaseColor;
uniform float uIntensity;
uniform float uRadius;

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
  float mask = 1.0 - smoothstep(-0.9 * uDpr, 0.9 * uDpr, d);

  vec2 uv = (px - vec2(uBleed)) / innerSize;
  float ptrDist = length((uv - uPointer) * vec2(1.0, innerSize.y / max(1.0, innerSize.x)));

  // Matte smoked glass body with delicate top-to-bottom depth gradient
  vec3 body = mix(uBaseColor * 1.25, uBaseColor * 0.85, uv.y);

  // Subtle pointer-tracked optical light pool
  float lightPool = exp(-ptrDist * 3.2) * (0.07 + 0.16 * uState.x + 0.12 * uState.w) * uIntensity;
  body += uTintColor * lightPool;

  // Precision machined 1px hairline border + top bevel catch-light
  float border = exp(-abs(d + 0.7 * uDpr) * (1.25 / max(1.0, uDpr)));
  float topEdge = smoothstep(0.45, -0.85, uv.y * 2.0 - 1.0);
  float ptrRim = exp(-ptrDist * 2.6) * (0.35 + 0.65 * uState.x);

  vec3 rimCol = mix(vec3(0.42, 0.48, 0.58), uTintColor, 0.35 + 0.45 * ptrRim) * border * (0.28 + 0.42 * topEdge + 0.38 * ptrRim) * (0.65 + 0.45 * uIntensity);
  float softGlow = exp(-max(d, 0.0) * (0.42 / max(1.0, uDpr))) * (0.08 + 0.14 * uState.x) * uIntensity;

  vec3 col = (body * mask + rimCol * mask + uTintColor * softGlow) * (1.0 - 0.1 * uState.y);
  float alpha = clamp(mask * 0.94 + softGlow * 0.45, 0.0, 1.0);
  outColor = vec4(col * alpha, alpha);
}`,
});

export default plugin;

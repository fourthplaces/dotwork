import { defineShaderEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

const FRAGMENT = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uTime;
uniform vec2 uPointer;
uniform vec4 uState;
uniform vec3 uTint;
uniform float uEnergy;
uniform float uRadius;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  vec2 res = max(uSize, vec2(1.0));
  vec2 px = vUv * res;
  vec2 halfSize = res * 0.5;
  float r = clamp(uRadius, 0.0, min(halfSize.x, halfSize.y));
  float d = sdRoundRect(px - halfSize, halfSize - vec2(1.0), r);
  float mask = 1.0 - smoothstep(-0.75, 0.85, d);
  if (mask <= 0.001) discard;

  float border = (1.0 - smoothstep(0.0, 2.0, abs(d))) * 0.9;
  float hover = clamp(uState.x, 0.0, 1.0);
  float press = clamp(uState.y, 0.0, 1.0);
  float sweep = sin((vUv.x * 4.5 - vUv.y * 2.2) + uTime * 2.1) * 0.5 + 0.5;
  float ptrDist = length((vUv - uPointer) * vec2(res.x / max(res.y, 1.0), 1.0));
  float ptrGlow = exp(-4.8 * ptrDist * ptrDist) * (0.25 + 0.65 * hover);

  vec3 deep = mix(vec3(0.035, 0.055, 0.105), uTint * 0.28, 0.35 + 0.25 * hover);
  vec3 sheen = uTint * (pow(sweep, 3.0) * 0.28 * uEnergy + ptrGlow * 0.55);
  vec3 rim = mix(uTint, vec3(1.0), 0.42 + 0.25 * hover) * border * (0.55 + 0.5 * uEnergy + 0.4 * hover);
  vec3 col = deep + sheen + rim + vec3(0.9, 0.97, 1.0) * press * 0.14;
  float alpha = clamp(0.76 + 0.14 * hover + 0.1 * border, 0.0, 0.96) * mask;
  outColor = vec4(col, alpha);
}
`;

export const plugin = defineShaderEngine({
  schema,
  fragment: FRAGMENT,
  layer: 'underlay',
});

export default plugin;

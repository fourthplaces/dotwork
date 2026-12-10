import { defineShaderEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

interface GlobeRuntimeState {
  initialized: boolean;
  yaw: number;
  pitch: number;
  velYaw: number;
  velPitch: number;
  lastTargetLon: number;
  lastTargetLat: number;
  flyToActive: boolean;
  flyGoalYaw: number;
  flyGoalPitch: number;
  dragging: boolean;
  lastPtrNx: number;
  lastPtrNy: number;
}

const DEG2RAD = Math.PI / 180;
const globeStates = new WeakMap<object, GlobeRuntimeState>();

function getGlobeState(owner: object, lon: number, lat: number): GlobeRuntimeState {
  let st = globeStates.get(owner);
  if (!st) {
    const yaw = -lon * DEG2RAD;
    const pitch = Math.max(-1.05, Math.min(1.05, lat * DEG2RAD * 0.72));
    st = {
      initialized: true,
      yaw,
      pitch,
      velYaw: 0,
      velPitch: 0,
      lastTargetLon: lon,
      lastTargetLat: lat,
      flyToActive: false,
      flyGoalYaw: yaw,
      flyGoalPitch: pitch,
      dragging: false,
      lastPtrNx: 0.5,
      lastPtrNy: 0.5,
    };
    globeStates.set(owner, st);
  }
  return st;
}

function wrapAngleDelta(delta: number): number {
  let d = delta;
  while (d > Math.PI) d -= Math.PI * 2;
  while (d < -Math.PI) d += Math.PI * 2;
  return d;
}

// World-class interactive 3D ray-intersected Earth globe in pure WebGL2.
// Features drag-to-spin with momentum inertia, spring-animated camera flight to any lat/lon hub,
// 3D FBM sculpted continents & coastlines, day/night terminator with golden city lights,
// Rayleigh atmospheric limb halo, precision graticule, and 3D elevated great-circle data arcs!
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
uniform float uTime;
uniform vec2 uPointer;
uniform vec4 uState;

uniform float uYaw;
uniform float uPitch;
uniform float uTargetLonRad;
uniform float uTargetLatRad;
uniform float uSunAngle;
uniform float uAtmosphere;
uniform float uArcIntensity;
uniform float uRadius;
uniform vec3 uOceanColor;
uniform vec3 uAtmosphereColor;
uniform vec3 uBeaconColor;

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

vec3 tonemap(vec3 c) {
  return (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
}

// 3D hash & smooth value noise for crisp procedural planetary terrain & city clusters
float hash31(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.yzx + 33.33);
  return fract((p.x + p.y) * p.z);
}

float noise3(vec3 p) {
  vec3 i = floor(p);
  vec3 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float n000 = hash31(i + vec3(0.0, 0.0, 0.0));
  float n100 = hash31(i + vec3(1.0, 0.0, 0.0));
  float n010 = hash31(i + vec3(0.0, 1.0, 0.0));
  float n110 = hash31(i + vec3(1.0, 1.0, 0.0));
  float n001 = hash31(i + vec3(0.0, 0.0, 1.0));
  float n101 = hash31(i + vec3(1.0, 0.0, 1.0));
  float n011 = hash31(i + vec3(0.0, 1.0, 1.0));
  float n111 = hash31(i + vec3(1.0, 1.0, 1.0));
  float nx00 = mix(n000, n100, f.x);
  float nx10 = mix(n010, n110, f.x);
  float nx01 = mix(n001, n101, f.x);
  float nx11 = mix(n011, n111, f.x);
  float nxy0 = mix(nx00, nx10, f.y);
  float nxy1 = mix(nx01, nx11, f.y);
  return mix(nxy0, nxy1, f.z);
}

float fbm3(vec3 p) {
  float v = 0.0;
  float a = 0.52;
  for (int i = 0; i < 5; i++) {
    v += a * noise3(p);
    p = p * 2.07 + vec3(17.1, 31.7, 11.3);
    a *= 0.5;
  }
  return v;
}

vec3 latLonToVec(float lat, float lon) {
  float cl = cos(lat);
  return vec3(cl * sin(lon), sin(lat), cl * cos(lon));
}

mat3 rotY(float a) {
  float c = cos(a);
  float s = sin(a);
  return mat3(c, 0.0, s, 0.0, 1.0, 0.0, -s, 0.0, c);
}

mat3 rotX(float a) {
  float c = cos(a);
  float s = sin(a);
  return mat3(1.0, 0.0, 0.0, 0.0, c, -s, 0.0, s, c);
}

// Evaluate realistic continental mask + mountain elevation on the unit sphere
float landElevation(vec3 sp) {
  // Warp slightly for natural tectonic coastlines & archipelagos
  vec3 q = sp * 2.15 + vec3(1.3, -0.7, 0.9);
  float warp = fbm3(q * 0.85) * 0.65;
  float base = fbm3(q + vec3(warp));
  // Latitude bias: subtle polar caps & realistic mid-latitude landmasses
  float midLat = 1.0 - 0.18 * abs(sp.y);
  return (base * midLat) - 0.46;
}

// Distance from a 3D point p to segment a..b
float distToSegment3(vec3 p, vec3 a, vec3 b) {
  vec3 pa = p - a;
  vec3 ba = b - a;
  float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
  return length(pa - ba * h);
}

// Compute continuous distance from a camera ray to an elevated 3D great-circle orbital arc
vec2 evalOrbitalArc(vec3 ro, vec3 rd, mat3 worldToView, vec3 aW, vec3 bW, float timeOffset) {
  float minDist = 1e6;
  float packetGlow = 0.0;
  float tPacket = fract(uTime * 0.22 + timeOffset);

  // Precompute ray-sphere hit distance once for crisp planet occlusion
  float bSphere = dot(ro, rd);
  float cSphere = dot(ro, ro) - 1.0;
  float disc = bSphere * bSphere - cSphere;
  float tHit = disc > 0.0 ? (-bSphere - sqrt(disc)) : 1e6;

  vec3 prevPt = worldToView * (normalize(aW) * 1.015);
  const int STEPS = 20;
  for (int i = 1; i <= STEPS; i++) {
    float f = float(i) / float(STEPS);
    vec3 dirW = normalize(mix(aW, bW, f));
    float lift = 1.015 + sin(f * 3.14159) * 0.165;
    vec3 pt = worldToView * (dirW * lift);
    vec3 mid = (prevPt + pt) * 0.5;
    float tRay = dot(mid - ro, rd);
    if (tRay > 0.0 && tRay < tHit + 0.025) {
      vec3 closest = ro + rd * tRay;
      float segDist = distToSegment3(closest, prevPt, pt);
      minDist = min(minDist, segDist);
      float fMid = (float(i) - 0.5) / float(STEPS);
      float pDelta = abs(fMid - tPacket);
      packetGlow = max(packetGlow, exp(-pDelta * 14.0) * exp(-segDist * 75.0));
    }
    prevPt = pt;
  }
  return vec2(minDist, packetGlow);
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(16.0), uSize - vec2(uBleed * 2.0));
  vec2 pBox = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));

  float dBox = sdRoundRect(pBox, halfBox, r);
  float boxMask = 1.0 - smoothstep(-1.0 * uDpr, 1.0 * uDpr, dBox);

  // Aspect-correct normalized screen coordinates inside the viewport
  vec2 uv = (px - vec2(uBleed)) / innerSize;
  vec2 sc = (uv * 2.0 - 1.0) * vec2(innerSize.x / max(1.0, innerSize.y), 1.0);
  // Subtle right-of-center composition so left HUD floats cleanly over deep orbital space
  vec2 camSc = sc - vec2(0.06, -0.02);

  // Deep aerospace charcoal-navy backdrop with subtle radial atmospheric depth
  float bgRad = length(camSc);
  vec3 col = mix(vec3(0.036, 0.052, 0.082), vec3(0.016, 0.02, 0.03), smoothstep(0.1, 1.35, bgRad));

  // Crisp subtle starfield in deep space
  vec2 starCell = floor(uv * vec2(96.0, 56.0));
  float starRnd = hash31(vec3(starCell, 7.3));
  if (starRnd > 0.985) {
    vec2 starF = fract(uv * vec2(96.0, 56.0)) - 0.5;
    float twinkle = 0.6 + 0.4 * sin(uTime * 1.8 + starRnd * 60.0);
    float starDot = exp(-dot(starF, starF) * 65.0) * twinkle * 0.45;
    col += vec3(0.82, 0.9, 1.0) * starDot;
  }

  // Camera ray setup (perspective camera looking at unit sphere centered at origin)
  vec3 ro = vec3(0.0, 0.0, 2.75);
  vec3 rd = normalize(vec3(camSc * 0.72, -1.68));

  // Ray-sphere intersection against radius 1.0 planet
  float b = dot(ro, rd);
  float c = dot(ro, ro) - 1.0;
  float disc = b * b - c;

  // World <-> View globe orientation matrices
  mat3 worldToView = rotX(uPitch) * rotY(uYaw);
  mat3 viewToWorld = transpose(worldToView);

  // Outer atmospheric Rayleigh scattering halo (visible around the limb even outside the sphere!)
  float closestToOrigin = length(ro + rd * max(0.0, -b));
  float limbGap = max(0.0, closestToOrigin - 1.0);
  float outerHalo = exp(-limbGap * 11.5) * 0.42 * uAtmosphere;
  float outerMist = exp(-limbGap * 3.6) * 0.14 * uAtmosphere;
  col += uAtmosphereColor * (outerHalo + outerMist);

  // Subtle orbital ring ellipse framing the globe
  float ringFade = exp(-abs(closestToOrigin - 1.24) * 52.0) * 0.14 * uAtmosphere;
  col += mix(uAtmosphereColor, vec3(0.9), 0.3) * ringFade;

  // Global hub coordinates (SFO, LDN, TYO, ZRH, SIN, GRU)
  vec3 hubSfo = latLonToVec(0.659, -2.136);  // 37.77 N, -122.42 W
  vec3 hubLdn = latLonToVec(0.899, -0.002);  // 51.51 N, -0.12 W
  vec3 hubTyo = latLonToVec(0.623, 2.437);   // 35.68 N, 139.65 E
  vec3 hubZrh = latLonToVec(0.827, 0.149);   // 47.37 N, 8.54 E
  vec3 hubSin = latLonToVec(0.023, 1.812);   // 1.35 N, 103.82 E
  vec3 hubGru = latLonToVec(-0.411, -0.814); // -23.55 S, -46.63 W
  vec3 hubTarget = latLonToVec(uTargetLatRad, uTargetLonRad);

  if (disc > 0.0) {
    float tHit = -b - sqrt(disc);
    vec3 hitV = ro + rd * tHit;
    vec3 nV = normalize(hitV);
    vec3 pW = normalize(viewToWorld * nV);

    // Directional solar lighting in view space (plus subtle interactive cursor rim boost)
    vec3 sunDirV = normalize(vec3(cos(uSunAngle), 0.34, sin(uSunAngle) * 0.7 + 0.52));
    float ndotl = dot(nV, sunDirV);
    float dayMask = smoothstep(-0.18, 0.24, ndotl);
    float twilight = exp(-pow((ndotl + 0.02) * 5.2, 2.0));

    // Procedural continents, bathymetry & bump-mapped mountain relief
    float elev = landElevation(pW);
    float isLand = smoothstep(-0.006, 0.014, elev);
    float coast = exp(-abs(elev) * 62.0);
    float polar = smoothstep(0.76, 0.92, abs(pW.y) + elev * 0.18);

    // Finite-difference relief normal perturbation on continents
    float eps = 0.008;
    float eX = landElevation(normalize(pW + vec3(eps, 0.0, 0.0)));
    float eY = landElevation(normalize(pW + vec3(0.0, eps, 0.0)));
    vec3 bumpedN = normalize(nV + worldToView * vec3((elev - eX) * 2.2, (elev - eY) * 2.2, 0.0) * isLand);
    float reliefLight = max(dot(bumpedN, sunDirV), 0.0);

    // Precision lat/lon graticule lines etched delicately across oceans
    float lonAngle = atan(pW.x, pW.z);
    float latAngle = asin(clamp(pW.y, -1.0, 1.0));
    float lonLine = smoothstep(0.965, 1.0, abs(cos(lonAngle * 12.0)));
    float latLine = smoothstep(0.965, 1.0, abs(cos(latAngle * 12.0)));
    float graticule = max(lonLine, latLine) * (1.0 - isLand * 0.65) * 0.12;

    // Ocean shading with subtle sunlit specular sheen
    vec3 halfV = normalize(sunDirV - rd);
    float oceanSpec = pow(max(dot(nV, halfV), 0.0), 46.0) * (1.0 - isLand) * dayMask * 0.42;
    vec3 oceanDay = mix(uOceanColor * 0.65, uOceanColor * 1.35, smoothstep(-0.35, 0.0, elev)) * (0.35 + 0.75 * max(ndotl, 0.0));
    vec3 oceanNight = uOceanColor * 0.24;
    vec3 oceanCol = mix(oceanNight, oceanDay, dayMask) + vec3(0.75, 0.88, 1.0) * oceanSpec;

    // Continental shading: sleek obsidian-graphite terrain with crisp cyan coastlines & polar frost
    vec3 landDay = mix(vec3(0.11, 0.15, 0.21), vec3(0.24, 0.29, 0.36), clamp(elev * 3.8, 0.0, 1.0)) * (0.28 + 0.95 * reliefLight);
    landDay = mix(landDay, vec3(0.62, 0.72, 0.82) * (0.4 + 0.6 * reliefLight), polar * 0.65);
    vec3 landNight = vec3(0.032, 0.04, 0.058);

    // Golden city-light clusters glowing along night-side coastlines & urban hubs
    float cityNoise = noise3(pW * 34.0) * noise3(pW * 78.0);
    float coastalUrban = exp(-max(elev, 0.0) * 14.0) * isLand;
    float cityLights = smoothstep(0.32, 0.58, cityNoise) * coastalUrban * (1.0 - dayMask) * 1.65;
    vec3 landCol = mix(landNight, landDay, dayMask) + vec3(1.0, 0.76, 0.42) * cityLights;

    vec3 surf = mix(oceanCol, landCol, isLand);
    // Crisp glowing coastline trace + delicate graticule
    surf += mix(uAtmosphereColor, vec3(0.55, 0.92, 0.98), 0.5) * (coast * (0.22 + 0.28 * dayMask) + graticule);
    // Warm golden solar terminator scatter
    surf += vec3(1.0, 0.52, 0.24) * twilight * (0.14 + 0.1 * isLand);

    // Rayleigh Fresnel atmospheric rim across the front of the globe
    float fresnel = pow(1.0 - max(dot(nV, -rd), 0.0), 3.1);
    surf += uAtmosphereColor * fresnel * (0.72 + 0.55 * dayMask) * uAtmosphere;

    // Global hub beacons pinned directly onto the 3D sphere surface
    float hubGlow = 0.0;
    float dSfo = length(pW - hubSfo);
    float dLdn = length(pW - hubLdn);
    float dTyo = length(pW - hubTyo);
    float dZrh = length(pW - hubZrh);
    float dSin = length(pW - hubSin);
    float dGru = length(pW - hubGru);
    float minHub = min(min(min(dSfo, dLdn), min(dTyo, dZrh)), min(dSin, dGru));
    hubGlow += exp(-minHub * 42.0) * 1.15;
    surf += vec3(0.45, 0.92, 1.0) * hubGlow;

    // Focused active hub pulsing signal-amber targeting reticle right on the 3D Earth!
    float dTarget = length(pW - hubTarget);
    float targetCore = exp(-dTarget * 46.0) * 1.85;
    float ringWave = fract(uTime * 0.55);
    float targetRing = exp(-abs(dTarget - (0.045 + ringWave * 0.09)) * 95.0) * (1.0 - ringWave) * 1.25;
    float staticRing = exp(-abs(dTarget - 0.055) * 110.0) * 0.75;
    surf += uBeaconColor * (targetCore + targetRing + staticRing);

    // Crisp anti-aliased sphere limb blend
    float sphereEdge = smoothstep(0.0, 0.032, sqrt(disc));
    col = mix(col, surf, sphereEdge);
  }

  // Elevated 3D great-circle orbital network arcs & traveling light packets
  if (uArcIntensity > 0.01) {
    vec2 arc1 = evalOrbitalArc(ro, rd, worldToView, hubSfo, hubTyo, 0.0);
    vec2 arc2 = evalOrbitalArc(ro, rd, worldToView, hubSfo, hubLdn, 0.23);
    vec2 arc3 = evalOrbitalArc(ro, rd, worldToView, hubLdn, hubZrh, 0.41);
    vec2 arc4 = evalOrbitalArc(ro, rd, worldToView, hubZrh, hubSin, 0.58);
    vec2 arc5 = evalOrbitalArc(ro, rd, worldToView, hubSin, hubTyo, 0.76);
    vec2 arc6 = evalOrbitalArc(ro, rd, worldToView, hubSfo, hubGru, 0.91);

    float lineGlow =
      exp(-arc1.x * 135.0) +
      exp(-arc2.x * 135.0) +
      exp(-arc3.x * 135.0) +
      exp(-arc4.x * 135.0) +
      exp(-arc5.x * 135.0) +
      exp(-arc6.x * 135.0);
    float packets = arc1.y + arc2.y + arc3.y + arc4.y + arc5.y + arc6.y;

    col += mix(uAtmosphereColor, vec3(0.45, 0.95, 1.0), 0.55) * lineGlow * 0.38 * uArcIntensity;
    col += mix(uBeaconColor, vec3(1.0, 0.95, 0.85), 0.45) * packets * 0.95 * uArcIntensity;
  }

  // Precision viewport hairline bezel
  float innerRim = exp(-abs(dBox + 1.0 * uDpr) * (0.9 / max(1.0, uDpr))) * 0.22;
  col += vec3(0.72, 0.82, 0.95) * innerRim;

  vec3 finalCol = tonemap(col);
  float alpha = clamp(boxMask, 0.0, 1.0);
  outColor = vec4(finalCol * alpha, alpha);
}`,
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

float sdRoundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  vec2 px = vUv * uSize;
  vec2 innerSize = max(vec2(16.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  vec2 halfBox = innerSize * 0.5;
  float r = min(uRadius * uDpr, min(halfBox.x, halfBox.y));
  float d = sdRoundRect(p, halfBox, r);
  float inside = 1.0 - smoothstep(-1.0, 1.0, d);

  // Subtle curved sapphire top-bevel reflection over floating HTML HUD
  vec2 uv = (px - vec2(uBleed)) / innerSize;
  float topSheen = exp(-uv.y * 11.0) * 0.04 * inside;
  float rimSpec = exp(-abs(d + 1.0 * uDpr) * (0.9 / max(1.0, uDpr))) * smoothstep(0.4, -0.7, (uv.y * 2.0 - 1.0)) * 0.16;
  float alpha = clamp(topSheen + rimSpec, 0.0, 0.18);
  outColor = vec4(vec3(0.88, 0.94, 1.0) * alpha, alpha);
}`,
  onFrame({ mode, ui, scene, dt, state }) {
    const targetLon = Number(scene.params.targetLon ?? 139.65);
    const targetLat = Number(scene.params.targetLat ?? 35.68);
    const spinSpeed = Number(scene.params.spinSpeed ?? 0.14);
    const g = getGlobeState(state, targetLon, targetLat);

    // Trigger smooth spring camera flight whenever targetLon/targetLat changes (sidebar click or Inspector!)
    if (
      Math.abs(targetLon - g.lastTargetLon) > 0.01 ||
      Math.abs(targetLat - g.lastTargetLat) > 0.01
    ) {
      g.lastTargetLon = targetLon;
      g.lastTargetLat = targetLat;
      g.flyGoalYaw = -targetLon * DEG2RAD;
      g.flyGoalPitch = Math.max(-1.05, Math.min(1.05, targetLat * DEG2RAD * 0.72));
      g.flyToActive = true;
      g.velYaw = 0;
      g.velPitch = 0;
    }

    const safeDt = Math.min(0.05, Math.max(0.004, dt || 1 / 60));

    if (mode === 'preview' && ui.pointer.down && ui.pointer.inside) {
      g.flyToActive = false;
      if (g.dragging) {
        const dx = ui.pointer.nx - g.lastPtrNx;
        const dy = ui.pointer.ny - g.lastPtrNy;
        const stepYaw = dx * 3.8;
        const stepPitch = dy * 2.4;
        g.yaw += stepYaw;
        g.pitch = Math.max(-1.1, Math.min(1.1, g.pitch + stepPitch));
        g.velYaw = stepYaw / safeDt;
        g.velPitch = stepPitch / safeDt;
      }
      g.dragging = true;
      g.lastPtrNx = ui.pointer.nx;
      g.lastPtrNy = ui.pointer.ny;
    } else {
      g.dragging = false;
      g.lastPtrNx = ui.pointer.nx;
      g.lastPtrNy = ui.pointer.ny;
      if (g.flyToActive) {
        const dyaw = wrapAngleDelta(g.flyGoalYaw - g.yaw);
        const dpitch = g.flyGoalPitch - g.pitch;
        const k = Math.min(1, safeDt * 6.5);
        g.yaw += dyaw * k;
        g.pitch += dpitch * k;
        if (Math.abs(dyaw) < 0.003 && Math.abs(dpitch) < 0.003) {
          g.yaw = g.flyGoalYaw;
          g.pitch = g.flyGoalPitch;
          g.flyToActive = false;
        }
      } else {
        // Momentum inertia decay + gentle orbital drift
        g.yaw += g.velYaw * safeDt;
        g.pitch = Math.max(-1.1, Math.min(1.1, g.pitch + g.velPitch * safeDt));
        const damp = Math.pow(0.08, safeDt);
        g.velYaw *= damp;
        g.velPitch *= damp;
        if (Math.abs(g.velYaw) < 0.02) {
          g.yaw += spinSpeed * safeDt * (mode === 'design' ? 0.35 : 1.0);
        }
      }
    }
  },
  uniforms({ scene, state }) {
    const targetLon = Number(scene.params.targetLon ?? 139.65);
    const targetLat = Number(scene.params.targetLat ?? 35.68);
    const g = getGlobeState(state, targetLon, targetLat);
    return {
      uYaw: g.yaw,
      uPitch: g.pitch,
      uTargetLonRad: targetLon * DEG2RAD,
      uTargetLatRad: targetLat * DEG2RAD,
    };
  },
});

export default plugin;

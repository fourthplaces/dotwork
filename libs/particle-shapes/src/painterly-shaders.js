/* ============================================================
   NATIVE PAINTERLY PIPELINE SHADERS (WebGL2)

   Scene-aware multi-pass oil painting architecture inspired by
   Maxime Heckel's painting9, running natively over Dotwork's
   Color + G-Buffer (depth, analytical motion/tangent, coverage).

   It takes from: painterly-pigment.js.
   ============================================================ */

import { PIGMENT_GLSL } from './painterly-pigment.js';

export const FULLSCREEN_VS = `#version 300 es
  void main() {
    gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
  }`;

const PAINTERLY_COMMON = `
  float hash21(vec2 p) {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453123);
  }
  vec2 hash22(vec2 p) {
    return fract(sin(vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)))) * 43758.5453);
  }
  float vnoise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(
      mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
      mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x),
      u.y
    );
  }`;

export const TENSOR_FS = `#version 300 es
  precision highp float;
  uniform sampler2D sourceTex, gbufTex, prevSourceTex, prevTensorTex;
  uniform vec2 paintRes;
  uniform float depthBrush, flowOrient;
  uniform int hasPrevSource;
  layout(location = 0) out vec4 outTensor;
  layout(location = 1) out vec4 outMotion;

  float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

  void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);
    ivec2 limit = ivec2(paintRes) - 1;

    vec3 sx = vec3(0.0), sy = vec3(0.0);
    float dxDepth = 0.0, dyDepth = 0.0;
    float dxLum = 0.0, dyLum = 0.0;
    float depthSum = 0.0;
    vec2 velSum = vec2(0.0);
    float covSum = 0.0;

    for (int y = -1; y <= 1; y++) {
      for (int x = -1; x <= 1; x++) {
        ivec2 tc = clamp(coord + ivec2(x, y) * 3, ivec2(0), limit);
        vec3 c = texelFetch(sourceTex, tc, 0).rgb;
        vec4 gb = texelFetch(gbufTex, tc, 0);
        float wx = float(x) * (y == 0 ? 2.0 : 1.0);
        float wy = float(y) * (x == 0 ? 2.0 : 1.0);
        sx += c * wx;
        sy += c * wy;

        ivec2 ec = clamp(coord + ivec2(x, y), ivec2(0), limit);
        float eLum = luma(texelFetch(sourceTex, ec, 0).rgb);
        float eDep = texelFetch(gbufTex, ec, 0).r;
        dxLum += eLum * wx;
        dyLum += eLum * wy;
        dxDepth += eDep * wx;
        dyDepth += eDep * wy;

        depthSum += gb.r;
        velSum += (gb.gb * 2.0 - 1.0);
        covSum += gb.a;
      }
    }

    float avgDepth = depthSum / 9.0;
    vec2 avgVel = velSum / 9.0;
    float avgCov = covSum / 9.0;
    float velMag = length(avgVel);

    float gx = dot(sx, sx);
    float gy = dot(sy, sy);
    float gxy = dot(sx, sy);

    if (flowOrient > 0.001 && velMag > 0.08) {
      vec2 dir = avgVel / max(velMag, 0.0001);
      vec2 perp = vec2(-dir.y, dir.x);
      float flowEnergy = max(gx + gy, 0.16);
      float fw = clamp(flowOrient, 0.0, 1.0) * smoothstep(0.08, 0.45, velMag) * 0.48;
      gx = mix(gx, perp.x * perp.x * flowEnergy, fw);
      gy = mix(gy, perp.y * perp.y * flowEnergy, fw);
      gxy = mix(gxy, perp.x * perp.y * flowEnergy, fw);
    }

    float detail = smoothstep(0.035, 0.20, sqrt(max(gx + gy, 0.0)));
    float detailScale = mix(1.36, 0.48, detail);
    float depthScale = mix(0.68, 1.56, smoothstep(0.08, 0.90, avgDepth));
    float sizeFactor = clamp(mix(detailScale, detailScale * depthScale, clamp(depthBrush, 0.0, 1.0)), 0.42, 1.75);
    vec4 curTensor = vec4(gx, gy, gxy, sizeFactor);
    /* Temporal smoothing on the structure tensor prevents brushstrokes from whipping/spinning
       when moving foliage or particles cross a stroke cell */
    if (hasPrevSource == 1) {
      vec4 prevT = texelFetch(prevTensorTex, coord, 0);
      outTensor = mix(prevT, curTensor, 0.08);
    } else {
      outTensor = curTensor;
    }

    float colorDelta = 0.0;
    if (hasPrevSource == 1) {
      ivec2 offs[5] = ivec2[5](
        ivec2(0, 0), ivec2(3, 0), ivec2(-3, 0), ivec2(0, 3), ivec2(0, -3)
      );
      for (int i = 0; i < 5; i++) {
        ivec2 mc = clamp(coord + offs[i], ivec2(0), limit);
        vec3 curC = texelFetch(sourceTex, mc, 0).rgb;
        vec3 prvC = texelFetch(prevSourceTex, mc, 0).rgb;
        colorDelta = max(colorDelta, length(curC - prvC));
      }
    }

    float lumEdge = length(vec2(dxLum, dyLum));
    float depthEdge = length(vec2(dxDepth, dyDepth)) * 2.2;
    float outlineEdge = clamp(max(lumEdge * 0.65, depthEdge), 0.0, 1.0);
    outMotion = vec4(colorDelta, velMag, outlineEdge, avgCov);
  }`;

export const STROKE_FS = `#version 300 es
  precision highp float;
  uniform sampler2D sourceTex, tensorTex;
  uniform vec2 paintRes, frameHalf, passOffset;
  uniform float gridSize, layerSeed, bend, framed, scaleBoost, tapSpread, layerOpacity, colorJitter;
  uniform int padding;
  layout(location = 0) out vec4 out0;
  layout(location = 1) out vec4 out1;
  layout(location = 2) out vec4 out2;
  ${PAINTERLY_COMMON}

  vec3 rgbToHsv(vec3 c) {
    vec4 K = vec4(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
    vec4 p = c.g >= c.b ? vec4(c.gb, K.xy) : vec4(c.bg, K.wz);
    vec4 q = c.r >= p.x ? vec4(c.r, p.yzx) : vec4(p.xyw, c.r);
    float d = q.x - min(q.w, q.y);
    return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
  }
  vec3 hsvToRgb(vec3 c) {
    vec3 p = abs(fract(c.xxx + vec3(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0);
    return c.z * mix(vec3(1.0), clamp(p - 1.0, 0.0, 1.0), c.y);
  }

  vec4 strokeProfile(vec2 seed) {
    float choice = hash21(seed + vec2(17.3, 53.7));
    vec4 broad = vec4(1.20, 1.02, 0.84, 0.14);
    vec4 dab = vec4(0.84, 0.64, 1.0, 0.90);
    vec4 streak = vec4(0.94, 1.68, 1.52, 0.38);
    vec4 prof = mix(broad, dab, smoothstep(0.36, 0.48, choice));
    prof = mix(prof, streak, smoothstep(0.68, 0.78, choice));
    vec2 detail = hash22(seed + vec2(91.7, 26.4));
    prof.x *= mix(0.88, 1.14, detail.x);
    prof.y *= mix(0.88, 1.14, detail.y);
    prof.z *= mix(0.88, 1.14, hash21(seed + vec2(7.1, 83.2)));
    prof.w = clamp(prof.w + (detail.x - 0.5) * 0.16, 0.0, 1.0);
    return prof;
  }

  void main() {
    ivec2 cellIdx = ivec2(gl_FragCoord.xy);
    vec2 strokeCell = vec2(float(cellIdx.x - padding), float(cellIdx.y - padding));
    float aspect = paintRes.x / max(paintRes.y, 1.0);

    vec2 baseJitter = hash22(strokeCell + vec2(layerSeed, layerSeed * 1.37));
    vec2 jitter = fract(baseJitter + passOffset);
    vec2 p = (strokeCell + jitter) / (gridSize * vec2(aspect, 1.0));
    out0 = vec4(0.0);
    out1 = vec4(0.0);
    out2 = vec4(0.0);

    if (framed > 0.5) {
      float wobbleX = (vnoise(vec2(p.y * 14.0, 3.7)) - 0.5) * 0.012;
      float wobbleY = (vnoise(vec2(p.x * 14.0, 9.1)) - 0.5) * 0.012;
      if (abs(p.x - 0.5) > frameHalf.x + wobbleX || abs(p.y - 0.5) > frameHalf.y + wobbleY) return;
    } else {
      if (p.x < -0.05 || p.x > 1.05 || p.y < -0.05 || p.y > 1.05) return;
    }

    vec2 sp = clamp(p, vec2(0.002), vec2(0.998));
    vec2 tap = vec2(tapSpread / max(gridSize * aspect, 4.0), tapSpread / max(gridSize, 4.0));
    vec3 base = texture(sourceTex, sp).rgb * 0.44
      + texture(sourceTex, clamp(sp + vec2(tap.x, 0.0), vec2(0.002), vec2(0.998))).rgb * 0.14
      + texture(sourceTex, clamp(sp - vec2(tap.x, 0.0), vec2(0.002), vec2(0.998))).rgb * 0.14
      + texture(sourceTex, clamp(sp + vec2(0.0, tap.y), vec2(0.002), vec2(0.998))).rgb * 0.14
      + texture(sourceTex, clamp(sp - vec2(0.0, tap.y), vec2(0.002), vec2(0.998))).rgb * 0.14;

    ivec2 tCoord = clamp(ivec2(sp * paintRes), ivec2(0), ivec2(paintRes) - 1);
    vec4 field = texelFetch(tensorTex, tCoord, 0);
    vec4 profile = strokeProfile(strokeCell + vec2(layerSeed * 0.31, 7.13) + passOffset * 19.0);

    float scaleNorm = (24.0 / max(gridSize, 8.0)) * scaleBoost;
    float sSize = scaleNorm * mix(1.0, profile.x, 0.68) * field.a;
    float sLen = 1.44 * mix(1.0, profile.y, 0.68);
    float sThin = 1.0 * mix(1.0, profile.z, 0.68);
    float sRound = clamp(0.58 + 0.68 * (profile.w - 0.35), 0.0, 1.0);

    vec2 tensorDir = vec2(field.r - field.g, 2.0 * field.b);
    float angle = length(tensorDir) > 0.00001 ? 0.5 * atan(tensorDir.y, tensorDir.x) + 1.5707963 : 0.0;
    float flowAngle = (vnoise(p * vec2(aspect, 1.0) * 2.5 + vec2(13.7, 5.1)) - 0.5) * 3.14159265;
    float energy = max(field.r + field.g, 0.0);
    float coherence = clamp(length(tensorDir) / max(energy, 0.00001), 0.0, 1.0);
    float confidence = smoothstep(0.025, 0.13, sqrt(energy)) * smoothstep(0.25, 0.82, coherence);
    float diff = flowAngle - angle;
    angle += 0.5 * atan(sin(2.0 * diff), cos(2.0 * diff)) * (1.0 - confidence) * 0.88;

    vec3 hsv = rgbToHsv(base);
    float hueSpread = (hsv.z > 0.12 ? 0.62 : 0.22) * colorJitter;
    vec2 hSeed = p + vec2(layerSeed, layerSeed * 0.73) + passOffset * 7.1;
    float hJit = hash21(hSeed) < 0.75
      ? mix(-0.013, 0.012, hash21(hSeed + vec2(1.0, 2.0)))
      : mix(-0.028, 0.028, hash21(hSeed + vec2(1.0, 2.0)));
    hsv.x = fract(hsv.x + hJit * hueSpread + 1.0);
    hsv.y = clamp(hsv.y * mix(1.06, 1.16, clamp(colorJitter, 0.0, 1.5)), 0.0, 1.0);
    float vSpan = (hsv.z < 0.14 ? 0.020 : 0.044) * colorJitter;
    hsv.z = clamp(hsv.z + (hash21(strokeCell + vec2(layerSeed * 0.51, 4.7) + passOffset * 13.0) - 0.5) * vSpan, 0.02, 0.99);
    vec3 pigment = clamp(hsvToRgb(hsv), 0.0, 1.0);

    out0 = vec4(p, vec2(2.0 / max(sLen, 0.1), 2.8 * sThin) / max(sSize, 0.05));
    out1 = vec4(cos(angle), sin(angle), sRound, 1.0 + bend);
    out2 = vec4(pigment, layerOpacity);
  }`;

export const PAINT_FS = `#version 300 es
  precision highp float;
  uniform sampler2D strokeTex0, strokeTex1, strokeTex2;
  uniform sampler2D baseTex, metaTex, sourceTex, prevFrameTex, motionTex, paperTex;
  uniform vec2 paintRes, frameHalf;
  uniform vec3 ground, matColor;
  uniform float gridSize, framed, layerSeed, edgeStop, pigmentMix, motionThreshold, maxPasses;
  uniform int cols, rows, padding, passMode, doTemporal;
  layout(location = 0) out vec4 outPaint;
  layout(location = 1) out vec4 outMeta;
  ${PAINTERLY_COMMON}
  ${PIGMENT_GLSL}

  vec2 proceduralBrush(vec2 brushUv, float shapeMask, vec2 px, vec2 variation) {
    float ridges = vnoise(brushUv * vec2(2.5 / 1.35, 22.0) + variation * 97.0);
    float cloud = vnoise(brushUv * vec2(3.0, 5.0) + variation * 43.0);
    float tooth = texture(paperTex, px / 300.0).r;
    float grain = ridges * 0.52 + tooth * 0.30 + cloud * 0.18;
    float threshold = 0.62 * (1.0 - grain) - 0.24;
    float load = mix(0.90, 0.30, smoothstep(0.15, 1.0, brushUv.x));
    float edge = mix(1.0, 0.58, smoothstep(0.55, 1.0, abs(brushUv.y * 2.0 - 1.0)));
    float landing = smoothstep(0.0, 0.05 + variation.x * 0.08, brushUv.x);
    float coverage = shapeMask * landing * smoothstep(threshold - 0.14, threshold + 0.14, load * edge);
    float height = load * (0.24 + 0.76 * ridges) * (0.78 + 0.22 * tooth);
    return vec2(coverage, height);
  }

  void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);
    ivec2 limit = ivec2(paintRes) - 1;
    vec2 uv = (vec2(coord) + 0.5) / paintRes;
    float aspect = paintRes.x / max(paintRes.y, 1.0);

    bool outsideFrame = framed > 0.5 && (abs(uv.x - 0.5) > frameHalf.x || abs(uv.y - 0.5) > frameHalf.y);
    vec3 src = texelFetch(sourceTex, clamp(coord, ivec2(0), limit), 0).rgb;
    vec4 mSample = texelFetch(motionTex, clamp(coord, ivec2(0), limit), 0);
    /* Drive selective refresh strictly from true dilated RGB frame delta (matching painting9 Motion threshold),
       so slow atmospheric sky/mountain drift settles into rich museum oil instead of constantly repainting */
    float motion = mSample.r;
    float isMoving = smoothstep(motionThreshold, motionThreshold * 3.2, motion);

    vec3 col;
    float paintHeight;
    float stillAge;
    float paintCov;
    float stillStreak;
    float strokeWeight = 1.0;

    if (passMode == 0) {
      /* sourceTex is already cleared to ground before backplates/particles — never double-darken with ground */
      col = outsideFrame ? matColor : src;
      paintHeight = outsideFrame ? 0.0 : 0.10;
      stillAge = outsideFrame ? 0.0 : 1.0;
      paintCov = outsideFrame ? 0.0 : 1.0;
      stillStreak = 10.0;
    } else {
      vec4 prev = texelFetch(baseTex, clamp(coord, ivec2(0), limit), 0);
      vec4 meta = texelFetch(metaTex, clamp(coord, ivec2(0), limit), 0);
      col = prev.rgb;
      paintHeight = prev.a;
      stillAge = meta.r;
      paintCov = meta.g;
      stillStreak = meta.b;

      if (passMode == 2) {
        if (isMoving <= 0.015) {
          /* Pixel is still: advance its stillness streak so progressive accumulation only runs on genuinely settled pixels */
          outPaint = prev;
          outMeta = vec4(stillAge, paintCov, min(stillStreak + 1.0, 24.0), 1.0);
          return;
        }
        /* Actively moving pixel: calm oil-paint inertia tracks true src (ZERO dark-ground bleed!).
           Drop stillAge only gently so a passing leaf heals back smoothly in a few fine passes
           instead of tearing down 45 layers of settled oil paint in its wake. */
        if (!outsideFrame) {
          col = mix(col, src, isMoving * 0.24);
          paintHeight = mix(paintHeight, 0.18, isMoving * 0.10);
        }
        strokeWeight = isMoving * 0.42;
        stillAge = max(stillAge - isMoving * 2.5, min(stillAge, maxPasses - 6.0));
        stillStreak = 0.0;
      } else if (passMode == 3) {
        /* Progressive R2 accumulation ONLY on pixels that have been genuinely still for >= 10 frames
           — eliminates 60Hz boiling/spinning on continuously swaying foliage & drifting leaves! */
        if (isMoving > 0.04 || stillStreak < 10.0 || stillAge >= maxPasses) {
          outPaint = prev;
          outMeta = meta;
          return;
        }
        float progress = clamp(stillAge / max(maxPasses, 1.0), 0.0, 1.0);
        strokeWeight = (1.0 - isMoving) * mix(0.68, 0.30, progress);
        stillAge = min(maxPasses, stillAge + 1.0);
      } else {
        stillAge = min(maxPasses, stillAge + 1.0);
      }
    }

    vec2 cell = floor(uv * gridSize * vec2(aspect, 1.0));
    int searchRadius = padding - 1;
    for (int dy = -2; dy <= 2; dy++) {
      if (abs(dy) > searchRadius) continue;
      for (int dx = -2; dx <= 2; dx++) {
        if (abs(dx) > searchRadius) continue;
        int cx = int(cell.x) + dx + padding;
        int cy = int(cell.y) + dy + padding;
        if (cx < 0 || cx >= cols || cy < 0 || cy >= rows) continue;

        vec4 shape = texelFetch(strokeTex1, ivec2(cx, cy), 0);
        if (shape.w <= 0.001) continue;
        vec4 placement = texelFetch(strokeTex0, ivec2(cx, cy), 0);
        vec2 delta = (uv - placement.xy) * vec2(aspect, 1.0);
        vec2 offset = vec2(
          shape.x * delta.x + shape.y * delta.y,
          -shape.y * delta.x + shape.x * delta.y
        ) * placement.zw;
        vec2 shapeOffset = offset * vec2(aspect, 1.0);
        vec2 halfSize = vec2(0.018 * aspect, 0.01) + 0.01;
        vec2 local = shapeOffset / halfSize;
        if (abs(local.x) >= 1.0 || abs(local.y) >= 1.0) continue;

        float sBend = shape.w - 1.0;
        vec2 strokeSeed = hash22(vec2(float(cx - padding), float(cy - padding)) + vec2(31.7 + layerSeed * 0.29, 9.2));
        float signedBend = sBend * (strokeSeed.x > 0.5 ? 1.0 : -1.0);
        local.y = (local.y - signedBend * (1.0 - local.x * local.x)) / max(1.0 - sBend, 0.15);

        float rad = shape.z;
        float capX = max(abs(local.x) - (1.0 - rad), 0.0);
        float crossSec = 1.0 - rad + sqrt(max(rad * rad - capX * capX, 0.0));
        if (crossSec <= 0.0001 || abs(local.y) >= crossSec) continue;

        vec2 brushUv = vec2(local.x, local.y / crossSec) * 0.5 + 0.5;
        float shapeMask = 1.0 - smoothstep(crossSec - 0.018, crossSec, abs(local.y));
        vec4 paintInfo = texelFetch(strokeTex2, ivec2(cx, cy), 0);
        vec2 brushSample = proceduralBrush(brushUv, shapeMask, vec2(coord), strokeSeed);
        float coverage = brushSample.x;

        if (coverage > 0.01 && paintInfo.a > 0.0) {
          vec3 cDiff = paintInfo.rgb - src;
          float edgeWeight = outsideFrame ? 1.0 : exp(-dot(cDiff, cDiff) * edgeStop);
          float amount = clamp(coverage * paintInfo.a * edgeWeight * strokeWeight, 0.0, 1.0);
          if (amount > 0.004) {
            if (outsideFrame && paintCov < 0.05) {
              col = mix(col, paintInfo.rgb, amount);
            } else {
              col = mixPigmentsKM(col, paintInfo.rgb, amount, pigmentMix);
            }
            paintHeight = mix(paintHeight, brushSample.y, amount);
            paintCov = clamp(paintCov + amount * (1.0 - paintCov), 0.0, 1.0);
          }
        }
      }
    }

    vec4 resPaint = vec4(clamp(col, vec3(0.02), vec3(0.992)), clamp(paintHeight, 0.0, 1.0));
    if (doTemporal == 1) {
      vec4 prevFrame = texelFetch(prevFrameTex, clamp(coord, ivec2(0), limit), 0);
      resPaint = mix(prevFrame, resPaint, 0.34);
    }
    outPaint = resPaint;
    outMeta = vec4(stillAge, paintCov, stillStreak, 1.0);
  }`;

export const PRESENT_FS = `#version 300 es
  precision highp float;
  uniform sampler2D paintTex, metaTex, sourceTex, motionTex, paperTex;
  uniform vec2 screenRes, paintRes, frameHalf;
  uniform vec3 matColor;
  uniform float relief, paper, painterly, framed, lightX, lightY, lightHeight, outlines;
  out vec4 outColor;

  float samplePaper(vec2 px) {
    return texture(paperTex, px / 300.0).r;
  }

  void main() {
    vec2 uv = gl_FragCoord.xy / screenRes;
    vec4 paint = texture(paintTex, uv);
    vec4 meta = texture(metaTex, uv);
    bool outsideFrame = framed > 0.5 && (abs(uv.x - 0.5) > frameHalf.x || abs(uv.y - 0.5) > frameHalf.y);

    if (outsideFrame && meta.g <= 0.01) {
      float g = samplePaper(gl_FragCoord.xy);
      vec3 mat = matColor * (1.0 - (1.0 - g) * max(paper, 0.12) * 0.09);
      outColor = vec4(clamp(mat, 0.0, 1.0), 1.0);
      return;
    }

    float paperAmt = paper * mix(1.0, 0.26, clamp(paint.a, 0.0, 1.0));
    float lum = dot(paint.rgb, vec3(0.299, 0.587, 0.114));
    float localRelief = relief * mix(0.50, 1.24, smoothstep(0.05, 0.28, lum));

    vec2 texel = 1.0 / paintRes;
    float dx = 0.0, dy = 0.0;
    for (int y = -1; y <= 1; y++) {
      for (int x = -1; x <= 1; x++) {
        float ph = texture(paintTex, clamp(uv + vec2(float(x), float(y)) * texel, vec2(0.0), vec2(1.0))).a;
        float pg = samplePaper(gl_FragCoord.xy + vec2(float(x), float(y)));
        float h = ph * localRelief * 1.15 + pg * paperAmt * 1.05;
        dx += h * float(x) * (y == 0 ? 2.0 : 1.0);
        dy += h * float(y) * (x == 0 ? 2.0 : 1.0);
      }
    }

    float aspect = screenRes.x / max(screenRes.y, 1.0);
    vec3 normal = normalize(vec3(-dx, -dy, 1.0));
    vec3 pos = vec3(uv.x * aspect, uv.y, 0.0);
    vec3 lightPos = vec3(lightX * aspect, lightY, max(lightHeight, 0.15) * 2.4);
    vec3 lightDir = normalize(lightPos - pos);
    vec3 halfDir = normalize(lightDir + vec3(0.0, 0.0, 1.0));

    float diffuse = 0.62 + max(dot(normal, lightDir), 0.0) * 0.58;
    float specMask = smoothstep(0.07, 0.34, lum) * clamp(paint.a * 1.38, 0.0, 1.0);
    float specular = pow(max(dot(normal, halfDir), 0.0), 22.0) * 0.11 * specMask;

    vec3 lin = pow(max(paint.rgb, vec3(0.0)), vec3(2.2));
    float paperTint = 1.0 - (1.0 - samplePaper(gl_FragCoord.xy)) * paperAmt * 0.10;
    vec3 litOil = clamp(pow(max(lin * diffuse * paperTint + vec3(specular), vec3(0.0)), vec3(1.0 / 2.2)), 0.0, 1.0);

    if (outlines > 0.001 && meta.g > 0.08) {
      vec2 wobble = vec2(
        samplePaper(gl_FragCoord.xy * 0.45) - 0.5,
        samplePaper(gl_FragCoord.xy * 0.45 + vec2(47.0, 83.0)) - 0.5
      ) * (2.4 / paintRes);
      float edgeVal = texture(motionTex, clamp(uv + wobble, vec2(0.0), vec2(1.0))).b;
      float inkMask = smoothstep(0.20, 0.52, edgeVal) * clamp(outlines, 0.0, 1.0) * meta.g;
      litOil = mix(litOil, vec3(0.09, 0.09, 0.086), inkMask * 0.85);
    }

    if (outsideFrame) {
      float g = samplePaper(gl_FragCoord.xy);
      vec3 mat = matColor * (1.0 - (1.0 - g) * max(paper, 0.12) * 0.09);
      outColor = vec4(mix(mat, litOil, smoothstep(0.01, 0.22, meta.g)), 1.0);
      return;
    }

    if (painterly >= 0.995) {
      outColor = vec4(litOil, 1.0);
      return;
    }

    vec3 src = texelFetch(sourceTex, clamp(ivec2(gl_FragCoord.xy), ivec2(0), ivec2(screenRes) - 1), 0).rgb;
    vec3 blended = mix(src, litOil, clamp(painterly, 0.0, 1.0));
    vec3 highlightLift = max(src - litOil, vec3(0.0)) * (1.0 - painterly) * 0.28;
    outColor = vec4(clamp(blended + highlightLift, 0.0, 1.0), 1.0);
  }`;

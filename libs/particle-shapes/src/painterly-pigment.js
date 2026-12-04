/* ============================================================
   SPECTRAL KUBELKA-MUNK PIGMENT MIXING (zero-asset, Worker-safe)

   Physical subtractive paint mixing inspired by Mixbox:
   converts sRGB colors to a 6-band visible reflectance spectrum
   (red, orange, yellow, green, cyan, blue), computes Kubelka-Munk
   absorption/scattering ratios K/S = (1 - R)^2 / (2R), mixes
   linearly in K/S pigment space, and reconstructs sRGB with exact
   endpoint + identity residual preservation.

   It takes from: nothing.
   ============================================================ */

export const PIGMENT_GLSL = `
  /* Convert linear RGB into a 6-band physical reflectance spectrum:
     s0=[red, orange, yellow], s1=[green, cyan, blue] */
  void rgbToSpectrum(vec3 c, out vec3 s0, out vec3 s1) {
    vec3 lc = clamp(c, vec3(0.003), vec3(0.996));
    float r = lc.r, g = lc.g, b = lc.b;
    float sR = clamp(0.97 * r + 0.02 * g + 0.01 * b, 0.003, 0.996);
    float sO = clamp(0.78 * r + 0.21 * g + 0.01 * b, 0.003, 0.996);
    float sY = clamp(0.42 * r + 0.56 * g + 0.02 * b, 0.003, 0.996);
    float sG = clamp(0.03 * r + 0.84 * g + 0.13 * b, 0.003, 0.996);
    float sC = clamp(0.01 * r + 0.28 * g + 0.71 * b, 0.003, 0.996);
    float sB = clamp(0.01 * r + 0.02 * g + 0.97 * b, 0.003, 0.996);
    /* Real cadmium yellow reflects strongly into green; real cobalt/phthalo blue carries a green-cyan tail */
    float yel = min(r, g);
    sY = clamp(sY + yel * 0.14, 0.003, 0.996);
    sG = clamp(sG + yel * 0.22, 0.003, 0.996);
    float blu = max(b - max(r, g * 0.85), 0.0);
    sC = clamp(sC + blu * 0.16, 0.003, 0.996);
    sG = clamp(sG + blu * 0.26, 0.003, 0.996);
    s0 = vec3(sR, sO, sY);
    s1 = vec3(sG, sC, sB);
  }

  vec3 spectrumToRgb(vec3 s0, vec3 s1) {
    float r = s0.x * 0.64 + s0.y * 0.28 + s0.z * 0.08;
    float g = s0.z * 0.22 + s1.x * 0.66 + s1.y * 0.12;
    float b = s1.y * 0.20 + s1.z * 0.80;
    return clamp(vec3(r, g, b), 0.0, 1.0);
  }

  vec3 kmKS(vec3 R) {
    vec3 r = clamp(R, vec3(0.003), vec3(0.996));
    vec3 omr = 1.0 - r;
    return (omr * omr) / (2.0 * r);
  }

  vec3 kmR(vec3 ks) {
    vec3 k = max(ks, vec3(0.0));
    return clamp(1.0 + k - sqrt(k * k + 2.0 * k), vec3(0.0), vec3(1.0));
  }

  vec3 mixPigmentsKM(vec3 aSrgb, vec3 bSrgb, float t, float kmAmount) {
    float u = clamp(t, 0.0, 1.0);
    vec3 linMix = mix(aSrgb, bSrgb, u);
    if (kmAmount <= 0.001) return linMix;

    vec3 aLin = pow(max(aSrgb, vec3(0.001)), vec3(2.2));
    vec3 bLin = pow(max(bSrgb, vec3(0.001)), vec3(2.2));

    vec3 a0, a1, b0, b1;
    rgbToSpectrum(aLin, a0, a1);
    rgbToSpectrum(bLin, b0, b1);

    /* Exact endpoint residual so mix(a, b, 0)==a, mix(a, b, 1)==b, and mix(c, c, t)==c */
    vec3 resA = aLin - spectrumToRgb(a0, a1);
    vec3 resB = bLin - spectrumToRgb(b0, b1);

    vec3 m0 = kmR(mix(kmKS(a0), kmKS(b0), u));
    vec3 m1 = kmR(mix(kmKS(a1), kmKS(b1), u));
    vec3 kmLin = clamp(spectrumToRgb(m0, m1) + mix(resA, resB, u), vec3(0.0), vec3(1.0));
    vec3 kmSrgb = pow(max(kmLin, vec3(0.0)), vec3(1.0 / 2.2));

    return clamp(mix(linMix, kmSrgb, clamp(kmAmount, 0.0, 1.0)), 0.0, 1.0);
  }
`;

function clamp01(v) {
  return Math.max(0, Math.min(1, v));
}
function clampSpec(v) {
  return Math.max(0.003, Math.min(0.996, v));
}
function jsRgbToSpectrum(c) {
  const r = clampSpec(c[0]);
  const g = clampSpec(c[1]);
  const b = clampSpec(c[2]);
  const yel = Math.min(r, g);
  const blu = Math.max(b - Math.max(r, g * 0.85), 0);
  return [
    clampSpec(0.97 * r + 0.02 * g + 0.01 * b),
    clampSpec(0.78 * r + 0.21 * g + 0.01 * b),
    clampSpec(0.42 * r + 0.56 * g + 0.02 * b + yel * 0.14),
    clampSpec(0.03 * r + 0.84 * g + 0.13 * b + yel * 0.22 + blu * 0.26),
    clampSpec(0.01 * r + 0.28 * g + 0.71 * b + blu * 0.16),
    clampSpec(0.01 * r + 0.02 * g + 0.97 * b),
  ];
}
function jsSpectrumToRgb(s) {
  return [
    clamp01(s[0] * 0.64 + s[1] * 0.28 + s[2] * 0.08),
    clamp01(s[2] * 0.22 + s[3] * 0.66 + s[4] * 0.12),
    clamp01(s[4] * 0.20 + s[5] * 0.80),
  ];
}
function jsKmKS(r) {
  const rr = clampSpec(r);
  const omr = 1 - rr;
  return (omr * omr) / (2 * rr);
}
function jsKmR(ks) {
  const k = Math.max(0, ks);
  return clamp01(1 + k - Math.sqrt(k * k + 2 * k));
}

export function mixPigmentsKM(aSrgb, bSrgb, t, kmAmount = 1) {
  const u = clamp01(t);
  const linMix = [
    aSrgb[0] + (bSrgb[0] - aSrgb[0]) * u,
    aSrgb[1] + (bSrgb[1] - aSrgb[1]) * u,
    aSrgb[2] + (bSrgb[2] - aSrgb[2]) * u,
  ];
  if (kmAmount <= 0.001) return linMix;

  const aLin = aSrgb.map((v) => Math.pow(Math.max(v, 0.001), 2.2));
  const bLin = bSrgb.map((v) => Math.pow(Math.max(v, 0.001), 2.2));
  const sa = jsRgbToSpectrum(aLin);
  const sb = jsRgbToSpectrum(bLin);
  const ra = jsSpectrumToRgb(sa);
  const rb = jsSpectrumToRgb(sb);
  const sm = sa.map((v, i) => jsKmR(jsKmKS(v) * (1 - u) + jsKmKS(sb[i]) * u));
  const base = jsSpectrumToRgb(sm);
  const kmSrgb = base.map((v, i) => {
    const res = (aLin[i] - ra[i]) * (1 - u) + (bLin[i] - rb[i]) * u;
    return Math.pow(Math.max(0, clamp01(v + res)), 1 / 2.2);
  });
  const k = clamp01(kmAmount);
  return kmSrgb.map((v, i) => clamp01(linMix[i] * (1 - k) + v * k));
}

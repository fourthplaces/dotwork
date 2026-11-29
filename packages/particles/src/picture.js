// The picture: a field of particles, a sphere, and a small world inside it.
// Moved as-is from the first single-file Reader, with its ties to the manuscript
// replaced by the options below. It knows nothing about pages, the Studio or the network.
import * as THREE from 'three';
import { LAYS, NUML, CASTS, FIGS, ARTS, NUMA, NUMF, COLS } from './looks.js';
import { KNOBS, at as scoreAt, knobNames, moments as scoreMoments, restOf } from '@dotwork/score';

var REST = { field: 0, stage: 0 };

// opts.canvas        where to draw
// opts.picker        optional element to hold the dials for trying other looks
// opts.center        true when the picture has the whole canvas to itself
// opts.frame(dt)     called every frame; returns the cue the picture should show
// opts.onTap()       the picture was tapped
// opts.onFull(on)    the picture went full screen, or came back
// opts.onBeforeResize(), opts.onResize()
// Returns null when WebGL is not available.
export function createPicture(opts) {
  'use strict';
  var canvas = opts.canvas, renderer = null;
  try { renderer = new THREE.WebGLRenderer({ canvas: canvas, antialias: true, alpha: false }); } catch (e) { renderer = null; }
  if (!renderer) return null;
  var dive = 0, diveTgt = 0;
  var dead = false, heard = [];
  function listen(target, type, fn) { target.addEventListener(type, fn); heard.push([target, type, fn]); }
  var DPR = Math.min(window.devicePixelRatio || 1, 2);
  renderer.setPixelRatio(DPR);
  renderer.setClearColor(0x000000, 1);

  var FOV = 40, scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera(FOV, 1, 0.1, 100);
  var world = new THREE.Group(); scene.add(world);
  var reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  var _s = 20261119;
  function rnd() { _s = (_s * 1664525 + 1013904223) >>> 0; return _s / 4294967296; }
  function rr(a, b) { return a + (b - a) * rnd(); }

  // ---- 1. Floating Leaf: the field. Each stroke is a short run of particles
  //         chasing each other around a loop, like a pen that never lifts. ----
  var STROKES = 820, PER = 38, N = STROKES * PER;
  var cCenter = new Float32Array(N * 3), cU = new Float32Array(N * 3), cV = new Float32Array(N * 3);
  var cP = new Float32Array(N * 4), cQ = new Float32Array(N * 4), cJ = new Float32Array(N * 3);
  var tA = new THREE.Vector3(), tB = new THREE.Vector3(), tC = new THREE.Vector3();
  for (var s = 0; s < STROKES; s++) {
    var th = rr(0, Math.PI * 2), z = rr(-1, 1), q = Math.sqrt(1 - z * z);
    var d = 1.2 + Math.pow(rnd(), 0.8) * 0.88;
    var cx = Math.cos(th) * q * d * 1.1, cy = Math.sin(th) * q * d * 0.97, cz = z * d * 0.55;
    tA.set(rr(-0.55, 0.55), rr(-0.55, 0.55), 1).normalize();
    tB.set(rr(-1, 1), rr(-1, 1), rr(-1, 1)).cross(tA).normalize();
    tC.crossVectors(tA, tB).normalize();
    var squash = rr(0.55, 1.0), rad = rr(0.2, 0.72), phase = rr(0, Math.PI * 2);
    var speed = rr(0.22, 0.62) * (rnd() < 0.5 ? -1 : 1), arc = rr(1.3, 3.0) * (speed < 0 ? -1 : 1);
    var seed = rnd(), tone = rnd();
    for (var k = 0; k < PER; k++) {
      var i = s * PER + k;
      cCenter[i * 3] = cx; cCenter[i * 3 + 1] = cy; cCenter[i * 3 + 2] = cz;
      cU[i * 3] = tB.x; cU[i * 3 + 1] = tB.y; cU[i * 3 + 2] = tB.z;
      cV[i * 3] = tC.x * squash; cV[i * 3 + 1] = tC.y * squash; cV[i * 3 + 2] = tC.z * squash;
      cP[i * 4] = rad; cP[i * 4 + 1] = phase; cP[i * 4 + 2] = speed; cP[i * 4 + 3] = seed;
      cQ[i * 4] = k / (PER - 1); cQ[i * 4 + 1] = arc; cQ[i * 4 + 2] = tone; cQ[i * 4 + 3] = rnd();
      cJ[i * 3] = rr(-1, 1); cJ[i * 3 + 1] = rr(-1, 1); cJ[i * 3 + 2] = rr(-1, 1);
    }
  }
  var cloudGeo = new THREE.BufferGeometry();
  cloudGeo.setAttribute('position', new THREE.BufferAttribute(cCenter, 3));
  cloudGeo.setAttribute('aU', new THREE.BufferAttribute(cU, 3));
  cloudGeo.setAttribute('aV', new THREE.BufferAttribute(cV, 3));
  cloudGeo.setAttribute('aP', new THREE.BufferAttribute(cP, 4));
  cloudGeo.setAttribute('aQ', new THREE.BufferAttribute(cQ, 4));
  cloudGeo.setAttribute('aJ', new THREE.BufferAttribute(cJ, 3));

  var holes = [new THREE.Vector4(), new THREE.Vector4(), new THREE.Vector4(), new THREE.Vector4()];
  var cloudMat = new THREE.ShaderMaterial({
    transparent: true, depthTest: false, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: {
      uTime: { value: 0 }, uIntro: { value: 0 }, uPx: { value: 1 }, uMin: { value: 2 }, uEnergy: { value: 0 },
      uSize: { value: 0.032 }, uAlpha: { value: 0.5 }, uLoop: { value: 1 }, uArc: { value: 1 },
      uScatter: { value: 0 }, uOrbit: { value: 0 }, uDensity: { value: 1.05 }, uTwo: { value: 0 }, uBig: { value: 0 }, uGrid: { value: 0 }, uSquare: { value: 0 }, uRainbow: { value: 0 }, uSpectrum: { value: 0 }, uSat: { value: 0.4 },
      uColor: { value: new THREE.Color() }, uColor2: { value: new THREE.Color() }, uHoles: { value: holes }
    },
    vertexShader: [
      'attribute vec3 aU; attribute vec3 aV; attribute vec4 aP; attribute vec4 aQ; attribute vec3 aJ;',
      'uniform float uTime, uIntro, uPx, uMin, uEnergy, uSize, uAlpha, uLoop, uArc, uScatter, uOrbit, uDensity, uTwo, uBig, uGrid;',
      'uniform vec3 uColor, uColor2; uniform vec4 uHoles[4];',
      'uniform float uRainbow, uSpectrum, uSat;',
      'vec3 pastel(float h) { vec3 c = clamp(abs(fract(h + vec3(0.0, 0.6667, 0.3333)) * 6.0 - 3.0) - 1.0, 0.0, 1.0); return mix(vec3(1.0, 0.95, 0.85), c, uSat); }',
      'varying float vA; varying vec3 vC; varying float vBig;',
      'void main() {',
      '  float seed = aP.w, kf = aQ.x;',
      '  float lag = kf * aQ.y * uArc;',
      '  float t = uTime * aP.z + aP.y - lag;',
      '  vec3 c = position;',
      '  float r = length(c.xy);',
      '  float rq = (floor(r / 0.15 + 0.5)) * 0.15;',
      '  c.xy *= mix(1.0, rq / max(r, 0.001), uOrbit);',
      '  c.z *= mix(1.0, 0.12, uOrbit);',
      '  float ang = uTime * 0.022 * (0.4 + seed) * (1.0 + 2.5 * uEnergy);',
      '  ang += uOrbit * (uTime * abs(aP.z) * 0.3 - kf * abs(aQ.y) * 0.45 * uArc);',
      '  float cs = cos(ang), sn = sin(ang);',
      '  c.xy = mat2(cs, -sn, sn, cs) * c.xy;',
      '  c *= 1.0 + (0.035 + 0.06 * uEnergy) * sin(uTime * 0.35 + seed * 6.2832) * (1.0 - 0.7 * uOrbit);',
      '  vec3 p = c + aP.x * uLoop * (1.0 + 0.3 * uEnergy) * (cos(t) * aU + sin(t) * aV);',
      '  p += aJ * uScatter * (1.0 + 0.25 * sin(uTime * 0.4 + aQ.w * 6.2832));',
      '  if (uGrid > 0.001) p.xy = floor(p.xy / (uGrid * 1.6) + 0.5) * uGrid * 1.6;',
      '  vec4 mv = modelViewMatrix * vec4(p, 1.0);',
      '  vec3 dir = normalize(mv.xyz);',
      '  float a = 1.0;',
      '  for (int i = 0; i < 4; i++) {',
      '    float dd = length(cross(dir, uHoles[i].xyz));',
      '    a *= smoothstep(uHoles[i].w * 0.99, uHoles[i].w * 1.07 + 0.01, dd);',
      '  }',
      '  a *= 1.0 - smoothstep(uDensity - 0.03, uDensity + 0.03, seed);',
      '  float start = clamp(seed / max(uDensity, 0.05), 0.0, 1.0) * 0.78;',     // each stroke draws itself in
      '  float grow = clamp((uIntro - start) / 0.22, 0.0, 1.0);',
      '  a *= smoothstep(kf - 0.08, kf, grow * 1.08);',
      '  a *= smoothstep(0.0, 0.1, 1.0 - kf) * smoothstep(0.0, 0.06, kf + 0.02) * (1.0 - 0.4 * kf);',
      '  float big = step(1.0 - 0.13 * uBig, aQ.w) * step(0.001, uBig);',
      '  vBig = big;',
      '  vA = a * uAlpha * mix(1.0, 0.15, big);',
      '  vC = mix(uColor, uColor2, step(0.5, aQ.z) * uTwo);',
      '  vC = mix(vC, pastel(mix(fract(aQ.w * 7.13 + aQ.z), atan(p.y, p.x) / 6.2832 + 0.08 * aQ.w, uSpectrum)), uRainbow);',
      '  gl_Position = projectionMatrix * mv;',
      '  gl_PointSize = max(uMin, uSize * mix(1.0, 13.0, big) * uPx / -mv.z);',
      '}'
    ].join('\n'),
    fragmentShader: [
      'uniform float uSquare; varying float vA; varying vec3 vC; varying float vBig;',
      'void main() {',
      '  float d = length(gl_PointCoord - 0.5);',
      '  float soft = max(0.0, 1.0 - 2.0 * d);',
      '  float a = mix(uSquare > 0.5 ? 1.0 : smoothstep(0.5, 0.28, d), soft * soft, vBig) * vA;',
      '  if (a < 0.004) discard;',
      '  gl_FragColor = vec4(vC, a);',
      '}'
    ].join('\n')
  });
  var cloud = new THREE.Points(cloudGeo, cloudMat);
  cloud.frustumCulled = false; cloud.renderOrder = 1; world.add(cloud);

  // ---- 2. Pen layers: everything drawn is a line of small particles ----
  var BOIL = 1, TREMOR = 0, stageNow = 0, stageClock = [0, 0, 0, 0, 0];

  // =====================================================================
  // 3. The dream inside the sphere: a small world made of particles.
  //    Land first (mountains, a river, trees), then the living, then the
  //    same light in every thing. Every creature is built once; the chosen
  //    cast decides which ones are showing.
  // =====================================================================
  var LP = [], LI = [], LJ = [], LO = [];   // position; (order, kind, seed, size); (alpha, stage, who); origin
  var LAND = 0, WATER = 1, LIVING = 2, TREE = 3, MOTE = 4;
  var W_BASE = 0, W_CONIFER = 1, W_ACACIA = 2, W_WALKER = 3, W_BIRDS = 4, W_STAG = 5, W_DOE = 6, W_HORSE = 7, W_HORSE2 = 8,
      W_ELEPHANT = 9, W_CALF = 10, W_GIRAFFE = 11, W_BEAR = 12, W_WOLF = 13, W_FOX = 14, W_HERD = 15, W_WHALE = 16, W_BISON = 17, W_BISON2 = 18, W_COUNT = 20;
  var show = []; for (var wi = 0; wi < W_COUNT; wi++) show.push(wi === 0 ? 1 : 0);
  var FIGP = { scale: 1, hollow: 0, jitter: 0, beads: 0, t: 0 };
  // The layout decides how the same world is laid out: seen through the sphere like a lens,
  // or wrapped around it so the sphere itself is the ground.
  var LAY = { wrap: 0, R0: 1, sign: 1, relief: 0.5, stack: 0, wheel: 0, hole: 1, zm: 1, spin: 0 }, KTH = Math.PI / 0.78, KPH = 1.1, bodyCount = 0;
  function slopeBase(z) { return -0.62 + (0.4 - z) * 0.3; }
  // ed (optional): this one body has stepped off the land and is walking the inside edge of the sphere
  function makeMap(O, thOff, ed) {
    var e = ed && LAY.wrap < 0.5 ? ed.amt : 0;
    if (LAY.wrap < 0.001 && LAY.stack < 0.001 && e < 0.001) return null;
    var w = LAY.wrap, R0 = LAY.R0, sg = LAY.sign, th = thOff + O[0] / LAY.R0 + LAY.spin, ph = O[2] * KPH, h0;
    if (e > 0.001) { w = e; R0 = 0.965; sg = -1; th = ed.th; ph = 0; h0 = 0; }
    else { var xl = (th - LAY.spin) / KTH; xl -= 1.56 * Math.round(xl / 1.56); h0 = (ground(xl, O[2]) - slopeBase(O[2])) * LAY.relief; }
    var st = Math.sin(th), ct = Math.cos(th), sp = Math.sin(ph), cp = Math.cos(ph);
    return { O: O, N: [st * cp, ct * cp, sp], T: [ct, -st, 0], B: [-st * sp, -ct * sp, cp], w: w, R0: R0, sg: sg,
      h0: h0, sy: (0.4 - O[2]) * LAY.stack - LAY.stack * 0.3 };
  }
  function applyMap(m, arr, o) {
    var fx = arr[o], fy = arr[o + 1], fz = arr[o + 2], dx = fx - m.O[0], dy = fy - m.O[1], dz = fz - m.O[2], w = m.w;
    if (dy > 0.45) dy = 0.45 + (dy - 0.45) * 0.3;                    // things in the sky stay close to the ground
    var r = m.R0 + m.sg * (m.h0 + dy);
    fy += m.sy;
    arr[o]     = fx + (m.N[0] * r + m.T[0] * dx + m.B[0] * dz - fx) * w;
    arr[o + 1] = fy + (m.N[1] * r + m.T[1] * dx + m.B[1] * dz - fy) * w;
    arr[o + 2] = fz + (m.N[2] * r + m.T[2] * dx + m.B[2] * dz - fz) * w;
  }

  function addPt(x, y, z, ord, kind, alpha, size, stage, who, org) { LP.push(x, y, z); LI.push(ord, kind, rnd(), size); LJ.push(alpha, stage, who || 0); if (org) LO.push(org[0], org[1], org[2], 1); else LO.push(0, 0, 0, 0); return LP.length / 3 - 1; }
  function inside(x, y, z, lim) { return x * x + y * y + z * z < (lim || 0.92); }
  function sm(a, b, x) { x = Math.max(0, Math.min(1, (x - a) / (b - a))); return x * x * (3 - 2 * x); }
  function riverX(z) { return 0.08 + 0.16 * Math.sin(z * 4.5 + 0.6) - z * 0.15; }
  function ground(x, z) {
    var m = sm(-0.08, -0.42, z);                                   // the far side rises into mountains
    var y = -0.62 + (0.4 - z) * 0.3 + 0.03 * Math.sin(x * 5 + z * 3) + 0.018 * Math.sin(x * 11 - z * 7 + 1);
    y += m * (0.4 * Math.pow(0.5 + 0.5 * Math.sin(x * 4.6 + 1.9), 3) + 0.2 * Math.pow(0.5 + 0.5 * Math.sin(x * 10.3 + z * 5 + 0.4), 3) + 0.08 * Math.abs(Math.sin(x * 23 + 1)) + 0.04);
    var dx = x - riverX(z);
    return y - 0.028 * Math.exp(-dx * dx / 0.006) * (1 - m);       // the river has cut a shallow valley
  }

  // ---- land: contour lines, front to back ----
  (function () {
    var ROWS = 36;
    for (var r = 0; r <= ROWS; r++) {
      var f = r / ROWS, z = 0.4 - f * 0.86, m = sm(-0.08, -0.42, z);
      for (var x = -0.98; x <= 0.98; x += 0.0068) {
        var xx = x + rr(-0.002, 0.002), y = ground(xx, z) + rr(-0.0015, 0.0015);
        if (!inside(xx, y, z)) continue;
        addPt(xx, y, z, f * 0.8 + rnd() * 0.2, LAND, 0.5 - 0.3 * f + 0.14 * m, 1, 2, W_BASE);
      }
    }
  })();

  // ---- trees: each spot can grow a conifer or an acacia, depending on the cast ----
  [[0.34, -0.2, 0.2], [0.46, -0.24, 0.24], [0.24, -0.26, 0.17], [0.62, -0.16, 0.19], [-0.64, -0.04, 0.22], [-0.74, 0.08, 0.18], [-0.58, -0.16, 0.2], [0.62, 0.24, 0.2], [0.72, 0.12, 0.16]].forEach(function (tr) {
    var x0 = tr[0], z0 = tr[1], th = tr[2], y0 = ground(x0, z0), ord = rnd() * 0.6, i, k, px, py, pz, a, rad, org = [x0, y0, z0];
    for (i = 0; i < 14; i++) { py = y0 + th * 0.2 * (i / 13); if (inside(x0, py, z0)) addPt(x0, py, z0, ord + 0.3, TREE, 0.6, 1, 2, W_CONIFER, org); }
    for (k = 0; k < 260; k++) {
      var u = Math.pow(rnd(), 0.8), saw = 1 - ((u * 5) % 1) * 0.45;
      rad = th * 0.27 * (1 - u) * saw * Math.sqrt(rnd()); a = rr(0, Math.PI * 2);
      px = x0 + Math.cos(a) * rad; py = y0 + th * (0.18 + 0.82 * u); pz = z0 + Math.sin(a) * rad;
      if (inside(px, py, pz)) addPt(px, py, pz, ord + 0.4 * rnd(), TREE, 0.55, 1, 2, W_CONIFER, org);
    }
    var lean = rr(-0.03, 0.03), h2 = th * 1.05;
    for (i = 0; i < 22; i++) { var f = i / 21; px = x0 + lean * f * f; py = y0 + h2 * 0.66 * f; if (inside(px, py, z0)) addPt(px, py, z0, ord + 0.3, TREE, 0.6, 1, 2, W_ACACIA, org); }
    for (k = 0; k < 300; k++) {
      var q = Math.sqrt(rnd()); rad = h2 * 0.55 * q; a = rr(0, Math.PI * 2);
      px = x0 + lean + Math.cos(a) * rad; py = y0 + h2 * (0.66 + 0.13 * rnd() * (1 - q * q)); pz = z0 + Math.sin(a) * rad * 0.7;
      if (inside(px, py, pz)) addPt(px, py, pz, ord + 0.4 * rnd(), TREE, 0.55, 1, 2, W_ACACIA, org);
    }
  });

  // ---- motes: the same dust as outside, here inside too (stage 4) ----
  (function () {
    for (var i = 0; i < 520; i++) {
      var x = rr(-1, 1), y = rr(-1, 1), z = rr(-1, 1);
      if (!inside(x, y, z, 0.8) || y < ground(x, z) + 0.02) continue;
      addPt(x, y, z, rnd(), MOTE, 0.55, 1.1, 4, W_BASE);
    }
  })();

  // ---- river: light running down from the mountains ----
  // Where it rises and how long it is, in the land's depth. A light that reaches the mouth begins again at the top:
  // "fade" is how much of the river's length it takes to go out at the mouth, and to come up at the top.
  var RIVER = { top: -0.28, long: 0.68, fade: 0.035 };
  var river = [];
  (function () { for (var i = 0; i < 1500; i++) river.push({ i: addPt(0, 0, 0, rnd(), WATER, 0.75, 1, 2, W_BASE), r: rnd(), w: rnd() - 0.5, sp: rr(0.7, 1.3), j: rr(0, 6.28) }); })();

  // ---- bodies: limbs filled with particles, moved by their joints ----
  function Body(who) { this.pts = []; this.who = who; this.O = [0, 0, 0]; this.thOff = (bodyCount++) * 2.399; }
  Body.prototype.seg = function (a, b, n, r0, r1, sf, su, ss) {
    for (var i = 0; i < n; i++) {
      var ox, oy, oz, m;
      do { ox = rr(-1, 1); oy = rr(-1, 1); oz = rr(-1, 1); m = Math.sqrt(ox * ox + oy * oy + oz * oz); } while (m > 1 || m < 0.01);
      var t = rnd();
      this.pts.push({ a: a, b: b, t: t, r: r0 + (r1 - r0) * t, dx: ox / m, dy: oy / m, dz: oz / m, m: m, sf: sf || 1, su: su || 1, ss: ss || 1,
        i: addPt(0, 0, 0, rnd(), LIVING, 0.85, 1, 3, this.who) });
    }
  };
  // The figure style reshapes every body: filled or hollow, thin as a line, ribbed, or shimmering.
  Body.prototype.place = function (J, F, S, arr) {
    var sc = FIGP.scale, ho = FIGP.hollow, ji = FIGP.jitter, be = FIGP.beads, tt = FIGP.t;
    for (var k = 0; k < this.pts.length; k++) {
      var p = this.pts[k], A = J[p.a], B = J[p.b], o = p.i * 3, t = p.t;
      if (be > 0.01) t += (Math.round(t * 5) / 5 - t) * be;
      var m = (p.m + (1 - p.m) * ho) * p.r * sc, f = p.dx * m * p.sf, u = p.dy * m * p.su, s = p.dz * m * p.ss;
      if (ji > 0.01) { var q = tt * 3 + p.i, j = ji * p.r * 0.9; f += j * Math.sin(q * 1.3); u += j * Math.sin(q * 1.7 + 2); s += j * Math.cos(q * 1.1); }
      arr[o]     = A[0] + (B[0] - A[0]) * t + F[0] * f + S[0] * s;
      arr[o + 1] = A[1] + (B[1] - A[1]) * t + u;
      arr[o + 2] = A[2] + (B[2] - A[2]) * t + F[2] * f + S[2] * s;
    }
    var map = makeMap(this.O, this.thOff, this.edge);
    if (map) for (k = 0; k < this.pts.length; k++) applyMap(map, arr, this.pts[k].i * 3);
  };
  function off(o, F, f, u, S, s) { return [o[0] + F[0] * f + (S ? S[0] * (s || 0) : 0), o[1] + u, o[2] + F[2] * f + (S ? S[2] * (s || 0) : 0)]; }
  function swing(o, F, ang, len) { return [o[0] + F[0] * Math.sin(ang) * len, o[1] - Math.cos(ang) * len, o[2] + F[2] * Math.sin(ang) * len]; }
  function reach(o, F, ang, len) { return [o[0] + F[0] * Math.cos(ang) * len, o[1] + Math.sin(ang) * len, o[2] + F[2] * Math.cos(ang) * len]; }
  function lerp3(a, b, t) { return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]; }
  function frameOn(p, ang) {                          // a point on an oval path, and which way it faces
    var x = p.cx + p.rx * Math.cos(ang), z = p.cz + p.rz * Math.sin(ang);
    var fx = -p.rx * Math.sin(ang) * p.dir, fz = p.rz * Math.cos(ang) * p.dir, l = Math.sqrt(fx * fx + fz * fz) || 1;
    fx /= l; fz /= l;
    return { O: [x, ground(x, z), z], F: [fx, 0, fz], S: [fz, 0, -fx] };
  }
  function frameAt(x, z, fx, fz) { var l = Math.sqrt(fx * fx + fz * fz); fx /= l; fz /= l; return { O: [x, ground(x, z), z], F: [fx, 0, fz], S: [fz, 0, -fx] }; }
  function pathSpeed(p, ang) { return p.w * Math.sqrt(Math.pow(p.rx * Math.sin(ang), 2) + Math.pow(p.rz * Math.cos(ang), 2)); }

  // ---- the walker ----
  var H = 0.26, walker = new Body(W_WALKER), walkPath = { cx: -0.3, cz: 0.22, rx: 0.22, rz: 0.1, w: 0.12, dir: 1 }, walk = { ang: 2.4, phi: 0 };
  walker.seg('hip', 'neck', 280, 0.056 * H, 0.068 * H, 0.85, 1, 1.6);
  walker.seg('headA', 'headB', 120, 0.062 * H, 0.062 * H);
  [1, -1].forEach(function (s) {
    var n = s > 0 ? 'L' : 'R';
    walker.seg('hip' + n, 'knee' + n, 85, 0.04 * H, 0.031 * H);
    walker.seg('knee' + n, 'ank' + n, 72, 0.029 * H, 0.021 * H);
    walker.seg('ank' + n, 'toe' + n, 22, 0.018 * H, 0.014 * H);
    walker.seg('sh' + n, 'el' + n, 50, 0.027 * H, 0.023 * H);
    walker.seg('el' + n, 'wr' + n, 46, 0.022 * H, 0.017 * H);
  });
  var edge = walker.edge = { amt: 0, th: 0, mode: 0, timer: 6, turned: 0, fr: null }, EDGE_SPEED = 0.12;
  function moveWalker(dt, arr) {
    var allowed = LAY.wrap < 0.5 && LAY.wheel < 0.1, fr;
    if (!allowed && edge.mode) { edge.mode = 0; edge.timer = 0; }
    if (edge.mode === 0) {
      edge.amt = Math.max(0, edge.amt - dt / 2);
      walk.ang += walkPath.w * dt;
      fr = frameOn(walkPath, walk.ang);
      walk.phi += (pathSpeed(walkPath, walk.ang) * dt / (0.8 * H)) * Math.PI * 2;
      if (stageNow >= 3) edge.timer += dt;
      if (allowed && edge.timer > 14 && Math.cos(walk.ang) < -0.985) {        // at the far left of the path: step off
        edge.mode = 1; edge.turned = 0; edge.th = Math.atan2(fr.O[0], fr.O[1] + 0.13) + Math.PI * 2;
        edge.fr = { O: fr.O, F: [1, 0, 0], S: [0, 0, -1] };
      }
    } else {
      fr = edge.fr;
      var dth = (EDGE_SPEED / 0.965) * dt;
      edge.th += dth; edge.turned += dth;
      walk.phi += (EDGE_SPEED * dt / (0.8 * H)) * Math.PI * 2;
      if (edge.mode === 1) { edge.amt = Math.min(1, edge.amt + dt / 3); if (edge.turned >= Math.PI * 2 - 0.36) edge.mode = 2; }
      else { edge.amt -= dt / 3; if (edge.amt <= 0) { edge.amt = 0; edge.mode = 0; edge.timer = 0; } }
    }
    var O = fr.O, F = fr.F, S = fr.S;
    var phi = walk.phi, J = {};
    walker.O = O;
    J.hip = off(O, F, 0, 0.5 * H + 0.012 * H * Math.cos(2 * phi));
    J.neck = off(J.hip, F, 0.02 * H, 0.33 * H);
    J.headA = off(J.neck, F, 0.012 * H, 0.085 * H);
    J.headB = off(J.headA, F, 0.004 * H, 0.012 * H);
    [1, -1].forEach(function (s) {
      var n = s > 0 ? 'L' : 'R', pl = phi + (s > 0 ? 0 : Math.PI);
      var a = 0.5 * Math.sin(pl), b = 0.1 + 0.7 * Math.max(0, Math.cos(pl));
      J['hip' + n] = off(J.hip, F, 0, 0, S, s * 0.045 * H);
      J['knee' + n] = swing(J['hip' + n], F, a, 0.25 * H);
      J['ank' + n] = swing(J['knee' + n], F, a - b, 0.25 * H);
      J['toe' + n] = off(J['ank' + n], F, 0.07 * H, -0.004 * H);
      var aa = -0.45 * Math.sin(pl);
      J['sh' + n] = off(J.neck, F, 0, -0.03 * H, S, s * 0.105 * H);
      J['el' + n] = swing(J['sh' + n], F, aa, 0.17 * H);
      J['wr' + n] = swing(J['el' + n], F, aa + 0.35, 0.16 * H);
    });
    walker.place(J, F, S, arr);
  }

  // ---- four-legged animals: one skeleton, many proportions ----
  var LENS = ['hb', 'sh', 'rise', 'br', 'neckLen', 'neckR0', 'neckR1', 'headLen', 'headR0', 'headR1', 'legR0', 'legR1', 'tailLen', 'tailR', 'earLen', 'earSp', 'trunk', 'sc'];
  function species(base, s, extra) {
    var o = {}, k;
    for (k in base) o[k] = base[k];
    LENS.forEach(function (n) { if (o[n] != null) o[n] *= s; });
    if (extra) for (k in extra) o[k] = extra[k];
    return o;
  }
  var DEER     = { hb: 0.085, sh: 0.135, rise: 0.01, br: 0.044, neckLen: 0.09, neckAng: 0.95, neckR0: 0.026, neckR1: 0.017, headLen: 0.06, headR0: 0.018, headR1: 0.01, drop: 0.95, legR0: 0.013, legR1: 0.007, tailLen: 0.05, tailAng: -0.4, tailR: 0.008, tailN: 14, earLen: 0.03, earSp: 0.026, sc: 1, graze: 1.7 };
  var HORSE    = { hb: 0.11, sh: 0.17, rise: 0.008, br: 0.052, neckLen: 0.11, neckAng: 0.8, neckR0: 0.036, neckR1: 0.024, headLen: 0.078, headR0: 0.025, headR1: 0.014, drop: 1.1, legR0: 0.016, legR1: 0.009, tailLen: 0.12, tailAng: -1.15, tailR: 0.014, tailN: 70, earLen: 0.022, earSp: 0.014, sc: 1, graze: 1.75, mane: 1 };
  var WOLF     = { hb: 0.08, sh: 0.1, rise: 0.004, br: 0.034, neckLen: 0.05, neckAng: 0.35, neckR0: 0.03, neckR1: 0.022, headLen: 0.055, headR0: 0.022, headR1: 0.008, drop: 0.35, legR0: 0.011, legR1: 0.007, tailLen: 0.09, tailAng: -0.5, tailR: 0.016, tailN: 55, earLen: 0.022, earSp: 0.016, sc: 1, graze: 0.5 };
  var FOX      = species(WOLF, 0.72, { tailR: 0.02, tailN: 80, tailLen: 0.085, tailAng: -0.25 });
  var BEAR     = { hb: 0.1, sh: 0.125, rise: 0.0, br: 0.07, neckLen: 0.05, neckAng: 0.1, neckR0: 0.052, neckR1: 0.042, headLen: 0.06, headR0: 0.04, headR1: 0.018, drop: 0.3, legR0: 0.028, legR1: 0.02, tailLen: 0.015, tailAng: -0.6, tailR: 0.012, tailN: 8, earLen: 0.016, earSp: 0.03, sc: 1, graze: 0.7, hump: 1 };
  var ELEPHANT = { hb: 0.13, sh: 0.2, rise: 0.0, br: 0.098, neckLen: 0.05, neckAng: 0.25, neckR0: 0.072, neckR1: 0.062, headLen: 0.07, headR0: 0.066, headR1: 0.034, drop: 0.9, legR0: 0.036, legR1: 0.03, tailLen: 0.09, tailAng: -1.4, tailR: 0.006, tailN: 16, sc: 1, graze: 0, trunk: 0.17, bigEars: 1 };
  var GIRAFFE  = { hb: 0.08, sh: 0.2, rise: 0.05, br: 0.05, neckLen: 0.24, neckAng: 1.15, neckR0: 0.032, neckR1: 0.018, headLen: 0.06, headR0: 0.02, headR1: 0.011, drop: 1.2, legR0: 0.013, legR1: 0.008, tailLen: 0.08, tailAng: -1.3, tailR: 0.005, tailN: 14, earLen: 0.018, earSp: 0.02, sc: 1, graze: 0.12 };
  var BISON    = { hb: 0.11, sh: 0.135, rise: 0.012, br: 0.066, neckLen: 0.045, neckAng: -0.15, neckR0: 0.056, neckR1: 0.046, headLen: 0.065, headR0: 0.046, headR1: 0.02, drop: 0.75, legR0: 0.018, legR1: 0.011, tailLen: 0.06, tailAng: -1.3, tailR: 0.006, tailN: 12, earLen: 0.012, earSp: 0.04, sc: 1, graze: 0.5, hump: 1.4 };

  function makeQuad(sp, who) {
    var d = new Body(who); d.sp = sp;
    d.seg('rump', 'chest', Math.round(240 + sp.br * 2200), sp.br, sp.br * 1.04, 1, 1, 0.85);
    if (sp.hump) d.seg('humpA', 'humpB', 130, sp.br * 0.72 * sp.hump, sp.br * 0.5, 1, 1, 0.8);
    d.seg('neckB', 'headB', Math.round(50 + sp.neckLen * 600), sp.neckR0, sp.neckR1);
    if (sp.mane) d.seg('maneA', 'maneB', 60, 0.008 * sp.sc, 0.01 * sp.sc, 1, 1, 0.5);
    d.seg('headB', 'snout', 76, sp.headR0, sp.headR1);
    d.seg('rump', 'tail', sp.tailN, sp.tailR, sp.tailR * 0.6);
    if (sp.trunk) { d.seg('snout', 'tr1', 46, sp.headR1, sp.headR1 * 0.72); d.seg('tr1', 'tr2', 38, sp.headR1 * 0.72, sp.headR1 * 0.45); }
    [1, -1].forEach(function (s) {
      var n = s > 0 ? 'L' : 'R';
      if (sp.earLen) d.seg('headB', 'ear' + n, 12, 0.006 * sp.sc, 0.003 * sp.sc);
      if (sp.bigEars) d.seg('headB', 'bigEar' + n, 120, sp.br * 0.5, sp.br * 0.42, 0.22, 1, 1);
      ['F', 'H'].forEach(function (e) {
        d.seg('top' + e + n, 'knee' + e + n, 44, sp.legR0, sp.legR0 * 0.72);
        d.seg('knee' + e + n, 'foot' + e + n, 40, sp.legR1 * 1.15, sp.legR1);
      });
      if (sp.antlers) {
        d.seg('aBase', 'aTip' + n, 30, 0.004, 0.003);
        d.seg('aMid' + n, 'aT1' + n, 13, 0.003, 0.003);
        d.seg('aQ' + n, 'aT2' + n, 11, 0.003, 0.003);
        d.seg('aBase', 'aBrow' + n, 9, 0.003, 0.003);
      }
    });
    return d;
  }
  function moveQuad(d, fr, phi, amp, graze, t, arr) {
    var sp = d.sp, O = fr.O, F = fr.F, S = fr.S, nF = [-F[0], 0, -F[2]], sh = sp.sh, hb = sp.hb, br = sp.br, k = sp.sc, J = {};
    d.O = O;
    var theta = sp.neckAng - graze * sp.graze + (amp ? 0.05 * Math.sin(phi * 2) : 0);
    J.rump = off(O, F, -hb, sh);
    J.chest = off(O, F, hb, sh + sp.rise);
    J.tail = reach(J.rump, nF, sp.tailAng + 0.12 * Math.sin(t * 1.4 + hb * 50), sp.tailLen);
    J.neckB = off(J.chest, F, br * 0.3, br * 0.35);
    J.headB = reach(J.neckB, F, theta, sp.neckLen);
    J.snout = reach(J.headB, F, theta - sp.drop, sp.headLen);
    if (sp.hump) { J.humpA = off(J.chest, F, -hb * 0.1, br * 0.75); J.humpB = off(J.chest, F, -hb * 1.1, br * 0.3); }
    if (sp.mane) { J.maneA = off(J.headB, F, -0.012 * k, 0.012 * k); J.maneB = off(J.neckB, F, -0.03 * k, 0.03 * k); }
    if (sp.trunk) { var sw = 0.25 * Math.sin(t * 0.8); J.tr1 = reach(J.snout, F, -1.35 + sw, sp.trunk * 0.55); J.tr2 = reach(J.tr1, F, -1.0 + sw * 1.8, sp.trunk * 0.45); }
    J.aBase = off(J.headB, F, 0, 0.01 * k);
    [1, -1].forEach(function (s) {
      var n = s > 0 ? 'L' : 'R';
      if (sp.earLen) J['ear' + n] = off(J.headB, F, -0.45 * sp.earLen, sp.earLen, S, s * sp.earSp);
      if (sp.bigEars) J['bigEar' + n] = off(J.headB, F, -br * 0.55, -br * 0.3, S, s * br * (0.95 + 0.15 * Math.sin(t * 1.1)));
      if (sp.antlers) {
        J['aTip' + n] = off(J.headB, F, -0.04 * k, 0.095 * k, S, s * 0.048 * k);
        J['aMid' + n] = lerp3(J.aBase, J['aTip' + n], 0.5);
        J['aT1' + n] = off(J['aMid' + n], F, 0.03 * k, 0.04 * k);
        J['aQ' + n] = lerp3(J.aBase, J['aTip' + n], 0.8);
        J['aT2' + n] = off(J['aQ' + n], F, 0.018 * k, 0.03 * k);
        J['aBrow' + n] = off(J.aBase, F, 0.04 * k, 0.02 * k, S, s * 0.012 * k);
      }
      [1, -1].forEach(function (f) {
        var e = f > 0 ? 'F' : 'H', ph = phi + (f * s > 0 ? 0 : Math.PI);
        var a = amp * 0.35 * Math.sin(ph), b = amp * 0.5 * Math.max(0, Math.cos(ph));
        var topY = sh + (f > 0 ? sp.rise : 0) - br * 0.35;
        var top = off(O, F, f > 0 ? hb * 0.82 : -hb * 0.88, topY, S, s * br * 0.55);
        J['top' + e + n] = top;
        if (f > 0) { J['knee' + e + n] = swing(top, F, a, topY * 0.49); J['foot' + e + n] = swing(J['knee' + e + n], F, a - b, topY * 0.52); }
        else { J['knee' + e + n] = swing(top, F, a + 0.3, topY * 0.5); J['foot' + e + n] = swing(J['knee' + e + n], F, a - 0.3 - b, topY * 0.54); }
      });
    });
    d.place(J, F, S, arr);
  }

  // ---- the animals, and where each one lives ----
  var SPOT_R = frameAt(0.5, -0.04, -1, 0.25), SPOT_M = frameAt(0.24, -0.1, -1, 0.5), SPOT_L = frameAt(-0.52, -0.02, 1, 0.3);
  var PATH_L = { cx: -0.28, cz: -0.1, rx: 0.17, rz: 0.05, w: 0.07, dir: -1 }, PATH_BIG = { cx: 0.02, cz: 0.04, rx: 0.5, rz: 0.12, w: 0.035, dir: 1 };
  var animals = [];
  function stand(sp, who, fr, grazeRate) { animals.push({ body: makeQuad(sp, who), who: who, fr: fr, rate: grazeRate, ph: rr(0, 6) }); }
  function roam(sp, who, path, ang, follow) { animals.push({ body: makeQuad(sp, who), who: who, path: path, ang: ang, phi: rr(0, 6), follow: follow }); return animals[animals.length - 1].body; }
  stand(species(DEER, 1.15, { antlers: 1 }), W_STAG, SPOT_R, 0.22);
  roam(species(DEER, 0.98), W_DOE, PATH_L, 0.6);
  stand(species(HORSE, 1.0), W_HORSE, SPOT_R, 0.18);
  roam(species(HORSE, 0.92), W_HORSE2, PATH_L, 2.0);
  stand(species(ELEPHANT, 1.0), W_ELEPHANT, SPOT_R, 0);
  roam(species(ELEPHANT, 0.52), W_CALF, PATH_L, 1.0);
  stand(species(GIRAFFE, 1.05), W_GIRAFFE, SPOT_L, 0.3);
  stand(species(BEAR, 1.05), W_BEAR, SPOT_R, 0.3);
  roam(species(WOLF, 1.0), W_WOLF, PATH_L, 0.3);
  roam(FOX, W_FOX, walkPath, 0, 0.75).thOff = walker.thOff;                                // the fox follows the walker
  for (var hi = 0; hi < 6; hi++) roam(species(DEER, 0.8 + 0.06 * (hi % 3), hi === 0 ? { antlers: 1 } : null), W_HERD, PATH_BIG, 3.3 - hi * 0.42).thOff = 1.2;
  stand(species(BISON, 1.0), W_BISON, SPOT_R, 0.25);
  stand(species(BISON, 0.85), W_BISON2, SPOT_M, 0.33);
  roam(species(BISON, 0.6), W_BISON2, PATH_L, 4.0);

  // ---- a whale, swimming through the sky ----
  var whale = new Body(W_WHALE), WR = [0.03, 0.052, 0.05, 0.038, 0.022, 0.009];
  (function () {
    for (var i = 0; i < 5; i++) whale.seg('w' + i, 'w' + (i + 1), Math.round(120 + WR[i] * 3600), WR[i], WR[i + 1], 1, 1, 0.9);
    [1, -1].forEach(function (s) { var n = s > 0 ? 'L' : 'R'; whale.seg('w5', 'fluke' + n, 70, 0.012, 0.006, 1, 0.4, 1); whale.seg('w1', 'fin' + n, 60, 0.012, 0.006, 1, 0.4, 1); });
  })();
  function moveWhale(t, arr) {
    var ang = t * 0.09, J = {}, F0, S0;
    for (var i = 0; i < 6; i++) {
      var a = ang - i * 0.2, x = 0.05 + 0.36 * Math.cos(a), z = 0.16 * Math.sin(a);
      J['w' + i] = [x, 0.36 + 0.04 * Math.sin(a * 2) + 0.004 * i * i * Math.sin(t * 1.3 - i * 0.7), z];
      if (i === 0) { var fx = -0.36 * Math.sin(a), fz = 0.16 * Math.cos(a), l = Math.sqrt(fx * fx + fz * fz); F0 = [fx / l, 0, fz / l]; S0 = [fz / l, 0, -fx / l]; }
    }
    var beat = 0.02 * Math.sin(t * 1.3 - 3.5);
    [1, -1].forEach(function (s) {
      var n = s > 0 ? 'L' : 'R';
      J['fluke' + n] = off(J.w5, F0, -0.035, beat, S0, s * 0.06);
      J['fin' + n] = off(J.w1, F0, -0.03, -0.035, S0, s * 0.06);
    });
    whale.O = [J.w0[0], ground(J.w0[0], J.w0[2]), J.w0[2]];
    whale.place(J, F0, S0, arr);
  }

  // ---- birds ----
  var birds = [];
  (function () {
    for (var b = 0; b < 8; b++) {
      var bd = { ph: rr(0, 6.28), sp: rr(0.22, 0.34), rx: rr(0.28, 0.45), rz: rr(0.12, 0.22), cy: rr(0.3, 0.55), cx: rr(-0.1, 0.15), pts: [] };
      for (var i = 0; i < 26; i++) bd.pts.push(addPt(0, 0, 0, rnd() * 0.5, LIVING, 0.9, 1.15, 3, W_BIRDS));
      birds.push(bd);
    }
  })();
  function moveBirds(t, arr) {
    for (var b = 0; b < birds.length; b++) {
      var bd = birds[b], ang = t * bd.sp + bd.ph;
      var x = bd.cx + Math.cos(ang) * bd.rx, y = bd.cy + 0.04 * Math.sin(ang * 2 + bd.ph), z = Math.sin(ang) * bd.rz;
      var fx = -Math.sin(ang) * bd.rx, fz = Math.cos(ang) * bd.rz, l = Math.sqrt(fx * fx + fz * fz) || 1; fx /= l; fz /= l;
      var sx = fz, sz = -fx, flap = 0.15 + 0.6 * Math.sin(t * 6.5 + bd.ph * 3), k = 0, o;
      for (var i = 0; i < 6; i++) { o = bd.pts[k++] * 3; var f = (i / 5 - 0.5) * 0.034; arr[o] = x + fx * f; arr[o + 1] = y; arr[o + 2] = z + fz * f; }
      for (var side = -1; side <= 1; side += 2) for (var j = 1; j <= 10; j++) {
        var q = j / 10, len = q * 0.058, lift = Math.sin(flap) * len * (q > 0.5 ? 0.55 + 0.45 * Math.cos(flap) : 1);
        o = bd.pts[k++] * 3;
        arr[o] = x + sx * side * len * Math.cos(flap * 0.8) - fx * q * q * 0.012;
        arr[o + 1] = y + lift;
        arr[o + 2] = z + sz * side * len * Math.cos(flap * 0.8) - fz * q * q * 0.012;
      }
      var map = makeMap([x, ground(x, z), z], 4.2 + b * 0.12);
      if (map) for (k = 0; k < bd.pts.length; k++) applyMap(map, arr, bd.pts[k] * 3);
    }
  }

  // ---- build ----
  var landPos = new Float32Array(LP), landGeo = new THREE.BufferGeometry();
  landGeo.setAttribute('position', new THREE.BufferAttribute(landPos, 3).setUsage(THREE.DynamicDrawUsage));
  landGeo.setAttribute('aI', new THREE.BufferAttribute(new Float32Array(LI), 4));
  landGeo.setAttribute('aJ', new THREE.BufferAttribute(new Float32Array(LJ), 3));
  landGeo.setAttribute('aO', new THREE.BufferAttribute(new Float32Array(LO), 4));
  var landMat = new THREE.ShaderMaterial({
    transparent: true, depthTest: false, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: {
      uP2: { value: 0 }, uP3: { value: 0 }, uGold: { value: 0 }, uTime: { value: 0 }, uPx: { value: 1 }, uMin: { value: 1.2 * DPR }, uSize: { value: 0.0105 },
      uGrid: { value: 0 }, uSquare: { value: 0 }, uHeight: { value: 0 }, uLandA: { value: 1 }, uSparse: { value: 1 }, uLiveSize: { value: 1 }, uLiveAlpha: { value: 1 },
      uRainbow: { value: 0 }, uSpectrum: { value: 0 }, uSat: { value: 0.4 },
      uShow: { value: show }, uWrap: { value: 0 }, uR0: { value: 1 }, uSign: { value: 1 }, uRelief: { value: 0.5 }, uSpin: { value: 0 }, uStack: { value: 0 },
      uLand: { value: new THREE.Color() }, uLand2: { value: new THREE.Color() }, uLive: { value: new THREE.Color() }, uWater: { value: new THREE.Color() }, uGoldC: { value: new THREE.Color() }
    },
    vertexShader: [
      'attribute vec4 aI; attribute vec3 aJ; attribute vec4 aO;',
      'uniform float uWrap, uR0, uSign, uRelief, uSpin, uStack;',
      'uniform float uP2, uP3, uGold, uTime, uPx, uMin, uSize, uGrid, uHeight, uLandA, uSparse, uLiveSize, uLiveAlpha;',
      'uniform float uShow[' + W_COUNT + ']; uniform vec3 uLand, uLand2, uLive, uWater, uGoldC;',
      'uniform float uRainbow, uSpectrum, uSat;',
      'vec3 pastel(float h) { vec3 c = clamp(abs(fract(h + vec3(0.0, 0.6667, 0.3333)) * 6.0 - 3.0) - 1.0, 0.0, 1.0); return mix(vec3(1.0, 0.95, 0.85), c, uSat); }',
      'varying float vA; varying vec3 vC;',
      'void main() {',
      '  float kind = aI.y, stage = aJ.y;',
      '  float p = stage < 2.5 ? uP2 : (stage < 3.5 ? uP3 : uGold);',
      '  vec3 pos = position;',
      '  if (kind > 3.5) pos += 0.03 * vec3(sin(uTime * 0.3 + aI.z * 40.0), sin(uTime * 0.23 + aI.z * 70.0), sin(uTime * 0.19 + aI.z * 90.0));',
      '  bool living = kind > 1.5 && kind < 2.5;',
      '  if (!living) {',                                             // (the living are laid out on the CPU, so their bodies stay rigid)
      '    vec3 o = aO.w > 0.5 ? aO.xyz : pos; vec3 d = pos - o;',
      '    float th = o.x * ' + KTH.toFixed(5) + ' + uSpin, ph = o.z * ' + KPH.toFixed(3) + ';',
      '    vec3 N = vec3(sin(th) * cos(ph), cos(th) * cos(ph), sin(ph));',
      '    vec3 T = vec3(cos(th), -sin(th), 0.0);',
      '    vec3 B = vec3(-sin(th) * sin(ph), -cos(th) * sin(ph), cos(ph));',
      '    float r = uR0 + uSign * ((o.y - (-0.62 + (0.4 - o.z) * 0.3)) * uRelief + d.y);',
      '    vec3 wp = N * r + T * d.x + B * d.z;',
      '    vec3 fp = pos; fp.y += (0.4 - o.z) * uStack - uStack * 0.3;',
      '    pos = mix(fp, wp, uWrap);',
      '  }',
      '  if (uGrid > 0.001) pos.xy = floor(pos.xy / uGrid + 0.5) * uGrid;',
      '  float a = aJ.x * smoothstep(aI.x * 0.7, aI.x * 0.7 + 0.3, p) * uShow[int(aJ.z + 0.5)];',
      '  float size = aI.w;',
      '  vec3 landC = mix(uLand, uLand2, uHeight * smoothstep(-0.62, 0.05, position.y));',
      '  vec3 base = landC;',
      '  if (kind > 0.5 && kind < 1.5) { base = uWater; float along = (position.z - (' + RIVER.top.toFixed(3) + ')) / ' + RIVER.long.toFixed(3) + '; a *= smoothstep(0.0, ' + RIVER.fade.toFixed(3) + ', min(along, 1.0 - along)); }',   // (the river: dim at its two ends, so a light goes out at the mouth and comes up at the top)
      '  else if (living) {',
      '    base = uLive; size *= uLiveSize;',
      '    a *= uLiveAlpha * step(aI.x, uSparse);',
      '    a *= mix(0.55 + 0.45 * sin(uTime * 2.4 + aI.z * 90.0), 1.0, smoothstep(0.2, 0.6, uSparse));',      // few points: let them twinkle
      '  }',
      '  else if (kind > 2.5 && kind < 3.5) base = mix(landC, uLive, 0.45);',
      '  else if (kind > 3.5) base = uGoldC;',
      '  else a *= uLandA;',
      '  float share = kind < 0.5 ? 0.07 : (kind < 1.5 ? 0.12 : (kind < 2.5 ? 0.5 : (kind < 3.5 ? 0.3 : 1.0)));',
      '  float g = uGold * step(aI.z, share);',                       // the same light shows up in every thing
      '  vC = mix(base, uGoldC, g);',
      '  vC = mix(vC, pastel(mix(fract(aI.z * 7.13 + aI.x * 3.7), atan(pos.y, pos.x) / 6.2832 + 0.08 * aI.z, uSpectrum)), uRainbow * (1.0 - 0.75 * g));',
      '  vA = a * mix(1.0, 1.5 * (0.6 + 0.4 * sin(uTime * 2.2 + aI.z * 60.0)), g);',
      '  vec4 mv = modelViewMatrix * vec4(pos, 1.0);',
      '  gl_Position = projectionMatrix * mv;',
      '  gl_PointSize = max(uMin, uSize * size * (1.0 + 0.5 * g) * uPx / -mv.z);',
      '}'
    ].join('\n'),
    fragmentShader: [
      'uniform float uSquare; varying float vA; varying vec3 vC;',
      'void main() { float d = length(gl_PointCoord - 0.5); float a = (uSquare > 0.5 ? 1.0 : smoothstep(0.5, 0.25, d)) * vA; if (a < 0.004) discard; gl_FragColor = vec4(vC, a); }'
    ].join('\n')
  });
  // one picture, or six small ones turning like a wheel
  var diorama = new THREE.Group(), wheelArms = [];
  for (var wi2 = 0; wi2 < 6; wi2++) {
    var spoke = new THREE.Group(), arm = new THREE.Group(), pts = new THREE.Points(landGeo, landMat);
    pts.frustumCulled = false; pts.renderOrder = 3;
    arm.add(pts); spoke.add(arm); diorama.add(spoke); wheelArms.push({ spoke: spoke, arm: arm, pts: pts });
  }
  world.add(diorama);

  function updateLand(t, dt) {
    var u = landMat.uniforms;
    u.uP2.value = stageNow >= 2 ? Math.min(1, stageClock[2] / 3.5) : Math.max(0, u.uP2.value - dt);
    u.uP3.value = stageNow >= 3 ? Math.min(1, stageClock[3] / 3.0) : Math.max(0, u.uP3.value - dt);
    u.uGold.value = stageNow >= 4 ? Math.min(1, stageClock[4] / 2.5) : Math.max(0, u.uGold.value - dt);
    u.uTime.value = t;
    FIGP.t = t;
    u.uWrap.value = LAY.wrap; u.uR0.value = LAY.R0; u.uSign.value = LAY.sign; u.uRelief.value = LAY.relief; u.uSpin.value = LAY.spin; u.uStack.value = LAY.stack;
    diorama.rotation.x = 0.1 * (1 - LAY.wrap);
    diorama.rotation.z = LAY.wheel * t * 0.03;
    for (var q = 0; q < 6; q++) {
      var wa = wheelArms[q];
      wa.spoke.rotation.z = q * (Math.PI / 3) * LAY.wheel; wa.arm.position.y = 0.52 * LAY.wheel; wa.arm.scale.setScalar(1 - 0.6 * LAY.wheel);
      wa.pts.visible = q === 0 || LAY.wheel > 0.02;
    }

    for (var i = 0; i < river.length; i++) {
      var r = river[i], f = (r.r + t * 0.035 * r.sp) % 1, z = RIVER.top + f * RIVER.long;
      var x = riverX(z) + r.w * (0.018 + 0.075 * f) + 0.004 * Math.sin(t * 1.3 + r.j), o = r.i * 3;
      landPos[o] = x; landPos[o + 1] = ground(x, z) + 0.004; landPos[o + 2] = z;
    }
    moveWalker(dt, landPos);
    for (var k = 0; k < animals.length; k++) {
      var an = animals[k];
      if (an.path) {
        var pa = an.path, ang;
        if (an.follow) { ang = walk.ang - an.follow; }
        else { an.ang += pa.w * pa.dir * dt; ang = an.ang; }
        var sp2 = pathSpeed(pa, ang), fr2 = null;
        an.body.edge = null;
        if (an.follow && edge.mode) {                                 // the fox steps off after the walker
          an.body.edge = { amt: edge.amt, th: edge.th - 0.3 }; sp2 = EDGE_SPEED;
          fr2 = { O: [edge.fr.O[0], edge.fr.O[1], edge.fr.O[2]], F: edge.fr.F, S: edge.fr.S };
        } else if (an.follow && edge.amt > 0) an.body.edge = { amt: edge.amt, th: edge.th - 0.3 };
        an.phi += (sp2 * dt / (an.body.sp.sh * 1.25)) * Math.PI * 2;
        if (show[an.who] > 0.01) moveQuad(an.body, fr2 || frameOn(pa, ang), an.phi, 1, 0, t, landPos);
      } else if (show[an.who] > 0.01) {
        var g = an.rate ? sm(0.25, 0.75, 0.5 + 0.5 * Math.sin(t * an.rate + an.ph)) : 0;
        moveQuad(an.body, an.fr, 0, 0, g, t, landPos);
      }
    }
    if (show[W_WHALE] > 0.01) moveWhale(t, landPos);
    if (show[W_BIRDS] > 0.01) moveBirds(t, landPos);
    landGeo.attributes.position.needsUpdate = true;
  }

  // stage 1: the sphere, and the three bubbles the dream rises from
  var BUB = [
    { p: new THREE.Vector3(0, 0, 0),           r: 1.0,   delay: 0.0, dur: 2.4 },
    { p: new THREE.Vector3(-0.46, -1.4, 0.0),  r: 0.17,  delay: 1.9, dur: 0.8 },
    { p: new THREE.Vector3(-0.98, -1.72, 0.0), r: 0.1,   delay: 1.6, dur: 0.7 },
    { p: new THREE.Vector3(-1.38, -1.84, 0.0), r: 0.055, delay: 1.3, dur: 0.6 }
  ];
  // No outlines: each bubble is only a gathering of the same dust, a thin shell of
  // particles that is densest where we look along its edge.
  var shells = BUB.map(function (b, bi) {
    var n = bi === 0 ? 7000 : Math.round(260 + b.r * 2600), pos = new Float32Array(n * 3), sd = new Float32Array(n);
    for (var i = 0; i < n; i++) {
      var z = rr(-1, 1), a = rr(0, Math.PI * 2), q = Math.sqrt(1 - z * z), r = 1 + rr(-1, 1) * rr(0, 1) * (bi === 0 ? 0.035 : 0.07);
      pos[i * 3] = q * Math.cos(a) * r; pos[i * 3 + 1] = q * Math.sin(a) * r; pos[i * 3 + 2] = z * r; sd[i] = rnd();
    }
    var g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
    g.setAttribute('aSeed', new THREE.BufferAttribute(sd, 1));
    var m = new THREE.ShaderMaterial({
      transparent: true, depthTest: false, depthWrite: false, blending: THREE.AdditiveBlending,
      uniforms: { uP: { value: 0 }, uTime: { value: 0 }, uPx: { value: 1 }, uMin: { value: 1.2 * DPR }, uSize: { value: 0.013 }, uShiver: { value: 0 }, uColor: { value: new THREE.Color(0xffe6a0) }, uRainbow: { value: 0 }, uSpectrum: { value: 0 }, uSat: { value: 0.4 } },
      vertexShader: [
        'attribute float aSeed; uniform float uP, uTime, uPx, uMin, uSize, uShiver; uniform vec3 uColor; varying float vA; varying vec3 vC;',
        'uniform float uRainbow, uSpectrum, uSat;',
        'vec3 pastel(float h) { vec3 c = clamp(abs(fract(h + vec3(0.0, 0.6667, 0.3333)) * 6.0 - 3.0) - 1.0, 0.0, 1.0); return mix(vec3(1.0, 0.95, 0.85), c, uSat); }',
        'void main() {',
        '  vec3 p = position * (1.0 + 0.012 * sin(uTime * 0.6 + aSeed * 50.0));',
        '  p *= 1.0 + uShiver * 0.035 * sin(atan(position.y, position.x) * 26.0 + uTime * 24.0);',
        '  vec4 mv = modelViewMatrix * vec4(p, 1.0);',
        '  float facing = abs(normalize((modelViewMatrix * vec4(position, 0.0)).xyz).z);',     // clear in the middle, gathered at the edge
        '  float a = mix(1.0, 0.1, pow(facing, 0.7));',
        '  a *= smoothstep(aSeed * 0.7, aSeed * 0.7 + 0.3, uP) * (0.7 + 0.3 * sin(uTime * 1.7 + aSeed * 80.0));',
        '  vA = a;',
        '  vec4 wp = modelMatrix * vec4(p, 1.0);',
        '  vC = mix(uColor, pastel(mix(fract(aSeed * 7.13), atan(wp.y, wp.x) / 6.2832 + 0.08 * aSeed, uSpectrum)), uRainbow);',
        '  gl_Position = projectionMatrix * mv;',
        '  gl_PointSize = max(uMin, uSize * uPx / -mv.z);',
        '}'
      ].join('\n'),
      fragmentShader: 'varying float vA; varying vec3 vC; void main() { float d = length(gl_PointCoord - 0.5); float a = smoothstep(0.5, 0.25, d) * vA; if (a < 0.004) discard; gl_FragColor = vec4(vC, a); }'
    });
    var pts = new THREE.Points(g, m);
    pts.frustumCulled = false; pts.renderOrder = 4; pts.scale.setScalar(b.r); world.add(pts);
    return { pts: pts, mat: m, prog: 0 };
  });

  // ---- traced pictures: a sketch turned into clouds of points, one cloud per layer ----
  // A page can have several. The cue says which one is on; the others loosen and drift apart.
  var traced = [], tracedPx = 1;
  // How a layer moves is a set of knobs: named amounts that combine (docs/particles.md). This is the
  // standard behaviour, which reads the standard knobs. What every value is at a given moment comes
  // from the score (@dotwork/score); this file only draws it.
  var UNI = {}; Object.keys(KNOBS).forEach(function (k) { UNI[k] = 'k' + k.charAt(0).toUpperCase() + k.slice(1); });
  var STANDARD_MOVE = [
    '  p.xy *= 1.0 + kBreathe * 0.06 * sin(t * 0.6);',                                              // the whole layer swells and settles
    '  p.xy = rot(kSwirl * t * 0.05 / (0.25 + length(home.xy))) * p.xy;',                          // the middle turns faster than the edge
    '  p.xy = rot(kTurn * t * 0.1 * (0.5 + s)) * p.xy;',                                            // each particle at its own pace about the centre
    '  p.xy += kDrift * 0.03 * vec2(sin(t * 0.5 + s * 40.0), cos(t * 0.43 + s * 23.0));',
    '  p.xy += kShimmer * 0.006 * vec2(sin(t * 1.7 + s * 90.0), cos(t * 1.9 + s * 61.0));',
    '  p.y += kRise * (fract(t * 0.05 * (0.5 + s) + s) * 0.24 - 0.12);'                             // below zero, it falls
  ].join('\n');
  /**
   * The vertex shader for a layer. With no code of its own, a layer moves by the standard behaviour.
   * A written behaviour is a piece of shader code that defines  vec3 move(vec3 home, float seed, float t)
   * and gives back where the particle is. It may read any knob as K_<name>, and VOICE, PROGRESS, POINTER.
   */
  function vertexFor(code, custom) {
    return [
      'attribute float aSeed, aOrder;',
      'uniform float uTime, uPhase, uReveal, uLoose, uPx, uSize, uAlpha, uDensity, uSpectrum, uSat, uVoice, uProgress;',
      'uniform float kDrift, kShimmer, kTurn, kRise, kBreathe, kSwirl, kScatter, kFall, kDrawn;',
      'uniform vec2 uPointer;',
      'uniform vec3 uColor;',
      'varying float vA; varying vec3 vC;',
      'vec3 pastel(float h) { vec3 c = clamp(abs(fract(h + vec3(0.0, 0.6667, 0.3333)) * 6.0 - 3.0) - 1.0, 0.0, 1.0); return mix(vec3(1.0, 0.95, 0.85), c, uSat); }',
      'mat2 rot(float a) { float c = cos(a), n = sin(a); return mat2(c, -n, n, c); }',
      'float hash(float n) { return fract(sin(n) * 43758.5453); }',
      // smooth noise over the picture: neighbours get nearly the same number, so things happen in soft patches rather than all at once or at random
      'float patch2(vec2 q) { vec2 i = floor(q), f = fract(q); f = f * f * (3.0 - 2.0 * f); float a = hash(dot(i, vec2(1.0, 57.0))), b = hash(dot(i + vec2(1.0, 0.0), vec2(1.0, 57.0))), c = hash(dot(i + vec2(0.0, 1.0), vec2(1.0, 57.0))), d = hash(dot(i + vec2(1.0, 1.0), vec2(1.0, 57.0))); return mix(mix(a, b, f.x), mix(c, d, f.x), f.y); }',
      code ? ['#define PI 3.14159265', '#define VOICE uVoice', '#define PROGRESS uProgress', '#define POINTER uPointer']
        .concat(Object.keys(KNOBS).map(function (k) { return '#define K_' + k + ' ' + UNI[k]; }))
        .concat(custom.map(function (k) { return 'uniform float K_' + k + ';'; })).join('\n') + '\n' + code : '',
      'void main() {',
      '  vec3 p = position; float s = aSeed; float t = uPhase;',                                       // the layer's own clock: it runs at the layer's speed
      '  vec3 home = p;',
      code ? '  p = move(home, s, t);' : STANDARD_MOVE,
      // Being away from its place. No two particles go at the same moment or by the same road: each has its own
      // turn (by its seed, and by the patch of the picture it lives in), and travels on a curve, not a straight line.
      '  float L = max(uLoose, kScatter);',
      '  float turnOf = 0.55 * s + 0.45 * patch2(home.xy * 2.3 + 7.0);',
      '  float loose = smoothstep(0.0, 1.0, clamp(L * 1.7 - turnOf * 0.7, 0.0, 1.0));',
      '  vec3 away = normalize(vec3(home.xy, 0.0) + 0.7 * vec3(sin(s * 50.0), cos(s * 37.0), sin(s * 91.0))) * (0.5 + s) * 1.7;',
      '  away.xy = rot((patch2(home.xy * 1.4) - 0.5) * 3.0 * loose) * away.xy;',
      '  p += away * loose * loose;',
      // Being drawn. The picture grows from where it starts, along itself, with a soft front: a particle near the
      // front is faint and a little out of place, and settles as the front passes.
      '  float front = clamp((kDrawn * 1.18 - aOrder) / 0.18, 0.0, 1.0);',
      '  front = front * front * (3.0 - 2.0 * front);',
      '  p += away * 0.07 * (1.0 - front) * (1.0 - front);',
      '  p.y -= kFall * kFall * (0.5 + turnOf) * 2.4;',                                               // falling away, each at its own pace
      '  vec4 mv = modelViewMatrix * vec4(p, 1.0);',
      '  vA = uAlpha * smoothstep(0.0, 0.7, uReveal) * step(fract(s * 7.31), uDensity) * front * (0.72 + 0.28 * sin(uTime * 1.3 + s * 80.0));',
      '  vC = mix(uColor, pastel(atan(home.y, home.x) / 6.2832 + 0.06 * s), uSpectrum);',
      '  gl_Position = projectionMatrix * mv;',
      '  gl_PointSize = max(1.5, uSize * 0.013 * uPx / -mv.z);',
      '}'
    ].join('\n');
  }
  /** Whether a written behaviour compiles on this device. Null when it does; otherwise what the compiler said. */
  function tryCompile(source) {
    var gl = renderer.getContext(), sh = gl.createShader(gl.VERTEX_SHADER);
    gl.shaderSource(sh, 'precision highp float;\nuniform mat4 modelMatrix, modelViewMatrix, projectionMatrix;\nattribute vec3 position;\n' + source);
    gl.compileShader(sh);
    var ok = gl.getShaderParameter(sh, gl.COMPILE_STATUS), log = ok ? null : String(gl.getShaderInfoLog(sh) || 'It did not compile.').slice(0, 600);
    gl.deleteShader(sh);
    return log;
  }
  var TRACE_FS = 'varying float vA; varying vec3 vC; void main() { float d = length(gl_PointCoord - 0.5); if (d > 0.5) discard; gl_FragColor = vec4(vC, vA * smoothstep(0.5, 0.12, d)); }';
  /**
   * The order in which a layer's particles appear when it draws itself, each 0 (first) to 1 (last).
   * A line the AI drew is drawn along its strokes, which is the order its points come in. Anything else
   * (a traced sketch, a filled shape) comes as points in rows, top to bottom, and drawing it in that order
   * looks like a scan. Instead it grows: from where it starts it spreads to what touches it, along the
   * lines and out through the filled parts, as ink would; a part it cannot reach by touching starts when
   * the growth gets nearest to it.
   */
  function growthOrder(points, along) {
    var n = Math.floor(points.length / 2), order = new Float32Array(n), i;
    if (along || n < 3) { for (i = 0; i < n; i++) order[i] = i / n; return order; }
    var CELL = 0.035, cells = {}, keys = [];
    var keyOf = function (x, y) { return Math.round(x / CELL) + ',' + Math.round(y / CELL); };
    for (i = 0; i < n; i++) { var k = keyOf(points[i * 2], points[i * 2 + 1]); if (!cells[k]) { cells[k] = { x: Math.round(points[i * 2] / CELL), y: Math.round(points[i * 2 + 1] / CELL), depth: -1 }; keys.push(k); } }
    // start where a pen would: the part nearest the top left
    var start = keys[0], best = Infinity;
    keys.forEach(function (key) { var c = cells[key], d = c.x - c.y; if (d < best) { best = d; start = key; } });
    var left = keys.length - 1, deepest = 0, grown = [start], head = 0; cells[start].depth = 0;
    while (true) {
      for (; head < grown.length; head++) {
        var c = cells[grown[head]];
        for (var dx = -1; dx <= 1; dx++) for (var dy = -1; dy <= 1; dy++) {
          var at = (c.x + dx) + ',' + (c.y + dy), nb = cells[at];
          if (nb && nb.depth < 0) { nb.depth = c.depth + (dx && dy ? 1.4 : 1); if (nb.depth > deepest) deepest = nb.depth; grown.push(at); left--; }
        }
      }
      if (left <= 0) break;
      // what is left does not touch what has grown: it begins from its nearest point, a little after the growth reached there
      var from = null, to = null, gap = Infinity, skip = 1 + Math.floor(grown.length / 300);
      keys.forEach(function (key) { var u = cells[key]; if (u.depth >= 0) return; for (var j = 0; j < grown.length; j += skip) { var g = cells[grown[j]], d = (g.x - u.x) * (g.x - u.x) + (g.y - u.y) * (g.y - u.y); if (d < gap) { gap = d; from = g; to = key; } } });
      if (!to) break;
      cells[to].depth = from.depth + Math.min(6, Math.sqrt(gap) * 0.5); if (cells[to].depth > deepest) deepest = cells[to].depth;
      grown.push(to); left--;
    }
    for (i = 0; i < n; i++) order[i] = Math.min(1, cells[keyOf(points[i * 2], points[i * 2 + 1])].depth / Math.max(1, deepest));
    return order;
  }
  function find(id) { for (var i = 0; i < traced.length; i++) if (traced[i].id === String(id)) return traced[i]; return null; }
  function setScenes(scenes) {
    traced.forEach(function (tr) { world.remove(tr.group); tr.layers.forEach(function (l) { l.pts.geometry.dispose(); l.mat.dispose(); }); });
    // animations are known by id. Whoever hosts the picture says which is on, or where each is on its clock, by that id.
    traced = (scenes || []).filter(function (item) { return item && item.scene; }).map(function (item) {
      var scene = item.scene, problems = [], scored = [];
      var group = new THREE.Group(); group.scale.setScalar(scene.scale || 1); world.add(group);
      var layers = (scene.layers || []).map(function (layer, li) {
        var n = Math.floor(layer.points.length / 2), pos = new Float32Array(n * 3), seed = new Float32Array(n), sd = 7 + li * 131;
        var order = growthOrder(layer.points, !!layer.drawn && layer.kind === 'lines');
        for (var i = 0; i < n; i++) {
          sd = (sd * 1664525 + 1013904223) >>> 0; seed[i] = sd / 4294967296;
          pos[i * 3] = layer.points[i * 2]; pos[i * 3 + 1] = layer.points[i * 2 + 1]; pos[i * 3 + 2] = (seed[i] - 0.5) * 0.12;
        }
        var g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.BufferAttribute(pos, 3)); g.setAttribute('aSeed', new THREE.BufferAttribute(seed, 1)); g.setAttribute('aOrder', new THREE.BufferAttribute(order, 1));
        var spectrum = layer.color === 'spectrum';
        // a written behaviour may name knobs of its own; if it does not compile here, the layer moves by the standard behaviour instead
        var code = typeof layer.code === 'string' && layer.code.trim() ? layer.code : null;
        var mine = layer;
        var source = vertexFor(code, code ? knobNames(layer).filter(function (k) { return !(k in KNOBS); }) : []);
        if (code) { var wrong = tryCompile(source); if (wrong) { problems.push({ layer: layer.id, problem: wrong }); mine = {}; Object.keys(layer).forEach(function (k) { if (k !== 'code') mine[k] = layer[k]; }); source = vertexFor(null, []); } }
        scored.push(mine);
        var names = knobNames(mine), rest = restOf(mine);
        var m = new THREE.ShaderMaterial({
          transparent: true, depthTest: false, depthWrite: false, blending: THREE.AdditiveBlending, vertexShader: source, fragmentShader: TRACE_FS,
          uniforms: {
            uTime: { value: 0 }, uReveal: { value: 0 }, uPx: { value: tracedPx }, uSize: { value: layer.size == null ? 1 : layer.size }, uAlpha: { value: layer.alpha == null ? 0.8 : layer.alpha },
            uDensity: { value: layer.density == null ? 1 : layer.density },
            uSpectrum: { value: spectrum ? 1 : 0 }, uSat: { value: 0.42 }, uColor: { value: new THREE.Color(spectrum ? '#fff1d6' : layer.color || '#fff1d6') }
          }
        });
        names.forEach(function (k) { m.uniforms[UNI[k] || 'K_' + k] = { value: rest[k] }; });
        m.uniforms.uPhase = { value: 0 }; m.uniforms.uLoose = { value: 1 }; m.uniforms.uVoice = { value: 0 }; m.uniforms.uProgress = { value: 0 }; m.uniforms.uPointer = { value: new THREE.Vector2() };
        var pts = new THREE.Points(g, m); pts.frustumCulled = false; pts.renderOrder = 5; group.add(pts);
        return { id: layer.id, pts: pts, mat: m, names: names };
      });
      // the scene as the score reads it: the same, without the points, and without any behaviour that would not compile here
      var plain = {}; Object.keys(scene).forEach(function (k) { if (k !== 'layers') plain[k] = scene[k]; });
      plain.layers = scored.map(function (l) { var o = {}; Object.keys(l).forEach(function (k) { if (k !== 'points') o[k] = l[k]; }); return o; });
      return { id: String(item.id), group: group, layers: layers, scene: plain, mist: scene.mist == null ? 0.55 : scene.mist, problems: problems,
        reveal: 0, on: false, t: null, left: null, from: null, now: null, held: null, heldAt: null, idle: 0, words: null, progress: null };
    });
  }

  /**
   * Moves every traced picture on by dt and puts its values onto its uniforms. Each picture has a clock
   * of its own: 0 when it arrives. What it is doing at that time is the score's to say; nothing here
   * decides how anything moves. Left to itself a picture's clock runs with the wall clock from the moment
   * the cue calls for it. A host that knows the time exactly (a page being read aloud, a scrubber, a
   * capture) holds each picture at it with setTime.
   */
  function stepTraced(dt, shown, t) {
    var tracedOn = 0, mistK = 1;
    traced.forEach(function (tr) {
      var isOn = shown != null && tr.id === String(shown), time, left, from = null;
      if (tr.held) {
        time = tr.held.t; left = tr.held.left;
        // held still, its steps stand still but it stays alive: its layers' own clocks run on by the time it has waited
        var moved = tr.heldAt == null || time == null ? null : time - tr.heldAt;
        if (moved != null && moved >= 0 && moved <= dt * 2) tr.idle += Math.max(0, dt - moved);
        tr.heldAt = time;
      } else {
        if (isOn && !tr.on) { tr.from = tr.now; tr.t = 0; tr.left = null; }          // called back while still leaving, it carries on from what it was doing
        if (!isOn && tr.on) tr.left = tr.t;
        tr.on = isOn;
        if (tr.t != null) tr.t += dt;
        time = tr.t; left = tr.left; from = tr.from;
      }
      var now = time == null ? null : scoreAt(tr.scene, time, { left: left, words: tr.words, from: from, calm: reduced });
      tr.now = now; tr.reveal = now ? now.presence : 0;
      if (!tr.held && tr.left != null && tr.reveal < 0.002) { tr.t = null; tr.left = null; tr.from = null; tr.now = null; }   // gone: its clock stops until it is called again
      if (now && tr.reveal > tracedOn) { tracedOn = tr.reveal; mistK = 1 - (1 - now.mist) * tr.reveal; }
      tr.group.visible = tr.reveal > 0.002;
      if (!now) return;
      tr.group.scale.setScalar(now.scale);
      tr.layers.forEach(function (l) {
        var v = now.layers[l.id], u = l.mat.uniforms;
        if (!v) return;
        u.uTime.value = t; u.uPhase.value = v.phase + tr.idle * v.speed; u.uReveal.value = now.presence; u.uLoose.value = now.loose;
        u.uAlpha.value = v.alpha; u.uSize.value = v.size; u.uDensity.value = v.density; u.uColor.value.setRGB(v.colour[0], v.colour[1], v.colour[2]);
        l.names.forEach(function (k) { u[UNI[k] || 'K_' + k].value = v.knobs[k]; });
        u.uVoice.value = voice; u.uProgress.value = tr.progress == null ? Math.min(1, (time || 0) / 6) : tr.progress; u.uPointer.value.set(aimY * 2, -aimX * 3.3);
      });
    });
    return { on: tracedOn, mist: mistK };
  }
  /** Holds a picture at an exact moment on its own clock, or (with null) lets it run again from wherever it was held. */
  function setTime(id, time, left) {
    var tr = find(id);
    if (!tr) return;
    if (time === undefined) {                                  // let go: it carries on by itself from the moment it was held at
      if (!tr.held) return;
      tr.t = tr.held.t; tr.left = tr.held.left; tr.on = tr.held.t != null && tr.held.left == null; tr.from = null;
      tr.held = null; tr.heldAt = null;
      return;
    }
    tr.held = { t: time, left: left == null ? null : left };
  }

  // ---- the three dials ----
  var vis = { energy: 0, zoom: 1, dim: 1, field: 0 }, pick = { lay: 0, cast: 0, fig: 0, art: 0 };
  var colNow = {}, colTgt = {};
  COLS.forEach(function (c) { colNow[c] = new THREE.Color(); colTgt[c] = new THREE.Color(); });
  var picker = opts.picker || document.createElement('nav'), chipSets = {};
  var DIALS = [['lay', 'World', LAYS], ['cast', 'Cast', CASTS], ['fig', 'Bodies', FIGS], ['art', 'Art', ARTS]];
  DIALS.forEach(function (dl, di) {
    var row = document.createElement('div'); row.className = 'row';
    var lab = document.createElement('span'); lab.className = 'lab'; lab.textContent = dl[1]; row.appendChild(lab);
    chipSets[dl[0]] = dl[2].map(function (item, i) {
      var b = document.createElement('button'); b.type = 'button'; b.textContent = item.name;
      b.addEventListener('click', function () { setPick(dl[0], i, false); });
      row.appendChild(b); return b;
    });
    if (di === 0) {
      var sh = document.createElement('button'); sh.type = 'button'; sh.className = 'shuffle'; sh.textContent = 'Shuffle';
      sh.addEventListener('click', shuffle); row.insertBefore(sh, row.children[1]);
    }
    picker.appendChild(row);
  });
  function listOf(kind) { return kind === 'lay' ? LAYS : kind === 'cast' ? CASTS : kind === 'fig' ? FIGS : ARTS; }
  function setPick(kind, i, instant) {
    var list = listOf(kind);
    pick[kind] = (i + list.length) % list.length;
    chipSets[kind].forEach(function (c, k) { c.setAttribute('aria-pressed', k === pick[kind] ? 'true' : 'false'); });
    var chip = chipSets[kind][pick[kind]];
    if (chip.scrollIntoView) chip.scrollIntoView({ block: 'nearest', inline: 'center' });
    var a = ARTS[pick.art], f = FIGS[pick.fig], c = CASTS[pick.cast];
    COLS.forEach(function (n) { colTgt[n].setHex(a[n]); if (instant) colNow[n].copy(colTgt[n]); });
    if (instant) {
      NUMA.forEach(function (n) { vis[n] = a[n]; }); NUMF.forEach(function (n) { vis[n] = f[n]; }); NUML.forEach(function (n) { LAY[n] = LAYS[pick.lay][n]; });
      for (var w = 1; w < W_COUNT; w++) show[w] = c.who.indexOf(w) >= 0 ? 1 : 0;
    }
    if (!instant) try { var h = LAYS[pick.lay].id + '-' + c.id + '-' + f.id + '-' + a.id; if (location.hash !== '#' + h) location.hash = h; } catch (e) {}
  }
  function shuffle() {
    setPick('lay', Math.floor(Math.random() * LAYS.length), false);
    setPick('cast', Math.floor(Math.random() * CASTS.length), false);
    setPick('fig', Math.floor(Math.random() * FIGS.length), false);
    setPick('art', Math.floor(Math.random() * ARTS.length), false);
  }
  // The look that has been chosen. The dials are hidden; press V to bring them back and try others.
  var LOCKED = { lay: 'hollow', cast: 'forest', fig: 'glass', art: 'spectrum' };
  function fromHash(instant) {
    var hash = (location.hash || '').replace('#', '');
    var parts = hash.charAt(0) === '/' ? [] : hash.split('-');     // an address such as #/book/page is a place, not a look
    ['lay', 'cast', 'fig', 'art'].forEach(function (kind, k) {
      var list = listOf(kind), found = 0, i;
      for (i = 0; i < list.length; i++) if (list[i].id === LOCKED[kind]) found = i;      // the chosen look, unless the link says otherwise
      for (i = 0; i < list.length; i++) if (list[i].id === parts[k]) found = i;
      if (instant || found !== pick[kind]) setPick(kind, found, instant);
    });
  }
  listen(window, 'hashchange', function () { fromHash(false); });

  // ---- sizing, pointer ----
  var baseZ = 10;
  var VIEW = { w: 1, h: 1, zSplit: 10, zFull: 10, ox: 0, oy: 0 }, fullNow = 0, fullTgt = 0;
  function applyView() {
    var k = fullNow * fullNow * (3 - 2 * fullNow);
    baseZ = VIEW.zSplit + (VIEW.zFull - VIEW.zSplit) * k;
    camera.setViewOffset(VIEW.w, VIEW.h, VIEW.ox * (1 - k), VIEW.oy * (1 - k), VIEW.w, VIEW.h);
    camera.updateProjectionMatrix();
  }
  function setFull(on) { fullTgt = on ? 1 : 0; if (opts.onFull) opts.onFull(on); canvas.setAttribute('aria-pressed', on ? 'true' : 'false'); }
  listen(canvas, 'click', function () { if (opts.onTap) opts.onTap(); else setFull(!fullTgt); canvas.blur(); });
  listen(canvas, 'keydown', function (e) { if (e.key === 'Enter') setFull(!fullTgt); });
  function resize() {
    var w = canvas.clientWidth, h = canvas.clientHeight, portrait = w <= h;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    var tan = Math.tan((FOV * Math.PI / 180) / 2);
    // two framings: beside the manuscript, and (after a tap on the picture) the whole screen
    VIEW.w = w; VIEW.h = h; VIEW.zFull = Math.max(2.75 / tan, 2.6 / (tan * camera.aspect));
    if (portrait) { VIEW.zSplit = Math.max(2.75 / (tan * 0.5), 2.6 / (tan * camera.aspect)); VIEW.ox = 0; VIEW.oy = h * 0.25; }
    else { VIEW.zSplit = Math.max(2.75 / tan, 2.6 / (tan * camera.aspect * 0.54)); VIEW.ox = -w * 0.235; VIEW.oy = 0; }
    if (opts.center) { VIEW.zSplit = VIEW.zFull; VIEW.ox = 0; VIEW.oy = 0; }      // nothing beside the picture: keep it in the middle
    applyView();
    var px = (h * DPR) / (2 * tan);
    cloudMat.uniforms.uPx.value = px; cloudMat.uniforms.uMin.value = 1.5 * DPR;
    shells.forEach(function (sh) { sh.mat.uniforms.uPx.value = px; }); landMat.uniforms.uPx.value = px;
    tracedPx = px; traced.forEach(function (tr) { tr.layers.forEach(function (l) { l.mat.uniforms.uPx.value = px; }); });
    if (opts.onResize) opts.onResize();
  }
  listen(window, 'resize', function () { if (opts.onBeforeResize) opts.onBeforeResize(); resize(); });

  var tiltX = 0, tiltY = 0, aimX = 0, aimY = 0;
  listen(window, 'pointermove', function (e) {
    aimY = (e.clientX / window.innerWidth - 0.5) * 0.5; aimX = (e.clientY / window.innerHeight - 0.5) * 0.3;
  });
  listen(document, 'pointerleave', function () { aimX = 0; aimY = 0; });

  // ---- loop ----
  var last = performance.now(), tVis = 0, v = new THREE.Vector3(), white = new THREE.Color(0xffffff);
  function toward(a, b, rate, dt) { return a + (b - a) * Math.min(1, rate * dt); }
  function frame(now) {
    if (dead) return;
    var dt = Math.min(0.1, (now - last) / 1000); last = now;
    tick(dt, (opts.frame && opts.frame(dt)) || REST, true);  // the app says what the picture should be right now
    requestAnimationFrame(frame);
  }
  /** Moves everything on by dt towards what is wanted, and draws it unless told not to. */
  function tick(dt, want, draw) {

    var t = (tVis += dt * (reduced ? 0.35 : 1));

    // the picture follows the manuscript
    stageNow = want.stage;
    for (var sg = 1; sg <= 4; sg++) stageClock[sg] = sg <= stageNow ? stageClock[sg] + dt : 0;
    var fieldStep = 0.22 * dt;
    vis.field += Math.max(-fieldStep * 3, Math.min(fieldStep, want.field - vis.field));
    vis.zoom = toward(vis.zoom, want.zoom || 1, 0.7, dt);
    vis.dim = toward(vis.dim, want.dim == null ? 1 : want.dim, 0.8, dt);
    vis.energy = toward(vis.energy, want.energy || 0, 0.8, dt);
    TREMOR = toward(TREMOR, want.tremor || 0, 1.2, dt);

    // the traced picture the cue asks for gathers; any other loosens
    var lit = stepTraced(dt, want.picture == null ? null : want.picture, t), tracedOn = lit.on, mistK = lit.mist;

    // the dials ease from one setting to the next
    var k = Math.min(1, 3.0 * dt), u = cloudMat.uniforms, L = landMat.uniforms;
    var A = ARTS[pick.art], Fg = FIGS[pick.fig], Cs = CASTS[pick.cast];
    NUMA.forEach(function (n) { vis[n] += (A[n] - vis[n]) * k; });
    NUMF.forEach(function (n) { vis[n] += (Fg[n] - vis[n]) * k; });
    var Ly = LAYS[pick.lay], kl = Math.min(1, 1.6 * dt);
    NUML.forEach(function (n) { LAY[n] += (Ly[n] - LAY[n]) * kl; });
    LAY.spin += dt * 0.045;
    COLS.forEach(function (n) { colNow[n].lerp(colTgt[n], k); });
    for (var w = 1; w < W_COUNT; w++) show[w] += ((Cs.who.indexOf(w) >= 0 ? 1 : 0) - show[w]) * Math.min(1, 1.8 * dt);
    u.uColor.value.copy(colNow.c1); u.uColor2.value.copy(colNow.c2);
    u.uSize.value = vis.size; u.uAlpha.value = vis.alpha * vis.dim * mistK; u.uLoop.value = vis.loop; u.uArc.value = vis.arc;
    u.uScatter.value = vis.scatter; u.uOrbit.value = vis.orbit; u.uDensity.value = vis.density; u.uTwo.value = vis.two; u.uBig.value = vis.big;
    u.uGrid.value = vis.grid; u.uSquare.value = vis.square; u.uRainbow.value = vis.rainbow; u.uSpectrum.value = vis.spectrumOut; u.uSat.value = vis.sat;
    L.uRainbow.value = vis.rainbow; L.uSpectrum.value = vis.spectrum; L.uSat.value = vis.sat;
    u.uEnergy.value = Math.min(1, vis.energy + voice);
    u.uTime.value = t; u.uIntro.value = vis.field;
    L.uLand.value.copy(colNow.land); L.uLand2.value.copy(colNow.land2); L.uLive.value.copy(colNow.live); L.uWater.value.copy(colNow.water); L.uGoldC.value.copy(colNow.accent);
    L.uGrid.value = vis.grid; L.uSquare.value = vis.square; L.uHeight.value = vis.height; L.uLandA.value = vis.landA; L.uSize.value = 0.0105 * vis.px * (1 - 0.4 * LAY.wheel);
    L.uSparse.value = vis.sparse; L.uLiveSize.value = vis.fsize; L.uLiveAlpha.value = vis.falpha;
    FIGP.scale = vis.scale; FIGP.hollow = vis.hollow; FIGP.jitter = vis.jitter; FIGP.beads = vis.beads;
    updateLand(t, dt);

    if (Math.abs(fullTgt - fullNow) > 0.001) { fullNow += (fullTgt - fullNow) * Math.min(1, 4 * dt); if (Math.abs(fullTgt - fullNow) <= 0.001) fullNow = fullTgt; applyView(); }
    if (Math.abs(diveTgt - dive) > 0.0005) dive += (diveTgt - dive) * Math.min(1, (diveTgt > dive ? 1.6 : 3.2) * dt);
    camera.position.set(0, 0, baseZ / (vis.zoom * LAY.zm * (1 + dive * dive * 7)));
    tiltX += (aimX + 0.04 * Math.sin(t * 0.21) - tiltX) * 0.04;
    tiltY += (aimY + 0.1 * Math.sin(t * 0.13) - tiltY) * 0.04;
    world.rotation.set(tiltX, tiltY, 0);
    world.updateMatrixWorld(true); camera.updateMatrixWorld(true);

    // the field parts around the sphere and each bubble as it is drawn
    for (var i = 0; i < 4; i++) {
      var b = BUB[i], sh = shells[i];
      v.copy(b.p);
      if (i > 0) { v.y += 0.025 * Math.sin(t * 0.7 + i * 1.7); v.x += 0.015 * Math.sin(t * 0.5 + i); }
      sh.pts.position.copy(v); sh.pts.rotation.y = t * 0.05 * (i + 1);
      sh.prog = (stageNow >= 1 && i === 0) ? Math.max(0, Math.min(1, (stageClock[1] - b.delay) / b.dur)) : Math.max(0, sh.prog - dt * 1.5);
      sh.mat.uniforms.uP.value = sh.prog; sh.mat.uniforms.uTime.value = t;
      sh.mat.uniforms.uColor.value.copy(colNow.c2);
      sh.mat.uniforms.uRainbow.value = vis.rainbow; sh.mat.uniforms.uSpectrum.value = vis.spectrum; sh.mat.uniforms.uSat.value = vis.sat;
      sh.mat.uniforms.uShiver.value = i === 0 ? TREMOR * Math.pow(Math.max(0, Math.sin(t * 1.1)), 8) : 0;
      v.applyMatrix4(world.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
      holes[i].set(v.x, v.y, v.z, sh.prog > 0 ? b.r * (0.35 + 0.65 * sh.prog) * (i === 0 ? LAY.hole : 1) : 0);
    }

    if (tracedOn > 0.002) {                                   // the mist parts around a traced picture, as it does around the sphere
      v.set(0, 0, 0).applyMatrix4(world.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
      holes[1].set(v.x, v.y, v.z, 1.12 * tracedOn);
    }

    if (!draw) return;
    renderer.clear();
    renderer.render(scene, camera);
  }

  /**
   * Hands back
   * frames of it at the moments that matter: arriving, at rest, around each step, leaving. Each has a
   * label saying when it is. This is how the AI sees movement: from this engine, not a second renderer.
   */
  function capture(id, cue) {
    var tr = find(id), out = [];
    if (!tr) return out;
    var want = {}; Object.keys(cue || REST).forEach(function (k) { want[k] = (cue || REST)[k]; });
    want.picture = tr.id;
    // each frame is the middle of the view, where the picture is, so it is large enough to judge
    var crop = document.createElement('canvas'), side = 448; crop.width = crop.height = side;
    var pen = crop.getContext('2d'), KEEP = 0.62;
    traced.forEach(function (x) { x.held = { t: null, left: null }; });
    for (var k = 0; k < 60; k++) tick(1 / 30, want, false);          // let the field around it settle
    scoreMoments(tr.scene, tr.words).forEach(function (mo) {
      tr.held = { t: mo.t, left: mo.left == null ? null : mo.left };  // the score says what the picture is doing at exactly this moment
      tick(0, want, true);
      var w = canvas.width, h = canvas.height, part = Math.min(w, h) * KEEP;
      pen.fillStyle = '#000'; pen.fillRect(0, 0, side, side);
      pen.drawImage(canvas, (w - part) / 2, (h - part) / 2, part, part, 0, 0, side, side);
      out.push({ label: mo.label + ' (' + mo.t.toFixed(1) + 's)', image: crop.toDataURL('image/jpeg', 0.82) });
    });
    traced.forEach(function (x) { x.held = null; x.heldAt = null; x.idle = 0; x.on = false; x.t = null; x.left = null; x.from = null; x.now = null; x.reveal = 0; });   // back to the start, so the picture arrives again for whoever is watching
    return out;
  }

  var voice = 0;
  fromHash(true);
  resize();
  requestAnimationFrame(frame);


  return {
    setFull: setFull,
    isFull: function () { return !!fullTgt; },
    setDive: function (x) { diveTgt = x; },                                     // 1 carries the view into the sphere, 0 brings it back
    setVoice: function (x) { voice = Math.max(0, Math.min(1, x)); },            // loudness of the voice, 0..1
    shuffle: shuffle,
    setScenes: setScenes,
    capture: capture,                                                            // frames of one traced picture, played through
    setTime: setTime,                                                            // holds that picture at an exact moment on its own clock: (index, seconds since it arrived or null for not yet, when it began to leave). With no time at all, lets it run again.
    setWords: function (id, times) { var tr = find(id); if (tr) tr.words = times; },
    setProgress: function (id, x) { var tr = find(id); if (tr) tr.progress = x; },   // how far through that picture's words the reading is, 0 to 1; null lets it run on its own
    problems: function (id) { var tr = find(id); return tr ? tr.problems.slice() : []; },   // written behaviours that did not compile here, and so are not running   // when each word of that picture's marker is spoken, in seconds after it arrives                                                        // the page's traced pictures, in order
    edge: edge,
    // stops drawing and lets go of the canvas, for when the picture's screen is closed
    destroy: function () {
      dead = true;
      heard.forEach(function (h) { h[0].removeEventListener(h[1], h[2]); });
      renderer.dispose(); if (renderer.forceContextLoss) renderer.forceContextLoss();
    }
  };
}

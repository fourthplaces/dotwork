// The stage: one place where particles are drawn, alive for as long as the app is.
//
// It owns one population of particles (see pool.js). A scene is an arrangement of them, or several
// (its frames) with steps between. Showing a scene sends the particles to it from wherever they are;
// showing another, or none, sends them on from there. The stage is given scenes by id and told which
// to show. It never sees a document, a page, a line or a word.
//
// What a scene's layers are doing at a moment (how bright, which way they turn, which frame it is in)
// is the score's to say (@dotwork/score). This file draws.
import * as THREE from 'three';
import { KNOBS, at as scoreAt, frameAt, framesOf, knobNames, restOf, rgb } from '@dotwork/score';
import { BACKGROUND, REST_LOOK, arrange, createPool } from './pool.js';

const UNI = {}; Object.keys(KNOBS).forEach((k) => { UNI[k] = 'k' + k[0].toUpperCase() + k.slice(1); });
const STANDARD = [
  '  p.xy *= 1.0 + kBreathe * 0.06 * sin(t * 0.6);',
  '  p.xy = rot(kSwirl * t * 0.05 / (0.25 + length(home.xy))) * p.xy;',
  '  p.xy = rot(kTurn * t * 0.1 * (0.5 + s)) * p.xy;',
  '  p.xy += kDrift * 0.03 * vec2(sin(t * 0.5 + s * 40.0), cos(t * 0.43 + s * 23.0));',
  '  p.xy += kShimmer * 0.006 * vec2(sin(t * 1.7 + s * 90.0), cos(t * 1.9 + s * 61.0));',
  '  p.y += kRise * (fract(t * 0.05 * (0.5 + s) + s) * 0.24 - 0.12);',
].join('\n');
// in the background a particle wanders slowly about its place
const RESTING = '  p.xy += 0.06 * vec2(sin(t * 0.21 + s * 40.0), cos(t * 0.17 + s * 23.0)) + 0.012 * vec2(sin(t * 1.3 + s * 90.0), cos(t * 1.1 + s * 61.0));';

/**
 * The drawing code for one role. `move` is what a particle does about its place: the standard movement,
 * a layer's own written behaviour, or the background's wandering. Round it, the same for every role, is
 * the journey: from where the particle set off to its place, as pool.js works it out.
 */
function vertexFor(code, custom, resting) {
  return [
    'attribute vec3 aFrom, aCol, aColFrom;',
    'attribute vec2 aLookFrom;',
    'attribute float aT0, aDur, aCurve, aSeed, aOrder;',
    'uniform float uNow, uTime, uPhase, uPx, uAlpha, uSize, uDensity, uOwn, uVoice, uProgress;',
    'uniform float ' + Object.keys(KNOBS).map((k) => UNI[k]).join(', ') + ';',
    'uniform vec2 uPointer;',
    'uniform vec3 uColor;',
    'varying float vA; varying vec3 vC;',
    'mat2 rot(float a) { float c = cos(a), n = sin(a); return mat2(c, -n, n, c); }',
    'float hash(float n) { return fract(sin(n) * 43758.5453); }',
    'float patch2(vec2 q) { vec2 i = floor(q), f = fract(q); f = f * f * (3.0 - 2.0 * f); float a = hash(dot(i, vec2(1.0, 57.0))), b = hash(dot(i + vec2(1.0, 0.0), vec2(1.0, 57.0))), c = hash(dot(i + vec2(0.0, 1.0), vec2(1.0, 57.0))), d = hash(dot(i + vec2(1.0, 1.0), vec2(1.0, 57.0))); return mix(mix(a, b, f.x), mix(c, d, f.x), f.y); }',
    code ? ['#define PI 3.14159265', '#define VOICE uVoice', '#define PROGRESS uProgress', '#define POINTER uPointer']
      .concat(Object.keys(KNOBS).map((k) => '#define K_' + k + ' ' + UNI[k])).concat(custom.map((k) => 'uniform float K_' + k + ';')).join('\n') + '\n' + code : '',
    'void main() {',
    '  vec3 home = position; float s = aSeed; float t = uPhase;',
    '  vec3 p = home;',
    resting ? RESTING : code ? '  p = move(home, s, t);' : STANDARD,
    // scattered or fallen: each particle in its own turn, on a curve
    '  float turnOf = 0.55 * s + 0.45 * patch2(home.xy * 2.3 + 7.0);',
    '  float loose = smoothstep(0.0, 1.0, clamp(kScatter * 1.7 - turnOf * 0.7, 0.0, 1.0));',
    '  vec3 away = normalize(vec3(home.xy, 0.0) + 0.7 * vec3(sin(s * 50.0), cos(s * 37.0), sin(s * 91.0))) * (0.5 + s) * 1.7;',
    '  away.xy = rot((patch2(home.xy * 1.4) - 0.5) * 3.0 * loose) * away.xy;',
    '  p += away * loose * loose;',
    '  float front = clamp((kDrawn * 1.18 - aOrder) / 0.18, 0.0, 1.0); front = front * front * (3.0 - 2.0 * front);',
    '  p += away * 0.07 * (1.0 - front) * (1.0 - front);',
    '  p.y -= kFall * kFall * (0.5 + turnOf) * 2.4;',
    // the journey: from where it set off to its place, swinging a little off the straight line (the same sum as pool.js)
    '  float e = clamp((uNow - aT0) / max(aDur, 0.001), 0.0, 1.0); e = e * e * (3.0 - 2.0 * e);',
    '  vec3 q = mix(aFrom, p, e);',
    '  vec2 d = home.xy - aFrom.xy;',
    '  q.xy += vec2(-d.y, d.x) * aCurve * sin(3.14159265 * e);',
    '  vec4 mv = modelViewMatrix * vec4(q, 1.0);',
    '  float here = uAlpha * step(fract(s * 7.31), uDensity) * front;',
    '  vA = mix(aLookFrom.x, here, e) * (0.72 + 0.28 * sin(uTime * 1.3 + s * 80.0));',
    '  vC = mix(aColFrom, mix(aCol, uColor, uOwn), e);',
    '  gl_Position = projectionMatrix * mv;',
    '  gl_PointSize = max(1.5, mix(aLookFrom.y, uSize, e) * 0.0125 * uPx / -mv.z);',
    '}',
  ].join('\n');
}
const FRAGMENT = 'varying float vA; varying vec3 vC; void main() { float d = length(gl_PointCoord - 0.5); if (d > 0.5) discard; gl_FragColor = vec4(vC, vA * smoothstep(0.5, 0.12, d)); }';

/** Returns null when WebGL is not available. */
export function createStage(opts) {
  const canvas = opts.canvas;
  let renderer;
  try { renderer = new THREE.WebGLRenderer({ canvas, antialias: false, alpha: false, powerPreference: 'high-performance' }); } catch (e) { return null; }
  renderer.setClearColor(0x000000, 1);
  const world = new THREE.Scene(), camera = new THREE.PerspectiveCamera(38, 1, 0.1, 50);
  camera.position.z = 6.2;
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const pool = createPool(opts.count || 36000);

  // one set of numbers for every role: each role draws its own share of the population through a list of who is in it
  const attr = {
    position: new THREE.BufferAttribute(pool.home, 3), aFrom: new THREE.BufferAttribute(pool.from, 3),
    aCol: new THREE.BufferAttribute(pool.col, 3), aColFrom: new THREE.BufferAttribute(pool.colFrom, 3), aLookFrom: new THREE.BufferAttribute(pool.lookFrom, 2),
    aT0: new THREE.BufferAttribute(pool.t0, 1), aDur: new THREE.BufferAttribute(pool.dur, 1), aCurve: new THREE.BufferAttribute(pool.curve, 1),
    aSeed: new THREE.BufferAttribute(pool.seed, 1), aOrder: new THREE.BufferAttribute(pool.order, 1),
  };
  let px = 800, now = 0, wall = 0, voice = 0, dead = false;
  const pointer = new THREE.Vector2();
  const scenes = new Map();          // id -> scene, as it was given
  const problems = new Map();        // id -> written behaviours that did not compile here
  let roles = [];                    // what is being drawn: the background, and a role for each layer of the frame that is on
  let shown = null;                  // { id, t, left, frame, held }

  function tryCompile(source) {
    const gl = renderer.getContext(), sh = gl.createShader(gl.VERTEX_SHADER);
    gl.shaderSource(sh, 'precision highp float;\nuniform mat4 modelMatrix, modelViewMatrix, projectionMatrix;\nattribute vec3 position;\n' + source);
    gl.compileShader(sh);
    const log = gl.getShaderParameter(sh, gl.COMPILE_STATUS) ? null : String(gl.getShaderInfoLog(sh) || 'It did not compile.').slice(0, 600);
    gl.deleteShader(sh);
    return log;
  }
  function makeRole(layer, who, sceneId) {
    let code = layer && typeof layer.code === 'string' && layer.code.trim() ? layer.code : null, mine = layer;
    let source = vertexFor(code, code ? knobNames(layer).filter((k) => !(k in KNOBS)) : [], !layer);
    if (code) {
      const wrong = tryCompile(source);
      if (wrong) { problems.get(sceneId).push({ layer: layer.id, problem: wrong }); mine = { ...layer, code: null }; code = null; source = vertexFor(null, [], false); }
    }
    const names = layer ? knobNames(mine) : Object.keys(KNOBS), rest = layer ? restOf(mine) : null;
    const uniforms = {
      uNow: { value: now }, uTime: { value: 0 }, uPhase: { value: 0 }, uPx: { value: px }, uVoice: { value: 0 }, uProgress: { value: 0 }, uPointer: { value: pointer },
      uAlpha: { value: layer ? rest.alpha : REST_LOOK.alpha }, uSize: { value: layer ? rest.size : REST_LOOK.size }, uDensity: { value: layer ? rest.density : 1 },
      uOwn: { value: layer && layer.color && layer.color !== 'spectrum' ? 1 : 0 }, uColor: { value: new THREE.Color(1, 1, 1) },
    };
    names.forEach((k) => { uniforms[UNI[k] || 'K_' + k] = { value: rest ? rest[k] : KNOBS[k] }; });
    const g = new THREE.BufferGeometry();
    Object.keys(attr).forEach((k) => g.setAttribute(k, attr[k]));
    g.setIndex(new THREE.BufferAttribute(Uint32Array.from(who), 1));
    const mat = new THREE.ShaderMaterial({ transparent: true, depthTest: false, depthWrite: false, blending: THREE.AdditiveBlending, vertexShader: source, fragmentShader: FRAGMENT, uniforms });
    const mesh = new THREE.Points(g, mat); mesh.frustumCulled = false; mesh.renderOrder = layer ? 5 : 1; world.add(mesh);
    return { id: layer ? layer.id : null, names, mesh, mat };
  }
  /** Sends the population to a frame of a scene (or, with none, to the background), from wherever everyone is. */
  function arrangeTo(id, frameId, over) {
    const scene = id == null ? null : scenes.get(id);
    const frame = scene ? framesOf(scene).find((f) => f.id === frameId) || framesOf(scene)[0] : null;
    const layers = frame ? frame.layers.filter((l) => Array.isArray(l.points) && l.points.length >= 2) : [];
    const k = scene && typeof scene.scale === 'number' ? scene.scale : 1;
    const members = arrange(pool, layers.map((l) => ({ points: k === 1 ? l.points : l.points.map((v) => v * k), colour: l.color && l.color !== 'spectrum' ? rgb(l.color) : null, look: { alpha: l.alpha == null ? 0.8 : l.alpha, size: l.size == null ? 1 : l.size } })), now, reduced ? 0.01 : over);
    roles.forEach((r) => { world.remove(r.mesh); r.mesh.geometry.dispose(); r.mat.dispose(); });
    if (id != null) problems.set(id, []);
    const resting = []; for (let i = 0; i < pool.count; i++) if (pool.role[i] === BACKGROUND) resting.push(i);
    roles = [makeRole(null, resting, null)].concat(layers.map((l, li) => makeRole(l, members[li], id)));
    Object.keys(attr).forEach((key) => { attr[key].needsUpdate = true; });
  }

  function resize() {
    const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1, dpr = Math.min(2, window.devicePixelRatio || 1);
    renderer.setPixelRatio(dpr); renderer.setSize(w, h, false);
    camera.aspect = w / h;
    // the whole of a picture (which sits within about a unit of the middle) is always in view, upright or wide
    camera.position.z = 6.2 * Math.max(1, 1.15 / camera.aspect);
    camera.updateProjectionMatrix();
    px = h * dpr;
  }
  function tick(dt, draw) {
    now += dt; wall += dt;
    let values = null;
    if (shown && scenes.has(shown.id)) {
      const scene = scenes.get(shown.id);
      if (shown.held == null) shown.t += dt;
      const t = shown.held == null ? shown.t : shown.held, when = { left: shown.left, words: shown.words, calm: reduced };
      const fr = frameAt(scene, t, when);
      if (fr.frame !== shown.frame) { shown.frame = fr.frame; arrangeTo(shown.id, fr.frame, fr.over || 2.4); }
      values = scoreAt(scene, t, when).layers;
    }
    roles.forEach((r) => {
      const u = r.mat.uniforms, v = r.id && values ? values[r.id] : null;
      u.uNow.value = now; u.uTime.value = wall; u.uPx.value = px; u.uVoice.value = voice; u.uProgress.value = shown && shown.progress != null ? shown.progress : shown ? Math.min(1, shown.t / 6) : 0;
      if (!v) { u.uPhase.value = wall; return; }
      u.uPhase.value = v.phase; u.uAlpha.value = v.alpha; u.uSize.value = v.size; u.uDensity.value = v.density; u.uColor.value.setRGB(v.colour[0], v.colour[1], v.colour[2]);
      r.names.forEach((k) => { u[UNI[k] || 'K_' + k].value = v.knobs[k]; });
    });
    if (draw !== false) renderer.render(world, camera);
  }
  let last = performance.now();
  function loop(t) { if (dead) return; const dt = Math.min(0.1, (t - last) / 1000); last = t; tick(dt); requestAnimationFrame(loop); }
  const onResize = () => resize();
  window.addEventListener('resize', onResize);
  const onPointer = (e) => { pointer.set((e.clientX / window.innerWidth - 0.5) * 2, -(e.clientY / window.innerHeight - 0.5) * 2); };
  window.addEventListener('pointermove', onPointer);
  resize(); arrangeTo(null, null, 0.01);
  if (opts.run !== false) requestAnimationFrame(loop);

  return {
    /** Gives the stage a scene to keep, under an id. Giving the id again replaces it; if it is the one showing, the particles go to it as it now is. */
    load(id, scene) {
      scenes.set(String(id), scene);
      if (shown && shown.id === String(id)) { shown.frame = frameAt(scene, shown.t, { left: shown.left, calm: reduced }).frame; arrangeTo(shown.id, shown.frame, 1.6); }
    },
    unload(id) { scenes.delete(String(id)); problems.delete(String(id)); if (shown && shown.id === String(id)) this.show(null); },
    /** Shows a scene: the particles travel to it from wherever they are. With null, they go back to the background. Its clock starts at 0. */
    show(id, how) {
      const over = how && typeof how.over === 'number' ? how.over : 2.4;
      if (id == null || !scenes.has(String(id))) { if (shown) { shown = null; arrangeTo(null, null, over); } return; }
      if (shown && shown.id === String(id)) return;
      shown = { id: String(id), t: 0, left: null, held: null, words: null, progress: null, frame: frameAt(scenes.get(String(id)), 0, { calm: reduced }).frame };
      arrangeTo(shown.id, shown.frame, over);
    },
    /** The scene that is showing, or null. */
    showing() { return shown ? shown.id : null; },
    /** Holds the showing scene at an exact moment on its own clock (for a page being read aloud, or a scrubber). With no time, lets it run again. */
    setTime(t, left) { if (!shown) return; if (t === undefined) { if (shown.held != null) shown.t = shown.held; shown.held = null; return; } shown.held = Math.max(0, t); shown.left = left == null ? null : left; },
    setWords(times) { if (shown) shown.words = times; },
    setProgress(x) { if (shown) shown.progress = x; },
    setVoice(x) { voice = Math.max(0, Math.min(1, x)); },
    /** Written behaviours of a scene that did not compile on this device, and so are not running. */
    problems(id) { return (problems.get(String(id)) || []).slice(); },
    /** Moves everything on by dt seconds and draws it. For a host that keeps time itself (create the stage with run: false). */
    tick,
    resize,
    /** How many particles there are, and how many are in the scene that is showing. */
    census() { let inScene = 0; for (let i = 0; i < pool.count; i++) if (pool.role[i] !== BACKGROUND) inScene++; return { all: pool.count, inScene }; },
    destroy() { dead = true; window.removeEventListener('resize', onResize); window.removeEventListener('pointermove', onPointer); roles.forEach((r) => { r.mesh.geometry.dispose(); r.mat.dispose(); }); renderer.dispose(); if (renderer.forceContextLoss) renderer.forceContextLoss(); },
  };
}

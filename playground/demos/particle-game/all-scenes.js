'use strict';
/* ============================================================
   EVERY SCENE, GATHERED IN ONE PLACE

   Scenes are written in several files, by hand or by an AI. This
   file is the only place they are joined up. It makes two things:

     ALL     the universe: every colour any scene asks for
     SCENES  every scene, by the name shown in the list

   A scene here is { shapes, view or camera, and for a story:
   poses, every }. Nothing in this file touches the page, so the
   check in tools/check.js can run it too.
   ============================================================ */

const ALL = {
  ...UNIVERSE,
  ...sceneFile.universe(SCENE_FILE),
  ...DOODLE_MODELS.particles,
  ...YIN_YANG.particles,
};

// One scene, from plain data, onto the list.
function add(name, scene, extra) {
  SCENES[name] = { shapes: sceneFile.shapes(scene), view: [0, 0.05], ...extra };
}

// MODELS. A scene may say where a model stands ("stand") or flies ("fly"). The model's dots are put there:
// scaled to the height asked, turned about the upright, and set down on its foot.
function withModels(scene) {
  const shapes = [...scene.shapes], models = DOODLE_MODELS.models;
  for (const t of scene.stand || []) {
    const model = models[t.model], [fx, fy, fz] = t.foot, tall = t.height;
    const c = Math.cos(t.turn || 0), s = Math.sin(t.turn || 0);
    const dots = model.dots.map(d => [fx + (d[0] * c - d[2] * s) * tall, fy - (0.5 - d[1]) * tall, fz + (d[0] * s + d[2] * c) * tall, d[3]]);
    shapes.push({ id: t.id, label: t.label, density: t.density ?? 1, particles: model.particles, dots });
  }
  for (const t of scene.fly || []) {
    const model = models[t.model], last = t.path.length - 1, f = Math.min(0.999, Math.max(0, t.start || 0)) * last, i = Math.floor(f);
    const a = t.path[i], b = t.path[i + 1], at = a.map((v, c) => v + (b[c] - v) * (f - i)), way = Math.sign(b[0] - a[0]) || 1;
    const dots = model.dots.map(d => [at[0] + way * d[0] * t.span, at[1] + d[1] * t.span, at[2] + d[2] * t.span, d[3]]);
    shapes.push({ id: t.id, label: t.label, density: 1, particles: model.particles, dots, arrow: { path: t.path, speed: t.speed } });
  }
  return { shapes };
}

// THE HARE. Two readings of one picture say only where the hare stands. The hare's dots, from a 3D model, are moved there.
function withHare(scene) {
  const hare = PICTURE_SCENE_HARE.shapes.find(s => s.id === 'hare');
  const ys = hare.dots.map(d => d[1]), foot = Math.max(...ys), scale = scene.hare.height / (foot - Math.min(...ys)), [fx, fy, fz] = scene.hare.foot;
  const dots = hare.dots.map(d => [fx + (d[0] + 0.06) * scale, fy - (foot - d[1]) * scale, fz + d[2] * scale, d[3]]);
  return { shapes: [...scene.shapes, { ...hare, dots }] };
}

// --- Scenes written out as data from the coded ones, to compare with them ---
for (const scene of Object.values(SCENE_FILE.scenes)) add(scene.label + ' · from a file', scene, { view: scene.view });

// --- One picture, read by an AI four ways ---
add(PICTURE_SCENE.label + ' · by an AI, from a picture', PICTURE_SCENE, { view: [0, 0.09] });
add(PICTURE_SCENE_HARE.label + ' · AI layout, hare from a 3D model', PICTURE_SCENE_HARE, { view: [0, 0.09] });
add(PICTURE_SCENE_2.label + ' · AI reading of the picture, hare from a 3D model', withHare(PICTURE_SCENE_2), { view: [0, 0.09] });
add(PICTURE_SCENE_3.label + ' · AI reading, subject sized', withHare(PICTURE_SCENE_3), { view: [0, 0.09] });

// --- A doodle, read by an AI, with people from 3D models ---
add('The two people alone · from a doodle', { shapes: withModels(DOODLE_SCENE).shapes.slice(DOODLE_SCENE.shapes.length) });
add(DOODLE_SCENE.label + ' · from a doodle', withModels(DOODLE_SCENE));

// --- Written by hand ---
add(WALK_SCENE.label, WALK_SCENE, { view: [0.25, 0.08] });
add(TWO_PEOPLE_SCENE.label, withModels(TWO_PEOPLE_SCENE), { view: [0.35, 0.08] });
add('Two people, and what comes out of the sphere they share',
  withModels({ ...TWO_PEOPLE_SCENE, shapes: [...TWO_PEOPLE_SCENE.shapes, ...EXPERIMENTS.shared] }),
  { view: null, camera: [{ yaw: 0.35, pitch: 0.08, hold: 6 }, { yaw: 0.15, pitch: 0.03, at: [0, -0.3, 0.5], zoom: 1.7, hold: 14 }] });      // the whole scene, then in close on the notes
add(BRANCHING.label, BRANCHING, { view: [0, 0.04] });
add(GOLDEN_THREAD.label, GOLDEN_THREAD, { view: [0, 0.04] });
add(YIN_YANG.label, YIN_YANG, { view: [0, 0] });
add(SWING_SCENES.still.label, SWING_SCENES.still, { view: [0.9, 0.15] });
add(SWING_SCENES.flying.label, SWING_SCENES.flying);
for (const [label, shapes] of Object.entries(EXPERIMENTS.scenes)) add(label, { shapes });

// --- Stories. A story is scenes shown one after another; each change is an ordinary change of scene. ---
for (const [label, story] of Object.entries(EXPERIMENTS.stories)) {
  const poses = story.scenes.map(sc => typeof sc === 'string' ? SCENES[sc] : { shapes: sceneFile.shapes({ shapes: sc }) });
  SCENES[label + ' · a story'] = { shapes: poses[0].shapes, poses, every: story.every, view: [0, 0.05] };
}

// --- A story in which two people stay while the world changes round them. Their shapes have the same ids in every
//     scene, so they keep their particles through each change. ---
{
  const people = withModels({ shapes: [], stand: TWO_PEOPLE_SCENE.stand }).shapes;
  const spheres = TWO_PEOPLE_SCENE.shapes, notes = EXPERIMENTS.shared;
  const winter = EXPERIMENTS.scenes['Snow falling on a cabin in the woods'].filter(s => /^(drift|snow|pine_)/.test(s.id));
  const pose = (shapes, view) => ({ shapes: sceneFile.shapes({ shapes }), view });
  const poses = [
    pose(people, [0.35, 0.08]),
    pose([...spheres, ...people], [0.35, 0.08]),
    pose([...spheres, ...notes, ...people], [0.2, 0.05]),
    pose([...winter, ...people], [0.3, 0.08]),
  ];
  SCENES['Two people stay while the world changes · a story'] = { ...poses[0], poses, every: 9 };
}

// --- Changes of scene. Three scenes, and a story that goes through them. What becomes what is decided by ids alone. ---
{
  const made = t => ({ shapes: sceneFile.shapes(t), view: t.view, camera: t.camera });
  const river = made(TRANSITIONS.river), ocean = made(TRANSITIONS.ocean), waves = made(TRANSITIONS.waves);
  SCENES[TRANSITIONS.boatInWater.label] = made(TRANSITIONS.boatInWater);
  SCENES[TRANSITIONS.river.label] = river; SCENES[TRANSITIONS.ocean.label] = ocean; SCENES[TRANSITIONS.waves.label] = waves;
  const open = made(TRANSITIONS.open), allWaves = made(TRANSITIONS.allWaves);
  SCENES[TRANSITIONS.open.label] = open; SCENES[TRANSITIONS.allWaves.label] = allWaves;
  SCENES['A boat on a river goes out to the ocean, and all of it becomes waves · a story'] = { ...river, poses: [river, open, allWaves], every: 12 };
  SCENES['A river becomes an ocean, a boat a surfboard, then a wave · a story'] = { ...river, poses: [river, ocean, waves], every: 12 };
}

// --- The cabin in the snow: the whole clearing, then in toward the lit windows, then up with the smoke ---
SCENES['Snow falling on a cabin in the woods'].camera = [
  { yaw: 0.45, pitch: 0.1, hold: 9 },
  { yaw: 0.3, pitch: 0.07, at: [0.1, 0.28, 0.9], zoom: 1.45, hold: 10 },
  { yaw: 0.55, pitch: -0.02, at: [0.3, -0.15, 1.1], zoom: 1.2, hold: 7 },
];

// --- The spiral, with a camera that moves: from the side, up over the top, in close, out along an arm, and back out wide ---
SCENES['Spiral'].camera = [
  { yaw: 0.6, pitch: 0.18, hold: 5 },
  { yaw: 0.2, pitch: 1.3, zoom: 1.25, hold: 7 },
  { yaw: -0.6, pitch: 0.75, at: [0, 0.1, 0], zoom: 2.4, hold: 6 },
  { yaw: -1.6, pitch: 0.3, at: [0.55, 0, 0.2], zoom: 1.8, hold: 6 },
  { yaw: -2.4, pitch: 0.12, zoom: 0.8, hold: 5 },
];

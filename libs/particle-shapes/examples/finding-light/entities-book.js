/* ============================================================
   FINDING LIGHT — ENTITIES + PAINT LAYER SHOWCASE BOOK
   Clean 3-layer architecture with real composable Engine & Paint Layer knobs:
     Layer 1 (entities.js):    Spheres / CircleDots + pairwise snapping + multi-Thread rules
     Layer 2 (paint-layer.js): Knobs for how to paint any shape (preset, centerDotAlpha, dabScale)
     Layer 3 (particle-shapes): GPU 60 FPS brushstrokes & Starry Wind transitions

   4 Living Scenes:
     1. two meeting            — Two counter-rotating 3D spheres (Yellow + Blue -> Emerald core)
                                 + Golden thread (outer spheres, optional centerAnchor knob)
                                 + Emerald-green thread emerging right through the shared center!
     2. flower of life (3D)    — 19 translucent 3D spheres stacked in depth (Metatron-style),
                                 gently turning & breathing alive + random loopy golden thread
                                 + optional single-particle center dot knob (default 0 = hidden)
     3. floating orbs & thread — 16 floating rippling orbs + random loopy C2 thread in lock-step
     4. paint layer (3D)       — Rotating 3D Cube + 3D Sphere + graceful framing infinity thread
   ============================================================ */
import {
  W, H, TAU, makeRng, clamp, lerp, PAINT_PRESETS,
  paintSky, paintSphereCluster3D, paintOverlapGlows,
  paintRipples, paintSphere, paintCube3D
} from './paint-layer.js';
import {
  toArrow, toSceneAt, buildSnappedFlowerOfLife
} from './entities.js';

const BASE_SIZE = 1.08;
const GOLD_THREAD_PALETTE = ['#d28a1a', '#f2be36', '#fde068', '#fff4b8', '#ffffff'];
const EMERALD_THREAD_PALETTE = ['#168268', '#34c496', '#7cf0be', '#d6ffea', '#ffffff'];
const AQUA_THREAD_PALETTE = ['#2c96b8', '#5cd0e8', '#a8f2fa', '#e8fdfd', '#ffffff'];

export function createEntitiesBook(options = {}) {
  const {
    paintPreset = 'oil',
    centerDotAlpha = 0.0,   // Single-particle center dot opacity (0 = completely hidden by default!)
    loopStrength = 1.0,     // How big & playful the random thread loops are (0..1.5)
    centerAnchor = false,   // Two Meeting knob: false -> gold skips center (emerald takes center); true -> gold weaves center too
    threadSeed = 517        // Reseedable random loopy thread route!
  } = typeof options === 'string' ? { paintPreset: options } : options;

  const knobs = { preset: paintPreset, centerDotAlpha };
  const preset = PAINT_PRESETS[paintPreset] || PAINT_PRESETS.oil;
  const cx = W * 0.50, cy = H * 0.46;
  const pt = (px, py, z = 0) => [...toSceneAt(px, py, BASE_SIZE), z];

  const threadSpec = ({
    palette = GOLD_THREAD_PALETTE,
    width = 0.0018,
    speed = 0.024,
    shimmer = 0.66,
    dotMin = 0.11,
    dotMax = 0.18,
    alphaMin = 0.62,
    alphaMax = 1.0
  } = {}) => ({
    palette,
    width: +(width * (0.75 + 0.25 * preset.dabScale)).toFixed(5),
    speed,
    shimmer: clamp(shimmer * (0.7 + 0.7 * preset.shimmer), 0.15, 1.0),
    loop: true,
    dotMin: +(dotMin * preset.dabScale).toFixed(4),
    dotMax: +(dotMax * preset.dabScale).toFixed(4),
    alphaMin: +(alphaMin * preset.opacity).toFixed(3),
    alphaMax: +(alphaMax * preset.opacity).toFixed(3)
  });

  // --------------------------------------------------------------------------
  // SCENE 1 ENTITIES: Two Counter-Rotating 3D Spheres (Yellow + Blue -> Emerald Heart!)
  //   - Golden Thread: native Thread following the two spheres (+ optional centerAnchor figure-8)
  //   - Emerald Thread (Yellow + Blue = Green!): native Thread sweeping through the shared center
  // --------------------------------------------------------------------------
  const goldFollowsTwo = centerAnchor
    ? [
        'two_sphere_yellow',
        { of: 'two_sphere_yellow', offset: [-0.070, -0.148, 0] },
        { of: 'two_emerald_core',  offset: [-0.055, -0.156, 0] },
        'two_emerald_core',
        { of: 'two_emerald_core',  offset: [ 0.055,  0.156, 0] },
        { of: 'two_sphere_blue',   offset: [ 0.070,  0.148, 0] },
        'two_sphere_blue',
        { of: 'two_sphere_blue',   offset: [ 0.070, -0.148, 0] },
        { of: 'two_emerald_core',  offset: [ 0.055, -0.156, 0] },
        'two_emerald_core',
        { of: 'two_emerald_core',  offset: [-0.055,  0.156, 0] },
        { of: 'two_sphere_yellow', offset: [-0.070,  0.148, 0] }
      ]
    : [
        'two_sphere_yellow',
        { of: 'two_sphere_yellow', offset: [ 0.034, -0.131, 0] },
        { of: 'two_emerald_core',  offset: [ 0.000, -0.185, 0] },
        { of: 'two_sphere_blue',   offset: [-0.034, -0.131, 0] },
        'two_sphere_blue',
        { of: 'two_sphere_blue',   offset: [-0.034,  0.131, 0] },
        { of: 'two_emerald_core',  offset: [ 0.000,  0.185, 0] },
        { of: 'two_sphere_yellow', offset: [ 0.034,  0.131, 0] }
      ];

  const centerFollowsTwo = [
    'two_emerald_core',
    { of: 'two_emerald_core', offset: [ 0.050, -0.122, 0] },
    { of: 'two_emerald_core', offset: [ 0.098, -0.224, 0] },
    { of: 'two_emerald_core', offset: [-0.015, -0.268, 0] },
    { of: 'two_emerald_core', offset: [-0.102, -0.190, 0] },
    { of: 'two_emerald_core', offset: [-0.040, -0.082, 0] },
    'two_emerald_core',
    { of: 'two_emerald_core', offset: [-0.050,  0.122, 0] },
    { of: 'two_emerald_core', offset: [-0.098,  0.224, 0] },
    { of: 'two_emerald_core', offset: [ 0.015,  0.268, 0] },
    { of: 'two_emerald_core', offset: [ 0.102,  0.190, 0] },
    { of: 'two_emerald_core', offset: [ 0.040,  0.082, 0] }
  ];

  // --------------------------------------------------------------------------
  // SCENE 2 ENTITIES: 3D Stacked Flower of Life / Metatron Spheres (ALIVE!)
  //   19 translucent 3D Fresnel-lit spheres stacked in Z depth + ONE native momentum-driven
  //   steering Thread (`curve.kind = 'steer'`) gliding openly through ~9 chosen spheres
  // --------------------------------------------------------------------------
  const flower = buildSnappedFlowerOfLife({ cx, cy, r: 88, generations: 2, stack3D: true });
  const folSeedRand = makeRng(threadSeed + 71);
  const innerSpheres = flower.circles.filter(c => c.ring === 1);
  const outerSpheres = flower.circles.filter(c => c.ring === 2);
  const folAnchors = [
    flower.circles[0].sockets.center(),
    ...innerSpheres.filter((_, i) => i % 2 === (threadSeed % 2)).map(c => c.sockets.center()),
    ...outerSpheres.filter((_, i) => i % 2 === ((threadSeed + 1) % 2)).slice(0, 5).map(c => c.sockets.center())
  ];
  // Add a gentle wide perimeter breeze point so the ribbon can soar outside the crystal and swoop back in
  const breezeAng = folSeedRand() * TAU;
  folAnchors.push([cx + Math.cos(breezeAng) * 305, cy + Math.sin(breezeAng) * 265]);
  const folWaypoints = folAnchors.map(p => pt(p[0], p[1], 0));

  // --------------------------------------------------------------------------
  // SCENE 3 ENTITIES: 14 Independently Floating Glowing 3D Spheres + Live 3D Threads!
  //   Each sphere is its own first-class 3D actor with independent XYZ floating drift,
  //   while TWO live Thread entities (golden + aqua-pearl) continuously solve 3D C2
  //   splines right through every sphere's moving 3D (x, y, z) center!
  // --------------------------------------------------------------------------
  const rand = makeRng(333);
  const floatSpheres = [];
  const sphereCount = 14;
  for (let i = 0; i < sphereCount; i++) {
    const f = i / sphereCount;
    const ang = f * TAU * 2.0 + 0.35;
    const rad = lerp(95, 310, (i % 5) / 4) * lerp(0.88, 1.12, rand());
    const x = cx + Math.cos(ang) * rad;
    const y = cy + Math.sin(ang) * rad * 0.78 + lerp(-40, 40, rand());
    const depth = +((Math.sin(ang * 1.5 + i * 0.8) * 0.16 + (rand() - 0.5) * 0.06)).toFixed(4);
    const r = lerp(26, 36, rand());
    // Two independent orthogonal 3D XYZ floating drifts per sphere (Lissajous float!)
    const a1 = rand() * TAU;
    const amp1 = lerp(0.035, 0.065, rand());
    const dz1 = lerp(-0.075, 0.075, rand());
    const d1 = +(lerp(4.6, 8.2, rand())).toFixed(2);
    const a2 = a1 + Math.PI * 0.5 + (rand() - 0.5) * 0.5;
    const amp2 = lerp(0.028, 0.052, rand());
    const dz2 = lerp(-0.060, 0.060, rand());
    const d2 = +(lerp(6.2, 10.6, rand())).toFixed(2);
    floatSpheres.push({
      id: `fl_sp_${i + 1}`,
      x, y, depth, r, ci: i % 6,
      effects: [
        { move: [+(Math.cos(a1) * amp1).toFixed(4), +(Math.sin(a1) * amp1).toFixed(4), +dz1.toFixed(4)], duration: d1, returns: true },
        { move: [+(Math.cos(a2) * amp2).toFixed(4), +(Math.sin(a2) * amp2).toFixed(4), +dz2.toFixed(4)], duration: d2, returns: true }
      ]
    });
  }
  const floatOrder = floatSpheres.map(s => s.id);
  const floatCrossOrder = floatSpheres.filter((_, i) => i % 2 === 0).reverse().map(s => s.id);

  // --------------------------------------------------------------------------
  // SCENE 4 ENTITIES: Paint Layer Showcase (3D Cube + 3D Sphere + Graceful Framing Ribbon)
  //   Native Thread framed directly around the cube and sphere via relative offsets + center waypoints!
  // --------------------------------------------------------------------------
  const showcaseFollows = [
    [0, -0.030, 0],
    { of: 'sphere', offset: [-0.068, -0.195, 0] },
    { of: 'sphere', offset: [ 0.108, -0.175, 0] },
    { of: 'sphere', offset: [ 0.168,  0.000, 0] },
    { of: 'sphere', offset: [ 0.108,  0.175, 0] },
    { of: 'sphere', offset: [-0.068,  0.195, 0] },
    [0, -0.030, 0],
    { of: 'cube',   offset: [ 0.068, -0.195, 0] },
    { of: 'cube',   offset: [-0.118, -0.175, 0] },
    { of: 'cube',   offset: [-0.178,  0.000, 0] },
    { of: 'cube',   offset: [-0.118,  0.175, 0] },
    { of: 'cube',   offset: [ 0.068,  0.195, 0] }
  ];

  // --------------------------------------------------------------------------
  // PAINT LAYER: Paint every Entity using the current Paint Layer knobs!
  // --------------------------------------------------------------------------
  const paintings = {
    'ent.sky': paintSky('ent.sky', { seed: 101, count: 9200 }, knobs),

    // Scene 1: Two 3D Spheres (Yellow + Blue) + Emerald Shared Core (centered at canvas middle so its actor `at` IS the exact geometric shared center!)
    'ent.two_sphere_yellow': paintSphere('ent.two_sphere_yellow', {
      dots: 8400, seed: 141, swirlBands: 5.0, vortexCount: 3
    }, { ...knobs, palette: ['#442208', '#8e4810', '#d2801a', '#f2b830', '#fae06c', '#fff6bc', '#ffffff'] }),
    'ent.two_sphere_blue': paintSphere('ent.two_sphere_blue', {
      dots: 8400, seed: 142, swirlBands: 5.2, vortexCount: 3
    }, { ...knobs, palette: ['#071630', '#0e3262', '#1d5a9e', '#3a8ad4', '#72bef2', '#bce4ff', '#f0faff'] }),
    'ent.two_emerald_core': paintOverlapGlows('ent.two_emerald_core', [
      { x: W * 0.5, y: H * 0.5, rx: 76, ry: 152, angle: 0 }
    ], { seed: 145, z: -20, dotsPerOverlap: 2800 }, {
      ...knobs,
      palette: ['#0c4e46', '#1c8c72', '#44d09c', '#98f4c4', '#ecfff2']
    }),

    // Scene 2: 3D Stacked Flower of Life / Metatron Spheres (ALIVE!)
    'ent.fol_spheres_3d': paintSphereCluster3D('ent.fol_spheres_3d', flower.circles, {
      seed: 241, dotsPerSphere: 720, translucency: 0.68, centerDotAlpha
    }, knobs),
    'ent.fol_glow': paintOverlapGlows('ent.fol_glow', flower.overlaps.slice(0, 24), {
      seed: 245, z: 0, dotsPerOverlap: 130
    }, knobs),
    'ent.pond_ripple': paintRipples('ent.pond_ripple', {
      rings: 5, innerFrac: 0.24, travelFrac: 0.23, dotsPerRing: 600, sizePx: 1024, seed: 255, wobblePx: 3.0
    }, knobs),

    // Scene 3: 6 reusable glowing 3D sphere prototypes (each of the 14 orbs floats independently in XYZ!)
    ...Object.fromEntries(Array.from({ length: 6 }, (_, ci) => [
      `ent.float_sphere_${ci}`,
      paintSphereCluster3D(`ent.float_sphere_${ci}`, [{ x: 128, y: 128, z: 0, r: 72, ci }], {
        seed: 321 + ci * 19, sizePx: 256, dotsPerSphere: 820, translucency: 0.90, glow: 0.78, centerDotAlpha
      }, knobs)
    ])),

    // Scene 4: Paint Layer Showcase (3D Cube + 3D Sphere)
    'ent.cube': paintCube3D('ent.cube', { dots: 8600, seed: 421, halfPx: 265 }, knobs),
    'ent.sphere': paintSphere('ent.sphere', { dots: 8600, seed: 425, swirlBands: 5.2, vortexCount: 3 }, knobs)
  };

  const floatSphereEntities = Object.fromEntries(Array.from({ length: 6 }, (_, ci) => [
    `float_sphere_${ci}`,
    {
      label: `floating 3D sphere ${ci + 1}`,
      dots: 780,
      brush: 0.14,
      varies: 0.70,
      forms: {
        drifting: {
          painting: `ent.float_sphere_${ci}`,
          spin: { duration: 14 + ci * 2.4, axis: [0.24, 1.0, 0.14], reverse: ci % 2 === 1 },
          flows: [{ kind: 'pulse', far: 0.024, duration: 6.2 + ci * 0.5, waves: 1.8 }]
        }
      }
    }
  ]));
  const floatSphereHolds = Object.fromEntries(floatSpheres.map(sp => [
    sp.id,
    {
      of: `float_sphere_${sp.ci}`,
      as: 'drifting',
      at: toSceneAt(sp.x, sp.y, BASE_SIZE),
      size: +((sp.r / 0.28125 / W) * BASE_SIZE).toFixed(4),
      depth: sp.depth,
      effects: sp.effects
    }
  ]));

  const base = { at: [0, 0], size: BASE_SIZE };

  const book = {
    title: 'Finding Light — Entities & Paint Layer',
    evenDots: true,
    changes: {
      winding: {
        duration: 4.2, river: 'wind', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      swirl: {
        duration: 4.2, river: 'swirl', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      morph: {
        duration: 2.4, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
        paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 }
      }
    },
    change: 'winding',
    entities: {
      sky: {
        label: 'the starry sky',
        dots: 9200,
        brush: 0.70,
        forms: {
          night: {
            painting: 'ent.sky',
            arrows: [
              { swirl: { at: toArrow(W * 0.20, H * 0.24), size: 0.18, turns: 1.5 }, speed: 0.0065, reach: 0.08 },
              { swirl: { at: toArrow(W * 0.80, H * 0.22), size: 0.18, turns: 1.5 }, speed: 0.0065, reach: 0.08 }
            ]
          }
        }
      },

      // Scene 1: Two 3D Spheres (Yellow + Blue -> Emerald) + Dual Native Threads!
      two_sphere_yellow: {
        label: 'the solar yellow 3D sphere',
        dots: 7200,
        brush: 0.14,
        forms: {
          turning: {
            painting: 'ent.two_sphere_yellow',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 18, axis: [0.14, 1.0, 0.08] },
            flows: [{ kind: 'pulse', far: 0.024, duration: 6.2, waves: 2.4 }]
          }
        }
      },
      two_sphere_blue: {
        label: 'the celestial blue 3D sphere',
        dots: 7200,
        brush: 0.14,
        forms: {
          turning: {
            painting: 'ent.two_sphere_blue',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 22, reverse: true, axis: [-0.12, 1.0, 0.06] },
            flows: [
              { kind: 'pulse', far: 0.026, duration: 6.8, waves: 2.4 },
              { kind: 'curl', far: 0.004, duration: 9.0, grain: 1.5, gust: 0.10 }
            ]
          }
        }
      },
      two_emerald_core: {
        label: 'the shared emerald overlap core',
        dots: 3000,
        brush: 0.18,
        forms: {
          glowing: {
            painting: 'ent.two_emerald_core',
            flows: [
              { kind: 'pulse', far: 0.048, duration: 5.2, waves: 2.6 },
              { kind: 'curl', far: 0.005, duration: 8.0, grain: 1.8, gust: 0.14 }
            ]
          }
        }
      },
      two_gold_thread: {
        label: 'the golden thread uniting both spheres',
        dots: 4000,
        brush: 0.24,
        forms: {
          weaving: {
            thread: threadSpec({ palette: GOLD_THREAD_PALETTE, width: 0.0018, speed: 0.028 })
          }
        }
      },
      two_center_thread: {
        label: 'the emerald thread emerging through the center',
        dots: 3800,
        brush: 0.24,
        forms: {
          weaving: {
            thread: threadSpec({ palette: EMERALD_THREAD_PALETTE, width: 0.0018, speed: -0.030 })
          }
        }
      },

      // Scene 2: 3D Stacked Flower of Life / Metatron Spheres (ALIVE!) + Native Steered Thread
      fol_spheres_3d: {
        label: 'the 19 stacked 3D Flower of Life spheres',
        dots: 11800,
        brush: 0.12,
        forms: {
          turning: {
            painting: 'ent.fol_spheres_3d',
            spin: { duration: 24, axis: [0.18, 1.0, 0.08] },
            flows: [
              { kind: 'pulse', far: 0.032, duration: 6.4, waves: 2.6 },
              { kind: 'curl', far: 0.006, duration: 9.5, grain: 1.4, gust: 0.12 }
            ]
          }
        }
      },
      fol_glow: {
        label: 'the shared intersection hearts',
        dots: 2600,
        brush: 0.16,
        forms: {
          glowing: {
            painting: 'ent.fol_glow',
            spin: { duration: 24, axis: [0.18, 1.0, 0.08] },
            flows: [{ kind: 'pulse', far: 0.040, duration: 5.8, waves: 2.4 }]
          }
        }
      },
      fol_thread: {
        label: 'the random loopy golden thread',
        dots: 5600,
        brush: 0.22,
        forms: {
          weaving: {
            thread: threadSpec({ palette: GOLD_THREAD_PALETTE, width: 0.0018, speed: 0.022 })
          }
        }
      },
      pond_ripple: {
        label: 'the expanding ripples',
        dots: 2800,
        brush: 0.06,
        forms: {
          rippling: {
            painting: 'ent.pond_ripple',
            runs: { radial: true, by: [0.23, 0.24], speed: 0.026 }
          }
        }
      },

      // Scene 3: 14 Independently Floating Glowing 3D Spheres + Live-Following 3D Golden & Aqua Threads!
      ...floatSphereEntities,
      float_thread_3d: {
        label: 'the live 3D golden connecting thread',
        dots: 6200,
        brush: 0.24,
        forms: {
          connecting: {
            thread: threadSpec({ palette: GOLD_THREAD_PALETTE, width: 0.0018, speed: 0.022, shimmer: 0.68 })
          }
        }
      },
      float_cross_thread_3d: {
        label: 'the live 3D aqua-pearl connecting thread',
        dots: 3400,
        brush: 0.22,
        forms: {
          connecting: {
            thread: threadSpec({
              palette: AQUA_THREAD_PALETTE,
              width: 0.0016,
              speed: -0.018,
              shimmer: 0.65,
              dotMin: 0.10,
              dotMax: 0.16,
              alphaMin: 0.56,
              alphaMax: 0.98
            })
          }
        }
      },

      // Scene 4: Paint Layer Showcase (3D Cube + 3D Sphere + Graceful Framing Infinity Ribbon)
      cube: {
        label: 'the 3D painted cube',
        dots: 7600,
        brush: 0.14,
        forms: {
          turning: {
            painting: 'ent.cube',
            spin: { duration: 16, axis: [0.38, 1.0, 0.22] },
            flows: [{ kind: 'pulse', far: 0.020, duration: 6.8, waves: 1.8 }]
          }
        }
      },
      sphere: {
        label: 'the 3D painted sphere',
        dots: 7600,
        brush: 0.14,
        forms: {
          turning: {
            painting: 'ent.sphere',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 18, reverse: true, axis: [-0.14, 1.0, 0.08] },
            flows: [{ kind: 'pulse', far: 0.024, duration: 6.4, waves: 2.4 }]
          }
        }
      },
      showcase_thread: {
        label: 'the framing infinity thread',
        dots: 4800,
        brush: 0.24,
        forms: {
          weaving: {
            thread: threadSpec({ palette: GOLD_THREAD_PALETTE, width: 0.0018, speed: 0.026 })
          }
        }
      }
    },
    scenes: [
      {
        name: 'two meeting',
        holds: {
          sky:               { as: 'night',   ...base, depth: 1.35 },
          two_sphere_yellow: { as: 'turning', at: [-0.115, -0.032], size: 0.31, depth: 0.04 },
          two_sphere_blue:   { as: 'turning', at: [ 0.115, -0.032], size: 0.31, depth: 0.04 },
          two_emerald_core:  { as: 'glowing', at: [0, -0.032], size: BASE_SIZE, depth: -0.06 },
          two_gold_thread: {
            as: 'weaving',
            follows: goldFollowsTwo,
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: threadSeed + 11 },
            depth: -0.14
          },
          two_center_thread: {
            as: 'weaving',
            follows: centerFollowsTwo,
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: threadSeed + 23 },
            depth: -0.14
          }
        }
      },
      {
        name: 'flower of life (3D)',
        holds: {
          sky:            { as: 'night',    ...base, depth: 1.35 },
          pond_ripple:    { as: 'rippling', at: toSceneAt(cx, cy, BASE_SIZE), size: 0.88, depth: 0.18 },
          fol_glow:       { as: 'glowing',  ...base, depth: 0.04 },
          fol_spheres_3d: { as: 'turning',  ...base, depth: -0.02 },
          fol_thread: {
            as: 'weaving',
            follows: folWaypoints,
            curve: {
              kind: 'steer',
              minRadius: 0.058,
              loops: clamp(loopStrength * 0.9, 0.05, 1.4),
              seed: threadSeed + 101
            },
            depth: -0.16
          }
        }
      },
      {
        name: 'floating spheres (XYZ)',
        holds: {
          sky: { as: 'night', ...base, depth: 1.35 },
          ...floatSphereHolds,
          float_thread_3d: {
            as: 'connecting',
            follows: floatOrder,
            curve: { kind: 'cubic', loops: clamp(loopStrength * 0.45, 0, 0.75), loopSize: 0.042, loopGap: 0.14, seed: threadSeed + 211 },
            depth: 0
          },
          float_cross_thread_3d: {
            as: 'connecting',
            follows: floatCrossOrder,
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.20, seed: threadSeed + 227 },
            depth: 0
          }
        }
      },
      {
        name: 'paint layer (3D)',
        holds: {
          sky:             { as: 'night',   ...base, depth: 1.35 },
          cube:            { as: 'turning', at: [-0.19, -0.03], size: 0.35, depth: 0.02 },
          sphere:          { as: 'turning', at: [ 0.20, -0.03], size: 0.30, depth: 0.02 },
          showcase_thread: {
            as: 'weaving',
            follows: showcaseFollows,
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: threadSeed + 307 },
            depth: -0.14
          }
        }
      }
    ]
  };

  const captions = [
    'Solar yellow and celestial blue 3D spheres meet to birth an emerald heart — a golden ring thread links the spheres while an emerald thread rises through the center.',
    'Nineteen translucent 3D spheres stacked in depth like a living Metatron crystal — turning gently as a random loopy golden thread dances through them.',
    'Fourteen luminous 3D spheres drifting through XYZ space — golden and aqua C2 threads connect them directly through every 3D center.',
    'The Paint Layer underneath: dial paint presets, center dot transparency, and thread loopiness live without changing entity behavior.'
  ];

  return {
    book,
    captions,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown entity painting: ' + name);
      return paintings[name];
    }
  };
}

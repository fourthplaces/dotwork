/* ============================================================
   THE PICTURE'S DEPTH PLANES: a pictureField painting cut into layers and seen by camera.js.

   layeredPicture(scene, spec) -> { frame(t, dotsOnly, mode), setStrokes, setBreeze, wind, ground, depths }
   With no spec.planes the scene itself comes back.

   spec.planes = [{ name, z, poly?, ridge?, roles? }], geometry in 320 x 240 (homes / 3).
   poly: a full polygon. ridge: [[x, y], ...], x increasing; the plane is everything below it
   (held level past its ends). roles: which kinds of mark. All that are given must agree; a plane
   with none covers the canvas. The last matching plane wins; z runs 0.45 (far) to 0 (near).
   Depth belongs to a mark's home, so a dab keeps it however far a current carries it.

   mode: 'parallax' (moving camera), 'still' (depth order only), 'layers' (still, tinted by depth).
   ============================================================ */
import { camera } from './camera.js';
import { lanterns } from './lanterns.js';
import { CLOUD, SKYBED, CLOUD_Z, BED_Z } from './picture-clouds.js';

const FAR = 0.45, NEAR = 0, OVERSCAN = 1.021, GUIDE_SCALE = 3, PERIOD = 20;
const WARM = [244, 126, 52], COOL = [58, 104, 232];

const inPoly = (poly, x, y) => {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if ((yi > y) !== (yj > y) && x < xi + ((y - yi) / (yj - yi)) * (xj - xi)) inside = !inside;
  }
  return inside;
};

const ridgeY = (ridge, x) => {
  const last = ridge.length - 1;
  if (x <= ridge[0][0]) return ridge[0][1];
  if (x >= ridge[last][0]) return ridge[last][1];
  let j = 1;
  while (x > ridge[j][0]) j++;
  const [x0, y0] = ridge[j - 1], [x1, y1] = ridge[j];
  return y0 + (y1 - y0) * ((x - x0) / (x1 - x0));
};

const covers = (p, x, y, role) =>
  (!p.roles || p.roles.includes(role)) &&
  (!p.poly || inPoly(p.poly, x, y)) &&
  (!p.ridge || y >= ridgeY(p.ridge, x));

/** each mark's depth, in the scene's own row order */
function depthsOf({ roles, homes }, planes) {
  const depths = new Float32Array(roles.length).fill(FAR);
  for (let i = 0; i < depths.length; i++) {
    const x = homes.x[i] / GUIDE_SCALE, y = homes.y[i] / GUIDE_SCALE;
    for (let j = planes.length - 1; j >= 0; j--)
      if (covers(planes[j], x, y, roles[i])) {
        depths[i] = Math.min(FAR, Math.max(NEAR, planes[j].z));
        break;
      }
  }
  return depths;
}

export function layeredPicture(scene, spec) {
  if (!spec?.planes?.length && !spec?.clouds && !spec?.lanterns && !scene.depth) return scene;
  const depths = depthsOf(scene, spec.planes ?? []), cam = camera({ duration: PERIOD });
  // (opt in: lanterns. The glade's soil steps back behind their grass; outlined trees stay put)
  const glade = spec.lanterns ? lanterns(scene, spec.lanterns, depths) : null;
  if (glade) {
    const ground = spec.lanterns.ground ?? 405,
      trees = (spec.planes ?? []).filter(p => p.poly || /tree|trunk/i.test(p.name));
    for (let i = 0; i < depths.length; i++) {
      const x = scene.homes.x[i], y = scene.homes.y[i];
      if (y >= ground && !trees.some(p => covers(p, x / GUIDE_SCALE, y / GUIDE_SCALE, scene.roles[i])))
        depths[i] = 0.36 - 0.04 * Math.min(1, (y - ground) / (720 - ground));
    }
  }
  // (the sky's own marks take their depth from what they are, never from where they started)
  if (spec.clouds) {
    const z = Math.min(FAR, Math.max(NEAR, spec.clouds.z ?? CLOUD_Z));
    for (let i = 0; i < depths.length; i++)
      if (scene.roles[i] === CLOUD) depths[i] = z;
      else if (scene.roles[i] === SKYBED) depths[i] = BED_Z;
  }
  // (last of all, any mark whose behaviour asks for a depth of its own; -1 asks for none)
  if (scene.depth)
    for (let i = 0; i < depths.length; i++)
      if (scene.depth[i] >= 0) depths[i] = Math.min(FAR, scene.depth[i]);
  // (what the camera is handed: the scene's own columns, but our depths)
  const src = {
    n: 0, places: 3, path: null, long: null, keys: null,
    now: { r: null, g: null, b: null, size: null, seen: null, here: null, z: depths },
  };

  function frame(t, dotsOnly = false, mode = 'parallax') {
    const f = scene.frame(t, dotsOnly), from = f.now, to = src.now;
    src.n = f.n; src.places = f.places; src.path = f.path; src.long = f.long; src.keys = f.keys;
    to.r = from.r; to.g = from.g; to.b = from.b;
    to.size = from.size; to.seen = from.seen; to.here = from.here;

    const moving = mode === 'parallax';
    cam.moving = moving;
    const out = cam.project(glade ? glade.frame(f, t, dotsOnly) : src, t), now = out.now, path = out.path, n = out.n;
    // (the camera carries no positions: made once, then written over)
    if (!now.x) {
      now.x = new Float32Array(now.z.length);
      now.y = new Float32Array(now.z.length);
      now.id = new Float32Array(now.z.length);
    }
    const stride = out.places * 2;
    // (a wider margin than the camera's own, so the near plane shows no bare edge)
    if (moving) {
      for (let q = 0; q < n * stride; q++) path[q] *= OVERSCAN;
      for (let i = 0; i < n; i++) {
        now.size[i] *= OVERSCAN;
        out.long[i] *= OVERSCAN;
      }
    }
    for (let i = 0; i < n; i++) {
      const head = (i + 1) * stride - 2;
      now.x[i] = path[head];
      now.y[i] = path[head + 1];
    }
    if (mode === 'layers')
      for (let i = 0; i < n; i++) {
        const u = now.z[i] / FAR;
        now.r[i] = WARM[0] + (COOL[0] - WARM[0]) * u;
        now.g[i] = WARM[1] + (COOL[1] - WARM[1]) * u;
        now.b[i] = WARM[2] + (COOL[2] - WARM[2]) * u;
      }
    return out;
  }

  return {
    frame,
    setStrokes: list => scene.setStrokes(list),
    setBreeze: amount => scene.setBreeze?.(amount),
    setCloudMode: mode => scene.setCloudMode?.(mode),
    wind:scene.wind,
    ground: scene.ground,
    depths,
  };
}

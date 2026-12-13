/* ============================================================
   MOIST AIR: a small 2D (x, height) convection model under the picture's cloud bank.

   Pure: no DOM, typed arrays allocated once, nothing allocated per step.
   It lives in the bank's co-moving frame: x is material (periodic, PERIOD page px), y is down.

   Scales: 1 page px = 5 m, 1 shown second = `pace` s of weather (default 12, where 1 m/s of air
   shows as 2.4 px/s).
   Assumed: flow is 2D and Boussinesq-like (density matters only in buoyancy), pressure and the
   environment are fixed profiles of height, and droplets ride the air without falling as rain.
   The grid is 104 columns of 50 m (10 px), down to 50 px under the lowest cloud home; lid and
   floor are solid, so every updraft is paid for by sinking air around it.

   Each step: velocity advects (semi-Lagrangian, staggered grid), is pushed by buoyancy
   g (T'/T0 + 0.61 qv' - ql), shear, breeze and drawn wind, then is made approximately
   divergence-free (a fixed number of pressure sweeps).
   Heat, vapour and droplets ride it; rising air cools (dry lapse less environmental lapse) and
   condenses or evaporates with latent heat.

   Artistic boundaries (the parts that are tuned, not physics):
   - SUPPLY: heat and water relax slowly toward the painted state. In the cloud this replenishes
     moisture (as if fed from below and behind the picture's plane); outside it is the drier
     surroundings taking cloud away again. So the bank neither rains out nor spreads for ever.
   - BUBBLES: pulsing warm patches in the dense cloud stand for unresolved thermals off the ground.
   - Drag, speed and water limits keep it bounded; the grid's own smearing is the turbulent mixing.

   Tuning: config.heat (0..2, default 1) scales the painted warmth and the bubbles' heating;
   config.pace (6..22, default 12) is simulated seconds per shown second.

   The weather, each independent of the others:
   - config.humidity (.45..0.98, default .72): relative humidity of the surrounding air.
   - config.lapse (1..9.5 K/km, default 6.5): how fast the surroundings cool with height.
   - config.shear (-4..4 m/s, default .9): wind speed at the top of the grid less that at its floor.
   - config.water (.25..1.8, default 1): scales the condensed water the cloud starts with (and is fed back to).
   - config.thermals (2..22, default 9): how many thermals fit across the bank.
   - config.inversion ([pageY, widthPx], default none): a stable layer centred at pageY, widthPx thick,
     where the lapse eases to -1 K/km, so that rising air loses its buoyancy there.
   ============================================================ */
import { CLOUD, PERIOD } from "./picture-clouds.js";

const NX = PERIOD / 10, DX = 10, METRES = 5, H = DX * METRES;
const PAD = (PERIOD - 960) / 2;
const G = 9.81, LV = 2.5e6, CP = 1004, RV = 461.5, T0 = 285;
const BASE_T = 288, ENV_LAPSE = 0.0065, DRY_LAPSE = 0.0098, HUMIDITY = 0.72;
const LIQUID = 1.1e-3, MAX_LIQUID = 4e-3, MAX_SPEED = 6, MAX_WARM = 4;
const DRAG = 90, COOLING = 180, SUPPLY = 240, HEAT = 0.028, SHEAR = 0.9;
const THERMALS = 9, INVERSION_LAPSE = -0.001;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const mod = (v, m) => ((v % m) + m) % m;

/** saturation specific humidity (kg/kg) over water, despite the name: Tetens, T in kelvin, p in pascals */
export function saturationMixing(T, p) {
  const es = 611.2 * Math.exp((17.67 * (T - 273.15)) / (T - 29.65));
  return (0.622 * es) / (p - 0.378 * es);
}

/** condense the excess over saturation, or evaporate what liquid there is; keeps qv + ql and cp T + LV qv */
export function saturationAdjustment(T, qv, ql, p, out = {}) {
  for (let n = 0; n < 3; n++) {
    const qs = saturationMixing(T, p);
    let dq = (qv - qs) / (1 + (LV * LV * qs) / (CP * RV * T * T));
    if (dq < -ql) dq = -ql;
    T += (LV / CP) * dq;
    qv -= dq;
    ql += dq;
  }
  out.T = T;
  out.qv = qv;
  out.ql = ql;
  return out;
}

/** bilinear, in array indices: periodic in x, held at the first and last rows */
function lerp(f, x, y, rows) {
  const x0 = Math.floor(x), fx = x - x0, i = mod(x0, NX), k = (i + 1) % NX;
  const cy = clamp(y, 0, rows - 1), j = Math.min(rows - 2, cy | 0), fy = cy - j, a = j * NX, b = a + NX;
  const top = f[a + i] + (f[a + k] - f[a + i]) * fx, low = f[b + i] + (f[b + k] - f[b + i]) * fx;
  return top + (low - top) * fy;
}

export function moistAir({ roles, x, y, count, config = {} }) {
  const heat = clamp(config.heat ?? 1, 0, 2), pace = clamp(config.pace ?? 12, 6, 22), SHOWN = pace / METRES;
  const humidity = clamp(config.humidity ?? HUMIDITY, 0.45, 0.98),
    lapse = config.lapse === undefined ? ENV_LAPSE : clamp(config.lapse, 1, 9.5) / 1000,
    windShear = clamp(config.shear ?? SHEAR, -4, 4),
    wetness = clamp(config.water ?? 1, 0.25, 1.8),
    thermals = Math.round(clamp(config.thermals ?? THERMALS, 2, 22));
  let deepest = -1;
  for (let n = 0; n < count; n++) if (roles[n] === CLOUD && y[n] > deepest) deepest = y[n];
  const NY = deepest < 0 ? 48 : clamp(Math.ceil((deepest + 50) / DX), 16, 80), N = NX * NY;

  // (the painted cloud's density: every home splatted onto the cells, then smoothed)
  let seed = new Float32Array(N), spare = new Float32Array(N);
  for (let n = 0; n < count; n++) {
    if (roles[n] !== CLOUD) continue;
    const gx = x[n] / DX - 0.5, gy = clamp(y[n] / DX - 0.5, 0, NY - 1),
      i = Math.floor(gx), j = Math.min(NY - 2, gy | 0), fx = gx - i, fy = gy - j;
    const l = mod(i, NX), r = (l + 1) % NX;
    seed[j * NX + l] += (1 - fx) * (1 - fy);
    seed[j * NX + r] += fx * (1 - fy);
    seed[j * NX + NX + l] += (1 - fx) * fy;
    seed[j * NX + NX + r] += fx * fy;
  }
  for (let pass = 0; pass < 2; pass++) {
    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        let sum = 0;
        for (let dj = -1; dj <= 1; dj++)
          for (let di = -1; di <= 1; di++) sum += seed[clamp(j + dj, 0, NY - 1) * NX + mod(i + di, NX)];
        spare[c] = sum / 9;
      }
    [seed, spare] = [spare, seed];
  }
  const filled = seed.filter(v => v > 1e-3).sort();
  const full = filled.length ? filled[(filled.length * 0.9) | 0] * 0.7 : 1;
  for (let c = 0; c < N; c++) seed[c] = Math.min(1, seed[c] / full);
  const cloudy = filled.length > 0;

  const pressure = new Float64Array(NY), envT = new Float64Array(NY), envQ = new Float64Array(NY);
  // (the stable layer is a raised-cosine dip in the lapse; envT takes its exact integral from the floor)
  const envLapse = new Float64Array(NY);
  const [layerY, layerWidth] = config.inversion ?? [];
  const layered = Number.isFinite(layerY) && Number.isFinite(layerWidth) && layerWidth > 0;
  const middle = layered ? (NY - layerY / DX) * H : 0, half = layered ? (layerWidth / 2) * METRES : 1;
  const within = z => clamp((z - middle) / half, -1, 1);
  const summed = z => 0.5 * half * (within(z) + 1 + Math.sin(Math.PI * within(z)) / Math.PI);
  for (let j = 0; j < NY; j++) {
    const z = (NY - j - 0.5) * H;
    envLapse[j] = lapse;
    envT[j] = BASE_T - lapse * z;
    if (layered) {
      envLapse[j] += (INVERSION_LAPSE - lapse) * 0.5 * (1 + Math.cos(Math.PI * within(z)));
      envT[j] += (lapse - INVERSION_LAPSE) * (summed(z) - summed(0));
    }
    pressure[j] = 1e5 * Math.exp(-z / 8400);
    envQ[j] = humidity * saturationMixing(envT[j], pressure[j]);
  }

  // u sits on left faces; v (positive down) on top faces, with a solid lid and floor
  let u = new Float32Array(N), v = new Float32Array(N + NX), u1 = new Float32Array(N), v1 = new Float32Array(N + NX);
  let T = new Float32Array(N), qv = new Float32Array(N), ql = new Float32Array(N);
  let T1 = new Float32Array(N), qv1 = new Float32Array(N), ql1 = new Float32Array(N);
  const p = new Float32Array(N), div = new Float32Array(N);
  const initial = new Float32Array(N), water = new Float32Array(N), adjusted = { T: 0, qv: 0, ql: 0 };
  let clock = 0;

  /** the thermals: whole wave numbers, so they join across the period */
  const bubble = (i, j, time) => {
    const a = (2 * Math.PI * i) / NX;
    const s = Math.sin(thermals * a +1.7 * Math.sin(4 * a) + 0.23 * j - time * 0.34) * (0.7 + 0.3 * Math.sin(5 * a + time * 0.11));
    return s > 0 ? s * s : 0;
  };

  function reset() {
    clock = 0;
    for (const f of [u, v, u1, v1, p, div]) f.fill(0);
    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        const s = seed[c], warm = heat * s * (1.2 * bubble(i, j, 0) - 0.2), wet = Math.min(1, s / 0.1);
        T[c] = warm;
        const qs = saturationMixing(envT[j] + warm, pressure[j]);
        qv[c] = envQ[j] + (qs - envQ[j]) * wet;
        ql[c] = (wetness * LIQUID * Math.max(0, s - 0.1)) / 0.9;
        initial[c] = ql[c];
        water[c] = qv[c] + ql[c];
      }
  }

  function force(dt, shown, drift, windAt, breeze, gain, t) {
    const drag = Math.exp(-dt / DRAG);
    for (let j = 0, c = 0; j < NY; j++) {
      // (higher air runs a little ahead of the bank, lower air lags)
      const shear = cloudy ? windShear *(0.5 - (j + 0.5) / NY) : 0;
      for (let i = 0; i < NX; i++, c++) {
        u1[c] = shear + (u1[c] - shear) * drag;
        if (j > 0) {
          const a = c - NX;
          const b = (G * 0.5 * (T[c] + T[a])) / T0 +
            G * (0.61 * 0.5 * (qv[c] - envQ[j] + qv[a] - envQ[j - 1]) - 0.5 * (ql[c] + ql[a]));
          v1[c] = v1[c] * drag - b * dt;
        }
        if (!windAt && !breeze) continue;
        const px = mod(i * DX + DX / 2 + drift + PAD, PERIOD) - PAD, py = (j + 0.5) * DX;
        if (breeze) u1[c] += clamp(breeze.sample(px, py, t), 0, 1) * gain * 0.04 * dt;
        if (!windAt) continue;
        const w = windAt(px, py);
        if (!w || !(w.strength > 0)) continue;
        // (a drawn gesture is its own force: the shared gust control does not scale it)
        const k = 1 - Math.exp(-2 * shown * Math.min(1, w.strength)), to = w.strength / SHOWN;
        u1[c] += (w.vx * to - u1[c]) * k;
        v1[c] += (w.vy * to - v1[c]) * k;
      }
    }
  }

  /** red-black over-relaxation, warm started from the last step's pressure */
  function project() {
    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++)
        div[c] = u1[i === NX - 1 ? c - i : c + 1] - u1[c] + v1[c + NX] - v1[c];
    for (let pass = 0; pass < 48; pass++)
      for (let j = 0; j < NY; j++)
        for (let i = (j + pass) & 1; i < NX; i += 2) {
          const c = j * NX + i;
          let sum = p[i === 0 ? c + NX - 1 : c - 1] + p[i === NX - 1 ? c - i : c + 1], links = 2;
          if (j > 0) (sum += p[c - NX]), links++;
          if (j < NY - 1) (sum += p[c + NX]), links++;
          p[c] += 1.7 * ((sum - div[c]) / links - p[c]);
        }
    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        u1[c] = clamp(u1[c] - (p[c] - p[i === 0 ? c + NX - 1 : c - 1]), -MAX_SPEED, MAX_SPEED);
        if (j > 0) v1[c] = clamp(v1[c] - (p[c] - p[c - NX]), -MAX_SPEED, MAX_SPEED);
      }
  }

  function step(dt, drift = 0, windAt = null, breeze = null, gain = 1, t = clock) {
    if (!(dt > 0)) return;
    const shown = Math.min(dt, 0.1), sdt = shown * pace, back = sdt / H;
    clock += shown;

    // (velocity carries itself; positions are in cells)
    for (let j = 0, c = 0; j <= NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        if (j < NY) {
          const X = i, Y = j + 0.5;
          const ax = X - u[c] * back, ay = Y - lerp(v, X - 0.5, Y, NY + 1) * back;
          u1[c] = lerp(u, ax, ay - 0.5, NY);
        }
        if (j === 0 || j === NY) v1[c] = 0;
        else {
          const X = i + 0.5, Y = j;
          const ax = X - lerp(u, X, Y - 0.5, NY) * back, ay = Y - v[c] * back;
          v1[c] = lerp(v, ax - 0.5, ay, NY + 1);
        }
      }
    force(sdt, shown, drift, windAt, breeze, gain, t);
    project();
    [u, u1, v, v1] = [u1, u, v1, v];

    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        const cu = 0.5 * (u[c] + u[i === NX - 1 ? c - i : c + 1]), cv = 0.5 * (v[c] + v[c + NX]);
        const ax = i - cu * back, ay = j - cv * back;
        T1[c] = lerp(T, ax, ay, NY) + (DRY_LAPSE - envLapse[j]) * cv * sdt;
        qv1[c] = lerp(qv, ax, ay, NY);
        ql1[c] = lerp(ql, ax, ay, NY);
      }

    const cool = 1 - Math.exp(-sdt / COOLING), feed = 1 - Math.exp(-sdt / SUPPLY);
    for (let j = 0, c = 0; j < NY; j++)
      for (let i = 0; i < NX; i++, c++) {
        const s = seed[c];
        let warm = T1[c] * (1 - cool);
        if (s > 0) warm += heat * HEAT * sdt * s * s * (bubble(i, j, clock) - 0.2);
        // (supply and entrainment both act on total water; phase change then shares it out)
        let vapour = qv1[c], liquid = ql1[c];
        const add = (water[c] - vapour - liquid) * feed;
        if (add >= 0) vapour += add;
        else {
          const kept = 1 + add / (vapour + liquid);
          vapour *= kept;
          liquid *= kept;
        }
        saturationAdjustment(envT[j] + warm, vapour, liquid, pressure[j], adjusted);
        T1[c] = clamp(adjusted.T - envT[j], -MAX_WARM, MAX_WARM);
        qv1[c] = Math.max(0, adjusted.qv);
        ql1[c] = clamp(adjusted.ql, 0, MAX_LIQUID);
      }
    [T, T1, qv, qv1, ql, ql1] = [T1, T, qv1, qv, ql1, ql];
  }

  /** at material page coordinates: air velocity in shown px/s, condensed water now and as painted in g/kg */
  function sample(px, py, out) {
    const X = px / DX, Y = py / DX;
    out.vx = lerp(u, X, Y - 0.5, NY) * SHOWN;
    out.vy = lerp(v, X - 0.5, Y, NY + 1) * SHOWN;
    out.liquid = lerp(ql, X - 0.5, Y - 0.5, NY) * 1000;
    out.initial = lerp(initial, X - 0.5, Y - 0.5, NY) * 1000;
    return out;
  }

  reset();
  return {
    reset,
    step,
    sample,
    /** the live cells, for tests and inspection (arrays swap each step, so read them afresh) */
    get state() {
      return { nx: NX, ny: NY, u, v, T, qv, ql };
    },
  };
}

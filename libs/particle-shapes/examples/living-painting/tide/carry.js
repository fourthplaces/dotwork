// Rockfall hydrodynamics: one body of water that assembles at sea, curls, is thrown,
// runs into real rocks and drains. Closed form in t: no memory, no allocation.
//
// World: x right, z shorewards (toward the viewer), h up. Screen X = x, Y = z - h.
// Each particle has a local `age` (seconds from full height) and three states:
//   carried  age < release : on the face; velocity ramps up to the throw velocity
//   thrown   age >= release: gravity in h, one straight decelerating track in (x, z)
//   struck   after the track meets a rock: thrown up as spray, or run around it
// The straight track makes the time of contact an exact quadratic root.

import { roll } from './flume.js';

const LOOP = 12;
const AGE0 = -4.8; // wrap point: faded out here, far from the next crest
const START = -3.8;
const DRAG = 1.5; // s, decay of the ground track
const G = 225;
const G_JET = 380;
const AIR = 1.15; // s, air drag on rock spray
const TAU = Math.PI * 2;

// Footprints in (x, z), water height that clears the rock, spray apex height,
// the part of the rock that throws spray (lobe, width) and which way it sweeps.
const ROCKS = [
  { id: 1, x: 175, z: 545, rx: 165, rz: 52, top: 92, peak: 153, lobe: 166, width: 43, sweep: -58 },
  { id: 2, x: 800, z: 505, rx: 160, rz: 55, top: 108, peak: 280, lobe: 735, width: 56, sweep: 66 },
  { id: 3, x: 563, z: 601, rx: 56, rz: 20, top: 40, peak: 100, lobe: 555, width: 34, sweep: 18 },
  { id: 4, x: 497, z: 531, rx: 48, rz: 16, top: 34, peak: 88, lobe: 490, width: 30, sweep: -18 },
];

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
// d/dv of smooth().
const slope = (a, b, v) => {
  const q = (v - a) / (b - a);
  return q > 0 && q < 1 ? (6 * q * (1 - q)) / (b - a) : 0;
};
const mix = (a, b, q) => a + (b - a) * q;
const gauss = (x, c, w) => Math.exp(-(((x - c) / w) ** 2));

function hash(i, salt) {
  let h = Math.imul(i + 1, 0x9e3779b1) ^ Math.imul(salt + 7, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

// Crest height: the painted breaker's skyline, with broken lower shoulders.
function crestHeight(x) {
  return 38
    + 184 * gauss(x, 383, 208)
    + 18 * gauss(x, 450, 140)
    + 50 * gauss(x, 520, 125)
    + 30 * gauss(x, 607, 48)
    + 13 * gauss(x, 190, 66)
    + 22 * gauss(x, 765, 120)
    - 9 * Math.sin(x * 0.029 + 1.1) - 5 * Math.sin(x * 0.071);
}

// Ballistic time until height h0 (rising at vh) comes down to `floor`.
const fallTime = (h0, vh, g, floor) => (vh + Math.sqrt(vh * vh + 2 * g * Math.max(0, h0 - floor))) / g;

// The Breakers: the face follows flume paths (flume.js) until the throw. Over PUSH seconds
// before release it is topped up to at least the throw speed the rocks need.
const PUSH = 0.45;

export function current(count = 36000, profile = null) {
  const flume = {};
  function sample(i, t, controls, out) {
    const height = controls?.height ?? 1;
    const peel = controls?.peel ?? 1;
    const foamAmount = controls?.foam ?? 1;
    const impact = controls?.impact ?? 1;

    // ---- material identity -------------------------------------------------
    const key = hash(i, 1);
    const pick = hash(i, 2);
    const kind = pick < 0.69 ? 0 : pick < 0.92 ? 1 : 2;
    const a = hash(i, 3);
    const b = hash(i, 4);
    const c = hash(i, 5);
    // Flume water reaches further left so its rock is still struck.
    const u = (profile ? -305 : -70) + (profile ? 1335 : 1100) * ((i + hash(i, 6)) / count);
    const v = kind === 0 ? a ** 0.8 : kind === 1 ? (b < 0.74 ? 1 - 0.3 * a * a : a) : 1 - 0.11 * a * a;
    // Neighbours share a clump: same throw, same plume.
    const clump = Math.floor((u + 70) / 31 + 9 * Math.sin(u * 0.013) + v * 3.2) * 8 + Math.floor(v * 4);
    const k1 = hash(clump, 11);
    const k2 = hash(clump, 12);
    const k3 = hash(clump, 13);

    // The right-hand water lags, so its rock gets a moment of its own.
    const delay = profile
      ? 1.8 * (u / 960 - 0.4) + 0.12 * Math.sin(u * 0.011 + 0.8)
      : 1.5 * (u / 960 - 0.5) + 0.22 * Math.sin(u * 0.011 + 0.8) + 0.4 * smooth(540, 720, u);
    let age = (t - delay - AGE0) % LOOP;
    if (age < 0) age += LOOP;
    age += AGE0;

    const lip = smooth(0.7, 0.96, v);
    // Flume water lets go lip first (about 1.08 s), base last (1.28 s), in smooth clumps.
    const release = profile
      ? clamp(mix(1.28, 1.08, smooth(0.25, 0.95, v)) + 0.065 * Math.sin(u * 0.031 + v * 4)
        + 0.045 * Math.sin(u * 0.013 - v * 9 + 2), 0.9, 1.32)
      : clamp(mix(0.42 + 0.72 * (1 - v) + 0.25 * b, 0.3 + 0.82 * k1 + 0.22 * b, lip), 0.3, 1.4);
    const span = release - START;

    // ---- throw velocity (the carried state ramps exactly into it) ----------
    const lift = v ** 1.3;
    const push = 0.75 + 0.25 * peel;
    // Spindrift leans downwind from the throw itself, so its track to a rock stays straight.
    const drift = kind === 2 ? 0.35 * (30 + 70 * c) : 0;
    let vx0 = (mix(34, 66, lift) + 34 * (k2 - 0.35) + 12 * (c - 0.5) + drift) * push;
    let vz0 = (mix(116, 170, v ** 1.5) + 34 * (k3 - 0.5) + 14 * (b - 0.5)) * push;
    let vh0= lift * (-30 + 78 * k2 + 20 * (c - 0.5)) + (kind === 2 ? 28 + 55 * c : 0) * smooth(0.8, 1, v);

    const full = crestHeight(u) * height;
    const over = smooth(0.73, 1, v);
    const curlAmp = peel * (0.55 + 0.75 * gauss(u, 405, 270));
    const thick = (b - 0.5) * 9;
    const xFace = u - 92 * (1 - v) ** 2 + 30 * v * v + 14 * Math.sin(v * 4.6 + u * 0.017) + thick;
    const xCurl = over * over * 56 * curlAmp;
    const zBase = 206 + thick * 1.6 + 10 * Math.sin(u * 0.021 + v * 2);
    const zTrough = 74 * (1 - v) ** 1.2 + 30 * (1 - v) ** 4;
    const zCurl = over * over * 30 * curlAmp + 9 * Math.sin(u * 0.033) * v;
    const hDip = over ** 3 * Math.min(full * 0.25, 46) * curlAmp;
    // Low water is held short of the rocks: a soft cap near z 438, eased in just
    // before the throw so position and velocity stay continuous.
    const zFree = zBase + 14 * span + zTrough + zCurl + (vz0 - 14) * (span / 6);
    const zHold = zFree > 420 ? (420 + 18 * (1 - Math.exp(-(zFree - 420) / 18)) - zFree) * (1 - smooth(0.1, 0.45, v)) : 0;
    const holdFrom = Math.max(0, release - 1.2);

    let x;
    let z;
    let h;
    let vx;
    let vz;
    let vh;
    let hit = 0;
    let since = -10;
    let jet = 0;
    let front = false;
    let foam;
    let fade = 1;

    // Flume state at this age, held at the release state once thrown.
    if (profile) {
      const at = Math.min(age, release);
      // A broad, centred roller: the painted crest softened, without its spikes.
      const swell = 0.79 * crestHeight(u - 50) + 24 * gauss(u, 475, 325) + 18 * gauss(u, 230, 130);
      roll(profile, u, v, at, swell * height, peel, key, flume);
      const q = clamp((at - release + PUSH) / PUSH);
      const q5 = q * q * q * q * q;
      const dx = Math.max(0, (mix(55, 135, v ** 1.5) + 70 * (k2 - 0.5)) * push - flume.vx);
      const dz = Math.max(0, (134.5 + 23 * (k3 - 0.5)) * push - flume.vz);
      flume.x += dx * (PUSH / 6) * q5 * q;
      flume.z += dz * (PUSH / 6) * q5 * q;
      flume.vx += dx * q5;
      flume.vz += dz * q5;
    }

    if (profile && age < release) {
      ({ x, z, h, vx, vz, vh } = flume);
      foam = lip * smooth(-0.8, 0.9, age) * (0.45 + 0.55 * k3);
    } else if (age < release) {
      // ---- carried: travel, rise, hang, tip -------------------------------
      const q = clamp((age - START) / span);
      const q5 = q * q * q * q * q;
      const q6 = q5 * q;
      const q7 = q6 * q;
      const grow = smooth(START, -0.2, age);
      const dGrow = slope(START, -0.2, age);
      const curl = smooth(-2.3, 0.28, age);
      const dCurl = slope(-2.3, 0.28, age);
      const weight = smooth(START, -0.8, age);
      const dWeight = slope(START, -0.8, age);
      // Rolling water: a travelling ripple that dies before the throw.
      const calm = 1 - smooth(-1.6, 0.25, age);
      const phase = age * 2.1 - u * 0.026 + v * 5;
      const ripple = 6 * calm;

      x = xFace + xCurl * curl + vx0 * (span / 6) * q6;
      vx = xCurl * dCurl + vx0 * q5;
      z = zBase + 14 * (age - START) + (zTrough * weight) + zCurl * curl + (vz0 - 14) * (span / 6) * q6
        + zHold * smooth(holdFrom, release, age);
      vz = 14 + zTrough * dWeight + zCurl * dCurl + (vz0 - 14) * q5 + zHold * slope(holdFrom, release, age);
      h = 4 + lift * (10 + full * grow) - hDip * curl + vh0 * (span / 8) * q7 * q + ripple * (1 + Math.sin(phase));
      vh = lift * full * dGrow - hDip * dCurl + vh0 * q7 + ripple * 2.1 * Math.cos(phase);
      foam = lip * smooth(-2.4, 0.3, age) * (0.45 + 0.55 * k3);
    } else {
      // ---- thrown ----------------------------------------------------------
      const s = age - release;
      // State at release.
      const x0 = profile ? flume.x : xFace + xCurl + vx0 * (span / 6);
      const z0 = profile ? flume.z : zFree + zHold;
      const h0 = Math.max(0, profile ? flume.h : 4 + lift * (10 + full) - hDip + vh0 * (span / 8));
      if (profile) {
        vx0 = flume.vx;
        vz0 = flume.vz;
        vh0 = flume.vh;
      }
      const g = profile ? (kind === 2 ? 130 : 160) : kind === 2 ? 175 : G;
      const land = fallTime(h0, vh0, g, 0);
      const dx = vx0 * DRAG;
      const dz = vz0 * DRAG;
      const hop = (7 + 48 * k1 * k1 * (0.35 + v)) * (0.6 + 0.4 * c);

      // Earliest swept contact with a rock. Found even at impact 0, so the free
      // flight up to that point is the same with and without the rocks.
      let met = null;
      let sHit = 1e9;
      let eHit = 0;
      {
        for (let n = 0; n < ROCKS.length; n++) {
          const r = ROCKS[n];
          // Ragged waterline so the collision front is uneven.
          const rough = 0.9 + 0.2 * k2 + 0.06 * (c - 0.5);
          const px = (x0 - r.x) / (r.rx * rough);
          const pz = (z0 - r.z) / (r.rz * rough);
          const qx = dx / (r.rx * rough);
          const qz = dz / (r.rz * rough);
          const A = qx * qx + qz * qz;
          const B = px * qx + pz * qz;
          const D = B * B - A * (px * px + pz * pz - 1);
          if (D <= 0) continue;
          const root = Math.sqrt(D);
          const enter = (-B - root) / A;
          const leave = Math.min(0.985, (root - B) / A);
          if (enter < 0 || enter >= leave) continue;
          let when = -DRAG * Math.log(1 - enter);
          // Water flying over the rock strikes only once it drops to it.
          if (when < land && h0 + vh0 * when - 0.5 * g * when * when > r.top) {
            when = fallTime(h0, vh0, g, r.top);
          }
          if (when >= sHit) continue;
          const e = 1 - Math.exp(-when / DRAG);
          if (e > leave) continue;
          met = r;
          sHit = when;
          eHit = e;
        }
      }
      const rock = impact > 0 ? met : null;

      if (rock === null || s < sHit) {
        const decay = Math.exp(-s / DRAG);
        const e = 1 - decay;
        x = x0 + dx * e;
        z = z0 + dz * e;
        vx = vx0 * decay;
        vz = vz0 * decay;
        if (s < land) {
          h = h0 + vh0 * s - 0.5 * g * s * s;
          vh = vh0 - g * s;
        } else {
          const gr = s - land;
          const pop = Math.exp(1 - gr / 0.32);
          h = hop * (gr / 0.32) * pop;
          vh = (hop / 0.32) * pop * (1 - gr / 0.32);
          if (met === null) {
            // Spent whitewater spreads unevenly as it drains.
            const m = 1 - Math.exp(-gr / 0.7);
            const sx = (k3 - 0.5) * 34 + (c - 0.5) * 20;
            const sz = 6 + 20 * k1;
            x += sx * (gr - 0.7 * m);
            z += sz * (gr - 0.7 * m);
            vx += sx * m;
            vz += sz * m;
          }
        }
        // The light particles read as spray while they are off the water.
        if (kind === 2) jet = clamp(h / 150) * smooth(0, 0.5, s) * (1 - smooth(land, land + 0.5, s));
        if (rock !== null) since = s - sHit;
        const air = smooth(0, 0.9, s);
        const churn = smooth(land - 0.25, land + 0.1, s);
        foam = Math.max(
          lip * (0.5 + 0.5 * k3),
          air * (0.12 + 0.6 * k2 * v),
          churn * (0.5 + 0.5 * k1) * (1 - 0.45 * smooth(1, 4, s - land)),
        );
        front = z > 558 || (h > 65 && z > 470);
      } else {
        // ---- struck ---------------------------------------------------------
        const tau = s - sHit;
        const keep = 1 - eHit;
        const ix = x0 + dx * eHit;
        const iz = z0 + dz * eHit;
        const ih = sHit < land
          ? h0 + vh0 * sHit - 0.5 * g * sHit * sHit
          : hop * ((sHit - land) / 0.32) * Math.exp(1 - (sHit - land) / 0.32);
        const inx = vx0 * keep;
        const inz = vz0 * keep;
        let nx = (ix - rock.x) / (rock.rx * rock.rx);
        let nz = (iz - rock.z) / (rock.rz * rock.rz);
        const len = Math.hypot(nx, nz) || 1;
        nx /= len;
        nz /= len;
        const into = Math.max(0, -(inx * nx + inz * nz));
        const force = clamp(0.72 + into / 260, 0.72, 1.14);
        const strength = Math.min(1, impact);
        hit = rock.id;
        since = tau;

        // Only the water meeting one part of the rock goes up; the rest wraps and drains.
        const main = rock.id < 3; // the two big rocks throw wind-torn fingers
        const p = (ix - rock.lobe) / rock.width;
        const lobe = Math.exp(-(p ** (main ? 2 : 4)));
        const around = hash(i, 8) >= (main ? 0.025 + 0.565 * lobe : 0.07 + 0.52 * lobe);
        if (around) {
          // Sheet wraps the flank toward the viewer, slows and drains away.
          const ex = (ix - rock.x) / rock.rx;
          const ez = (iz - rock.z) / rock.rz;
          const th0 = Math.atan2(ez, ex);
          const rad0 = Math.hypot(ex, ez);
          const dir = ex >= 0 ? 1 : -1;
          const speed = Math.hypot(inx, inz);
          const omega = (dir * (speed * 0.8 + 35 + 45 * k2)) / (0.6 * rock.rx + 0.4 * rock.rz);
          const k = 0.9 + 0.6 * k3;
          const decay = Math.exp(-tau / k);
          const run = k * (1 - decay);
          const th = th0 + omega * run;
          const wide = (0.1 + 0.34 * c * c) * strength;
          const rad = rad0 + wide * (1 - decay);
          const dRad = (wide * decay) / k;
          const w = omega * decay;
          const drain = tau - run;
          const sink = 22 + 26 * k1;
          const cos = Math.cos(th);
          const sin = Math.sin(th);
          x = rock.x + rock.rx * rad * cos + (b - 0.5) * 12 * drain;
          z = rock.z + rock.rz * rad * sin + sink * drain;
          vx = rock.rx * (dRad * cos - rad * sin * w) + (b - 0.5) * 12 * (1 - decay);
          vz = rock.rz * (dRad * sin + rad * cos * w) + sink * (1 - decay);
          const surge = (14 + 30 * k1) * impact * force;
          const fall = Math.exp(-tau / 0.4);
          const pop = Math.exp(1 - tau / 0.35);
          h = ih * fall + surge * (tau / 0.35) * pop;
          vh = (-ih * fall) / 0.4 + (surge / 0.35) * pop * (1 - tau / 0.35);
          foam = (0.6 + 0.4 * k2) * (1 - 0.4 * smooth(1.2, 4, tau));
          front = z > rock.z - rock.rz * 0.15 || h > 55;
          // Droplets that never left the rock are soon gone.
          if (kind === 2) fade = 1 - smooth(0.3, 1.8, tau);
        } else {
          // Coherent plume: a clump shares heading and speed; rank stretches it into a sheet.
          const rank = hash(i, 9);
          // Fingerlets: a few tongues per clump, each with its own reach and heading.
          const finger = clump * 4 + Math.floor(hash(i, 11) * 4);
          const reach = hash(finger, 14);
          const spread = hash(finger, 15) - 0.5;
          const tx = inx + into * nx;
          const tz = inz + into * nz;
          const side = clamp((ix - rock.x) / rock.rx, -1, 1);
          const hard = 0.8 + 0.2 * clamp((force - 0.72) / 0.42);
          let rise;
          let ux;
          let wind;
          // Base to tip of a finger: height and sideways speed scale together,
          // so at any instant a tongue reads as a tilted stroke, not a column.
          const q = 0.45 + 0.55 * Math.sqrt(rank);
          if (main) {
            // Irregular tapering peaks fixed to where the water struck.
            let profile;
            let lateral;
            if (rock.id === 1) {
              profile = Math.max(0.26 * lobe + 0.06,
                0.64 * gauss(p, -0.95, 0.3), gauss(p, -0.12, 0.28),
                0.74 * gauss(p, 0.72, 0.23), 0.46 * gauss(p, 1.45, 0.22));
              lateral = 25 + 150 * clamp(0.5 + p / 3);
            } else {
              profile = Math.max(0.24 * lobe + 0.05,
                0.52 * gauss(p, -1.15, 0.34), gauss(p, 0.04, 0.34), 0.62 * gauss(p, 0.9, 0.24));
              // One smaller tongue tears back into the gap; the rest slashes right.
              lateral = p < -0.65 ? -105 : 182 + 34 * clamp(p, -0.6, 1.6);
            }
            const apex = Math.max(8, rock.peak - ih) * profile * (0.9 + 0.1 * reach) * hard;
            rise = apex * q * q * impact;
            ux = mix(tx * 0.35, (lateral + spread * 18 + (c - 0.5) * 8) * q, strength);
            wind = (kind === 2 ? 62 + 34 * c : 36 + 18 * c) * strength;
          } else {
            // A crescent: tallest over the lobe, falling away to either side.
            rise = Math.max(12, rock.peak - ih) * impact
              * (0.3 + 0.7 * lobe)
              * (0.45 + 0.3 * k1 + 0.25 * reach)
              * (0.55 + 0.45 * Math.sqrt(rank))
              * hard;
            ux = tx * 0.35 + (into * nx * 0.2 + side * 30 + rock.sweep + spread * 120 + (k2 - 0.5) * 36 + (c - 0.5) * 18) * strength;
            wind = Math.sign(rock.sweep) * (kind === 2 ? 40 + 34 * c : 18 + 16 * c) * strength;
          }
          const vu = Math.sqrt(2 * G_JET * rise);
          const uz = tz * 0.4 + (into * nz * 0.15 - 16 + (k3 - 0.5) * 34 + (b - 0.5) * 12) * strength;
          // The wind bends each tongue along its sweep and a little back to sea.
          const bend = (10 + 14 * reach) * strength;
          const flight = fallTime(ih, vu, G_JET, 3);
          const air = Math.min(tau, flight);
          const decay = Math.exp(-air / AIR);
          const drag = AIR * (1 - decay);
          x = ix + ux * drag + wind * (air - drag);
          z = iz + uz * drag - bend * (air - drag);
          vx = ux * decay + wind * (1 - decay);
          vz = uz * decay - bend * (1 - decay);
          if (main) {
            // Past the apex the gale takes over: falling water streams right and shorewards.
            const fallen = Math.max(0, air - vu / G_JET);
            const gustX = 120 * strength;
            const gustZ = 44 * strength;
            x += 0.5 * gustX * fallen * fallen;
            z += 0.5 * gustZ * fallen * fallen;
            vx += gustX * fallen;
            vz += gustZ * fallen;
          }
          if (tau < flight) {
            h = ih + vu * tau - 0.5 * G_JET * tau * tau;
            vh = vu - G_JET * tau;
            jet = clamp(h / 130) * smooth(0, 0.12, tau);
            foam = 0.68 + 0.24 * k2;
          } else {
            // Heavy drainage: skid on, then slide shorewards off the rock.
            const gr = tau - flight;
            const k = 0.55;
            const settle = Math.exp(-gr / k);
            const skid = k * (1 - settle);
            const sink = 24 + 30 * k2;
            const away = side * (10 + 22 * k3);
            x += vx * 0.45 * skid + away * (gr - skid);
            z += vz * 0.45 * skid + sink * (gr - skid);
            vx = vx * 0.45 * settle + away * (1 - settle);
            vz = vz * 0.45 * settle + sink * (1 - settle);
            const pop = Math.exp(1 - gr / 0.25);
            const splash = 6 + 14 * c * c;
            h = 3 * settle + splash * (gr / 0.25) * pop;
            vh = (-3 / k) * settle + (splash / 0.25) * pop * (1 - gr / 0.25);
            foam = (0.55 + 0.45 * k2) * (1 - 0.45 * smooth(0.5, 3, gr));
            // Airborne droplets vanish soon after they come down.
            if (kind === 2) fade = 1 - smooth(0.15, 0.9, gr);
          }
          front = h > 45 || z > rock.z - rock.rz * 0.2;
        }
      }
    }

    // ---- appearance ----------------------------------------------------------
    // Fade only at the wrap: far out at sea on the way in, spent on the way out.
    let alpha = smooth(AGE0, START + 0.35, age) * (1 - smooth(3.5 + 0.6 * c, 6.8, age)) * fade;
    alpha *= smooth(-90, -35, x) * (1 - smooth(995, 1050, x)) * (1 - smooth(675, 735, z));
    if (kind !== 0) {
      const density = clamp(0.18 + 0.68 * foamAmount);
      alpha *= 1 - smooth(density, density + 0.06, hash(i, 10) * 0.94);
    }
    // Spindrift rides unseen inside the sheet until the crest or a rock tears it free.
    if (kind === 2) {
      const hidden = smooth(-0.2, 0.9, age) * (1 - 0.5 * smooth(2, 4, age));
      alpha *= hit ? mix(hidden, 1, smooth(0, 0.15, since)) : hidden;
    }
    foam = kind === 0 ? foam : Math.max(kind === 1 ? 0.55 + 0.45 * lip : 0.8, foam);

    out.x = x;
    out.z = z;
    out.h = Math.max(0, h);
    out.vx = vx;
    out.vz = vz;
    out.vh = vh;
    out.u = u;
    out.v = v;
    out.key = key;
    out.age = age;
    out.release = release;
    out.foam = clamp(foam * (0.35 + 0.65 * foamAmount));
    out.alpha = clamp(alpha);
    out.hit = hit;
    out.since = since;
    out.jet = jet;
    out.front = front;
    out.kind = kind;
    return out;
  }

  return { count, sample };
}

/* ============================================================
   PARTICLE RESPONSE: local impulses on particles that are already moving.

   Each particle is a mass on a damped spring tied to its own (moving) reference trajectory:
     m x'' + c x' + k x = 0,   x(t0) = 0,   x'(t0) = impulse / m
   x is the displacement from the reference, solved exactly, so any time may be sampled in any
   order (heads, trails, any frame rate). Impulses add up, as the equation is linear.

   createParticleResponse({ mass, stiffness, damping, capacity = 8, maxImpulse = 4 }) ->
     push(time, (add) => { add(id, jx, jy, jz) ... }) -> number of particles hit
     displace(id, time, out) -> out, with the displacement added to out[0..2]
     kernel(tau) -> displacement tau seconds after a unit impulse
     clear(), size (remembered events; only the last `capacity` are kept)
   Ids are any stable keys, times are seconds, vectors are 3D in the caller's own space.
   ============================================================ */

const check = (name, v, ok) => {
  if (!Number.isFinite(v) || !ok) throw new RangeError(`particleResponse: bad ${name}: ${v}`);
};

export function createParticleResponse({ mass = 1, stiffness = 32, damping = 6, capacity = 8, maxImpulse = 4 } = {}) {
  check('mass', mass, mass > 0);
  check('stiffness', stiffness, stiffness > 0);
  check('damping', damping, damping >= 0);
  check('capacity', capacity, Number.isInteger(capacity) && capacity > 0);
  check('maxImpulse', maxImpulse, maxImpulse > 0);

  const decay = damping / (2 * mass), natural = stiffness / mass, disc = natural - decay * decay;
  const critical = Math.abs(disc) <= 1e-9 * natural, rate = Math.sqrt(Math.abs(disc));
  const events = [];

  function kernel(tau) {
    if (!(tau > 0)) return 0;
    if (critical) return tau * Math.exp(-decay * tau);
    if (disc > 0) return (Math.exp(-decay * tau) * Math.sin(rate * tau)) / rate;
    // over-damped: two decays, written so that neither can overflow
    return (Math.exp((rate - decay) * tau) - Math.exp(-(rate + decay) * tau)) / (2 * rate);
  }

  function push(time, emit) {
    check('time', time, true);
    const hits = new Map();
    emit((id, jx, jy, jz) => {
      const size = Math.hypot(jx, jy, jz);
      if (!(size > 0) || size === Infinity) return;
      const g = Math.min(1, maxImpulse / size) / mass;
      const v = hits.get(id);
      if (v) { v[0] += jx * g; v[1] += jy * g; v[2] += jz * g; }
      else hits.set(id, [jx * g, jy * g, jz * g]);
    });
    if (hits.size === 0) return 0; // a miss must not push an older event out
    events.push({ time, hits });
    if (events.length > capacity) events.shift();
    return hits.size;
  }

  function displace(id, time, out) {
    for (let e = 0; e < events.length; e++) {
      const event = events[e], v = event.hits.get(id);
      if (v === undefined) continue;
      const h = kernel(time - event.time);
      out[0] += v[0] * h; out[1] += v[1] * h; out[2] += v[2] * h;
    }
    return out;
  }

  return {
    push, displace, kernel,
    clear() { events.length = 0; },
    get size() { return events.length; },
  };
}

/* BRUSHWORK PLAYBACK: scenes that paint themselves, played one after another, with no renderer.

   createBrushworkPlayback({ poseOf, lookOf, random, wind }) -> { show(scene, settings), step(dt, settings) }

   A scene is { frame(t, settings) -> a stroke frame, ground, look, rate?(settings), clock?(t) }, and
   is known by the object it is. The host says when: it calls show on a navigation, step for every
   moment it paints, and paints what comes back, { frame, look, seconds }. A change of scene rides
   the wind from what was last handed back.

   Settings not said are as below. They are read, never written, and handed to the scene as given.
   A turn's chance and `windMode` are read as it starts, and stay its own until it ends.

   `wind`, if given, may work out a turn's wind ahead: launch(plan, tick) before the scenes are
   posed, read() after. Whatever it does not take or give is worked out here instead. */
import { createStrokeFinish } from './finish.js';
import {
  freezeStrokeFrame,
  copyStrokeFrameInto,
  createStrokeOrder,
  createStrokeDepthOrder
} from './frames.js';
import { trackStrokeMotion, createStrokeTransition, planStrokeWind } from './transition.js';
import { drawTurnChance } from '../turn.js';
import { mixStrokeLook } from '../filters.js';

const MAX_DT = 0.1; // seconds: a longer step (a page left and come back to) is cut to this
const SHORTEST_REDIRECT = 1; // seconds, for a turn redirected near its end
const STEPS = 48; // how many looks there are between one scene's and the next
const TURN = 4.8; // seconds
const EASE = { lifts: 0.3, settles: 0.6 };

const smooth = u => u * u * (3 - 2 * u);
const playingIn = settings => Boolean(settings.playing ?? true);
const speedIn = settings => settings.speed ?? 1;
const turnIn = settings => settings.turn ?? TURN;
const isDots = settings => settings.style === 'dots';
const rateOf = (scene, settings) => (scene.rate ? scene.rate(settings) : speedIn(settings));
const ownLook = scene => ({ ...scene.look, ground: scene.ground });

// A plan whose places `wind` may work out ahead of the sample that asks for them. `ahead(u)` is
// called before each such sample; the plan's own `at` answers whenever `wind` does not. The plan
// given is not written.
function aheadOf(plan, wind) {
  const { n, fromRow, toRow, made, at, was } = plan.change;
  let asked = null; // the tick `wind` has taken for this moment, until it is read
  const takenAt = tick => {
    if (tick === asked) {
      asked = null;
      try {
        const places = wind.read();
        if (places) return places;
      } catch {
        // (worked out here instead)
      }
    }
    return at(tick);
  };
  return {
    prepared: { ...plan, change: { n, fromRow, toRow, made, at: takenAt, was } },
    ahead(u) {
      asked = null;
      if (!(u > 0 && u < 1)) return;
      const tick = u * plan.ticks;
      try {
        if (wind.launch(plan, tick) === true) asked = tick;
      } catch {
        // (worked out here instead)
      }
    }
  };
}

export function createBrushworkPlayback({ poseOf = isDots, lookOf = ownLook, random, wind } = {}) {
  const finish = createStrokeFinish(),
    inDepth = createStrokeDepthOrder(),
    motion = trackStrokeMotion();

  let current = null; // { scene, t }
  let bridge = null; // the turn in flight
  let shown = null; // the frame last handed back, before the finishing touches
  let shownOf = null; // the { scene, t } that made it, or null for a frame of a turn
  let look = null; // the look last handed back
  let turns = 0;
  let lifeClock = 0, // runs at `speed`, whatever a scene's own rate
    time = 0; // seconds played

  // The wind from what was last handed back to `next`; a turn in flight carries on from where it
  // is. Each new turn has a wind of its own; `kept` is the turn being built again, if one is, whose
  // chance and wind mode stay.
  const turnTo = (next, settings, duration, kept) => {
    const interrupted = shownOf === null;
    const order = interrupted ? null : createStrokeOrder(shown);
    const source = freezeStrokeFrame(order ? order(shown) : shown);
    const velocity = interrupted ? motion.capture() : null;
    const first = next.scene.frame(next.t, settings);
    current = next;
    bridge = null;
    // with no rows on one side there is nothing to carry
    if (!source.n || !first.n) return;
    const incoming = createStrokeOrder(first);
    const firstOrdered = freezeStrokeFrame(incoming(first));
    const chance = kept ? kept.chance : (settings.chance ?? drawTurnChance(random));
    const windMode = kept ? kept.windMode : settings.windMode;
    const plan = planStrokeWind(source, firstOrdered, {
      compact: interrupted,
      ease: EASE,
      chance,
      windMode
    });
    const early = wind ? aheadOf(plan, wind) : null;
    const sample = createStrokeTransition(source, firstOrdered, {
      velocity,
      duration,
      fullPaths: true,
      prepared: early ? early.prepared : plan
    });
    // (a scene cannot be on both sides: it hands over one set of buffers)
    const held = order && shownOf.scene !== next.scene ? shownOf : null;
    bridge = {
      id: ++turns,
      chance,
      windMode,
      sample,
      ahead: early?.ahead,
      incoming,
      duration,
      elapsed: 0,
      look,
      count: firstOrdered.n,
      places: firstOrdered.places,
      ordered: Boolean(first.ids),
      pose: poseOf(settings),
      outgoing: held ? { held, order, count: source.n, places: source.places, kept: null } : null
    };
  };

  // other rows are wanted mid turn: a new turn from the marks where they are, or paused, a cut
  const rebuild = settings => {
    if (playingIn(settings))
      turnTo(
        current,
        settings,
        Math.max(SHORTEST_REDIRECT, bridge.duration - bridge.elapsed),
        bridge
      );
    else bridge = null;
  };

  // the leaving scene's rows as they are now; if their number has changed, as they last were
  const leavingOf = (outgoing, settings) => {
    if (!outgoing) return null;
    const raw = outgoing.held.scene.frame(outgoing.held.t, settings);
    if (raw.n === outgoing.count && raw.places === outgoing.places) {
      const ordered = outgoing.order(raw);
      outgoing.kept = copyStrokeFrameInto(ordered, outgoing.kept);
      outgoing.kept.drawOrder = ordered.drawOrder;
    }
    return outgoing.kept;
  };

  const handBack = (frame, next, seconds) => {
    look = next;
    return { frame, look: next, seconds };
  };

  const draw = settings => {
    if (bridge && !(turnIn(settings) > 0)) bridge = null;
    if (bridge && bridge.pose !== poseOf(settings)) rebuild(settings);
    const { scene } = current;
    const seconds = scene.clock ? scene.clock(current.t) : current.t;
    if (bridge && bridge.elapsed >= bridge.duration) bridge = null;
    // (set going before the scenes are posed, so that the two may overlap)
    bridge?.ahead?.(bridge.elapsed / bridge.duration);
    let live = scene.frame(current.t, settings);
    // (rows held to identities cannot change in number under a turn, whatever the pose says)
    if (bridge?.ordered && (live.n !== bridge.count || live.places !== bridge.places)) {
      rebuild(settings);
      live = scene.frame(current.t, settings);
    }
    if (!bridge) {
      shown = live;
      shownOf = current;
      return handBack(finish(live, lifeClock, settings), lookOf(scene, settings), seconds);
    }
    const u = bridge.elapsed / bridge.duration;
    const leaving = leavingOf(bridge.outgoing, settings);
    const arriving = bridge.incoming(live);
    const frame = bridge.sample(arriving, u, leaving, {
      trail: settings.trail ?? 1,
      dots: isDots(settings),
      speed: speedIn(settings)
    });
    shown = frame;
    shownOf = null;
    motion.record(frame, time, bridge.id);
    // finished before the depth sort, so each mark's drift stays with its row
    const finished = finish(frame, lifeClock, settings);
    return handBack(
      inDepth(finished, leaving?.drawOrder, arriving.drawOrder, bridge.count),
      mixStrokeLook(bridge.look, lookOf(scene, settings), Math.round(smooth(u) * STEPS) / STEPS),
      seconds
    );
  };

  const step = (dtSeconds, settings = {}) => {
    if (!current) return null;
    const dt = Number.isFinite(dtSeconds) && dtSeconds > 0 ? Math.min(dtSeconds, MAX_DT) : 0;
    if (dt && playingIn(settings)) {
      current.t += dt * rateOf(current.scene, settings);
      lifeClock += dt * speedIn(settings);
      time += dt;
      if (bridge) {
        bridge.elapsed += dt;
        const { outgoing } = bridge;
        if (outgoing) outgoing.held.t += dt * rateOf(outgoing.held.scene, settings);
      }
    }
    return draw(settings);
  };

  const show = (scene, settings = {}) => {
    if (current?.scene === scene) return null;
    const next = { scene, t: 0 };
    if (shown && playingIn(settings) && turnIn(settings) > 0) {
      turnTo(next, settings, turnIn(settings));
      if (bridge) return null;
    } else {
      bridge = null;
      current = next;
    }
    return step(0, settings);
  };

  return { show, step };
}

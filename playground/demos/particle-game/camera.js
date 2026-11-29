'use strict';
/* ============================================================
   THE CAMERA

   Where the scene is watched from. It is no part of the rules and
   moves no particle.

   The camera never jumps. It is given somewhere to be and eases
   there. A scene gives it either one view,

       view: [turn, tilt]

   or a list of stops that it visits in turn, for ever:

       camera: [{ yaw, pitch, at: [x, y, z], zoom, hold: seconds }, ...]

   Whatever a stop leaves out stays as it is. When the person
   watching takes hold of the scene, the camera lets go until the
   next scene is shown.
   ============================================================ */

function createCamera(view) {
  const EASE = 1.4;                 // how quickly it closes on where it is going
  let to = null, stops = null, at = 0, left = 0;

  function aim(stop) {
    to = { yaw: stop.yaw ?? null, pitch: stop.pitch ?? null, at: stop.at || [0, 0, 0], zoom: stop.zoom || 1 };
    left = stop.hold ?? 5;
  }
  return {
    // A scene is shown: go to its view, or begin its stops. Says whether the scene chose where to look from.
    look(scene) {
      stops = scene.camera || null; at = 0;
      if (stops) aim(stops[0]); else aim(scene.view ? { yaw: scene.view[0], pitch: scene.view[1] } : {});
      return !!(stops || scene.view);
    },
    // The person watching has taken hold.
    letGo() { to = null; stops = null; },
    // A moment passes.
    move(dt) {
      if (!to) return;
      const k = 1 - Math.exp(-dt * EASE);
      if (to.yaw !== null && !view.spin) view.yaw += (to.yaw - view.yaw) * k;
      if (to.pitch !== null) view.pitch += (to.pitch - view.pitch) * k;
      view.zoom += (to.zoom - view.zoom) * k;
      view.at = view.at.map((v, c) => v + (to.at[c] - v) * k);
      if (stops && (left -= dt) <= 0) { at = (at + 1) % stops.length; aim(stops[at]); }
    },
  };
}

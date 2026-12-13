// When the gallery's painter may keep its history. A multipass (painterly) style smooths each frame
// with the one before, which steadies live motion and would ghost anything across a cut. So the
// history is cleared (setTransparent(false)) for every painting except the next frame of the same
// live performance. No DOM here: painter.js resets, and the caller draws.

/** The longest step, in seconds of either clock, between two frames of one motion. */
export const MAX_STEP = 0.12;
const SLACK = 1e-9; // two clocks added up in floating point

const follows = (from, to) => to - from >= -SLACK && to - from <= MAX_STEP + SLACK;

/**
 * Remembers, for each painter, the last live frame put on it.
 * @returns {(painter: object, moment: object, draw: () => void) => void} Paints one moment:
 *   moment.continuous  true only for a frame of a running sequence; else the painting is stateless
 *   moment.cut         true after a seek, however short: cleared, and a new sequence begins here
 *   moment.multipass   true when the style worn keeps history
 *   moment.source      the scene painted
 *   moment.settings    a string of every choice that changes the picture
 *   moment.time        the scene's clock
 *   moment.clock       the quiver's clock
 *   moment.quivers     false when the quiver's clock does not change the picture
 *   draw is not called when the canvas already holds this very picture.
 */
export function makeHistory() {
  const seen = new WeakMap();
  return (painter, { continuous, cut, multipass, source, settings, time, clock, quivers }, draw) => {
    const last = seen.get(painter);
    // Forgotten until the draw succeeds, so a failed painting is never carried on from.
    seen.delete(painter);
    const keeps = continuous === true && multipass;
    const carries = keeps && !cut && last !== undefined && last.source === source && last.settings === settings
      && follows(last.time, time) && follows(last.clock, clock);
    // Painting the same picture again would only smooth it further, or back to its raw frame.
    const same = carries && last.time === time && (!quivers || last.clock === clock);
    if (!same) {
      if (!carries) painter.setTransparent(false);
      draw();
    }
    if (keeps) seen.set(painter, { source, settings, time, clock });
  };
}

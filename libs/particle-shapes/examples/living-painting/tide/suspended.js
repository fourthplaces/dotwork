// Suspended: the wave holds the painting's shape for good while its face climbs, its foam rolls
// along the lip and a little spindrift lifts off it. A 12 s seamless loop in a fixed frame.
//   suspended(art, profile) -> the `full` impact tide.js takes
// controls: motion 0..1.6 (0 freezes everything), foam 0.3..1.4.
import { current } from './current.js';

export function suspended(art, profile) {
  return { ...current(art, profile, { suspended: true }), suspended: true, editions: ['Suspended'] };
}

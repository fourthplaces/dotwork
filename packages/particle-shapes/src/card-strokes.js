/* ============================================================
   THE STROKES, WORKED OUT ON THE GRAPHICS CARD

   The pass for the strokes: for each dot, the way it came, as places along it, and how long that way is. A STREAK
   IS THE DOT'S OWN WAY, WITH ALL THAT CARRIES IT HELD AS IT IS NOW (docs/particle-two-clocks.md, 13.3): so the thing
   shown is asked for each dot's way, and says it itself (card-scene.js, card-change.js: "way"). NOTHING IS KEPT
   from one picture to the next.
   ============================================================ */
import { ACROSS, HEAD, ONE } from './sheets.js';
import { toldTail, wholeTicks, placesFor, ownOf, layersOf } from './strokes.js';
import { turnedBy } from './told.js';

// (how many across the grid of ways is: every place of every dot, one after another)
const WAYS_ACROSS = 2048;
// HOW LONG EACH DOT'S WAY IS (strokes.js, "long").
const LONG = `${HEAD}
  uniform highp usampler2D ways;
  uniform int places;
  uniform ivec2 sheet;
  flat out uvec4 cell_;
  vec2 placeAt(int k) {
    int at = gl_VertexID * places + k;
    return uintBitsToFloat(texelFetch(ways, ivec2(at % ${WAYS_ACROSS}, at / ${WAYS_ACROSS}), 0)).xy;
  }
  void main() {
    float all = 0.0;
    for (int k = 0; k < places - 1; k++) all += length(placeAt(k + 1) - placeAt(k));
    cell_ = floatBitsToUint(vec4(all, 0.0, 0.0, 0.0));
    vec2 cell = vec2(gl_VertexID % sheet.x, gl_VertexID / sheet.x) + 0.5;
    gl_Position = vec4(cell / vec2(sheet) * 2.0 - 1.0, 0.0, 1.0);
    gl_PointSize = 1.0;
  }`;

// THE STROKES ON A CARD. "kit": what a pass is made with (sheets.js). "of": a thing that holds
// dots, on the card; "shown": what the card is told when a thing is what some strokes are asked
// about at a tick; and "forgotten": when those strokes are done with (card.js).
function strokesOn(kit, of, { shown, forgotten }) {
  const { gl, sumOf, reading, gridFor, into, letGo } = kit,
    longs = sumOf(LONG, ONE);

  // THE STROKES, ON THE CARD. It is told "tail": how many ticks long a stroke is at the most. It
  // gives at(thing, tick): for each dot of the thing at that tick, the way it came, as places
  // ("ways": a grid, a row's places one after another; "places": how many), how long that way
  // is ("long": a grid, one cell to a row), and the thing's own sheet at that tick ("now").
  function strokes(told = {}) {
    let tail = toldTail(told),
      ways = null,
      long = null;
    const me = {};
    function at(thing, tick) {
      const on = of(thing),
        n = thing.n,
        K = placesFor(tail);
      if (!ways || ways.cells !== n * K) {
        letGo(ways);
        ways = gridFor(n * K, WAYS_ACROSS);
      }
      if (!long || long.cells !== n) {
        letGo(long);
        long = gridFor(n, ACROSS);
      }
      // where each dot is now; and from that, its reach: the way it came, which the thing says
      const now = on.fill(tick);
      on.way(tick, { places: K, tail, reaches: now.grids[2], asks: null, rows: null }, ways);
      // how long each is
      into(long.frame, ACROSS, long.down);
      gl.useProgram(longs.program);
      reading(longs, [['ways', ways.grid]], 0);
      gl.uniform1i(longs.at('places'), K);
      gl.uniform2i(longs.at('sheet'), ACROSS, long.down);
      gl.bindVertexArray(null);
      gl.drawArrays(gl.POINTS, 0, n);
      shown(me, thing, tick, tail);
      // (and each dot's own chance: strokes.js, "ownOf")
      // (and which rows are one thing's: "layersOf")
      return { n, places: K, ways, long, now, keys: ownOf(thing), layers: layersOf(thing) };
    }
    return {
      at,
      get tail() {
        return tail;
      },
      set: turnedBy('The strokes', {
        tail(ticks) {
          tail = wholeTicks(ticks);
        }
      }),
      // They are no longer wanted: what they kept on the card is given back.
      letGo() {
        letGo(ways, long);
        ways = long = null;
        forgotten(me);
      }
    };
  }

  return strokes;
}

export { strokesOn, WAYS_ACROSS };

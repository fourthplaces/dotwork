/* ============================================================
   A LINE BETWEEN TWO THINGS: for the pages that show a line by itself, and for the tests

   The engine has one maker of a line (src/line.js, "lineOf"), and makes one only inside a change. These make a
   line from two things that hold dots, row for row: so a line may be looked at, and held to what it says, with
   nothing of a change about it. (They are handed the engine's maker, "lineOf", by whoever uses them: a page takes
   the engine by its front door, and a test from its files.)
   ============================================================ */

// A LINE BETWEEN TWO THINGS, drawn aside toward some places ("asides": line.js). "live", which may
// be left out: for each dot, whether it is still drawn aside. It says the two things it goes
// between ("from", "to"), and all that a line says.
const throughBy = lineOf => (from, to, way, began, asides = {}, live = null) => {
  const both = { a: null, b: null, drawn: live },
    line = lineOf(
      {
        n: from.n,
        get retold() {
          return (from.retold || 0) + (to.retold || 0);
        },
        at(tick) {
          both.a = from.at(tick);
          both.b = to.at(tick);
          return both;
        },
        was(tick, ago) {
          both.a = from.was(tick, ago);
          both.b = to.was(tick, ago);
          return both;
        }
      },
      way,
      began,
      asides
    );
  return Object.defineProperties({ from, to }, Object.getOwnPropertyDescriptors(line));
};
// Dots that stand still, as a thing that can be an end: and where they were is where they are,
// said in rows of its own.
const still = d => {
  const were = { x: new Float32Array(d.n), y: new Float32Array(d.n) };
  return {
    n: d.n,
    at: () => d,
    was() {
      were.x.set(d.x.subarray(0, d.n));
      were.y.set(d.y.subarray(0, d.n));
      return were;
    }
  };
};

// THE MAKERS, by the engine's maker of a line: "through", above; "between", a line drawn aside by
// nothing, the straight way; and "still".
const linesBy = lineOf => {
  const through = throughBy(lineOf);
  return { still, through, between: (from, to, way, began) => through(from, to, way, began) };
};

export { linesBy };

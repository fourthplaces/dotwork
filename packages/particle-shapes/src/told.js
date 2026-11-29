/* ============================================================
   WHAT IS TOLD, LAID OVER WHAT IS SETTLED

   Every maker in the engine has its settled numbers, and may be told others by name. A name it has not is REFUSED,
   and never passed over: a slip in a name would otherwise be a setting that silently does nothing. A name told as
   nothing (undefined) is as if it had not been told.

   NOT SAID IS ONE THING: nothing (undefined). A maker that must be told a number settles nothing for it, and says so
   when it is not told.

   AND WHAT MAY BE TURNED WHILE IT PLAYS IS TURNED ONE WAY: set(name, value), on whatever has knobs. A name it has not
   is refused, and so is a value that knob cannot take.
   ============================================================ */
const NOT_SAID = undefined;
// "settled": the names it has, each with what is settled. "told": what was asked over that.
// "whose": what to say is being told, when a name is refused.
function toldOver(settled, told = {}, whose) {
  const out = { ...settled };
  for (const name in told) {
    if (!Object.hasOwn(settled, name)) throw new Error(whose + ' has nothing called ' + name);
    if (told[name] !== undefined) out[name] = told[name];
  }
  return out;
}

// THE KNOBS OF A THING. "whose": what to say is being turned, when a name is refused. "knobs":
// each name with what is done when it is turned: that looks the value over, refuses one it cannot
// take, and keeps it. It gives set(name, value).
const turnedBy = (whose, knobs) => (name, value) => {
  if (!Object.hasOwn(knobs, name)) throw new Error(whose + ' has nothing to turn called ' + name);
  knobs[name](value);
};
// A LENGTH OF TIME, looked over: a number, and not less than none. ("what": what to say it is.)
const notLessThanNone = (value, what) => {
  if (!(Number.isFinite(value) && value >= 0))
    throw new Error(what + ': a number, and not less than none');
  return value;
};

export { NOT_SAID, toldOver, turnedBy, notLessThanNone };

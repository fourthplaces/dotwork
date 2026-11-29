/* ============================================================
   A SUM SAID IN WORDS

   THIS FILE IS THE FORK'S (packages/particle-shapes). A shape nobody has described yet can still be
   said, if the book says its sums: "sin(3 * tau * t)". This file reads such a sum once and gives
   back something that works it out, for whatever numbers its letters stand for.

   A book is words on a page, and may come from anywhere, so a sum is READ here, sign by sign, and
   never handed to the language to run. What a sum may hold:
     numbers    1, 0.25, .5
     letters    whichever the asker allows ("t"; "u" and "v"), and pi and tau
     signs      + - * / ^ and brackets
     workings   sin cos tan abs sqrt exp log floor sign (of one number), min max pow (of two)

   It takes from: nothing.
   ============================================================ */

const KNOWN = { pi: Math.PI, tau: Math.PI * 2 };
const WORKINGS = {
  ...{ sin: [1, Math.sin], cos: [1, Math.cos], tan: [1, Math.tan], abs: [1, Math.abs] },
  ...{ sqrt: [1, Math.sqrt], exp: [1, Math.exp], log: [1, Math.log], floor: [1, Math.floor] },
  ...{ sign: [1, Math.sign], min: [2, Math.min], max: [2, Math.max], pow: [2, Math.pow] }
};

// A SUM, READ. "words": the sum as it is said (a number is a sum too). "letters": the names it may
// use, in the order their numbers will be handed over. "whose": what to call it if it is refused.
// Given back: (numbers, one for each letter) => what the sum comes to.
function summed(words, letters, whose = 'A sum') {
  if (typeof words === 'number' && Number.isFinite(words)) return () => words;
  if (typeof words !== 'string' || !words.trim())
    throw new Error(whose + ' must be a sum in words, like "sin(tau * t)", or a number');
  const signs = words.match(/\s*(\d*\.?\d+(?:e[-+]?\d+)?|[a-z_]\w*|[-+*/^(),]|\S)/gi) || [];
  let at = 0;
  const refused = why => new Error(whose + ' could not be read (' + why + '): ' + words);
  const next = () => (at < signs.length ? signs[at].trim() : null),
    taken = () => signs[at++].trim(),
    must = sign => {
      if (next() !== sign) throw refused('a ' + sign + ' was looked for');
      at++;
    };
  // (each of these gives back a working: (numbers) => a number)
  const added = () => {
    let left = timed();
    while (next() === '+' || next() === '-') {
      const sign = taken(),
        a = left,
        b = timed();
      left = sign === '+' ? n => a(n) + b(n) : n => a(n) - b(n);
    }
    return left;
  };
  const timed = () => {
    let left = signed();
    while (next() === '*' || next() === '/') {
      const sign = taken(),
        a = left,
        b = signed();
      left = sign === '*' ? n => a(n) * b(n) : n => a(n) / b(n);
    }
    return left;
  };
  const signed = () => {
    if (next() === '-') {
      at++;
      const a = signed();
      return n => -a(n);
    }
    const a = one();
    if (next() !== '^') return a;
    at++;
    const b = signed();
    return n => Math.pow(a(n), b(n));
  };
  const one = () => {
    const sign = next();
    if (sign === null) throw refused('it stops short');
    at++;
    if (sign === '(') {
      const a = added();
      must(')');
      return a;
    }
    if (/^[\d.]/.test(sign)) {
      const number = Number(sign);
      if (!Number.isFinite(number)) throw refused(sign + ' is no number');
      return () => number;
    }
    if (!/^[a-z_]/i.test(sign)) throw refused('a ' + sign + ' is out of place');
    const which = letters.indexOf(sign);
    if (which >= 0 && next() !== '(') return n => n[which];
    if (Object.hasOwn(KNOWN, sign) && next() !== '(') return () => KNOWN[sign];
    const working = Object.hasOwn(WORKINGS, sign) && WORKINGS[sign];
    if (!working)
      throw refused(
        sign + ' is not known here; there are ' + [...letters, ...Object.keys(KNOWN)].join(', ')
      );
    must('(');
    const a = added();
    if (working[0] === 1) {
      must(')');
      return n => working[1](a(n));
    }
    must(',');
    const b = added();
    must(')');
    return n => working[1](a(n), b(n));
  };
  const all = added();
  if (at < signs.length) throw refused('a ' + next() + ' is out of place');
  return (...numbers) => all(numbers);
}

export { summed };

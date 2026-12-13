/* ============================================================
   PARTICLE BEHAVIOURS, PUT TOGETHER: many author-written behaviours over one set of marks, each
   mark with at most one owner, and reactions laid over what the owner posed.

   Pure: it takes nothing from any other file, keeps no time and no chance, and knows no behaviour
   by name. Behaviours are trusted code, handed in already made.

     a behaviour   { bound, depth?, begin(time, environment), pose(i, mark) }
     a reaction    { bound?, begin?(time, environment), pose(i, mark) }

   Who has which mark is settled once, at the binding: the first behaviour listed whose `bound` has
   it and which is eligible for it. A frame is then: begin once, then pose for each mark:
   its owner, then the modifiers as listed, then the constraints as listed (so a constraint such as
   a pinned root has the last word). Reactions touch only owned marks: to hold or react on a mark
   that nothing else moves, give it an owner whose pose leaves it be.
   ============================================================ */
const isObject = v => v !== null && typeof v === 'object',
  covers = (list, count) => isObject(list) && Number.isInteger(list.length) && list.length >= count;

// (every mistake is told at the binding, not at the first frame)
function check(entry, count, names, parts, reaction) {
  const name = entry?.name, part = entry?.part;
  if (typeof name !== 'string' || !name.trim()) throw new TypeError('every behaviour and reaction needs a name');
  if (names.has(name)) throw new TypeError('the name "' + name + '" is used twice');
  names.add(name);
  const fail = why => {
    throw new TypeError('"' + name + '" ' + why);
  };
  if (!isObject(part) || typeof part.pose !== 'function' ||
    (reaction ? part.begin !== undefined && typeof part.begin !== 'function' : typeof part.begin !== 'function') ||
    (!reaction && !part.bound))
    fail(reaction ? 'is a reaction and must give { bound?, begin?, pose }'
      : 'is a behaviour and must give { bound, begin, pose }');
  if (parts.has(part)) fail('hands in a part already listed under another name');
  parts.add(part);
  if (part.bound !== undefined && !covers(part.bound, count)) fail('has a bound mask shorter than the marks');
  if (!reaction && part.depth != null && !covers(part.depth, count)) fail('has depths shorter than the marks');
  if (entry.eligible !== undefined && typeof entry.eligible !== 'function')
    fail('has an eligible that is not a function');
}

export function bindParticleBehaviors(count, entries, options = {}) {
  if (!Number.isInteger(count) || count < 0) throw new RangeError('count must be a whole number, 0 or more');
  if (!isObject(options)) throw new TypeError('options must be an object');
  const { eligible, modifiers = [], constraints = [], ...unknown } = options;
  if (Object.keys(unknown).length) throw new TypeError('unknown option: ' + Object.keys(unknown).join(', '));
  if (eligible !== undefined && typeof eligible !== 'function') throw new TypeError('eligible must be a function');
  if (![entries, modifiers, constraints].every(Array.isArray))
    throw new TypeError('behaviours, modifiers and constraints must be lists');
  const taken = new Set(), parts = new Set();
  for (const entry of entries) check(entry, count, taken, parts, false);
  for (const entry of [...modifiers, ...constraints]) check(entry, count, taken, parts, true);

  const names = Object.freeze(entries.map(entry => entry.name)),
    posers = entries.map(entry => entry.part),
    // (0 for none: one byte where that holds every owner)
    owner = entries.length <= 255 ? new Uint8Array(count) : new Uint32Array(count),
    bound = new Uint8Array(count);
  let depth = null;
  for (let i = 0; i < count; i++)
    for (let j = 0; j < entries.length; j++) {
      const entry = entries[j], part = posers[j];
      if (!part.bound[i] || (eligible && !eligible(i, entry.name)) || (entry.eligible && !entry.eligible(i)))
        continue;
      owner[i] = j + 1;
      bound[i] = 1;
      if (part.depth?.[i] >= 0) {
        depth ??= new Float32Array(count).fill(-1);
        depth[i] = part.depth[i];
      }
      break;
    }

  // (each reaction's own marks, settled now: only owned ones)
  const reactions = [...modifiers, ...constraints].map(({ part, eligible: may }) => {
    const mask = new Uint8Array(count);
    for (let i = 0; i < count; i++)
      if (owner[i] && (!part.bound || part.bound[i]) && (!may || may(i, names[owner[i] - 1]))) mask[i] = 1;
    return { part, mask };
  });
  const begun = [...posers, ...reactions.map(r => r.part).filter(part => part.begin)];

  return {
    count,
    names,
    owner,
    bound,
    depth,
    ownerName: i => (owner[i] ? names[owner[i] - 1] : null),
    begin(time, environment) {
      for (let j = 0; j < begun.length; j++) begun[j].begin(time, environment);
    },
    pose(i, mark) {
      const k = owner[i];
      if (!k) return false;
      posers[k - 1].pose(i, mark);
      for (let j = 0; j < reactions.length; j++)
        if (reactions[j].mask[i]) reactions[j].part.pose(i, mark);
      return true;
    }
  };
}

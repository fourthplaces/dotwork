// THE STAGE: the one way in. A canvas with a picture playing on it.
//
// Everything a page used to set for itself is settled here, once (SETTLED). A page says what is shown and by which wind:
//
//     const stage = createStage(canvas, [every scene that will be shown]);
//     stage.show(scene, 'swirl');
//     stage.run();
//
// (This file is joined on to the four sources by build.mjs; createGame, createView, layersFile, WINDS and windsFile are theirs.)

// WHAT IS SETTLED. Each was settled by Craig's eye on the winds playground (demos/winds), 21 November.
//   EVERY ONE OF THEM MAY BE GIVEN TO createStage, to have it otherwise on one stage. All but seven may also be turned
//   while it plays (stage.set). Those seven decide what the stage is made of, and are marked "(made)": how many
//   particles there are, the palette and its colours, how far apart the layers were made to stand.
const SETTLED = {
  // the engine
  budget: 48000,        // (made) the most particles a scene may have
  nearby: 0.08,         // how close to its place the ether puts a new particle
  sight: 0,             // a travelling particle is seen all the way (a journey has its own fade)
  amount: 2.5,          // how many particles for the paint there is
  closeness: 0.2,       // how far from their places particles settle
  wandering: 0.3,       // how much a settled particle roams
  flow: 1,              // how fast paint runs along its lines (a river, a sky): 1 as each line says, 0.5 half as fast, 0 still
  sway: 1,              // how fast things swing: wings, a boat's rocking, strokes that slide, a line that goes to and fro. The same way
  apart: 1.6,           // (made) how far apart in depth a scene's layers stand
  colours: 64,          // (made) one palette for every scene of a book, so a change of scene is an ordinary one
  // a change of scene
  journey: 6,           // seconds a journey takes, and so how quick a change of scene is: a wind's waits are shares of it. (6 at first. Then 2: Craig, 22 November: "the transitions should be pretty quick ... Since it's all faded out, we can be a little bit more quick about this." Then 6 again: Craig, 24 November, of the storybook: "I would love the transitions to feel more like wind; right now they're too fast. And I can't really see what's going on.")
  fade: 0.6,            // how much of a particle is lost to sight on its way: six tenths. It dims as it leaves, is seen that dimly all the way, and comes up in full only where its place is. (0.85 at first; then 1, all of it, so that nothing of the wind was seen. Craig, 24 November: "I can't really see what's going on.")
  leaves: 1,            // seconds paint takes to dim when it leaves the place it was, whether it is to be used again or not. (It was a share of the way, three tenths: half of a boat's dots went more than her own width in plain sight. Craig, 23 November: "they should just fade out ... Or split apart even further." Then 0.3 seconds; and 1 with the slower journey, 24 November.)
  comes: 0.33,          // seconds paint takes to come up, once it is in its place: after a journey, or new
  wind: 'ribbons',      // the wind a change comes by, if it names none
  away: 'fade',         // how paint goes that nobody has a place for, if the wind does not say (it goes out where it is; 'dust' at first, each pushed its own way and four seconds in going): 'dust', 'fade', 'rise', 'fall', 'scatter' (winds.js, AWAYS)
  // the drawing
  dab: 0.7,             // a particle is a dab of paint
  size: 0.6,            // how large (0.88 at first; Craig, 21 November: "making the dots more thin. Just so that they feel a little bit more subtle")
  fewer: 1,             // (made) how much the number of particles follows the size of the picture (0: not at all; 1: a picture half as wide has half as many)
  fewest: 0.3,          // (made) but never less than this share of them
  sizeAt: 495,          // the size of picture that "size" was settled at (pixels to one unit of the scene; the playground on Craig's screen). On a smaller picture a dab is smaller by the same share, so a phone's picture is the same picture, smaller. (0: a dab is the same size on any picture, as it was.) Craig, 21 November, on his phone: "Yes, right size"
  deep: 1,              // how much a dab's size follows how far off it is (1: as the view makes everything at that depth; 0: hardly). Craig, 21 November, having tried both: "Depth is better"
  turned: 0,            // how far round the view is turned, in turns of a circle (0: straight on, as a book is read). For looking: the scene is a place with depth, seen from the front.
  tilted: 0,            // ... and how far it is tipped up or down, the same way (0: level)
  longest: 6,           // the longest a moving dab is drawn, in its own widths (four at 0.88: the same length of stroke, thinner)
  bright: 2,            // (made) every colour that much brighter ...
  strong: 1.65,         // (made) ... and that much stronger
  dark: 1,              // darker further back (not for a scene that shows depth by haze)
  fill: 0.96,           // how much of its canvas a scene fills
  drawing: 'card',      // who draws it: 'card' (the graphics card, every dab at once) or 'canvas' (the browser, a line stroked for each). Either paints the very same dabs (dabs.js). Where the card cannot draw, the browser does. (Craig, 21 November, of the two side by side: "Yes, the same"; "Yes, settle it")
  pickAtOnce: 5000,     // how many particles pick their new place in one step of a change (all at once froze the picture for a fifth of a second)
};

// THE CLOCK. Two rules.
//   1. The picture keeps time with the world: as many seconds go by in it as have gone by. A picture that took long
//      to make is followed by more than one step of the rules, none longer than a thirtieth of a second (a longer step
//      is not safe for them), up to three. So down to ten pictures a second it keeps time; slower than that it plays
//      slower, and says so by its numbers ("took").
//        (It used to count no more than a thirtieth of a second for any picture, whatever had gone by: at twenty
//         pictures a second, as on a slow phone, everything played at two thirds of its speed. Astra, 21 November.)
//   2. Work that is not a picture takes no time in the picture. Showing a scene, or making one, is tens of thousandths
//      of a second in which no picture is drawn. What it took is told to the clock ("out"), or the clock times it
//      ("apart"), and that much of the time gone by is not counted, in whichever picture it turns up. So the picture
//      pauses for the work and does not then leap to catch up.
//        (It was counted. A tap held the picture still for 80 to 140 thousandths of a second and the next picture then
//         took three steps at once. Craig, 22 November, again and again: "janky", "still flashing". It only happens
//         live: every film of it, taken step by step, was smooth. Claude first set the clock back a sixtieth of a
//         second at the next picture. Astra, reviewing: the moment a picture is stamped with may be old already, so
//         the leap came one picture later; a sixtieth is not what every screen keeps; and a scene the engine shows by
//         itself did not pass that way at all. Held now by test/clock.test.mjs, with a clock that is told the time.)
// "tick": a picture is to be made at this moment (thousandths of a second). It says how many seconds go by in it and in
// how many steps. "timeNow": what tells the time, for "apart".
// WHAT A PAGE'S ADDRESS MAY SAY: any settled number or name, by its name ("...?flow=0.3&journey=3&away=rise"). For trying things by eye,
// on any page, the same way. Give what this returns to createStage.
//   (Each page had its own list of the names it would take, and no two lists were alike.)
function settledFrom(search) { return Object.fromEntries([...new URLSearchParams(search)].filter(([k, v]) => v !== '' && (typeof SETTLED[k] === 'string' || (typeof SETTLED[k] === 'number' && isFinite(Number(v))))).map(([k, v]) => [k, typeof SETTLED[k] === 'string' ? v : Number(v)])); }

function createClock(timeNow = () => performance.now()) {
  let last = null, owed = 0;
  const out = took => { owed += Math.max(0, took); };
  const apart = work => { const from = timeNow(); try { return work(); } finally { out(timeNow() - from); } };
  // (Work done before the first picture is owed by no picture: there was no picture for it to hold up.)
  const tick = now => { if (last === null) owed = 0; const gone = last === null ? 0 : Math.max(0, now - last), less = Math.min(owed, gone); last = now; owed -= less;
    const dt = Math.min(0.1, (gone - less) / 1000); return { dt, steps: Math.ceil(dt / 0.034) }; };
  return { tick, out, apart };
}

function createStage(canvas, scenes, wants = {}) {
  const S = { ...SETTLED, ...wants };
  const palette = layersFile.share(scenes, S.colours);
  // A SMALL PICTURE HAS FEWER PARTICLES. Craig, 22 November, with a story on a phone: "performance is really bad", and:
  // "we don't need to increase brightness, just reduce particle count." A phone's picture is well under half as wide
  // as the one all this was settled on, and its dabs are sized to it already (see "fit"); so it is made of as many
  // fewer particles as it is narrower. Everything has its share fewer, a character with the rest. It is settled once,
  // when the stage is made: a picture that changes size afterwards keeps the count it began with.
  const unitOf = (w, h) => S.fill * Math.min(w / 2.4, h / (2.4 * 0.75)), smallOf = unit => S.sizeAt > 0 && unit > 0 ? Math.min(1, unit / S.sizeAt) : 1;
  S.share = Math.max(S.fewest, Math.min(1, smallOf(unitOf(canvas.clientWidth, canvas.clientHeight)) ** S.fewer));
  // ("engine": another engine may be given to play the same stage, for trying one beside the other: it is made, and
  //  asked, exactly as the settled one is.)
  const game = (wants.engine || createGame)(palette.universe, { budget: Math.round(S.budget * S.share), nearby: S.nearby, sight: S.sight, path: S.journey, pathFade: S.fade, pathLeaves: S.leaves, comes: S.comes, pickAtOnce: S.pickAtOnce });
  game.amount = S.amount * S.share; game.closeness = S.closeness; game.wandering = S.wandering; game.pace = S.flow; game.swinging = S.sway;
  // THE DRAWING. There may be two, of the same picture: the browser's (draw.js) and the graphics card's (draw-card.js).
  // Each is made when first asked for, and dressed alike with what is settled. A canvas can be drawn on in one way
  // only, so the second is given a canvas of its own, a twin of the first in the same place; the one not in use is hidden.
  const sights = {}, name = canvas.id; let sight, view;
  const dress = s => { const v = s.view; v.spin = false; v.yaw = S.turned * 2 * Math.PI; v.pitch = S.tilted * 2 * Math.PI; v.depth = false; v.deep = S.deep;
    v.dab = S.dab; v.size = S.size; v.dabMost = S.longest; v.darkFrom = -0.7 * S.apart; v.darkOver = 2.2 * S.apart;
    s.recolour(([r, g, b]) => { const lit = [r, g, b].map(v => Math.min(255, v * S.bright)), grey = 0.2126 * lit[0] + 0.7152 * lit[1] + 0.0722 * lit[2];
      return lit.map(v => Math.max(0, Math.min(255, grey + (v - grey) * S.strong))); }); };
  const make = (how, on) => how === 'card' ? createCardView(on, game, palette.universe) : createDabView(on, game, palette.universe);      // (either paints the same dabs: dabs.js)
  const drawWith = how => {
    if (!sights[how]) { let on = canvas, s = null;
      // (what a page listens for on its canvas is not on a twin: the settled drawing has the page's own canvas)
      if (sight) { on = canvas.cloneNode(false); on.removeAttribute('id'); canvas.after(on); }
      try { s = make(how, on); } catch (error) { console.warn('particle-game: ' + error.message); }
      if (!s) { if (on !== canvas) on.remove();
        // THE CARD CANNOT DRAW HERE (an old phone or browser). If nothing is drawing yet, the browser draws, as it always could.
        if (how !== 'card' || sight) throw new Error('This browser cannot draw with the graphics card');
        how = 'canvas'; s = make(how, canvas); }
      s.canvas = on; dress(s); sights[how] = s; }
    S.drawing = how;
    const dark = view ? view.dark : S.dark; sight = sights[how]; view = sight.view; view.dark = dark;
    // (The one in use has the canvas's name, so that what a page's styles say of it holds for either.)
    for (const k in sights) { const c = sights[k].canvas; c.style.display = 'none'; c.removeAttribute('id'); }
    if (name) sight.canvas.id = name; sight.canvas.style.display = '';
    if (going) fit(); };
  const everyView = turn => { for (const k in sights) turn(sights[k].view); };

  let going = false;
  drawWith(S.drawing);

  // A scene as the game wants it, as it stands on this stage: its entities (every layer is one) and their shapes.
  // (Kept: a scene is made so once.) "some": only these of its layers, the rest still there for one to stand on.
  // (And whether it shows depth by haze is remembered with what was made of it: see "showScene".)
  const made = new WeakMap(), told = (of, one) => { if (of.haze) one.hazy = true; return one; };      // (said on what was made, so that a copy of it says so too)
  const scene = (of, some) => { if (some) return told(of, layersFile.scene({ ...of, apart: S.apart, layers: some, among: of.layers }, palette.names));
    if (!made.has(of)) made.set(of, told(of, layersFile.scene({ ...of, apart: S.apart }, palette.names))); return made.get(of); };
  // The same scene's shapes on the page, with no frames said: for a page that only wants to look at them.
  const shapes = of => layersFile.shapes({ ...of, apart: S.apart }, palette.names);
  const windOf = by => windsFile.settings((typeof by === 'string' ? WINDS[by] : by) || WINDS[S.wind], { away: S.away });
  // SHOW a scene, by a wind ("by": a wind's id, or a wind; left out, the settled one). What is in the next scene too
  // (the same id) is taken from where it is to where the next scene has it, by the game, with its paint.
  // (Either is work that is not a picture: see THE CLOCK.)
  const clock = createClock();
  let darkTo = S.dark, shown = false, hazy = false;
  const put = (made, by) => { hazy = !!made.hazy; darkTo = hazy ? 0 : S.dark; if (!shown) view.dark = darkTo; shown = true; game.show(made, windOf(by)); };
  const showScene = (made, by) => clock.apart(() => put(made, by));
  const showShapes = (list, by) => clock.apart(() => game.show({ shapes: list }, windOf(by)));
  // (How much darker things are further back differs from scene to scene. It goes over to the new scene's by degrees,
  //  through the change: set at once, everything in place grew lighter or darker at the click.)
  //  ONE WAY, whichever way a scene comes to be shown: "show" is "showScene" of what "scene" makes.
  //  ("show" set it and "showScene" did not: a page that made a scene itself and showed it had the last scene's dark. Astra, 22 November.)
  const show = (of, by) => clock.apart(() => put(scene(of), by));
  // EVERY SCENE IS MADE BEFORE THE FIRST IS SHOWN, and the game is told them all ("fits"): so how much paint each thing
  // has is settled once for the whole story, and a beat shown for the first time has only to be shown, not made as well.
  //   (They were made as each was first shown: a tap held the picture 80 to 140 thousandths of a second. Then ahead, on
  //    a timer, while the first beat played: that moved the work into the picture's first seconds, by a number that was
  //    a guess. Astra, 22 November: gaps of 22 to 28 thousandths between pictures. Now it is before there is a picture.)
  game.fits(scenes.map(of => scene(of)));

  // The canvas may change size: the scene is fitted to it again.
  // A DAB IS SIZED TO THE PICTURE. Craig, 21 November, seeing the book on a phone: "the strokes can be much, much smaller
  // on device". A dab was so many pixels wide whatever the picture's size: on a phone the picture is a third as wide
  // and its dabs were not, so each was three times too large for it.
  let small = 1; const sized = () => everyView(w => { w.size = S.size * small; });
  const fit = () => { sight.resize(); const unit = unitOf(view.width, view.height); view.zoom = unit / (Math.min(view.width, view.height * 1.1) * 0.36);
    small = smallOf(unit); sized(); };
  // RUN: keep it playing. "each" is called once before every picture, with the seconds that go by in it (which the rules
  // may take in up to three steps), for a page that moves things itself.
  const took = { rules: 0, drawing: 0 };      // how long a step of the rules and a picture have been taking, in thousandths of a second (evened out)
  function run(each) { if (going) return; going = true; fit(); window.addEventListener('resize', fit);
    // (A scene the engine shows by itself, in a step, is the same work that is not a picture: the engine shows it
    //  through the clock, which times it.)
    game.showing = clock.apart;
    const frame = now => { const { dt, steps } = clock.tick(now); if (each) each(dt); view.dark += (darkTo - view.dark) * Math.min(1, dt * 0.7);
      const t0 = performance.now(); for (let n = 0; n < steps; n++) game.step(dt / steps); const t1 = performance.now(); sight.draw(); const t2 = performance.now();
      if (steps) took.rules += ((t1 - t0) / steps - took.rules) * 0.1; took.drawing += (t2 - t1 - took.drawing) * 0.1; requestAnimationFrame(frame); };
    requestAnimationFrame(frame); }

  // For trying things (a playground's knobs): the settled values may be turned on one stage, by the same names.
  const TURN = { flow: v => { game.pace = v; }, sway: v => { game.swinging = v; }, journey: v => { game.tune({ path: v }); }, fade: v => { game.tune({ pathFade: v }); }, leaves: v => { game.tune({ pathLeaves: v }); }, comes: v => { game.tune({ comes: v }); }, nearby: v => { game.tune({ nearby: v }); }, sight: v => { game.tune({ sight: v }); }, pickAtOnce: v => { game.tune({ pickAtOnce: v }); },
    wind: () => {}, away: v => { if (!windsFile.aways[v]) throw new Error('There is no way of going called ' + v); }, dark: v => { if (!hazy) darkTo = v; }, fill: v => { S.fill = v; if (going) fit(); },      // (wind: the next change that names none comes by it)
    longest: v => everyView(w => { w.dabMost = v; }),
    dab: v => everyView(w => { w.dab = v; }), size: v => { S.size = v; sized(); }, sizeAt: v => { S.sizeAt = v; if (going) fit(); }, drawing: v => drawWith(v), deep: v => everyView(w => { w.deep = v; }), turned: v => everyView(w => { w.yaw = v * 2 * Math.PI; }), tilted: v => everyView(w => { w.pitch = v * 2 * Math.PI; }), amount: v => { game.amount = v * S.share; },      // (as when the stage was made: a small picture has its share of it)
    closeness: v => { game.closeness = v; }, wandering: v => { game.wandering = v; } };
  const set = (name, value) => { if (!(name in SETTLED)) throw new Error('The stage has nothing called ' + name + ' to turn');
    if (!TURN[name]) throw new Error(name + ' is settled when the stage is made: give it to createStage'); TURN[name](value); if (name !== 'drawing') S[name] = value; };

  return { show, scene, showScene, shapes, showShapes, run, fit, set, settled: S, game, palette, took, get view() { return view; }, get sight() { return sight; } };
}

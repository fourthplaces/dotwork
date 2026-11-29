/* ============================================================
   THE KINDS OF RIVER a page turn may go by

   Craig, of every river having one stream through the middle: "it's all going into the middle ... it looks like
   basically the same thing ... It should kind of squirrel around any parts at any point of the page. So, can I see a
   bunch of paths? Maybe we can play around with a few." Each kind is only what a river is told (rivers.js):

     how many STREAMS there are    more than one, and the page is shared out among them: each stream has its own rivers
                                   and its own delta, and paint goes by the stream that claims it, to a place that
                                   stream reaches
     what COURSE a stream takes    across (from where the paint is toward where it goes), wandering (it turns as it
                                   goes), winding (a long line that swings from side to side), swirling (it goes
                                   round and round, in or out), with a loop (it goes across, and makes one whole turn
                                   on its way), or ANY: each stream its own, taken by chance, and long or short by
                                   chance

   Craig: "I almost want to see one swirl around the screen. I mean, wind kind of has many different dynamic patterns ...
   So one might take a really long path. One might take a really short path. One might dance a little bit before it
   makes it to its journey. Like going on a little fun ride." "Like some swirlies."
   ============================================================ */

// Each with a name to ask for it by ("id"), what to call it on a page ("label"), and what a river
// is told to be of this kind ("how").
const RIVERS = [
  {
    id: 'middle',
    label: 'One stream, through the middle',
    how: { streams: 1, course: 'across', turns: 0, aside: 0, bends: 0.1 }
  },
  {
    id: 'lying',
    label: 'One stream, lying any way',
    how: { streams: 1, course: 'across', turns: 3.2, aside: 0.5 }
  },
  { id: 'wander', label: 'One stream, wandering', how: { streams: 1, course: 'wander' } },
  { id: 'wind', label: 'One long winding stream', how: { streams: 1, course: 'wind' } },
  { id: 'two', label: 'Two streams', how: { streams: 2, course: 'across', turns: 3.2 } },
  {
    id: 'three',
    label: 'Three streams, wandering',
    how: { streams: 3, course: 'wander', areas: 4 }
  },
  { id: 'windings', label: 'Two winding streams', how: { streams: 2, course: 'wind', areas: 4 } },
  {
    id: 'many',
    label: 'Many small rivers',
    how: { streams: 6, course: 'across', turns: 3.2, areas: 3, parts: 2 }
  },
  { id: 'swirl', label: 'One stream, swirling round', how: { streams: 1, course: 'swirl' } },
  { id: 'loops', label: 'Two streams, each with a loop', how: { streams: 2, course: 'loop' } },
  {
    id: 'own',
    label: 'Three streams, each its own way',
    how: { streams: 3, course: 'any', areas: 4 }
  },
  {
    id: 'owns',
    label: 'Five streams, each its own way',
    how: { streams: 5, course: 'any', areas: 3, parts: 2 }
  }
];

// THE FORK'S: THREE WAYS ACROSS THAT ARE NOT RIVERS (Craig, 29 November: "a different particle
// transition too"). They are asked for by name as a river is, and are never taken by chance.
//   straight   no river: every dot goes straight to its place (what is most often called a morph)
//   burst      every dot is thrown out from the middle of what it leaves, into a loose cloud, and
//              then gathers to its place (turn.js, "burstBetween")
//   whirl      every dot is carried round one whirl, the quicker the nearer its middle, as what
//              goes round a drain is (turn.js, "whirlBetween"; line.js, "whirledAt")
const OTHER_WAYS = [
  { id: 'straight', label: 'No river: straight to its place', how: { way: 'straight' } },
  { id: 'burst', label: 'Thrown out, and gathered', how: { way: 'burst' } },
  { id: 'whirl', label: 'Carried round a whirl', how: { way: 'whirl' } }
];

// AND TO ASK FOR NO ONE KIND: any of them, by chance, at each turn.
const ANY_RIVER = { id: 'chance', label: 'any kind of river, by chance' };

export { RIVERS, OTHER_WAYS, ANY_RIVER };

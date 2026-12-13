# What counts as a good first render?

A person draws once, gives any labels and arrows they want, then sees a living painting. Count how often they would keep that first result without changing the interpretation or motion. Save the first result before any corrections. Track how many automatic repair passes it took separately.

The [Field Book](brushwork-field-book.md) is a development set. Its twenty paintings have already influenced the motion rules. The examples run in the JavaScript particle engine. We supplied several silhouettes, attachment points and paths by hand. The tests tell us how the player handles those guides. They cannot tell us whether a director could have inferred them.

## Proposed path from drawing to preview

1. **Read the drawing.** Keep the doodle, words, arrows and swirls separate. An arrow can tell the river which way to run without becoming a visible streak. Preserve deliberate shapes and the spaces between them.
2. **Make the first illustration.** Save the first untouched output as a clean still and judge one-shot acceptance on it. You may then explore five alternatives. Use the illustration to choose color, scale, placement and stroke direction. Compare the silhouette to the drawing before adding motion.
3. **Give each feature a job.** The director proposes a stable identity, outline, depth, attachments, freedom of movement, and how to expose paint behind it. Record which clues came from the artist, the illustration and a default. One visible mark has one owner. A breeze can reach several owners. A painted reflection belongs to the receiving surface and takes its light from a source.
4. **Choose the smallest useful behavior.** Let the director provide geometry and intent. Let the engine choose the mechanics and paint the dabs. A quiet wall gets tiny pigment movement. The chimney can release smoke. Allow a strong current only inside a known channel. If a boundary is uncertain, keep the pigment quiet and flag the missing guide. A second pass can request just that guide.
5. **Rehearse the motion.** Lock the camera. Compare several times in both Dots and Brushwork. Follow a large shape as well as several marks inside it. Check the area it vacates. Restore parallax and check occlusion. If a check fails, retry that entity with the same illustration and seed. Preserve untouched entities and report any unresolved issue.
6. **Show the result.** Save the sketch, illustration, guide version, seed, initial clip, checks and any correction together. Make one change at a time so the cause is legible.

## Sketch check and benchmark

A sketch seed in the service runs one vision interpretation. The model states the intent, the key features to preserve and why. SketchGuidance then sets how closely to follow the drawing.

| Drawing | Guidance |
| --- | --- |
| Gestures, such as a stick figure that becomes a person in the same pose | 40% |
| Compositions, such as a thin coin, pines and a stream spilling over the right rim, still recognizable with more trees | 70% |
| Finished drawings and deliberately sparse symbolic diagrams, such as butterfly markings or golden thread connections | 95% |
| Fallback | 70% |

A supplied `referencePull` overrides these values, including an explicit 0 or 0.4. Drift controls paint and style independently. The percentages guide generation and do not measure any score.

In the interactive demo only, you can circle areas, version your notes and try five alternatives. Keep the same recognition benchmark for each and judge style separately. Notes do not automatically edit the painting.

## Rules that should travel

| Artist observation | What a new drawing needs | What to check |
| --- | --- | --- |
| A hill rolls like fabric or a house drifts | A solid support, with separate attachments for grass, shutters or smoke | Stable ridge, walls and roots while tips or smoke move |
| Clouds shimmer in place | A moving bank, a clean sky behind it and a foreground skyline | Broad and fine paint travel in the same direction. No pale copy remains |
| A blue shadow flows | Banks, a shoreline and one downstream direction | Dry paint stays out of the current. A stroke bends along the path |
| A bird or cape looks stiff | A body path, joints or pins, free tips and hidden paint | Wings stay connected. The hem lags the shoulders. No double silhouette |
| Light sits on the image | A source, a receiver and a response to changing distance, slope or mist | Glow follows its owner. Ripple fronts move away from each contact |
| Lights all pass in front | Separate depth for rooted layers and moving entities | A light can pass behind a blade and illuminate another one |
| A spiral freezes or turns backward | A center, plane, outline and signed turn, with the artist's direction taking priority | Both halves turn about the same point. Far stars can stay quiet |

## How to learn from reviews

Use three variations of one problem to tell a rule from a local choice. For water, compare a snowy stream, a winding marsh and a moonlit lake. The common rule is where water may move. The river has downstream travel and the lake has surface waves. A single speed or direction across all three would erase the difference.

Record each correction under the earliest stage that could have prevented it. A misplaced bank is an interpretation error. A correct bank with strokes crossing it is an engine error. A convincing current that feels too busy is an art direction choice. Preserve the rejected example as a regression case.

For the next evaluation, reserve fresh sketches before tuning. Include an unfamiliar combination such as a sky reflected in wet pavement, grass in front of a lit window, or a footbridge across a stream. Freeze the rules, generate one result per sketch and review them together without giving the director the answers. Record first-view keep, small adjustment or redraw alongside the failure stage and time to preview. Once discussed, retire those examples into the development set. Report actual counts, including failures and abstentions.

The open question is how often the director supplies the right guides unaided. A successful replay of hand-guided paintings cannot answer it.

## What happens if we remove the guides?

On 12 December we replayed six familiar pictures twice. The first run kept the illustration, scene kind and horizon. The second included the supplied outlines, paths, depth planes and settings. We measured the same engine with a fixed camera at 0, 1, 2, 4 and 6 seconds. Removing several inputs at once tests dependence on the plan as a whole. This is a diagnostic on known pictures.

| Picture | Kind and horizon only | With the plan |
| --- | --- | --- |
| Poplar Road | The median maximum displacement of 901 marks within the house was 3.93 px | 0.08 px, with the largest displacement 0.11 px |
| September Wheat | No separately moving cloud bank | 1,733 visible cloud marks sampled in the upper sky advanced a median 64.5 px in six seconds |
| Above the Bluffs | No paint assigned to a bird rig | 13,370 marks attached to body or wings |
| Lanterns | No marks changed depth | 1,500 marks changed depth by more than 0.002, across 30 lights |
| A Moonlit Mile | The conservative fallback left the lake still | 8,571 water marks, with a median maximum displacement of 5.16 px |
| Spiral Sea | 8,790 out of 8,791 sampled marks turned counterclockwise | 8,788 out of 8,788 turned counterclockwise |

Measure travel in the 960 × 720 painting, using the middle path sample. The spiral check used visible marks 50 to 210 px from the illustrated core at the start, and the sign of their turn after six seconds. The engine estimated the core in the first run. The default turn already matches this painting. The result says nothing about whether it can read an unfamiliar artist's preferred direction.

The largest immediate opportunity is to generate and verify ownership and geometry. Start with the house and water boundaries. They are easy to check against the source and a wrong answer is conspicuous. Then try joints and overlapping objects. Keep the evaluation separate from the examples used to make these choices.

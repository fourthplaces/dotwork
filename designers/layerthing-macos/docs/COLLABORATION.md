# How the designer and Claude work together

The ideas this app is built around, and what each one means in the app. They
came with the roots-art project and belong here, because this is where the
designer and Claude meet.

Source: Bao To, "The Collaborative Thinking Model for Automating Creative Work",
https://www.baothiento.com/writings/creative-autonomy. These notes were written
from a summary of that essay, not its full text. Check the original before
quoting it.

## The ideas

| Idea | In the app |
|---|---|
| **The idea is found by making.** Goals change as pictures come back. Nobody needs a full brief first | A look starts as a canvas and a few dials. Files reload as they change, so each try costs seconds |
| **Steer through material.** Saved pictures, edits and abandoned tries direct Claude without a new prompt | The Activity tab records every change by either side. `activity.list` gives Claude what the designer did since it last looked |
| **Originals first.** Claude looks at the picture before reading anyone's verdict on it | `canvas.screenshot` after every change. Notes and scores link back to what they describe |
| **Steer beyond words.** Pointing at a region or picking an example carries more than a sentence | Not built. Marking a region of a canvas is the missing piece |
| **Exploration scales, and some of it must be protected.** Keep a share of every round for directions the record says will fail | Sweet spots mark the good range of a dial; a roll can still be asked to leave it. Keeping a fixed share for long shots is not built |
| **Verdicts can change, with reasons.** A rule that flips gets a written reason | Not built. Keep and kill is on the roadmap |
| **Judge from what the designer returns to,** not only first reactions | Not built. Needs roll history |
| **Delegation is a dial.** The designer chooses how much to hand over | Locks keep a dial out of every roll. A dial the designer is dragging holds Claude's value until release. Claude never takes the selection or the view unasked |

## The rule for what gets used in bulk

Every technique is refined small, with the designer, before it is allowed to scale.

1. **Bench.** One look, a few fixed inputs, refined by hand on LayerThing's board
   until it meets the bar. Most problems show on one or two pictures.
2. **Approved.** The look is released into the pantry as an ingredient.
3. **Bulk.** Only approved ingredients go to roots-art, which applies them to many
   stories.

Base ingredients come first; their quality decides everything built on them.

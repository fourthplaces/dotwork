# Screen

Two inks through halftone screens on paper, in Metal.

Almost all of it is spices: `halftone` for the dots, `paper` for the sheet,
`color` for the light maths, `noise` and `hash` for the picture. The look's own
code is about fifty lines.

Everything is measured in paper pixels, pixels of a sheet 1100 wide, so the
dots and the paper's fibre keep their size at any canvas size. Inks are films:
each one multiplies the light coming back off the paper, so they darken where
they overlap.

# Shapes said in words

The fork of the engine (`packages/particle-shapes`, see its FORK.md) showing shapes said in words,
flows, and shapes said by their sums, over the book's Starry Night sky.

- `make-book.mjs` writes `book.json` and `story.json` (`node make-book.mjs`).
- `index.html` is the page: `python3 playground/demos/serve.py`, then `/described-shapes/`.
  `?processor` works the dots out on the processor and not the card.
- `bundle.mjs <folder>` packs the page to stand alone (the fork's files, the glue, and the data
  beside it), for a link with no server behind it.

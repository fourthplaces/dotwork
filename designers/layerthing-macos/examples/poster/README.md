# Poster

A type poster made of plain HTML and CSS. No shader.

It shows that a web canvas is a whole web page. Dials set the columns, the
weight, the letter spacing, the case and the colours. The `tap` trigger moves a
hidden dial between two states, which swaps the words. The accents are picked
with the `rng` spice, so a seed always picks the same words.

Serve the repo root (`python3 -m http.server`) and open
`/examples/poster/outputs/web/index.html` to run it in a browser, where the
bridge stands in for the app.

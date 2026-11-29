#!/usr/bin/env python3
"""The local server for these pages.   python3 playground/demos/serve.py 8650 0.0.0.0

(Told no port, it takes 8641, and answers only this machine.)

It is Python's own file server, with two things added: it tells the browser to keep no copy of anything, and it
lends the engine and its checks an address each among the pages (see LENT, below).

Why. A browser that is told nothing keeps a copy of a page and of each script, and goes on showing it after the file
has changed. That has cost us three times: an hour on 22 November on a fault that was only an old copy; on 24 November
the storybook's slower changes not showing, because the engine's build was asked for by the same hand-written number;
and the same day a page still shown without its "set aside" mark. With this, what is on the screen is what is on disk.
"""
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote


# THE ENGINE HAS A HOME OF ITS OWN, packages/particle-engine, and is not kept among the pages. The pages reach it
# at /engine/, and the card's checks, which live with it, are at /checks/: this server lends each folder its address.
# (Pages hosted anywhere else would need the same folders put there.)
# (And the glue between a story and the engine, packages/particle-glue, is at /glue/.)
PACKAGES = Path(__file__).resolve().parents[2] / 'packages'
HOME = PACKAGES / 'particle-engine'
LENT = {'/engine/': HOME / 'src', '/checks/': HOME / 'checks', '/glue/': PACKAGES / 'particle-glue' / 'src'}
# (and the fork in which a painting may be said in words, packages/particle-shapes, is at /shapes/)
LENT['/shapes/'] = PACKAGES / 'particle-shapes' / 'src'
# (and the standalone sketches beside these pages, playground/sketches, at /sketches/)
LENT['/sketches/'] = PACKAGES.parent / 'playground' / 'sketches'


class NothingKept(SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header('Cache-Control', 'no-store')
        super().end_headers()

    def translate_path(self, path):
        asked = unquote(path.split('?', 1)[0].split('#', 1)[0])
        for address, folder in LENT.items():
            if asked.startswith(address):
                file = (folder / asked[len(address):]).resolve()
                # (nothing outside the folder is given by its address)
                return str(file if folder in file.parents else folder / 'nothing-there')
        return super().translate_path(path)


if __name__ == '__main__':
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8641
    bind = sys.argv[2] if len(sys.argv) > 2 else '127.0.0.1'
    here = str(Path(__file__).resolve().parent)
    with ThreadingHTTPServer((bind, port), partial(NothingKept, directory=here)) as server:
        print(f'Serving {here} at http://{bind}:{port}/ (the browser keeps no copies)', flush=True)
        server.serve_forever()

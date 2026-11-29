#!/bin/sh
# KEEP A BUILD OF THE ENGINE TO FILM AGAINST: the engine as it was at a commit, under a name.
#   playground/demos/film/keep.sh 65d4c4e before        then:  film/index.html?a=before&b=now
# (With no commit, the engine as it is now in the working folder, under the name.)
set -e
here="$(cd "$(dirname "$0")" && pwd)"; mkdir -p "$here/libs"
if [ -n "$2" ]; then git -C "$here" show "$1:playground/demos/lib/particle-game.js" > "$here/libs/$2.js"; echo "kept $1 as $2"
else cp "$here/../lib/particle-game.js" "$here/libs/$1.js"; echo "kept the engine as it is now as $1"; fi

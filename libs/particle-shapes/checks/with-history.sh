#!/usr/bin/env bash
# THE TESTS, WITH THE HISTORY THEY ASK FOR. Some tests read pages and demos that are no longer in
# the tree. This takes them from the last commit that held them, puts them beside a copy of the
# engine as it is now, in a temporary folder, and runs the tests there. The workspace is only read,
# and nothing is fetched.
#
# From any folder, all the tests, or some by name (from libs/particle-shapes/test):
#   bash libs/particle-shapes/checks/with-history.sh
#   bash libs/particle-shapes/checks/with-history.sh wiring.test.mjs thread.test.mjs
set -euo pipefail
unset CDPATH

commit=a2b98bc642763b381299cf7e8396675f6535f48b
hint="Is this a shallow or partial checkout? Get the history (git fetch --unshallow, or \
git fetch origin $commit) and run this again."

die() {
  printf 'with-history: %s\n' "$*" >&2
  exit 1
}

# (a name is a file of the test folder and nothing else: no path out of it, and no pattern)
for name in "$@"; do
  [[ ${name#test/} =~ ^[A-Za-z0-9][A-Za-z0-9._-]*\.test\.mjs$ ]] ||
    die "not a test file name: $name (give names like wiring.test.mjs)"
done

here=$(cd -P -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
root=$(cd -P -- "$here/../../.." && pwd -P)

# (a partial clone must not reach out for what it lacks)
export GIT_NO_LAZY_FETCH=1
git -C "$root" cat-file -e "$commit^{commit}" 2>/dev/null ||
  die "commit $commit is not here. $hint"

tmp=$(mktemp -d "${TMPDIR:-/tmp}/particle-history.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT

# THE HISTORY: the pages, and the demos where the tests look for them.
git -C "$root" archive "$commit" -- \
  'docs/particle-*.md' \
  'playground/demos/*.js' 'playground/demos/*.html' \
  'playground/demos/*.json' 'playground/demos/*.mjs' |
  tar -x -C "$tmp" || die "could not read the files of $commit. $hint"
mv "$tmp/playground/demos" "$tmp/docs/"

# THE ENGINE AS IT IS NOW, laid out as in the repo.
engine=libs/particle-shapes
shader=libs/rust/dotwork-compiler/src/shader
mkdir -p "$tmp/$engine" "$tmp/$shader"
for part in src test checks examples measure; do
  cp -R "$root/$engine/$part" "$tmp/$engine/"
done
cp "$root/$engine/README.md" "$root/$engine/package.json" "$tmp/$engine/"
cp "$root/package.json" "$tmp/"
cp "$root/$shader/portable_gpu.rs" "$tmp/$shader/"
# (what is installed is linked, not copied; clearing the temporary folder removes only the link)
if [[ -d $root/$engine/node_modules ]]; then
  ln -s "$root/$engine/node_modules" "$tmp/$engine/node_modules"
fi

cd -- "$tmp/$engine"
files=()
for name in "$@"; do files+=("test/${name#test/}"); done
((${#files[@]})) || files=(test/*.test.mjs)
for file in "${files[@]}"; do
  [[ -f $file && ! -L $file ]] || die "no such test file: $file"
done

node --test --test-concurrency=6 "${files[@]}"

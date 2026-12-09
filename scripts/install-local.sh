#!/usr/bin/env bash
# Installs `dotwork`, `dotwork-serve`, and built Studio embed assets into a standard
# local prefix (default: ~/.local) so `dotwork-serve` serves `/studio/` automatically
# with zero `--studio` flags or manual env vars (ideal for Mothership & local CLI use).
#
# Usage:
#   bash scripts/install-local.sh             # dev mode: build debug + dist-embed & symlink into ~/.local
#   bash scripts/install-local.sh --release   # release mode: build release + dist-embed & copy into ~/.local
#   bash scripts/install-local.sh --skip-build # link/copy existing builds without rebuilding
#   PREFIX=/usr/local bash scripts/install-local.sh --release

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
MODE="dev"
SKIP_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --dev) MODE="dev" ;;
    --release) MODE="release" ;;
    --skip-build) SKIP_BUILD=1 ;;
    -h|--help)
      sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

BIN_DIR="$PREFIX/bin"
SHARE_DIR="$PREFIX/share/dotwork"
STUDIO_DEST="$SHARE_DIR/studio"
STUDIO_SRC="$ROOT/designers/dotwork-desktop/dist-embed"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "1/3 Building Studio embed bundle (@dotwork/desktop build:embed)..."
  (cd "$ROOT" && RUSTC_WRAPPER='' pnpm --filter @dotwork/desktop build:embed)

  if [[ "$MODE" == "release" ]]; then
    echo "2/3 Building release dotwork + dotwork-serve binaries..."
    (cd "$ROOT/libs/rust" && RUSTC_WRAPPER='' cargo build --release -p dotwork-cli --bin dotwork -p dotwork-server --bin dotwork-serve)
  else
    echo "2/3 Building debug dotwork + dotwork-serve binaries..."
    (cd "$ROOT/libs/rust" && RUSTC_WRAPPER='' cargo build -p dotwork-cli --bin dotwork -p dotwork-server --bin dotwork-serve)
  fi
fi

PROFILE_DIR="debug"
if [[ "$MODE" == "release" ]]; then
  PROFILE_DIR="release"
fi

DOTWORK_BIN="$ROOT/libs/rust/target/$PROFILE_DIR/dotwork"
SERVE_BIN="$ROOT/libs/rust/target/$PROFILE_DIR/dotwork-serve"

if [[ ! -x "$DOTWORK_BIN" || ! -x "$SERVE_BIN" ]]; then
  echo "Expected built binaries at $DOTWORK_BIN and $SERVE_BIN" >&2
  exit 1
fi
if [[ ! -f "$STUDIO_SRC/embed.html" ]]; then
  echo "Expected Studio embed bundle at $STUDIO_SRC/embed.html" >&2
  exit 1
fi

echo "3/3 Installing ($MODE) into $PREFIX..."
mkdir -p "$BIN_DIR" "$SHARE_DIR"

if [[ "$MODE" == "dev" ]]; then
  ln -sfn "$DOTWORK_BIN" "$BIN_DIR/dotwork"
  ln -sfn "$SERVE_BIN" "$BIN_DIR/dotwork-serve"
  # Replace any previous copied directory cleanly before symlinking.
  if [[ -d "$STUDIO_DEST" && ! -L "$STUDIO_DEST" ]]; then
    rm -rf "$STUDIO_DEST"
  fi
  ln -sfn "$STUDIO_SRC" "$STUDIO_DEST"
else
  install -m 0755 "$DOTWORK_BIN" "$BIN_DIR/dotwork"
  install -m 0755 "$SERVE_BIN" "$BIN_DIR/dotwork-serve"
  rm -rf "$STUDIO_DEST"
  mkdir -p "$STUDIO_DEST"
  cp -R "$STUDIO_SRC/." "$STUDIO_DEST/"
fi

echo "Done:"
ls -ld "$BIN_DIR/dotwork" "$BIN_DIR/dotwork-serve" "$STUDIO_DEST"
echo "Verify embed entry: $STUDIO_DEST/embed.html"
case ":${PATH:-}:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: $BIN_DIR is not on PATH — add \`export PATH=\"$BIN_DIR:\$PATH\"\` to your shell profile." ;;
esac

#!/usr/bin/env python3
"""Regenerate or check the Currents shader copies LayerThing ships.

Source: Dotwork's pinned naga outputs in packages/render-host/assets/compiled/currents-wgsl.
Targets:
  demos/currents/spices/metal/currents.metal  -- shader.metal, adapted mechanically:
      the explanatory header is prepended; helper `constant FrameUniforms&` / `constant Params&`
      parameters become `thread const` (look.metal passes local copies); the generated entry
      points (vs_main, fs_main with its [[user(fake0)]] buffers) are trimmed; the one signed
      screen-space dfdy in shade() is negated for parity with WebGL.
  demos/currents/outputs/web/currents.glsl    -- shader.glsl, verbatim.

Default is --check (no writes; exit 1 on drift). --write rewrites the targets.
If the canonical output no longer has the expected shape, the script fails loudly instead of guessing.
Standard library only.
"""

import argparse
import difflib
import json
import re
import sys
from pathlib import Path

DESIGNER = Path(__file__).resolve().parent.parent
REPO = DESIGNER.parent.parent
COMPILED = REPO / "packages/render-host/assets/compiled/currents-wgsl"
CURRENTS = DESIGNER / "demos/currents"

METAL_SRC = COMPILED / "shader.metal"
GLSL_SRC = COMPILED / "shader.glsl"
WGSL_SRC = COMPILED / "shader.wgsl"
BUNDLE = COMPILED / "shader-bundle.json"
METAL_OUT = CURRENTS / "spices/metal/currents.metal"
GLSL_OUT = CURRENTS / "outputs/web/currents.glsl"
ADAPTER = CURRENTS / "outputs/metal/look.metal"

METAL_HEADER = """\
// currents: Dotwork's currents-wgsl module as naga compiled it to Metal, copied from
// packages/render-host/assets/compiled/currents-wgsl/shader.metal and adapted mechanically only:
//  - helper parameters `constant FrameUniforms&` and `constant Params&` read `thread const` here, because
//    outputs/metal/look.metal maps LTFrame and LTDials into local FrameUniforms and Params values;
//  - the generated entry points at the end (vs_main, and fs_main with its invalid [[user(fake0)]]
//    buffers) are left out: LayerThing supplies lt_vertex, and look_main calls shade();
//  - in shade(), metal::dfdy(_e44.x) is negated for the bevel gradient because Metal's screen Y
//    grows downward and WebGL's grows upward (a parity correction, not a naga output).
// Every other line is the generated code unchanged. Its names are metal::-qualified, so the prelude's
// `using namespace metal;` doesn't change what they mean. Functions: hash_*, noise_*, curr_*, shade.
// Safe for: the Currents look only (FrameUniforms and Params are its own structs).
//
"""

METAL_FOOTER = """\
// [LayerThing] Generated entry points (vs_main; fs_main with [[user(fake0)]] buffers) omitted here.
// lt_vertex comes from the prelude; look_main in outputs/metal/look.metal calls shade().
"""

ENTRY_ANCHOR = "struct vs_mainInput {\n"
DFDY_FROM = "    float _e48 = metal::dfdy(_e44.x);\n"
DFDY_TO = (
    "    // [LayerThing] Negated: Metal fragment Y grows downward, WebGL's grows upward, so the signed\n"
    "    // y derivative flips the bevel lighting. fwidth (unsigned) is left as generated.\n"
    "    float _e48 = -metal::dfdy(_e44.x);\n"
)
# (old, new, expected count in the kept helper section)
ADDRESS_SPACES = [
    ("    constant FrameUniforms& frame", "    thread const FrameUniforms& frame", 2),
    ("    constant Params& params", "    thread const Params& params", 5),
]


class ShapeError(Exception):
    pass


def rel(path):
    return path.relative_to(REPO).as_posix()


def read_exact(path):
    """Byte-exact text (no newline translation); None if missing."""
    try:
        return path.read_bytes().decode("utf-8")
    except FileNotFoundError:
        return None


def read(path):
    text = read_exact(path)
    if text is None:
        raise ShapeError(f"missing {rel(path)}")
    return text


def expect_count(text, needle, n, where):
    got = text.count(needle)
    if got != n:
        raise ShapeError(f"{where}: expected {n} of {needle.strip()!r}, found {got}")


def adapt_metal(canonical):
    expect_count(canonical, ENTRY_ANCHOR, 1, "shader.metal")
    head = canonical.split(ENTRY_ANCHOR)[0]

    for old, new, n in ADDRESS_SPACES:
        expect_count(head, old, n, "shader.metal helpers")
        head = head.replace(old, new)
    for leftover in ("constant FrameUniforms&", "constant Params&"):
        expect_count(head, leftover, 0, "shader.metal helpers after address-space rewrite")

    expect_count(head, "metal::dfdy(", 1, "shader.metal helpers")
    expect_count(head, DFDY_FROM, 1, "shader.metal helpers")
    head = head.replace(DFDY_FROM, DFDY_TO)

    return METAL_HEADER + head + METAL_FOOTER


def check_bindings(metal, glsl):
    """Light cross-checks: pinned bundle agrees with the files; slots line up with the adapter."""
    bundle = json.loads(read(BUNDLE))
    targets = bundle.get("targets", {})
    if targets.get("metal_msl") != metal:
        raise ShapeError("shader-bundle.json targets.metal_msl differs from shader.metal")
    if targets.get("glsl_es300") != glsl:
        raise ShapeError("shader-bundle.json targets.glsl_es300 differs from shader.glsl")
    if bundle.get("entry_points") != ["vs_main", "fs_main"]:
        raise ShapeError(f"shader-bundle.json entry_points changed: {bundle.get('entry_points')}")

    wgsl = read(WGSL_SRC)
    slots = dict(
        (int(b), t)
        for b, t in re.findall(r"@group\(0\) @binding\((\d+)\)\s*var<uniform> \w+: (\w+);", wgsl)
    )
    if slots != {0: "FrameUniforms", 1: "Params"}:
        raise ShapeError(f"shader.wgsl uniform bindings changed: {slots}")

    # The native adapter feeds the same two slots from LayerThing's own buffers.
    adapter = read(ADAPTER)
    for needle in ("constant LTFrame& frame [[buffer(0)]]", "constant LTDials& d [[buffer(1)]]",
                   "return shade(in.uv, fu, p);"):
        expect_count(adapter, needle, 1, rel(ADAPTER))


def compare(path, want):
    have = read_exact(path)
    if have == want:
        return True
    print(f"drift: {rel(path)}", file=sys.stderr)
    diff = difflib.unified_diff(
        (have or "").splitlines(keepends=True), want.splitlines(keepends=True),
        fromfile=f"{rel(path)} (on disk)", tofile=f"{rel(path)} (generated)", n=1,
    )
    sys.stderr.writelines(list(diff)[:60])
    return False


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="verify only (default)")
    mode.add_argument("--write", action="store_true", help="rewrite the shipped copies")
    args = ap.parse_args()

    try:
        metal_src = read(METAL_SRC)
        glsl_src = read(GLSL_SRC)
        outputs = {METAL_OUT: adapt_metal(metal_src), GLSL_OUT: glsl_src}
        check_bindings(metal_src, glsl_src)
    except ShapeError as e:
        print(f"sync_currents_shader: canonical shape changed, refusing to guess: {e}", file=sys.stderr)
        return 2

    if args.write:
        for path, text in outputs.items():
            if read_exact(path) != text:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(text.encode("utf-8"))
                print(f"wrote {rel(path)}")
        return 0

    ok = all([compare(path, text) for path, text in outputs.items()])
    if ok:
        print("currents shaders in sync with packages/render-host/assets/compiled/currents-wgsl")
        return 0
    print("run: python3 scripts/sync_currents_shader.py --write", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())

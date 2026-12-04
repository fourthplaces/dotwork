#!/usr/bin/env python3
"""Regenerate or check the Currents shader copies LayerThing ships, and the contracts around them.

Source: Dotwork's pinned naga outputs in packages/render-host/assets/compiled/currents-wgsl, and the
module manifest packages/render-host/assets/modules/currents-wgsl/module.json. Neither is ever written.
Targets:
  demos/currents/spices/metal/currents.metal  -- shader.metal, adapted mechanically:
      the explanatory header is prepended; helper `constant FrameUniforms&` / `constant Params&`
      parameters become `thread const` (look.metal passes local copies); the generated entry
      points (vs_main, fs_main with its [[user(fake0)]] buffers) are trimmed; the one signed
      screen-space dfdy in shade() is negated for parity with WebGL.
  demos/currents/outputs/web/currents.glsl    -- shader.glsl, verbatim.

Checked as well (never rewritten; a mismatch is drift to fix by hand):
  - outputs/metal/look.metal fills every named (non-padding) Params field from the dial of the same id,
    with the right shape (.x for numbers, the whole float4 for colours and the seed), never a padding
    field, and every FrameUniforms field exactly as the web output (outputs/web/main.js) fills it;
  - look.json against module.json: every dial against its param (label, group, type, range, default,
    sweet spot from `press`, hidden), the input, states, transitions, layers and `continuous`;
  - currents.layerthing's canvases against module.json's presets.
  Steps must match too, except the three finer legacy steps in STEP_EXCEPTIONS, which stay because the
  manifest's own default for those dials is off the manifest's step grid (LayerThing snaps a value to
  its step, so the coarser step would move the default). Any other difference is drift.

The derivative rewrite finds dfdx/dfdy by shape (the stream value's two screen derivatives building
`grad` in shade()), not by naga's temporary numbers, and refuses to write anything if that shape isn't
there exactly once.

Default is --check (no writes; exit 1 on drift). --write rewrites the two shader targets only.
Exit 2 when a canonical file no longer has the expected shape: the script fails loudly instead of guessing.
Standard library only.
"""

import argparse
import difflib
import json
import math
import re
import sys
from pathlib import Path

DESIGNER = Path(__file__).resolve().parent.parent
REPO = DESIGNER.parent.parent
COMPILED = REPO / "packages/render-host/assets/compiled/currents-wgsl"
MODULE = REPO / "packages/render-host/assets/modules/currents-wgsl/module.json"
CURRENTS = DESIGNER / "demos/currents"

METAL_SRC = COMPILED / "shader.metal"
GLSL_SRC = COMPILED / "shader.glsl"
WGSL_SRC = COMPILED / "shader.wgsl"
BUNDLE = COMPILED / "shader-bundle.json"
METAL_OUT = CURRENTS / "spices/metal/currents.metal"
GLSL_OUT = CURRENTS / "outputs/web/currents.glsl"
ADAPTER = CURRENTS / "outputs/metal/look.metal"
WEB_MAIN = CURRENTS / "outputs/web/main.js"
LOOK = CURRENTS / "look.json"
BOARD = CURRENTS / "currents.layerthing"

METAL_HEADER = """\
// currents: Dotwork's currents-wgsl module as naga compiled it to Metal, copied from
// packages/render-host/assets/compiled/currents-wgsl/shader.metal and adapted mechanically only:
//  - helper parameters `constant FrameUniforms&` and `constant Params&` read `thread const` here, because
//    outputs/metal/look.metal maps LTFrame and LTDials into local FrameUniforms and Params values;
//  - the generated entry points at the end (vs_main, and fs_main with its invalid [[user(fake0)]]
//    buffers) are left out: LayerThing supplies lt_vertex, and look_main calls shade();
//  - in shade(), the stream value's metal::dfdy is negated for the bevel gradient because Metal's
//    screen Y grows downward and WebGL's grows upward (a parity correction, not a naga output).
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
SHADE_START = "\nmetal::float4 shade(\n"
# The bevel gradient in shade(): a stream sample, its two screen derivatives, and `grad` built from them.
# Temporary names (_eNN) are matched as names, never as fixed numbers.
GRADIENT = re.compile(
    r"^(?P<indent>[ ]+)metal::float2 (?P<psi>_e\d+) = curr_stream_at\([^;\n]*\);\n"
    r"(?P=indent)float (?P<dx>_e\d+) = metal::dfdx\((?P=psi)\.x\);\n"
    r"(?P<dyline>(?P=indent)float (?P<dy>_e\d+) = metal::dfdy\((?P=psi)\.x\);\n)"
    r"(?P=indent)metal::float2 grad = metal::float2\((?P=dx), (?P=dy)\);\n",
    re.MULTILINE,
)
DFDY_NOTE = (
    "{indent}// [LayerThing] Negated: Metal fragment Y grows downward, WebGL's grows upward, so the signed\n"
    "{indent}// y derivative flips the bevel lighting. fwidth (unsigned) is left as generated.\n"
)
# (old, new, expected count in the kept helper section)
ADDRESS_SPACES = [
    ("    constant FrameUniforms& frame", "    thread const FrameUniforms& frame", 2),
    ("    constant Params& params", "    thread const Params& params", 5),
]

# FrameUniforms, field by field, as look.metal and main.js fill it (Dotwork's engine constants).
FRAME_METAL = [
    ("resolution", "frame.size"),
    ("backing_scale", "1.0"),
    ("mm_per_px", "0.25"),
    ("ambient_secs", "frame.time"),
    ("cue_secs", "frame.seconds"),
    ("transition_secs", "0.0"),
    ("calm", "0.0"),
]
FRAME_WEB = {
    "resolution": "[frame.width, frame.height]",
    "backing_scale": "[1]",
    "mm_per_px": "[0.25]",
    "ambient_secs": "[frame.ambient]",
    "cue_secs": "[frame.cue]",
    "transition_secs": "[0]",
    "calm": "[0]",
}
PAD_FIELD = re.compile(r"^_pad\d+_$")

# Dials whose LayerThing step is finer than the manifest's: dial -> (look.json step, module.json step).
# Each stays only while the manifest's default is off the manifest step grid and on the look's.
STEP_EXCEPTIONS = {
    "ballY": (0.001, 0.005),
    "stream": (0.0005, 0.001),
    "dusk": (0.01, 0.02),
}
MANIFEST_KEYS = {"schema", "id", "name", "description", "temporal", "targets", "inputs", "outputs", "params",
                 "presets", "states", "transitions", "layers"}
PARAM_KEYS = {"id", "label", "group", "type", "min", "max", "step", "default", "press", "role", "hidden"}
DIAL_KEYS = {"id", "label", "group", "type", "min", "max", "step", "default", "sweet", "hidden"}
COPIED = ("id", "label", "group", "type", "min", "max", "default", "hidden")
INPUT_KEYS = {"id", "label", "required", "port", "kind"}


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


def read_json(path):
    try:
        return json.loads(read(path))
    except ValueError as e:
        raise ShapeError(f"{rel(path)} isn't JSON: {e}")


def expect_count(text, needle, n, where):
    got = text.count(needle)
    if got != n:
        raise ShapeError(f"{where}: expected {n} of {needle.strip()!r}, found {got}")


# MARK: - The Metal copy

def negate_dfdy(head):
    """Negates the one signed y derivative in shade()'s bevel gradient, found by its shape."""
    expect_count(head, SHADE_START, 1, "shader.metal helpers")
    expect_count(head, "metal::dfdy(", 1, "shader.metal helpers")
    expect_count(head, "metal::dfdx(", 1, "shader.metal helpers")
    start = head.index(SHADE_START) + 1
    end = head.find("\n}\n", start)
    if end < 0:
        raise ShapeError("shader.metal: shade() has no closing brace")
    body = head[start:end]
    found = list(GRADIENT.finditer(body))
    if len(found) != 1:
        raise ShapeError(f"shader.metal: expected shade() to build `grad` from dfdx/dfdy of one stream sample "
                         f"exactly once, found {len(found)}")
    m = found[0]
    line = m.group("dyline")
    negated = line.replace(" = metal::dfdy(", " = -metal::dfdy(", 1)
    if negated == line:
        raise ShapeError("shader.metal: couldn't negate the dfdy line")
    replacement = DFDY_NOTE.format(indent=m.group("indent")) + negated
    at = start + m.start("dyline")
    return head[:at] + replacement + head[at + len(line):]


def adapt_metal(canonical):
    expect_count(canonical, ENTRY_ANCHOR, 1, "shader.metal")
    head = canonical.split(ENTRY_ANCHOR)[0]

    for old, new, n in ADDRESS_SPACES:
        expect_count(head, old, n, "shader.metal helpers")
        head = head.replace(old, new)
    for leftover in ("constant FrameUniforms&", "constant Params&"):
        expect_count(head, leftover, 0, "shader.metal helpers after address-space rewrite")

    head = negate_dfdy(head)
    expect_count(head, "-metal::dfdy(", 1, "shader.metal helpers after the dfdy rewrite")
    return METAL_HEADER + head + METAL_FOOTER


def check_bindings(metal, glsl):
    """Light cross-checks: pinned bundle agrees with the files; slots line up with the adapter."""
    bundle = read_json(BUNDLE)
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


# MARK: - Contracts

def struct_fields(metal, name):
    """[(type, field)] of `struct <name> { ... };` in naga's Metal."""
    m = re.search(r"^struct %s \{\n(.*?)^\};" % re.escape(name), metal, re.MULTILINE | re.DOTALL)
    if not m:
        raise ShapeError(f"shader.metal has no struct {name}")
    fields = []
    for line in m.group(1).splitlines():
        f = re.fullmatch(r"    (float|metal::float2|metal::float4) (\w+);", line)
        if not f:
            raise ShapeError(f"shader.metal struct {name}: unexpected member line {line!r}")
        fields.append((f.group(1), f.group(2)))
    return fields


def dial_for_field(field):
    """naga appends `_` to a name that ends in a digit (hot1 -> hot1_)."""
    return field[:-1] if re.fullmatch(r".*\d_", field) else field


def check_params_mapping(metal, look, problems):
    dials = {d["id"]: d for d in look.get("dials") or []}
    adapter = read(ADAPTER)
    assigned = re.findall(r"^    p\.(\w+) = (.+);$", adapter, re.MULTILINE)
    by_field = {}
    for field, value in assigned:
        if field in by_field:
            problems.append(f"{rel(ADAPTER)}: Params.{field} is assigned twice")
        by_field[field] = value
    mapped = set()
    for kind, field in struct_fields(metal, "Params"):
        if PAD_FIELD.match(field):
            if field in by_field:
                problems.append(f"{rel(ADAPTER)}: padding Params.{field} must stay 0, not be assigned")
            if field in dials:
                problems.append(f"look.json: padding field {field} isn't a dial")
            continue
        dial = dial_for_field(field)
        spec = dials.get(dial)
        if spec is None:
            problems.append(f"Params.{field} has no dial {dial!r} in look.json")
            continue
        if kind == "float":
            want_types, suffix = {"number"}, ".x"
        elif kind == "metal::float4":
            want_types, suffix = {"color", "seed"}, ""
        else:
            raise ShapeError(f"Params.{field} is a {kind}; only float and float4 are mapped")
        if spec.get("type") not in want_types:
            problems.append(f"Params.{field} is {kind} but dial {dial} is a {spec.get('type')}")
        want = f"d.{dial}{suffix}"
        got = by_field.get(field)
        if got != want:
            problems.append(f"{rel(ADAPTER)}: Params.{field} should be `{want}`, is {got!r}")
        mapped.add(dial)
    extra = sorted(set(by_field) - {f for _, f in struct_fields(metal, "Params")})
    if extra:
        problems.append(f"{rel(ADAPTER)}: assigns fields Params doesn't have: {extra}")
    unmapped = sorted(set(dials) - mapped)
    if unmapped:
        problems.append(f"look.json dials no Params field reads: {unmapped}")


def check_frame_mapping(metal, problems):
    fields = [f for _, f in struct_fields(metal, "FrameUniforms")]
    if fields != [k for k, _ in FRAME_METAL]:
        raise ShapeError(f"shader.metal FrameUniforms fields changed: {fields}")
    adapter = read(ADAPTER)
    assigned = re.findall(r"^    fu\.(\w+) = (.+);$", adapter, re.MULTILINE)
    if [(k, v) for k, v in assigned] != FRAME_METAL:
        problems.append(f"{rel(ADAPTER)}: FrameUniforms fills {assigned}, expected {FRAME_METAL}")
    web = read(WEB_MAIN)
    for field, value in FRAME_WEB.items():
        line = f"  {field}: () => {value},\n"
        if web.count(line) != 1:
            problems.append(f"{rel(WEB_MAIN)}: expected FRAME_FIELDS line {line.strip()!r}")


def on_grid(value, low, step):
    k = (value - low) / step
    return abs(k - round(k)) < 1e-6


def sweet_from_press(param, problems):
    press = param.get("press")
    if press is None:
        return None
    policy = press.get("policy")
    if policy == "sweet_range" and set(press) == {"policy", "min", "max"}:
        return [press["min"], press["max"]]
    if policy == "sweet_palette" and set(press) == {"policy", "colors"}:
        return list(press["colors"])
    if policy == "rollable" and set(press) == {"policy"}:
        return None
    raise ShapeError(f"module.json param {param.get('id')}: unknown press {press}")


def check_dial(param, dial, problems):
    pid = param.get("id")
    unknown = set(param) - PARAM_KEYS
    if unknown:
        raise ShapeError(f"module.json param {pid}: unknown keys {sorted(unknown)}")
    extra = set(dial) - DIAL_KEYS
    if extra:
        problems.append(f"look.json dial {pid}: keys the manifest has no counterpart for: {sorted(extra)}")
    for key in COPIED:
        if param.get(key) != dial.get(key):
            problems.append(f"dial {pid}: {key} is {dial.get(key)!r}, module.json says {param.get(key)!r}")
    want_sweet = sweet_from_press(param, problems)
    if dial.get("sweet") != want_sweet:
        problems.append(f"dial {pid}: sweet is {dial.get('sweet')!r}, module.json's press gives {want_sweet!r}")

    step, mstep = dial.get("step"), param.get("step")
    if pid in STEP_EXCEPTIONS:
        lstep, wanted_mstep = STEP_EXCEPTIONS[pid]
        if step != lstep or mstep != wanted_mstep:
            problems.append(f"dial {pid}: step exception expects look {lstep} / manifest {wanted_mstep}, "
                            f"found {step} / {mstep}; update STEP_EXCEPTIONS and docs/CONTRACT.md or drop it")
            return
        low, default = param.get("min", 0), param.get("default")
        if on_grid(default, low, mstep):
            problems.append(f"dial {pid}: module.json's default {default} is now on its own step {mstep}, "
                            f"so the finer legacy step {lstep} is no longer needed: drop the exception")
        if not on_grid(default, low, lstep) or not on_grid(mstep, 0, lstep):
            problems.append(f"dial {pid}: legacy step {lstep} must hold the default {default} and divide {mstep}")
    elif step != mstep:
        problems.append(f"dial {pid}: step is {step!r}, module.json says {mstep!r}")


def check_manifest(look, board, problems):
    manifest = read_json(MODULE)
    unknown = set(manifest) - MANIFEST_KEYS
    if unknown:
        raise ShapeError(f"module.json: unknown top-level keys {sorted(unknown)}")
    if manifest.get("id") != "currents-wgsl" or manifest.get("schema") != "render-module/v2":
        raise ShapeError(f"module.json: not the currents-wgsl render-module/v2 manifest")
    if manifest.get("targets") != [{"backend": "wgsl", "entry": "shader.wgsl", "libs": ["lt::hash", "lt::noise"]}]:
        raise ShapeError(f"module.json targets changed: {manifest.get('targets')}")
    if manifest.get("outputs") != [{"id": "out", "label": "Currents Frame", "port": "surface",
                                    "format": "rgba8_unorm", "role": "color"}]:
        raise ShapeError(f"module.json outputs changed: {manifest.get('outputs')}")

    if not str(look.get("about", "")).startswith(manifest.get("description", "\0")):
        problems.append("look.json about must start with module.json's description")

    # temporal -> the Metal output's `continuous`; the web output draws every animation frame itself.
    temporal = manifest.get("temporal")
    if temporal != "continuous":
        raise ShapeError(f"module.json temporal is {temporal!r}; only 'continuous' is mapped")
    outputs = look.get("outputs") or []
    metal = [o for o in outputs if o.get("kind") == "metal"]
    web = [o for o in outputs if o.get("kind") == "web"]
    if len(outputs) != 2 or len(metal) != 1 or len(web) != 1 or outputs[0] is not metal[0]:
        problems.append("look.json outputs: the Metal output first, then one web output")
    else:
        if metal[0] != {"kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["currents"], "continuous": True}:
            problems.append(f"look.json Metal output changed: {metal[0]}")
        if "continuous" in web[0]:
            problems.append("look.json web output: `continuous` is for Metal outputs only")

    params, dials = manifest.get("params") or [], look.get("dials") or []
    if [p.get("id") for p in params] != [d.get("id") for d in dials]:
        problems.append(f"dial ids or order differ from module.json params: "
                        f"{[d.get('id') for d in dials]} vs {[p.get('id') for p in params]}")
    else:
        for param, dial in zip(params, dials):
            check_dial(param, dial, problems)

    inputs = manifest.get("inputs") or []
    for spec in inputs:
        if set(spec) - INPUT_KEYS or spec.get("required") is not False:
            raise ShapeError(f"module.json input changed: {spec}")
    want_inputs = [{k: spec[k] for k in ("id", "label", "kind") if k in spec} for spec in inputs]
    if look.get("inputs") != want_inputs:
        problems.append(f"look.json inputs {look.get('inputs')} differ from module.json's {want_inputs}")
    for key in ("states", "transitions", "layers"):
        if look.get(key) != manifest.get(key):
            problems.append(f"look.json {key} differ from module.json's")

    # Presets: one board canvas per preset, in module.json's order, named by its label, drawing exactly
    # the preset's values. Compared as lists so a missing, extra, duplicate or reordered canvas is drift.
    defaults = {d["id"]: d.get("default") for d in dials}
    presets = manifest.get("presets") or {}
    labels = [p.get("label") for p in presets.values()]
    if len(set(labels)) != len(labels):
        raise ShapeError(f"module.json presets: duplicate labels {labels}")
    names = [c.get("name") for c in board.get("canvases") or []]
    if names != labels:
        problems.append(f"{rel(BOARD)} canvas names {names} aren't module.json's preset labels {labels}, "
                        f"one each, in order")
    canvases = {c.get("name"): c for c in board.get("canvases") or []}
    for pid, preset in presets.items():
        canvas = canvases.get(preset.get("label"))
        if canvas is None:
            continue
        values = preset.get("values") or {}
        unknown = sorted(set(values) - set(defaults))
        if unknown:
            problems.append(f"preset {pid} sets dials look.json lacks: {unknown}")
        given = canvas.get("dials") or {}
        if sorted(set(given) - set(defaults)):
            problems.append(f"{rel(BOARD)} {canvas.get('id')}: dials look.json lacks: {sorted(set(given) - set(defaults))}")
        for dial, default in defaults.items():
            want, got = values.get(dial, default), given.get(dial, default)
            if want != got:
                problems.append(f"{rel(BOARD)} {canvas.get('id')}: {dial} is {got!r}, preset {pid} says {want!r}")
        if canvas.get("look") != "." or canvas.get("output") != "metal":
            problems.append(f"{rel(BOARD)} {canvas.get('id')}: presets draw this look's Metal output")


def check_contracts(metal):
    look = read_json(LOOK)
    board = read_json(BOARD)
    problems = []
    check_params_mapping(metal, look, problems)
    check_frame_mapping(metal, problems)
    check_manifest(look, board, problems)
    return problems


# MARK: - Main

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
    mode.add_argument("--write", action="store_true", help="rewrite the shipped shader copies")
    args = ap.parse_args()

    try:
        metal_src = read(METAL_SRC)
        glsl_src = read(GLSL_SRC)
        outputs = {METAL_OUT: adapt_metal(metal_src), GLSL_OUT: glsl_src}
        check_bindings(metal_src, glsl_src)
        problems = check_contracts(metal_src)
    except ShapeError as e:
        print(f"sync_currents_shader: canonical shape changed, refusing to guess: {e}", file=sys.stderr)
        return 2

    for problem in problems:
        print(f"contract drift: {problem}", file=sys.stderr)

    if args.write:
        for path, text in outputs.items():
            if read_exact(path) != text:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(text.encode("utf-8"))
                print(f"wrote {rel(path)}")
        return 1 if problems else 0

    ok = all([compare(path, text) for path, text in outputs.items()]) and not problems
    if ok:
        print("currents shaders and contracts in sync with packages/render-host/assets (compiled/ and modules/)")
        return 0
    print("shader drift: python3 scripts/sync_currents_shader.py --write; contract drift: fix by hand",
          file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())

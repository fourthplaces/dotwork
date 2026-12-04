#!/usr/bin/env python3
"""End-to-end check of a LayerThing build.

The agent build of the app runs headless and is driven only through the real release `layerthing`
CLI (and its MCP server) on a private socket, against a temporary copy of examples/.

    python3 scripts/check_end_to_end.py                                  # this tree
    python3 scripts/check_end_to_end.py --project-root /path/to/pinned/layerthing --agent-name dotwork

Nothing is built here. Under the project root it needs:

    build/DerivedData/<agent>/Build/Products/<configuration>/LayerThing.app   AGENT_NAME=<agent> make build
    Engine/.build/release/layerthing                                           make cli

The agent name comes from --agent-name, else $AGENT_NAME, else the single agent build found under
build/DerivedData. CODEX (the designer's own build) is refused, and so is any app whose bundle id isn't
cool.wizard.LayerThing.agent, that claims documents, or that was built from another source tree.

Isolation. Everything happens in a fresh /tmp/lt-e2e-* folder (the examples copy, the socket, every
screenshot, render, export and log) which is deleted at the end unless --keep-temp is given. The app is
this build's executable started directly with
    -LTHeadless YES -LTSocket <private socket> -ApplePersistenceIgnoreState YES
in its own process group: never with `open`, never by bundle id, never on the default socket, and no
command ever asks it to activate. Every CLI run has LAYERTHING_SOCKET set to the private socket, so the
CLI never launches anything (each run is checked for that). Screenshots always name a path in the temp
folder. Only processes started here are signalled. The default socket, the default screenshots folder
and the tree's own examples/ are looked at (never written) before and after, and changes are reported.

Exit status: 0 every check passed, 1 a check failed, 2 the build or tree can't be used, 130 interrupted.
Standard library only; works with the system python3 (3.9 or later).
"""

from __future__ import annotations

import argparse
import atexit
import base64
import collections
import hashlib
import json
import math
import os
import plistlib
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import uuid
import zlib
from pathlib import Path

AGENT_BUNDLE_ID = "cool.wizard.LayerThing.agent"
DESIGNER_BUILD = "CODEX"
APP_NAME = "LayerThing.app"
WORK_PREFIX = "lt-e2e-"
SUN_PATH_MAX = 103  # sockaddr_un.sun_path is 104 bytes on macOS, NUL included

# The command table in docs/CONTRACT.md.
CONTRACT_COMMANDS = (
    "app.status", "app.commands", "board.open", "board.save", "board.list", "page.list", "page.add",
    "page.show", "page.rename", "canvas.spawn", "canvas.close", "canvas.move", "canvas.resize",
    "canvas.select", "canvas.screenshot", "canvas.reload", "canvas.logs", "dials.get", "dials.set",
    "dials.roll", "dials.reset", "dials.lock", "graph.get", "states.get", "inputs.set", "inputs.trigger",
    "activity.list", "look.check",
)

# The example canvases this check leans on (examples/README.md says what each shows).
SPECKS, TIDE, SCREEN, POP, POSTER = "specks", "tide", "screen", "pop", "poster"

# Timeouts in seconds, before --timeout-scale.
T_CALL = 45.0          # the CLI's own wait for an answer is 30 s
T_SLOW_CALL = 75.0     # screenshots and spawns with wait: a web snapshot may wait 10 s twice
T_OFFLINE = 120.0      # render and export compile Metal
T_MCP = 150.0
T_LAUNCH = 45.0
T_READY = 90.0

# Currents web against Metal at speed 0 (docs/CONTRACT.md, "The Currents port"). Measured mean |RGB|
# difference on one Mac: under 0.03 levels. The old un-negated Metal dfdy moved the relief light by about
# 10 levels on average, so 2.5 leaves room for another GPU or driver and still catches a flipped derivative.
PARITY_SIZE = 512
PARITY_MEAN_LEVELS = 2.5

_STATS = {"checks": 0}
_VERBOSE = [False]


class CheckFailed(Exception):
    pass


class SetupError(Exception):
    pass


class Skip(Exception):
    pass


def _short(value, limit=700):
    if isinstance(value, str):
        text = value
    elif isinstance(value, (dict, list, tuple)):
        text = json.dumps(value, sort_keys=True, default=str)
    else:
        text = repr(value)
    return text if len(text) <= limit else text[:limit] + " ... (%d chars)" % len(text)


def expect(condition, claim, detail=None):
    """One check. `claim` says what should be true; `detail` is what was seen instead."""
    _STATS["checks"] += 1
    if not condition:
        raise CheckFailed(claim if detail is None else "%s\n        saw: %s" % (claim, _short(detail)))
    if _VERBOSE[0]:
        print("        ok  " + claim, flush=True)


def parse_json(text, what):
    try:
        return json.loads(text)
    except ValueError:
        raise CheckFailed("%s printed something that isn't JSON: %s" % (what, _short(text, 300)))


def same(a, b, tol=1e-6):
    """JSON equality where numbers compare with a small tolerance and bools never equal numbers."""
    if isinstance(a, bool) or isinstance(b, bool):
        return isinstance(a, bool) and isinstance(b, bool) and a == b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= tol * max(1.0, abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k], tol) for k in a)
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(same(x, y, tol) for x, y in zip(a, b))
    return a == b


def rgb(hex_colour):
    h = hex_colour.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def hexstr(rgba):
    return "#%02x%02x%02x" % tuple(rgba[:3]) + ("" if len(rgba) < 4 or rgba[3] == 255 else "%02x" % rgba[3])


def is_number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def realpath(p):
    return os.path.realpath(str(p))


# --------------------------------------------------------------------------------------------------
# PNG: read and check a whole file with zlib alone, and sample its pixels.

class PngError(Exception):
    pass


_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
_PNG_CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
_PNG_DEPTHS = {0: (1, 2, 4, 8, 16), 2: (8, 16), 3: (1, 2, 4, 8), 4: (8, 16), 6: (8, 16)}
_MASKS = {}


def _byte_masks(n):
    masks = _MASKS.get(n)
    if masks is None:
        masks = (int.from_bytes(b"\x80" * n, "little"), int.from_bytes(b"\x7f" * n, "little"))
        _MASKS[n] = masks
    return masks


def _add_bytes(x, y, n):
    """Bytewise (x + y) mod 256 for n bytes held little-endian in ints, with no carry between bytes."""
    high, low = _byte_masks(n)
    return ((x & low) + (y & low)) ^ ((x ^ y) & high)


def _unfilter(kind, line, prev, bpp):
    n = len(line)
    if kind == 0:
        return line
    if kind == 1:  # Sub: a running sum along the row with stride bpp, done as a log-step scan on one big int
        x = int.from_bytes(line, "little")
        full = (1 << (8 * n)) - 1
        shift = bpp
        while shift < n:
            x = _add_bytes(x, (x << (8 * shift)) & full, n)
            shift <<= 1
        return bytearray(x.to_bytes(n, "little"))
    if kind == 2:  # Up
        x = _add_bytes(int.from_bytes(line, "little"), int.from_bytes(prev, "little"), n)
        return bytearray(x.to_bytes(n, "little"))
    if kind == 3:  # Average
        for i in range(min(bpp, n)):
            line[i] = (line[i] + (prev[i] >> 1)) & 0xFF
        for i in range(bpp, n):
            line[i] = (line[i] + ((line[i - bpp] + prev[i]) >> 1)) & 0xFF
        return line
    if kind == 4:  # Paeth
        for i in range(min(bpp, n)):
            line[i] = (line[i] + prev[i]) & 0xFF
        for i in range(bpp, n):
            a = line[i - bpp]
            b = prev[i]
            c = prev[i - bpp]
            pa = b - c
            pb = a - c
            pc = pa + pb
            if pa < 0:
                pa = -pa
            if pb < 0:
                pb = -pb
            if pc < 0:
                pc = -pc
            if pa <= pb and pa <= pc:
                p = a
            elif pb <= pc:
                p = b
            else:
                p = c
            line[i] = (line[i] + p) & 0xFF
        return line
    raise PngError("unknown filter type %d" % kind)


class PngImage:
    def __init__(self, path, file_size, width, height, depth, colour_type, chunks, colours, digest):
        self.path = path
        self.file_size = file_size
        self.width = width
        self.height = height
        self.depth = depth
        self.colour_type = colour_type
        self.chunks = chunks
        self.colours = colours  # Counter of sampled (r, g, b, a)
        self.samples = sum(colours.values())
        self.digest = digest  # sha256 of the decoded rows: same pixels, same digest
        self.grid = None  # only when asked for: the sampled RGB, 3 bytes a sample, in grid order
        self.grid_step = None

    @property
    def size(self):
        return (self.width, self.height)

    @property
    def distinct(self):
        return len(self.colours)

    def dominant(self):
        colour, count = self.colours.most_common(1)[0]
        return colour, count / float(self.samples)

    def count_near(self, colour, tol):
        r, g, b = colour[:3]
        return sum(n for (cr, cg, cb, _a), n in self.colours.items()
                   if abs(cr - r) <= tol and abs(cg - g) <= tol and abs(cb - b) <= tol)

    def fraction_near(self, colour, tol):
        return self.count_near(colour, tol) / float(self.samples)

    def opaque_fraction(self):
        return sum(n for c, n in self.colours.items() if c[3] == 255) / float(self.samples)

    def describe(self):
        top = ", ".join("%s %.1f%%" % (hexstr(c), 100.0 * n / self.samples) for c, n in self.colours.most_common(4))
        return "%dx%d PNG (type %d, %d-bit), %d colours in %d samples; top: %s" % (
            self.width, self.height, self.colour_type, self.depth, self.distinct, self.samples, top)


def _rgba(colour_type, px, palette, transparency):
    if colour_type == 6:
        return (px[0], px[1], px[2], px[3])
    if colour_type == 2:
        return (px[0], px[1], px[2], 255)
    if colour_type == 0:
        return (px[0], px[0], px[0], 255)
    if colour_type == 4:
        return (px[0], px[0], px[0], px[1])
    k = px[0]
    if 3 * k + 3 > len(palette):
        raise PngError("palette index %d out of range" % k)
    alpha = transparency[k] if transparency and k < len(transparency) else 255
    return (palette[3 * k], palette[3 * k + 1], palette[3 * k + 2], alpha)


def read_png(path, max_samples=250000, keep_grid=False):
    """Checks a PNG end to end (signature, chunk CRCs, IHDR first, IEND last, inflated size, filters)
    and samples its pixels on a grid. Raises PngError for anything that isn't a whole, valid PNG.
    With keep_grid it also keeps each sample's RGB in grid order (`grid`, `grid_step`), so two images of
    one size can be compared sample for sample; at most 3 * max_samples bytes, and only when asked."""
    data = Path(path).read_bytes()
    if not data.startswith(_PNG_SIGNATURE):
        raise PngError("%s doesn't start with the PNG signature (%d bytes)" % (path, len(data)))
    pos = len(_PNG_SIGNATURE)
    chunks, idat = [], []
    header = palette = transparency = None
    ended = False
    while pos < len(data):
        if pos + 12 > len(data):
            raise PngError("truncated chunk header at byte %d" % pos)
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        end = pos + 8 + length
        if end + 4 > len(data):
            raise PngError("truncated %r chunk" % kind)
        body = data[pos + 8:end]
        (crc,) = struct.unpack(">I", data[end:end + 4])
        if zlib.crc32(kind + body) & 0xFFFFFFFF != crc:
            raise PngError("bad CRC in the %r chunk" % kind)
        name = kind.decode("latin-1")
        if not chunks and name != "IHDR":
            raise PngError("the first chunk is %s, not IHDR" % name)
        chunks.append(name)
        pos = end + 4
        if name == "IHDR":
            header = body
        elif name == "PLTE":
            palette = body
        elif name == "tRNS":
            transparency = body
        elif name == "IDAT":
            idat.append(body)
        elif name == "IEND":
            ended = True
            break
    if not ended:
        raise PngError("no IEND chunk")
    if pos != len(data):
        raise PngError("%d stray bytes after IEND" % (len(data) - pos))
    if header is None or len(header) != 13:
        raise PngError("bad IHDR")
    width, height, depth, ctype, compression, filtering, interlace = struct.unpack(">IIBBBBB", header)
    if width == 0 or height == 0:
        raise PngError("zero-sized image %dx%d" % (width, height))
    if ctype not in _PNG_CHANNELS or depth not in _PNG_DEPTHS[ctype]:
        raise PngError("colour type %d with bit depth %d isn't valid PNG" % (ctype, depth))
    if compression != 0 or filtering != 0:
        raise PngError("unknown compression or filter method")
    if interlace != 0:
        raise PngError("interlaced PNG: canvases and renders are written without interlacing")
    if depth < 8:
        raise PngError("%d-bit samples: canvases and renders are written at 8 or 16 bits" % depth)
    if ctype == 3 and not palette:
        raise PngError("a palette image with no PLTE chunk")
    if not idat:
        raise PngError("no IDAT chunk")
    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error as error:
        raise PngError("the image data doesn't inflate: %s" % error)
    bpp = _PNG_CHANNELS[ctype] * depth // 8
    stride = width * bpp
    if len(raw) != height * (stride + 1):
        raise PngError("inflated to %d bytes, expected %d for %dx%d" % (len(raw), height * (stride + 1), width, height))
    step = max(1, int(math.ceil(math.sqrt(width * height / float(max_samples)))))
    sample_stride = depth // 8  # 16-bit samples: keep the high byte
    colours = collections.Counter()
    digest = hashlib.sha256()
    grid = bytearray() if keep_grid else None
    prev = bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        row = _unfilter(raw[start], bytearray(raw[start + 1:start + 1 + stride]), prev, bpp)
        digest.update(row)
        if y % step == 0:
            for x in range(0, width, step):
                i = x * bpp
                colour = _rgba(ctype, row[i:i + bpp:sample_stride], palette, transparency)
                colours[colour] += 1
                if grid is not None:
                    grid.extend(colour[:3])
        prev = row
    image = PngImage(str(path), len(data), width, height, depth, ctype, chunks, colours, digest.hexdigest())
    if grid is not None:
        image.grid, image.grid_step = bytes(grid), step
    return image


def grid_difference(a, b):
    """Mean absolute per-channel RGB difference, in 8-bit levels, between two images read with keep_grid,
    sample for sample; and the fraction of samples with any channel more than 16 levels apart."""
    if a.grid is None or b.grid is None:
        raise PngError("both images must be read with keep_grid")
    if a.size != b.size or a.grid_step != b.grid_step or len(a.grid) != len(b.grid):
        raise PngError("%s and %s don't share a sample grid" % (a.describe(), b.describe()))
    total = far = 0
    ga, gb = a.grid, b.grid
    for i in range(0, len(ga), 3):
        dr, dg, db = abs(ga[i] - gb[i]), abs(ga[i + 1] - gb[i + 1]), abs(ga[i + 2] - gb[i + 2])
        total += dr + dg + db
        if dr > 16 or dg > 16 or db > 16:
            far += 1
    samples = len(ga) // 3
    return total / float(len(ga)), far / float(samples)


def png_header_size(data):
    """(width, height) from a PNG's bytes, after checking the signature and that IHDR comes first."""
    if not data.startswith(_PNG_SIGNATURE) or data[12:16] != b"IHDR":
        raise PngError("not a PNG")
    return struct.unpack(">II", data[16:24])


# --------------------------------------------------------------------------------------------------
# The build under test.

class Build:
    def __init__(self, root, agent, configuration, bundle, executable, cli, info):
        self.root = root
        self.agent = agent
        self.configuration = configuration
        self.bundle = bundle
        self.executable = executable
        self.cli = cli
        self.info = info


def _load_plist(path):
    with open(str(path), "rb") as handle:
        return plistlib.load(handle)


def derive_build(root, agent, configuration):
    root = Path(realpath(root))
    for needed in ("Engine/Package.swift", "examples/examples.layerthing"):
        if not (root / needed).is_file():
            raise SetupError("%s isn't a LayerThing tree: it has no %s" % (root, needed))
    derived = root / "build" / "DerivedData"

    def bundle_for(name):
        return derived / name / "Build" / "Products" / configuration / APP_NAME

    if not agent:
        agent = os.environ.get("AGENT_NAME") or None
    if not agent:
        found = []
        if derived.is_dir():
            for folder in sorted(derived.iterdir()):
                info = bundle_for(folder.name) / "Contents" / "Info.plist"
                if folder.name == DESIGNER_BUILD or not info.is_file():
                    continue
                try:
                    if _load_plist(info).get("CFBundleIdentifier") == AGENT_BUNDLE_ID:
                        found.append(folder.name)
                except Exception:
                    continue
        if len(found) != 1:
            raise SetupError(
                ("No agent build of LayerThing under %s." % derived if not found else
                 "Several agent builds under %s: %s." % (derived, ", ".join(found)))
                + " Pass --agent-name NAME (or set AGENT_NAME); build one with: cd %s && AGENT_NAME=<name> make build" % root)
        agent = found[0]
    if agent == DESIGNER_BUILD:
        raise SetupError("AGENT_NAME CODEX is the designer's own build; this check only runs agent builds.")
    if "/" in agent or agent in (".", ".."):
        raise SetupError("%r isn't an agent name" % agent)

    bundle = bundle_for(agent)
    info_path = bundle / "Contents" / "Info.plist"
    if not info_path.is_file():
        raise SetupError("No %s at %s. Build it with: cd %s && AGENT_NAME=%s make build"
                         % (APP_NAME, bundle, root, agent))
    info = _load_plist(info_path)
    bundle_id = info.get("CFBundleIdentifier")
    if bundle_id != AGENT_BUNDLE_ID:
        raise SetupError("%s has bundle id %r, not the agent id %s; refusing to run it." % (bundle, bundle_id, AGENT_BUNDLE_ID))
    for doc_type in info.get("CFBundleDocumentTypes") or []:
        if doc_type.get("LSHandlerRank") != "None":
            raise SetupError("%s claims documents (LSHandlerRank %r); agent builds claim none." % (bundle, doc_type.get("LSHandlerRank")))
    source = info.get("LTSourceRoot")
    if not source:
        raise SetupError("%s has no LTSourceRoot, so it can't be tied to %s." % (bundle, root))
    if realpath(source) != str(root):
        raise SetupError("%s was built from %s, not %s." % (bundle, source, root))
    executable = bundle / "Contents" / "MacOS" / str(info.get("CFBundleExecutable") or "")
    if not executable.is_file() or not os.access(str(executable), os.X_OK):
        raise SetupError("No executable at %s" % executable)

    cli = None
    for candidate in (root / "Engine/.build/release/layerthing",
                      root / "Engine/.build/arm64-apple-macosx/release/layerthing"):
        if candidate.is_file() and os.access(str(candidate), os.X_OK):
            cli = Path(realpath(candidate))
            break
    if cli is None:
        raise SetupError("No release CLI at %s. Build it with: cd %s && make cli"
                         % (root / "Engine/.build/release/layerthing", root))
    return Build(root, agent, configuration, bundle, executable, cli, info)


# --------------------------------------------------------------------------------------------------
# Running things.

class Run:
    def __init__(self, args, status, out, err, seconds):
        self.args = args
        self.status = status
        self.out = out
        self.err = err
        self.seconds = seconds

    def brief(self):
        shown = " ".join(a if len(a) < 160 else a[:157] + "..." for a in self.args)
        text = "layerthing %s -> exit %d in %.1fs" % (shown, self.status, self.seconds)
        if self.err.strip():
            text += "; stderr: " + _short(self.err.strip(), 500)
        return text


def tree_digest(folder):
    digest = hashlib.sha256()
    if not folder.is_dir():
        return None
    for path in sorted(p for p in folder.rglob("*") if p.is_file() and p.name != ".DS_Store"):
        digest.update(str(path.relative_to(folder)).encode() + b"\0")
        digest.update(path.read_bytes())
    return digest.hexdigest()


def default_support_dir():
    return Path.home() / "Library" / "Application Support" / "LayerThing"


def layer_of(states, layer_id):
    return next((layer for layer in states.get("layers", []) if layer.get("id") == layer_id), None)


def transition_to(look, layer, origin, when):
    for t in look.get("transitions") or []:
        if t.get("layer", layer) == layer and t.get("from") in (origin, "*") and t.get("when") == when:
            return t.get("to")
    return None


def state_values(look, state_id):
    for state in look.get("states") or []:
        if state.get("id") == state_id:
            return state.get("values") or {}
    return {}


def in_sweet_spot(spec, value):
    kind, sweet = spec.get("type"), spec.get("sweet")
    if kind == "number":
        if not is_number(value):
            return False
        lo, hi = (sweet if isinstance(sweet, list) and len(sweet) == 2 else [spec.get("min", 0), spec.get("max", 1)])
        lo, hi = min(lo, hi), max(lo, hi)
        slack = spec.get("step") or 0
        if not (lo - slack - 1e-9 <= value <= hi + slack + 1e-9):
            return False
        if spec.get("step"):
            k = (value - spec.get("min", 0)) / float(spec["step"])
            return abs(k - round(k)) < 1e-6
        return True
    if kind == "color":
        ok = isinstance(value, str) and value.startswith("#") and len(value) in (7, 9)
        return ok and (not sweet or value.lower() in [s.lower() for s in sweet])
    if kind == "bool":
        return isinstance(value, bool)
    if kind == "choice":
        pool = [s for s in (sweet or []) if isinstance(s, str)] or spec.get("options") or []
        return value in pool
    if kind == "seed":
        return isinstance(value, str) and value != ""
    return False


class Suite:
    def __init__(self, build, args):
        self.build = build
        self.args = args
        self.scale = max(0.1, float(args.timeout_scale))
        self.t0 = time.monotonic()
        self.procs = []
        self.app = None
        self.app_log = None
        self.work = None
        self.socket = None
        self.out = None
        self.last_run = None
        self.poll_note = ""
        self.results = []
        self.warnings = []
        self.cleaned = False
        self.catalog = None
        self.cursor0 = None
        self.p3 = None
        self.p3_canvas = None
        self.closed_canvas = None
        self.spawned = None
        self.expect_file = {}
        self.pre_list = None
        self.pre_pages = None
        self.pre_dials = None
        self.saved = False
        self.live_reload_ok = False
        base = {k: v for k, v in os.environ.items()
                if not k.startswith("LAYERTHING_") and k != "__CFBundleIdentifier"}
        self.app_env = dict(base)
        self.cli_env = dict(base)
        self.isolation_before = self.isolation_snapshot()

    # ---- small things -------------------------------------------------------------------------

    def t(self, seconds):
        return seconds * self.scale

    def log(self, text):
        print("[%6.1fs] %s" % (time.monotonic() - self.t0, text), flush=True)

    def isolation_snapshot(self):
        support = default_support_dir()
        sock = support / "control.sock"
        try:
            st = os.lstat(str(sock))
            sock_state = (st.st_ino, st.st_mtime_ns)
        except OSError:
            sock_state = None
        shots = support / "screenshots"
        try:
            names = set(os.listdir(str(shots)))
        except OSError:
            names = set()
        return {"socket": sock_state, "screenshots": names,
                "examples": tree_digest(self.build.root / "examples")}

    # ---- the CLI ------------------------------------------------------------------------------

    def run_cli(self, args, input_text="", timeout=T_CALL):
        args = [str(a) for a in args]
        env = dict(self.cli_env)
        env["LAYERTHING_SOCKET"] = str(self.socket)
        if _VERBOSE[0]:
            self.log("   $ layerthing " + " ".join(a if len(a) < 200 else a[:197] + "..." for a in args))
        start = time.monotonic()
        try:
            done = subprocess.run([str(self.build.cli)] + args, input=input_text, capture_output=True,
                                  encoding="utf-8", errors="replace", env=env, cwd=str(self.work),
                                  timeout=self.t(timeout))
        except subprocess.TimeoutExpired:
            self.last_run = Run(args, -1, "", "(killed after %.0fs)" % self.t(timeout), self.t(timeout))
            raise CheckFailed("layerthing %s didn't finish within %.0fs" % (" ".join(args[:2]), self.t(timeout)))
        run = Run(args, done.returncode, done.stdout, done.stderr, time.monotonic() - start)
        self.last_run = run
        # The guard for "never start an app": with LAYERTHING_SOCKET set the CLI must not try.
        expect("layerthing: starting" not in run.err, "the CLI never tries to start an app", run.brief())
        return run

    def call(self, command, params=None, timeout=T_CALL):
        args = ["call", command] + ([json.dumps(params)] if params is not None else [])
        run = self.run_cli(args, timeout=timeout)
        expect(run.status == 0, "%s %s succeeds" % (command, _short(params or {}, 200)), run.brief())
        result = parse_json(run.out, "layerthing call " + command)
        expect(isinstance(result, dict), "%s answers a JSON object" % command, result)
        return result

    def call_fails(self, command, params=None, code=1, contains=(), timeout=T_CALL):
        args = ["call", command] + ([json.dumps(params)] if params is not None else [])
        run = self.run_cli(args, timeout=timeout)
        what = "%s %s" % (command, _short(params or {}, 200))
        expect(run.status == code, "%s is refused with exit %d" % (what, code), run.brief())
        expect(run.out.strip() == "", "a refused %s prints nothing on stdout" % command, run.out)
        expect(run.err.strip() != "", "a refused %s says why on stderr" % command)
        for text in contains:
            expect(text in run.err, "the refusal of %s mentions %r" % (command, text), run.err)
        return run.err

    def mcp(self, messages, timeout=T_MCP):
        text = "".join((m if isinstance(m, str) else json.dumps(m)) + "\n" for m in messages)
        run = self.run_cli(["mcp"], input_text=text, timeout=timeout)
        expect(run.status == 0, "layerthing mcp ends cleanly when its input ends", run.brief())
        expect("layerthing mcp: serving" in run.err, "layerthing mcp announces itself on stderr, not stdout", run.err)
        replies = []
        for line in run.out.split("\n"):
            if line.strip():
                reply = parse_json(line, "layerthing mcp (stdout must carry protocol messages only)")
                expect(isinstance(reply, dict) and reply.get("jsonrpc") == "2.0", "every MCP reply is JSON-RPC 2.0", reply)
                replies.append(reply)
        return run, replies

    # ---- the socket and the app ---------------------------------------------------------------

    def raw(self, payload, replies, timeout=10.0):
        """Write bytes to the private socket and read `replies` lines back."""
        conn = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        conn.settimeout(self.t(timeout))
        try:
            conn.connect(str(self.socket))
            conn.sendall(payload)
            buffer, out = b"", []
            while len(out) < replies:
                chunk = conn.recv(65536)
                if not chunk:
                    break
                buffer += chunk
                while b"\n" in buffer and len(out) < replies:
                    line, buffer = buffer.split(b"\n", 1)
                    if line.strip():
                        out.append(json.loads(line.decode("utf-8")))
            return out
        finally:
            conn.close()

    def probe(self):
        try:
            replies = self.raw(b'{"id": 1, "command": "app.status", "params": {}}\n', 1, timeout=2.0)
        except (OSError, ValueError):
            return None
        return replies[0] if replies and replies[0].get("ok") is True else None

    def app_log_tail(self, lines=25):
        if not self.app_log or not self.app_log.exists():
            return ""
        text = self.app_log.read_text(encoding="utf-8", errors="replace").splitlines()
        return "\n".join("        | " + line for line in text[-lines:])

    def assert_app_alive(self):
        if self.app is not None and self.app.poll() is not None:
            raise CheckFailed("the app exited (status %s)\n%s" % (self.app.returncode, self.app_log_tail()))

    def launch(self, label):
        expect(self.probe() is None, "nothing answers on the private socket before instance %s starts" % label)
        self.app_log = self.work / "logs" / ("app-%s.log" % label)
        command = [str(self.build.executable), "-LTHeadless", "YES", "-LTSocket", str(self.socket),
                   "-ApplePersistenceIgnoreState", "YES"]
        self.log("   launching %s" % " ".join(command))
        with open(str(self.app_log), "wb") as log:
            proc = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                    env=self.app_env, cwd=str(self.work), start_new_session=True, close_fds=True)
        self.procs.append(proc)
        self.app = proc
        deadline = time.monotonic() + self.t(T_LAUNCH)
        while True:
            self.assert_app_alive()
            if self.probe() is not None:
                break
            if time.monotonic() >= deadline:
                raise CheckFailed("instance %s (pid %d) didn't answer on %s within %.0fs\n%s"
                                  % (label, proc.pid, self.socket, self.t(T_LAUNCH), self.app_log_tail()))
            time.sleep(0.2)
        self.log("   instance %s is pid %d, answering on %s" % (label, proc.pid, self.socket))
        status = self.call("app.status")
        expect(status.get("boards") == [], "a fresh headless instance has no boards open (nothing restored)", status)
        expect(status.get("errors") == [], "a fresh instance reports no errors", status.get("errors"))
        return proc

    def stop_process(self, proc, grace=8.0):
        """SIGTERM, then SIGKILL, to the process and its own group (start_new_session made pgid == pid).
        Signals only go while the process is unreaped, so the group id can't have been reused."""
        if proc.poll() is not None:
            return
        for sig, wait in ((signal.SIGTERM, grace), (signal.SIGKILL, 10.0)):
            try:
                os.killpg(proc.pid, sig)
            except ProcessLookupError:
                pass
            except PermissionError:
                try:
                    proc.send_signal(sig)
                except ProcessLookupError:
                    pass
            try:
                proc.wait(timeout=wait)
                return
            except subprocess.TimeoutExpired:
                continue

    def poll(self, what, fn, timeout, interval=0.3):
        deadline = time.monotonic() + self.t(timeout)
        self.poll_note = ""
        while True:
            self.assert_app_alive()
            value = fn()
            if value:
                return value
            if time.monotonic() >= deadline:
                raise CheckFailed("timed out after %.0fs waiting for %s%s"
                                  % (self.t(timeout), what, ("; last seen: " + self.poll_note) if self.poll_note else ""))
            time.sleep(interval)

    def wait_ready(self, ids=None, board=None, timeout=T_READY):
        params = {"board": board} if board else None

        def ready():
            listing = self.call("board.list", params)
            showing = listing.get("showing")
            canvases = listing.get("canvases") or []
            if ids:
                wanted = [c for c in canvases if c.get("id") in ids]
                missing = set(ids) - set(c.get("id") for c in wanted)
                expect(not missing, "canvases %s are on the board" % sorted(ids), sorted(missing))
            else:
                wanted = [c for c in canvases if c.get("page", showing) == showing]
            failed = [(c.get("id"), c.get("error")) for c in wanted if c.get("status") == "failed"]
            expect(not failed, "no canvas fails to load", failed)
            waiting = [c.get("id") for c in wanted if c.get("status") != "ready"]
            self.poll_note = "still loading: %s" % waiting
            return listing if not waiting else None

        return self.poll("canvases %s to be ready" % (sorted(ids) if ids else "on the showing page"), ready, timeout)

    def wait_layer(self, canvas, layer, state, timeout=20.0):
        def at_rest():
            states = self.call("states.get", {"canvas": canvas})
            found = layer_of(states, layer)
            expect(found is not None, "%s has a layer %s" % (canvas, layer), states.get("layers"))
            self.poll_note = "%s is %r at %r" % (layer, found.get("state"), found.get("progress"))
            progress = found.get("progress")
            return states if found.get("state") == state and is_number(progress) and progress >= 0.999 else None

        return self.poll("%s's %s layer to rest in %s" % (canvas, layer, state), at_rest, timeout)

    def screenshot(self, canvas, name, size, board=None, warning=False, keep_grid=False):
        path = self.out / name
        expect(not path.exists(), "the screenshot path %s is new" % name)
        params = {"canvas": canvas, "path": str(path)}
        if board:
            params["board"] = board
        result = self.call("canvas.screenshot", params, timeout=T_SLOW_CALL)
        expect(realpath(result.get("path", "")) == str(path), "canvas.screenshot wrote where it was told", result)
        expect(path.is_file() and path.stat().st_size > 0, "the screenshot %s is a non-empty file" % name)
        try:
            image = read_png(path, keep_grid=keep_grid)
        except PngError as error:
            raise CheckFailed("the screenshot of %s isn't a valid PNG: %s" % (canvas, error))
        expect(image.size == tuple(size), "the screenshot of %s is %dx%d, the canvas's own pixel size" % ((canvas,) + tuple(size)),
               image.describe())
        expect((result.get("width"), result.get("height")) == image.size,
               "canvas.screenshot reports the PNG's own size", result)
        expect(image.opaque_fraction() > 0.99, "the screenshot of %s is opaque, as canvases show" % canvas, image.describe())
        expect(image.distinct >= 2, "the screenshot of %s isn't one flat colour" % canvas, image.describe())
        if warning:
            expect(isinstance(result.get("warning"), str) and result["warning"],
                   "a screenshot of a failed canvas says it is the last good frame", result)
        else:
            expect("warning" not in result, "a screenshot of a working canvas carries no warning", result)
        if _VERBOSE[0]:
            self.log("   %s: %s" % (name, image.describe()))
        return result, image

    def shot_until(self, canvas, stem, size, ok, what, timeout=20.0):
        """Screenshots until `ok(image)` holds, for a web page that may still be drawing its latest change.
        Every shot is checked as a screenshot; returns the first that passes."""
        shots = []

        def attempt():
            _, image = self.screenshot(canvas, "%s-%d.png" % (stem, len(shots)), size)
            shots.append(image)
            self.poll_note = image.describe()
            return image if ok(image) else None

        return self.poll(what, attempt, timeout, interval=0.5)

    def board_canvas(self, listing, canvas_id):
        found = [c for c in listing.get("canvases") or [] if c.get("id") == canvas_id]
        expect(len(found) == 1, "board.list has exactly one canvas %s" % canvas_id, [c.get("id") for c in listing.get("canvases") or []])
        return found[0]

    def expected_values(self, canvas_id):
        look = self.looks[canvas_id]
        values = {d["id"]: (d["default"].lower() if d.get("type") == "color" else d["default"]) for d in look["dials"]}
        for k, v in (self.file_canvases[canvas_id].get("dials") or {}).items():
            if k in values:
                values[k] = v.lower() if isinstance(v, str) and v.startswith("#") else v
        return values

    def record_file(self, canvas_id, **fields):
        self.expect_file.setdefault(canvas_id, {}).update(fields)

    # ---- the run ------------------------------------------------------------------------------

    def run(self):
        plan = [
            ("Private workspace", self.sec_workspace, True),
            ("CLI with no app", self.sec_cli_without_app, False),
            ("Offline check, render and export", self.sec_offline, False),
            ("Launch instance A", lambda: self.launch("A"), True),
            ("Control socket protocol", self.sec_protocol, False),
            ("Open the copied examples board", self.sec_open_board, True),
            ("Dials", self.sec_dials, False),
            ("Metal screenshots and resize", self.sec_metal_screenshots, False),
            ("Graph", self.sec_graph, False),
            ("States and inputs", self.sec_states, False),
            ("Web canvases", self.sec_web, False),
            ("Pages", self.sec_pages, False),
            ("Canvas add, move, close", self.sec_canvas_crud, False),
            ("Select, logs, reload", self.sec_select_logs_reload, False),
            ("Live reload", self.sec_live_reload, False),
            ("Screenshot refusals", self.sec_screenshot_refusals, False),
            ("Activity", self.sec_activity, False),
            ("Save", self.sec_save, False),
            ("Several boards", self.sec_several_boards, False),
            ("Quit instance A", self.sec_stop_a, True),
            ("Launch instance B", lambda: self.launch("B"), True),
            ("Reopen the saved board", self.sec_reopen, False),
            ("MCP", self.sec_mcp, False),
            ("Zoomed web screenshot", self.sec_zoomed_web, False),
            ("Currents demo", self.sec_currents, False),
            ("Quit instance B", self.sec_stop_b, False),
        ]
        aborted = None
        for name, fn, fatal in plan:
            if aborted:
                self.results.append((name, "skipped", "after %s failed" % aborted))
                continue
            if self.section(name, fn) == "failed" and fatal:
                aborted = name
        return 1 if any(status == "failed" for _, status, _ in self.results) else 0

    def section(self, name, fn):
        self.log("== " + name)
        checks = _STATS["checks"]
        start = time.monotonic()
        try:
            fn()
        except Skip as why:
            self.results.append((name, "skipped", str(why)))
            self.log("   SKIPPED: %s" % why)
            return "skipped"
        except CheckFailed as failure:
            self.report_failure(name, str(failure))
            return "failed"
        except Exception:
            self.report_failure(name, "unexpected error:\n" + traceback.format_exc().rstrip())
            return "failed"
        self.results.append((name, "passed", "%d checks, %.1fs" % (_STATS["checks"] - checks, time.monotonic() - start)))
        self.log("   passed (%d checks)" % (_STATS["checks"] - checks))
        return "passed"

    def report_failure(self, name, message):
        self.results.append((name, "failed", message.splitlines()[0]))
        self.log("   FAILED: " + message.replace("\n", "\n        "))
        if self.last_run is not None:
            self.log("   last command: " + self.last_run.brief())

    # ---- sections: setup and the CLI on its own -----------------------------------------------

    def sec_workspace(self):
        self.work = Path(realpath(tempfile.mkdtemp(prefix=WORK_PREFIX, dir="/tmp")))
        self.socket = self.work / "x.sock"
        self.app_log = None
        self.log("   workspace %s" % self.work)
        expect(len(str(self.socket).encode()) <= SUN_PATH_MAX, "the private socket path fits a Unix socket address", str(self.socket))
        default_socket = default_support_dir() / "control.sock"
        expect(realpath(self.socket) != realpath(default_socket), "the private socket isn't the default socket")
        for sub in ("out", "fixtures", "logs"):
            (self.work / sub).mkdir()
        self.out = self.work / "out"
        self.fixtures = self.work / "fixtures"
        self.examples = self.work / "examples"
        shutil.copytree(str(self.build.root / "examples"), str(self.examples), ignore=shutil.ignore_patterns(".DS_Store"))
        self.board_file = self.examples / "examples.layerthing"
        self.board_json = json.loads(self.board_file.read_text(encoding="utf-8"))
        canvases = self.board_json.get("canvases") or []
        self.file_canvases = {c["id"]: c for c in canvases}
        self.file_pages = self.board_json.get("pages") or [{"id": "p1", "name": "Page 1"}]
        self.first_page = self.file_pages[0]["id"]
        self.showing0 = self.board_json.get("page") or self.first_page
        self.looks, self.look_dirs = {}, {}
        for c in canvases:
            if c.get("look"):
                folder = Path(realpath(self.examples / c["look"]))
                self.look_dirs[c["id"]] = folder
                self.looks[c["id"]] = json.loads((folder / "look.json").read_text(encoding="utf-8"))

        # What this check leans on, read from the copied examples rather than assumed.
        for cid, kind in ((SPECKS, "metal"), (TIDE, "metal"), (SCREEN, "metal"), (POP, "web"), (POSTER, "web")):
            c = self.file_canvases.get(cid)
            expect(c is not None and c.get("output") == kind and cid in self.looks,
                   "examples.layerthing has the %s canvas, drawing %s" % (cid, kind), c)
            expect(c.get("page", self.first_page) == self.showing0, "%s is on the page the board opens on" % cid, c)
        hidden = [c["id"] for c in canvases if c.get("page", self.first_page) != self.showing0]
        expect(hidden, "examples.layerthing has canvases on a page that doesn't show at first")
        self.hidden_canvas = hidden[0]
        tide = self.looks[TIDE]
        self.tide_motion = next(l for l in tide["layers"] if not l.get("blend") and l.get("initial") and transition_to(tide, l["id"], l["initial"], "tap"))
        self.tide_blend = next(l for l in tide["layers"] if l.get("blend"))
        expect((self.look_dirs[TIDE] / "graph.json").is_file(), "tide has a graph.json")
        pop = self.looks[POP]
        self.pop_layer = pop["layers"][0]
        self.pop_open = transition_to(pop, self.pop_layer["id"], self.pop_layer.get("initial"), None)
        expect(self.pop_open, "pop opens by itself after loading (a transition with no when)", pop.get("transitions"))
        poster = self.looks[POSTER]
        self.poster_layer = poster["layers"][0]
        self.poster_tapped = transition_to(poster, self.poster_layer["id"], self.poster_layer.get("initial"), "tap")
        expect(self.poster_tapped, "a tap moves poster to another state", poster.get("transitions"))
        expect(not self.looks[SPECKS].get("states") and not self.looks[SPECKS].get("inputs"), "specks has no states or inputs")

        # Fixtures for refusals, outside the examples copy.
        (self.fixtures / "broken.layerthing").write_text("{ this is not json\n", encoding="utf-8")
        (self.fixtures / "newer.layerthing").write_text(json.dumps({"format": "layerthing.board", "version": 999, "canvases": []}), encoding="utf-8")
        typo = json.loads((self.look_dirs[SPECKS] / "look.json").read_text(encoding="utf-8"))
        first = typo["dials"][0]
        first["lable"] = first.pop("label", "Typo")
        (self.fixtures / "typo").mkdir()
        (self.fixtures / "typo" / "look.json").write_text(json.dumps(typo, indent=2), encoding="utf-8")
        (self.fixtures / "empty").mkdir()

    def sec_cli_without_app(self):
        run = self.run_cli([])
        expect(run.status == 0 and "layerthing call" in run.out, "layerthing with no arguments prints its usage", run.brief())
        run = self.run_cli(["frobnicate"])
        expect(run.status == 2, "an unknown subcommand is a usage error (exit 2)", run.brief())

        run = self.run_cli(["commands"])
        expect(run.status == 0, "layerthing commands lists the catalog", run.brief())
        listed = [line.split()[0] for line in run.out.splitlines() if line.strip()]
        run = self.run_cli(["commands", "--json"])
        expect(run.status == 0, "layerthing commands --json prints the catalog", run.brief())
        catalog = parse_json(run.out, "layerthing commands --json")
        expect(isinstance(catalog, list) and catalog, "the catalog is a non-empty list", catalog)
        names = [spec.get("name") for spec in catalog]
        expect(listed == names, "commands and commands --json list the same commands in the same order", [listed, names])
        missing = [name for name in CONTRACT_COMMANDS if name not in names]
        expect(not missing, "the catalog has every command in docs/CONTRACT.md", missing)
        for spec in catalog:
            expect(isinstance(spec.get("summary"), str) and spec["summary"].strip(), "%s has a summary" % spec.get("name"))
            params = spec.get("params")
            expect(isinstance(params, dict) and params.get("type") == "object", "%s takes an object schema" % spec.get("name"), params)
        by_name = {spec["name"]: spec for spec in catalog}
        expect(by_name["app.status"].get("readOnly") is True, "app.status is marked read-only", by_name["app.status"])
        expect(by_name["dials.set"].get("readOnly") is not True, "dials.set isn't marked read-only", by_name["dials.set"])
        expect(by_name["canvas.close"].get("destructive") is True, "canvas.close is marked destructive", by_name["canvas.close"])
        expect("path" in (by_name["board.open"]["params"].get("required") or []), "board.open requires a path", by_name["board.open"])
        self.catalog = catalog

        for args, start in ((["commands", "--yaml"], None), (["call"], None),
                            (["call", "canvas.explode"], 'Unknown command "canvas.explode"'),
                            (["call", "dials.get", "[1]"], "Params must be a JSON object"),
                            (["call", "dials.get", "{"], "Params must be a JSON object"),
                            (["check"], None)):
            run = self.run_cli(args)
            expect(run.status == 2, "layerthing %s is a usage error (exit 2)" % " ".join(args), run.brief())
            expect(run.out == "", "a usage error prints nothing on stdout", run.out)
            if start:
                expect(run.err.startswith(start), "the usage error says %r" % start, run.err)

        run = self.run_cli(["call", "app.status"])
        expect(run.status == 3, "with no app on the private socket, call exits 3", run.brief())
        expect("LAYERTHING_SOCKET is set, so LayerThing wasn't started." in run.err,
               "the CLI says it didn't start LayerThing because LAYERTHING_SOCKET is set", run.err)
        expect(run.seconds < self.t(10), "and it gives up at once rather than waiting for an app", "%.1fs" % run.seconds)
        expect(not os.path.lexists(str(self.socket)), "nothing created the private socket")

        result = self.call("look.check", {"path": str(self.look_dirs[TIDE])})
        expect(result.get("ok") is True and result.get("problems") == [] and result.get("unknownKeys") == [],
               "look.check needs no app and passes tide", result)
        expect(result.get("name") == self.looks[TIDE]["name"], "look.check names the look", result)

        run, replies = self.mcp([
            {"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "app_status", "arguments": {}}},
        ])
        expect([r.get("id") for r in replies] == [1, 2], "MCP with no app answers each request in order", replies)
        tools = (replies[0].get("result") or {}).get("tools") or []
        expect(sorted(t.get("name") for t in tools) == sorted(n.replace(".", "_") for n in names),
               "with no app, MCP lists the CLI's own catalog as tools", [t.get("name") for t in tools])
        call = replies[1].get("result") or {}
        text = " ".join(c.get("text", "") for c in call.get("content") or [])
        expect(call.get("isError") is True and "wasn't started" in text,
               "with no app, an MCP tool call comes back as a tool error saying the app wasn't started", call)

    def sec_offline(self):
        for cid, folder in sorted(self.look_dirs.items()):
            if cid not in (SPECKS, TIDE, SCREEN, POP, POSTER):
                continue
            run = self.run_cli(["check", folder], timeout=T_CALL)
            result = parse_json(run.out, "layerthing check")
            expect(run.status == 0 and result.get("ok") is True, "layerthing check passes the %s example" % cid, run.brief() + " " + run.out)
            expect(result.get("problems") == [] and result.get("unknownKeys") == [], "%s has no problems or unknown keys" % cid, result)
            expect(result.get("name") == self.looks[cid]["name"] and realpath(result.get("folder", "")) == str(folder),
                   "layerthing check names %s's look and folder" % cid, result)
        run = self.run_cli(["check", self.fixtures / "typo"])
        result = parse_json(run.out, "layerthing check")
        expect(run.status == 1 and result.get("ok") is False, "layerthing check fails a look with a misspelt key (exit 1)", run.brief())
        expect("look.json: dials[0].lable" in (result.get("unknownKeys") or []), "and names the misspelt key", result)
        run = self.run_cli(["check", self.fixtures / "empty"])
        result = parse_json(run.out, "layerthing check")
        expect(run.status == 1 and str(((result.get("problems") or [""])[0])).startswith("No look.json in"),
               "layerthing check fails a folder with no look.json", run.brief() + " " + run.out)

        # render: a Metal look to a PNG, with no app.
        out = self.out / "render-specks.png"
        run = self.run_cli(["render", self.look_dirs[SPECKS], "--out", out, "--size", "64x48",
                            "--dials", json.dumps({"paper": "#ff0000", "size": 0.1})], timeout=T_OFFLINE)
        expect(run.status == 0, "layerthing render draws specks", run.brief())
        expect(realpath(run.out.strip()) == str(out), "render prints the path it wrote", run.out)
        image = read_png(out)
        expect(image.size == (64, 48), "the render is the asked 64x48", image.describe())
        colour, share = image.dominant()
        expect(image.fraction_near((255, 0, 0), 1) > 0.5, "the render's paper is the --dials paper, #ff0000", image.describe())
        expect(image.distinct >= 2, "the render shows dots on the paper", image.describe())

        out = self.out / "render-screen-og.png"
        run = self.run_cli(["render", self.look_dirs[SCREEN], "--out", out, "--size", "og"], timeout=T_OFFLINE)
        expect(run.status == 0, "layerthing render draws screen at a size preset", run.brief())
        image = read_png(out)
        expect(image.size == (1200, 630), "--size og draws 1200x630", image.describe())
        expect(image.distinct >= 3, "the screen render has real content", image.describe())

        state = self.looks[TIDE]["states"][-1]["id"]
        out = self.out / "render-tide-state.png"
        run = self.run_cli(["render", self.look_dirs[TIDE], "--out", out, "--size", "40x50", "--state", state], timeout=T_OFFLINE)
        expect(run.status == 0, "layerthing render --state %s draws tide" % state, run.brief())
        expect(read_png(out).size == (40, 50), "the --state render is 40x50")

        refusals = [
            (["render", self.look_dirs[TIDE], "--out", self.out / "no-state.png", "--size", "8x8", "--state", "nope"], 1, "no-state.png"),
            (["render", self.look_dirs[POP], "--out", self.out / "no-metal.png", "--size", "8x8"], 1, "no-metal.png"),
            (["render", self.look_dirs[SPECKS], "--out", self.out / "bad-dial.png", "--size", "8x8", "--dials", '{"nope": 1}'], 1, "bad-dial.png"),
            (["render", self.look_dirs[SPECKS], "--out", self.out / "shot.jpg", "--size", "8x8"], 2, "shot.jpg"),
            (["render", self.look_dirs[SPECKS], "--out", self.out / "bad-time.png", "--size", "8x8", "--time", "-1"], 2, "bad-time.png"),
            (["render", self.look_dirs[SPECKS], "--size", "8x8"], 2, None),
        ]
        for args, code, made in refusals:
            run = self.run_cli(args, timeout=T_OFFLINE)
            expect(run.status == code, "layerthing %s is refused with exit %d" % (" ".join(str(a) for a in args[2:]), code), run.brief())
            if made:
                expect(not (self.out / made).exists(), "a refused render writes no %s" % made)
        keep = self.out / "keep-me.png"
        keep.write_text("not a picture\n", encoding="utf-8")
        run = self.run_cli(["render", self.look_dirs[SPECKS], "--out", keep, "--size", "8x8"], timeout=T_OFFLINE)
        expect(run.status == 2, "render won't replace a file that isn't a PNG (exit 2)", run.brief())
        expect(keep.read_text(encoding="utf-8") == "not a picture\n", "and leaves that file as it was")

        # export: Metal (screen, the most spices) and web (poster, pop), each into a new folder.
        screen = self.looks[SCREEN]
        to = self.out / "export-screen-metal"
        run = self.run_cli(["export", self.look_dirs[SCREEN], "--output", "metal", "--to", to, "--size", "32x32"], timeout=T_OFFLINE)
        expect(run.status == 0, "layerthing export --output metal writes screen", run.brief())
        result = parse_json(run.out, "layerthing export")
        expect(result.get("files") == ["README.md", "dials.json", "look.metal", "reference.png", "states.json"],
               "a Metal export holds README.md, dials.json, look.metal, reference.png and states.json", result)
        expect(realpath(result.get("folder", "")) == str(to), "export names the folder it wrote", result)
        expect(sorted(os.listdir(str(to))) == result["files"], "the folder holds exactly the files listed", sorted(os.listdir(str(to))))
        reference = read_png(to / "reference.png")
        expect(reference.size == (32, 32), "reference.png is drawn at --size 32x32", reference.describe())
        dials = json.loads((to / "dials.json").read_text(encoding="utf-8")).get("dials") or []
        expect([d.get("id") for d in dials] == [d["id"] for d in screen["dials"]], "dials.json lists screen's dials in slot order", dials)
        expect(all(same(d.get("default"), s.get("default")) for d, s in zip(dials, screen["dials"])), "dials.json keeps each default")
        states = json.loads((to / "states.json").read_text(encoding="utf-8"))
        expect(isinstance(states, dict), "states.json is an object", states)
        source = (to / "look.metal").read_text(encoding="utf-8")
        expect("struct LTDials" in source and "look_main" in source and "lt_vertex" in source,
               "look.metal holds the prelude, the LTDials struct and the look", source[:300])
        expect("#line" not in source, "look.metal has no #line marks naming files it doesn't ship")
        spices = next(o for o in screen["outputs"] if o["kind"] == "metal").get("spices") or []
        expect(all(("// spice: %s" % s) in source for s in spices), "look.metal folds in every spice screen lists", spices)
        readme = (to / "README.md").read_text(encoding="utf-8")
        expect(all(("| %d | `%s` |" % (i, d["id"])) in readme for i, d in enumerate(screen["dials"])),
               "the README tables every LTDials slot")

        for cid in (POSTER, POP):
            look = self.looks[cid]
            entry = next(o for o in look["outputs"] if o["kind"] == "web")
            to = self.out / ("export-%s-web" % cid)
            run = self.run_cli(["export", self.look_dirs[cid], "--output", "web", "--to", to], timeout=T_OFFLINE)
            expect(run.status == 0, "layerthing export --output web writes %s" % cid, run.brief())
            files = parse_json(run.out, "layerthing export").get("files") or []
            needed = {"README.md", "bridge/layerthing.js", "look.json", entry["entry"]} | {"spices/" + s for s in entry.get("spices") or []}
            expect(needed <= set(files), "the %s web export holds its page, look.json, the bridge and every spice it lists" % cid,
                   sorted(needed - set(files)))
            expect(all((to / f).is_file() for f in files), "every file the %s export lists is there" % cid)
            expect(not any(f.endswith(".layerthing") for f in files), "a web export leaves board files out", files)
            expect((to / "look.json").read_bytes() == (self.look_dirs[cid] / "look.json").read_bytes(), "the export's look.json is unchanged")
            page = (to / entry["entry"]).read_text(encoding="utf-8")
            depth = entry["entry"].count("/")
            tag = '<script src="%sbridge/layerthing.js"></script>' % ("../" * depth)
            expect(tag in page, "the %s page loads the exported bridge by a relative path" % cid, page[:400])
            first_script = min([i for i in (page.find("<script type="), page.find("<script>")) if i >= 0] or [len(page)])
            expect(page.find(tag) <= first_script, "the bridge tag comes before the page's own scripts")

        to = self.out / "export-poster-web"
        before = sorted(str(p.relative_to(to)) for p in to.rglob("*"))
        for args, code, made in [
            (["export", self.look_dirs[POSTER], "--output", "web", "--to", to], 1, None),
            (["export", self.look_dirs[POSTER], "--output", "wgsl", "--to", self.out / "x-wgsl"], 2, "x-wgsl"),
            (["export", self.look_dirs[POSTER], "--output", "web", "--to", self.out / "x-time", "--time", "1"], 2, "x-time"),
            (["export", self.look_dirs[POSTER], "--output", "web"], 2, None),
            (["export", self.look_dirs[POP], "--output", "metal", "--to", self.out / "x-nometal"], 1, "x-nometal"),
        ]:
            run = self.run_cli(args, timeout=T_OFFLINE)
            expect(run.status == code, "layerthing %s is refused with exit %d" % (" ".join(str(a) for a in args[2:]), code), run.brief())
            if made:
                expect(not (self.out / made).exists(), "a refused export makes no %s folder" % made)
        expect(sorted(str(p.relative_to(to)) for p in to.rglob("*")) == before, "an export never writes into a folder with files")

    # ---- sections: instance A -------------------------------------------------------------------

    def sec_protocol(self):
        reply = self.raw(b"this is not json\n", 1)
        expect(len(reply) == 1 and reply[0].get("id") == 0 and reply[0].get("ok") is False and reply[0].get("error"),
               "a line that isn't JSON gets ok: false with id 0", reply)
        reply = self.raw(b'{"id": 7, "command": "canvas.explode"}\n', 1)
        expect(reply and reply[0].get("id") == 7 and reply[0].get("ok") is False and "Unknown command" in reply[0].get("error", ""),
               "an unknown command is refused under its own id", reply)
        reply = self.raw(b'{"id": 8, "command": "app.status", "params": [1]}\n', 1)
        expect(reply and reply[0].get("id") == 8 and reply[0].get("ok") is False, "params that aren't an object are refused", reply)
        reply = self.raw(b'{"id": 1.5, "command": "app.status"}\n', 1)
        expect(reply and reply[0].get("id") == 0 and reply[0].get("ok") is False, "an id that isn't a whole number is refused", reply)
        reply = self.raw(b'{"id": 9, "command": "app.status"}\n{"id": 10, "command": "app.commands", "params": {}}\n', 2)
        expect([r.get("id") for r in reply] == [9, 10] and all(r.get("ok") is True for r in reply),
               "two requests on one connection are answered in order", reply)
        commands = ((reply[1].get("result") or {}).get("commands")) if len(reply) == 2 else None
        expect(isinstance(commands, list) and [c.get("name") for c in commands] == [c["name"] for c in self.catalog],
               "the app's catalog over the socket lists the CLI's commands", commands and [c.get("name") for c in commands])

        result = self.call("app.commands")
        expect(same(result.get("commands"), self.catalog), "app.commands is the same catalog the release CLI was built with",
               [c.get("name") for c in result.get("commands") or []])
        self.call_fails("board.list")
        self.call_fails("dials.get", {"canvas": SPECKS})

    def sec_open_board(self):
        self.call_fails("board.open", {})
        self.call_fails("board.open", {"path": "examples/examples.layerthing"})
        self.call_fails("board.open", {"path": str(self.work / "nowhere.layerthing")})
        self.call_fails("board.open", {"path": str(self.fixtures / "broken.layerthing")})
        self.call_fails("board.open", {"path": str(self.fixtures / "newer.layerthing")})
        status = self.call("app.status")
        expect(status.get("boards") == [], "refused boards don't stay open", status.get("boards"))

        result = self.call("board.open", {"path": str(self.board_file)}, timeout=T_SLOW_CALL)
        self.check_summary(result, self.board_json)
        again = self.call("board.open", {"path": str(self.board_file)}, timeout=T_SLOW_CALL)
        expect(again.get("board") == "examples", "opening the same file again names the same board", again)
        status = self.call("app.status")
        expect([b.get("board") for b in status.get("boards") or []] == ["examples"], "opening an open board doesn't open it twice",
               [b.get("board") for b in status.get("boards") or []])

        self.wait_ready()
        status = self.call("app.status")
        expect(status.get("errors") == [], "app.status reports no errors once the board has loaded", status.get("errors"))
        board = (status.get("boards") or [{}])[0]
        expect(realpath(board.get("path", "")) == str(self.board_file), "app.status lists the copied board by its path", board.get("path"))
        showing = [c for c in board.get("canvases") or [] if c.get("page", self.showing0) == self.showing0]
        expect(showing and all(c.get("status") == "ready" for c in showing), "app.status shows every canvas on the page ready",
               [(c.get("id"), c.get("status")) for c in showing])
        self.cursor0 = self.call("activity.list").get("cursor")
        expect(isinstance(self.cursor0, str) and self.cursor0, "activity.list hands out a cursor", self.cursor0)

    def check_summary(self, result, board_json):
        expect(result.get("board") == "examples", "board.open names the board after its file", result.get("board"))
        expect(realpath(result.get("path") or "") == str(self.board_file), "board.open reports the copied file's path", result.get("path"))
        expect(result.get("showing") == self.showing0, "the board shows the page its file saved", result.get("showing"))
        expect(result.get("selected") is None, "no canvas is selected on open", result.get("selected"))
        pages = result.get("pages") or []
        counts = collections.Counter(c.get("page", self.first_page) for c in board_json.get("canvases") or [])
        expect([(p.get("id"), p.get("name")) for p in pages] == [(p["id"], p["name"]) for p in self.file_pages],
               "the pages are the file's, in order", pages)
        expect(all(p.get("canvases") == counts[p.get("id")] for p in pages), "each page counts its canvases", pages)
        expect(all(p.get("showing") is (p.get("id") == self.showing0) for p in pages), "exactly the opened page is showing", pages)
        canvases = result.get("canvases") or []
        expect([c.get("id") for c in canvases] == [c["id"] for c in board_json["canvases"]], "the canvases are the file's, in order",
               [c.get("id") for c in canvases])
        for got, want in zip(canvases, board_json["canvases"]):
            cid = want["id"]
            for key in ("look", "output", "size", "position"):
                expect(same(got.get(key), want.get(key)), "%s's %s is the file's" % (cid, key), [got.get(key), want.get(key)])
            expect(got.get("page", self.first_page) == want.get("page", self.first_page), "%s is on the file's page" % cid, got)
            expect(got.get("title") == self.looks[cid]["name"], "%s's title is its look's name" % cid, got.get("title"))
            expect(realpath(got.get("folder", "")) == str(self.look_dirs[cid]), "%s's look folder is in the copy" % cid, got.get("folder"))
            expect(got.get("status") in ("loading", "ready"), "%s's status is loading or ready" % cid, got)

    def sec_dials(self):
        look = self.looks[SPECKS]
        specs = {d["id"]: d for d in look["dials"]}
        ids = [d["id"] for d in look["dials"]]
        defaults = self.expected_values(SPECKS)

        got = self.call("dials.get", {"canvas": SPECKS})
        expect(got.get("canvas") == SPECKS and got.get("board") == "examples", "dials.get names its canvas and board", got)
        expect([d.get("id") for d in got.get("dials") or []] == ids, "dials.get lists the look's dials in order", got.get("dials"))
        expect(all(d.get("type") == specs[d["id"]]["type"] and same(d.get("default"), specs[d["id"]]["default"]) for d in got["dials"]),
               "each dial keeps its type and default", got.get("dials"))
        expect(same(got.get("values"), defaults), "a canvas the file gives no dials starts at the look's defaults", got.get("values"))
        expect(got.get("locked") == [] and got.get("driven") == {}, "nothing is locked or driven on specks", got)

        result = self.call("dials.set", {"canvas": SPECKS, "values": {"cells": 12.4, "ink": "#FEDCBA", "size": 5}})
        expect(same(result.get("values"), {"cells": 12, "ink": "#fedcba", "size": 1}),
               "dials.set snaps to the step, clamps to the range and lowercases colours", result)
        expect("deferred" not in result and "driven" not in result, "nothing is deferred or driven", result)

        self.call_fails("dials.set", {"canvas": SPECKS, "values": {"cells": "many", "paper": "#000000"}}, contains=["cells"])
        self.call_fails("dials.set", {"canvas": SPECKS, "values": {"ink": "fedcba"}})
        self.call_fails("dials.set", {"canvas": SPECKS, "values": {"nope": 1}}, contains=["nope"])
        self.call_fails("dials.set", {"canvas": SPECKS})
        self.call_fails("dials.get", {"canvas": "nope"}, contains=["No canvas nope", "Canvases:"])
        self.call_fails("dials.get", {})
        got = self.call("dials.get", {"canvas": SPECKS})["values"]
        expect(same(got["paper"], defaults["paper"]) and same(got["cells"], 12) and got["ink"] == "#fedcba",
               "a refused dials.set changes nothing, not even its valid values", got)

        result = self.call("dials.lock", {"canvas": SPECKS, "dials": ["ink"], "locked": True})
        expect(result.get("locked") == ["ink"], "dials.lock locks ink", result)
        self.call_fails("dials.lock", {"canvas": SPECKS, "dials": ["nope"], "locked": True})
        self.call_fails("dials.lock", {"canvas": SPECKS, "dials": ["ink"]})

        rolled = self.call("dials.roll", {"canvas": SPECKS})
        expect(rolled.get("skipped") == {"ink": "locked"}, "a roll with no dials skips the locked one and says why", rolled)
        values = rolled.get("values") or {}
        expect(values.get("ink") == "#fedcba", "the locked dial keeps its value", values)
        for dial_id in ids:
            if dial_id != "ink" and specs[dial_id].get("hidden") is not True:
                expect(in_sweet_spot(specs[dial_id], values.get(dial_id)), "rolled %s lands in its sweet spot" % dial_id,
                       [values.get(dial_id), specs[dial_id].get("sweet")])
        got = self.call("dials.get", {"canvas": SPECKS})
        expect(same(got.get("values"), values), "dials.get shows the rolled values", [got.get("values"), values])
        rolled = self.call("dials.roll", {"canvas": SPECKS, "dials": ["ink"]})
        expect(rolled.get("skipped") == {"ink": "locked"} and rolled["values"].get("ink") == "#fedcba",
               "a roll naming a locked dial still leaves it", rolled)

        reset = self.call("dials.reset", {"canvas": SPECKS})
        expect(reset.get("skipped") == {"ink": "locked"}, "a reset with no dials leaves the locked one and says why", reset)
        want = dict(defaults)
        want["ink"] = "#fedcba"
        expect(same(reset.get("values"), want), "everything else is back to its default", reset.get("values"))
        reset = self.call("dials.reset", {"canvas": SPECKS, "dials": ["ink"]})
        expect(same(reset.get("values"), defaults) and "skipped" not in reset, "a reset naming a locked dial resets it", reset)
        result = self.call("dials.lock", {"canvas": SPECKS, "dials": ["ink"], "locked": False})
        expect(result.get("locked") == [], "dials.lock unlocks ink", result)

        final = {"paper": "#123456", "ink": "#fedcba", "cells": 7, "size": 0.2}
        result = self.call("dials.set", {"canvas": SPECKS, "values": final})
        expect(same(result.get("values"), final), "dials.set takes in-range values as given", result)
        result = self.call("dials.lock", {"canvas": SPECKS, "dials": ["seed"], "locked": True})
        expect(result.get("locked") == ["seed"], "dials.lock locks seed", result)
        self.record_file(SPECKS, dials=final, dials_exact=True, locked=["seed"])

    def sec_metal_screenshots(self):
        paper, ink = rgb("#123456"), rgb("#fedcba")
        size = tuple(self.file_canvases[SPECKS]["size"])
        _, image = self.screenshot(SPECKS, "specks-board-size.png", size)
        colour, share = image.dominant()
        expect(all(abs(a - b) <= 1 for a, b in zip(colour, paper)) and share > 0.5,
               "the Metal screenshot's paper is the dial's #123456 (channel order kept)", image.describe())
        expect(image.count_near(ink, 2) > 0, "and its dots reach the ink colour #fedcba", image.describe())

        self.call_fails("canvas.resize", {"canvas": SPECKS, "preset": "huge"})
        self.call_fails("canvas.resize", {"canvas": SPECKS, "size": [0, 10]})
        self.call_fails("canvas.resize", {"canvas": SPECKS})
        self.call_fails("canvas.resize", {"canvas": "nope", "size": [10, 10]})
        result = self.call("canvas.resize", {"canvas": SPECKS, "preset": "og"})
        expect(same(result.get("size"), [1200, 630]), "the og preset is 1200x630", result)
        result = self.call("canvas.resize", {"canvas": SPECKS, "size": [400, 300]})
        expect(same(result.get("size"), [400, 300]), "canvas.resize takes an exact size", result)
        listing = self.call("board.list")
        expect(same(self.board_canvas(listing, SPECKS).get("size"), [400, 300]), "board.list shows the new size")
        _, image = self.screenshot(SPECKS, "specks-400x300.png", (400, 300))
        expect(image.fraction_near(paper, 1) > 0.5, "the resized canvas still draws its paper", image.describe())
        self.record_file(SPECKS, size=[400, 300])

    def sec_graph(self):
        graph = json.loads((self.look_dirs[TIDE] / "graph.json").read_text(encoding="utf-8"))
        tide = self.looks[TIDE]
        visible = [d["id"] for d in tide["dials"] if d.get("hidden") is not True]
        values = self.call("dials.get", {"canvas": TIDE})["values"]
        result = self.call("graph.get", {"canvas": TIDE})
        expect(result.get("source") == "graph.json", "tide's node view comes from its graph.json", result.get("source"))
        nodes = result.get("nodes") or []
        expect([n.get("id") for n in nodes] == [n["id"] for n in graph["nodes"]], "graph.get lists graph.json's nodes in order",
               [n.get("id") for n in nodes])
        for got, want in zip(nodes, graph["nodes"]):
            expect(got.get("title") == want.get("title", want["id"]), "node %s keeps its title" % want["id"], got.get("title"))
            wanted = [d for d in want.get("dials") or [] if d in visible]
            expect([d.get("id") for d in got.get("dials") or []] == wanted, "node %s carries its dials" % want["id"], got.get("dials"))
            for dial in got.get("dials") or []:
                expect(same(dial.get("value"), values.get(dial["id"])), "node dial %s shows the canvas's value" % dial["id"], dial)
        wires = [(w.get("from"), w.get("to"), w.get("label")) for w in result.get("wires") or []]
        expect(wires == [(w["from"], w["to"], w.get("label")) for w in graph.get("wires") or []], "the wires are graph.json's", wires)
        hidden = set(d["id"] for d in tide["dials"] if d.get("hidden"))
        expect(not any(d.get("id") in hidden for n in nodes for d in n.get("dials") or []), "hidden dials stay off the nodes")

        specks = self.looks[SPECKS]
        visible = [d["id"] for d in specks["dials"] if d.get("hidden") is not True]
        groups = set(d.get("group", "Dials") for d in specks["dials"] if d.get("hidden") is not True)
        result = self.call("graph.get", {"canvas": SPECKS})
        expect(result.get("source") == "fallback", "a look with no graph.json gets the fallback view", result.get("source"))
        nodes = result.get("nodes") or []
        expect(len(nodes) == len(groups) and not result.get("wires"), "the fallback is one unwired node per dial group", result)
        expect(sorted(d.get("id") for n in nodes for d in n.get("dials") or []) == sorted(visible), "and holds every visible dial", nodes)
        self.call_fails("graph.get", {"canvas": "nope"})

    def sec_states(self):
        tide = self.looks[TIDE]
        motion, blend = self.tide_motion, self.tide_blend
        initial = motion["initial"]
        raised = transition_to(tide, motion["id"], initial, "tap")
        blend_input = blend["blend"]["input"]
        stops = blend["blend"]["stops"]
        blend_dial = blend["dials"][0]
        low, high = state_values(tide, stops[0][1])[blend_dial], state_values(tide, stops[-1][1])[blend_dial]
        lift_dial = motion["dials"][0]

        states = self.call("states.get", {"canvas": TIDE})
        expect([i.get("id") for i in states.get("inputs") or []] == [i["id"] for i in tide["inputs"]], "states.get lists the inputs", states.get("inputs"))
        expect([i.get("kind") for i in states["inputs"]] == [i["kind"] for i in tide["inputs"]], "with their kinds")
        expect([s.get("id") for s in states.get("states") or []] == [s["id"] for s in tide["states"]], "states.get lists the states")
        expect([l.get("id") for l in states.get("layers") or []] == [l["id"] for l in tide["layers"]], "and each layer, in look.json order",
               states.get("layers"))
        for layer in tide["layers"]:
            got = layer_of(states, layer["id"])
            expect(sorted(got.get("dials") or []) == sorted(layer["dials"]), "layer %s owns its dials" % layer["id"], got)
        expect(isinstance(states.get("moving"), bool) and is_number(states.get("time")), "states.get reports time and moving", states)
        self.wait_layer(TIDE, motion["id"], initial)

        result = self.call("inputs.set", {"canvas": TIDE, "values": {blend_input: 0.25}})
        expect(same((result.get("inputs") or {}).get(blend_input), 0.25), "inputs.set takes the number", result)
        expect((layer_of(result, blend["id"]) or {}).get("state") == stops[0][1], "a quarter of the way the blend sits in its first stop", result)
        got = self.call("dials.get", {"canvas": TIDE})
        expect((got.get("driven") or {}).get(blend_dial) == blend["id"], "%s is driven by the %s layer" % (blend_dial, blend["id"]), got.get("driven"))
        expect(same((got.get("rendered") or {}).get(blend_dial), low + (high - low) * 0.25),
               "the blend renders %s a quarter of the way between its stops" % blend_dial, got.get("rendered"))
        result = self.call("inputs.set", {"canvas": TIDE, "values": {blend_input: 1}})
        expect((layer_of(result, blend["id"]) or {}).get("state") == stops[-1][1], "at 1 the blend sits in its last stop", result)
        got = self.call("dials.get", {"canvas": TIDE})
        expect(same(got["rendered"].get(blend_dial), high), "and renders the last stop's value", got.get("rendered"))

        result = self.call("dials.set", {"canvas": TIDE, "values": {blend_dial: 0.5}})
        expect(same(result.get("values"), {blend_dial: 0.5}) and result.get("driven") == {blend_dial: blend["id"]},
               "setting a driven dial changes its base value and says which layer drives it", result)
        got = self.call("dials.get", {"canvas": TIDE})
        expect(same(got["values"].get(blend_dial), 0.5) and same(got["rendered"].get(blend_dial), high),
               "the base value changed while the state still shows", [got["values"].get(blend_dial), got["rendered"].get(blend_dial)])
        self.record_file(TIDE, dials={blend_dial: 0.5})

        trigger = next(i["id"] for i in tide["inputs"] if i["kind"] == "trigger")
        self.call_fails("inputs.set", {"canvas": TIDE, "values": {trigger: True}}, contains=[trigger])
        self.call_fails("inputs.set", {"canvas": TIDE, "values": {blend_input: "high"}}, contains=[blend_input])
        self.call_fails("inputs.set", {"canvas": TIDE, "values": {"nope": 1}}, contains=["nope"])
        self.call_fails("inputs.set", {"canvas": TIDE, "values": {}})
        self.call_fails("inputs.trigger", {"canvas": TIDE, "input": blend_input}, contains=[blend_input])
        self.call_fails("inputs.trigger", {"canvas": TIDE, "input": "nope"}, contains=["nope"])
        self.call_fails("inputs.trigger", {"canvas": TIDE})
        self.call_fails("inputs.trigger", {"canvas": SPECKS, "input": trigger})
        self.call_fails("states.get", {"canvas": "nope"})
        states = self.call("states.get", {"canvas": TIDE})
        scroll = next(i for i in states["inputs"] if i.get("id") == blend_input)
        expect(same(scroll.get("value"), 1), "refused input changes leave the input as it was", scroll)

        result = self.call("inputs.trigger", {"canvas": TIDE, "input": trigger})
        expect(result.get("fired") is True and layer_of(result, motion["id"]) is not None, "a tap fires a transition", result)
        self.wait_layer(TIDE, motion["id"], raised)
        got = self.call("dials.get", {"canvas": TIDE})
        expect(same(got["rendered"].get(lift_dial), state_values(tide, raised)[lift_dial]),
               "at rest in %s the canvas renders %s's value" % (raised, raised), got.get("rendered"))
        result = self.call("inputs.trigger", {"canvas": TIDE, "input": trigger})
        expect(result.get("fired") is True, "a second tap fires the way back", result)
        self.wait_layer(TIDE, motion["id"], initial)
        got = self.call("dials.get", {"canvas": TIDE})
        expect(same(got["rendered"].get(lift_dial), state_values(tide, initial)[lift_dial]), "and the value comes back", got.get("rendered"))

    def sec_web(self):
        # Neutral greys survive any colour-space conversion WebKit's snapshot may apply; chromatic colours may not.
        self.wait_layer(POP, self.pop_layer["id"], self.pop_open, timeout=30.0)
        result = self.call("dials.set", {"canvas": POP, "values": {"paper": "#000000", "ink": "#ffffff"}})
        expect(same(result.get("values"), {"paper": "#000000", "ink": "#ffffff"}), "pop takes black paper and white ink", result)
        self.record_file(POP, dials={"paper": "#000000", "ink": "#ffffff"})
        image = self.shot_until(POP, "pop", tuple(self.file_canvases[POP]["size"]),
                                lambda im: im.fraction_near((0, 0, 0), 8) > 0.2 and im.fraction_near((255, 255, 255), 8) > 0.05,
                                "pop's WebGL frame to show the new black paper and white dots")
        expect(image.fraction_near((0, 0, 0), 8) > 0.2, "pop's WebGL frame shows its black paper", image.describe())
        expect(image.fraction_near((255, 255, 255), 8) > 0.05, "and its white dots, so WebGL really drew", image.describe())

        def poster_drawn(im):
            colour, share = im.dominant()
            return all(abs(c - 0x20) <= 8 for c in colour[:3]) and share > 0.3 and im.count_near((0xf0, 0xf0, 0xf0), 8) > 0

        values = {"paper": "#202020", "ink": "#f0f0f0"}
        result = self.call("dials.set", {"canvas": POSTER, "values": values})
        expect(same(result.get("values"), values), "poster takes its new paper and ink", result)
        image = self.shot_until(POSTER, "poster", tuple(self.file_canvases[POSTER]["size"]), poster_drawn,
                                "the poster page to draw with its new paper and ink")
        colour, share = image.dominant()
        expect(all(abs(c - 0x20) <= 8 for c in colour[:3]) and share > 0.3, "the poster page's background is its paper dial", image.describe())
        expect(image.count_near((0xf0, 0xf0, 0xf0), 8) > 0, "and its type is drawn in the ink dial", image.describe())

        result = self.call("canvas.resize", {"canvas": POSTER, "size": [540, 675]})
        expect(same(result.get("size"), [540, 675]), "the web canvas takes a new size", result)
        self.record_file(POSTER, dials=values, size=[540, 675])
        shots = []

        def settled():
            _, shot = self.screenshot(POSTER, "poster-540-%d.png" % len(shots), (540, 675))
            shots.append(shot)
            self.poll_note = "%d shots, last two %s" % (len(shots), "equal" if len(shots) > 1 and shots[-1].digest == shots[-2].digest else "differ")
            return shots[-1] if len(shots) > 1 and shots[-1].digest == shots[-2].digest else None

        before = self.poll("the resized poster to draw the same frame twice", settled, 30.0, interval=0.5)
        expect(before.fraction_near((0x20, 0x20, 0x20), 8) > 0.3, "the resized page still shows its paper", before.describe())

        layer, target = self.poster_layer["id"], self.poster_tapped
        trigger = next(i["id"] for i in self.looks[POSTER]["inputs"] if i["kind"] == "trigger")
        result = self.call("inputs.trigger", {"canvas": POSTER, "input": trigger})
        expect(result.get("fired") is True and (layer_of(result, layer) or {}).get("state") == target,
               "a tap on poster moves %s to %s" % (layer, target), result)
        got = self.call("dials.get", {"canvas": POSTER})
        for dial, value in state_values(self.looks[POSTER], target).items():
            expect(same((got.get("rendered") or {}).get(dial), value), "the state renders %s = %s" % (dial, value), got.get("rendered"))
        after = self.shot_until(POSTER, "poster-540-tapped", (540, 675), lambda im: im.digest != before.digest,
                                "the poster page to redraw for the state change (the words swap)")
        expect(after.digest != before.digest, "the page redrew for the state change (the words swapped)", after.describe())
        expect(after.fraction_near((0x20, 0x20, 0x20), 8) > 0.3, "and still shows its paper", after.describe())

    def sec_pages(self):
        listing = self.call("page.list")
        expect(listing.get("showing") == self.showing0, "page.list says which page shows", listing)
        pages = listing.get("pages") or []
        expect([p.get("id") for p in pages] == [p["id"] for p in self.file_pages], "page.list lists the file's pages", pages)

        added = self.call("page.add", {"name": "E2E"})
        self.p3 = added.get("page")
        expect(isinstance(self.p3, str) and self.p3 not in [p["id"] for p in self.file_pages], "page.add makes a new page id", added)
        expect(added.get("name") == "E2E" and added.get("showing") == self.showing0, "a new page doesn't take the view unless asked", added)
        renamed = self.call("page.rename", {"page": self.p3, "name": "E2E renamed"})
        expect(renamed.get("page") == self.p3 and renamed.get("name") == "E2E renamed", "page.rename renames it", renamed)
        listing = self.call("page.list")
        new = [p for p in listing.get("pages") or [] if p.get("id") == self.p3]
        expect(len(new) == 1 and new[0].get("name") == "E2E renamed" and new[0].get("canvases") == 0 and new[0].get("showing") is False,
               "page.list shows the renamed empty page, not showing", listing)
        self.call_fails("page.rename", {"page": "nope", "name": "x"}, contains=["nope"])
        self.call_fails("page.rename", {"page": self.p3})
        self.call_fails("page.show", {"page": "nope"}, contains=["nope"])
        self.call_fails("page.show", {})

        p3_dials = {"cells": 5, "paper": "#aa5500", "size": 0.3}
        spawned = self.call("canvas.spawn", {"look": SPECKS, "page": "E2E renamed", "size": [320, 240], "position": [0, 0],
                                             "dials": p3_dials})
        self.p3_canvas = spawned.get("canvas")
        expect(isinstance(self.p3_canvas, str) and self.p3_canvas not in self.file_canvases, "canvas.spawn returns a new canvas id", spawned)
        self.looks[self.p3_canvas] = self.looks[SPECKS]
        expect(spawned.get("page") == self.p3 and spawned.get("selected") is False,
               "a canvas added to a page that isn't showing lands there unselected", spawned)
        expect(spawned.get("status") == "loading", "and waits to load until its page shows", spawned)
        self.record_file(self.p3_canvas, page=self.p3, look=SPECKS, size=[320, 240], dials=p3_dials, dials_exact=True)
        listing = self.call("board.list")
        expect(listing.get("showing") == self.showing0, "adding to another page doesn't move the view", listing.get("showing"))
        self.call_fails("canvas.screenshot", {"canvas": self.p3_canvas, "path": str(self.out / "hidden-page.png")})
        expect(not (self.out / "hidden-page.png").exists(), "no screenshot is written for a canvas that isn't drawn")

        shown = self.call("page.show", {"page": "E2E renamed"})
        expect(shown.get("showing") == self.p3, "page.show finds a page by name", shown)
        self.wait_ready([self.p3_canvas])
        _, image = self.screenshot(self.p3_canvas, "page-canvas.png", (320, 240))
        expect(image.fraction_near(rgb("#aa5500"), 1) > 0.5, "the canvas drew with the dials it was added with", image.describe())
        self.call_fails("canvas.screenshot", {"canvas": SPECKS, "path": str(self.out / "now-hidden.png")})
        shown = self.call("page.show", {"page": self.showing0})
        expect(shown.get("showing") == self.showing0, "page.show by id goes back", shown)
        self.wait_ready()

    def sec_canvas_crud(self):
        before = self.call("board.list")
        ids_before = [c.get("id") for c in before.get("canvases") or []]
        for params in ({"look": "nope"}, {"look": SPECKS, "output": "web"}, {"look": SPECKS, "output": "flash"},
                       {"look": SPECKS, "dials": {"cells": "lots"}}, {"look": SPECKS, "preset": "huge"},
                       {"look": SPECKS, "page": "nope"}, {"url": "ftp://example.invalid/x"}, {}):
            self.call_fails("canvas.spawn", params)
        after = self.call("board.list")
        expect([c.get("id") for c in after.get("canvases") or []] == ids_before, "refused spawns add nothing")

        showing = [c for c in after["canvases"] if c.get("page", self.showing0) == self.showing0]
        right = max(c["position"][0] + c["size"][0] for c in showing)
        position = [right + 100, 0]
        spawned = self.call("canvas.spawn", {"look": SPECKS, "size": [256, 256], "position": position, "select": True, "wait": True,
                                             "dials": {"paper": "#336699", "size": 0.5}}, timeout=T_SLOW_CALL)
        cid = self.spawned = spawned.get("canvas")
        expect(cid not in ids_before, "canvas.spawn makes a new id", spawned)
        expect(spawned.get("status") == "ready" and spawned.get("selected") is True and spawned.get("page") == self.showing0,
               "with wait, the new canvas comes back ready, selected, on the showing page", spawned)
        listing = self.call("board.list")
        canvas = self.board_canvas(listing, cid)
        expect(canvas.get("look") == SPECKS and canvas.get("output") == "metal" and same(canvas.get("size"), [256, 256])
               and same(canvas.get("position"), position), "board.list shows the new canvas as asked", canvas)
        expect(listing.get("selected") == cid, "and it is the selected canvas", listing.get("selected"))
        _, image = self.screenshot(cid, "spawned.png", (256, 256))
        expect(image.fraction_near(rgb("#336699"), 1) > 0.5, "the new canvas draws with its starting dials", image.describe())

        moved = self.call("canvas.move", {"canvas": cid, "position": [position[0] + 40, 50]})
        expect(same(moved.get("position"), [position[0] + 40, 50]) and moved.get("page") == self.showing0, "canvas.move moves it", moved)
        self.call_fails("canvas.move", {"canvas": cid})
        self.call_fails("canvas.move", {"canvas": cid, "position": [1]})
        self.call_fails("canvas.move", {"canvas": cid, "page": "nope"})
        self.call_fails("canvas.move", {"canvas": "nope", "position": [0, 0]})
        moved = self.call("canvas.move", {"canvas": cid, "page": self.p3})
        expect(moved.get("page") == self.p3 and same(moved.get("position"), [position[0] + 40, 50]),
               "canvas.move to a page keeps its place on the new page", moved)

        moved = self.call("canvas.move", {"canvas": SCREEN, "position": [10, 1460]})
        expect(same(moved.get("position"), [10, 1460]), "screen moves", moved)
        self.record_file(SCREEN, position=[10, 1460])

        closed = self.call("canvas.close", {"canvas": cid})
        expect(closed.get("closed") == cid, "canvas.close closes it", closed)
        listing = self.call("board.list")
        expect(cid not in [c.get("id") for c in listing.get("canvases") or []], "it is gone from the board")
        self.closed_canvas = cid
        self.call_fails("canvas.close", {"canvas": cid}, contains=["No canvas %s" % cid, "Canvases:"])

    def sec_select_logs_reload(self):
        selected = self.call("canvas.select", {"canvas": TIDE})
        expect(selected.get("selected") == TIDE, "canvas.select selects tide", selected)
        listing = self.call("board.list")
        expect(listing.get("selected") == TIDE and self.board_canvas(listing, TIDE).get("selected") is True,
               "board.list shows tide selected", listing.get("selected"))
        expect(sum(1 for c in listing["canvases"] if c.get("selected")) == 1, "exactly one canvas is selected")
        self.call_fails("canvas.select", {"canvas": "nope"})

        logs = self.call("canvas.logs", {"canvas": POSTER})
        expect(logs.get("canvas") == POSTER and isinstance(logs.get("lines"), list), "canvas.logs answers with lines", logs)
        expect(all(isinstance(l.get(k), str) for l in logs["lines"] for k in ("time", "level", "text")), "each line has time, level and text")
        one = self.call("canvas.logs", {"canvas": POSTER, "limit": 1})
        expect(len(one.get("lines") or []) <= 1, "limit caps the lines", one)
        self.call_fails("canvas.logs", {"canvas": POSTER, "limit": 0})
        self.call_fails("canvas.logs", {"canvas": POSTER, "limit": 1.5})

        reloaded = self.call("canvas.reload", {"canvas": SPECKS, "wait": True}, timeout=T_SLOW_CALL)
        expect(reloaded.get("status") == "ready" and reloaded.get("canvas") == SPECKS, "canvas.reload with wait answers ready", reloaded)
        self.call_fails("canvas.reload", {"canvas": "nope"})

    def sec_live_reload(self):
        cursor = self.call("activity.list").get("cursor")
        marker = "lt-e2e-" + uuid.uuid4().hex[:8]

        # A web page's code edited on disk: the page reloads and its log lines reach canvas.logs and app.status.
        entry = next(o for o in self.looks[POSTER]["outputs"] if o["kind"] == "web")["entry"]
        script = self.look_dirs[POSTER] / Path(entry).parent / "main.js"
        expect(script.is_file(), "poster has a main.js next to its page", str(script))
        original = script.read_bytes()
        script.write_bytes(original + ('\nlt.log("%s warn", "warn");\nlt.log("%s error", "error");\n' % (marker, marker)).encode())

        def logged():
            lines = self.call("canvas.logs", {"canvas": POSTER}).get("lines") or []
            seen = {l.get("text"): l.get("level") for l in lines if marker in (l.get("text") or "")}
            self.poll_note = str(seen)
            return seen if len(seen) == 2 else None

        seen = self.poll("poster to reload and log its new lines", logged, 45.0)
        expect(seen.get(marker + " warn") == "warn" and seen.get(marker + " error") == "error", "each line keeps its level", seen)
        errors = self.call("canvas.logs", {"canvas": POSTER, "level": "error"}).get("lines") or []
        expect(errors and all(l.get("level") == "error" for l in errors) and any(marker in l.get("text", "") for l in errors),
               "canvas.logs with level error returns only error lines", errors)

        def reported():
            found = [e for e in self.call("app.status").get("errors") or [] if marker in e and POSTER in e]
            self.poll_note = str(found)
            return found or None

        self.poll("app.status to report poster's error line", reported, 20.0)
        script.write_bytes(original)

        def cleared():
            found = [e for e in self.call("app.status").get("errors") or [] if marker in e]
            self.poll_note = str(found)
            return not found

        self.poll("the error to clear once the fixed page reloads", cleared, 45.0)
        self.wait_ready([POSTER])

        # graph.json edited on disk: the node view reads it again.
        graph_path = self.look_dirs[TIDE] / "graph.json"
        graph = json.loads(graph_path.read_text(encoding="utf-8"))
        node = next(n for n in reversed(graph["nodes"]) if n.get("dials"))
        title = "%s (%s)" % (node.get("title", node["id"]), marker)
        node["title"] = title
        graph_path.write_text(json.dumps(graph, indent=2) + "\n", encoding="utf-8")

        def retitled():
            nodes = self.call("graph.get", {"canvas": TIDE}).get("nodes") or []
            found = next((n.get("title") for n in nodes if n.get("id") == node["id"]), None)
            self.poll_note = repr(found)
            return found == title

        self.poll("graph.get to show the edited title", retitled, 30.0)

        # Metal source edited on disk: a compile error fails the canvas, which keeps its last good frame; fixing it recovers.
        metal = self.look_dirs[SPECKS] / next(o for o in self.looks[SPECKS]["outputs"] if o["kind"] == "metal")["entry"]
        source = metal.read_bytes()
        metal.write_bytes(source + ("\n#error %s deliberate compile error\n" % marker).encode())

        def failed():
            canvas = self.board_canvas(self.call("board.list"), SPECKS)
            self.poll_note = "%s %s" % (canvas.get("status"), canvas.get("error"))
            return canvas if canvas.get("status") == "failed" else None

        canvas = self.poll("specks to fail on the broken shader", failed, 45.0)
        expect(marker in (canvas.get("error") or ""), "the failure carries the compiler's message", canvas.get("error"))
        status = self.call("app.status")
        expect(any(SPECKS in e and marker in e for e in status.get("errors") or []), "app.status reports the compile error", status.get("errors"))
        paper = self.call("dials.get", {"canvas": SPECKS})["values"]["paper"]
        _, image = self.screenshot(SPECKS, "specks-failed.png", tuple(canvas["size"]), warning=True)
        expect(image.fraction_near(rgb(paper), 1) > 0.5, "the failed canvas still shows its last good frame, paper %s" % paper,
               image.describe())
        metal.write_bytes(source)

        def recovered():
            canvas = self.board_canvas(self.call("board.list"), SPECKS)
            errors = [e for e in self.call("app.status").get("errors") or [] if marker in e]
            self.poll_note = "%s; errors %s" % (canvas.get("status"), errors)
            return canvas.get("status") == "ready" and not errors

        self.poll("specks to recover once the shader is fixed", recovered, 45.0)

        entries = self.call("activity.list", {"since": cursor}).get("entries") or []
        changed = set(e.get("canvas") for e in entries if e.get("kind") == "fileChange")
        expect({POSTER, TIDE, SPECKS} <= changed, "activity lists a file change for poster, tide and specks", sorted(changed))
        failures = [i for i, e in enumerate(entries) if e.get("kind") == "failed" and e.get("canvas") == SPECKS]
        recoveries = [i for i, e in enumerate(entries) if e.get("kind") == "recovered" and e.get("canvas") == SPECKS]
        expect(failures and recoveries and failures[0] < recoveries[-1], "activity lists specks failing, then recovering",
               [(e.get("kind"), e.get("canvas")) for e in entries])
        expect(all("who" not in e for e in entries if e.get("kind") in ("fileChange", "failed", "recovered")),
               "file changes and load results name nobody")
        self.live_reload_ok = True

    def sec_screenshot_refusals(self):
        jpg = self.out / "refused.jpg"
        self.call_fails("canvas.screenshot", {"canvas": SPECKS, "path": str(jpg)})
        expect(not jpg.exists(), "a path that doesn't end in .png is refused and nothing is written")
        keep = self.out / "not-really.png"
        keep.write_text("keep me\n", encoding="utf-8")
        self.call_fails("canvas.screenshot", {"canvas": SPECKS, "path": str(keep)})
        expect(keep.read_text(encoding="utf-8") == "keep me\n", "a screenshot never replaces a file that isn't a PNG")
        folder = self.out / "a-folder.png"
        folder.mkdir()
        self.call_fails("canvas.screenshot", {"canvas": SPECKS, "path": str(folder)})
        expect(folder.is_dir() and not any(folder.iterdir()), "or a folder")
        hidden = self.out / "other-page.png"
        self.call_fails("canvas.screenshot", {"canvas": self.hidden_canvas, "path": str(hidden)})
        expect(not hidden.exists(), "a canvas on a page that isn't showing can't be shot")
        self.call_fails("canvas.screenshot", {"canvas": "nope", "path": str(self.out / "nope.png")}, contains=["No canvas nope"])

    def sec_activity(self):
        if not self.cursor0:
            raise Skip("no cursor from opening the board")
        result = self.call("activity.list", {"since": self.cursor0})
        everything = self.call("activity.list")
        entries = result.get("entries") or []
        expect(isinstance(result.get("cursor"), str) and result["cursor"], "activity.list returns a cursor", result.get("cursor"))
        expect(len(entries) <= len(everything.get("entries") or []), "since narrows the list")
        for e in entries:
            expect(all(isinstance(e.get(k), str) and e[k] for k in ("id", "time", "canvas", "kind", "summary")),
                   "every entry has id, time, canvas, kind and summary", e)
        kinds = collections.defaultdict(set)
        for e in entries:
            kinds[e["kind"]].add(e["canvas"])
        edits = ("dials", "roll", "reset", "resize", "spawn", "move", "close")
        for kind in edits:
            expect(kind in kinds, "activity lists a %s by Claude" % kind, sorted(kinds))
        expect(all(e.get("who") == "claude" for e in entries if e["kind"] in edits), "every edit made over the socket is Claude's",
               [(e["kind"], e.get("who")) for e in entries if e["kind"] in edits])
        expect({SPECKS, TIDE, POSTER, POP} <= kinds["dials"], "dial changes are listed per canvas", sorted(kinds["dials"]))
        expect(SPECKS in kinds["roll"] and SPECKS in kinds["reset"], "the roll and reset of specks are listed")
        expect({SPECKS, POSTER} <= kinds["resize"], "the resizes are listed", sorted(kinds["resize"]))
        if self.closed_canvas:
            order = [(e["kind"], e["canvas"]) for e in entries]
            expect(("spawn", self.closed_canvas) in order and ("close", self.closed_canvas) in order
                   and order.index(("spawn", self.closed_canvas)) < order.index(("close", self.closed_canvas)),
                   "the added canvas's spawn comes before its close, oldest first", order)
        if self.live_reload_ok:
            expect({"fileChange", "failed", "recovered"} <= set(kinds), "file changes, the failure and the recovery are listed", sorted(kinds))
        later = self.call("activity.list", {"since": result["cursor"]}).get("entries") or []
        expect(not (set(e.get("id") for e in later) & set(e["id"] for e in entries)), "passing the cursor back returns only newer entries")
        self.call_fails("activity.list", {"since": "yesterday"})

    def sec_save(self):
        tracked = [SPECKS, TIDE, POSTER, POP] + ([self.p3_canvas] if self.p3_canvas else [])
        self.pre_list = self.call("board.list")
        self.pre_pages = self.call("page.list")
        self.pre_dials = {cid: self.call("dials.get", {"canvas": cid}) for cid in tracked}

        saved = self.call("board.save", timeout=T_SLOW_CALL)
        expect(realpath(saved.get("path", "")) == str(self.board_file) and saved.get("board") == "examples",
               "board.save writes the copied board file", saved)
        first = self.board_file.read_bytes()
        data = json.loads(first.decode("utf-8"))
        expect(list(data)[:2] == ["format", "version"] and data.get("format") == "layerthing.board",
               "the file starts with format and version", list(data)[:3])
        expect(first.endswith(b"\n"), "the file ends with a newline")
        pages = {p.get("id"): p.get("name") for p in data.get("pages") or []}
        for page in self.file_pages:
            expect(pages.get(page["id"]) == page["name"], "page %s is still in the file" % page["id"], pages)
        if self.p3:
            expect(pages.get(self.p3) == "E2E renamed", "the added page is saved with its new name", pages)
        expect(data.get("page") == self.pre_list.get("showing"), "the file keeps the showing page", data.get("page"))
        canvases = {c.get("id"): c for c in data.get("canvases") or []}
        expect(list(canvases) == [c.get("id") for c in self.pre_list.get("canvases") or []], "the file holds the board's canvases, in order",
               list(canvases))
        if self.closed_canvas:
            expect(self.closed_canvas not in canvases, "a closed canvas isn't saved")
        for listed in self.pre_list["canvases"]:
            saved_canvas = canvases[listed["id"]]
            for key in ("size", "position", "look", "output"):
                expect(same(saved_canvas.get(key), listed.get(key)), "%s's %s is saved as the app has it" % (listed["id"], key),
                       [saved_canvas.get(key), listed.get(key)])
            expect(saved_canvas.get("page") == listed.get("page"), "%s's page is saved" % listed["id"], saved_canvas)
            if saved_canvas.get("look"):
                expect(not saved_canvas["look"].startswith("/"), "%s's look path stays relative to the board" % listed["id"], saved_canvas["look"])
        for cid, want in self.expect_file.items():
            got = canvases.get(cid)
            expect(got is not None, "%s is saved" % cid)
            for key in ("size", "position", "page", "look"):
                if key in want:
                    expect(same(got.get(key), want[key]), "%s's %s is saved" % (cid, key), [got.get(key), want[key]])
            if "dials" in want:
                dials = got.get("dials") or {}
                if want.get("dials_exact"):
                    expect(same(dials, want["dials"]), "%s's saved dials are exactly the ones off their defaults" % cid, dials)
                else:
                    expect(all(same(dials.get(k), v) for k, v in want["dials"].items()), "%s's changed dials are saved" % cid, dials)
            if "locked" in want:
                expect(sorted(got.get("locked") or []) == sorted(want["locked"]), "%s's locks are saved" % cid, got.get("locked"))
        for cid, got in self.pre_dials.items():
            specs = {d["id"]: d for d in self.looks[cid]["dials"]}
            off_default = {k: v for k, v in (got.get("values") or {}).items()
                           if k in specs and not same(v, specs[k]["default"].lower() if specs[k]["type"] == "color" else specs[k]["default"])}
            expect(same(canvases[cid].get("dials") or {}, off_default), "%s's file dials are its values that differ from the defaults" % cid,
                   [canvases[cid].get("dials"), off_default])

        again = self.call("board.save", timeout=T_SLOW_CALL)
        expect(realpath(again.get("path", "")) == str(self.board_file), "a second save writes the same file")
        expect(self.board_file.read_bytes() == first, "saving an unchanged board twice writes the same bytes")
        self.saved = True

    def sec_several_boards(self):
        if not self.saved:
            raise Skip("the board wasn't saved")
        second = self.examples / "second.layerthing"
        shutil.copyfile(str(self.board_file), str(second))
        opened = self.call("board.open", {"path": str(second)}, timeout=T_SLOW_CALL)
        expect(opened.get("board") == "second" and realpath(opened.get("path", "")) == str(second), "a second board opens beside the first", opened)
        status = self.call("app.status")
        expect(sorted(b.get("board") for b in status.get("boards") or []) == ["examples", "second"], "app.status lists both boards",
               [b.get("board") for b in status.get("boards") or []])
        self.call_fails("board.list", None, contains=["examples", "second"])
        self.call_fails("dials.get", {"canvas": SPECKS})
        for name in ("second", "second.layerthing", str(second)):
            listing = self.call("board.list", {"board": name})
            expect(listing.get("board") == "second", "board %r names the second board" % name, listing.get("board"))
        for name in ("examples", "examples.layerthing", str(self.board_file)):
            listing = self.call("board.list", {"board": name})
            expect(listing.get("board") == "examples", "board %r names the first board" % name, listing.get("board"))
        self.call_fails("board.list", {"board": "nope"}, contains=["nope"])
        got = self.call("dials.get", {"canvas": SPECKS, "board": "second"})
        want = self.pre_dials[SPECKS]
        expect(same(got.get("values"), want.get("values")) and got.get("locked") == want.get("locked"),
               "the copy of the saved file opens with the saved dials and locks", [got.get("values"), got.get("locked")])

    def sec_stop_a(self):
        proc = self.app
        self.stop_process(proc)
        expect(proc.poll() is not None, "instance A has exited")
        self.app = None
        run = self.run_cli(["call", "app.status"])
        expect(run.status == 3 and "LAYERTHING_SOCKET is set, so LayerThing wasn't started." in run.err,
               "with the instance gone the CLI exits 3 and starts nothing", run.brief())

    # ---- sections: instance B -------------------------------------------------------------------

    def sec_reopen(self):
        if not self.saved:
            raise Skip("the board wasn't saved")
        opened = self.call("board.open", {"path": str(self.board_file)}, timeout=T_SLOW_CALL)
        expect(opened.get("board") == "examples", "the saved board opens in a new instance", opened)
        self.wait_ready()
        listing = self.call("board.list")
        expect(listing.get("showing") == self.pre_list.get("showing"), "it shows the page it was saved on", listing.get("showing"))
        keys = ("id", "page", "size", "position", "look", "output", "title")
        now = [{k: c.get(k) for k in keys} for c in listing.get("canvases") or []]
        then = [{k: c.get(k) for k in keys} for c in self.pre_list.get("canvases") or []]
        expect(same(now, then), "every canvas comes back with its page, size, place, look, output and title", [now, then])
        pages = self.call("page.list").get("pages") or []
        expect(same(pages, self.pre_pages.get("pages")), "the pages come back with their names and counts", [pages, self.pre_pages.get("pages")])
        for cid, want in self.pre_dials.items():
            got = self.call("dials.get", {"canvas": cid})
            expect(same(got.get("values"), want.get("values")), "%s's dial values come back" % cid, [got.get("values"), want.get("values")])
            expect(got.get("locked") == want.get("locked"), "%s's locks come back" % cid, [got.get("locked"), want.get("locked")])
        size = tuple(self.board_canvas(listing, SPECKS)["size"])
        paper = self.pre_dials[SPECKS]["values"]["paper"]
        _, image = self.screenshot(SPECKS, "specks-reopened.png", size)
        expect(image.fraction_near(rgb(paper), 1) > 0.5, "the reopened canvas draws with its saved paper %s" % paper, image.describe())
        status = self.call("app.status")
        expect(status.get("errors") == [], "the reopened board loads with no errors", status.get("errors"))

    def sec_mcp(self):
        if self.catalog is None:
            raise Skip("no catalog from the CLI")
        if not self.saved:
            raise Skip("the board wasn't saved and reopened")
        shot = self.out / "mcp-specks.png"
        spec_by_tool = {s["name"].replace(".", "_"): s for s in self.catalog}
        messages = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize",
             "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "lt-e2e", "version": "1"}}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "app_status", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "dials_get", "arguments": {"canvas": SPECKS}}},
            {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
             "params": {"name": "dials_set", "arguments": {"canvas": SPECKS, "values": {"cells": 8}}}},
            {"jsonrpc": "2.0", "id": 6, "method": "tools/call",
             "params": {"name": "canvas_screenshot", "arguments": {"canvas": SPECKS, "path": str(shot)}}},
            {"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "canvas_close", "arguments": {"canvas": "nope"}}},
            {"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "no_such_tool", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "app_status", "arguments": [1]}},
            {"jsonrpc": "2.0", "id": 10, "method": "no/such/method"},
            "this line is not JSON",
            {"jsonrpc": "2.0", "id": 11, "method": "ping"},
            {"jsonrpc": "2.0", "id": 99, "result": {}},
            {"jsonrpc": "2.0", "id": 12, "method": "tools/call",
             "params": {"name": "look_check", "arguments": {"path": str(self.look_dirs[TIDE])}}},
        ]
        run, replies = self.mcp(messages)
        expect([r.get("id") for r in replies] == [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, None, 11, 12],
               "MCP answers every request once, in order, and nothing for notifications or responses", [r.get("id") for r in replies])
        by_id = {r.get("id"): r for r in replies}

        init = by_id[1].get("result") or {}
        expect(init.get("protocolVersion") == "2025-06-18" and (init.get("serverInfo") or {}).get("name") == "layerthing"
               and "tools" in (init.get("capabilities") or {}), "initialize agrees the protocol and names the server", init)

        tools = (by_id[2].get("result") or {}).get("tools") or []
        expect(sorted(t.get("name") for t in tools) == sorted(spec_by_tool), "tools/list has one tool per command, dots as underscores",
               [t.get("name") for t in tools])
        for tool in tools:
            spec = spec_by_tool.get(tool.get("name"), {})
            notes = tool.get("annotations") or {}
            expect(same(tool.get("inputSchema"), spec.get("params")), "%s's input schema is the command's params" % tool.get("name"))
            expect(notes.get("readOnlyHint") is bool(spec.get("readOnly")) and notes.get("openWorldHint") is False,
                   "%s's hints follow the catalog" % tool.get("name"), notes)
            if not spec.get("readOnly"):
                expect(notes.get("destructiveHint") is bool(spec.get("destructive")), "%s says whether it destroys" % tool.get("name"), notes)

        def text_result(reply, what):
            result = reply.get("result") or {}
            expect(not result.get("isError"), "%s succeeds over MCP" % what, result)
            content = result.get("content") or []
            expect(content and content[0].get("type") == "text", "%s answers with text first" % what, content)
            return parse_json(content[0]["text"], what + " over MCP"), content

        status, _ = text_result(by_id[3], "app_status")
        expect([b.get("board") for b in status.get("boards") or []] == ["examples"], "app_status sees the reopened board", status)
        got, _ = text_result(by_id[4], "dials_get")
        expect(same((got.get("values") or {}).get("cells"), self.pre_dials[SPECKS]["values"]["cells"]), "dials_get reads the saved cells", got)
        got, _ = text_result(by_id[5], "dials_set")
        expect(same(got.get("values"), {"cells": 8}), "dials_set sets cells", got)
        got, content = text_result(by_id[6], "canvas_screenshot")
        expect([c.get("type") for c in content] == ["text", "image"], "canvas_screenshot answers with text and the picture", [c.get("type") for c in content])
        expect(realpath(got.get("path", "")) == str(shot) and shot.is_file(), "the screenshot is written where MCP asked", got)
        picture = base64.b64decode(content[1].get("data") or "")
        expect(content[1].get("mimeType") == "image/png" and picture == shot.read_bytes(),
               "the attached picture is the lossless file, byte for byte", content[1].get("mimeType"))
        size = tuple(self.board_canvas(self.pre_list, SPECKS)["size"])
        expect(png_header_size(picture) == size and read_png(shot).size == size, "the MCP screenshot is the canvas's size", png_header_size(picture))

        result = by_id[7].get("result") or {}
        text = " ".join(c.get("text", "") for c in result.get("content") or [])
        expect(result.get("isError") is True and "No canvas nope" in text, "a failing command is a tool error carrying the app's message", result)
        expect((by_id[8].get("error") or {}).get("code") == -32602, "an unknown tool is an invalid-params error", by_id[8])
        expect((by_id[9].get("error") or {}).get("code") == -32602, "arguments that aren't an object are refused", by_id[9])
        expect((by_id[10].get("error") or {}).get("code") == -32601, "an unknown method is method-not-found", by_id[10])
        expect((by_id[None].get("error") or {}).get("code") == -32700, "a line that isn't JSON is a parse error with id null", by_id[None])
        expect(by_id[11].get("result") == {}, "ping answers an empty result", by_id[11])
        checked, _ = text_result(by_id[12], "look_check")
        expect(checked.get("ok") is True, "look_check passes tide over MCP", checked)

        got = self.call("dials.get", {"canvas": SPECKS})
        expect(same(got["values"].get("cells"), 8), "the app really took the MCP dials_set", got["values"].get("cells"))

    def sec_zoomed_web(self):
        """A web canvas on a board saved at 60% screenshots its whole page at full size: no shrunk page in a
        corner with the board's margins round it. The page is two grey bands, 25% and 75% of its width, so a
        shrunk, cropped, stretched or wrongly sized page changes their shares; it also turns its wide band
        mid-grey if its own window isn't the canvas size. Last in instance B: a third board would change
        what earlier sections expect of app.status and of commands that name no board."""
        if self.app is None:
            raise Skip("instance B isn't running")
        root = self.fixtures / "zoomed"
        web = root / "bands" / "outputs" / "web"
        web.mkdir(parents=True)
        (root / "bands" / "look.json").write_text(json.dumps({
            "format": "layerthing.look", "version": 1, "name": "Bands",
            "outputs": [{"kind": "web", "entry": "outputs/web/index.html"}],
            "dials": [{"id": "unused", "label": "Unused", "type": "bool", "default": False}],
        }, indent=2), encoding="utf-8")
        (web / "index.html").write_text("""<!doctype html>
<html><head><meta charset="utf-8"><style>
  html, body { margin: 0; height: 100%; overflow: hidden; background: #ffffff; }
  #narrow { position: fixed; left: 0; top: 0; width: 25vw; height: 100vh; background: #202020; }
  #wide { position: fixed; left: 25vw; top: 0; width: 75vw; height: 100vh; background: #c0c0c0; }
  body.off #wide { background: #808080; }
</style></head><body><div id="narrow"></div><div id="wide"></div><script>
  const lt = window.layerthing;
  const check = () => {
    const c = lt && lt.canvas;
    const fits = !!c && Math.round(innerWidth) === Math.round(c.width) && Math.round(innerHeight) === Math.round(c.height);
    document.body.className = fits ? "" : "off";
    requestAnimationFrame(() => lt && lt.frame());
  };
  if (lt) lt.on("size", check);
  addEventListener("resize", check);
  check();
  requestAnimationFrame(() => { check(); if (lt) lt.ready(); });
</script></body></html>
""", encoding="utf-8")
        board_file = root / "zoomed.layerthing"
        board_file.write_text(json.dumps({
            "format": "layerthing.board", "version": 1,
            "canvases": [{"id": "bands", "look": "bands", "output": "web", "size": [900, 600], "position": [0, 0]}],
            "viewport": {"center": [450, 300], "zoom": 0.6},
        }, indent=2), encoding="utf-8")

        opened = self.call("board.open", {"path": str(board_file)}, timeout=T_SLOW_CALL)
        board = opened.get("board")
        expect(board == "zoomed", "the zoomed board opens beside the reopened one", opened)
        self.wait_ready(["bands"], board=board)

        def whole(size, stem):
            shots = []

            def attempt():
                _, image = self.screenshot("bands", "%s-%d.png" % (stem, len(shots)), size, board=board)
                shots.append(image)
                dark, light = image.fraction_near((0x20, 0x20, 0x20), 8), image.fraction_near((0xc0, 0xc0, 0xc0), 8)
                self.poll_note = "dark %.3f, light %.3f; %s" % (dark, light, image.describe())
                return image if abs(dark - 0.25) < 0.03 and abs(light - 0.75) < 0.03 else None

            image = self.poll("the %dx%d page to fill its whole screenshot at 60%% zoom" % tuple(size), attempt, 30.0, interval=0.5)
            expect(image.fraction_near((0x20, 0x20, 0x20), 8) + image.fraction_near((0xc0, 0xc0, 0xc0), 8) > 0.97,
                   "nothing but the page shows in the %dx%d screenshot: no margins, no mid-grey" % tuple(size), image.describe())

        whole((900, 600), "zoomed-wide")
        result = self.call("canvas.resize", {"canvas": "bands", "board": board, "size": [480, 720]})
        expect(same(result.get("size"), [480, 720]), "the zoomed web canvas takes a portrait size", result)
        whole((480, 720), "zoomed-tall")

    def sec_currents(self):
        """The Currents demo (demos/currents, a port of Dotwork's currents-wgsl module), copied into the
        workspace. Offline, `layerthing render` draws the same pixels for the same clock and moves with it.
        In the app its board opens with one Metal canvas per module.json preset, at the preset's values; the
        Metal output is the default and draws continuously (a headless snapshot draws the clock as it stands,
        so a later shot differs with no dial change); the web output, asked for explicitly, animates too; and
        a tap moves the water layer on both. Last, two disposable one-canvas boards, web then Metal, each
        draw the look at 512x512, defaults and speed 0 (the shader's only clock is ambient_secs * speed, so
        the live clocks don't matter); each is captured once it shows real art while it is in front, and the
        two captures must agree sample for sample (docs/CONTRACT.md, "The Currents port"). Runs after the zoomed board and names its board on every call, so the boards before it are
        unaffected."""
        if self.app is None:
            raise Skip("instance B isn't running")
        source = self.build.root / "demos" / "currents"
        if not (source / "look.json").is_file():
            raise Skip("this tree has no demos/currents")
        folder = self.fixtures / "currents"
        shutil.copytree(str(source), str(folder), ignore=shutil.ignore_patterns(".DS_Store"))
        look = json.loads((folder / "look.json").read_text(encoding="utf-8"))
        board_json = json.loads((folder / "currents.layerthing").read_text(encoding="utf-8"))

        def lower(values):
            return {k: (v.lower() if isinstance(v, str) and v.startswith("#") else v) for k, v in values.items()}

        defaults = lower({d["id"]: d["default"] for d in look["dials"]})
        manifest = self.build.root.parent.parent / "packages/render-host/assets/modules/currents-wgsl/module.json"
        presets = json.loads(manifest.read_text(encoding="utf-8")).get("presets") if manifest.is_file() else None
        water = next(l for l in look["layers"] if l.get("initial"))
        tapped = transition_to(look, water["id"], water["initial"], "tap")
        expect(tapped, "a tap moves Currents' %s layer out of %s" % (water["id"], water["initial"]), look.get("transitions"))
        expect(look["outputs"][0].get("kind") == "metal" and look["outputs"][0].get("continuous") is True,
               "Currents' first (default) output is Metal and continuous", look["outputs"])

        # Offline: deterministic for a clock, moving with it.
        renders = {}
        for name, at in (("a", "3"), ("b", "3"), ("c", "5")):
            out = self.out / ("render-currents-%s.png" % name)
            run = self.run_cli(["render", folder, "--out", out, "--size", "96x96", "--time", at], timeout=T_OFFLINE)
            expect(run.status == 0, "layerthing render draws Currents at --time %s" % at, run.brief())
            renders[name] = read_png(out)
        expect(renders["a"].distinct > 16, "the Currents render is a real picture", renders["a"].describe())
        expect(renders["a"].digest == renders["b"].digest, "two renders at the same clock have the same pixels")
        expect(renders["a"].digest != renders["c"].digest, "a later clock moves the water")

        opened = self.call("board.open", {"path": str(folder / "currents.layerthing")}, timeout=T_SLOW_CALL)
        board = opened.get("board")
        expect(board == "currents", "the Currents board opens beside the others", opened)
        ids = [c["id"] for c in board_json["canvases"]]
        self.wait_ready(ids, board=board)
        listing = self.call("board.list", {"board": board})
        for c in board_json["canvases"]:
            got = self.board_canvas(listing, c["id"])
            expect(got.get("output") == "metal", "Currents canvas %s draws Metal" % c["id"], got)

        # Presets: each canvas is a module.json preset, and the app holds exactly its values.
        for c in board_json["canvases"]:
            want = dict(defaults)
            want.update(lower(c.get("dials") or {}))
            if presets is not None:
                preset = next((p for p in presets.values() if p.get("label") == c.get("name")), None)
                expect(preset is not None, "Currents canvas %s is module.json's preset %r" % (c["id"], c.get("name")),
                       sorted(p.get("label") for p in presets.values()))
                from_preset = dict(defaults)
                from_preset.update(lower(preset.get("values") or {}))
                expect(same(want, from_preset), "canvas %s's values are its preset's" % c["id"], [want, from_preset])
            got = self.call("dials.get", {"canvas": c["id"], "board": board})
            expect(same(got.get("values"), want), "the app holds preset %s's values" % c["id"], got.get("values"))

        def later_shot(canvas, base, stem, size):
            shots = []

            def attempt():
                _, image = self.screenshot(canvas, "%s-%d.png" % (stem, len(shots)), size, board=board)
                shots.append(image)
                self.poll_note = image.describe()
                return image if image.digest != base.digest else None

            return self.poll("%s to draw a later moment with no dial change" % canvas, attempt, 20.0, interval=0.5)

        def rest_in(canvas, state, on=None):
            def at_rest():
                found = layer_of(self.call("states.get", {"canvas": canvas, "board": on or board}), water["id"]) or {}
                self.poll_note = "%s is %r at %r" % (water["id"], found.get("state"), found.get("progress"))
                progress = found.get("progress")
                return found.get("state") == state and is_number(progress) and progress >= 0.999

            self.poll("%s's %s layer to rest in %s" % (canvas, water["id"], state), at_rest, 20.0)

        def tap_and_settle(canvas):
            rest_in(canvas, water["initial"])
            result = self.call("inputs.trigger", {"canvas": canvas, "input": "tap", "board": board})
            expect(result.get("fired") is True, "a tap on %s fires" % canvas, result)
            rest_in(canvas, tapped)
            got = self.call("dials.get", {"canvas": canvas, "board": board})
            for dial, value in state_values(look, tapped).items():
                expect(same((got.get("rendered") or {}).get(dial), value),
                       "at rest in %s, %s renders %s = %s" % (tapped, canvas, dial, value), got.get("rendered"))

        # Metal, the default output, continuous: a later snapshot differs with no dial change.
        result = self.call("canvas.resize", {"canvas": "classic", "board": board, "size": [360, 360]})
        expect(same(result.get("size"), [360, 360]), "the classic canvas takes 360x360", result)
        _, first = self.screenshot("classic", "currents-metal-0.png", (360, 360), board=board)
        later_shot("classic", first, "currents-metal-later", (360, 360))
        tap_and_settle("classic")

        # A canvas added with no output or size takes the look's first output and first size.
        spawned = self.call("canvas.spawn", {"look": ".", "position": [0, 2400], "board": board})
        plain = spawned.get("canvas")
        got = self.board_canvas(self.call("board.list", {"board": board}), plain)
        expect(got.get("output") == "metal" and same(got.get("size"), [1080, 1080]),
               "a Currents canvas added with no output draws Metal at 1:1", got)
        self.call("canvas.close", {"canvas": plain, "board": board})

        # Web, asked for explicitly: draws its own animation frames.
        spawned = self.call("canvas.spawn", {"look": ".", "output": "web", "size": [360, 360], "position": [0, 1200],
                                             "wait": True, "board": board}, timeout=T_SLOW_CALL)
        web = spawned.get("canvas")
        expect(spawned.get("status") == "ready", "the explicit web Currents canvas loads", spawned)
        got = self.board_canvas(self.call("board.list", {"board": board}), web)
        expect(got.get("output") == "web", "and draws the web output", got)
        got = self.call("dials.get", {"canvas": web, "board": board})
        expect(same(got.get("values"), defaults), "the web canvas starts at the look's defaults", got.get("values"))
        _, first = self.screenshot(web, "currents-web-0.png", (360, 360), board=board)
        later_shot(web, first, "currents-web-later", (360, 360))
        tap_and_settle(web)
        logs = self.call("canvas.logs", {"canvas": web, "board": board, "level": "error"})
        expect(not logs.get("lines"), "the web Currents page logs no errors", logs.get("lines"))

        # Web against Metal pixels. The shader reads its clock only as ambient_secs * speed, so at speed 0
        # every frame is the same picture whatever either clock says. Each output gets its own disposable
        # one-canvas board beside currents.layerthing (so "." is the same look), with the same geometry:
        # the canvas at [0, 0], the view centred on it at zoom 1, defaults and speed 0. Each board is opened,
        # waited on until its canvas shows real art, and captured while it is the board in front; only then
        # is the next one opened. Web goes first, since its snapshot needs its page in view; the Metal
        # snapshot draws offscreen either way. The two ready captures are compared once.
        side = PARITY_SIZE
        want = dict(defaults)
        want["speed"] = 0

        def capture(output):
            cid = "parity-%s" % output
            parity_file = folder / ("%s.layerthing" % cid)
            parity_file.write_text(json.dumps({
                "format": "layerthing.board", "version": 1,
                "canvases": [{"id": cid, "look": ".", "output": output, "size": [side, side],
                              "position": [0, 0], "dials": {"speed": 0}}],
                "viewport": {"center": [side // 2, side // 2], "zoom": 1},
            }, indent=2), encoding="utf-8")
            opened = self.call("board.open", {"path": str(parity_file)}, timeout=T_SLOW_CALL)
            on = opened.get("board")
            expect(isinstance(on, str) and on and on != board, "the %s parity board opens on its own" % output, opened)
            self.wait_ready([cid], board=on)
            got = self.board_canvas(self.call("board.list", {"board": on}), cid)
            expect(got.get("output") == output and same(got.get("size"), [side, side]),
                   "parity canvas %s draws %s at %dx%d" % (cid, output, side, side), got)
            rest_in(cid, water["initial"], on=on)
            got = self.call("dials.get", {"canvas": cid, "board": on})
            expect(same(got.get("values"), want), "parity canvas %s holds the defaults at speed 0" % cid, got.get("values"))
            # `rendered` carries only state overrides; the effective values are the base dials updated with them.
            effective = dict(got.get("values") or {})
            effective.update(got.get("rendered") or {})
            expect(same(effective.get("speed"), 0) and same(effective.get("stir"), 1),
                   "parity canvas %s renders speed 0, stirred" % cid,
                   {"values": got.get("values"), "rendered": got.get("rendered")})

            # A just-opened web canvas can snapshot as its flat background for a moment; that is transient.
            # Poll on readiness only: the PNG's size, opaque samples and more than 16 distinct colours.
            shots = [0]

            def drawn():
                path = self.out / ("currents-parity-%s-%d.png" % (output, shots[0]))
                shots[0] += 1
                result = self.call("canvas.screenshot", {"canvas": cid, "path": str(path), "board": on}, timeout=T_SLOW_CALL)
                expect(realpath(result.get("path", "")) == str(path) and path.is_file(),
                       "canvas.screenshot wrote %s's parity shot where it was told" % output, result)
                expect("warning" not in result, "the %s parity shot carries no warning" % output, result)
                try:
                    image = read_png(path, keep_grid=True)
                except PngError as error:
                    raise CheckFailed("the %s parity shot isn't a valid PNG: %s" % (output, error))
                self.poll_note = image.describe()
                ok = image.size == (side, side) and image.opaque_fraction() > 0.99 and image.distinct > 16
                return image if ok else None

            image = self.poll("the %s parity canvas to show the Currents art (%dx%d, opaque, over 16 colours)"
                              % (output, side, side), drawn, 30.0, interval=0.5)
            self.log("   %s parity shot after %d tries: %s" % (output, shots[0], image.describe()))
            return image

        page = capture("web")
        metal = capture("metal")
        mean, far = grid_difference(metal, page)
        note = "%.2f%% of samples over 16 apart; metal %s; web %s" % (100.0 * far, metal.describe(), page.describe())
        expect(mean <= PARITY_MEAN_LEVELS,
               "web and Metal Currents agree pixel for pixel: mean |RGB| difference %.3f <= %.1f levels" % (mean, PARITY_MEAN_LEVELS),
               note)
        self.log("   Currents parity: mean |RGB| difference %.3f levels, %s" % (mean, note))

    def sec_stop_b(self):
        proc = self.app
        if proc is None:
            raise Skip("instance B isn't running")
        self.stop_process(proc)
        expect(proc.poll() is not None, "instance B has exited")
        self.app = None

    # ---- the end --------------------------------------------------------------------------------

    def cleanup(self):
        if self.cleaned:
            return
        self.cleaned = True
        for proc in self.procs:
            try:
                self.stop_process(proc)
            except Exception as error:  # keep cleaning
                self.warnings.append("couldn't stop pid %d: %s" % (proc.pid, error))
        for proc in self.procs:
            if proc.poll() is None:
                self.warnings.append("pid %d is still running" % proc.pid)
        work = self.work
        if work is None or not work.exists():
            return
        if self.args.keep_temp:
            self.log("kept %s (--keep-temp)" % work)
            return
        # Only ever remove the folder this run made.
        if work.parent == Path(realpath("/tmp")) and work.name.startswith(WORK_PREFIX):
            shutil.rmtree(str(work), ignore_errors=True)
            if work.exists():
                self.warnings.append("couldn't remove %s" % work)
        else:
            self.warnings.append("didn't remove %s: not this run's workspace" % work)

    def isolation_report(self):
        after = self.isolation_snapshot()
        before = self.isolation_before
        if after["socket"] != before["socket"]:
            self.warnings.append("the default socket %s changed during the run (this run never touches it; "
                                 "was the designer's LayerThing restarted?)" % (default_support_dir() / "control.sock"))
        new = sorted(after["screenshots"] - before["screenshots"])
        if new:
            self.warnings.append("new files in %s during the run: %s (this run always names its own paths)"
                                 % (default_support_dir() / "screenshots", ", ".join(new[:5])))
        if after["examples"] != before["examples"]:
            self.warnings.append("%s changed during the run (this run only uses a copy)" % (self.build.root / "examples"))

    def summary(self, code):
        self.isolation_report()
        print("", flush=True)
        for name, status, note in self.results:
            print("  %-8s %-36s %s" % (status.upper(), name, note), flush=True)
        for warning in self.warnings:
            print("  WARNING  %s" % warning, flush=True)
        failed = [name for name, status, _ in self.results if status == "failed"]
        verdict = "PASS" if code == 0 and not failed else "FAIL"
        print("\nLayerThing end-to-end: %s  (%d checks, %d sections, %.0fs)" % (
            verdict, _STATS["checks"], len(self.results), time.monotonic() - self.t0), flush=True)
        print("  root %s\n  app  %s\n  cli  %s" % (self.build.root, self.build.executable, self.build.cli), flush=True)
        return code if code else (1 if failed else 0)


def parse_args(argv):
    parser = argparse.ArgumentParser(
        description="End-to-end check of a LayerThing agent build and its release CLI, headless, on a private socket.")
    parser.add_argument("--project-root", default=str(Path(__file__).resolve().parent.parent),
                        help="the LayerThing tree to check (default: the one holding this script)")
    parser.add_argument("--agent-name", help="the agent build to run (default: $AGENT_NAME, else the only agent build found)")
    parser.add_argument("--configuration", default="Debug", help="build configuration of the app (default: Debug)")
    parser.add_argument("--keep-temp", action="store_true", help="keep the /tmp/lt-e2e-* workspace for inspection")
    parser.add_argument("--timeout-scale", type=float, default=1.0, help="multiply every timeout (default: 1.0)")
    parser.add_argument("-v", "--verbose", action="store_true", help="print each CLI run and each passing check")
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    _VERBOSE[0] = args.verbose
    try:
        build = derive_build(args.project_root, args.agent_name, args.configuration)
    except SetupError as error:
        print("check_end_to_end: %s" % error, file=sys.stderr, flush=True)
        return 2
    print("LayerThing end-to-end check\n  root   %s\n  agent  %s (%s)\n  app    %s\n  cli    %s" % (
        build.root, build.agent, build.configuration, build.executable, build.cli), flush=True)
    suite = Suite(build, args)
    atexit.register(suite.cleanup)

    def interrupted(signum, _frame):
        raise KeyboardInterrupt("signal %d" % signum)

    previous = {}
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        previous[sig] = signal.signal(sig, interrupted)
    code = 1
    try:
        code = suite.run()
    except KeyboardInterrupt:
        suite.log("interrupted; cleaning up")
        code = 130
    finally:
        for sig in previous:
            signal.signal(sig, signal.SIG_IGN)
        suite.cleanup()
        for sig, handler in previous.items():
            signal.signal(sig, handler)
    return suite.summary(code)


if __name__ == "__main__":
    sys.exit(main())

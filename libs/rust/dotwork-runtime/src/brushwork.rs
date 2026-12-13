//! Pure, zero-I/O, zero-GPU single-source Brushwork choreography & brushstroke instance engine.
//!
//! Written **once** in safe Rust and shared across:
//! - Apple (iOS / iPadOS / macOS Metal) via `dotwork-player-ffi` C ABI
//! - Android (Compose / GLES3 / Vulkan) via `dotwork-player-ffi` JNI / C ABI
//! - Web (WebGPU / WebGL2) via `dotwork-wasm` (`WasmBrushworkEngine`)
//!
//! Emits tight 32-byte per-brushstroke instances (`BRUSHWORK_INSTANCE_STRIDE_BYTES`) and
//! 32-byte `BrushworkParams` uniforms matching the single-source WGSL shaders
//! (`brushwork_strokes.wgsl` + `brushwork_present.wgsl`) compiled by `dotwork-compiler` via Naga.
//!
//! All entity, form, painting, and previous-position buffers are indexed by `usize` and pre-sized
//! at load time so [`BrushworkEngine::step`] performs **zero heap allocations per frame** on the
//! 60/120fps hot path (verified by `tests/brushwork_alloc.rs`).

use std::f32::consts::PI;
use std::f64::consts::TAU;

use serde_json::{Map, Value};

mod flight;
mod layer_motion;
mod passage;
mod path;
mod stream;
mod stroke_motion;
mod transition;

use crate::eval::motion::Phase;
use flight::{FlightTrack, LocalLook};
use layer_motion::{LayerFrame, LayerMotion};
use passage::{Choice, HoldRules, Passages, Rule};
use path::{FlowPath, PACE_SPREAD};
use stream::Streams;
use stroke_motion::{AuthoredStrokes, StrokeControls};
pub use transition::{TransitionMode, TransitionSettings, WindField};

/// Most `effects` (`move`, `duration`, `returns: true`) one hold carries; more are ignored.
const MAX_HOLD_EFFECTS: usize = 4;

/// Fixed 32-byte per-instance stride matching `brushwork_strokes.wgsl`:
/// `p0: vec2<f32>` (0..8), `p1: vec2<f32>` (8..16), `size_depth: vec2<f32>` (16..24),
/// `color: unorm8x4` (24..28), `brush: unorm8x4` (28..32).
///
/// `brush` bytes: 28 elongation, 30 seed, 31 focus. Byte 29 (`brush.y`) depends on the stroke:
/// at rest (`|p1 - p0| < 0.35` px) it is the painted angle (`byte / 255 * PI`), kept exactly;
/// moving, it is the signed tail bend `round(128 + 127 * clamp(bend_px / rendered_radius, -1, 1))`,
/// where `rendered_radius` is the depth-shrunk radius and `bend_px` the tail's offset along the
/// left normal `(-dir.y, dir.x)` of `dir = (p1 - p0) / |p1 - p0|`. Only guide-flowed strokes bend;
/// every other moving stroke (history ribbons, authored tails) is neutral 128. The shader and
/// `pick_entity` bend the core as `qy = local_y - bend_px * clamp(0.5 - local_x / seg_len, 0, 1)^2`.
pub const BRUSHWORK_INSTANCE_STRIDE_BYTES: usize = 32;

/// Number of `f32` values in `BrushworkParams` uniform block (32 bytes):
/// `[ground_r, ground_g, ground_b, darker, smaller, dark_from, dark_over, glow]`.
pub const BRUSHWORK_PARAMS_F32_COUNT: usize = 8;

#[derive(Debug, Clone)]
struct SwingMotion {
    part_index: i32, // -1 means whole entity
    about_x: f32,
    about_y: f32,
    angle: f32,
    duration: f32,
    phase: f32,
    lag: f32,
    /// Bones (`hinge` / `joints` / `set`), web `painted.js` `chainOf`. `None`: the legacy planar plate.
    chain: Option<BoneChain>,
}

/// Most joints a boned swing carries: its own place plus at most two more (web `shape-at.js` `JOINTS`).
const BONE_JOINTS: usize = 3;

/// One joint of a limb, in painting-width units (web `chainOf` with `wide = 1`).
#[derive(Debug, Clone, Copy, Default)]
struct BoneJoint {
    /// Rest place the joint turns about.
    x: f32,
    y: f32,
    /// Unit direction the limb comes into this joint from the previous one (zero for the root).
    dx: f32,
    dy: f32,
    /// How far it bends each way (radians), the middle of its bend (radians), and how late (rounds).
    angle: f32,
    set: f32,
    late: f32,
    /// How long the bend is along the limb (always > 0).
    soft: f32,
}

/// A part that swings as a limb (web `shape-at.js` "BONES"): every joint turns all beyond it about
/// one shared line through where that joint is *now*; a dot bends by where it lies along the limb.
/// Timing is the web's: `pace = 1 / (2 * duration)` rounds per second, `phase` / `late` in rounds,
/// and the uneven `power` stroke.
#[derive(Debug, Clone)]
struct BoneChain {
    /// The one line every joint turns about: `[0, 0, 1]` (on the painting) or a unit `hinge` in it.
    axis: [f32; 3],
    joints: [BoneJoint; BONE_JOINTS],
    len: usize,
    pace: f64,
    phase: f64,
    power: f64,
    /// Per-moment joint places (across, down, deep) and turn angles, refreshed once per entity per
    /// frame by [`BoneChain::bones_at`] (pre-sized: zero per-dot work or allocation).
    now: [[f32; 4]; BONE_JOINTS],
}

impl BoneChain {
    /// Decodes the bones of a swing, matching web `said.js` validation: only a named part has bones,
    /// with no `lag`, a finite `about` / `angle` / `set`, a positive `duration`, `power` in (-1, 1),
    /// a non-zero `hinge`, and at most two `joints`, each placed, finite and soft. `None` when any is
    /// broken: the caller then leaves the whole swing out rather than guess.
    fn decode(sw: &Map<String, Value>, part_index: i32, set: f32) -> Option<Self> {
        if part_index < 0 || said_f32(sw.get("lag"), 0.0)? != 0.0 {
            return None;
        }
        let about = pair_f32(sw.get("about"))?;
        let angle = finite_f32(sw.get("angle")?)?;
        let duration = finite_f32(sw.get("duration")?)?;
        let phase = said_f32(sw.get("phase"), 0.0)?;
        let power = said_f32(sw.get("power"), 0.0)?;
        if duration <= 0.0 || power <= -1.0 || power >= 1.0 {
            return None;
        }
        let axis = if is_said(sw.get("hinge")) {
            let [hx, hy] = pair_f32(sw.get("hinge"))?;
            let long = hx.hypot(hy);
            if !(long > 0.0 && long.is_finite()) {
                return None;
            }
            [hx / long, hy / long, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let listed: &[Value] = match sw.get("joints") {
            None | Some(Value::Null) => &[],
            Some(Value::Array(list)) => list,
            Some(one @ Value::Object(_)) => std::slice::from_ref(one),
            Some(_) => return None,
        };
        if listed.len() > BONE_JOINTS - 1 {
            return None;
        }
        let mut chain = Self {
            axis,
            joints: [BoneJoint::default(); BONE_JOINTS],
            len: 1,
            pace: 0.5 / f64::from(duration),
            phase: f64::from(phase),
            power: f64::from(power),
            now: [[0.0; 4]; BONE_JOINTS],
        };
        chain.joints[0] = BoneJoint {
            x: about[0],
            y: about[1],
            angle,
            set,
            soft: 1.0,
            ..BoneJoint::default()
        };
        for raw in listed {
            let joint = raw.as_object()?;
            let at = pair_f32(joint.get("about"))?;
            let soft = said_f32(joint.get("soft"), 0.06)?;
            if soft <= 0.0 {
                return None;
            }
            let from = chain.joints[chain.len - 1];
            let (fx, fy) = (at[0] - from.x, at[1] - from.y);
            let far = match fx.hypot(fy) {
                d if d > 0.0 && d.is_finite() => d,
                _ => 1.0,
            };
            chain.joints[chain.len] = BoneJoint {
                x: at[0],
                y: at[1],
                dx: fx / far,
                dy: fy / far,
                angle: finite_f32(joint.get("angle")?)?,
                set: said_f32(joint.get("set"), 0.0)?,
                late: said_f32(joint.get("late"), 0.0)?,
                soft,
            };
            chain.len += 1;
        }
        Some(chain)
    }

    /// Where each joint is at `moment`, and how far it is turned (web `bonesAt`): each joint is
    /// carried by every joint before it, turned by that joint's whole angle.
    fn bones_at(&mut self, moment: f64) {
        for k in 0..self.len {
            let joint = self.joints[k];
            let turn = self.pace * moment + self.phase - f64::from(joint.late);
            let round = TAU * (turn - turn.floor());
            let mut place = [joint.x, joint.y, 0.0];
            for q in 0..k {
                let [x, y, z, angle] = self.now[q];
                turned_about(&mut place, self.axis, [x, y, z], angle);
            }
            let swung = (round + self.power * round.sin()).sin() as f32;
            self.now[k] = [place[0], place[1], place[2], joint.set + joint.angle * swung];
        }
    }

    /// Where a dot painted at `(x, y)` is now (web `bent`): across, down, and how far out of its
    /// painting. The root turns it wholly; each later joint by a smoothstep share of how far past
    /// that joint the dot lies along the limb (`soft` long, centred on the joint).
    fn bent(&self, x: f32, y: f32) -> [f32; 3] {
        let mut out = [x, y, 0.0];
        for k in 0..self.len {
            let joint = &self.joints[k];
            let share = if k == 0 {
                1.0
            } else {
                let past = ((x - joint.x) * joint.dx + (y - joint.y) * joint.dy) / joint.soft + 0.5;
                let t = past.clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            if share > 0.0 {
                let [jx, jy, jz, angle] = self.now[k];
                turned_about(&mut out, self.axis, [jx, jy, jz], share * angle);
            }
        }
        out
    }
}

/// Turns `p` by `angle` about the unit line `axis` through `center` (Rodrigues; web `turnedAbout`).
/// With `axis = [0, 0, 1]` this is exactly the planar `(dx·c − dy·s, dx·s + dy·c)` turn.
fn turned_about(p: &mut [f32; 3], axis: [f32; 3], center: [f32; 3], angle: f32) {
    let (s, c) = angle.sin_cos();
    let [ax, ay, az] = axis;
    let (ex, ey, ez) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
    let along = (ax * ex + ay * ey + az * ez) * (1.0 - c);
    p[0] = center[0] + ex * c + (ay * ez - az * ey) * s + ax * along;
    p[1] = center[1] + ey * c + (az * ex - ax * ez) * s + ay * along;
    p[2] = center[2] + ez * c + (ax * ey - ay * ex) * s + az * along;
}

#[derive(Debug, Clone)]
struct RunMotion {
    by_x: f32,
    by_y: f32,
    speed: f32,
    round: bool,
}

#[derive(Debug, Clone)]
struct PaintedCloud {
    aspect: f32,
    count: usize,
    ux: Vec<f32>,
    uy: Vec<f32>,
    r: Vec<u8>,
    g: Vec<u8>,
    b: Vec<u8>,
    a: Vec<u8>,
    part: Vec<i16>,
    angle_byte: Vec<u8>,
    elong_byte: Vec<u8>,
    size_scale: Vec<f32>,
    seed_byte: Vec<u8>,
    /// Each dot's index into its painting's own `palette` (clamped), for hold/entity recolours.
    colour_idx: Vec<u16>,
    /// Authored per-stroke poses; `None` for every painting of a legacy book.
    strokes: Option<AuthoredStrokes>,
}

#[derive(Debug, Clone)]
struct EntityForm {
    /// The `brush` of the definition this form came from (an instance may span several).
    brush_scale: f32,
    /// The form's own Paperclip `palette` (`#rrggbb` by painting index; empty when unsaid).
    palette: Vec<Option<[u8; 3]>>,
    painting_idx: Option<usize>,
    prev_slot_idx: Option<usize>,
    swings: Vec<SwingMotion>,
    runs: Option<RunMotion>,
    /// Local streams (swirl spirals and limited-reach paths) of a form with a swirl; else `None`.
    streams: Option<Streams>,
    /// The first full-width, moving `arrows` path: paint streams along it. `None` otherwise (a
    /// short-reach or broken path moves nothing).
    flow: Option<FlowPath>,
}

#[derive(Debug, Clone)]
struct EntityDef {
    /// Stable id: the scene hold key (an instance); for a legacy book, the entity id.
    id: String,
    /// The forms of every definition (`of`) this instance is held as, each definition's forms
    /// appended once in first-held order; holds index into this list.
    forms: Vec<EntityForm>,
    /// The web `Backplate` (matched by `id`) this painted entity stands in for natively: its
    /// parallax, drift, sway, pulse and opacity. `None` for every entity of a legacy book.
    layer_motion: Option<LayerMotion>,
}

/// Same-frame evaluated viewport-pixel bounding box for one Brushwork entity.
/// Layout is `#[repr(C)]` for zero-copy FFI transfer into Apple Metal / SwiftUI overlays.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BrushworkEntityBounds {
    pub entity_index: u32,
    pub visible: u32,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub depth: f32,
    pub presence: f32,
}

/// The run of instances one entity emitted in the latest [`BrushworkEngine::step`]: instances
/// `first .. first + count` of [`BrushworkEngine::instance_bytes`]. Runs are listed in draw order
/// (back to front), at most one per entity, and only for entities that emitted any instance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrushworkEntityRange {
    pub entity_index: u32,
    pub first: u32,
    pub count: u32,
}

/// Largest pick tolerance [`BrushworkEngine::pick_entity`] honours, in viewport pixels.
pub const BRUSHWORK_MAX_PICK_TOLERANCE_PX: f32 = 32.0;

/// Reversible temporary per-entity parameter override for live 120Hz authoring preview/cancel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BrushworkEntityOverride {
    active: bool,
    scale_mul: f32,
    alpha_mul: f32,
    offset_x: f32,
    offset_y: f32,
}

impl Default for BrushworkEntityOverride {
    fn default() -> Self {
        Self {
            active: false,
            scale_mul: 1.0,
            alpha_mul: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SceneHold {
    entity_idx: usize,
    form_idx: usize,
    order: i32,
    at_x: f32,
    at_y: f32,
    size: f32,
    depth: f32,
    alpha: f32,
    /// Hold `effects` that `returns: true`: `[move.x, move.y, move.z, duration]` (web `swayed`).
    effects: [[f32; 4]; MAX_HOLD_EFFECTS],
    effect_len: usize,
    /// Recolour table (engine `palettes`) resolved from the hold's and its entity's `palette`.
    palette: Option<usize>,
    /// Static hold `turn` (web `setOf` turns, the first said first): a row-major 3×3 table taking
    /// a painting point `[across, down, deep]` to its turned place. `None` when unsaid or empty.
    turn: Option<[f32; 9]>,
    /// Authored `[enter, change, exit]` passage rules (hold over definition); `None` inherits.
    rules: HoldRules,
}

impl SceneHold {
    /// How far this hold's effects carry its middle at `moment` (web `standing.js` `swayed`): each
    /// goes its whole `move` end to end in `duration` seconds, half to either side of where it
    /// stands, `share = -cos(pi * moment / duration) / 2`, and they add up. Page units, z deep.
    fn swayed(&self, moment: f64) -> [f32; 3] {
        let mut out = [0.0_f32; 3];
        for &[mx, my, mz, duration] in &self.effects[..self.effect_len] {
            let turns = moment / f64::from(duration);
            // Only the part of a two-way round is kept, so a long session loses nothing.
            let share = (-(std::f64::consts::PI * (turns % 2.0)).cos() * 0.5) as f32;
            out[0] += mx * share;
            out[1] += my * share;
            out[2] += mz * share;
        }
        out
    }

    fn is_moving(&self) -> bool {
        self.effect_len > 0
    }
}

#[derive(Debug, Clone)]
struct SceneDef {
    name: String,
    ground_rgb: [f32; 3],
    holds: Vec<SceneHold>,
    /// The authored `change` a passage into this scene takes (over the book's).
    change: Option<Rule>,
}

#[derive(Debug, Clone)]
struct PrevPositionSlot {
    positions: Vec<[f32; 2]>,
    valid_len: usize,
    // Flight-only history (headings of a real continuous scene change); never read otherwise.
    flight: FlightTrack,
}

impl PrevPositionSlot {
    fn forget(&mut self) {
        self.valid_len = 0;
        self.flight.forget();
    }
}

/// Summary metadata from the most recent [`BrushworkEngine::step`] evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrushworkStepSummary {
    pub instance_count: usize,
    pub scene_index: usize,
}

/// Pure-Rust single-source Brushwork choreography & brushstroke instance generator.
#[derive(Debug)]
pub struct BrushworkEngine {
    paintings: Vec<PaintedCloud>,
    entities: Vec<EntityDef>,
    // Load-time recolour tables by painting palette index; `None` keeps the painted colour.
    palettes: Vec<Vec<Option<[u8; 3]>>>,
    scenes: Vec<SceneDef>,
    default_ground: [f32; 3],
    max_instances: usize,

    // Pre-allocated per-(entity, painting) previous-position slots (zero per-frame HashMap/String churn).
    prev_slots: Vec<PrevPositionSlot>,

    // Reusable per-frame scratch tables (zero heap allocations during `step`).
    scratch_hold_a: Vec<Option<usize>>,
    scratch_hold_b: Vec<Option<usize>>,
    scratch_ordered: Vec<usize>,

    current_scene_pos: f32,
    target_scene_index: usize,
    last_scene_index: Option<usize>,

    // Interactive pointer / touch wind-wake state (normalized viewport [0..1]).
    pointer_x: f32,
    pointer_y: f32,
    pointer_prev_x: f32,
    pointer_prev_y: f32,
    pointer_vx: f32,
    pointer_vy: f32,
    pointer_active: bool,
    pointer_down: bool,
    pointer_energy: f32,

    // Pre-reserved output buffers (zero per-frame heap churn).
    instance_bytes: Vec<u8>,
    instance_count: usize,
    params_f32: [f32; BRUSHWORK_PARAMS_F32_COUNT],
    active_scene_index: usize,
    entity_bounds: Vec<BrushworkEntityBounds>,
    // Draw-order instance runs of the latest step; capacity `entities.len()`, never grown.
    entity_ranges: Vec<BrushworkEntityRange>,
    entity_overrides: Vec<BrushworkEntityOverride>,

    // Live adjustments of authored strokes.
    stroke_controls: StrokeControls,

    // Optional live transition preview for changing paint (default: the historic morph).
    transition: TransitionSettings,
    // The fluid winds' baked routes, allocated once here and re-baked only on a mode/seed change.
    wind: WindField,
    // Which transition is honoured, and the authored passage table (with its own baked winds).
    choice: Choice,
    passages: Passages,
    // Named navigation in flight: (from, to, progress), straight from one scene to the other.
    nav: Option<(usize, usize, f32)>,
    // The direct pair the latest frame drew (`None`: settled or a storyboard seek) and how long
    // that passage lasts (seconds); a new pair forgets every trail.
    route: Option<(usize, usize)>,
    route_secs: f32,
}

/// What one frame draws: the source and destination scenes, raw progress between them, the
/// position flight history keys on, the direct pair (if any), and whether authored styles drive it.
#[derive(Debug, Clone, Copy)]
struct Pair {
    a: usize,
    b: usize,
    raw: f32,
    at: f32,
    route: Option<(usize, usize)>,
    authored: bool,
}

/// How a frame picks its scenes.
#[derive(Debug, Clone, Copy)]
enum Target<'a> {
    Legacy { scene_id: Option<&'a str>, storyboard: Option<f64> },
    Between { from: usize, to: usize, progress: f64 },
}

impl BrushworkEngine {
    /// Decodes a Brushwork `book.json` (`skin.book`) byte slice into an executable engine.
    pub fn from_book_json_bytes(book_bytes: &[u8], max_instances: usize) -> Result<Self, String> {
        let text = std::str::from_utf8(book_bytes)
            .map_err(|e| format!("Invalid Brushwork book UTF-8: {e}"))?;
        let root: Value = serde_json::from_str(text)
            .map_err(|e| format!("Invalid Brushwork book JSON: {e}"))?;
        Self::from_book_value(&root, max_instances)
    }

    /// Decodes a parsed Brushwork `book` JSON [`Value`].
    pub fn from_book_value(root: &Value, max_instances: usize) -> Result<Self, String> {
        let Some(obj) = root.as_object() else {
            return Err("Brushwork book JSON must be an object.".to_string());
        };
        let max_instances = max_instances.max(1024);

        let mut ground = [0.055_f32, 0.071, 0.110];
        if let Some(hex) = obj
            .get("palette")
            .and_then(Value::as_object)
            .and_then(|p| p.get("ground"))
            .and_then(Value::as_str)
            .or_else(|| obj.get("ground").and_then(Value::as_str))
        {
            ground = parse_hex_color(hex);
        }

        // 1. Decode paintings into compact SoA vectors indexed by `usize`.
        let mut paintings: Vec<PaintedCloud> = Vec::new();
        let mut painting_names: Vec<&str> = Vec::new();
        let mut painting_parts: Vec<Vec<&str>> = Vec::new();

        if let Some(raw_paintings) = obj.get("paintings").and_then(Value::as_object) {
            for (key, val) in raw_paintings {
                let Some(p_obj) = val.as_object() else { continue };
                let Some(xs) = p_obj.get("x").and_then(Value::as_array) else { continue };
                let Some(ys) = p_obj.get("y").and_then(Value::as_array) else { continue };
                if xs.is_empty() || xs.len() != ys.len() {
                    continue;
                }
                let width = num_f32(p_obj.get("width"), 640.0).max(1.0);
                let height = num_f32(p_obj.get("height"), 480.0).max(1.0);
                let aspect = height / width;

                let pal_rgb: Vec<[f32; 3]> = p_obj
                    .get("palette")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(parse_hex_color)
                            .collect()
                    })
                    .filter(|v: &Vec<[f32; 3]>| !v.is_empty())
                    .unwrap_or_else(|| vec![[0.9, 0.9, 0.9]]);

                let parts_list: Vec<&str> = p_obj
                    .get("parts")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();

                let cs = p_obj.get("c").and_then(Value::as_array);
                let ps = p_obj.get("p").and_then(Value::as_array);
                let angles = p_obj.get("a").and_then(Value::as_array);
                let ws = p_obj.get("w").and_then(Value::as_array);
                let rls = p_obj.get("rl").and_then(Value::as_array);
                // Web `scaleOfDot` / `alphaOfDot`: per-dot thickness (`s`) and opacity (`o`), both 1
                // when unsaid. A missing, non-numeric or non-finite entry is 1; `s` is clamped to
                // [0, 16] and `o` to [0, 1], so a bad value can never blow up or invert a stroke.
                let scales = p_obj.get("s").and_then(Value::as_array);
                let opacities = p_obj.get("o").and_then(Value::as_array);

                let n = xs.len();
                let mut ux = Vec::with_capacity(n);
                let mut uy = Vec::with_capacity(n);
                let mut r_arr = Vec::with_capacity(n);
                let mut g_arr = Vec::with_capacity(n);
                let mut b_arr = Vec::with_capacity(n);
                let mut a_arr = Vec::with_capacity(n);
                let mut part_arr = Vec::with_capacity(n);
                let mut angle_arr = Vec::with_capacity(n);
                let mut elong_arr = Vec::with_capacity(n);
                let mut size_arr = Vec::with_capacity(n);
                let mut seed_arr = Vec::with_capacity(n);
                let mut colour_arr = Vec::with_capacity(n);

                for i in 0..n {
                    let x_px = xs[i].as_f64().unwrap_or(0.0) as f32;
                    let y_px = ys[i].as_f64().unwrap_or(0.0) as f32;
                    ux.push(x_px / width - 0.5);
                    uy.push((y_px / height - 0.5) * aspect);

                    let ci = cs
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                        .clamp(0, (pal_rgb.len() - 1) as i64) as usize;
                    let rgb = pal_rgb[ci];
                    colour_arr.push(ci.min(usize::from(u16::MAX)) as u16);
                    r_arr.push((rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8);
                    g_arr.push((rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8);
                    b_arr.push((rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8);
                    // `232 * 1.0` rounds to exactly 232: an unsaid `o` keeps the legacy byte.
                    let dot_o = per_dot_multiplier(opacities, i, 1.0);
                    a_arr.push((232.0 * dot_o).round().clamp(0.0, 255.0) as u8);

                    // A dot's part: an integral index (`2` or `2.0`, as web `===` compares). A
                    // missing, fractional or out-of-range one is no part (-1), never an alias of
                    // part 0 or a wrapped index, so no part swing can carry it.
                    let p_idx = ps
                        .and_then(|arr| arr.get(i))
                        .and_then(|v| {
                            v.as_i64().or_else(|| {
                                v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() <= 32_767.0).map(|f| f as i64)
                            })
                        })
                        .and_then(|v| i16::try_from(v).ok())
                        .unwrap_or(-1);
                    part_arr.push(p_idx);

                    let ang_byte = angles
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|deg| {
                            let d = (deg as f32).rem_euclid(180.0) / 180.0;
                            (d * 255.0).round().clamp(0.0, 255.0) as u8
                        })
                        .unwrap_or(0);
                    angle_arr.push(ang_byte);

                    let elong_byte = rls
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|rl| {
                            let v = (rl as f32 / 28.0).clamp(0.0, 1.0);
                            (v * 255.0).round().clamp(0.0, 255.0) as u8
                        })
                        .unwrap_or(90);
                    elong_arr.push(elong_byte);

                    let sz = ws
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|wv| (0.65 + (wv as f32 / 160.0) * 0.7).clamp(0.55, 1.8))
                        .unwrap_or(1.0);
                    // `sz * 1.0` is exactly `sz`: an unsaid `s` keeps the legacy scale.
                    size_arr.push(sz * per_dot_multiplier(scales, i, 16.0));

                    let h = (i as u32).wrapping_mul(2_654_435_761);
                    seed_arr.push(((h >> 24) & 0xFF) as u8);
                }

                let strokes = match p_obj.get("strokes") {
                    None | Some(Value::Null) => None,
                    Some(raw) => Some(AuthoredStrokes::decode(key, raw, n)?),
                };

                painting_names.push(key.as_str());
                painting_parts.push(parts_list);
                paintings.push(PaintedCloud {
                    aspect,
                    count: n,
                    ux,
                    uy,
                    r: r_arr,
                    g: g_arr,
                    b: b_arr,
                    a: a_arr,
                    part: part_arr,
                    angle_byte: angle_arr,
                    elong_byte: elong_arr,
                    size_scale: size_arr,
                    seed_byte: seed_arr,
                    colour_idx: colour_arr,
                    strokes,
                });
            }
        }

        // 2. Decode entities and forms into dense `usize`-indexed arrays, pre-allocating previous-position slots.
        //    These are definitions; the engine's entities are the instances built from them below.
        let mut defs: Vec<EntityDef> = Vec::new();
        let mut entity_names: Vec<&str> = Vec::new();
        let mut entity_form_maps: Vec<(Vec<&str>, usize)> = Vec::new();
        let mut def_palettes: Vec<Vec<Option<[u8; 3]>>> = Vec::new();

        if let Some(raw_entities) = obj.get("entities").and_then(Value::as_object) {
            for (eid, val) in raw_entities {
                let Some(e_obj) = val.as_object() else { continue };
                let brush = num_f32(e_obj.get("brush"), 0.5);
                let mut forms: Vec<EntityForm> = Vec::new();
                let mut form_names: Vec<&str> = Vec::new();
                let mut default_form_idx = 0usize;

                if let Some(raw_forms) = e_obj.get("forms").and_then(Value::as_object) {
                    for (fname, fval) in raw_forms {
                        let Some(f_obj) = fval.as_object() else { continue };
                        let painting_key = f_obj
                            .get("painting")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let painting_idx = painting_names.iter().position(|&k| k == painting_key);
                        let p_parts = painting_idx.map(|p_idx| &painting_parts[p_idx]);

                        let mut swings = Vec::new();
                        if let Some(raw_swings) = f_obj.get("swing").and_then(Value::as_array) {
                            for sw in raw_swings {
                                let Some(sw_obj) = sw.as_object() else { continue };
                                if let Some(swing) = decode_swing(sw_obj, p_parts.map(Vec::as_slice)) {
                                    swings.push(swing);
                                }
                            }
                        }

                        let runs = f_obj.get("runs").and_then(Value::as_object).map(|r_obj| {
                            let by = r_obj.get("by").and_then(Value::as_array);
                            RunMotion {
                                by_x: by.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(-1.0) as f32,
                                by_y: by.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                speed: num_f32(r_obj.get("speed"), 0.01),
                                round: r_obj.get("round").and_then(Value::as_bool).unwrap_or(true),
                            }
                        });

                        let raw_arrows = f_obj.get("arrows").and_then(Value::as_array);
                        let streams = raw_arrows.zip(painting_idx.map(|p| &paintings[p])).and_then(|(list, cloud)| {
                            Streams::from_arrows(list, &cloud.ux, &cloud.uy, cloud.strokes.is_none())
                        });
                        let flow = raw_arrows.and_then(|list| FlowPath::from_arrows(list));

                        let f_idx = forms.len();
                        if f_idx == 0 || fname == "main" {
                            default_form_idx = f_idx;
                        }
                        form_names.push(fname.as_str());
                        forms.push(EntityForm {
                            brush_scale: brush,
                            palette: hex_palette(f_obj.get("palette")),
                            painting_idx,
                            // Slots are per instance, allocated once the instances are known.
                            prev_slot_idx: None,
                            swings,
                            runs,
                            streams,
                            flow,
                        });
                    }
                }

                entity_names.push(eid.as_str());
                entity_form_maps.push((form_names, default_form_idx));
                def_palettes.push(hex_palette(e_obj.get("palette")));
                defs.push(EntityDef {
                    id: eid.clone(),
                    forms,
                    layer_motion: None,
                });
            }
        }

        // Instances: one per definition (a legacy book stops here, unchanged); scene holds add one
        // per new hold key and append each further definition (`of`) an instance is held as.
        // `segments[instance]` lists `(definition, first form)`, so a hold's `as` resolves only
        // within the definition that hold names, never another's.
        let mut entities: Vec<EntityDef> = defs.clone();
        let mut segments: Vec<Vec<(usize, usize)>> = (0..defs.len()).map(|d| vec![(d, 0)]).collect();
        let mut palettes: Vec<Vec<Option<[u8; 3]>>> = Vec::new();

        // 3. Decode scenes using purely generic painter's order:
        //    depth descending (farthest first) -> explicit `order` ascending -> size descending (broader backdrop behind smaller subject) -> entity_idx.
        let mut scenes = Vec::new();
        let changes = obj.get("changes").and_then(Value::as_object);
        let raw_defs = obj.get("entities").and_then(Value::as_object);
        if let Some(raw_scenes) = obj.get("scenes").and_then(Value::as_array) {
            for (idx, sc) in raw_scenes.iter().enumerate() {
                let Some(sc_obj) = sc.as_object() else { continue };
                let name = sc_obj
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("scene-{idx}"));
                let sc_ground = sc_obj
                    .get("ground")
                    .and_then(Value::as_str)
                    .map(parse_hex_color)
                    .unwrap_or(ground);
                let mut holds = Vec::new();
                if let Some(raw_holds) = sc_obj.get("holds").and_then(Value::as_object) {
                    for (eid, hval) in raw_holds {
                        let Some(h_obj) = hval.as_object() else { continue };
                        // The hold key is the stable instance id; `of`, when said, names the shared
                        // definition, else the key is the definition. An unknown `of` is skipped,
                        // never resolved to some other entity.
                        let def_name = h_obj.get("of").and_then(Value::as_str).unwrap_or(eid.as_str());
                        let Some(def_idx) = entity_names.iter().position(|&k| k == def_name) else { continue };
                        if defs[def_idx].forms.is_empty() {
                            continue;
                        }
                        let entity_idx = match entities.iter().position(|e| e.id == *eid) {
                            Some(idx) => idx,
                            None => {
                                entities.push(EntityDef { id: eid.clone(), forms: Vec::new(), layer_motion: None });
                                segments.push(Vec::new());
                                entities.len() - 1
                            }
                        };
                        let form_offset = match segments[entity_idx].iter().find(|&&(d, _)| d == def_idx) {
                            Some(&(_, offset)) => offset,
                            None => {
                                let offset = entities[entity_idx].forms.len();
                                let def_forms = defs[def_idx].forms.clone();
                                entities[entity_idx].forms.extend(def_forms);
                                segments[entity_idx].push((def_idx, offset));
                                offset
                            }
                        };
                        let at = h_obj.get("at").and_then(Value::as_array);
                        let (ref form_names, default_form_idx) = entity_form_maps[def_idx];
                        let form_name = h_obj.get("as").and_then(Value::as_str).unwrap_or("main");
                        // (the same named-form fallback picks both the painting and the form palette)
                        let local_form = form_names.iter().position(|&k| k == form_name).unwrap_or(default_form_idx);
                        let form_idx = form_offset + local_form;
                        // Hold > selected form > entity > painting, index by index.
                        let palette = resolve_palette(
                            &mut palettes,
                            &[
                                hex_palette(h_obj.get("palette")).as_slice(),
                                defs[def_idx].forms[local_form].palette.as_slice(),
                                def_palettes[def_idx].as_slice(),
                            ],
                        );
                        let turn = decode_hold_turn(h_obj.get("turn"));
                        let order = h_obj
                            .get("order")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32;
                        let (effects, effect_len) = decode_hold_effects(h_obj.get("effects"));
                        holds.push(SceneHold {
                            entity_idx,
                            form_idx,
                            order,
                            at_x: at.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                            at_y: at.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                            size: num_f32(h_obj.get("size"), 1.0),
                            depth: num_f32(h_obj.get("depth"), 0.0),
                            alpha: num_f32(h_obj.get("alpha"), 1.0),
                            effects,
                            effect_len,
                            palette,
                            turn,
                            rules: passage::hold_rules(
                                h_obj.get("transition"),
                                raw_defs.and_then(|d| d.get(def_name)).and_then(|d| d.get("transition")),
                            ),
                        });
                    }
                }
                holds.sort_by(compare_holds);
                scenes.push(SceneDef {
                    name,
                    ground_rgb: sc_ground,
                    holds,
                    change: passage::change_of(sc_obj.get("change"), changes),
                });
            }
        }

        // 3b. Multiplane backplates: each raw web `Backplate` whose `id` names a natively painted
        //     entity (instance) drives its layer motion (first match wins; others are web-only).
        if let Some(raw_backplates) = obj.get("backplates").and_then(Value::as_array) {
            for bp in raw_backplates {
                let Some(id) = bp.get("id").and_then(Value::as_str) else { continue };
                let Some(ent) = entities.iter_mut().find(|e| e.id == id) else { continue };
                if ent.layer_motion.is_none() && ent.forms.iter().any(|f| f.painting_idx.is_some()) {
                    ent.layer_motion = Some(LayerMotion::decode(bp));
                }
            }
        }

        // 3c. Previous-position slots: one per (instance, painting), so every instance keeps its
        //     own trail even when several share one definition and painting.
        let mut prev_slots: Vec<PrevPositionSlot> = Vec::new();
        for ent in &mut entities {
            let mut slot_by_painting: Vec<Option<usize>> = vec![None; paintings.len()];
            for form in &mut ent.forms {
                form.prev_slot_idx = form.painting_idx.map(|p_idx| {
                    *slot_by_painting[p_idx].get_or_insert_with(|| {
                        prev_slots.push(PrevPositionSlot {
                            positions: vec![[0.0; 2]; paintings[p_idx].count],
                            valid_len: 0,
                            flight: FlightTrack::new(paintings[p_idx].count),
                        });
                        prev_slots.len() - 1
                    })
                });
            }
        }

        // Pre-reserve exact worst-case instance buffer capacity so `step()` never reallocates.
        // A direct passage can draw two distinct paintings of one entity at once (a paired
        // crossfade), and paintings can be reused across entities: count each entity's two
        // largest distinct paintings too.
        let total_dots: usize = paintings.iter().map(|p| p.count).sum();
        let paired_dots: usize = entities
            .iter()
            .map(|ent| {
                let (mut top, mut second): (Option<usize>, Option<usize>) = (None, None);
                for p_idx in ent.forms.iter().filter_map(|f| f.painting_idx) {
                    if top == Some(p_idx) || second == Some(p_idx) {
                        continue;
                    }
                    let count = paintings[p_idx].count;
                    if top.map_or(true, |t| count > paintings[t].count) {
                        second = top;
                        top = Some(p_idx);
                    } else if second.map_or(true, |s| count > paintings[s].count) {
                        second = Some(p_idx);
                    }
                }
                top.map_or(0, |t| paintings[t].count) + second.map_or(0, |s| paintings[s].count)
            })
            .sum();
        let reserve_instances = total_dots.max(paired_dots).min(max_instances);
        let entity_count = entities.len();

        let initial_params = pack_params(ground);
        let modes = scenes.iter().flat_map(|s| {
            let held = s.holds.iter().flat_map(|h| h.rules.iter().flatten().map(|r| r.mode));
            s.change.map(|r| r.mode).into_iter().chain(held)
        });
        let book_change = passage::change_of(obj.get("change"), changes);
        // A book that authors any passage (a book or scene `change`, or a hold rule) starts on
        // its own styles for named navigation; an unauthored one keeps the legacy dt easing.
        let authored = book_change.is_some()
            || scenes
                .iter()
                .any(|s| s.change.is_some() || s.holds.iter().any(|h| h.rules.iter().any(Option::is_some)));
        let passages = Passages::new(book_change, modes);
        Ok(Self {
            paintings,
            entities,
            palettes,
            scenes,
            default_ground: ground,
            max_instances,
            prev_slots,
            scratch_hold_a: vec![None; entity_count],
            scratch_hold_b: vec![None; entity_count],
            scratch_ordered: Vec::with_capacity(entity_count),
            current_scene_pos: 0.0,
            target_scene_index: 0,
            last_scene_index: None,
            pointer_x: 0.5,
            pointer_y: 0.5,
            pointer_prev_x: 0.5,
            pointer_prev_y: 0.5,
            pointer_vx: 0.0,
            pointer_vy: 0.0,
            pointer_active: false,
            pointer_down: false,
            pointer_energy: 0.0,
            instance_bytes: Vec::with_capacity(reserve_instances * BRUSHWORK_INSTANCE_STRIDE_BYTES),
            instance_count: 0,
            params_f32: initial_params,
            active_scene_index: 0,
            entity_bounds: (0..entity_count)
                .map(|idx| BrushworkEntityBounds {
                    entity_index: idx as u32,
                    ..BrushworkEntityBounds::default()
                })
                .collect(),
            entity_ranges: Vec::with_capacity(entity_count),
            entity_overrides: vec![BrushworkEntityOverride::default(); entity_count],
            stroke_controls: StrokeControls::default(),
            transition: TransitionSettings::default(),
            wind: WindField::new(),
            choice: if authored { Choice::Authored } else { Choice::Unset },
            passages,
            nav: None,
            route: None,
            route_secs: passage::DEFAULT_SECONDS,
        })
    }

    /// Stable entity IDs declared by the loaded Brushwork book, indexed by `entity_index`.
    pub fn entity_ids(&self) -> Vec<&str> {
        self.entities.iter().map(|e| e.id.as_str()).collect()
    }

    /// Same-frame evaluated viewport-pixel bounds for every entity from the latest [`Self::step`].
    pub fn entity_bounds(&self) -> &[BrushworkEntityBounds] {
        &self.entity_bounds
    }

    /// Draw-order instance runs per emitted entity from the latest [`Self::step`] (back to front).
    pub fn entity_ranges(&self) -> &[BrushworkEntityRange] {
        &self.entity_ranges
    }

    /// Stable book id of `entity_index`.
    pub fn entity_id(&self, entity_index: usize) -> Option<&str> {
        self.entities.get(entity_index).map(|e| e.id.as_str())
    }

    /// `entity_index` of the entity with stable book id `id`.
    pub fn entity_index_of(&self, id: &str) -> Option<usize> {
        self.entities.iter().position(|e| e.id == id)
    }

    /// The entity whose visible stroke is under viewport pixel `(x, y)` in the latest frame.
    ///
    /// A stroke's footprint is the core capsule `brushwork_strokes.wgsl` draws (no glow or AA):
    /// its depth-shrunk radius about a rest dab along its painted angle, or, once moving, about
    /// its ribbon with the shader's capped half length. Instances are searched in reverse draw order and the topmost one that covers the
    /// point wins; strokes with a zero alpha byte are skipped, so a gap or a hidden stroke in an
    /// upper layer lets a lower layer be hit. Failing any cover, the stroke nearest outside its
    /// footprint within `tolerance` px (clamped to [`BRUSHWORK_MAX_PICK_TOLERANCE_PX`]) wins, the
    /// topmost on a tie. `None` when nothing is that close or the point is not finite.
    pub fn pick_entity(&self, x: f32, y: f32, tolerance: f32) -> Option<usize> {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(0.0, BRUSHWORK_MAX_PICK_TOLERANCE_PX)
        } else {
            0.0
        };
        let [_, _, _, _, smaller, dark_from, dark_over, _] = self.params_f32;
        let dark_over = dark_over.max(0.05);
        let mut best: Option<(f32, usize)> = None;
        for range in self.entity_ranges.iter().rev() {
            let first = range.first as usize;
            let end = first + range.count as usize;
            for k in (first..end).rev() {
                let off = k * BRUSHWORK_INSTANCE_STRIDE_BYTES;
                let Some(c) = self.instance_bytes.get(off..off + BRUSHWORK_INSTANCE_STRIDE_BYTES) else {
                    continue;
                };
                if c[27] == 0 {
                    continue;
                }
                let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
                // The core capsule of `brushwork_strokes.wgsl` (no glow / AA pad).
                let radius = depth_radius(f(16), f(20), smaller, dark_from, dark_over);
                let (p0x, p0y, p1x, p1y) = (f(0), f(4), f(8), f(12));
                let (sx, sy) = (p1x - p0x, p1y - p0y);
                let seg_len = sx.hypot(sy);
                let mut bend = 0.0_f32;
                let (cx, cy, half, dx, dy) = if seg_len >= 0.35 {
                    let half = (seg_len * 0.5 + radius * 0.2).min(radius * 4.5);
                    bend = ((f32::from(c[29]) - 128.0) / 127.0).clamp(-1.0, 1.0) * radius;
                    ((p0x + p1x) * 0.5, (p0y + p1y) * 0.5, half, sx / seg_len, sy / seg_len)
                } else {
                    let half = radius * (0.28 + f32::from(c[28]) / 255.0 * 1.05);
                    // Cheap reject before the trig of the rest orientation.
                    let reach = half + radius + tolerance;
                    if (x - p1x).powi(2) + (y - p1y).powi(2) > reach * reach {
                        continue;
                    }
                    let (s, k) = (f32::from(c[29]) / 255.0 * PI).sin_cos();
                    (p1x, p1y, half, k, s)
                };
                let gap = if bend == 0.0 {
                    segment_distance_sq(x, y, cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half)
                        .sqrt()
                        - radius
                } else {
                    // The shader's bent core: in the stroke's frame (x along `dir`, y along its
                    // left normal), the tail half falls off by `bend * u^2`.
                    let (ox, oy) = (x - cx, y - cy);
                    let local_x = ox * dx + oy * dy;
                    let local_y = -ox * dy + oy * dx;
                    let qx = (local_x.abs() - half).max(0.0);
                    let u = (0.5 - local_x / seg_len.max(0.35)).clamp(0.0, 1.0);
                    let qy = local_y - bend * u * u;
                    qx.hypot(qy) - radius
                };
                if gap <= 0.0 {
                    return Some(range.entity_index as usize);
                }
                if gap <= tolerance && best.is_none_or(|(g, _)| gap < g) {
                    best = Some((gap, range.entity_index as usize));
                }
            }
        }
        best.map(|(_, idx)| idx)
    }

    /// Applies a reversible temporary override to `entity_index` without mutating authored scenes.
    ///
    /// A changed override forgets that entity's previous stroke places (and only that entity's), so
    /// the next frame sets its strokes down whole instead of ribboning them across the edit.
    pub fn set_entity_override(
        &mut self,
        entity_index: usize,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        let Some(&before) = self.entity_overrides.get(entity_index) else {
            return false;
        };
        let next = BrushworkEntityOverride {
            active: true,
            scale_mul: if scale_mul.is_finite() {
                scale_mul.clamp(0.05, 8.0)
            } else {
                1.0
            },
            alpha_mul: if alpha_mul.is_finite() {
                alpha_mul.clamp(0.0, 2.0)
            } else {
                1.0
            },
            offset_x: if offset_x.is_finite() { offset_x } else { 0.0 },
            offset_y: if offset_y.is_finite() { offset_y } else { 0.0 },
        };
        self.entity_overrides[entity_index] = next;
        if next != before {
            self.forget_entity_trails(entity_index);
        }
        true
    }

    /// [`Self::set_entity_override`] for the entity with stable book id `id`; `false` if unknown.
    pub fn set_entity_override_by_id(
        &mut self,
        id: &str,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        match self.entity_index_of(id) {
            Some(idx) => self.set_entity_override(idx, scale_mul, alpha_mul, offset_x, offset_y),
            None => false,
        }
    }

    /// Live preview of one swirl's speed and dab width: scene `scene` → its hold keyed `id` → that
    /// hold's form → the swirl at original `arrows[arrow_index]`. Only a swirl whose Arrow says a
    /// single-value `size` opts in. `time` is the engine moment; the eddy keeps the turn it has
    /// reached there, so speed edits (zero and reversal included) never jump. Forms are shared, so
    /// every scene holding the same form sees the preview. The authored book is never touched.
    /// Returns `false`, changing nothing, for any unknown target or non-finite / non-positive
    /// width, non-finite speed or non-finite / negative time.
    pub fn set_swirl(&mut self, scene: usize, id: &str, arrow_index: usize, speed: f64, width: f64, time: f64) -> bool {
        if !(speed.is_finite() && width.is_finite() && width > 0.0 && time.is_finite() && time >= 0.0) {
            return false;
        }
        let (speed, width, time) = (speed as f32, width as f32, time as f32);
        if !(speed.is_finite() && width.is_finite() && width > 0.0 && time.is_finite()) {
            return false;
        }
        let Some(sc) = self.scenes.get(scene) else { return false };
        let Some(hold) = sc.holds.iter().find(|h| self.entities.get(h.entity_idx).is_some_and(|e| e.id == id)) else {
            return false;
        };
        let (e_idx, f_idx) = (hold.entity_idx, hold.form_idx);
        let Some(form) = self.entities.get_mut(e_idx).and_then(|e| e.forms.get_mut(f_idx)) else {
            return false;
        };
        let guide = form.streams.as_mut().and_then(|s| s.guides.iter_mut().find(|g| g.previewable(arrow_index)));
        match guide {
            Some(g) => {
                g.preview(speed, width, f64::from(time));
                true
            }
            None => false,
        }
    }

    /// Clears a temporary override for `entity_index`, restoring authored scene values immediately.
    pub fn clear_entity_override(&mut self, entity_index: usize) -> bool {
        let Some(slot) = self.entity_overrides.get_mut(entity_index) else {
            return false;
        };
        let was_set = *slot != BrushworkEntityOverride::default();
        *slot = BrushworkEntityOverride::default();
        if was_set {
            self.forget_entity_trails(entity_index);
        }
        true
    }

    /// Clears all active temporary entity overrides.
    pub fn clear_all_entity_overrides(&mut self) {
        for idx in 0..self.entity_overrides.len() {
            self.clear_entity_override(idx);
        }
    }

    /// Forgets the previous stroke places of every form of `entity_index` (slots are per entity).
    fn forget_entity_trails(&mut self, entity_index: usize) {
        let Some(ent) = self.entities.get(entity_index) else { return };
        for form in &ent.forms {
            if let Some(slot) = form.prev_slot_idx {
                self.prev_slots[slot].forget();
            }
        }
    }

    /// Scene names declared by the loaded Brushwork book, in order.
    pub fn scene_names(&self) -> Vec<&str> {
        self.scenes.iter().map(|s| s.name.as_str()).collect()
    }

    /// Total painted brushstrokes across all loaded paintings.
    pub fn total_painting_dots(&self) -> usize {
        self.paintings.iter().map(|p| p.count).sum()
    }

    /// Latest 32-byte-per-instance brushstroke vertex buffer generated by [`Self::step`].
    pub fn instance_bytes(&self) -> &[u8] {
        &self.instance_bytes
    }

    /// Latest instance count generated by [`Self::step`].
    pub fn instance_count(&self) -> usize {
        self.instance_count
    }

    /// Latest `BrushworkParams` uniform block (`8 x f32` = 32 bytes).
    pub fn params_f32(&self) -> &[f32; BRUSHWORK_PARAMS_F32_COUNT] {
        &self.params_f32
    }

    /// Active scene index after the latest [`Self::step`].
    pub fn active_scene_index(&self) -> usize {
        self.active_scene_index
    }

    /// Active scene name after the latest [`Self::step`].
    pub fn active_scene_name(&self) -> &str {
        self.scenes
            .get(self.active_scene_index)
            .map(|s| s.name.as_str())
            .unwrap_or("")
    }

    /// Updates interactive pointer / touch wind-wake coordinates in normalized `[0..1]` viewport space.
    ///
    /// - `active = true`: cursor is hovering or touch is on the canvas (parts strokes gently)
    /// - `down = true`: primary button pressed or touch dragging (stronger wake & directional gust)
    /// - `active = false`: pointer exited or touch lifted (wake decays smoothly back to rest)
    pub fn set_pointer(&mut self, x: f64, y: f64, active: bool, down: bool) {
        if x.is_finite() && y.is_finite() {
            let nx = (x as f32).clamp(0.0, 1.0);
            let ny = (y as f32).clamp(0.0, 1.0);
            if !self.pointer_active && active {
                self.pointer_prev_x = nx;
                self.pointer_prev_y = ny;
                self.pointer_vx = 0.0;
                self.pointer_vy = 0.0;
            }
            self.pointer_x = nx;
            self.pointer_y = ny;
        }
        self.pointer_active = active;
        self.pointer_down = active && down;
    }

    /// Sets the live scene-transition preview (`original`, `wind`, `swirl`, `loops`, `dissolve`,
    /// or one of the fluid winds `starry`, `vortices`, `tide`, `trade`, `gather`, `still`).
    /// `strength` is clamped to `0..=2`, `fade` to `0..=1`. An unknown mode or a non-finite
    /// number is refused (`false`) and changes nothing. A real change forgets every trail so no
    /// stale stretched ribbon is drawn from the old route. Allocation-free; a fluid wind's routes
    /// are baked here, once per mode and seed.
    ///
    /// `paperclip` instead hands every direct passage ([`Self::step_between`] and named
    /// `scene_id` navigation) to the book's authored styles (`Book.change` / `Scene.change`
    /// presets and per-hold `transition`s), with `strength` and `seed` scaling and seeding their
    /// routes; storyboard seeks keep the historic morph. Any other mode is an explicit preview that
    /// overrides the authored styles everywhere.
    pub fn set_transition(&mut self, mode: &str, strength: f64, fade: f64, seed: u32) -> bool {
        if mode == "paperclip" {
            let Some(next) = TransitionSettings::parse("original", strength, fade, seed) else {
                return false;
            };
            let tuned = self.passages.tune(next.strength, next.fade, seed);
            if tuned || self.choice != Choice::Authored || self.transition != TransitionSettings::default() {
                self.choice = Choice::Authored;
                self.transition = TransitionSettings::default();
                self.forget_all_trails();
            }
            return true;
        }
        let Some(next) = TransitionSettings::parse(mode, strength, fade, seed) else {
            return false;
        };
        let was_authored = self.choice == Choice::Authored;
        self.choice = Choice::Explicit;
        if next != self.transition || was_authored {
            self.transition = next;
            self.wind.bake(&next);
            self.forget_all_trails();
        }
        true
    }

    fn forget_all_trails(&mut self) {
        for slot in &mut self.prev_slots {
            slot.forget();
        }
    }

    /// Seconds the direct passage `from` → `to` lasts under the authored styles: the destination's
    /// (else the book's) change preset `duration` (default 4), or longer when a hold's own
    /// `delay + duration` outlasts it. Indices past the last scene are clamped.
    pub fn transition_duration(&self, from: usize, to: usize) -> f64 {
        let last = self.scenes.len().saturating_sub(1);
        let (from, to) = (from.min(last), to.min(last));
        // The live route's seconds are cached when the route is entered.
        if self.route == Some((from, to)) {
            return f64::from(self.route_secs);
        }
        f64::from(self.passage_secs(from, to))
    }

    /// Whether a shared hold changes between two distinct, valid paintings of its entity.
    fn distinct_paintings(&self, e_idx: usize, a: &SceneHold, b: &SceneHold) -> bool {
        let forms = &self.entities[e_idx].forms;
        match (forms[a.form_idx].painting_idx, forms[b.form_idx].painting_idx) {
            (Some(pa), Some(pb)) => pa != pb,
            _ => false,
        }
    }

    fn passage_secs(&self, from: usize, to: usize) -> f32 {
        let (Some(a), Some(b)) = (self.scenes.get(from), self.scenes.get(to)) else {
            return passage::DEFAULT_SECONDS;
        };
        let base = self.passages.preset(b.change).seconds();
        let held = |holds: &[SceneHold], e: usize| holds.iter().any(|h| h.entity_idx == e);
        let mut secs = base;
        for h in &b.holds {
            let phase = Phase::of(held(&a.holds, h.entity_idx), true);
            secs = secs.max(h.rules[passage::slot(phase)].map_or(base, |r| r.span(base)));
        }
        for h in a.holds.iter().filter(|h| !held(&b.holds, h.entity_idx)) {
            secs = secs.max(h.rules[passage::slot(Phase::Exit)].map_or(base, |r| r.span(base)));
        }
        secs
    }

    /// Evaluates one frame straight from scene `from` to scene `to` at directed `progress`
    /// (`0` is `from`, `1` is `to`), never through the scenes numbered between them. Shared holds
    /// glide (or morph), source-only holds exit and destination-only holds enter, through the same
    /// renderer, flight history and wind as [`Self::step`]. Unless an explicit
    /// [`Self::set_transition`] preview is set, the book's authored styles move each hold, with
    /// `progress` running over [`Self::transition_duration`]. A new pair forgets every trail.
    /// Out-of-range scenes are clamped and a non-finite progress is `0`. Zero heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn step_between(
        &mut self,
        time_secs: f64,
        dt_secs: f64,
        width_px: f64,
        height_px: f64,
        from: usize,
        to: usize,
        progress: f64,
        calm: bool,
    ) -> BrushworkStepSummary {
        self.frame(time_secs, dt_secs, width_px, height_px, calm, Target::Between { from, to, progress })
    }

    /// The current live transition settings.
    pub fn transition(&self) -> &TransitionSettings {
        &self.transition
    }

    /// Evaluates one frame into the reusable internal 32-byte brushstroke buffer & params block.
    ///
    /// `storyboard` seeks the scene line (`0..1`). A newly named `scene_id` is reached by a direct
    /// passage from the scene on show (see [`Self::step_between`]), run over its authored duration
    /// when the book authors passages (or after `set_transition("paperclip", ..)`), else eased by
    /// `dt`.
    ///
    /// Strictly zero heap allocations per call.
    pub fn step(
        &mut self,
        time: f64,
        dt: f64,
        width: f64,
        height: f64,
        scene_id: Option<&str>,
        storyboard: Option<f64>,
        calm: bool,
    ) -> BrushworkStepSummary {
        self.frame(time, dt, width, height, calm, Target::Legacy { scene_id, storyboard })
    }

    /// Advances named navigation toward `target_scene_index`, straight from the scene on show.
    fn navigate(&mut self, dt: f64) -> Pair {
        let last = self.scenes.len() - 1;
        let target = self.target_scene_index.min(last);
        let nav = match self.nav {
            Some((from, to, p)) if to == target => Some((from, to, p)),
            // Turning back runs the same pair the other way from where it is.
            Some((from, to, p)) if from == target => Some((to, from, 1.0 - p)),
            Some((from, to, p)) => Some((if p >= 0.5 { to } else { from }, target, 0.0)),
            None => {
                let pos = if self.current_scene_pos.is_finite() {
                    self.current_scene_pos.clamp(0.0, last as f32)
                } else {
                    target as f32
                };
                let lo = pos.floor() as usize;
                let hi = (lo + 1).min(last);
                let frac = pos - lo as f32;
                if frac < 0.002 {
                    Some((lo, target, 0.0))
                } else if frac > 0.998 {
                    Some((hi, target, 0.0))
                } else if target == lo {
                    Some((hi, lo, 1.0 - frac))
                } else if target == hi {
                    Some((lo, hi, frac))
                } else {
                    Some(((pos.round() as usize).min(last), target, 0.0))
                }
            }
        };
        self.nav = nav.filter(|&(from, to, _)| from != to);
        let authored = self.choice == Choice::Authored;
        let settled = |eng: &mut Self, at: usize| {
            eng.nav = None;
            eng.current_scene_pos = at as f32;
            Pair { a: at, b: (at + 1).min(last), raw: 0.0, at: at as f32, route: None, authored: false }
        };
        let Some((from, to, p)) = self.nav else {
            return settled(self, target);
        };
        if 1.0 - p < 0.002 {
            return settled(self, to);
        }
        let p = if authored {
            let secs = if self.route == Some((from, to)) { self.route_secs } else { self.passage_secs(from, to) };
            let dt = if dt.is_finite() { dt.max(0.0) as f32 } else { 0.0 };
            if secs > 0.0 { (p + dt / secs).min(1.0) } else { 1.0 }
        } else {
            let rate = ((dt as f32).max(0.001) * 3.5).min(1.0);
            p + (1.0 - p) * rate
        };
        self.nav = Some((from, to, p));
        Pair { a: from, b: to, raw: p, at: p, route: Some((from, to)), authored }
    }

    fn frame(&mut self, time: f64, dt: f64, width: f64, height: f64, calm: bool, target: Target<'_>) -> BrushworkStepSummary {
        let w = (width as f32).max(1.0);
        let h = (height as f32).max(1.0);
        let dt_f = (dt as f32).clamp(0.001, 0.05);
        // Bones keep the moment in f64 so their round stays exact over long sessions.
        let moment = if calm { time * 0.25 } else { time };
        let t = moment as f32;

        // Update spring-smoothed pointer wind-wake velocity & energy.
        if self.pointer_active {
            let inst_vx = ((self.pointer_x - self.pointer_prev_x) / dt_f).clamp(-4.0, 4.0);
            let inst_vy = ((self.pointer_y - self.pointer_prev_y) / dt_f).clamp(-4.0, 4.0);
            let vel_lerp = (dt_f * 14.0).min(1.0);
            self.pointer_vx = mix(self.pointer_vx, inst_vx, vel_lerp);
            self.pointer_vy = mix(self.pointer_vy, inst_vy, vel_lerp);
            let speed = self.pointer_vx.hypot(self.pointer_vy);
            let target_energy = if self.pointer_down {
                1.45
            } else {
                (0.65 + speed * 0.45).min(1.15)
            };
            let rate = if target_energy > self.pointer_energy {
                (dt_f * 11.0).min(1.0)
            } else {
                (dt_f * 4.5).min(1.0)
            };
            self.pointer_energy = mix(self.pointer_energy, target_energy, rate);
        } else {
            let decay = (1.0 - dt_f * 5.0).max(0.0);
            self.pointer_vx *= decay;
            self.pointer_vy *= decay;
            self.pointer_energy *= (1.0 - dt_f * 3.0).max(0.0);
            if self.pointer_energy < 0.002 {
                self.pointer_energy = 0.0;
            }
        }
        self.pointer_prev_x = self.pointer_x;
        self.pointer_prev_y = self.pointer_y;

        self.instance_bytes.clear();
        self.instance_count = 0;
        self.entity_ranges.clear();
        for (idx, b) in self.entity_bounds.iter_mut().enumerate() {
            *b = BrushworkEntityBounds {
                entity_index: idx as u32,
                visible: 0,
                min_x: 0.0,
                min_y: 0.0,
                max_x: 0.0,
                max_y: 0.0,
                depth: 0.0,
                presence: 0.0,
            };
        }

        if self.scenes.is_empty() {
            self.params_f32 = pack_params(self.default_ground);
            self.active_scene_index = 0;
            return BrushworkStepSummary {
                instance_count: 0,
                scene_index: 0,
            };
        }

        // Resolve the pair this frame draws: a `storyboard` [0..1] seek along the scene line, named
        // `scene_id` navigation, or a direct `step_between` pair (zero alloc).
        let last_idx = self.scenes.len() - 1;
        let pair = match target {
            Target::Legacy { storyboard: Some(sb), .. } => {
                self.nav = None;
                let pos = if self.scenes.len() > 1 {
                    (sb as f32).clamp(0.0, 1.0) * (self.scenes.len() - 1) as f32
                } else {
                    0.0
                };
                self.current_scene_pos = pos;
                let a = (pos.floor() as isize).clamp(0, last_idx as isize) as usize;
                let raw = (pos - a as f32).clamp(0.0, 1.0);
                Pair { a, b: (a + 1).min(last_idx), raw, at: pos, route: None, authored: false }
            }
            Target::Legacy { scene_id, storyboard: None } => {
                if let Some(sid) = scene_id {
                    if let Some(idx) = self.scenes.iter().position(|s| s.name == sid) {
                        if self.last_scene_index != Some(idx) {
                            self.last_scene_index = Some(idx);
                            self.target_scene_index = idx;
                        }
                    }
                }
                self.navigate(dt)
            }
            Target::Between { from, to, progress } => {
                let (from, to) = (from.min(last_idx), to.min(last_idx));
                let p = if progress.is_finite() { (progress as f32).clamp(0.0, 1.0) } else { 0.0 };
                // Where this leaves the board, so a later named step starts from what is on show.
                let shown = if p >= 0.5 { to } else { from };
                self.nav = None;
                self.current_scene_pos = shown as f32;
                self.target_scene_index = shown;
                self.last_scene_index = None;
                let authored = self.choice != Choice::Explicit;
                if from == to {
                    Pair { a: from, b: (from + 1).min(last_idx), raw: 0.0, at: 0.0, route: Some((from, to)), authored: false }
                } else {
                    Pair { a: from, b: to, raw: p, at: p, route: Some((from, to)), authored }
                }
            }
        };
        if pair.route != self.route {
            self.route = pair.route;
            if let Some((from, to)) = pair.route {
                self.route_secs = self.passage_secs(from, to);
            }
            self.forget_all_trails();
        }
        let (idx_a, idx_b, raw_blend, scene_float) = (pair.a, pair.b, pair.raw, pair.at);
        // Authored passage clock: seconds into the passage and its preset (only `idx_b`'s change).
        let clock: Option<(f32, Rule)> =
            pair.authored.then(|| (raw_blend * self.route_secs, self.passages.preset(self.scenes[idx_b].change)));
        // The scene-wide blend (ground, the scene on show, budget): the preset's own timing.
        let scene_raw = clock.map_or(raw_blend, |(t, base)| base.local(t, base.seconds()));
        let blend = scene_raw * scene_raw * (3.0 - 2.0 * scene_raw);

        let ground = {
            let sa = &self.scenes[idx_a];
            let sb = &self.scenes[idx_b];
            [
                mix(sa.ground_rgb[0], sb.ground_rgb[0], blend),
                mix(sa.ground_rgb[1], sb.ground_rgb[1], blend),
                mix(sa.ground_rgb[2], sb.ground_rgb[2], blend),
            ]
        };

        // Populate pre-allocated dense hold lookup tables (zero allocations).
        self.scratch_hold_a.fill(None);
        self.scratch_hold_b.fill(None);
        self.scratch_ordered.clear();

        let holds_a = &self.scenes[idx_a].holds;
        let holds_b = &self.scenes[idx_b].holds;

        for (hi, hold) in holds_a.iter().enumerate() {
            self.scratch_hold_a[hold.entity_idx] = Some(hi);
            self.scratch_ordered.push(hold.entity_idx);
        }
        for (hi, hold) in holds_b.iter().enumerate() {
            self.scratch_hold_b[hold.entity_idx] = Some(hi);
            if self.scratch_hold_a[hold.entity_idx].is_none() {
                self.scratch_ordered.push(hold.entity_idx);
            }
        }

        // Purely generic painter's sort over active union of holds (zero allocations).
        let hold_a_ref = &self.scratch_hold_a;
        let hold_b_ref = &self.scratch_hold_b;
        self.scratch_ordered.sort_by(|&ea, &eb| {
            let ha = hold_a_ref[ea]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[ea].map(|i| holds_b[i]));
            let hb = hold_a_ref[eb]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[eb].map(|i| holds_b[i]));
            match (ha, hb) {
                (Some(a), Some(b)) => compare_holds(&a, &b),
                _ => ea.cmp(&eb),
            }
        });

        // A direct passage (not the explicit `original` preview) crossfades a shared key between
        // two distinct paintings in place: both drawn on one placement, neither dispersed.
        let paired_route =
            pair.route.is_some() && !(clock.is_none() && self.transition.mode == TransitionMode::Original);

        // Estimate total candidate dots for balanced downsampling if a scene exceeds `max_instances`.
        let mut total_dots = 0usize;
        for &e_idx in &self.scratch_ordered {
            let ha = self.scratch_hold_a[e_idx].map(|i| holds_a[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| holds_b[i]);
            if let (true, Some(a), Some(b)) = (paired_route, ha, hb) {
                if self.distinct_paintings(e_idx, &a, &b) {
                    for f in [a.form_idx, b.form_idx] {
                        if let Some(p_idx) = self.entities[e_idx].forms[f].painting_idx {
                            total_dots += self.paintings[p_idx].count;
                        }
                    }
                    continue;
                }
            }
            let form_idx = if blend >= 0.5 {
                hb.or(ha).map(|h| h.form_idx)
            } else {
                ha.or(hb).map(|h| h.form_idx)
            };
            if let Some(f_idx) = form_idx {
                if let Some(p_idx) = self.entities[e_idx].forms[f_idx].painting_idx {
                    total_dots += self.paintings[p_idx].count;
                }
            }
        }
        let stride_step = ((total_dots as f64 / self.max_instances as f64).ceil() as usize).max(1);

        let unit = w.min(h * (4.0 / 3.0));
        let cx = w * 0.5;
        let cy = h * 0.5;
        let base_radius = (unit / 260.0).max(1.6);
        let max_ribbon_sq = (unit * 0.08) * (unit * 0.08);
        let wake_active = self.pointer_energy > 0.003;
        let ptr_px = self.pointer_x * w;
        let ptr_py = self.pointer_y * h;
        let wake_radius = unit * if self.pointer_down { 0.24 } else { 0.17 };
        let wake_r2 = wake_radius * wake_radius;
        let wake_vel_px = self.pointer_vx * w * 0.032;
        let wake_vel_py = self.pointer_vy * h * 0.032;
        let stroke_frame = self.stroke_controls.at(moment);
        let stroke_px = unit / 960.0;

        let ordered_len = self.scratch_ordered.len();
        // Each key takes one pass, or two back to back when paired (source then destination
        // form): one owner, one contiguous range, one union box. No allocation.
        let mut pair_emitted = false;
        for (oi, pass) in (0..ordered_len).flat_map(|oi| [(oi, 0u8), (oi, 1u8)]) {
            let e_idx = self.scratch_ordered[oi];
            let ha = self.scratch_hold_a[e_idx].map(|i| self.scenes[idx_a].holds[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| self.scenes[idx_b].holds[i]);
            let paired = match (ha, hb) {
                (Some(a), Some(b)) => paired_route && self.distinct_paintings(e_idx, &a, &b),
                _ => false,
            };
            if pass == 1 && !paired {
                continue;
            }
            if pass == 0 {
                pair_emitted = false;
            }

            // This hold's own progress, transition and wind. Authored: its phase's rule (source
            // exit, destination enter, destination change), else the passage preset, on the
            // passage clock; a hold that stays on its painting keeps gliding even when told to cut.
            // Otherwise the one live transition moves every hold on the shared progress.
            let (raw_blend, tr, wind) = match clock {
                Some((t, base)) => {
                    let phase = Phase::of(ha.is_some(), hb.is_some());
                    let owner = if phase == Phase::Exit { ha } else { hb };
                    let rule = owner.and_then(|h| h.rules[passage::slot(phase)]).unwrap_or(base);
                    let same_paint = matches!((ha, hb), (Some(a), Some(b))
                        if self.entities[e_idx].forms[a.form_idx].painting_idx
                            == self.entities[e_idx].forms[b.form_idx].painting_idx);
                    let raw = if rule.cut && same_paint {
                        base.local(t, base.seconds())
                    } else {
                        rule.local(t, base.seconds())
                    };
                    (raw, self.passages.settings(&rule), self.passages.field(rule.mode).unwrap_or(&self.wind))
                }
                None => (raw_blend, self.transition, &self.wind),
            };
            let blend = raw_blend * raw_blend * (3.0 - 2.0 * raw_blend);

            let (mut presence, mut at_x, mut at_y, mut size, mut depth, form_idx, morph_arc, travel_sign) = match (ha, hb) {
                // Paired: each painting on the one gliding placement, weighted by its own side.
                (Some(a), Some(b)) if paired => (
                    if pass == 0 { a.alpha * (1.0 - blend) } else { b.alpha * blend },
                    mix(a.at_x, b.at_x, blend),
                    mix(a.at_y, b.at_y, blend),
                    mix(a.size, b.size, blend),
                    mix(a.depth, b.depth, blend),
                    if pass == 0 { a.form_idx } else { b.form_idx },
                    0.0,
                    1.0,
                ),
                (Some(a), Some(b)) => (
                    mix(a.alpha, b.alpha, blend),
                    mix(a.at_x, b.at_x, blend),
                    mix(a.at_y, b.at_y, blend),
                    mix(a.size, b.size, blend),
                    mix(a.depth, b.depth, blend),
                    if blend >= 0.5 { b.form_idx } else { a.form_idx },
                    // Two forms of one painting (e.g. a layer's `main` and `still`) are the same
                    // strokes: they cross-fade in place instead of dispersing into the wind.
                    if a.form_idx != b.form_idx
                        && self.entities[e_idx].forms[a.form_idx].painting_idx
                            != self.entities[e_idx].forms[b.form_idx].painting_idx
                    {
                        (blend * PI).sin()
                    } else {
                        0.0
                    },
                    // The old form leaves downstream, the new one arrives from upstream.
                    if blend >= 0.5 { -1.0 } else { 1.0 },
                ),
                (Some(a), None) => (
                    a.alpha * (1.0 - blend),
                    a.at_x,
                    a.at_y,
                    a.size,
                    a.depth,
                    a.form_idx,
                    blend,
                    1.0,
                ),
                (None, Some(b)) => (
                    b.alpha * blend,
                    b.at_x,
                    b.at_y,
                    b.size,
                    b.depth,
                    b.form_idx,
                    1.0 - blend,
                    -1.0,
                ),
                (None, None) => continue,
            };

            // Signed travel of changing paint; zero for paint that stays the same painting.
            let travel: f32 = travel_sign * morph_arc;
            let routed = morph_arc > 0.001
                && !matches!(tr.mode, TransitionMode::Original | TransitionMode::Dissolve);
            // A driving fluid wind gives each changing dot its own ink (and `tr.dim`) from its own
            // flight, so paint fades while still moving instead of parking under a global
            // crossfade. One-sided paint then keeps its authored alpha in flight; at the exact
            // endpoints it keeps the crossfade's zero, so all-hidden paint is not drawn.
            let field_ink = routed && tr.mode.is_field() && wind.drives(&tr);
            if field_ink {
                if blend > 0.0 && blend < 1.0 {
                    match (ha, hb) {
                        (Some(a), None) => presence = a.alpha,
                        (None, Some(b)) => presence = b.alpha,
                        _ => {}
                    }
                }
            } else if morph_arc > 0.001 {
                presence *= tr.dim(morph_arc);
            }

            let ov = self.entity_overrides[e_idx];
            if ov.active {
                size *= ov.scale_mul;
                presence = (presence * ov.alpha_mul).clamp(0.0, 1.0);
                at_x += ov.offset_x;
                at_y += ov.offset_y;
            }

            // Hold effects (`move`, `duration`, `returns: true`): the whole thing glides to and fro
            // about where it stands, mixed across a scene change like every other hold field.
            let swayed_by = match (ha, hb) {
                (Some(a), Some(b)) if a.is_moving() || b.is_moving() => {
                    let (sa, sb) = (a.swayed(moment), b.swayed(moment));
                    [mix(sa[0], sb[0], blend), mix(sa[1], sb[1], blend), mix(sa[2], sb[2], blend)]
                }
                (Some(h), None) | (None, Some(h)) if h.is_moving() => h.swayed(moment),
                _ => [0.0; 3],
            };
            let hold_moves = ha.is_some_and(|h| h.is_moving()) || hb.is_some_and(|h| h.is_moving());
            at_x += swayed_by[0];
            at_y += swayed_by[1];
            depth += swayed_by[2];

            // Multiplane layer motion (the matched web `Backplate`): opacity, parallax offset here,
            // and drift / sway per stroke below. One trig pass per entity per frame.
            let layer: Option<LayerFrame> = self.entities[e_idx].layer_motion.as_ref().map(|m| m.at(t));
            if let Some(frame) = &layer {
                presence *= frame.opacity;
                at_x += frame.offset[0];
                at_y += frame.offset[1];
            }
            // A layer or actor that moves as one piece: its strokes never ribbon across gaps.
            // Routed transition paint too: a replay or seek never stretches a stale trail.
            let cohesive = layer.is_some() || hold_moves || routed;
            // Flight: a real continuous change in a live (not Original / Dissolve, non-zero)
            // transition, for paint that travels or a shared hold gliding to a new place or size.
            // Settled frames and paint that simply continues are left alone.
            let glide = matches!((ha, hb), (Some(a), Some(b)) if morph_arc <= 0.001
                && ((a.at_x - b.at_x).abs() > 1e-4
                    || (a.at_y - b.at_y).abs() > 1e-4
                    || (a.size - b.size).abs() > 1e-4));
            let in_flight = tr.strength > 0.0
                && !matches!(tr.mode, TransitionMode::Original | TransitionMode::Dissolve)
                && raw_blend > 0.0
                && raw_blend < 1.0
                && (routed || glide);

            if presence <= 0.008 {
                // A pulsed-off layer forgets where its strokes were, so it never ribbons back in.
                if layer.is_some() {
                    if let Some(slot) = self.entities[e_idx].forms[form_idx].prev_slot_idx {
                        self.prev_slots[slot].forget();
                    }
                }
                continue;
            }
            // Bones: each chain's joints at this moment, once per entity (not per dot).
            for sw in &mut self.entities[e_idx].forms[form_idx].swings {
                if let Some(chain) = sw.chain.as_mut() {
                    chain.bones_at(moment);
                }
            }
            let ent = &self.entities[e_idx];
            let form = &ent.forms[form_idx];
            let Some(p_idx) = form.painting_idx else { continue };
            let Some(slot_idx) = form.prev_slot_idx else { continue };
            let cloud = &self.paintings[p_idx];
            // The recolour of the hold whose form is drawn (the same pick as `form_idx`).
            let palette_idx = match (ha, hb) {
                (Some(a), Some(b)) if paired => {
                    if pass == 0 {
                        a.palette
                    } else {
                        b.palette
                    }
                }
                (Some(a), Some(b)) => {
                    if blend >= 0.5 {
                        b.palette
                    } else {
                        a.palette
                    }
                }
                (Some(a), None) => a.palette,
                (None, Some(b)) => b.palette,
                (None, None) => None,
            };
            let recolour = palette_idx.map(|k| self.palettes[k].as_slice());
            // Static hold turn, mixed entry by entry across a scene change (an unturned side is
            // the identity); `None` when neither side turns, so those bytes stay as they were.
            const UNTURNED: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            let turn: Option<[f32; 9]> = match (ha.and_then(|h| h.turn), hb.and_then(|h| h.turn)) {
                (None, None) => None,
                (ta, tb) => {
                    let (ta, tb) = (ta.unwrap_or(UNTURNED), tb.unwrap_or(UNTURNED));
                    match (ha.is_some(), hb.is_some()) {
                        (true, true) => Some(std::array::from_fn(|n| mix(ta[n], tb[n], blend))),
                        (true, false) => Some(ta),
                        _ => Some(tb),
                    }
                }
            };

            let whole_swing = form.swings.iter().find(|s| s.part_index < 0);
            let whole_angle = whole_swing
                .map(|sw| (t * (2.0 * PI / sw.duration) + sw.phase).sin() * sw.angle)
                .unwrap_or(0.0);
            let cos_whole = whole_angle.cos();
            let sin_whole = whole_angle.sin();

            let sampled_count = (cloud.count + stride_step - 1) / stride_step;
            let prev_slot = &mut self.prev_slots[slot_idx];
            let had_prev = prev_slot.valid_len == sampled_count;
            let flight_frame = prev_slot.flight.begin(sampled_count, stride_step, time, scene_float);

            let dot_radius_base = base_radius
                * (0.85 + form.brush_scale * 1.15).clamp(0.85, 2.4)
                * size.max(0.01).sqrt().clamp(0.65, 1.5);

            let mut ent_min_x = f32::INFINITY;
            let mut ent_min_y = f32::INFINITY;
            let mut ent_max_x = f32::NEG_INFINITY;
            let mut ent_max_y = f32::NEG_INFINITY;
            let mut ent_emitted = false;
            let first_instance = self.instance_count;

            let mut sample_idx = 0usize;
            let mut i = 0usize;
            while i < cloud.count && self.instance_count < self.max_instances {
                // An authored stroke says its own head, tail, size, depth and ink; its head then
                // goes the same way as any dot's.
                let mark = cloud.strokes.as_ref().map(|s| s.mark(i, &stroke_frame));
                let [mut lx, mut ly] = match &mark {
                    Some(m) => m.head,
                    None => [cloud.ux[i], cloud.uy[i]],
                };
                // Where the dot sits in its own painting (a fluid wind peels along it).
                let local = [lx, ly];

                // 0. Flow along a full-width guide (`arrows` path): the dot keeps its painted
                //    height above the curve and goes its own steady pace along it, wrapping at the
                //    ends. `flow_dir` is the way it goes, carried through the turns below.
                //    An ordinary dot seated on a local stream (a swirl's spiral or a limited-reach
                //    path) goes along that instead, fading at its open ends, at a swirl's width.
                let mut flow_dir: Option<[f32; 2]> = None;
                // Signed curvature of the guide at the dot (per painting width, along `flow_dir`),
                // carried through the same turns so a long stroke bends with its guide.
                let mut flow_k = 0.0_f32;
                let mut stream_alpha = 1.0_f32;
                let mut swirl_width = 1.0_f32;
                // How far (painting widths) a dot on a full-width guide sits from its wrap seam.
                let mut seam_dist: Option<f32> = None;
                let streamed = match (&form.streams, &mark) {
                    (Some(st), None) => st.flow(i, lx, ly, moment, cloud.seed_byte[i]),
                    _ => None,
                };
                if let Some(st) = streamed {
                    [lx, ly] = [st.x, st.y];
                    flow_dir = st.dir;
                    flow_k = st.curvature;
                    stream_alpha = st.alpha;
                    swirl_width = st.width;
                } else if let Some(path) = &form.flow {
                    let pace = 1.0 + PACE_SPREAD * (f32::from(cloud.seed_byte[i]) / 127.5 - 1.0);
                    if let Some(f) = path.flow(lx, ly, moment, pace) {
                        [lx, ly] = [f.x, f.y];
                        flow_dir = Some(f.dir);
                        flow_k = f.curvature;
                        if mark.is_none() {
                            seam_dist = Some(0.5 - f.x.abs());
                        }
                    }
                }

                // 1. Per-part articulated swing (e.g. wingbeats). A boned swing (web `bent`) carries
                //    its dots alone when it is the first swing of their part, as web `carries` picks
                //    one swing per dot; and its hinge carries them out of the painting (`deep`).
                //    Bone-less swings keep the legacy cumulative planar turn.
                let pi = cloud.part[i] as i32;
                let mut deep = 0.0_f32;
                let mut carried = false;
                for sw in &form.swings {
                    if sw.part_index >= 0 && sw.part_index == pi {
                        if let Some(chain) = &sw.chain {
                            if !carried {
                                [lx, ly, deep] = chain.bent(lx, ly);
                            }
                            break;
                        }
                        carried = true;
                        let dx = lx - sw.about_x;
                        let dy = ly - sw.about_y;
                        let dist = dx.hypot(dy);
                        let a = (t * (2.0 * PI / sw.duration) + sw.phase - dist * sw.lag * 4.0)
                            .sin()
                            * sw.angle;
                        let ca = a.cos();
                        let sa = a.sin();
                        lx = sw.about_x + dx * ca - dy * sa;
                        ly = sw.about_y + dx * sa + dy * ca;
                    }
                }

                // 2. Whole-entity swing.
                if let Some(sw) = whole_swing {
                    let dx = lx - sw.about_x;
                    let dy = ly - sw.about_y;
                    lx = sw.about_x + dx * cos_whole - dy * sin_whole;
                    ly = sw.about_y + dx * sin_whole + dy * cos_whole;
                    if let Some([fx, fy]) = flow_dir {
                        flow_dir = Some([fx * cos_whole - fy * sin_whole, fx * sin_whole + fy * cos_whole]);
                    }
                }

                // 2a. Static hold turn about the painting's middle (web `setOf`): across, down and
                //     deep, so a tilted disc foreshortens and its far side goes back.
                if let Some(m) = &turn {
                    let (x0, y0, z0) = (lx, ly, deep);
                    lx = m[0] * x0 + m[1] * y0 + m[2] * z0;
                    ly = m[3] * x0 + m[4] * y0 + m[5] * z0;
                    deep = m[6] * x0 + m[7] * y0 + m[8] * z0;
                    if let Some([fx, fy]) = flow_dir {
                        let (ax, ay) = (m[0] * fx + m[1] * fy, m[3] * fx + m[4] * fy);
                        // A plane curve under the projected 2x2 `A`: k' = k * det(A) / |A t|^3 for
                        // the unit tangent t (here `|f|^3 / |A f|^3` for a not-quite-unit `f`).
                        // Edge-on (the tangent projects to nothing) it is left straight.
                        let det = m[0] * m[4] - m[1] * m[3];
                        let (f_len, a_len) = (fx.hypot(fy), ax.hypot(ay));
                        flow_k = if a_len > 1e-4 * f_len.max(1e-6) && f_len > 1e-6 {
                            let r = f_len / a_len;
                            flow_k * det * r * r * r
                        } else {
                            0.0
                        };
                        flow_dir = Some([ax, ay]);
                    }
                }

                // 2b. Layer drift (wrapping) and ground-anchored sway, on the layer's own painting.
                if let Some(frame) = &layer {
                    [lx, ly] = frame.transform(lx, ly, cloud.aspect);
                }

                // 3. Wrapping drift (`runs`).
                if let Some(ref runs) = form.runs {
                    lx += (t * runs.speed * runs.by_x) % 1.0;
                    if runs.round {
                        if lx < -0.5 {
                            lx += 1.0;
                        }
                        if lx > 0.5 {
                            lx -= 1.0;
                        }
                    }
                    ly += (t * runs.speed * runs.by_y) % cloud.aspect.max(0.01);
                }

                // 6. Painterly wind-stream dispersion during scene morphs.
                let seed_byte = cloud.seed_byte[i];
                let seed_norm = seed_byte as f32 / 255.0;
                if morph_arc > 0.001 && tr.mode == TransitionMode::Original {
                    let stream_angle = seed_norm * 6.283_185_5 + (i % 7) as f32 * 0.45;
                    let swirl_lift = morph_arc * (0.14 + seed_norm * 0.22) * tr.strength;
                    lx += (stream_angle + t * 0.7).cos() * swirl_lift;
                    ly += (stream_angle * 1.3 - t * 0.5).sin() * swirl_lift * 0.65
                        - morph_arc * 0.04;
                }

                let mut px = cx + (at_x + lx * size) * unit;
                let mut py = cy + (at_y + ly * size) * unit;
                // This dot's remaining ink in a driving fluid wind (1 otherwise).
                let mut flight_ink = 1.0_f32;
                if routed {
                    let (sx, sy) = (at_x + lx * size, at_y + ly * size);
                    let [ox, oy] = if tr.mode.is_field() {
                        let (o, ink) = wind.sample(&tr, sx, sy, local, travel, tr.dot_bits(i, seed_byte));
                        if field_ink {
                            flight_ink = ink;
                        }
                        o
                    } else {
                        tr.offset(sx, sy, travel, tr.dot_hash(i, seed_byte))
                    };
                    px += ox * unit;
                    py += oy * unit;
                    // The guide's wrap seam is off screen at rest, but a wind can carry it into
                    // view: fade a dot near the seam, by how far the wind actually displaces it.
                    if let Some(d) = seam_dist {
                        let carried = smoothstep(0.0, 0.04, ox.hypot(oy));
                        let near = smoothstep(0.0, 0.02, d);
                        stream_alpha *= 1.0 - carried * (1.0 - near);
                    }
                }

                // 7. Interactive pointer / touch wind-wake (parts and curls brushstrokes organically).
                if wake_active {
                    let dx = px - ptr_px;
                    let dy = py - ptr_py;
                    let d2 = dx * dx + dy * dy;
                    if d2 < wake_r2 && d2 > 1e-4 {
                        let d = d2.sqrt();
                        let u = 1.0 - d / wake_radius;
                        let falloff = u * u * (3.0 - 2.0 * u);
                        let depth_gain = (1.12 - depth.clamp(-0.3, 1.0) * 0.45).clamp(0.45, 1.25);
                        let organic = 0.78 + seed_norm * 0.44;
                        let strength = falloff * self.pointer_energy * depth_gain * organic;
                        let nx = dx / d;
                        let ny = dy / d;
                        let push = unit * 0.055 * strength;
                        let curl_dir = if (seed_byte & 1) == 0 { 1.0 } else { -0.65 };
                        let curl = unit * 0.022 * strength * curl_dir;
                        px += nx * push - ny * curl + wake_vel_px * strength;
                        py += ny * push + nx * curl + wake_vel_py * strength;
                    }
                }

                // Drift carries an authored stroke whole, and its tail keeps its offset from the
                // head, so whatever moved the head moves both ends alike.
                let tail = mark.as_ref().map(|m| {
                    let reach = size * unit;
                    px += m.drift[0] * reach;
                    py += m.drift[1] * reach;
                    (px + m.tail[0] * reach, py + m.tail[1] * reach)
                });

                let radius = match &mark {
                    Some(m) => m.radius * stroke_px,
                    None => dot_radius_base * cloud.size_scale[i] * swirl_width,
                };
                // A cohesive layer's strokes ribbon only while a frame's step stays within one
                // stroke (its radius); a step that spans the gap between strokes (a wrap, a seek, a
                // fast glide) would smear the picture, so the stroke is set down whole instead.
                let ribbon_sq = if cohesive { (radius * radius).min(max_ribbon_sq) } else { max_ribbon_sq };
                // A flowing dot is laid along its curve at one steady length, whatever its step
                // this frame: always past the shader's 0.35 px "moving" line, so it never flickers
                // between a dab and a stroke, and as long as its rest dab. Its last place is never
                // used, so a wrap or a seek leaves no stale ribbon.
                let flow_px = flow_dir.and_then(|[fx, fy]| {
                    let (dx, dy) = (fx * size, fy * size);
                    let long = dx.hypot(dy);
                    (long > 1e-6 && long.is_finite()).then(|| [dx / long, dy / long])
                });
                // Length of a flowing dot's laid-down stroke (only that kind ever bends).
                let mut flow_seg: Option<f32> = None;
                let (mut p0x, mut p0y) = if let Some(tail) = tail {
                    tail
                } else if let Some([dx, dy]) = flow_px {
                    let elong = f32::from(cloud.elong_byte[i]) / 255.0;
                    let seg = (2.0 * radius * (0.08 + elong * 1.05)).max(0.5);
                    flow_seg = Some(seg);
                    (px - dx * seg, py - dy * seg)
                } else if had_prev {
                    let old = prev_slot.positions[sample_idx];
                    let dx = px - old[0];
                    let dy = py - old[1];
                    if dx * dx + dy * dy > ribbon_sq {
                        (px, py)
                    } else {
                        (old[0], old[1])
                    }
                } else {
                    (px, py)
                };
                let old_head = prev_slot.positions[sample_idx];
                prev_slot.positions[sample_idx] = [px, py];

                // A flowing stroke's tail bends with its guide: the tip keeps the tangent (p0 -> p1)
                // and the tail falls off it by the curve's sagitta, 0.5 * k * len^2 (k in 1/px),
                // clamped to one rendered (depth-shrunk) radius. A small dab is all but straight.
                let mut seg_len = (px - p0x).hypot(py - p0y);
                let mut bend_px = 0.0_f32;
                let mut rendered_radius = radius.max(1.0);
                let mut depth_sized = false;
                if let Some(seg) = flow_seg {
                    if seg_len >= 0.35 && flow_k.is_finite() {
                        let [_, _, _, _, smaller, dark_from, dark_over, _] = pack_params([0.0; 3]);
                        rendered_radius =
                            depth_radius(radius, depth + deep * size, smaller, dark_from, dark_over);
                        depth_sized = true;
                        let reach = unit * size.abs();
                        if reach > 1e-6 {
                            bend_px = (0.5 * flow_k * seg * seg / reach)
                                .clamp(-rendered_radius, rendered_radius);
                        }
                    }
                }
                // Flight stroke: an untailed dot in a real change trails its last on-screen heads
                // (wind included), blending from its own look (guide stroke or painted dab).
                if in_flight && mark.is_none() {
                    if !depth_sized {
                        let [_, _, _, _, smaller, dark_from, dark_over, _] = pack_params([0.0; 3]);
                        rendered_radius =
                            depth_radius(radius, depth + deep * size, smaller, dark_from, dark_over);
                    }
                    let look = LocalLook {
                        dir: flow_px.filter(|_| flow_seg.is_some()),
                        seg: flow_seg.unwrap_or(0.0),
                        bend: bend_px,
                        painted_angle: f32::from(cloud.angle_byte[i]) / 255.0 * PI,
                    };
                    let jump = (unit * 0.12).max(radius * 6.0);
                    let ([tx, ty], bend) = prev_slot.flight.stroke(
                        sample_idx,
                        flight_frame,
                        [px, py],
                        old_head,
                        radius,
                        rendered_radius,
                        jump,
                        look,
                    );
                    (p0x, p0y, bend_px) = (tx, ty, bend);
                    seg_len = (px - p0x).hypot(py - p0y);
                }
                // Packed `brush.y` (byte 29), see `BRUSHWORK_INSTANCE_STRIDE_BYTES`.
                let brush_y = if seg_len >= 0.35 {
                    (128.0 + 127.0 * (bend_px / rendered_radius).clamp(-1.0, 1.0)).round() as u8
                } else {
                    cloud.angle_byte[i]
                };

                let ink = match &mark {
                    Some(m) => m.visible,
                    None => cloud.a[i] as f32 / 255.0,
                };
                let alpha_byte =
                    (ink * presence * stream_alpha * flight_ink * 255.0).round().clamp(0.0, 255.0) as u8;

                // Track exact same-frame entity bounding box in viewport pixels (zero alloc).
                // An authored stroke spans both ends, and a hidden one takes no room; nor does a
                // dot a fluid wind has faded out (or not yet brought in).
                if (mark.is_none() && flight_ink > 0.0) || alpha_byte > 0 {
                    // Both ends of whatever stroke is drawn (ribbon, flow or authored tail), widened
                    // by how far a bent tail falls off its line.
                    let (tx, ty) = (p0x, p0y);
                    let reach = radius.max(1.0) + bend_px.abs();
                    ent_min_x = ent_min_x.min(px.min(tx) - reach);
                    ent_min_y = ent_min_y.min(py.min(ty) - reach);
                    ent_max_x = ent_max_x.max(px.max(tx) + reach);
                    ent_max_y = ent_max_y.max(py.max(ty) + reach);
                    ent_emitted = true;
                }

                // Pack 32 bytes matching `brushwork_strokes.wgsl` InstanceIn layout.
                self.instance_bytes.extend_from_slice(&p0x.to_le_bytes());
                self.instance_bytes.extend_from_slice(&p0y.to_le_bytes());
                self.instance_bytes.extend_from_slice(&px.to_le_bytes());
                self.instance_bytes.extend_from_slice(&py.to_le_bytes());
                self.instance_bytes.extend_from_slice(&radius.to_le_bytes());
                // (what a hinge carried out of the painting is so much deeper, at the entity's
                // own scale: zero for every planar swing, so their bytes are unchanged)
                let mut dot_depth = depth + deep * size;
                let mut rgb = [cloud.r[i], cloud.g[i], cloud.b[i]];
                if let Some(Some(c)) = recolour.and_then(|t| t.get(usize::from(cloud.colour_idx[i]))) {
                    rgb = *c;
                }
                // An authored stroke keeps its own ink.
                if let Some(m) = &mark {
                    dot_depth += m.depth;
                    rgb = m.rgb;
                }
                self.instance_bytes.extend_from_slice(&dot_depth.to_le_bytes());
                self.instance_bytes.extend_from_slice(&rgb);
                self.instance_bytes.push(alpha_byte);
                self.instance_bytes.push(cloud.elong_byte[i]);
                self.instance_bytes.push(brush_y);
                self.instance_bytes.push(seed_byte);
                self.instance_bytes.push(255);

                self.instance_count += 1;
                sample_idx += 1;
                i += stride_step;
            }

            // Flowing paint keeps no trail: a later frame (or another form on this painting)
            // then never ribbons from where it was swept to.
            prev_slot.valid_len = if form.flow.is_some() || form.streams.is_some() { 0 } else { sample_idx };
            // Flight history is kept across flight frames only (guided paint too, for this alone).
            prev_slot.flight.finish(if in_flight { sample_idx } else { 0 }, stride_step, time, scene_float);
            // Each entity is drawn at most once per frame, so this stays within the capacity
            // reserved at load (`entities.len()`): no allocation.
            // A paired key's second pass follows its first directly, so it extends that range.
            if self.instance_count > first_instance {
                let added = (self.instance_count - first_instance) as u32;
                match self.entity_ranges.last_mut() {
                    Some(r) if pass == 1 && r.entity_index == e_idx as u32 && r.first + r.count == first_instance as u32 => {
                        r.count += added;
                    }
                    _ => self.entity_ranges.push(BrushworkEntityRange {
                        entity_index: e_idx as u32,
                        first: first_instance as u32,
                        count: added,
                    }),
                }
            }
            if ent_emitted {
                // One owner for a paired key: the union of both paintings, presences summed
                // (their weights add up to the mixed alpha).
                let b = &mut self.entity_bounds[e_idx];
                if pass == 1 && pair_emitted {
                    b.min_x = b.min_x.min(ent_min_x);
                    b.min_y = b.min_y.min(ent_min_y);
                    b.max_x = b.max_x.max(ent_max_x);
                    b.max_y = b.max_y.max(ent_max_y);
                    b.depth = depth;
                    b.presence = (b.presence + presence).min(1.0);
                } else {
                    *b = BrushworkEntityBounds {
                        entity_index: e_idx as u32,
                        visible: 1,
                        min_x: ent_min_x,
                        min_y: ent_min_y,
                        max_x: ent_max_x,
                        max_y: ent_max_y,
                        depth,
                        presence,
                    };
                }
                pair_emitted = true;
            }
        }

        self.params_f32 = pack_params(ground);
        self.active_scene_index = if blend >= 0.5 { idx_b } else { idx_a };
        BrushworkStepSummary {
            instance_count: self.instance_count,
            scene_index: self.active_scene_index,
        }
    }
}

/// A painting's per-dot multiplier (`s` or `o`) at `i`: 1 when the array, its entry, or a finite
/// number there is missing; otherwise clamped to `[0, max]`.
fn per_dot_multiplier(arr: Option<&Vec<Value>>, i: usize, max: f32) -> f32 {
    arr.and_then(|a| a.get(i))
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, max))
}

/// Purely generic painter's order comparator:
/// 1. Farthest `depth` drawn first (`depth` descending)
/// 2. Explicit `order` ascending
/// 3. Larger `size` backdrop behind smaller foreground subject (`size` descending)
/// 4. Deterministic `entity_idx` ascending
fn compare_holds(lhs: &SceneHold, rhs: &SceneHold) -> std::cmp::Ordering {
    if (lhs.depth - rhs.depth).abs() > 1e-4 {
        rhs.depth.total_cmp(&lhs.depth)
    } else if lhs.order != rhs.order {
        lhs.order.cmp(&rhs.order)
    } else if (lhs.size - rhs.size).abs() > 1e-4 {
        rhs.size.total_cmp(&lhs.size)
    } else {
        lhs.entity_idx.cmp(&rhs.entity_idx)
    }
}

/// The radius `brushwork_strokes.wgsl` draws a stroke at: depth-shrunk, never under 1 px.
fn depth_radius(size: f32, depth: f32, smaller: f32, dark_from: f32, dark_over: f32) -> f32 {
    let depth_t = ((depth - dark_from) / dark_over.max(0.05)).clamp(0.0, 1.0);
    (size * (1.0 - smaller * 0.22 * depth_t)).max(1.0)
}

fn pack_params(ground: [f32; 3]) -> [f32; BRUSHWORK_PARAMS_F32_COUNT] {
    [
        ground[0], ground[1], ground[2], 0.35, // ground_rgb + darker
        0.25, -0.25, 1.35, 0.18, // smaller, dark_from, dark_over, glow
    ]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Squared distance from `(px, py)` to the segment `(ax, ay) -> (bx, by)` (a point when they meet).
fn segment_distance_sq(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (ax + dx * t - px, ay + dy * t - py);
    ex * ex + ey * ey
}

fn num_f32(val: Option<&Value>, fallback: f32) -> f32 {
    val.and_then(Value::as_f64).map(|v| v as f32).unwrap_or(fallback)
}

/// Decodes one `swing` of a form. Planar fields keep their legacy lenient defaults. A `part` that is
/// said must name one of the painting's parts (web `partOf` refuses any other): an unknown,
/// non-string or out-of-range part leaves the swing out instead of turning the whole entity. A swing
/// that says bones (`hinge`, `joints`, or a non-zero `set`) must say them validly
/// ([`BoneChain::decode`]) or is likewise left out.
fn decode_swing(sw: &Map<String, Value>, parts: Option<&[&str]>) -> Option<SwingMotion> {
    let part_index = match sw.get("part") {
        None | Some(Value::Null) => -1,
        Some(Value::String(name)) => {
            let idx = parts?.iter().position(|&p| p == name.as_str())?;
            i32::from(i16::try_from(idx).ok()?)
        }
        Some(_) => return None,
    };
    let about = sw.get("about").and_then(Value::as_array);
    let set = said_f32(sw.get("set"), 0.0);
    let boned = is_said(sw.get("hinge")) || is_said(sw.get("joints")) || set != Some(0.0);
    let chain = if boned {
        Some(BoneChain::decode(sw, part_index, set?)?)
    } else {
        None
    };
    Some(SwingMotion {
        part_index,
        about_x: about.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
        about_y: about.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
        angle: num_f32(sw.get("angle"), 0.05),
        duration: num_f32(sw.get("duration"), 2.5).max(0.2),
        phase: num_f32(sw.get("phase"), 0.0),
        lag: num_f32(sw.get("lag"), 0.0),
        chain,
    })
}

/// Decodes a hold's `effects` the way web `said.js` keeps them: an object with `returns: true`, a
/// finite positive `duration` and a `move` of two or three finite numbers (z defaults to 0). Any
/// other effect is left out; at most [`MAX_HOLD_EFFECTS`] are kept.
fn decode_hold_effects(val: Option<&Value>) -> ([[f32; 4]; MAX_HOLD_EFFECTS], usize) {
    let mut out = [[0.0_f32; 4]; MAX_HOLD_EFFECTS];
    let mut len = 0;
    let listed: &[Value] = match val {
        Some(Value::Array(list)) => list,
        Some(one @ Value::Object(_)) => std::slice::from_ref(one),
        _ => &[],
    };
    for raw in listed {
        if len == MAX_HOLD_EFFECTS {
            break;
        }
        let Some(fx) = raw.as_object() else { continue };
        if fx.get("returns") != Some(&Value::Bool(true)) {
            continue;
        }
        let Some(duration) = fx.get("duration").and_then(finite_f32).filter(|d| *d > 0.0) else { continue };
        let Some(mv) = fx.get("move").and_then(Value::as_array) else { continue };
        let (Some(mx), Some(my)) = (mv.first().and_then(finite_f32), mv.get(1).and_then(finite_f32)) else {
            continue;
        };
        let mz = match mv.get(2) {
            None | Some(Value::Null) => 0.0,
            Some(z) => match finite_f32(z) {
                Some(z) => z,
                None => continue,
            },
        };
        if mv.len() > 3 {
            continue;
        }
        out[len] = [mx, my, mz, duration];
        len += 1;
    }
    (out, len)
}

/// Whether a field is said at all (absent and JSON `null` are both unsaid).
fn is_said(val: Option<&Value>) -> bool {
    !matches!(val, None | Some(Value::Null))
}

/// A finite JSON number as a finite `f32`.
fn finite_f32(val: &Value) -> Option<f32> {
    let v = val.as_f64()? as f32;
    v.is_finite().then_some(v)
}

/// An optional finite number: unsaid gives `fallback`; said but not a finite number is `None`.
fn said_f32(val: Option<&Value>, fallback: f32) -> Option<f32> {
    if is_said(val) {
        finite_f32(val?)
    } else {
        Some(fallback)
    }
}

/// Exactly two finite numbers (`[across, down]`).
fn pair_f32(val: Option<&Value>) -> Option<[f32; 2]> {
    match val?.as_array()?.as_slice() {
        [a, b] => Some([finite_f32(a)?, finite_f32(b)?]),
        _ => None,
    }
}

/// A Paperclip-resolved `["#rrggbb", ...]` palette as painted bytes (the paintings' rounding);
/// an entry that is not a `#rrggbb` string is `None` and keeps the painted colour.
fn hex_palette(val: Option<&Value>) -> Vec<Option<[u8; 3]>> {
    let Some(arr) = val.and_then(Value::as_array) else { return Vec::new() };
    arr.iter()
        .map(|v| {
            let hex = v.as_str()?;
            let ok = hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit());
            ok.then(|| parse_hex_color(hex).map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
        })
        .collect()
}

/// Merges a hold palette over its entity's, index by index, into a shared table. `None` when
/// neither recolours anything, so an untouched hold's bytes stay exactly the painting's.
fn resolve_palette(palettes: &mut Vec<Vec<Option<[u8; 3]>>>, layers: &[&[Option<[u8; 3]>]]) -> Option<usize> {
    let len = layers.iter().map(|l| l.len()).max().unwrap_or(0);
    let table: Vec<Option<[u8; 3]>> = (0..len)
        .map(|k| layers.iter().find_map(|l| l.get(k).copied().flatten()))
        .collect();
    if table.iter().all(Option::is_none) {
        return None;
    }
    Some(palettes.iter().position(|t| *t == table).unwrap_or_else(|| {
        palettes.push(table);
        palettes.len() - 1
    }))
}

/// A hold's static `turn` (one `{ axis, angle }` or a list, the first said first) as web
/// `standing.js` `setOf` builds it: each `turnAbout(axis, angle)` composed after the table so far.
/// `axis` is `"across"`, `"upright"`, `"depth"` or three numbers (normalised); an entry without a
/// finite angle or a usable axis is left out. `None` when nothing is turned, so an unturned book
/// keeps its exact bytes.
fn decode_hold_turn(val: Option<&Value>) -> Option<[f32; 9]> {
    let list: &[Value] = match val? {
        Value::Array(arr) => arr,
        one @ Value::Object(_) => std::slice::from_ref(one),
        _ => return None,
    };
    let mut table: Option<[f64; 9]> = None;
    for one in list {
        let Some(angle) = one.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()) else { continue };
        let axis: [f64; 3] = match one.get("axis") {
            Some(Value::String(name)) => match name.as_str() {
                "across" => [1.0, 0.0, 0.0],
                "upright" => [0.0, 1.0, 0.0],
                "depth" => [0.0, 0.0, 1.0],
                _ => continue,
            },
            Some(Value::Array(arr)) if arr.len() == 3 => {
                let mut v = [0.0; 3];
                for (k, n) in arr.iter().enumerate() {
                    v[k] = n.as_f64().unwrap_or(f64::NAN);
                }
                v
            }
            _ => continue,
        };
        let long = axis[0].hypot(axis[1]).hypot(axis[2]);
        if !(long.is_finite() && long > 0.0) {
            continue;
        }
        let [x, y, z] = axis.map(|v| v / long);
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        let turn = [
            t * x * x + c, t * x * y - s * z, t * x * z + s * y,
            t * x * y + s * z, t * y * y + c, t * y * z - s * x,
            t * x * z - s * y, t * y * z + s * x, t * z * z + c,
        ];
        table = Some(match table {
            None => turn,
            // web `after(turn, table)`: row-major `turn × table`.
            Some(b) => std::array::from_fn(|n| {
                let (r, col) = (n / 3 * 3, n % 3);
                turn[r] * b[col] + turn[r + 1] * b[col + 3] + turn[r + 2] * b[col + 6]
            }),
        });
    }
    table.map(|t| t.map(|v| v as f32))
}

fn parse_hex_color(hex: &str) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(val) = u32::from_str_radix(clean, 16) {
            return [
                ((val >> 16) & 0xFF) as f32 / 255.0,
                ((val >> 8) & 0xFF) as f32 / 255.0,
                (val & 0xFF) as f32 / 255.0,
            ];
        }
    }
    [0.08, 0.10, 0.16]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brushwork_engine_decodes_morphs_and_packs_32_byte_instances_deterministically() {
        let book = serde_json::json!({
            "name": "GenericUnit",
            "palette": { "ground": "#0e121c" },
            "paintings": {
                "subject_a": {
                    "width": 100, "height": 100,
                    "palette": ["#e8c47a", "#c85a3a"],
                    "x": [40, 50, 60], "y": [40, 50, 60],
                    "c": [0, 1, 0], "p": [0, 0, 0], "a": [15, 45, 75], "w": [120, 140, 160], "rl": [10, 14, 18]
                },
                "subject_b": {
                    "width": 100, "height": 100,
                    "palette": ["#f6f1e6"],
                    "x": [30, 70], "y": [25, 25],
                    "c": [0, 0], "p": [0, 0], "a": [0, 90], "w": [130, 130], "rl": [12, 12]
                }
            },
            "entities": {
                "alpha": { "brush": 0.8, "forms": { "main": { "painting": "subject_a" } } },
                "beta": { "brush": 0.8, "forms": { "lifting": { "painting": "subject_b" } } }
            },
            "scenes": [
                { "name": "first", "holds": { "alpha": { "as": "main", "at": [0.0, 0.0], "size": 0.7 } } },
                { "name": "second", "holds": { "beta": { "as": "lifting", "at": [0.0, 0.0], "size": 0.7 } } }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();
        assert_eq!(eng.scene_names(), vec!["first", "second"]);
        assert_eq!(eng.total_painting_dots(), 5);

        let s0 = eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        assert_eq!(s0.scene_index, 0);
        assert_eq!(s0.instance_count, 3);
        assert_eq!(eng.instance_bytes().len(), 3 * BRUSHWORK_INSTANCE_STRIDE_BYTES);

        let smid = eng.step(0.5, 1.0 / 60.0, 640.0, 480.0, None, Some(0.5), false);
        assert_eq!(smid.instance_count, 5);

        let s1 = eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(1.0), false);
        assert_eq!(s1.scene_index, 1);
        assert_eq!(s1.instance_count, 2);
        assert_eq!(eng.active_scene_name(), "second");
    }

    #[test]
    fn pointer_wind_wake_parts_nearby_strokes_and_decays_cleanly() {
        let book = serde_json::json!({
            "name": "WakeUnit",
            "paintings": {
                "field": {
                    "width": 100, "height": 100,
                    "palette": ["#ffffff"],
                    "x": [52, 95], "y": [50, 95],
                    "c": [0, 0]
                }
            },
            "entities": {
                "field": { "brush": 0.6, "forms": { "main": { "painting": "field" } } }
            },
            "scenes": [
                { "name": "s", "holds": { "field": { "as": "main", "at": [0.0, 0.0], "size": 1.0 } } }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();

        let read_p1 = |buf: &[u8], idx: usize| -> (f32, f32) {
            let off = idx * BRUSHWORK_INSTANCE_STRIDE_BYTES;
            let x = f32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            let y = f32::from_le_bytes(buf[off + 12..off + 16].try_into().unwrap());
            (x, y)
        };

        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let rest_near = read_p1(eng.instance_bytes(), 0);
        let rest_far = read_p1(eng.instance_bytes(), 1);

        eng.set_pointer(0.5, 0.5, true, true);
        for f in 1..=10 {
            eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        }
        let pushed_near = read_p1(eng.instance_bytes(), 0);
        let pushed_far = read_p1(eng.instance_bytes(), 1);

        let near_delta = (pushed_near.0 - rest_near.0).hypot(pushed_near.1 - rest_near.1);
        let far_delta = (pushed_far.0 - rest_far.0).hypot(pushed_far.1 - rest_far.1);
        assert!(near_delta > 8.0, "nearby stroke should part significantly (delta={near_delta})");
        assert!(far_delta < 0.01, "distant stroke should stay untouched (delta={far_delta})");

        eng.set_pointer(0.5, 0.5, false, false);
        for f in 11..=180 {
            eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        }
        let settled_near = read_p1(eng.instance_bytes(), 0);
        let settled_delta = (settled_near.0 - rest_near.0).hypot(settled_near.1 - rest_near.1);
        assert!(settled_delta < 0.5, "stroke should settle back to rest after release (delta={settled_delta})");
    }

    #[test]
    fn painting_per_dot_scale_and_opacity_multiply_radius_and_alpha_like_web() {
        // Dot 0: s=2, o=0.5. Dot 1: bad entries (default 1). Dot 2: out of range (clamped).
        // Dot 3: arrays too short (default 1). `bare` is a control painting with no `s`/`o`.
        let book = serde_json::json!({
            "name": "ScaleOpacityUnit",
            "paintings": {
                "field": {
                    "width": 100, "height": 100, "palette": ["#ffffff"],
                    "x": [10, 30, 50, 70], "y": [50, 50, 50, 50],
                    "s": [2.0, "x", -3.0], "o": [0.5, null, 7.0]
                },
                "bare": { "width": 100, "height": 100, "palette": ["#ffffff"], "x": [90], "y": [50] }
            },
            "entities": {
                "field": { "brush": 0.6, "forms": { "main": { "painting": "field" } } },
                "bare": { "brush": 0.6, "forms": { "main": { "painting": "bare" } } }
            },
            "scenes": [ { "name": "s", "holds": {
                "field": { "as": "main", "at": [0.0, 0.0], "size": 1.0 },
                "bare": { "as": "main", "at": [0.0, 0.0], "size": 1.0 }
            } } ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();
        assert_eq!(eng.paintings.iter().find(|p| p.count == 4).unwrap().a, vec![116, 232, 232, 232]);
        assert_eq!(eng.paintings.iter().find(|p| p.count == 1).unwrap().a, vec![232]);

        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let buf = eng.instance_bytes();
        assert_eq!(buf.len(), 5 * BRUSHWORK_INSTANCE_STRIDE_BYTES);
        // (radius, alpha byte, x) of every packed instance, left to right.
        let mut dots: Vec<(f32, u8, f32)> = buf
            .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
            .map(|c| {
                let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
                (f(16), c[27], f(8))
            })
            .collect();
        dots.sort_by(|a, b| a.2.total_cmp(&b.2));
        let (base_r, base_a, _) = dots[4]; // the bare control dot (rightmost)
        assert_eq!(base_a, 232, "unsaid `o` keeps the legacy alpha");
        assert!(base_r > 0.0);
        assert_eq!(dots[0].0.to_bits(), (base_r * 2.0).to_bits(), "s=2 doubles the radius");
        assert_eq!(dots[0].1, 116, "o=0.5 halves the alpha");
        assert_eq!(dots[1].0.to_bits(), base_r.to_bits(), "bad `s` is 1");
        assert_eq!(dots[1].1, 232, "null `o` is 1");
        assert_eq!(dots[2].0, 0.0, "negative `s` clamps to 0");
        assert_eq!(dots[2].1, 232, "`o` > 1 clamps to 1");
        assert_eq!(dots[3].0.to_bits(), base_r.to_bits(), "short `s` is 1");
        assert_eq!(dots[3].1, 232, "short `o` is 1");
    }

    #[test]
    fn entity_bounds_track_moving_entities_and_overrides_are_strictly_reversible() {
        let book = serde_json::json!({
            "name": "AuthoringProof",
            "paintings": {
                "bird": {
                    "width": 100, "height": 100,
                    "palette": ["#ffffff"],
                    "x": [40, 60], "y": [40, 60],
                    "c": [0, 0]
                }
            },
            "entities": {
                "gull": {
                    "brush": 0.5,
                    "forms": {
                        "glide": {
                            "painting": "bird",
                            "runs": { "by": [1.0, 0.0], "speed": 0.25, "round": true }
                        }
                    }
                }
            },
            "scenes": [
                {
                    "name": "flight",
                    "holds": {
                        "gull": { "as": "glide", "at": [0.0, 0.0], "size": 0.5 }
                    }
                }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 256).unwrap();

        assert_eq!(eng.entity_ids(), vec!["gull"]);
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let base_bounds = eng.entity_bounds()[0];
        let base_bytes = eng.instance_bytes().to_vec();
        assert_eq!(base_bounds.visible, 1);
        assert!(base_bounds.max_x > base_bounds.min_x);
        assert!(base_bounds.max_y > base_bounds.min_y);

        // Moving entity bounds shift across time
        eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let moved_bounds = eng.entity_bounds()[0];
        assert!(
            (moved_bounds.min_x - base_bounds.min_x).abs() > 5.0,
            "moving gull bounds should shift over 1s ({:?} -> {:?})",
            base_bounds,
            moved_bounds
        );

        // Apply temporary authoring override at t=0: shift & double scale
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let baseline_at_t0 = eng.instance_bytes().to_vec();
        let base_bounds_t0 = eng.entity_bounds()[0];
        assert!(eng.set_entity_override(0, 2.0, 0.75, 0.15, -0.1));
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let edited_bounds = eng.entity_bounds()[0];
        let base_w = base_bounds_t0.max_x - base_bounds_t0.min_x;
        let edited_w = edited_bounds.max_x - edited_bounds.min_x;
        assert!(edited_w > base_w * 1.4, "scale_mul=2.0 should noticeably expand bounds ({base_w} -> {edited_w})");
        assert!(edited_bounds.min_x > base_bounds_t0.min_x, "positive offset_x should shift bounds right");
        assert_ne!(eng.instance_bytes(), baseline_at_t0.as_slice());

        // Clear override and re-evaluate at the exact same timestamp -> exact bounds & instances restored
        assert!(eng.clear_entity_override(0));
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        assert_eq!(eng.entity_bounds()[0], base_bounds_t0);
        assert_eq!(eng.instance_bytes(), base_bytes.as_slice());
    }

    // ---- Bones (web `shape-at.js` "BONES" parity) ----

    /// One entity whose painting (100×100, so a dot at painting units `(x, y)` is painted at
    /// `((x + 0.5)·100, (y + 0.5)·100)`) has the given parts, held at the centre.
    fn bone_book(parts: &[&str], rest: &[[f64; 2]], ps: Value, swing: Value, size: f64, depth: f64) -> BrushworkEngine {
        let xs: Vec<f64> = rest.iter().map(|p| (p[0] + 0.5) * 100.0).collect();
        let ys: Vec<f64> = rest.iter().map(|p| (p[1] + 0.5) * 100.0).collect();
        let book = serde_json::json!({
            "paintings": { "limb_paint": {
                "width": 100, "height": 100, "palette": ["#ffffff"],
                "parts": parts, "x": xs, "y": ys, "p": ps
            } },
            "entities": { "thing": { "brush": 0.5, "forms": { "main": { "painting": "limb_paint", "swing": swing } } } },
            "scenes": [ { "name": "s", "holds": { "thing": { "as": "main", "at": [0.0, 0.0], "size": size, "depth": depth } } } ]
        });
        BrushworkEngine::from_book_value(&book, 1024).unwrap()
    }

    /// Steps at `moment` (640×480: unit 640, centre 320×240) and reads every dot back in painting
    /// units (across, down) with its instance depth.
    fn dots_at(eng: &mut BrushworkEngine, moment: f64, size: f32) -> Vec<[f32; 3]> {
        eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        eng.instance_bytes()
            .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
            .map(|c| {
                let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
                [(f(8) - 320.0) / (640.0 * size), (f(12) - 240.0) / (640.0 * size), f(20)]
            })
            .collect()
    }

    /// Web `bonesAt` angle of one joint: `set + angle·sin(round + power·sin(round))`.
    fn web_angle(set: f64, angle: f64, pace: f64, late: f64, power: f64, m: f64) -> f64 {
        let turn = pace * m - late;
        let round = TAU * (turn - turn.floor());
        set + angle * (round + power * round.sin()).sin()
    }

    /// A planar turn on the painting.
    fn rot(p: [f64; 2], c: [f64; 2], a: f64) -> [f64; 2] {
        let (s, k) = a.sin_cos();
        let (ex, ey) = (p[0] - c[0], p[1] - c[1]);
        [c[0] + ex * k - ey * s, c[1] + ex * s + ey * k]
    }

    /// A turn about a vertical hinge (axis `[0, 1, 0]`), in the (across, deep) plane.
    fn rot_xz(p: [f64; 2], c: [f64; 2], a: f64) -> [f64; 2] {
        let (s, k) = a.sin_cos();
        let (ex, ez) = (p[0] - c[0], p[1] - c[1]);
        [c[0] + ex * k + ez * s, c[1] + ez * k - ex * s]
    }

    fn assert_dot(got: [f32; 3], want: [f64; 3], what: &str) {
        for (axis, (g, w)) in got.iter().zip(want).enumerate() {
            assert!(
                (f64::from(*g) - w).abs() < 2e-4,
                "{what}: axis {axis} got {got:?}, want {want:?}"
            );
        }
    }

    #[test]
    fn bone_chain_anchored_limb_bends_joint_by_joint_with_set_late_and_soft() {
        // A tree limb / character arm on its painting: rooted at its foot, elbow and wrist above.
        let swing = serde_json::json!([{
            "part": "limb", "about": [0.0, 0.3], "angle": 0.3, "set": 0.1, "duration": 1.0, "power": 0.2,
            "joints": [
                { "about": [0.0, 0.1], "angle": 0.4, "late": 0.25, "soft": 0.04 },
                { "about": [0.0, -0.1], "angle": 0.5, "set": -0.05, "late": 0.5, "soft": 0.04 }
            ]
        }]);
        // root anchor, short of the elbow, beside the elbow (half its bend), past the wrist, another part
        let rest = [[0.0, 0.3], [0.0, 0.25], [0.05, 0.1], [0.0, -0.2], [0.2, 0.1]];
        let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([1, 1, 1, 1, 0]), swing, 1.0, 0.2);
        let depth = f64::from(0.2_f32);

        for m in [0.0, 0.3, 0.5, 1.7] {
            let got = dots_at(&mut eng, m, 1.0);
            let pace = 0.5; // 1 / (2 · duration)
            let a0 = web_angle(0.1, 0.3, pace, 0.0, 0.2, m);
            let a1 = web_angle(0.0, 0.4, pace, 0.25, 0.2, m);
            let a2 = web_angle(-0.05, 0.5, pace, 0.5, 0.2, m);
            let (j0, j1, j2) = ([0.0, 0.3], [0.0, 0.1], [0.0, -0.1]);
            let j1_now = rot(j1, j0, a0);
            let j2_now = rot(rot(j2, j0, a0), j1_now, a1);
            let want = [
                j0,
                rot(rest[1], j0, a0),
                rot(rot(rest[2], j0, a0), j1_now, 0.5 * a1),
                rot(rot(rot(rest[3], j0, a0), j1_now, a1), j2_now, a2),
                rest[4],
            ];
            for (k, w) in want.iter().enumerate() {
                // on its painting: nothing leaves it, so every dot keeps the hold's depth
                assert_dot(got[k], [w[0], w[1], depth], &format!("m={m} dot {k}"));
            }
            // a limb, not a plate: the tip is not where one stiff turn would carry it
            let stiff = rot(rest[3], j0, a0);
            let bend = (f64::from(got[3][0]) - stiff[0]).hypot(f64::from(got[3][1]) - stiff[1]);
            assert!(bend > 0.005, "m={m}: tip should bend past the stiff plate (by {bend})");
        }

        // `set`: at m = 0 the root's round is 0, so the limb rests turned by exactly `set`.
        let got = dots_at(&mut eng, 0.0, 1.0);
        let (ex, ey) = (f64::from(got[1][0]), f64::from(got[1][1]) - 0.3);
        assert!((ex.atan2(-ey) - 0.1).abs() < 1e-3, "rest turn should be set=0.1, got {}", ex.atan2(-ey));
    }

    #[test]
    fn vertical_wing_hinge_swings_out_of_the_painting_and_folds_late_at_the_elbow() {
        let a = std::f64::consts::FRAC_PI_2;
        let swing = serde_json::json!([
            { "part": "rightWing", "about": [0.0, 0.0], "hinge": [0, 1], "angle": a, "duration": 0.5,
              "joints": [{ "about": [0.2, 0.0], "angle": 0.6, "late": 0.2, "soft": 0.05 }] },
            // (a hinge is a direction: [0, 2] is the same vertical line)
            { "part": "leftWing", "about": [0.0, 0.0], "hinge": [0, 2], "angle": -a, "duration": 0.5 }
        ]);
        // body, right inner, right tip (past the elbow), on the hinge line, left inner
        let rest = [[0.0, -0.1], [0.1, 0.05], [0.35, 0.02], [0.0, 0.1], [-0.1, 0.05]];
        let ps = serde_json::json!([0, 2, 2, 2, 1]);
        let mut eng = bone_book(&["body", "leftWing", "rightWing"], &rest, ps, swing, 0.5, 0.3);
        let (size, depth) = (0.5, f64::from(0.3_f32));

        for m in [0.0, 0.125, 0.25, 0.6, 0.75] {
            let got = dots_at(&mut eng, m, size as f32);
            let a0 = web_angle(0.0, a, 1.0, 0.0, 0.0, m);
            let a1 = web_angle(0.0, 0.6, 1.0, 0.2, 0.0, m);
            let inner = rot_xz([0.1, 0.0], [0.0, 0.0], a0);
            let elbow = rot_xz([0.2, 0.0], [0.0, 0.0], a0);
            let tip = rot_xz(rot_xz([0.35, 0.0], [0.0, 0.0], a0), elbow, a1);
            let left = rot_xz([-0.1, 0.0], [0.0, 0.0], -a0);
            let want = [
                [0.0, -0.1, depth],
                [inner[0], 0.05, depth + inner[1] * size],
                [tip[0], 0.02, depth + tip[1] * size],
                [0.0, 0.1, depth],
                [left[0], 0.05, depth + left[1] * size],
            ];
            for (k, w) in want.iter().enumerate() {
                assert_dot(got[k], *w, &format!("m={m} dot {k}"));
            }
            // mirrored wings fold to the same side of the painting
            assert!((got[1][0] + got[4][0]).abs() < 1e-4 && (got[1][2] - got[4][2]).abs() < 1e-5);
        }

        // edge-on at the top of the beat: it narrows to nothing, and is seen again the other side
        let up = dots_at(&mut eng, 0.25, size as f32);
        assert!(up[1][0].abs() < 1e-4 && up[1][2] < 0.3 - 0.04, "edge-on toward: {:?}", up[1]);
        let down = dots_at(&mut eng, 0.75, size as f32);
        assert!(down[1][0].abs() < 1e-4 && down[1][2] > 0.3 + 0.04, "edge-on away: {:?}", down[1]);
    }

    #[test]
    fn planar_legacy_swings_keep_their_exact_turn_and_depth() {
        let swing = serde_json::json!([
            { "part": "limb", "about": [0.0, 0.2], "angle": 0.3, "duration": 1.5, "phase": 0.4, "lag": 0.5 },
            { "about": [0.05, 0.0], "angle": 0.1, "duration": 3.0, "phase": 0.2 }
        ]);
        let rest = [[0.0, -0.1], [0.15, 0.05], [0.2, 0.1]];
        let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([1, 1, 0]), swing, 0.8, 0.1);
        let swings = &eng.entities[0].forms[0].swings;
        assert_eq!(swings.len(), 2);
        assert!(swings.iter().all(|s| s.chain.is_none()), "no hinge/joints/set: no bones");

        for m in [0.0_f64, 0.4, 2.3] {
            let got = dots_at(&mut eng, m, 0.8);
            let t = m as f32;
            let turn = |x: f32, y: f32, ax: f32, ay: f32, ang: f32| {
                let (dx, dy) = (x - ax, y - ay);
                (ax + dx * ang.cos() - dy * ang.sin(), ay + dx * ang.sin() + dy * ang.cos())
            };
            let whole = (t * (2.0 * PI / 3.0) + 0.2).sin() * 0.1;
            for (k, p) in rest.iter().enumerate() {
                let (mut x, mut y) = (p[0] as f32, p[1] as f32);
                if k < 2 {
                    let dist = x.hypot(y - 0.2);
                    let ang = (t * (2.0 * PI / 1.5) + 0.4 - dist * 0.5 * 4.0).sin() * 0.3;
                    (x, y) = turn(x, y, 0.0, 0.2, ang);
                }
                (x, y) = turn(x, y, 0.05, 0.0, whole);
                assert!((got[k][0] - x).abs() < 1e-4 && (got[k][1] - y).abs() < 1e-4, "m={m} dot {k}: {:?} vs {x},{y}", got[k]);
                assert_eq!(got[k][2].to_bits(), 0.1_f32.to_bits(), "planar depth is the hold's, bit for bit");
            }
        }
    }

    #[test]
    fn invalid_parts_and_broken_bones_leave_the_swing_out_and_never_turn_the_whole_entity() {
        let swing = serde_json::json!([
            { "part": "tail", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0 },
            { "part": 1, "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0 },
            { "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 1.0 },
            { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 0], "angle": 1.0, "duration": 1.0 },
            { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "lag": 0.2, "angle": 1.0, "duration": 1.0 },
            { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 0.0 },
            { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 1.0, "power": 1.0 },
            { "part": "limb", "about": [0.0], "set": 0.2, "angle": 1.0, "duration": 1.0 },
            { "part": "limb", "about": [0.0, 0.0], "set": "x", "angle": 1.0, "duration": 1.0 },
            { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0, "joints": [
                { "about": [0.0, 0.1], "angle": 0.2 }, { "about": [0.0, 0.2], "angle": 0.2 }, { "about": [0.0, 0.3], "angle": 0.2 }
            ] },
            { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0,
              "joints": [{ "about": [0.0, 0.1], "angle": 0.2, "soft": 0.0 }] },
            { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0, "joints": [{ "about": [0.0, 0.1] }] },
            // the one valid swing: a single joint object (web `listOf`), soft by default
            { "part": "limb", "about": [0.0, 0.0], "angle": 0.4, "duration": 1.0,
              "joints": { "about": [0.0, -0.1], "angle": 0.2 } }
        ]);
        // body, limb (its part said as 1.0), a dot of no real part (70000), a dot with no part said
        let rest = [[0.2, 0.2], [0.0, -0.2], [0.25, -0.2], [-0.2, 0.2]];
        let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([0, 1.0, 70000]), swing, 1.0, 0.0);

        let swings = &eng.entities[0].forms[0].swings;
        assert_eq!(swings.len(), 1, "every invalid swing is left out");
        let chain = swings[0].chain.as_ref().expect("the valid swing has bones");
        assert_eq!((swings[0].part_index, chain.len), (1, 2));
        assert!((chain.joints[1].soft - 0.06).abs() < 1e-6);
        assert_eq!(eng.paintings[0].part, vec![0, 1, -1, -1]);

        let got = dots_at(&mut eng, 0.37, 1.0);
        for k in [0, 2, 3] {
            assert_dot(got[k], [rest[k][0], rest[k][1], 0.0], &format!("dot {k} must stay put"));
        }
        let moved = (f64::from(got[1][0]) - rest[1][0]).hypot(f64::from(got[1][1]) - rest[1][1]);
        assert!(moved > 0.01, "the limb swings (moved {moved})");
    }

    // ---- Multiplane layer motion (web `Backplate`) and hold effects (web `swayed`) ----

    /// One painted layer entity `layer` (100×100 painting, strokes at painting pixels `rest`) held
    /// at the centre in scene `living` (form `main`, with `effects`) and scene `calm` (form
    /// `still`: the same painting, or a copy of it under another name when `other_painting`).
    fn layer_book(rest: &[[f64; 2]], backplates: Value, effects: Value, size: f64, other_painting: bool) -> BrushworkEngine {
        let xs: Vec<f64> = rest.iter().map(|p| p[0]).collect();
        let ys: Vec<f64> = rest.iter().map(|p| p[1]).collect();
        let painting = serde_json::json!({ "width": 100, "height": 100, "palette": ["#ffffff"], "x": xs, "y": ys });
        let still = if other_painting { "copy_paint" } else { "layer_paint" };
        let book = serde_json::json!({
            "paintings": { "layer_paint": painting.clone(), "copy_paint": painting },
            "entities": { "layer": { "brush": 0.5, "forms": {
                "main": { "painting": "layer_paint" }, "still": { "painting": still }
            } } },
            "backplates": backplates,
            "scenes": [
                { "name": "living", "holds": { "layer": { "as": "main", "at": [0.0, 0.0], "size": size, "depth": 0.1, "effects": effects } } },
                { "name": "calm", "holds": { "layer": { "as": "still", "at": [0.0, 0.0], "size": size, "depth": 0.1 } } }
            ]
        });
        BrushworkEngine::from_book_value(&book, 1024).unwrap()
    }

    /// Steps at `moment` on storyboard position `sb` (640×480: unit 640, centre 320×240) and reads
    /// every stroke as `[p0x, p0y, px, py, radius, depth, alpha]`.
    fn strokes_at(eng: &mut BrushworkEngine, moment: f64, sb: f64) -> Vec<[f32; 7]> {
        eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(sb), false);
        eng.instance_bytes()
            .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
            .map(|c| {
                let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
                [f(0), f(4), f(8), f(12), f(16), f(20), f32::from(c[27])]
            })
            .collect()
    }

    fn near(got: f32, want: f32, what: &str) {
        assert!((got - want).abs() < 1e-2, "{what}: got {got}, want {want}");
    }

    #[test]
    fn layer_motion_moving_hold_effect_glides_to_and_fro_and_never_smears() {
        let fx = serde_json::json!([{ "move": [0.4, -0.2, 0.06], "duration": 10.0, "returns": true }]);
        let mut eng = layer_book(&[[50.0, 50.0]], serde_json::json!([]), fx, 0.1, false);
        // share = -cos(pi * t / duration) / 2: from -1/2 of the move, through rest, to +1/2, and back.
        for (m, share) in [(0.0, -0.5_f32), (5.0, 0.0), (10.0, 0.5), (20.0, -0.5), (1e6, -0.5)] {
            let s = strokes_at(&mut eng, m, 0.0)[0];
            near(s[2], 320.0 + 0.4 * share * 640.0, &format!("t={m} x"));
            near(s[3], 240.0 - 0.2 * share * 640.0, &format!("t={m} y"));
            near(s[5], 0.1 + 0.06 * share, &format!("t={m} depth"));
        }
        // One 60 fps frame stays within a stroke: it ribbons from where it was.
        strokes_at(&mut eng, 5.0, 0.0);
        let s = strokes_at(&mut eng, 5.0 + 1.0 / 60.0, 0.0)[0];
        assert!(s[0] != s[2] && (s[2] - s[0]).abs() < s[4], "a small step ribbons: {s:?}");
        // A step spanning the gap between strokes (still short of the legacy ribbon cap) never smears.
        let s = strokes_at(&mut eng, 5.3, 0.0)[0];
        assert_eq!([s[0], s[1]], [s[2], s[3]], "a cohesive glide is set down whole: {s:?}");

        // Effects that do not return, or have no duration, are left out (web `said.js`).
        let bad = serde_json::json!([
            { "move": [0.4, 0.0], "duration": 10.0 },
            { "move": [0.4, 0.0], "duration": 0.0, "returns": true },
            { "move": [0.4], "duration": 3.0, "returns": true }
        ]);
        let mut still = layer_book(&[[50.0, 50.0]], serde_json::json!([]), bad, 0.1, false);
        let s = strokes_at(&mut still, 0.0, 0.0)[0];
        assert_eq!([s[2], s[3]], [320.0, 240.0]);
    }

    #[test]
    fn layer_motion_anchored_sway_plants_the_ground_and_parallax_offsets_the_page() {
        let bp = serde_json::json!([{ "id": "layer", "sway": [0.03, 1.6, 0.9] }]);
        // a root at v = 0.95 (below the anchor) and a canopy stroke at the top row
        let mut eng = layer_book(&[[50.0, 95.0], [60.0, 0.0]], bp, serde_json::json!([]), 1.0, false);
        let mut canopy_moved = false;
        for i in 0..80 {
            let s = strokes_at(&mut eng, f64::from(i) * 0.173, 0.0);
            near(s[0][2], 320.0, "root x");
            near(s[0][3], 240.0 + 0.45 * 640.0, "root y");
            canopy_moved |= (s[1][2] - (320.0 + 0.1 * 640.0)).abs() > 2.0;
            assert!((s[1][2] - (320.0 + 0.1 * 640.0)).abs() <= 0.03 * 640.0 + 0.1);
        }
        assert!(canopy_moved, "the canopy sways");

        // Parallax: the cosine clock carries the whole layer in page units, at every depth alike.
        let bp = serde_json::json!([{ "id": "layer", "parallax": [0.02, 0.01], "parallaxDuration": 10.0 }]);
        let mut eng = layer_book(&[[50.0, 50.0]], bp, serde_json::json!([]), 1.0, false);
        let s = strokes_at(&mut eng, 0.0, 0.0)[0];
        near(s[2], 320.0 - 0.01 * 640.0, "parallax x at t=0");
        near(s[3], 240.0 - 0.005 * 640.0, "parallax y at t=0");
        let s = strokes_at(&mut eng, 10.0, 0.0)[0];
        near(s[2], 320.0 + 0.01 * 640.0, "parallax x at t=10");
    }

    #[test]
    fn layer_motion_pulse_fades_the_layer_off_and_back_without_ribboning() {
        let bp = serde_json::json!([{ "id": "layer", "opacity": 0.8, "pulse": [0.0, 1.0, 8.0] }]);
        let mut eng = layer_book(&[[50.0, 50.0], [20.0, 30.0]], bp, serde_json::json!([]), 1.0, false);
        let on = strokes_at(&mut eng, 2.0, 0.0);
        assert_eq!(on.len(), 2);
        assert_eq!(on[0][6], (232.0_f32 / 255.0 * 0.8 * 255.0).round(), "peak: opacity x pulse");
        let half = strokes_at(&mut eng, 0.0, 0.0);
        assert_eq!(half[0][6], (232.0_f32 / 255.0 * 0.4 * 255.0).round(), "midpoint: half");
        assert!(strokes_at(&mut eng, 6.0, 0.0).is_empty(), "trough: skipped");
        assert_eq!(eng.entity_bounds()[0].visible, 0);
        let back = strokes_at(&mut eng, 10.0, 0.0);
        assert_eq!(back.len(), 2);
        assert_eq!([back[1][0], back[1][1]], [back[1][2], back[1][3]], "fresh strokes, no stale ribbon");

        let hidden = serde_json::json!([{ "id": "layer", "visible": false }]);
        let mut eng = layer_book(&[[50.0, 50.0]], hidden, serde_json::json!([]), 1.0, false);
        assert!(strokes_at(&mut eng, 1.0, 0.0).is_empty());
    }

    #[test]
    fn layer_motion_zero_motion_and_unmatched_backplates_leave_the_book_as_it_was() {
        let rest = [[50.0, 50.0], [10.0, 80.0], [90.0, 5.0]];
        let mut legacy = layer_book(&rest, serde_json::json!([]), serde_json::json!([]), 1.12, false);
        let plain = serde_json::json!([
            { "id": "layer" },
            // web-only planes (no painted entity of that id) change nothing natively
            { "id": "ghost", "visible": false, "parallax": [0.05, 0.01] }
        ]);
        let mut layered = layer_book(&rest, plain, serde_json::json!([]), 1.12, false);
        assert!(layered.entities[0].layer_motion.is_some());
        for m in [0.0, 1.3, 47.0] {
            let (a, b) = (strokes_at(&mut legacy, m, 0.0), strokes_at(&mut layered, m, 0.0));
            assert_eq!(a.len(), b.len());
            for (sa, sb) in a.iter().zip(&b) {
                for k in 0..7 {
                    assert!((sa[k] - sb[k]).abs() < 1e-3, "t={m} field {k}: {sa:?} vs {sb:?}");
                }
            }
        }
    }

    #[test]
    fn layer_motion_same_painting_scene_change_cross_fades_in_place() {
        let rest = [[50.0, 50.0], [10.0, 80.0], [90.0, 5.0]];
        let at_rest: Vec<[f32; 2]> = rest
            .iter()
            .map(|p| [320.0 + (p[0] as f32 / 100.0 - 0.5) * 640.0, 240.0 + (p[1] as f32 / 100.0 - 0.5) * 640.0])
            .collect();
        let mut same = layer_book(&rest, serde_json::json!([{ "id": "layer" }]), serde_json::json!([]), 1.0, false);
        for sb in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let s = strokes_at(&mut same, 3.7, sb);
            for (k, want) in at_rest.iter().enumerate() {
                near(s[k][2], want[0], &format!("sb={sb} stroke {k} x"));
                near(s[k][3], want[1], &format!("sb={sb} stroke {k} y"));
            }
        }
        // Two different paintings still disperse through the morph, as before.
        let mut other = layer_book(&rest, serde_json::json!([]), serde_json::json!([]), 1.0, true);
        let s = strokes_at(&mut other, 3.7, 0.5);
        let spread: f32 = s.iter().zip(&at_rest).map(|(g, w)| (g[2] - w[0]).hypot(g[3] - w[1])).sum();
        assert!(spread > 5.0, "a real morph disperses (spread {spread})");
    }

    // ---- Entity ranges, picking and id-addressed overrides ----

    /// One-scene book: each `(id, painting, hold)` gets its own 100×100 white painting (the given
    /// `x` / `y` / `o` fields) held as `main` at size 1, so in a 640×480 frame a painting pixel
    /// `(50, 50)` held `at: [ax, ay]` lands at `(320 + 640·ax, 240 + 640·ay)` with radius ~3.5 px.
    fn pick_book(ents: &[(&str, Value, Value)]) -> BrushworkEngine {
        let (mut paintings, mut entities, mut holds) = (Map::new(), Map::new(), Map::new());
        for (id, painting, hold) in ents {
            let mut p = painting.clone();
            p["width"] = serde_json::json!(100);
            p["height"] = serde_json::json!(100);
            p["palette"] = serde_json::json!(["#ffffff"]);
            let key = format!("{id}_paint");
            paintings.insert(key.clone(), p);
            entities.insert(id.to_string(), serde_json::json!({ "brush": 0.5, "forms": { "main": { "painting": key } } }));
            let mut h = hold.clone();
            h["as"] = serde_json::json!("main");
            h["size"] = serde_json::json!(1.0);
            holds.insert(id.to_string(), h);
        }
        let book = serde_json::json!({
            "paintings": paintings, "entities": entities,
            "scenes": [{ "name": "s", "holds": holds }]
        });
        BrushworkEngine::from_book_value(&book, 1024).unwrap()
    }

    fn dot(at: [f64; 2], depth: f64) -> (Value, Value) {
        (serde_json::json!({ "x": [50], "y": [50] }), serde_json::json!({ "at": at, "depth": depth }))
    }

    fn frame_at(eng: &mut BrushworkEngine, moment: f64) {
        eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    }

    fn picked(eng: &BrushworkEngine, x: f32, y: f32, tolerance: f32) -> Option<&str> {
        eng.pick_entity(x, y, tolerance).and_then(|i| eng.entity_id(i))
    }

    /// Ranges cover every instance exactly once, back to front, without gaps.
    fn assert_ranges_tile(eng: &BrushworkEngine) {
        let mut next = 0u32;
        for r in eng.entity_ranges() {
            assert_eq!(r.first, next, "ranges are contiguous: {:?}", eng.entity_ranges());
            assert!(r.count > 0);
            next += r.count;
        }
        assert_eq!(next as usize, eng.instance_count());
    }

    #[test]
    fn entity_ranges_follow_draw_order_and_picks_take_the_topmost_overlap_then_reverse() {
        let (bp, bh) = dot([0.0, 0.0], 0.5);
        let (fp, fh) = dot([0.01, 0.0], 0.0);
        let mut eng = pick_book(&[("back", bp.clone(), bh.clone()), ("front", fp.clone(), fh.clone())]);
        frame_at(&mut eng, 0.0);
        assert_ranges_tile(&eng);
        let (back, front) = (eng.entity_index_of("back").unwrap(), eng.entity_index_of("front").unwrap());
        let owners: Vec<u32> = eng.entity_ranges().iter().map(|r| r.entity_index).collect();
        assert_eq!(owners, vec![back as u32, front as u32], "farther first");

        // back at x=320, front at x=326.4, both ~3.5 px: 323.2 is under both, the later one wins.
        assert_eq!(picked(&eng, 323.2, 240.0, 0.0), Some("front"));
        assert_eq!(picked(&eng, 317.5, 240.0, 0.0), Some("back"), "only the lower stroke covers here");
        assert_eq!(picked(&eng, 360.0, 240.0, 4.0), None);

        // Tolerance reaches just past the footprint, nearest wins, and is clamped.
        // (rest dabs lie along angle 0, so straight down from the centre the reach is the radius,
        // shrunk by depth exactly as the shader does: depth 0 → depth_t = 0.25 / 1.35)
        let r = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
        let edge = 240.0 + r * (1.0 - 0.25 * 0.22 * (0.25 / 1.35));
        assert_eq!(picked(&eng, 326.4, edge + 1.5, 1.0), None);
        assert_eq!(picked(&eng, 326.4, edge + 1.5, 2.0), Some("front"));
        assert_eq!(picked(&eng, 326.4, edge + 50.0, 1e9), None, "tolerance clamps to 32 px");
        assert_eq!(picked(&eng, 326.4, edge + 1.5, f32::NAN), None, "NaN tolerance is 0");
        assert_eq!(picked(&eng, f32::NAN, 240.0, 4.0), None);

        // Reversal: swap the depths and the overlap belongs to the other entity.
        let (bh2, fh2) = (serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 }), serde_json::json!({ "at": [0.01, 0.0], "depth": 0.5 }));
        let mut flipped = pick_book(&[("back", bp, bh2), ("front", fp, fh2)]);
        frame_at(&mut flipped, 0.0);
        let owners: Vec<u32> = flipped.entity_ranges().iter().map(|r| r.entity_index).collect();
        assert_eq!(owners, vec![front as u32, back as u32]);
        assert_eq!(picked(&flipped, 323.2, 240.0, 0.0), Some("back"));

        // Identity: ids round-trip, an identity override draws the same bytes, unknown ids refuse.
        assert_eq!(eng.entity_id(front), Some("front"));
        assert_eq!(eng.entity_index_of("nobody"), None);
        let baseline = eng.instance_bytes().to_vec();
        assert!(eng.set_entity_override_by_id("front", 1.0, 1.0, 0.0, 0.0));
        frame_at(&mut eng, 0.0);
        assert_eq!(eng.instance_bytes(), baseline.as_slice());
        assert!(!eng.set_entity_override_by_id("nobody", 2.0, 1.0, 0.0, 0.0));
        assert!(!eng.set_entity_override(99, 2.0, 1.0, 0.0, 0.0));
    }

    #[test]
    fn picks_follow_the_shader_capsule_for_elongated_rest_dabs_and_capped_long_ribbons() {
        // A vertical (a = 90°), fully elongated (rl = 28) rest dab: reaches well past its radius
        // along its angle, but not across it.
        let dab = serde_json::json!({ "x": [50], "y": [50], "a": [90], "rl": [28] });
        let mut eng = pick_book(&[("dab", dab, serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 }))]);
        frame_at(&mut eng, 0.0);
        let r = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
        let r_eff = r * (1.0 - 0.25 * 0.22 * (0.25 / 1.35));
        let half = r_eff * (0.28 + 1.05);
        assert_eq!(picked(&eng, 320.0, 240.0 + r_eff + half - 0.3, 0.0), Some("dab"), "along the dab");
        assert_eq!(picked(&eng, 320.0 + r_eff + 0.5, 240.0, 0.0), None, "across it, only the radius");

        // A long ribbon (p0 → p1 = 200 px): the shader draws a centred capsule capped at 4.5 radii,
        // so its far ends are empty space.
        let off = 0;
        let b = &mut eng.instance_bytes;
        b[off..off + 4].copy_from_slice(&120.0_f32.to_le_bytes());
        b[off + 4..off + 8].copy_from_slice(&240.0_f32.to_le_bytes());
        b[off + 8..off + 12].copy_from_slice(&320.0_f32.to_le_bytes());
        let cap = r_eff * 4.5;
        assert_eq!(picked(&eng, 220.0 - cap - r_eff + 0.3, 240.0, 0.0), Some("dab"));
        assert_eq!(picked(&eng, 125.0, 240.0, 0.0), None, "p0 end is not painted");
        assert_eq!(picked(&eng, 315.0, 240.0, 0.0), None, "p1 end is not painted");
    }

    #[test]
    fn picks_fall_through_gaps_and_zero_alpha_strokes_and_track_moved_and_hidden_entities() {
        let (gp, gh) = dot([0.0, 0.0], 0.5);
        let fence = serde_json::json!({ "x": [30, 70], "y": [50, 50] });
        let veil = serde_json::json!({ "x": [50], "y": [50], "o": [0] });
        let mut eng = pick_book(&[
            ("ground", gp, gh),
            ("fence", fence, serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 })),
            ("veil", veil, serde_json::json!({ "at": [0.0, 0.0], "depth": -0.5 })),
        ]);
        frame_at(&mut eng, 0.0);
        assert_ranges_tile(&eng);
        let veil_idx = eng.entity_index_of("veil").unwrap() as u32;
        let veil_range = *eng.entity_ranges().last().unwrap();
        assert_eq!(veil_range.entity_index, veil_idx, "the veil is drawn last");
        assert_eq!(eng.instance_bytes()[veil_range.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES + 27], 0);

        // Fence posts at x=192 and x=448; the clear gap between them (and the invisible veil over
        // it) lets the ground stroke underneath be hit.
        assert_eq!(picked(&eng, 320.0, 240.0, 2.0), Some("ground"));
        assert_eq!(picked(&eng, 192.0, 240.0, 2.0), Some("fence"));
        assert_eq!(picked(&eng, 448.0, 240.0, 0.0), Some("fence"));
        assert_eq!(picked(&eng, 256.0, 240.0, 2.0), None, "the gap itself is empty");

        // Moved: a preview offset carries the hit and the bounds with it; cancel puts both back.
        let ground = eng.entity_index_of("ground").unwrap();
        let rest_bounds = eng.entity_bounds()[ground];
        assert!(eng.set_entity_override_by_id("ground", 1.0, 1.0, 0.1, 0.0));
        frame_at(&mut eng, 0.0);
        assert_ranges_tile(&eng);
        assert_eq!(picked(&eng, 320.0, 240.0, 2.0), None);
        assert_eq!(picked(&eng, 384.0, 240.0, 0.0), Some("ground"));
        near(eng.entity_bounds()[ground].min_x, rest_bounds.min_x + 64.0, "moved bounds");

        // Hidden: a zero-alpha preview emits nothing for it, so it cannot be hit.
        assert!(eng.set_entity_override_by_id("ground", 1.0, 0.0, 0.0, 0.0));
        frame_at(&mut eng, 0.0);
        assert_ranges_tile(&eng);
        assert!(eng.entity_ranges().iter().all(|r| r.entity_index as usize != ground));
        assert_eq!(eng.entity_bounds()[ground].visible, 0);
        assert_eq!(picked(&eng, 320.0, 240.0, 2.0), None);

        eng.clear_all_entity_overrides();
        frame_at(&mut eng, 0.0);
        assert_eq!(picked(&eng, 320.0, 240.0, 2.0), Some("ground"));
        assert_eq!(eng.entity_bounds()[ground], rest_bounds);
    }

    #[test]
    fn preview_and_cancel_forget_only_the_edited_entitys_ribbon_trail() {
        let (ep, eh) = dot([0.0, 0.0], 0.0);
        // A slow drifter ribbons from frame to frame (well inside the ribbon cap).
        let mut book_ents = vec![("edited", ep, eh)];
        book_ents.push(("drifter", serde_json::json!({ "x": [50], "y": [50] }), serde_json::json!({ "at": [0.0, 0.3], "depth": 0.5 })));
        let mut eng = pick_book(&book_ents);
        let drifter = eng.entity_index_of("drifter").unwrap();
        let drift_form = &mut eng.entities[drifter].forms[0];
        drift_form.runs = Some(RunMotion { by_x: 1.0, by_y: 0.0, speed: 0.01, round: true });

        let stroke_of = |eng: &BrushworkEngine, id: &str| -> [f32; 4] {
            let idx = eng.entity_index_of(id).unwrap() as u32;
            let r = eng.entity_ranges().iter().find(|r| r.entity_index == idx).unwrap();
            let c = &eng.instance_bytes()[r.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES..];
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            [f(0), f(4), f(8), f(12)]
        };
        let ribbons = |s: [f32; 4]| s[0] != s[2] || s[1] != s[3];

        frame_at(&mut eng, 1.0);
        frame_at(&mut eng, 1.0 + 1.0 / 60.0);
        assert!(ribbons(stroke_of(&eng, "drifter")));

        // A 6.4 px preview nudge is under the ribbon cap, yet the edited stroke is set down whole.
        assert!(eng.set_entity_override_by_id("edited", 1.0, 1.0, 0.01, 0.0));
        frame_at(&mut eng, 1.0 + 2.0 / 60.0);
        let s = stroke_of(&eng, "edited");
        assert!(!ribbons(s), "no stale ribbon after preview: {s:?}");
        near(s[2], 326.4, "previewed x");
        assert!(ribbons(stroke_of(&eng, "drifter")), "other entities keep their trail");

        // Re-sending the same preview keeps trails; cancel sets it down whole at rest again.
        assert!(eng.set_entity_override_by_id("edited", 1.0, 1.0, 0.01, 0.0));
        assert_eq!(eng.prev_slots[eng.entities[eng.entity_index_of("edited").unwrap()].forms[0].prev_slot_idx.unwrap()].valid_len, 1);
        eng.clear_all_entity_overrides();
        frame_at(&mut eng, 1.0 + 3.0 / 60.0);
        let s = stroke_of(&eng, "edited");
        assert!(!ribbons(s), "no stale ribbon after cancel: {s:?}");
        near(s[2], 320.0, "cancelled x");
        assert!(ribbons(stroke_of(&eng, "drifter")));
    }

    #[test]
    fn entity_ranges_and_picks_reflect_only_instances_the_budget_kept() {
        // 1022 one-dot entities, a three-dot comb and a far one-dot `late` drawn last: 1026 dots
        // halve (every other dot) to 1022 + 2 + 1, and the 1024-instance budget then drops `late`.
        let mut ents: Vec<(String, Value, Value)> = (0..1022)
            .map(|k| {
                let (p, h) = dot([0.0, 0.0], 0.0);
                (format!("e{k:04}"), p, h)
            })
            .collect();
        ents.push(("comb".into(), serde_json::json!({ "x": [20, 50, 80], "y": [50, 50, 50] }), serde_json::json!({ "at": [0.0, -0.3], "depth": 0.0 })));
        let (lp, lh) = dot([0.4, 0.3], -1.0);
        ents.push(("late".into(), lp, lh));
        let borrowed: Vec<(&str, Value, Value)> = ents.iter().map(|(id, p, h)| (id.as_str(), p.clone(), h.clone())).collect();
        let mut eng = pick_book(&borrowed);
        frame_at(&mut eng, 0.0);

        assert_eq!(eng.instance_count(), 1024);
        assert_ranges_tile(&eng);
        assert_eq!(eng.entity_ranges().len(), 1023, "`late` emitted nothing and has no range");
        let late = eng.entity_index_of("late").unwrap();
        assert!(eng.entity_ranges().iter().all(|r| r.entity_index as usize != late));
        assert_eq!(eng.entity_bounds()[late].visible, 0);
        assert_eq!(picked(&eng, 320.0 + 256.0, 240.0 + 192.0, 4.0), None, "a dropped entity cannot be hit");

        // The comb kept its outer teeth (x=128, x=512) and lost the middle one (x=320).
        let comb = eng.entity_index_of("comb").unwrap();
        assert_eq!(eng.entity_ranges().iter().find(|r| r.entity_index as usize == comb).unwrap().count, 2);
        assert_eq!(picked(&eng, 128.0, 48.0, 0.0), Some("comb"));
        assert_eq!(picked(&eng, 512.0, 48.0, 0.0), Some("comb"));
        assert_eq!(picked(&eng, 320.0, 48.0, 4.0), None, "a dot the budget skipped cannot be hit");

        // The pile at the centre belongs to whichever of its entities was drawn last.
        let top = eng.entity_ranges().iter().rev().find(|r| r.entity_index as usize != comb).unwrap().entity_index;
        assert_eq!(eng.pick_entity(320.0, 240.0, 0.0), Some(top as usize));
    }
}

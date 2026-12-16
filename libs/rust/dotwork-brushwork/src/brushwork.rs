//! Pure, zero-I/O, zero-GPU single-source Brushwork choreography & brushstroke instance engine.
//!
//! Written **once** in safe Rust and shared across:
//! - Apple (iOS / iPadOS / macOS Metal) via `dotwork-player-ffi` C ABI
//! - Android (Compose / GLES3 / Vulkan) via `dotwork-player-ffi` JNI / C ABI
//! - Web (WebGPU / WebGL2) via `dotwork-wasm` (`WasmBrushworkEngine`)
//!
//! Emits tight 48-byte per-brushstroke instances (`BRUSHWORK_INSTANCE_STRIDE_BYTES`) and
//! 24-float (96-byte) `BrushworkParams` uniforms matching the single-source WGSL shaders
//! (`brushwork_strokes.wgsl` + `brushwork_bloom_h.wgsl` + `brushwork_bloom_v.wgsl` +
//! `brushwork_present.wgsl`) owned by `dotwork-brushwork::shaders` and compiled via Naga.
//!
//! All entity, form, painting, and previous-position buffers are indexed by `usize` and pre-sized
//! at load time so [`BrushworkEngine::step`] performs **zero heap allocations per frame** on the
//! 60/120fps hot path (verified by `tests/brushwork_alloc.rs`).

use std::f32::consts::PI;
use std::f64::consts::TAU;

mod bones;
mod fields;
mod loader;
mod looks;
mod picking;
#[cfg(test)]
mod tests;
mod flight;
mod layer_motion;
mod passage;
mod path;
mod quat;
mod schema;
mod stream;
mod stroke_motion;
mod transition;

use dotwork_runtime::eval::motion::Phase;
use bones::SwingMotion;
use fields::{
    apply_flows, apply_root_pin, sample_catmull_rom, FlowOp, MaterialProfile, ThreadSpec,
};
use flight::{FlightTrack, LocalLook};
use layer_motion::{LayerFrame, LayerMotion};
use passage::{Choice, HoldRules, Passages, Rule};
use path::{FlowPath, PACE_SPREAD};
use quat::slerp_mat3;
use stream::Streams;
use stroke_motion::{AuthoredStrokes, StrokeControls};
pub use fields::{canonical_procedural_shape, ALL_PROCEDURAL_PARAM_KEYS};
pub use loader::uncovered_image_backplates;
pub use looks::{
    is_native_book_style_key, native_gaps, validate_native_book_style_entry, NativeGap,
    NATIVE_BOOK_STYLE_KEYS,
};
pub use transition::{TransitionMode, TransitionSettings, WindField};

/// Most `effects` (`move`, `duration`, `returns: true`) one hold carries; more are ignored.
const MAX_HOLD_EFFECTS: usize = 4;
/// Most live anchor targets a `Thread` hold's `follows` list binds to.
const MAX_THREAD_FOLLOWS: usize = 16;

/// Fixed 48-byte per-instance stride matching `brushwork_strokes.wgsl` (8 attributes):
/// - `0..8`   `p0: vec2<f32>` (tail px)
/// - `8..16`  `p1: vec2<f32>` (head px)
/// - `16..24` `size_depth: vec2<f32>` (`radius_px`, `depth`)
/// - `24..28` `color: unorm8x4` (`r, g, b, a`)
/// - `28..32` `brush: unorm8x4` (`elong`, `rest_angle`, `seed`, `focus`) — never overloaded with bend
/// - `32..40` `motion: vec2<f32>` (`bend_px` signed tail bend in px, `motion_blend` smooth 0..1)
/// - `40..44` `taper: unorm8x4` (`tail_taper`, `softness`, `bristle`, `impasto`)
/// - `44..48` `material: unorm8x4` (`material_kind`, `glow_mul`, `roughness`, `reserved`)
pub const BRUSHWORK_INSTANCE_STRIDE_BYTES: usize = 48;

/// Number of `f32` values in `BrushworkParams` uniform block (`6 x vec4<f32>` = 96 bytes):
/// - `[0..4]`   `ground_rgb` (xyz), `darker` (w)
/// - `[4..8]`   `smaller`, `dark_from`, `dark_over`, `glow`
/// - `[8..12]`  `relief`, `bristle`, `paper`, `matte`
/// - `[12..16]` `bloom_threshold`, `bloom_intensity`, `saturation`, `contrast`
/// - `[16..20]` `key_light_xyz`, `specular`
/// - `[20..24]` `ambient_tint_rgb`, `transparent`
pub const BRUSHWORK_PARAMS_F32_COUNT: usize = 24;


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
    uz: Vec<f32>,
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
    /// Composable authored spatial field ops (`Flow(...)` -> `orbit`, `torus`, `wander`, `wave`,
    /// `twist`, `pulse`, `swell`, `curl`), evaluated in order in `f64` phase space.
    flows: Vec<FlowOp>,
    /// Declarative material response profile (`Solid`, `Flex`, `Flow`, `Loose`, `SoftCluster`).
    material: MaterialProfile,
    /// Optional live 3D `Thread` specification (sampled along live `follows` anchor entities).
    thread: Option<ThreadSpec>,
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
///
/// Layout is `#[repr(C)]`: `dotwork_brushwork_entity_ranges_ptr` hands this slice across the C ABI
/// as `DotworkBrushworkEntityRange` (three `uint32_t`, 12 bytes, 4-byte aligned).
#[repr(C)]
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
    rotation_rad: f32,
    depth_offset: f32,
    visible: Option<bool>,
    /// True when the entity is actively highlighted/isolated in Studio: exempts it from
    /// `highlight_hide` / `highlight_dim` WITHOUT ever overriding user `visible: false`.
    highlight_keep: bool,
    /// Studio highlight-isolate non-selected hide flag (entity-local, never cascades to children
    /// and never collides with user `visible` preview).
    highlight_hide: bool,
    /// Studio highlight-dim non-selected dim flag (entity-local 0.16 multiplier, never cascades or
    /// compounds across nested ancestor chains).
    highlight_dim: bool,
    brush_override: Option<f32>,
    dots_override: Option<usize>,
}

impl Default for BrushworkEntityOverride {
    fn default() -> Self {
        Self {
            active: false,
            scale_mul: 1.0,
            alpha_mul: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation_rad: 0.0,
            depth_offset: 0.0,
            visible: None,
            highlight_keep: false,
            highlight_hide: false,
            highlight_dim: false,
            brush_override: None,
            dots_override: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SceneHold {
    entity_idx: usize,
    parent_entity_idx: Option<usize>,
    form_idx: usize,
    order: i32,
    at_x: f32,
    at_y: f32,
    size: f32,
    depth: f32,
    /// True when the hold authored an explicit `depth:` (independent of parent `depth_offset`).
    has_explicit_depth: bool,
    alpha: f32,
    /// Authored own alpha (independent of parent `visible: false` / `alpha`) so toggling a hidden
    /// parent to `visible: true` restores children to their exact authored alpha.
    own_alpha: f32,
    follows: [u16; MAX_THREAD_FOLLOWS],
    follows_len: u8,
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
    /// Optional per-hold `.pc` `brush:` override (falls back to form `brush_scale`).
    brush_override: Option<f32>,
    /// Optional per-hold `.pc` `dots:` cap (clamped to the painting's available dot count).
    dots_override: Option<usize>,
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
    ground_rgb: Option<[f32; 3]>,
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

/// Maximum number of concurrent theme role colour remaps (matches web `painter.js` `roleFrom[8]`).
pub(super) const MAX_ROLE_REMAPS: usize = 8;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct RoleRemapEntry {
    from: [f32; 3],
    from_l: f32,
    from_sat: f32,
    from_chrom: [f32; 3],
    src_l: f32,
    to: [f32; 3],
}

/// Precomputed fixed-capacity zero-alloc role colour remap table applied per stroke in `step()`.
/// Reproduces the exact chromaticity + luminance-preserving remap from web `painter.js`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct RoleRemapTable {
    entries: [RoleRemapEntry; MAX_ROLE_REMAPS],
    len: usize,
}

impl RoleRemapTable {
    pub(super) fn clear(&mut self) {
        self.len = 0;
    }

    pub(super) fn push(&mut self, from: [f32; 3], to: [f32; 3]) {
        if self.len >= MAX_ROLE_REMAPS {
            return;
        }
        let from_l = from[0] * 0.299 + from[1] * 0.587 + from[2] * 0.114;
        let from_max = from[0].max(from[1]).max(from[2]);
        let from_min = from[0].min(from[1]).min(from[2]);
        let from_sat = if from_max > 0.001 {
            (from_max - from_min) / from_max
        } else {
            0.0
        };
        let denom = from_l.max(0.12);
        self.entries[self.len] = RoleRemapEntry {
            from,
            from_l,
            from_sat,
            from_chrom: [from[0] / denom, from[1] / denom, from[2] / denom],
            src_l: from_l.max(0.05),
            to,
        };
        self.len += 1;
    }

    #[inline]
    pub(super) fn remap_rgb(&self, rgb: [u8; 3]) -> [u8; 3] {
        if self.len == 0 {
            return rgb;
        }
        let c = [
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
        ];
        let cur_l = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
        let cur_max = c[0].max(c[1]).max(c[2]);
        let cur_min = c[0].min(c[1]).min(c[2]);
        let cur_sat = if cur_max > 0.001 {
            (cur_max - cur_min) / cur_max
        } else {
            0.0
        };
        let c_denom = cur_l.max(0.12);
        let c_chrom = [c[0] / c_denom, c[1] / c_denom, c[2] / c_denom];

        let mut best_dist = 10.0_f32;
        let mut best_idx: Option<usize> = None;
        for i in 0..self.len {
            let e = &self.entries[i];
            let dr = c[0] - e.from[0];
            let dg = c[1] - e.from[1];
            let db = c[2] - e.from[2];
            let rgb_dist = (dr * dr * 0.299 + dg * dg * 0.587 + db * db * 0.114).sqrt();
            let mut dist = rgb_dist;
            if e.from_sat > 0.12 && cur_sat > 0.10 {
                let cr = c_chrom[0] - e.from_chrom[0];
                let cg = c_chrom[1] - e.from_chrom[1];
                let cb = c_chrom[2] - e.from_chrom[2];
                let ch_dist = (cr * cr + cg * cg + cb * cb).sqrt() * 0.34
                    + (cur_l - e.from_l).abs() * 0.18;
                dist = rgb_dist.min(ch_dist);
            }
            if dist < best_dist {
                best_dist = dist;
                best_idx = Some(i);
            }
        }
        let Some(idx) = best_idx else {
            return rgb;
        };
        if best_dist >= 0.42 {
            return rgb;
        }
        let t = ((0.42 - best_dist) / (0.42 - 0.06)).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t);
        let e = &self.entries[idx];
        let shade = (cur_l / e.src_l).clamp(0.35, 1.55);
        let out_r = c[0] + ((e.to[0] * shade).clamp(0.0, 1.0) - c[0]) * w;
        let out_g = c[1] + ((e.to[1] * shade).clamp(0.0, 1.0) - c[1]) * w;
        let out_b = c[2] + ((e.to[2] * shade).clamp(0.0, 1.0) - c[2]) * w;
        [
            (out_r * 255.0).round().clamp(0.0, 255.0) as u8,
            (out_g * 255.0).round().clamp(0.0, 255.0) as u8,
            (out_b * 255.0).round().clamp(0.0, 255.0) as u8,
        ]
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
    scratch_eff_depth: Vec<f32>,
    scratch_eff_delta_depth: Vec<f32>,
    scratch_eff_delta_at: Vec<[f32; 2]>,
    scratch_eff_hidden: Vec<bool>,
    scratch_eff_alpha_mul: Vec<f32>,
    scratch_eff_scale_mul: Vec<f32>,
    scratch_demand: Vec<usize>,
    scratch_quota: Vec<usize>,
    scratch_live_pos: Vec<[f32; 3]>,
    scratch_thread_anchors: Vec<[f32; 3]>,

    /// Immutable authored baseline look captured at load time for instant `clear_preview_patch`.
    authored_look: looks::BaseBookLook,
    /// Raw authored `book.look` JSON map so preview overlays merge identically to `.pc` commit.
    authored_look_raw: serde_json::Map<String, serde_json::Value>,
    /// Authored root `transparent` flag so preview look merges preserve alpha transparency.
    authored_transparent: bool,
    /// Optional declarative `PaintStyle` uniform tail (`params_f32[8..24]`).
    paint_style_params: [f32; 16],
    /// Resolved depth attenuation `[darker, smaller, dark_from, dark_over]` (`params_f32[3..7]`).
    depth_params: [f32; 4],
    /// Authored `Book` look glow intensity (`params_f32[7]`, default `0.18`).
    glow: f32,
    /// Resolved `wideBy` stroke width multiplier from canonical `looks.json` (default `1.0`).
    look_wide_by: f32,
    /// Resolved `strength` global alpha multiplier from canonical `looks.json` (default `1.0`).
    look_strength: f32,
    /// Resolved `vary` deterministic per-dot size variance from canonical look (default `0.0`).
    look_vary: f32,
    /// Authored role anchor defaults from `book.roleDefaults` (or `book.palette` fallback).
    role_defaults: Vec<(String, [f32; 3])>,
    /// Durable runtime role overrides set via `set_role_override` (survives `clear_preview_patch`).
    durable_role_overrides: std::collections::BTreeMap<String, [f32; 3]>,
    /// Live preview role overrides set via `apply_preview_patch({ roles })` (cleared by `clear_preview_patch`).
    preview_role_overrides: std::collections::BTreeMap<String, Option<[f32; 3]>>,
    /// Precomputed zero-alloc role remap table evaluated per stroke on `step()`.
    role_remaps: RoleRemapTable,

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
            let dt_clean = if dt.is_finite() { dt.max(0.0) as f32 } else { 0.0 };
            if dt_clean == 0.0 {
                p
            } else {
                let rate = (dt_clean.max(0.001) * 3.5).min(1.0);
                p + (1.0 - p) * rate
            }
        };
        self.nav = Some((from, to, p));
        Pair { a: from, b: to, raw: p, at: p, route: Some((from, to)), authored }
    }

    fn frame(&mut self, time: f64, dt: f64, width: f64, height: f64, calm: bool, target: Target<'_>) -> BrushworkStepSummary {
        let w = (width as f32).max(1.0);
        let h = (height as f32).max(1.0);
        let dt_raw = if dt.is_finite() { dt.max(0.0) as f32 } else { 0.0 };
        let paused = dt_raw == 0.0;
        let dt_f = dt_raw.clamp(0.001, 0.05);
        // Bones keep the moment in f64 so their round stays exact over long sessions.
        let moment = if calm { time * 0.25 } else { time };
        let t = moment as f32;

        // Update spring-smoothed pointer wind-wake velocity & energy (strictly frozen when dt == 0.0).
        if !paused {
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
        }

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
            self.params_f32 = pack_params_full(
                self.default_ground,
                self.depth_params,
                self.glow,
                &self.paint_style_params,
            );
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
            let same_undirected = matches!(
                (self.route, pair.route),
                (Some((a1, b1)), Some((a2, b2)))
                    if (a1 == a2 && b1 == b2) || (a1 == b2 && b1 == a2)
            );
            self.route = pair.route;
            if let Some((from, to)) = pair.route {
                self.route_secs = self.passage_secs(from, to);
            }
            // Reversible mid-transition continuity: reversing `(A, B) <-> (B, A)` preserves
            // FlightTrack velocity instead of wiping trails!
            if !same_undirected {
                self.forget_all_trails();
            }
        }
        let (idx_a, idx_b, raw_blend, scene_float) = (pair.a, pair.b, pair.raw, pair.at);
        // Authored passage clock: seconds into the passage and its preset (only `idx_b`'s change).
        let clock: Option<(f32, Rule)> =
            pair.authored.then(|| (raw_blend * self.route_secs, self.passages.preset(self.scenes[idx_b].change)));
        // The scene-wide blend (ground, the scene on show, budget): the preset's own timing.
        let scene_raw = clock.map_or(raw_blend, |(t, base)| base.local(t, base.seconds()));
        let blend = scene_raw * scene_raw * (3.0 - 2.0 * scene_raw);

        let ground = {
            let ga = self.scenes[idx_a].ground_rgb.unwrap_or(self.default_ground);
            let gb = self.scenes[idx_b].ground_rgb.unwrap_or(self.default_ground);
            [
                mix(ga[0], gb[0], blend),
                mix(ga[1], gb[1], blend),
                mix(ga[2], gb[2], blend),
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

        // Pre-compute post-motion effective ancestor + own transform ONCE per entity (zero alloc)
        // BEFORE painter's sort, live 3D `Thread` anchor lookup, visible-dot quota budgeting, and emission!
        let max_hops = self.entities.len().max(1);
        for &e_idx in &self.scratch_ordered {
            let ha = self.scratch_hold_a[e_idx].map(|i| holds_a[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| holds_b[i]);
            let (base_x, base_y, base_d) = match (ha, hb) {
                (Some(a), Some(b)) => (
                    mix(a.at_x, b.at_x, blend),
                    mix(a.at_y, b.at_y, blend),
                    mix(a.depth, b.depth, blend),
                ),
                (Some(a), None) => (a.at_x, a.at_y, a.depth),
                (None, Some(b)) => (b.at_x, b.at_y, b.depth),
                (None, None) => (0.0, 0.0, 0.0),
            };
            let (mut eff_x, mut eff_y, mut eff_d) = (base_x, base_y, base_d);
            let mut eff_scale = 1.0_f32;
            let mut eff_alpha_mul = 1.0_f32;
            let mut eff_hidden = false;
            let mut ancestor_force_show = false;

            let active_hold = hb.or(ha);
            let mut inherits_parent_depth = active_hold.is_some_and(|h| !h.has_explicit_depth);
            if let Some(mut pid) = active_hold.and_then(|h| h.parent_entity_idx) {
                let active_scene_holds = if hb.is_some() { holds_b } else { holds_a };
                let mut hops = 0usize;
                while hops < max_hops {
                    hops += 1;
                    let pov = self.entity_overrides[pid];
                    let ph_opt = active_scene_holds.iter().find(|h| h.entity_idx == pid);
                    if pov.active {
                        if pov.visible == Some(false) {
                            eff_hidden = true;
                        } else if pov.visible == Some(true) {
                            ancestor_force_show = true;
                        }
                        if let Some(ph) = ph_opt {
                            eff_x = ph.at_x + pov.offset_x + (eff_x - ph.at_x) * pov.scale_mul;
                            eff_y = ph.at_y + pov.offset_y + (eff_y - ph.at_y) * pov.scale_mul;
                        } else {
                            eff_x += pov.offset_x;
                            eff_y += pov.offset_y;
                        }
                        eff_scale *= pov.scale_mul;
                        if inherits_parent_depth {
                            eff_d += pov.depth_offset;
                        }
                        eff_alpha_mul *= pov.alpha_mul;
                    }
                    if let Some(ph) = ph_opt {
                        if ph.has_explicit_depth {
                            inherits_parent_depth = false;
                        }
                        match ph.parent_entity_idx {
                            Some(next_pid) if next_pid != pid => pid = next_pid,
                            _ => break,
                        }
                    } else {
                        break;
                    }
                }
            }

            let ov = self.entity_overrides[e_idx];
            if ov.active {
                if ov.visible == Some(false) {
                    eff_hidden = true;
                } else if !eff_hidden {
                    if ov.highlight_hide && !ov.highlight_keep {
                        eff_hidden = true;
                    } else if ov.visible == Some(true) {
                        eff_hidden = false;
                    }
                }
                eff_alpha_mul *= ov.alpha_mul;
                if ov.highlight_dim && !ov.highlight_keep {
                    eff_alpha_mul *= 0.16;
                }
                eff_scale *= ov.scale_mul;
                eff_x += ov.offset_x;
                eff_y += ov.offset_y;
                eff_d += ov.depth_offset;
            }
            if ancestor_force_show && !eff_hidden {
                // When a hidden parent is previewed `visible: true`, restore children whose OWN
                // authored visibility was not `false` (`own_alpha > 0.008`), preserving `eff_alpha_mul`.
                if let Some(h) = active_hold {
                    if h.alpha <= 0.008 && h.own_alpha > 0.008 {
                        eff_alpha_mul = -(h.own_alpha * eff_alpha_mul).max(0.0);
                    }
                }
            }

            let sw = match (ha, hb) {
                (Some(a), Some(b)) if a.is_moving() || b.is_moving() => {
                    let (sa, sb) = (a.swayed(moment), b.swayed(moment));
                    [mix(sa[0], sb[0], blend), mix(sa[1], sb[1], blend), mix(sa[2], sb[2], blend)]
                }
                (Some(h), None) | (None, Some(h)) if h.is_moving() => h.swayed(moment),
                _ => [0.0; 3],
            };
            self.scratch_eff_delta_at[e_idx] = [eff_x - base_x, eff_y - base_y];
            self.scratch_eff_delta_depth[e_idx] = eff_d - base_d;
            self.scratch_eff_depth[e_idx] = eff_d + sw[2];
            self.scratch_eff_scale_mul[e_idx] = eff_scale;
            self.scratch_eff_alpha_mul[e_idx] = eff_alpha_mul;
            self.scratch_eff_hidden[e_idx] = eff_hidden;
            self.scratch_live_pos[e_idx] = [eff_x + sw[0], eff_y + sw[1], eff_d + sw[2]];
        }

        // Post-motion painter's sort over active union of holds (strictly zero heap allocations:
        // total deterministic tie-breaker on `(eff_depth, order, entity_idx)` makes `sort_unstable_by`
        // 100% deterministic AND guaranteed O(1) stack / 0 heap allocs for any entity count).
        let hold_a_ref = &self.scratch_hold_a;
        let hold_b_ref = &self.scratch_hold_b;
        let eff_depth_ref = &self.scratch_eff_depth;
        self.scratch_ordered.sort_unstable_by(|&ea, &eb| {
            let ha = hold_a_ref[ea]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[ea].map(|i| holds_b[i]));
            let hb = hold_a_ref[eb]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[eb].map(|i| holds_b[i]));
            match (ha, hb) {
                (Some(a), Some(b)) => {
                    let da = eff_depth_ref[ea];
                    let db = eff_depth_ref[eb];
                    db.total_cmp(&da)
                        .then_with(|| a.order.cmp(&b.order))
                        .then_with(|| ea.cmp(&eb))
                }
                _ => ea.cmp(&eb),
            }
        });

        // A direct passage (not the explicit `original` preview) crossfades a shared key between
        // two distinct paintings in place: both drawn on one placement, neither dispersed.
        let paired_route =
            pair.route.is_some() && !(clock.is_none() && self.transition.mode == TransitionMode::Original);

        // This hold's own progress, transition and wind. Authored: its phase's rule (source
        // exit, destination enter, destination change), else the passage preset, on the
        // passage clock; a hold that stays on its painting keeps gliding even when told to cut.
        // Otherwise the one live transition moves every hold on the shared progress. The budget
        // and the emitter share it, so a hold asks for exactly the dots it then draws.
        #[allow(clippy::too_many_arguments)]
        #[inline]
        fn hold_clock<'w>(
            entities: &[EntityDef],
            passages: &'w Passages,
            live_wind: &'w WindField,
            live: TransitionSettings,
            clock: Option<(f32, Rule)>,
            raw_blend: f32,
            e_idx: usize,
            ha: Option<SceneHold>,
            hb: Option<SceneHold>,
        ) -> (f32, TransitionSettings, &'w WindField) {
            match clock {
                Some((t, base)) => {
                    let phase = Phase::of(ha.is_some(), hb.is_some());
                    let owner = if phase == Phase::Exit { ha } else { hb };
                    let rule = owner.and_then(|h| h.rules[passage::slot(phase)]).unwrap_or(base);
                    let same_paint = matches!((ha, hb), (Some(a), Some(b))
                        if entities[e_idx].forms[a.form_idx].painting_idx
                            == entities[e_idx].forms[b.form_idx].painting_idx);
                    let raw = if rule.cut && same_paint {
                        base.local(t, base.seconds())
                    } else {
                        rule.local(t, base.seconds())
                    };
                    (raw, passages.settings(&rule), passages.field(rule.mode).unwrap_or(live_wind))
                }
                None => (raw_blend, live, live_wind),
            }
        }

        // Proportional visible-only dot budgeting with hero floor quotas & fractional stepping
        // (zero 50% cliff at `max_instances + 1`, hidden `alpha == 0` holds consume 0 budget, zero alloc).
        self.scratch_demand.fill(0);
        self.scratch_quota.fill(0);
        let mut total_visible_dots = 0usize;
        for &e_idx in &self.scratch_ordered {
            let ha = self.scratch_hold_a[e_idx].map(|i| holds_a[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| holds_b[i]);
            // Demand follows the emitter's own presence: the hold's own clock, and for one-sided
            // paint its routed dim, or under a driving fluid wind its authored alpha in the
            // interior (per-dot ink does the fading) and the crossfade's literal zero at the ends.
            let (h_raw, tr, wind) = hold_clock(
                &self.entities,
                &self.passages,
                &self.wind,
                self.transition,
                clock,
                raw_blend,
                e_idx,
                ha,
                hb,
            );
            let blend = h_raw * h_raw * (3.0 - 2.0 * h_raw);
            let vis_alpha = match (ha, hb) {
                (Some(a), Some(b)) => a.alpha.max(b.alpha),
                (Some(h), None) | (None, Some(h)) => {
                    let (lit, arc) = if hb.is_none() {
                        (h.alpha * (1.0 - blend), blend)
                    } else {
                        (h.alpha * blend, 1.0 - blend)
                    };
                    let routed = arc > 0.001
                        && !matches!(tr.mode, TransitionMode::Original | TransitionMode::Dissolve);
                    if routed && tr.mode.is_field() && wind.drives(&tr) {
                        if blend > 0.0 && blend < 1.0 {
                            h.alpha
                        } else {
                            lit
                        }
                    } else if arc > 0.001 {
                        lit * tr.dim(arc)
                    } else {
                        lit
                    }
                }
                (None, None) => 0.0,
            };
            let ov = self.entity_overrides[e_idx];
            if self.scratch_eff_hidden[e_idx] {
                continue;
            }
            let raw_alpha_mul = self.scratch_eff_alpha_mul[e_idx];
            let effective_vis_alpha = if raw_alpha_mul < 0.0 {
                -raw_alpha_mul
            } else if ov.active && ov.visible == Some(true) && vis_alpha <= 0.008 {
                hb.or(ha).map_or(1.0, |h| if h.own_alpha > 0.008 { h.own_alpha } else { 1.0 })
            } else {
                vis_alpha
            };
            let ov_alpha = if raw_alpha_mul < 0.0 { 1.0 } else { raw_alpha_mul };
            if (effective_vis_alpha * ov_alpha).clamp(0.0, 1.0) <= 0.008 {
                continue;
            }
            let ov_dots = if ov.active { ov.dots_override } else { None };
            let demand = if let (true, Some(a), Some(b)) = (paired_route, ha, hb) {
                if self.distinct_paintings(e_idx, &a, &b) {
                    let mut sum = 0usize;
                    for (h, f) in [(a, a.form_idx), (b, b.form_idx)] {
                        if let Some(p_idx) = self.entities[e_idx].forms[f].painting_idx {
                            let c = self.paintings[p_idx].count;
                            sum += ov_dots.or(h.dots_override).map_or(c, |cap| cap.min(c));
                        }
                    }
                    sum
                } else {
                    let chosen = if blend >= 0.5 { b } else { a };
                    self.entities[e_idx].forms[chosen.form_idx]
                        .painting_idx
                        .map(|p| {
                            let c = self.paintings[p].count;
                            ov_dots.or(chosen.dots_override).map_or(c, |cap| cap.min(c))
                        })
                        .or_else(|| self.entities[e_idx].forms[chosen.form_idx].thread.as_ref().map(|th| th.dot_count))
                        .unwrap_or(0)
                }
            } else {
                let chosen = if blend >= 0.5 { hb.or(ha) } else { ha.or(hb) };
                chosen
                    .and_then(|h| {
                        self.entities[e_idx].forms[h.form_idx]
                            .painting_idx
                            .map(|p| {
                                let c = self.paintings[p].count;
                                ov_dots.or(h.dots_override).map_or(c, |cap| cap.min(c))
                            })
                            .or_else(|| self.entities[e_idx].forms[h.form_idx].thread.as_ref().map(|th| th.dot_count))
                    })
                    .unwrap_or(0)
            };
            self.scratch_demand[e_idx] = demand;
            total_visible_dots += demand;
        }
        if total_visible_dots <= self.max_instances {
            for &e_idx in &self.scratch_ordered {
                self.scratch_quota[e_idx] = self.scratch_demand[e_idx];
            }
        } else {
            // Two-pass fair water-filling budgeter:
            // 1. Guarantee every visible entity a fair share up to `hero_floor` (clamped so early
            //    entities never starve later entities when entity count is large).
            // 2. Distribute remaining instances proportionally across remaining demand, then assign
            //    any rounding remainder 1-by-1 so 100% of `max_instances` is utilized.
            let visible_count = self
                .scratch_ordered
                .iter()
                .filter(|&&e| self.scratch_demand[e] > 0)
                .count()
                .max(1);
            let fair_floor = (self.max_instances / visible_count).clamp(1, 512);
            let mut remaining_budget = self.max_instances;
            let mut remaining_demand = 0usize;
            for &e_idx in &self.scratch_ordered {
                let d = self.scratch_demand[e_idx];
                if d == 0 {
                    continue;
                }
                let is_hero = d <= 2048 || self.scratch_eff_depth[e_idx] < 0.35;
                let cap = if is_hero { fair_floor } else { fair_floor.min(128) };
                let floor = d.min(cap).min(remaining_budget);
                self.scratch_quota[e_idx] = floor;
                remaining_budget = remaining_budget.saturating_sub(floor);
                remaining_demand += d.saturating_sub(floor);
            }
            if remaining_budget > 0 && remaining_demand > 0 {
                let budget_pool = remaining_budget;
                for &e_idx in &self.scratch_ordered {
                    let excess = self.scratch_demand[e_idx].saturating_sub(self.scratch_quota[e_idx]);
                    if excess == 0 {
                        continue;
                    }
                    let share = ((excess as u128 * budget_pool as u128) / remaining_demand as u128) as usize;
                    let grant = share.min(excess).min(remaining_budget);
                    self.scratch_quota[e_idx] += grant;
                    remaining_budget = remaining_budget.saturating_sub(grant);
                }
                // Distribute integer-division remainder so budget utilization reaches 100%.
                if remaining_budget > 0 {
                    for &e_idx in &self.scratch_ordered {
                        if remaining_budget == 0 {
                            break;
                        }
                        if self.scratch_quota[e_idx] < self.scratch_demand[e_idx] {
                            self.scratch_quota[e_idx] += 1;
                            remaining_budget -= 1;
                        }
                    }
                }
            }
        }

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

            // This hold's own progress, transition and wind (see `hold_clock`).
            let (raw_blend, tr, wind) = hold_clock(
                &self.entities,
                &self.passages,
                &self.wind,
                self.transition,
                clock,
                raw_blend,
                e_idx,
                ha,
                hb,
            );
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

            // Apply precomputed ancestor + own overrides (already shared with painter sort,
            // live thread anchors, and visible-dot quota budgeting).
            let active_hold = hb.or(ha);
            let ov = self.entity_overrides[e_idx];
            if self.scratch_eff_hidden[e_idx] {
                presence = 0.0;
            } else {
                let raw_alpha_mul = self.scratch_eff_alpha_mul[e_idx];
                if raw_alpha_mul < 0.0 {
                    presence = (-raw_alpha_mul).clamp(0.0, 1.0);
                } else {
                    if ov.active && ov.visible == Some(true) && presence <= 0.008 {
                        presence = active_hold.map_or(1.0, |h| if h.own_alpha > 0.008 { h.own_alpha } else { 1.0 });
                    }
                    presence = (presence * raw_alpha_mul).clamp(0.0, 1.0);
                }
            }
            at_x += self.scratch_eff_delta_at[e_idx][0];
            at_y += self.scratch_eff_delta_at[e_idx][1];
            size *= self.scratch_eff_scale_mul[e_idx];
            depth += self.scratch_eff_delta_depth[e_idx];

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
                let layer_op = if ov.active && ov.visible == Some(true) && frame.opacity <= 0.008 {
                    1.0
                } else {
                    frame.opacity
                };
                presence *= layer_op;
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

            // Live 3D `Thread` primitive (Primitive 3): curves dynamically through live anchor entities!
            if form.painting_idx.is_none() {
                if let Some(ref th) = form.thread {
                    let follows_src = active_hold.filter(|h| h.follows_len > 0);
                    self.scratch_thread_anchors.clear();
                    if let Some(fh) = follows_src {
                        for k in 0..usize::from(fh.follows_len) {
                            let anchor_idx = usize::from(fh.follows[k]);
                            if let Some(&pos) = self.scratch_live_pos.get(anchor_idx) {
                                self.scratch_thread_anchors.push(pos);
                            }
                        }
                    }
                    if self.scratch_thread_anchors.len() >= 2 {
                        let quota = self.scratch_quota[e_idx].min(th.dot_count);
                        let first_instance = self.instance_count;
                        let mut ent_min_x = f32::INFINITY;
                        let mut ent_min_y = f32::INFINITY;
                        let mut ent_max_x = f32::NEG_INFINITY;
                        let mut ent_max_y = f32::NEG_INFINITY;
                        let radius = (th.width * unit * 1.4).max(1.2);
                        let seg_px = (radius * 2.4).max(1.0);
                        for s in 0..quota {
                            if self.instance_count >= self.max_instances {
                                break;
                            }
                            let base_u = (s as f32 + 0.5) / quota.max(1) as f32;
                            let travel_u = ((f64::from(base_u) + moment * f64::from(th.speed)).rem_euclid(1.0)) as f32;
                            let (pos, tan) = sample_catmull_rom(&self.scratch_thread_anchors, travel_u);
                            let px = cx + pos[0] * unit;
                            let py = cy + pos[1] * unit;
                            let p0x = px - tan[0] * seg_px;
                            let p0y = py - tan[1] * seg_px;
                            let shim = 1.0 - th.shimmer * 0.45 * (0.5 + 0.5 * ((travel_u * 18.0 + t * 3.5).sin()));
                            let alpha_byte = (presence * shim * 235.0).round().clamp(0.0, 255.0) as u8;
                            let seed_byte = (((s as u32).wrapping_mul(2_654_435_761) >> 24) & 0xFF) as u8;
                            let ang_byte = ((tan[1].atan2(tan[0]).rem_euclid(PI) / PI) * 255.0).round().clamp(0.0, 255.0) as u8;
                            let dot_r = if th.sparks && (s % 11 == 0) { radius * 1.65 } else { radius };
                            ent_min_x = ent_min_x.min(px.min(p0x) - dot_r);
                            ent_min_y = ent_min_y.min(py.min(p0y) - dot_r);
                            ent_max_x = ent_max_x.max(px.max(p0x) + dot_r);
                            ent_max_y = ent_max_y.max(py.max(p0y) + dot_r);
                            self.instance_bytes.extend_from_slice(&p0x.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&p0y.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&px.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&py.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&dot_r.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&pos[2].to_le_bytes());
                            let th_rgb = self.role_remaps.remap_rgb(th.color);
                            self.instance_bytes.extend_from_slice(&th_rgb);
                            self.instance_bytes.push(alpha_byte);
                            self.instance_bytes.push(190);
                            self.instance_bytes.push(ang_byte);
                            self.instance_bytes.push(seed_byte);
                            self.instance_bytes.push(255);
                            self.instance_bytes.extend_from_slice(&0.0_f32.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&1.0_f32.to_le_bytes());
                            self.instance_bytes.extend_from_slice(&[190, 140, 120, 130]);
                            self.instance_bytes.extend_from_slice(&[2, 210, 80, 0]);
                            self.instance_count += 1;
                        }
                        if self.instance_count > first_instance {
                            self.entity_ranges.push(BrushworkEntityRange {
                                entity_index: e_idx as u32,
                                first: first_instance as u32,
                                count: (self.instance_count - first_instance) as u32,
                            });
                            if ent_min_x.is_finite() {
                                self.entity_bounds[e_idx] = BrushworkEntityBounds {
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
                        }
                    }
                    continue;
                }
            }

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
            // Static hold turn: rigid shortest-arc quaternion SLERP across a scene change
            // (eliminates midpoint shrink/shear on large 3D tilts!).
            const UNTURNED: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            let turn: Option<[f32; 9]> = match (ha.and_then(|h| h.turn), hb.and_then(|h| h.turn)) {
                (None, None) => None,
                (ta, tb) => {
                    let (ta, tb) = (ta.unwrap_or(UNTURNED), tb.unwrap_or(UNTURNED));
                    match (ha.is_some(), hb.is_some()) {
                        (true, true) => Some(slerp_mat3(ta, tb, blend)),
                        (true, false) => Some(ta),
                        _ => Some(tb),
                    }
                }
            };

            let whole_swing = form.swings.iter().find(|s| s.part_index < 0);
            let whole_angle = whole_swing
                .map(|sw| {
                    let phase = TAU * ((moment / f64::from(sw.duration)) % 1.0) + f64::from(sw.phase);
                    (phase.sin() as f32) * sw.angle
                })
                .unwrap_or(0.0);
            let total_whole_angle = whole_angle + if ov.active { ov.rotation_rad } else { 0.0 };
            let cos_whole = total_whole_angle.cos();
            let sin_whole = total_whole_angle.sin();
            let has_whole_rot = whole_swing.is_some() || (ov.active && ov.rotation_rad.abs() > 1e-6);

            let entity_quota = if paired {
                let demand = self.scratch_demand[e_idx].max(1);
                let q = self.scratch_quota[e_idx];
                (((cloud.count as u128 * q as u128) + demand as u128 - 1) / demand as u128)
                    .min(cloud.count as u128) as usize
            } else {
                self.scratch_quota[e_idx].min(cloud.count)
            };
            let sampled_count = entity_quota;
            let eff_stride = if sampled_count > 0 {
                (cloud.count / sampled_count).max(1)
            } else {
                1
            };
            let prev_slot = &mut self.prev_slots[slot_idx];
            let had_prev = prev_slot.valid_len == sampled_count;
            let flight_frame = prev_slot.flight.begin(sampled_count, eff_stride, time, scene_float);

            let eff_brush = if ov.active {
                ov.brush_override
            } else {
                None
            }
            .unwrap_or_else(|| match (ha, hb) {
                (Some(a), Some(b)) if paired => {
                    (if pass == 0 { a.brush_override } else { b.brush_override })
                        .unwrap_or(form.brush_scale)
                }
                (Some(a), Some(b)) => mix(
                    a.brush_override.unwrap_or(form.brush_scale),
                    b.brush_override.unwrap_or(form.brush_scale),
                    blend,
                ),
                (Some(a), None) => a.brush_override.unwrap_or(form.brush_scale),
                (None, Some(b)) => b.brush_override.unwrap_or(form.brush_scale),
                (None, None) => form.brush_scale,
            });
            let dot_radius_base = base_radius
                * self.look_wide_by
                * (0.85 + eff_brush * 1.15).clamp(0.85, 2.4)
                * size.max(0.01).sqrt().clamp(0.65, 1.5);

            let mut ent_min_x = f32::INFINITY;
            let mut ent_min_y = f32::INFINITY;
            let mut ent_max_x = f32::NEG_INFINITY;
            let mut ent_max_y = f32::NEG_INFINITY;
            let mut ent_emitted = false;
            let first_instance = self.instance_count;
            let mat = form.material;

            let mut sample_idx = 0usize;
            while sample_idx < sampled_count && self.instance_count < self.max_instances {
                let i = if sampled_count == cloud.count {
                    sample_idx
                } else {
                    ((sample_idx as u64 * cloud.count as u64) / sampled_count as u64) as usize
                };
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
                let mut deep = cloud.uz[i];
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
                        let ph = TAU * ((moment / f64::from(sw.duration)) % 1.0)
                            + f64::from(sw.phase - dist * sw.lag * 4.0);
                        let a = (ph.sin() as f32) * sw.angle;
                        let ca = a.cos();
                        let sa = a.sin();
                        lx = sw.about_x + dx * ca - dy * sa;
                        ly = sw.about_y + dx * sa + dy * ca;
                    }
                }

                // 1b. Composable spatial fields (`Flow(...)` -> orbit, torus, wander, wave, twist,
                //     pulse, swell, curl) weighted by `MaterialProfile.field_gain`, followed by
                //     optional root pin constraint (0.0 px root drift for grass/trees).
                if !form.flows.is_empty() {
                    let mut p3 = [lx, ly, deep];
                    apply_flows(&form.flows, &mut p3, moment, f32::from(cloud.seed_byte[i]) / 255.0, mat.field_gain);
                    lx = p3[0];
                    ly = p3[1];
                    deep = p3[2];
                    if mat.pin_bottom {
                        apply_root_pin(local[0], local[1], &mut lx, &mut ly, cloud.aspect);
                    }
                }

                // 2. Whole-entity swing + ActorTransformOverride rotation.
                if has_whole_rot {
                    let (ax, ay) = whole_swing.map(|s| (s.about_x, s.about_y)).unwrap_or((0.0, 0.0));
                    let dx = lx - ax;
                    let dy = ly - ay;
                    lx = ax + dx * cos_whole - dy * sin_whole;
                    ly = ay + dx * sin_whole + dy * cos_whole;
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

                // 3. Wrapping drift (`runs`) — f64 phase math & 2-axis wrap when `round` is true.
                if let Some(ref runs) = form.runs {
                    let dx_run = (moment * f64::from(runs.speed) * f64::from(runs.by_x)) % 1.0;
                    lx += dx_run as f32;
                    let h_span = f64::from(cloud.aspect.max(0.01));
                    let dy_run = (moment * f64::from(runs.speed) * f64::from(runs.by_y)) % h_span;
                    ly += dy_run as f32;
                    if runs.round {
                        if lx < -0.5 {
                            lx += 1.0;
                        } else if lx > 0.5 {
                            lx -= 1.0;
                        }
                        let half_h = cloud.aspect.max(0.01) * 0.5;
                        if ly < -half_h {
                            ly += half_h * 2.0;
                        } else if ly > half_h {
                            ly -= half_h * 2.0;
                        }
                    }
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

                // 7. Interactive pointer / touch wind-wake (scaled by material wake susceptibility).
                if wake_active && mat.wake_gain > 0.01 {
                    let dx = px - ptr_px;
                    let dy = py - ptr_py;
                    let d2 = dx * dx + dy * dy;
                    if d2 < wake_r2 && d2 > 1e-4 {
                        let d = d2.sqrt();
                        let u = 1.0 - d / wake_radius;
                        let falloff = u * u * (3.0 - 2.0 * u);
                        let depth_gain = (1.12 - depth.clamp(-0.3, 1.0) * 0.45).clamp(0.45, 1.25);
                        let organic = 0.78 + seed_norm * 0.44;
                        let strength = falloff * self.pointer_energy * depth_gain * organic * mat.wake_gain;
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

                let vary_mul = if self.look_vary > 0.0 {
                    let u = f32::from(cloud.seed_byte[i]) / 255.0;
                    (1.0 + self.look_vary * (u * 1.4 - 0.7)).max(0.2)
                } else {
                    1.0
                };
                let radius = match &mark {
                    Some(m) => m.radius * stroke_px * self.look_wide_by * vary_mul,
                    None => dot_radius_base * cloud.size_scale[i] * swirl_width * vary_mul,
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
                        rendered_radius = depth_radius(
                            radius,
                            depth + deep * size,
                            self.depth_params[1],
                            self.depth_params[2],
                            self.depth_params[3],
                        );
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
                        rendered_radius = depth_radius(
                            radius,
                            depth + deep * size,
                            self.depth_params[1],
                            self.depth_params[2],
                            self.depth_params[3],
                        );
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
                // Smooth motion blend (eliminates discontinuous `step(0.35, seg_len)` snap!):
                // guided/tailed strokes are smoothly at 1.0 once past 0.85px, zero below 0.15px.
                let motion_blend = if flow_seg.is_some() || mark.is_some() {
                    smoothstep(0.05, 0.35, seg_len)
                } else {
                    smoothstep(0.15, 0.85, seg_len)
                };

                let ink = match &mark {
                    Some(m) => m.visible,
                    None => cloud.a[i] as f32 / 255.0,
                };
                let alpha_byte = (ink * presence * stream_alpha * flight_ink * self.look_strength * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;

                // Track exact same-frame entity bounding box in viewport pixels (zero alloc).
                // An authored stroke spans both ends, and a hidden one takes no room; nor does a
                // dot a fluid wind has faded out (or not yet brought in).
                if (mark.is_none() && flight_ink > 0.0) || alpha_byte > 0 {
                    // Both ends of whatever stroke is drawn (ribbon, flow, elongated rest dab,
                    // or authored tail), widened by how far a bent tail falls off its line.
                    let (tx, ty) = (p0x, p0y);
                    let rest_half = radius.max(1.0) * (0.28 + f32::from(cloud.elong_byte[i]) / 255.0 * 1.05);
                    let reach = radius.max(1.0) + rest_half * (1.0 - motion_blend) + bend_px.abs();
                    ent_min_x = ent_min_x.min(px.min(tx) - reach);
                    ent_min_y = ent_min_y.min(py.min(ty) - reach);
                    ent_max_x = ent_max_x.max(px.max(tx) + reach);
                    ent_max_y = ent_max_y.max(py.max(ty) + reach);
                    ent_emitted = true;
                }

                // Pack 48 bytes matching `brushwork_strokes.wgsl` 8-attribute InstanceIn layout.
                self.instance_bytes.extend_from_slice(&p0x.to_le_bytes());
                self.instance_bytes.extend_from_slice(&p0y.to_le_bytes());
                self.instance_bytes.extend_from_slice(&px.to_le_bytes());
                self.instance_bytes.extend_from_slice(&py.to_le_bytes());
                self.instance_bytes.extend_from_slice(&radius.to_le_bytes());
                let mut dot_depth = depth + deep * size;
                let mut rgb = [cloud.r[i], cloud.g[i], cloud.b[i]];
                if let Some(Some(c)) = recolour.and_then(|t| t.get(usize::from(cloud.colour_idx[i]))) {
                    rgb = *c;
                }
                if let Some(m) = &mark {
                    dot_depth += m.depth;
                    rgb = m.rgb;
                }
                rgb = self.role_remaps.remap_rgb(rgb);
                self.instance_bytes.extend_from_slice(&dot_depth.to_le_bytes());
                self.instance_bytes.extend_from_slice(&rgb);
                self.instance_bytes.push(alpha_byte);
                // `brush`: (elong, rest_angle [ALWAYS clean!], seed, focus)
                self.instance_bytes.push(cloud.elong_byte[i]);
                self.instance_bytes.push(cloud.angle_byte[i]);
                self.instance_bytes.push(seed_byte);
                self.instance_bytes.push(255);
                // `motion`: (bend_px, motion_blend)
                self.instance_bytes.extend_from_slice(&bend_px.to_le_bytes());
                self.instance_bytes.extend_from_slice(&motion_blend.to_le_bytes());
                // `taper`: (tail_taper, softness, bristle, impasto)
                self.instance_bytes.push(mat.tail_taper);
                self.instance_bytes.push(mat.softness);
                self.instance_bytes.push(mat.bristle);
                self.instance_bytes.push(mat.impasto);
                // `material`: (material_kind, glow_mul, roughness, reserved)
                self.instance_bytes.push(mat.kind as u8);
                self.instance_bytes.push(mat.glow_mul);
                self.instance_bytes.push(128);
                self.instance_bytes.push(0);

                self.instance_count += 1;
                sample_idx += 1;
            }

            // Flowing paint keeps no trail: a later frame (or another form on this painting)
            // then never ribbons from where it was swept to.
            prev_slot.valid_len = if form.flow.is_some() || form.streams.is_some() { 0 } else { sample_idx };
            // Flight history is kept across flight frames only (guided paint too, for this alone).
            prev_slot.flight.finish(if in_flight { sample_idx } else { 0 }, eff_stride, time, scene_float);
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

        self.params_f32 = pack_params_full(ground, self.depth_params, self.glow, &self.paint_style_params);
        self.active_scene_index = if blend >= 0.5 { idx_b } else { idx_a };
        BrushworkStepSummary {
            instance_count: self.instance_count,
            scene_index: self.active_scene_index,
        }
    }
}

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

pub(super) const DEFAULT_GLOW: f32 = 0.18;

fn default_depth_params() -> [f32; 4] {
    // darker, smaller, dark_from, dark_over
    [0.35, 0.25, -0.25, 1.35]
}

fn default_paint_style_params(transparent: bool) -> [f32; 16] {
    [
        // [8..12] relief, bristle, paper, matte
        0.55, 0.45, 0.35, 0.0,
        // [12..16] bloom_threshold, bloom_intensity, saturation, contrast
        0.38, 0.65, 1.0, 1.0,
        // [16..20] key_light_xyz, specular
        -0.42, -0.52, 0.74, 0.09,
        // [20..24] ambient_tint_rgb, transparent
        1.0, 0.99, 0.97, if transparent { 1.0 } else { 0.0 },
    ]
}

fn pack_params_full(
    ground: [f32; 3],
    depth_params: [f32; 4],
    glow: f32,
    style16: &[f32; 16],
) -> [f32; BRUSHWORK_PARAMS_F32_COUNT] {
    let mut out = [0.0_f32; BRUSHWORK_PARAMS_F32_COUNT];
    out[0] = ground[0];
    out[1] = ground[1];
    out[2] = ground[2];
    out[3] = depth_params[0]; // darker
    out[4] = depth_params[1]; // smaller
    out[5] = depth_params[2]; // dark_from
    out[6] = depth_params[3]; // dark_over
    out[7] = glow; // glow
    out[8..24].copy_from_slice(style16);
    out
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

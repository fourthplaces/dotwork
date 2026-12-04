//! The native hot path (docs/skin-dsl-and-springs.md, sections 3.1, 3.2, 4.3 and 7, cracks 4-6):
//! a [`FramePlan`] compiled once for a document's live passes evaluates the clocks, springs and
//! every pass in one call and writes each pass's 48-byte [`FrameRecord`] and its packed params
//! (std140 `Params`, or legacy LayerThing `float4` per dial) straight into a caller-owned byte
//! arena (a mapped `MTLBuffer`, a `Float32Array`'s buffer, a `ByteBuffer`).
//!
//! - **Stable layout.** Offsets are fixed at compile time from the modules' param layouts
//!   ([`crate::pack::wgsl_params_layout`], the layout every compiled bundle uses) and never move
//!   while the plan lives; each record and params block starts on `offset_alignment`.
//! - **Checked capacity, no partial writes.** An arena shorter than [`FramePlan::arena_len`] is
//!   refused before a byte is written.
//! - **No allocation per tick.** The canonical evaluator ([`LiveRuntime`]) stays the one source of
//!   truth: when something changes (the host calls [`FramePlan::invalidate`] after any control) or
//!   the frame reaches the end of what was derived (a state transition arriving, a scene transition
//!   settling, calm changing, a module reloading), the plan evaluates the canonical frame once and
//!   derives each dial's closed form from it (fixed values; a legacy curve; a skin dial's springs
//!   and curves per lane; a driver's lag filter; a scene transition's blend over all of them).
//!   Every frame in between is those closed forms, packed, with no heap allocation. One case is
//!   not derived: a dial whose state motion heads for a base value that a driver's lag filter is
//!   still moving; while that lasts the plan re-derives every frame (and allocates), and
//!   [`FrameWrite::rebound`] says so.
//! - **Exact.** Each closed form runs the canonical arithmetic in the same order (the numeric clamp
//!   with the step's decimals worked out once, colours quantised to 8 bits as hex does), so the
//!   packed floats equal [`LiveRuntime::evaluate`]'s bit for bit (checked by tests/frame.rs).
//!
//! Bytes are written little-endian, the byte order of every GPU and CPU the players target.

use std::ops::Range;

use serde_json::{Map, Value};

use crate::color::{HexColor, MixSpace, Rgba};
use crate::curves::{Curve, Progress};
use crate::dials::clamp;
use crate::motion::{shortest_delta, SpringLane};
use crate::num::{clamp01, decimals, rounded, swift_max, swift_min};
use crate::pack::{lt_dial, wgsl_shape};
use crate::plan::{EvaluatedPass, FrameClock, LagState, LiveRuntime, ModuleSet, PlanError, RenderDocument, Surface};
use crate::spec::{DialSpec, DialType};
use crate::state_machine::{lane_period, lane_span, lanes_of, wrap_degrees, DialMotion, Lanes, Motion, MAX_LANES};
use crate::value::number;

/// `FrameUniforms`: 48 bytes, std140 and Metal aligned (section 3.1).
pub const FRAME_RECORD_BYTES: usize = 48;
/// The physical scale a surface that doesn't know its display reports (section 3.1).
pub const DEFAULT_MM_PER_PX: f64 = 0.25;
/// The fixed step feedback warm-up frames take (section 7, crack 4).
pub const WARMUP_DT: f64 = 1.0 / 60.0;
/// The default uniform-buffer offset alignment (WebGPU's `minUniformBufferOffsetAlignment`).
pub const DEFAULT_OFFSET_ALIGNMENT: usize = 256;

/// One pass's `FrameUniforms`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct FrameRecord {
    /// The pass's output size in pixels.
    pub resolution: [f32; 2],
    pub backing_scale: f32,
    /// Millimetres per pass pixel: the surface's, divided by the pass's scale.
    pub mm_per_px: f32,
    pub ambient_secs: f32,
    /// Seconds since the last cue or input.
    pub cue_secs: f32,
    /// Seconds into the scene transition in flight (0 with none).
    pub transition_secs: f32,
    pub calm: f32,
    pub aspect: f32,
    pub y_sign: f32,
    pub frame_index: u32,
}

impl FrameRecord {
    pub fn to_bytes(&self) -> [u8; FRAME_RECORD_BYTES] {
        let mut out = [0u8; FRAME_RECORD_BYTES];
        let floats = [
            self.resolution[0],
            self.resolution[1],
            self.backing_scale,
            self.mm_per_px,
            self.ambient_secs,
            self.cue_secs,
            self.transition_secs,
            self.calm,
            self.aspect,
            self.y_sign,
        ];
        for (chunk, f) in out.chunks_exact_mut(4).zip(floats) {
            chunk.copy_from_slice(&f.to_le_bytes());
        }
        out[40..44].copy_from_slice(&self.frame_index.to_le_bytes());
        out
    }

    pub fn from_bytes(bytes: &[u8; FRAME_RECORD_BYTES]) -> Self {
        let f = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        Self {
            resolution: [f(0), f(4)],
            backing_scale: f(8),
            mm_per_px: f(12),
            ambient_secs: f(16),
            cue_secs: f(20),
            transition_secs: f(24),
            calm: f(28),
            aspect: f(32),
            y_sign: f(36),
            frame_index: u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]),
        }
    }
}

/// How a pass's params are packed (section 3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ParamPacking {
    /// The compiler-generated std140 `Params` struct.
    #[default]
    Std140,
    /// Legacy LayerThing Metal looks: `LTDials`, one `float4` per dial (`float4_per_dial`).
    Float4PerDial,
}

/// A pass's intermediate format (section 4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum PassFormat {
    #[default]
    Rgba8Unorm,
    Rgba16Float,
}

impl PassFormat {
    /// `"rgba8_unorm"` or `"rgba16_float"`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "rgba8_unorm" => Some(Self::Rgba8Unorm),
            "rgba16_float" => Some(Self::Rgba16Float),
            _ => None,
        }
    }

    /// `rgba8_unorm` holds sRGB, `rgba16_float` linear (section 7, crack 3).
    pub fn default_color_space(self) -> PassColorSpace {
        match self {
            Self::Rgba8Unorm => PassColorSpace::Srgb,
            Self::Rgba16Float => PassColorSpace::Linear,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassColorSpace {
    Srgb,
    Linear,
}

/// What a feedback pass does with its previous frame when the output size changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum OnResize {
    #[default]
    Clear,
    Resample,
}

/// `feedback: true` with `onResize` and `warmupFrames` (section 7, crack 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FeedbackSpec {
    pub on_resize: OnResize,
    pub warmup_frames: u32,
}

/// A live pass to plan: which graph node's params it draws with, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct PassSpec {
    pub id: String,
    pub node: String,
    pub packing: ParamPacking,
    pub format: PassFormat,
    /// Output scale: 1, 0.5 or 0.25.
    pub scale: f64,
    /// `None`: the format's default.
    pub color_space: Option<PassColorSpace>,
    pub feedback: Option<FeedbackSpec>,
}

impl PassSpec {
    /// A full-size `rgba8_unorm` pass packing std140 `Params`.
    pub fn live(id: impl Into<String>, node: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            node: node.into(),
            packing: ParamPacking::Std140,
            format: PassFormat::Rgba8Unorm,
            scale: 1.0,
            color_space: None,
            feedback: None,
        }
    }

    pub fn color_space(&self) -> PassColorSpace {
        self.color_space.unwrap_or_else(|| self.format.default_color_space())
    }
}

/// Where a pass's bytes sit in the arena.
#[derive(Clone, Debug, PartialEq)]
pub struct PassLayout {
    pub spec: PassSpec,
    pub frame: Range<usize>,
    pub params: Range<usize>,
}

/// A feedback pass's instructions for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FeedbackFrame {
    /// Clear `prev` to transparent black (first frame, frame 0, or a resize with `onResize: clear`).
    pub clear: bool,
    /// Resample `prev` to the new size (a resize with `onResize: resample`).
    pub resample: bool,
    pub warmup_frames: u32,
}

/// What one frame wrote for one pass.
#[derive(Clone, Debug, PartialEq)]
pub struct PassWrite {
    pub frame: Range<usize>,
    pub params: Range<usize>,
    pub pixels: [u32; 2],
    /// The params bytes differ from the last frame's.
    pub params_dirty: bool,
    pub feedback: Option<FeedbackFrame>,
}

/// What [`FramePlan::eval_frame`] did.
#[derive(Debug, PartialEq)]
pub struct FrameWrite<'a> {
    /// The plan re-derived its closed forms from the canonical evaluator this frame (allocating).
    pub rebound: bool,
    pub passes: &'a [PassWrite],
}

/// The arena can't take the frame; nothing was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArenaError {
    TooSmall { needed: usize, got: usize },
}

impl std::fmt::Display for ArenaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooSmall { needed, got } => write!(f, "the uniform arena holds {got} bytes; a frame needs {needed}"),
        }
    }
}

impl std::error::Error for ArenaError {}

/// A host clock integrator (section 7, crack 5): `ambient_secs` advances by `dt` only while not
/// calm, holding where it is (never snapping to 0) when calm begins; `frame_index` counts frames.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ClockState {
    pub ambient_secs: f64,
    pub frame_index: u32,
}

impl ClockState {
    /// After a frame: `dt` seconds pass.
    pub fn step(&mut self, dt: f64, calm: bool) {
        if dt.is_finite() && dt > 0.0 && !calm {
            self.ambient_secs += dt;
        }
        self.frame_index = self.frame_index.wrapping_add(1);
    }
}

/// The times a feedback pass's `warmup_frames` are stepped at before a render at `at_secs`, at the
/// fixed [`WARMUP_DT`], oldest first.
pub fn warmup_times(at_secs: f64, frames: u32) -> impl Iterator<Item = f64> {
    (0..frames).map(move |i| at_secs - f64::from(frames - i) * WARMUP_DT)
}

/// A pass's output size in pixels at a surface: points x backing scale x pass scale, rounded, at
/// least 1 (0 for a surface with no area).
pub fn pass_pixels(surface: &Surface, scale: f64) -> [u32; 2] {
    let side = |points: f64| {
        let px = points * surface.backing_scale * scale;
        if px.is_finite() && px > 0.0 {
            px.round().clamp(1.0, f64::from(u32::MAX)) as u32
        } else {
            0
        }
    };
    let (w, h) = (side(surface.width), side(surface.height));
    if w == 0 || h == 0 {
        [0, 0]
    } else {
        [w, h]
    }
}

// MARK: - Compiled passes

/// Packed lanes of one dial, as f64 before the f32 cast (std140 width up to 8).
type Packed = [f64; 8];

/// The numeric clamp of a number dial, with its step's decimals worked out once.
#[derive(Clone, Copy, Debug)]
struct NumClamp {
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    places: i32,
    wrap: Option<(f64, f64, i32)>,
    fallback: f64,
}

impl NumClamp {
    fn new(spec: &DialSpec) -> Self {
        let step = spec.step.filter(|s| *s > 0.0 && s.is_finite());
        let places = step.map_or(0, |s| {
            decimals(s).max(decimals(spec.min.unwrap_or(0.0))).max(decimals(spec.max.unwrap_or(0.0)))
        });
        let wrap = spec.wrap_period().map(|period| {
            let lo = spec.min.filter(|m| m.is_finite()).unwrap_or(0.0);
            (lo, period, step.map_or(0, |s| decimals(s).max(decimals(lo)).max(decimals(period))))
        });
        let fallback = number(&clamp(spec, &spec.default)).unwrap_or(0.0);
        Self { min: spec.min.filter(|m| m.is_finite()), max: spec.max.filter(|m| m.is_finite()), step, places, wrap, fallback }
    }

    /// `dials::clamped` for a number, without allocating.
    fn apply(&self, n: f64) -> f64 {
        if !n.is_finite() {
            return self.fallback;
        }
        if let Some((lo, period, places)) = self.wrap {
            let wrap = |x: f64| lo + (x - lo).rem_euclid(period);
            let mut n = wrap(n);
            if let Some(step) = self.step {
                n = lo + ((n - lo) / step).round() * step;
                n = rounded(n, places);
                if n >= lo + period {
                    n = rounded(wrap(n), places);
                }
            }
            return if n.is_finite() { n } else { self.fallback };
        }
        let mut n = n;
        if let Some(step) = self.step {
            let base = self.min.unwrap_or(0.0);
            n = base + ((n - base) / step).round() * step;
        }
        if let Some(lo) = self.min {
            n = swift_max(lo, n);
        }
        if let Some(hi) = self.max {
            n = swift_min(hi, n);
        }
        if self.step.is_some() {
            n = rounded(n, self.places);
        }
        if n.is_finite() {
            n
        } else {
            self.fallback
        }
    }
}

#[derive(Clone, Debug)]
struct DialSlot {
    ty: DialType,
    /// Offset in floats in the std140 struct, and width.
    offset: usize,
    width: usize,
    num: NumClamp,
    min: Option<f64>,
    max: Option<f64>,
    /// The packed lanes of the clamped default (an unusable value's fallback).
    fallback: Packed,
}

#[derive(Clone, Debug)]
struct CompiledPass {
    layout: PassLayout,
    module: String,
    fingerprint: u64,
    space: MixSpace,
    dials: Vec<DialSlot>,
    /// Floats of the params block (std140 floats, or 4 per dial).
    scratch: Vec<f32>,
    last: Vec<u8>,
    last_pixels: Option<[u32; 2]>,
}

/// A dial's closed form over one segment.
#[derive(Clone, Debug)]
enum Program {
    Fixed(Packed),
    /// A legacy LayerThing curve from `from` to `goal` (lanes in the look's mix space).
    Legacy { from: Lanes, goal: Lanes, start: f64, duration: f64, curve: Curve },
    /// A skin dial's motion toward `goal`, its spring lanes worked out once.
    Lane { motion: DialMotion, goal: Lanes, springs: [SpringLane; MAX_LANES], start: f64 },
    /// A number a driver's lag filter moves (on the transition clock).
    Lag(LagState),
}

#[derive(Clone, Debug)]
struct PassSegment {
    programs: Vec<Program>,
    /// The StateRun's epoch: dial programs run on `cue - epoch`.
    epoch: f64,
    /// Valid while `cue - epoch` is below this (the next state arrival).
    arrive: f64,
    /// The frozen lanes a scene transition leaves, by dial.
    from: Option<Vec<Packed>>,
}

#[derive(Clone, Debug)]
struct Segment {
    passes: Vec<PassSegment>,
    /// `(start, duration, progress)` of the scene transition in flight.
    scene: Option<(f64, f64, Progress)>,
    calm: bool,
    cue_running: bool,
    /// Re-derive every frame (a lag under a state motion).
    always: bool,
}

/// A document's live passes compiled for the hot path. See the module docs.
#[derive(Clone, Debug)]
pub struct FramePlan {
    passes: Vec<CompiledPass>,
    writes: Vec<PassWrite>,
    arena_len: usize,
    y_sign: f32,
    segment: Option<Segment>,
}

fn align_up(n: usize, align: usize) -> usize {
    n.div_ceil(align) * align
}

impl FramePlan {
    /// Compile `passes` for `doc`. `y_sign` is +1 (WebGL2, GLES3) or -1 (Metal, WebGPU, Vulkan);
    /// `offset_alignment` is the device's uniform offset alignment (a power of two, at least 16).
    pub fn compile(
        doc: &RenderDocument,
        modules: &ModuleSet,
        passes: &[PassSpec],
        y_sign: f32,
        offset_alignment: usize,
    ) -> Result<Self, PlanError> {
        if y_sign != 1.0 && y_sign != -1.0 {
            return Err(PlanError::new(format!("y_sign is +1 or -1, not {y_sign}")));
        }
        if !offset_alignment.is_power_of_two() || offset_alignment < 16 {
            return Err(PlanError::new(format!("an offset alignment of {offset_alignment} isn't a power of two of at least 16")));
        }
        let mut compiled = Vec::with_capacity(passes.len());
        let mut at = 0usize;
        for (i, spec) in passes.iter().enumerate() {
            if passes[..i].iter().any(|p| p.id == spec.id) {
                return Err(PlanError::new(format!("Two passes are called {}.", spec.id)));
            }
            if ![1.0, 0.5, 0.25].contains(&spec.scale) {
                return Err(PlanError::new(format!("Pass {} has scale {}; a pass scale is 1, 0.5 or 0.25.", spec.id, spec.scale)));
            }
            let node = doc.node(&spec.node).ok_or_else(|| PlanError::new(format!("Pass {} draws node {}, which the document doesn't have.", spec.id, spec.node)))?;
            let module = modules
                .get(&node.module)
                .ok_or_else(|| PlanError::new(format!("Pass {} needs module {}, which isn't loaded.", spec.id, node.module)))?;
            let mut dials = Vec::with_capacity(module.look.dials.len());
            for (index, d) in module.look.dials.iter().enumerate() {
                let (offset, width) = module
                    .layout
                    .members
                    .iter()
                    .find(|m| m.param == Some(index))
                    .map_or((0, 0), |m| (m.offset, m.width));
                dials.push(DialSlot {
                    ty: d.ty,
                    offset,
                    width,
                    num: NumClamp::new(d),
                    min: d.min.filter(|m| m.is_finite()),
                    max: d.max.filter(|m| m.is_finite()),
                    fallback: packed_lanes(d, &clamp(d, &d.default)),
                });
            }
            let floats = match spec.packing {
                ParamPacking::Std140 => module.layout.floats,
                ParamPacking::Float4PerDial => 4 * module.look.dials.len().max(1),
            };
            let frame = align_up(at, offset_alignment)..align_up(at, offset_alignment) + FRAME_RECORD_BYTES;
            let params_start = align_up(frame.end, offset_alignment);
            let params = params_start..params_start + 4 * floats;
            at = params.end;
            compiled.push(CompiledPass {
                layout: PassLayout { spec: spec.clone(), frame: frame.clone(), params: params.clone() },
                module: node.module.clone(),
                fingerprint: module.fingerprint,
                space: module.look.mix_space,
                dials,
                scratch: vec![0.0; floats],
                last: vec![0; 4 * floats],
                last_pixels: None,
            });
        }
        let writes = compiled
            .iter()
            .map(|p| PassWrite {
                frame: p.layout.frame.clone(),
                params: p.layout.params.clone(),
                pixels: [0, 0],
                params_dirty: true,
                feedback: None,
            })
            .collect();
        Ok(Self { passes: compiled, writes, arena_len: at, y_sign, segment: None })
    }

    /// Bytes a frame writes: the arena must be at least this long.
    pub fn arena_len(&self) -> usize {
        self.arena_len
    }

    /// Every pass's place in the arena, in pass order. Fixed for the plan's life.
    pub fn layouts(&self) -> impl Iterator<Item = &PassLayout> {
        self.passes.iter().map(|p| &p.layout)
    }

    /// Something changed (any control on the runtime): the next frame re-derives its closed forms.
    pub fn invalidate(&mut self) {
        self.segment = None;
    }

    /// Evaluate one frame at `clock` on `surface` into `arena`. `frame_index` is the host's
    /// monotonic frame counter ([`ClockState`]). Allocates nothing unless the frame re-derives
    /// (see [`FrameWrite::rebound`]).
    #[allow(clippy::too_many_arguments)]
    pub fn eval_frame(
        &mut self,
        runtime: &mut LiveRuntime,
        doc: &RenderDocument,
        modules: &ModuleSet,
        clock: &FrameClock,
        surface: &Surface,
        frame_index: u32,
        arena: &mut [u8],
    ) -> Result<FrameWrite<'_>, ArenaError> {
        if arena.len() < self.arena_len {
            return Err(ArenaError::TooSmall { needed: self.arena_len, got: arena.len() });
        }
        let rebound = !self.holds(modules, clock);
        if rebound {
            self.segment = Some(self.derive(runtime, doc, modules, clock, surface));
        }
        let Some(segment) = &self.segment else {
            return Ok(FrameWrite { rebound, passes: &self.writes });
        };
        let progress = segment.scene.map(|(start, duration, progress)| {
            let tau = if duration > 0.0 { (clock.transition_secs - start) / duration } else { f64::INFINITY };
            (progress.at(tau), clock.transition_secs - start)
        });
        for ((pass, seg), write) in self.passes.iter_mut().zip(&segment.passes).zip(self.writes.iter_mut()) {
            let scale = pass.layout.spec.scale;
            let pixels = pass_pixels(surface, scale);
            let record = FrameRecord {
                resolution: [pixels[0] as f32, pixels[1] as f32],
                backing_scale: surface.backing_scale as f32,
                mm_per_px: (surface.mm_per_px.unwrap_or(DEFAULT_MM_PER_PX) / scale) as f32,
                ambient_secs: clock.ambient_secs as f32,
                cue_secs: clock.since_last_input_secs as f32,
                transition_secs: progress.map_or(0.0, |(_, elapsed)| elapsed) as f32,
                calm: if clock.calm { 1.0 } else { 0.0 },
                aspect: if pixels[1] > 0 { (f64::from(pixels[0]) / f64::from(pixels[1])) as f32 } else { 0.0 },
                y_sign: self.y_sign,
                frame_index,
            };
            arena[pass.layout.frame.clone()].copy_from_slice(&record.to_bytes());
            pass.pack(seg, clock, progress.map(|(p, _)| p));
            let out = &mut arena[pass.layout.params.clone()];
            for (chunk, f) in out.chunks_exact_mut(4).zip(&pass.scratch) {
                chunk.copy_from_slice(&f.to_le_bytes());
            }
            write.params_dirty = pass.last.as_slice() != &*out;
            if write.params_dirty {
                pass.last.copy_from_slice(out);
            }
            write.pixels = pixels;
            write.feedback = pass.layout.spec.feedback.map(|fb| {
                let resized = pass.last_pixels.is_some_and(|last| last != pixels);
                FeedbackFrame {
                    clear: pass.last_pixels.is_none() || frame_index == 0 || (resized && fb.on_resize == OnResize::Clear),
                    resample: resized && fb.on_resize == OnResize::Resample,
                    warmup_frames: fb.warmup_frames,
                }
            });
            pass.last_pixels = Some(pixels);
        }
        Ok(FrameWrite { rebound, passes: &self.writes })
    }

    /// Whether the derived closed forms still describe this frame.
    fn holds(&self, modules: &ModuleSet, clock: &FrameClock) -> bool {
        let Some(s) = &self.segment else {
            return false;
        };
        if s.always || s.calm != clock.calm || s.cue_running != (clock.cue_clock.mode == crate::plan::CueClockMode::FreeRunning) {
            return false;
        }
        if let Some((start, duration, progress)) = s.scene {
            let tau = if duration > 0.0 { (clock.transition_secs - start) / duration } else { f64::INFINITY };
            if clock.calm || tau >= progress.settle() {
                return false;
            }
        }
        self.passes.iter().zip(&s.passes).all(|(p, seg)| {
            modules.fingerprint(&p.module) == Some(p.fingerprint) && clock.cue_clock.secs - seg.epoch < seg.arrive
        })
    }

    /// Evaluate the canonical frame and derive every dial's closed form from it.
    fn derive(&self, runtime: &mut LiveRuntime, doc: &RenderDocument, modules: &ModuleSet, clock: &FrameClock, surface: &Surface) -> Segment {
        let plan = runtime.evaluate(doc, modules, clock, surface);
        let scene = runtime.scene_motion();
        let mut always = false;
        let mut passes = Vec::with_capacity(self.passes.len());
        for pass in &self.passes {
            let node_id = pass.layout.spec.node.as_str();
            let live = plan
                .transition
                .as_ref()
                .and_then(|t| t.to_passes.iter().find(|p| p.node_id == node_id))
                .or_else(|| plan.pass(node_id));
            let (Some(node), Some(module), Some(live), Some(run)) =
                (doc.node(node_id), modules.get(&pass.module), live, runtime.state_run(node_id))
            else {
                passes.push(PassSegment { programs: pass.dials.iter().map(|d| Program::Fixed(d.fallback)).collect(), epoch: 0.0, arrive: f64::INFINITY, from: None });
                continue;
            };
            let look = &module.look;
            let base = runtime.base_at(doc, look, node, clock.transition_secs);
            let (rbase, motions) = run.motions_at(&base, clock.cue_clock.secs);
            let machine = run.machine();
            let mut arrive = f64::INFINITY;
            let mut programs = Vec::with_capacity(look.dials.len());
            for spec in &look.dials {
                let fixed = Program::Fixed(packed_lanes(spec, live.value(&spec.id).unwrap_or(&spec.default)));
                let lag = doc
                    .drivers
                    .iter()
                    .filter(|b| b.node == node.id && b.param == spec.id)
                    .filter_map(|b| runtime.lag(&b.id))
                    .last()
                    .filter(LagState::moving);
                let owner = motions.iter().find(|(layer, _)| machine.layer_dials(layer).is_some_and(|d| d.contains(&spec.id)));
                let continuous = !matches!(spec.ty, DialType::Bool | DialType::Choice | DialType::Seed);
                let program = match owner.map(|(layer, motion)| (layer.as_str(), motion)) {
                    None | Some((_, Motion::Rest(None))) => match lag {
                        Some(l) if spec.ty == DialType::Number => Program::Lag(l),
                        Some(_) => {
                            always = true;
                            fixed
                        }
                        None => fixed,
                    },
                    Some((layer, Motion::Rest(Some(state)))) => match lag {
                        Some(l) if !machine.names(layer, state, &spec.id) && spec.ty == DialType::Number => Program::Lag(l),
                        Some(_) if !machine.names(layer, state, &spec.id) => {
                            always = true;
                            fixed
                        }
                        _ => fixed,
                    },
                    Some((layer, Motion::Moving { from, to, start, duration, curve, .. })) => {
                        arrive = arrive.min(start + duration);
                        if lag.is_some() && !machine.names(layer, to, &spec.id) {
                            always = true;
                        }
                        let goal = machine.goal(layer, to, &spec.id, &rbase);
                        let a = from.get(&spec.id).or_else(|| rbase.get(&spec.id)).or(goal);
                        match (continuous, a.and_then(|v| lanes_of(spec, v, look.mix_space)), goal.and_then(|v| lanes_of(spec, v, look.mix_space))) {
                            (true, Some(from), Some(goal)) => Program::Legacy { from, goal, start: *start, duration: *duration, curve: *curve },
                            _ => fixed,
                        }
                    }
                    Some((layer, Motion::Lanes(lt))) => {
                        let mut end = 0.0f64;
                        for (dial, m) in &lt.dials {
                            if let (Some(s), Some(g)) = (machine.spec(dial), machine.goal(layer, &lt.to, dial, &rbase)) {
                                end = end.max(crate::state_machine::dial_motion_end(s, m, g, look.mix_space));
                            }
                        }
                        arrive = arrive.min(lt.start + end);
                        if lag.is_some() && !machine.names(layer, &lt.to, &spec.id) {
                            always = true;
                        }
                        let goal = machine.goal(layer, &lt.to, &spec.id, &rbase).and_then(|v| lanes_of(spec, v, look.mix_space));
                        match (lt.dial(&spec.id), goal) {
                            (Some(m @ (DialMotion::Spring { .. } | DialMotion::Curve { .. })), Some(goal)) => {
                                Program::Lane { springs: spring_lanes(spec, m, &goal), motion: m.clone(), goal, start: lt.start }
                            }
                            _ => fixed,
                        }
                    }
                };
                programs.push(program);
            }
            let from = scene.and_then(|(_, _, _, from)| from.iter().find(|p| p.node_id == node_id)).and_then(|f: &EvaluatedPass| {
                (f.module_id == pass.module && f.packed.floats.len() == live.packed.floats.len())
                    .then(|| look.dials.iter().map(|d| packed_lanes(d, f.value(&d.id).unwrap_or(&d.default))).collect())
            });
            passes.push(PassSegment { programs, epoch: run.epoch(), arrive, from });
        }
        Segment {
            passes,
            scene: scene.map(|(start, duration, progress, _)| (start, duration, progress)),
            calm: clock.calm,
            cue_running: clock.cue_clock.mode == crate::plan::CueClockMode::FreeRunning,
            always,
        }
    }
}

/// The spring lanes a skin dial motion starts with toward `goal` (as [`crate::state_machine::lane_value`]
/// works them out).
fn spring_lanes(spec: &DialSpec, motion: &DialMotion, goal: &Lanes) -> [SpringLane; MAX_LANES] {
    let mut out = [SpringLane { d0: 0.0, v0: 0.0, span: 1.0, settle: 0.0 }; MAX_LANES];
    if let DialMotion::Spring { from, v0, spring, .. } = motion {
        for (i, lane) in out.iter_mut().enumerate().take(goal.len.min(from.len)) {
            *lane = spring.lane(shortest_delta(from.x[i] - goal.x[i], lane_period(spec, i)), v0.x[i], lane_span(spec, i));
        }
    }
    out
}

impl CompiledPass {
    /// Fill `scratch` with this frame's params.
    fn pack(&mut self, seg: &PassSegment, clock: &FrameClock, scene: Option<f64>) {
        self.scratch.iter_mut().for_each(|f| *f = 0.0);
        let cue = clock.cue_clock.secs - seg.epoch;
        let packing = self.layout.spec.packing;
        if self.dials.is_empty() {
            return;
        }
        for (i, (dial, program)) in self.dials.iter().zip(&seg.programs).enumerate() {
            let mut lanes = dial.run(program, cue, clock.transition_secs, self.space);
            if let (Some(p), Some(from)) = (scene, seg.from.as_ref().and_then(|f| f.get(i))) {
                if dial.ty == DialType::Camera3d {
                    // `unwrap_arcs`: the live yaw and pitch within half a turn of the frozen ones.
                    for lane in 0..2 {
                        lanes[lane] = from[lane] + wrap_degrees(lanes[lane] - from[lane]);
                    }
                }
                lanes = match packing {
                    ParamPacking::Std140 => blend_floats(dial.ty, from, &lanes, p, self.space),
                    ParamPacking::Float4PerDial => blend_values(dial.ty, from, &lanes, p, self.space),
                };
            }
            match packing {
                ParamPacking::Std140 => {
                    for (k, lane) in lanes.iter().take(dial.width).enumerate() {
                        if let Some(slot) = self.scratch.get_mut(dial.offset + k) {
                            *slot = *lane as f32;
                        }
                    }
                }
                ParamPacking::Float4PerDial => {
                    let lt = if dial.ty == DialType::Camera3d || dial.width >= 4 { 4 } else { dial.width };
                    for (k, lane) in lanes.iter().take(lt).enumerate() {
                        if let Some(slot) = self.scratch.get_mut(4 * i + k) {
                            *slot = *lane as f32;
                        }
                    }
                }
            }
        }
    }
}

impl DialSlot {
    /// The dial's live packed lanes at this frame.
    fn run(&self, program: &Program, cue: f64, transition_secs: f64, space: MixSpace) -> Packed {
        match program {
            Program::Fixed(lanes) => *lanes,
            Program::Lag(lag) => {
                let mut out = [0.0; 8];
                out[0] = self.num.apply(self.num.apply(lag.value_at(transition_secs)));
                out
            }
            Program::Legacy { from, goal, start, duration, curve } => {
                let p = curve.eval(clamp01((cue - start) / duration));
                let mut x = *goal;
                for i in 0..goal.len.min(from.len) {
                    x.x[i] = from.x[i] + shortest_delta(goal.x[i] - from.x[i], self.period(i)) * p;
                }
                self.finish(&x, space)
            }
            Program::Lane { motion, goal, springs, start } => {
                let t = cue - start;
                let mut x = *goal;
                match motion {
                    DialMotion::Curve { from, curve, duration, delay } => {
                        let p = curve.eval(clamp01((t - delay) / duration));
                        for i in 0..goal.len.min(from.len) {
                            x.x[i] = from.x[i] + shortest_delta(goal.x[i] - from.x[i], self.period(i)) * p;
                        }
                    }
                    DialMotion::Spring { from, spring, delay, .. } => {
                        let te = t - delay;
                        for i in 0..goal.len.min(from.len) {
                            x.x[i] = if te <= 0.0 { from.x[i] } else { goal.x[i] + spring.lane_at(&springs[i], te).0 };
                        }
                    }
                    DialMotion::Cut => {}
                }
                self.finish(&x, space)
            }
        }
    }

    fn period(&self, i: usize) -> f64 {
        match self.ty {
            DialType::Number => self.num.wrap.map_or(0.0, |(_, period, _)| period),
            DialType::Camera3d if i < 2 => 360.0,
            _ => 0.0,
        }
    }

    /// Lanes in mix space to the dial's packed lanes, clamped as the canonical path clamps.
    fn finish(&self, x: &Lanes, space: MixSpace) -> Packed {
        let mut out = [0.0; 8];
        match self.ty {
            DialType::Number => out[0] = self.num.apply(self.num.apply(x.x[0])),
            DialType::Color => {
                let c = space.color([x.x[0], x.x[1], x.x[2], x.x[3]]);
                out[..4].copy_from_slice(&quantize(c));
            }
            DialType::Vec2 | DialType::Vec3 => {
                for i in 0..x.len.min(3) {
                    if !x.x[i].is_finite() {
                        return self.fallback;
                    }
                    let mut v = x.x[i];
                    if let Some(lo) = self.min {
                        v = swift_max(lo, v);
                    }
                    if let Some(hi) = self.max {
                        v = swift_min(hi, v);
                    }
                    out[i] = v;
                }
            }
            DialType::Camera3d => {
                for i in 0..x.len.min(7) {
                    out[i] = if x.x[i].is_finite() { x.x[i] } else { self.fallback[i] };
                }
            }
            DialType::Bool | DialType::Choice | DialType::Seed => return self.fallback,
        }
        out
    }
}

/// A colour as hex writes and reads it back: each channel to the nearest of 256 steps.
fn quantize(c: Rgba) -> [f64; 4] {
    let q = |x: f64| {
        let x = if x.is_nan() { 0.0 } else { x };
        (swift_max(0.0, swift_min(1.0, x)) * 255.0).round() / 255.0
    };
    [q(c.r), q(c.g), q(c.b), q(c.a)]
}

/// A dial's packed lanes for a value, as `make_pass` and `lt_dial` pack it, before the f32 cast.
fn packed_lanes(spec: &DialSpec, value: &Value) -> Packed {
    let mut out = [0.0; 8];
    match spec.ty {
        DialType::Number => out[0] = number(value).unwrap_or(0.0),
        DialType::Color => match value.as_str().and_then(HexColor::parse) {
            Some(c) => out[..4].copy_from_slice(&[c.r, c.g, c.b, c.a]),
            None => out[3] = 1.0,
        },
        DialType::Vec2 | DialType::Vec3 => {
            let n = if spec.ty == DialType::Vec2 { 2 } else { 3 };
            if let Some(items) = value.as_array() {
                for (lane, item) in out.iter_mut().zip(items.iter().take(n)) {
                    *lane = number(item).unwrap_or(0.0);
                }
            }
        }
        DialType::Camera3d => {
            if let Some(o) = value.as_object() {
                for (lane, field) in out.iter_mut().zip(crate::dials::CAMERA_FIELDS) {
                    *lane = o.get(field).and_then(number).unwrap_or(0.0);
                }
                if let Some(target) = o.get("target").and_then(Value::as_array) {
                    for (lane, item) in out[4..7].iter_mut().zip(target) {
                        *lane = number(item).unwrap_or(0.0);
                    }
                }
            }
        }
        DialType::Bool | DialType::Choice | DialType::Seed => {
            for (lane, f) in out.iter_mut().zip(lt_dial(spec, value)) {
                *lane = f64::from(f);
            }
        }
    }
    out
}

/// `blend_scalar`: a blend between two positives never reaches 0.
fn blend_scalar(a: f64, b: f64, p: f64) -> f64 {
    let v = a + (b - a) * p;
    if a > 0.0 && b > 0.0 && v <= 0.0 {
        1e-4
    } else {
        v
    }
}

/// `blend_pass` on packed floats: discrete lanes switch at 0.5, colours follow `p` held to 0-1 (in
/// the mix space), everything else follows `p` itself.
fn blend_floats(ty: DialType, from: &Packed, to: &Packed, p: f64, space: MixSpace) -> Packed {
    if p == 0.0 {
        return *from;
    }
    let f32_lane = |x: f64| f64::from(x as f32);
    let mut out = [0.0; 8];
    let width = wgsl_shape(ty).0;
    match ty {
        DialType::Seed | DialType::Bool | DialType::Choice => return if p >= 0.5 { *to } else { *from },
        DialType::Color if space != MixSpace::Srgb => {
            let rgba = |l: &Packed| Rgba { r: f32_lane(l[0]), g: f32_lane(l[1]), b: f32_lane(l[2]), a: f32_lane(l[3]) };
            let c = space.mix(rgba(from), rgba(to), clamp01(p));
            out[..4].copy_from_slice(&[c.r, c.g, c.b, c.a]);
        }
        DialType::Color => {
            for i in 0..4 {
                let (a, b) = (f32_lane(from[i]), f32_lane(to[i]));
                out[i] = clamp01(a + (b - a) * clamp01(p));
            }
        }
        _ => {
            for i in 0..width {
                out[i] = blend_scalar(f32_lane(from[i]), f32_lane(to[i]), p);
            }
        }
    }
    out
}

/// `blend_pass` on values, for `LTDials`: numbers as `blend_scalar`, colours mixed (in the mix
/// space) and written as hex, vectors linearly, cameras along the shorter arc, discrete values
/// switching at 0.5.
fn blend_values(ty: DialType, from: &Packed, to: &Packed, p: f64, space: MixSpace) -> Packed {
    if p == 0.0 {
        return *from;
    }
    let mut out = *to;
    match ty {
        DialType::Number => out[0] = blend_scalar(from[0], to[0], p),
        DialType::Color => {
            let rgba = |l: &Packed| Rgba { r: l[0], g: l[1], b: l[2], a: l[3] };
            out[..4].copy_from_slice(&quantize(space.mix(rgba(from), rgba(to), clamp01(p))));
        }
        DialType::Vec2 | DialType::Vec3 => {
            for i in 0..3 {
                out[i] = from[i] + (to[i] - from[i]) * p;
            }
        }
        DialType::Camera3d => {
            for i in 0..7 {
                let delta = if i < 2 { wrap_degrees(to[i] - from[i]) } else { to[i] - from[i] };
                out[i] = from[i] + delta * p;
            }
        }
        DialType::Bool | DialType::Choice | DialType::Seed => {
            if p < 0.5 {
                out = *from;
            }
        }
    }
    out
}

/// Keeps `Map` in scope for the closed-form readers' signatures.
#[allow(dead_code)]
fn _values(_: &Map<String, Value>) {}

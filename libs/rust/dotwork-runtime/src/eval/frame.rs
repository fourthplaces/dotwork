//! The native hot path (docs/skin-dsl-and-springs.md, sections 3.1, 3.2, 4.3 and 7, cracks 4-6):
//! a [`FramePlan`] for a document's live passes evaluates the clocks, states, springs, driver lag
//! filters and any scene transition, and writes each pass's 48-byte [`FrameRecord`] and its packed
//! params (std140 `Params`, or legacy Dotwork `float4` per dial) straight into a caller-owned
//! byte arena (a mapped `MTLBuffer`, a `Float32Array`'s buffer, a `ByteBuffer`).
//!
//! The work is split by when it may allocate:
//! - [`FramePlan::compile`], at open and at every reload, fixes the layout: each pass's record and
//!   params block start on the device's `offset_alignment`, every offset worked out with checked
//!   arithmetic before the plan exists. Params sit where the shader bundle's emitted packed layout
//!   ([`ParamsTable`], `packed_layout`) puts them, after it is checked against the module's params;
//!   only a bundle from before packed layouts packs by reflection ([`ParamsTable::reflect`]).
//! - [`FramePlan::prepare`], after compile and after every control (an input, a trigger, a scene, a
//!   driver, a param, a pin), evaluates the canonical runtime once and compiles each node into
//!   closed forms: its base values (fixed, or a driver's lag filter), each state layer's state table,
//!   the transition every arrival fires and each dial's motion in it (legacy curves, skin springs
//!   and curves per lane), blend layers, and the frozen passes a scene transition leaves.
//! - [`FramePlan::eval_frame`], every frame, runs those forms in buffers prepared beforehand and
//!   allocates nothing: arrivals, automatic chains and lap skipping as the state machine takes them,
//!   springs re-aimed at a lagging base, the scene blend and its settling (or calm) end.
//!
//! The closed forms run the canonical arithmetic in the same order: the dial clamps (twice, as the
//! runtime clamps a layer's values and then the pass's), numbers through JSON (`-0` reads back as
//! `0`), colours through hex (8 bits a channel), the f32 cast last. So the packed params equal
//! [`LiveRuntime::evaluate`]'s, bit for bit, at every time (checked by tests/frame.rs).
//!
//! Bytes are written little-endian, the byte order of every GPU and CPU the players target.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::schema::CompiledShaderBundle;
use serde_json::{json, Value};

use crate::eval::color::{HexColor, MixSpace, Rgba};
use crate::eval::curves::{Curve, Progress};
use crate::eval::dials::{clamp, seed_to_vec4, CAMERA_FIELDS};
use crate::eval::motion::{shortest_delta, MotionSpec, PhysicalSpring};
use crate::eval::num::{clamp01, decimals, rounded, swift_max, swift_min, MAX_EXACT};
use crate::eval::pack::{lt_dial, wgsl_params_layout, wgsl_shape};
use crate::eval::plan::{EvaluatedPass, FrameClock, LagState, LiveRuntime, ModuleSet, PlanError, RenderDocument, Surface};
use crate::eval::spec::{DialSpec, DialType, Look};
use crate::eval::state_machine::{lane_period, lane_span, wrap_degrees, DialMotion, Lanes, Motion, MAX_LANES, MAX_STEPS};
use crate::eval::value::number;

/// `FrameUniforms`: 48 bytes, std140 and Metal aligned (section 3.1).
pub const FRAME_RECORD_BYTES: usize = 48;
/// The physical scale a surface that doesn't know its display reports (section 3.1).
pub const DEFAULT_MM_PER_PX: f64 = 0.25;
/// The fixed step feedback warm-up frames take (section 7, crack 4).
pub const WARMUP_DT: f64 = 1.0 / 60.0;
/// The default uniform-buffer offset alignment (WebGPU's `minUniformBufferOffsetAlignment`).
pub const DEFAULT_OFFSET_ALIGNMENT: usize = 256;
/// How a [`ParamsTable`] packs: WGSL's uniform layout, std140's for the `Params` types.
pub const PARAMS_PACKING: &str = "std140";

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

    /// The record's fields as a shader bundle's `frame_layout` lists them: name and byte offset.
    pub const FIELDS: [(&'static str, usize); 11] = [
        ("resolution", 0),
        ("backing_scale", 8),
        ("mm_per_px", 12),
        ("ambient_secs", 16),
        ("cue_secs", 20),
        ("transition_secs", 24),
        ("calm", 28),
        ("aspect", 32),
        ("y_sign", 36),
        ("frame_index", 40),
        ("_pad0", 44),
    ];

    /// The bytes of this record a compiled shader reads, from its bundle's emitted `frame_layout`
    /// (`{"layout", "size", "fields": [{name, offset, ...}], "y_sign"}`): 48 for the `canonical`
    /// frame, 32 for the `legacy` one (the first seven fields, which the starter modules were
    /// compiled with). `None` for a bundle without one (or `null`: the shader declares no frame).
    /// A layout whose fields aren't this record's, at its offsets, is refused: the bytes written
    /// would land in the wrong fields.
    pub fn emitted_bytes(bundle: &CompiledShaderBundle) -> Result<Option<usize>, PlanError> {
        let value = match bundle.unknown.get("frame_layout") {
            None | Some(Value::Null) => return Ok(None),
            Some(value) => value,
        };
        let bad = |why: String| PlanError::new(format!("The compiled shader's frame layout {why}."));
        let fields = match value.get("layout").and_then(Value::as_str) {
            Some("canonical") => Self::FIELDS.len(),
            Some("legacy") => 7,
            other => return Err(bad(format!("is {other:?}, neither canonical nor legacy"))),
        };
        let size = if fields == Self::FIELDS.len() { FRAME_RECORD_BYTES } else { 32 };
        if value.get("size").and_then(Value::as_u64) != Some(size as u64) {
            return Err(bad(format!("doesn't say its size is {size} bytes")));
        }
        let listed = value.get("fields").and_then(Value::as_array).ok_or_else(|| bad("lists no fields".to_owned()))?;
        let read: Vec<(Option<&str>, Option<u64>)> =
            listed.iter().map(|f| (f.get("name").and_then(Value::as_str), f.get("offset").and_then(Value::as_u64))).collect();
        let want: Vec<(Option<&str>, Option<u64>)> =
            Self::FIELDS[..fields].iter().map(|(name, offset)| (Some(*name), Some(*offset as u64))).collect();
        if read != want {
            return Err(bad(format!("lists {read:?}, not this frame record's {want:?}")));
        }
        Ok(Some(size))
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
    /// The compiler-generated std140 `Params` struct, at the bundle's packed layout.
    #[default]
    Std140,
    /// Legacy Dotwork Metal looks: `FlatDials`, one `float4` per dial (`float4_per_dial`).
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

/// The input a feedback pass reads its own previous frame through (section 4.3).
pub const FEEDBACK_INPUT: &str = "prev";

/// What one pass input samples.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// A live pass's output, drawn earlier in the same frame: `pass` is its index in the plan, at
    /// that pass's own size ([`PassWrite::pixels`]).
    Pass { pass: usize, port: String },
    /// A `prepare` or `bake` pass's output: a texture the bundle bakes, the same every frame.
    Baked { pass: String, port: String },
    /// A slot the host fills (an image, a mask, text, video).
    Slot(String),
    /// The pass's own previous frame ([`FEEDBACK_INPUT`]), as [`FeedbackFrame`] says to keep it.
    Feedback,
}

/// One input of a pass: its id, the texture slot its compiled shader binds it at, and what fills it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassInput {
    pub port: String,
    /// Slot k of the shader bundle's binding map: texture `@binding(2 + 2k)`, Metal
    /// `[[texture(k)]]`, GLSL unit k. `None` for an input the shader binds no texture for, or a
    /// bundle without a binding map.
    pub texture_slot: Option<u32>,
    pub from: InputSource,
}

/// A live pass to plan: which graph node's params it draws with, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct PassSpec {
    pub id: String,
    pub node: String,
    /// The output it draws (`out` unless the skin names another).
    pub output: String,
    /// The compiled shader it runs, by its key in the bundle's shaders, whose packed layout places
    /// its params. `None`: the node's module's.
    pub shader: Option<String>,
    pub packing: ParamPacking,
    pub format: PassFormat,
    /// Output scale: 1, 0.5 or 0.25.
    pub scale: f64,
    /// `None`: the format's default.
    pub color_space: Option<PassColorSpace>,
    pub feedback: Option<FeedbackSpec>,
    /// What each input samples, in the pass's input order.
    pub inputs: Vec<PassInput>,
}

impl PassSpec {
    /// A full-size `rgba8_unorm` pass packing std140 `Params`, drawing `out`, with no inputs.
    pub fn live(id: impl Into<String>, node: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            node: node.into(),
            output: "out".to_owned(),
            shader: None,
            packing: ParamPacking::Std140,
            format: PassFormat::Rgba8Unorm,
            scale: 1.0,
            color_space: None,
            feedback: None,
            inputs: Vec::new(),
        }
    }

    pub fn color_space(&self) -> PassColorSpace {
        self.color_space.unwrap_or_else(|| self.format.default_color_space())
    }

    /// Why the pass's inputs can't be drawn in this order, if they can't: a pass output from a pass
    /// that isn't drawn before it, or isn't that pass's output; a feedback input without
    /// feedback; an input or a texture slot named twice.
    fn check_inputs(&self, index: usize, before: &[PassSpec]) -> Result<(), PlanError> {
        let fail = |why: String| Err(PlanError::new(format!("Pass {} {why}.", self.id)));
        for (i, input) in self.inputs.iter().enumerate() {
            if self.inputs[..i].iter().any(|other| other.port == input.port) {
                return fail(format!("has two inputs called {}", input.port));
            }
            if let Some(k) = input.texture_slot {
                if self.inputs[..i].iter().any(|other| other.texture_slot == Some(k)) {
                    return fail(format!("binds two inputs at texture slot {k}"));
                }
            }
            match &input.from {
                InputSource::Pass { pass, port } => match before.get(*pass) {
                    Some(source) if *pass < index && source.output == *port => {}
                    Some(source) if *pass < index => {
                        return fail(format!(
                            "samples {}.{port}, but pass {} draws {}",
                            source.id, source.id, source.output
                        ))
                    }
                    _ => return fail(format!("samples pass {pass}'s output, which isn't drawn before it")),
                },
                InputSource::Feedback if self.feedback.is_none() => {
                    return fail(format!("samples its previous frame as {}, but has no feedback", input.port))
                }
                _ => {}
            }
        }
        Ok(())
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
    /// Clear `prev` to transparent black (the first frame, frame 0, after a seek, or a resize with
    /// `onResize: clear`).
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
    /// The params bytes differ from the last frame's, or this is the pass's first frame.
    pub params_dirty: bool,
    pub feedback: Option<FeedbackFrame>,
}

/// What [`FramePlan::eval_frame`] wrote.
#[derive(Debug, PartialEq)]
pub struct FrameWrite<'a> {
    pub passes: &'a [PassWrite],
}

/// Why a frame wasn't written. Nothing was written to the arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The arena is shorter than [`FramePlan::arena_len`].
    TooSmall { needed: usize, got: usize },
    /// The plan hasn't been prepared since it was compiled, or its last prepare failed.
    Unprepared,
    /// Pass `pass`'s module was reloaded with other content: compile a plan for it.
    Stale { pass: usize },
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooSmall { needed, got } => write!(f, "the uniform arena holds {got} bytes; a frame needs {needed}"),
            Self::Unprepared => f.write_str("the frame plan isn't prepared: prepare it after compiling it and after every control"),
            Self::Stale { pass } => write!(f, "pass {pass}'s module was reloaded: compile the frame plan again"),
        }
    }
}

impl std::error::Error for FrameError {}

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

// MARK: - Packed layouts

/// One param's place in a module's `Params` uniform, as a shader bundle's `packed_layout` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamSlot {
    pub param: String,
    /// The param's type (`number`, `color`, ...).
    pub kind: String,
    /// Its WGSL type (`f32`, `vec4<f32>`, ...).
    pub ty: String,
    /// Bytes from the start of the uniform.
    pub offset: usize,
    pub size: usize,
}

/// A module's `Params` layout as the shader compiler emitted it with the compiled shader
/// (`{"packing": "std140", "size": bytes, "params": [{param, kind, type, offset, size}]}`, the
/// `packed_layout` of a shader bundle): the authority on where each param's bytes go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamsTable {
    pub packing: String,
    /// Bytes of the whole uniform.
    pub size: usize,
    pub params: Vec<ParamSlot>,
}

impl ParamsTable {
    /// The emitted JSON.
    pub fn from_value(value: &Value) -> Result<Self, PlanError> {
        let bad = |why: &str| PlanError::new(format!("A packed layout {why}."));
        let o = value.as_object().ok_or_else(|| bad("is an object of packing, size and params"))?;
        let packing = o.get("packing").and_then(Value::as_str).ok_or_else(|| bad("names its packing"))?;
        let bytes = |v: Option<&Value>| v.and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
        let size = bytes(o.get("size")).ok_or_else(|| bad("gives its size in bytes"))?;
        let items = o.get("params").and_then(Value::as_array).ok_or_else(|| bad("lists its params"))?;
        let mut params = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            let p = item.as_object();
            let text = |key: &str| p.and_then(|p| p.get(key)).and_then(Value::as_str).map(str::to_owned);
            let field = |key: &str| p.and_then(|p| bytes(p.get(key)));
            match (text("param"), text("kind"), text("type"), field("offset"), field("size")) {
                (Some(param), Some(kind), Some(ty), Some(offset), Some(size)) => params.push(ParamSlot { param, kind, ty, offset, size }),
                _ => return Err(bad(&format!("gives params[{i}] a param, kind, type, offset and size"))),
            }
        }
        Ok(Self { packing: packing.to_owned(), size, params })
    }

    /// The layout a compiled shader bundle carries, or `None` for a bundle from before packed
    /// layouts (no `packed_layout`, or `null`), which packs by reflection.
    pub fn from_shader_bundle(bundle: &CompiledShaderBundle) -> Result<Option<Self>, PlanError> {
        match bundle.unknown.get("packed_layout") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => Self::from_value(value).map(Some),
        }
    }

    /// The layout reflected from a module's params ([`wgsl_params_layout`]): how bundles from
    /// before packed layouts pack.
    pub fn reflect(look: &Look) -> Self {
        let layout = wgsl_params_layout(&look.dials);
        let params = layout
            .fields
            .iter()
            .zip(&look.dials)
            .map(|(field, spec)| ParamSlot {
                param: field.param.clone(),
                kind: spec.ty.as_str().to_owned(),
                ty: wgsl_shape(spec.ty).2.to_owned(),
                offset: 4 * field.offset,
                size: 4 * field.width,
            })
            .collect();
        Self { packing: PARAMS_PACKING.to_owned(), size: 4 * layout.floats, params }
    }

    pub fn to_value(&self) -> Value {
        let params: Vec<Value> = self
            .params
            .iter()
            .map(|p| json!({ "param": p.param, "kind": p.kind, "type": p.ty, "offset": p.offset, "size": p.size }))
            .collect();
        json!({ "packing": self.packing, "size": self.size, "params": params })
    }

    /// Why this layout can't pack `module`'s params, if it can't: another packing, a size that
    /// isn't a positive multiple of 16, a param it leaves out or the module doesn't have, a kind,
    /// type or size that isn't the param's, a misaligned offset, a param past the end, an overlap.
    pub fn check(&self, module: &str, look: &Look) -> Result<(), PlanError> {
        let fail = |why: String| Err(PlanError::new(format!("Module {module}'s packed layout doesn't fit its params: {why}.")));
        if self.packing != PARAMS_PACKING {
            return fail(format!("it packs {:?}, not {PARAMS_PACKING}", self.packing));
        }
        if self.size == 0 || self.size % 16 != 0 {
            return fail(format!("its size, {} bytes, isn't a positive multiple of 16", self.size));
        }
        for (i, slot) in self.params.iter().enumerate() {
            if look.dial(&slot.param).is_none() {
                return fail(format!("it places {}, which the module has no param called", slot.param));
            }
            if self.params[..i].iter().any(|s| s.param == slot.param) {
                return fail(format!("it places {} twice", slot.param));
            }
        }
        for spec in &look.dials {
            let Some(slot) = self.params.iter().find(|s| s.param == spec.id) else {
                return fail(format!("it doesn't place {}", spec.id));
            };
            let (width, align, ty) = wgsl_shape(spec.ty);
            if slot.kind != spec.ty.as_str() {
                return fail(format!("{} is a {}, but the layout packs a {}", spec.id, spec.ty.as_str(), slot.kind));
            }
            if slot.ty != ty || slot.size != 4 * width {
                return fail(format!("{} takes a {ty} of {} bytes, not a {} of {}", spec.id, 4 * width, slot.ty, slot.size));
            }
            if slot.offset % (4 * align) != 0 {
                return fail(format!("{} at byte {} isn't aligned to {} bytes", spec.id, slot.offset, 4 * align));
            }
            match slot.offset.checked_add(slot.size) {
                Some(end) if end <= self.size => {}
                _ => return fail(format!("{} at byte {} runs past the uniform's {} bytes", spec.id, slot.offset, self.size)),
            }
        }
        // Every slot is a param's and ends within the size (checked above), so this can't overflow.
        let mut spans: Vec<(usize, usize, &str)> =
            self.params.iter().map(|s| (s.offset, s.offset + s.size, s.param.as_str())).collect();
        spans.sort_unstable();
        for pair in spans.windows(2) {
            if pair[1].0 < pair[0].1 {
                return fail(format!("{} and {} overlap", pair[0].2, pair[1].2));
            }
        }
        Ok(())
    }

    /// Each dial's (offset, width) in floats, in dial order. Only after [`ParamsTable::check`].
    fn slots(&self, look: &Look) -> Vec<(usize, usize)> {
        look.dials
            .iter()
            .map(|spec| self.params.iter().find(|s| s.param == spec.id).map_or((0, 0), |s| (s.offset / 4, s.size / 4)))
            .collect()
    }
}

// MARK: - Values as the clamps, mixes and packing read them

/// Packed lanes of one dial: what `make_pass` and `lt_dial` pack, before the f32 cast (std140
/// width up to 8; FlatDials takes the first 4).
type Packed = [f64; 8];

/// A number value as the evaluator reads it: `number()` (what packing and `mix` read) and what
/// `clamp` reads (a bool counts as 1 or 0).
#[derive(Clone, Copy, Debug, PartialEq)]
struct NumVal {
    num: Option<f64>,
    clampable: Option<f64>,
}

impl NumVal {
    fn of(value: &Value) -> Self {
        Self { num: number(value), clampable: number(value).or_else(|| value.as_bool().map(|b| if b { 1.0 } else { 0.0 })) }
    }

    /// `from_f64(n)` read back: a finite number (`-0` as `0`), or `null`.
    fn json(n: f64) -> Self {
        if n.is_finite() {
            let n = if n == 0.0 { 0.0 } else { n };
            Self { num: Some(n), clampable: Some(n) }
        } else {
            Self { num: None, clampable: None }
        }
    }
}

/// A finite number as JSON holds it (`-0` as `0`); `null` packs as 0.
fn json_lane(n: f64) -> f64 {
    if n.is_finite() && n != 0.0 {
        n
    } else {
        0.0
    }
}

/// `dials::clamp` for a number dial, with its step's decimals worked out once.
#[derive(Clone, Copy, Debug)]
struct NumClamp {
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    places: i32,
    wrap: Option<(f64, f64, i32)>,
    /// `clamp` of an unusable value.
    fallback: NumVal,
}

impl NumClamp {
    fn new(spec: &DialSpec) -> Self {
        let step = spec.step.filter(|s| *s > 0.0 && s.is_finite());
        let places =
            step.map_or(0, |s| decimals(s).max(decimals(spec.min.unwrap_or(0.0))).max(decimals(spec.max.unwrap_or(0.0))));
        let wrap = spec.wrap_period().map(|period| {
            let lo = spec.min.filter(|m| m.is_finite()).unwrap_or(0.0);
            (lo, period, step.map_or(0, |s| decimals(s).max(decimals(lo)).max(decimals(period))))
        });
        Self {
            min: spec.min.filter(|m| m.is_finite()),
            max: spec.max.filter(|m| m.is_finite()),
            step,
            places,
            wrap,
            fallback: NumVal::of(&clamp(spec, &Value::Null)),
        }
    }

    fn apply(&self, x: NumVal) -> NumVal {
        let Some(mut n) = x.clampable.filter(|n| n.is_finite()) else {
            return self.fallback;
        };
        if let Some((lo, period, places)) = self.wrap {
            let wrap = |x: f64| lo + (x - lo).rem_euclid(period);
            n = wrap(n);
            if let Some(step) = self.step {
                n = lo + ((n - lo) / step).round() * step;
                n = rounded(n, places);
                if n >= lo + period {
                    n = rounded(wrap(n), places);
                }
            }
            return if n.is_finite() { NumVal::json(n) } else { self.fallback };
        }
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
            NumVal::json(n)
        } else {
            self.fallback
        }
    }
}

/// A dial's clamps and lane facts, worked out once from its spec.
#[derive(Clone, Debug)]
struct Pipe {
    ty: DialType,
    num: NumClamp,
    lo: Option<f64>,
    hi: Option<f64>,
    /// The default camera's finite fields and target, which an unusable camera field falls back to.
    cam_fields: [Option<f64>; 4],
    cam_target: Option<[f64; 3]>,
    /// The packed lanes of an unusable value after both clamps.
    fallback: Packed,
    period: [f64; MAX_LANES],
    span: [f64; MAX_LANES],
}

impl Pipe {
    #[allow(clippy::needless_range_loop)] // lane i picks its period and span
    fn new(spec: &DialSpec) -> Self {
        let d = spec.default.as_object();
        let finite = |v: Option<&Value>| v.and_then(number).filter(|x| x.is_finite());
        let mut cam_fields = [None; 4];
        for (slot, field) in cam_fields.iter_mut().zip(CAMERA_FIELDS) {
            *slot = d.and_then(|d| finite(d.get(field)));
        }
        let cam_target = d.and_then(|d| d.get("target")).and_then(Value::as_array).filter(|t| t.len() == 3).and_then(|t| {
            Some([finite(t.first())?, finite(t.get(1))?, finite(t.get(2))?])
        });
        let mut period = [0.0; MAX_LANES];
        let mut span = [1.0; MAX_LANES];
        for i in 0..MAX_LANES {
            period[i] = lane_period(spec, i);
            span[i] = lane_span(spec, i);
        }
        Self {
            ty: spec.ty,
            num: NumClamp::new(spec),
            lo: spec.min.filter(|m| m.is_finite()),
            hi: spec.max.filter(|m| m.is_finite()),
            cam_fields,
            cam_target,
            fallback: packed_lanes(spec, &clamp(spec, &clamp(spec, &Value::Null))),
            period,
            span,
        }
    }

    /// A number that went through `from_f64`, both clamps and packing.
    fn finish_number(&self, r: f64) -> Packed {
        let v = self.num.apply(self.num.apply(NumVal::json(r)));
        let mut out = [0.0; 8];
        out[0] = v.num.unwrap_or(0.0);
        out
    }

    /// A vector of numbers that went through `from_f64`, both clamps and packing.
    fn finish_vec(&self, xs: &[f64]) -> Packed {
        let n = if self.ty == DialType::Vec2 { 2 } else { 3 };
        if xs.len() != n {
            return self.fallback;
        }
        let hold = |x: f64| {
            let mut x = x;
            if let Some(lo) = self.lo {
                x = swift_max(lo, x);
            }
            if let Some(hi) = self.hi {
                x = swift_min(hi, x);
            }
            json_lane(x)
        };
        let mut out = [0.0; 8];
        for (lane, &x) in out.iter_mut().zip(xs) {
            let Some(x) = NumVal::json(x).num else {
                return self.fallback;
            };
            *lane = hold(hold(x));
        }
        out
    }

    /// A camera's fields and target that went through `from_f64`, both clamps and packing.
    fn finish_camera(&self, fields: [f64; 4], target: [f64; 3]) -> Packed {
        let mut out = [0.0; 8];
        for (i, x) in fields.into_iter().enumerate() {
            match NumVal::json(x).num.or(self.cam_fields[i]) {
                Some(x) => out[i] = json_lane(x),
                None => return self.fallback,
            }
        }
        let own = target.iter().all(|x| x.is_finite());
        match (own, self.cam_target) {
            (true, _) => {
                for (lane, x) in out[4..7].iter_mut().zip(target) {
                    *lane = json_lane(x);
                }
            }
            (false, Some(t)) => {
                for (lane, x) in out[4..7].iter_mut().zip(t) {
                    *lane = json_lane(x);
                }
            }
            (false, None) => return self.fallback,
        }
        out
    }

    /// A lane motion's lanes composed into a value (`compose`), clamped twice and packed.
    fn finish_lanes(&self, x: &Lanes, space: MixSpace) -> Packed {
        match self.ty {
            DialType::Number => self.finish_number(x.x[0]),
            DialType::Color => quantize(space.color([x.x[0], x.x[1], x.x[2], x.x[3]])),
            DialType::Vec2 | DialType::Vec3 => self.finish_vec(x.as_slice()),
            DialType::Camera3d => self.finish_camera([x.x[0], x.x[1], x.x[2], x.x[3]], [x.x[4], x.x[5], x.x[6]]),
            DialType::Bool | DialType::Choice | DialType::Seed => self.fallback,
        }
    }
}

/// A colour as `to_hex_rgba` writes it and `HexColor::parse` reads it back: 8 bits a channel, a
/// NaN channel as 0 and a NaN alpha as opaque.
fn quantize(c: Rgba) -> Packed {
    let channel = |x: f64| {
        let x = if x.is_nan() { 0.0 } else { x };
        (swift_max(0.0, swift_min(1.0, x)) * 255.0).round() / 255.0
    };
    let alpha = (swift_max(0.0, swift_min(1.0, c.a)) * 255.0).round() as i64;
    let alpha = if alpha == 255 { 1.0 } else { alpha as f64 / 255.0 };
    [channel(c.r), channel(c.g), channel(c.b), alpha, 0.0, 0.0, 0.0, 0.0]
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
                for (lane, field) in out.iter_mut().zip(CAMERA_FIELDS) {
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

/// One dial value: the numbers `mix` and `lanes_of` read from it (a number; a colour's sRGB
/// channels; a vector of the dial's length; a camera with a three-number target), when it has
/// them, and the packed lanes it shows as after both clamps.
#[derive(Clone, Copy, Debug)]
struct Val {
    mix: Option<Lanes>,
    shown: Packed,
}

impl Val {
    fn of(spec: &DialSpec, value: &Value) -> Result<Self, PlanError> {
        let mut lanes = Lanes::zero(0);
        let mut push = |x: f64| {
            if lanes.len < MAX_LANES {
                lanes.x[lanes.len] = x;
                lanes.len += 1;
            }
        };
        let mixable = match spec.ty {
            DialType::Number => number(value).map(&mut push).is_some(),
            DialType::Color => value.as_str().and_then(HexColor::parse).map(|c| [c.r, c.g, c.b, c.a].into_iter().for_each(&mut push)).is_some(),
            DialType::Vec2 | DialType::Vec3 => {
                let n = if spec.ty == DialType::Vec2 { 2 } else { 3 };
                match value.as_array() {
                    Some(items) if items.len() == n && items.iter().all(|i| number(i).is_some()) => {
                        items.iter().filter_map(number).for_each(&mut push);
                        true
                    }
                    _ => false,
                }
            }
            DialType::Camera3d => {
                let o = value.as_object();
                let fields: Option<Vec<f64>> = CAMERA_FIELDS.iter().map(|f| o.and_then(|o| o.get(*f)).and_then(number)).collect();
                let target = o.and_then(|o| o.get("target")).and_then(Value::as_array);
                match (fields, target) {
                    (Some(fields), Some(t)) if t.iter().all(|i| number(i).is_some()) => {
                        if t.len() != 3 {
                            // `mix_camera` would blend this target element by element and the
                            // clamp would then drop it: no closed form here reproduces that.
                            return Err(PlanError::new(format!(
                                "Camera {} has a value whose target has {} numbers, not 3; the frame plan can't follow how it mixes.",
                                spec.id,
                                t.len()
                            )));
                        }
                        fields.into_iter().chain(t.iter().filter_map(number)).for_each(&mut push);
                        true
                    }
                    _ => false,
                }
            }
            DialType::Bool | DialType::Choice | DialType::Seed => false,
        };
        Ok(Self { mix: mixable.then_some(lanes), shown: packed_lanes(spec, &clamp(spec, &clamp(spec, value))) })
    }

    /// A discrete or unusable value: nothing to mix.
    fn shown(shown: Packed) -> Self {
        Self { mix: None, shown }
    }

    fn number(n: NumVal, shown: Packed) -> Self {
        let mut lanes = Lanes::zero(1);
        Self {
            mix: n.num.map(|x| {
                lanes.x[0] = x;
                lanes
            }),
            shown,
        }
    }
}

/// `lanes_of`: a value's lanes in the mix space.
fn space_lanes(ty: DialType, val: &Val, space: MixSpace) -> Option<Lanes> {
    let m = val.mix?;
    if ty != DialType::Color {
        return Some(m);
    }
    let mut out = Lanes::zero(4);
    out.x[..4].copy_from_slice(&space.lanes(Rgba { r: m.x[0], g: m.x[1], b: m.x[2], a: m.x[3] }));
    Some(out)
}

/// `mix_in(a, b, p)` (discrete values take `b`, or the nearer end when `discrete_takes_target` is
/// false), then both clamps and packing.
fn mix_vals(pipe: &Pipe, a: &Val, b: &Val, p: f64, discrete_takes_target: bool, space: MixSpace) -> Packed {
    let discrete = if !discrete_takes_target && p < 0.5 { a.shown } else { b.shown };
    let (Some(x), Some(y)) = (a.mix, b.mix) else {
        return discrete;
    };
    let lerp = |u: f64, v: f64| u + (v - u) * p;
    match pipe.ty {
        DialType::Number => pipe.finish_number(lerp(x.x[0], y.x[0])),
        DialType::Color => {
            let rgba = |l: &Lanes| Rgba { r: l.x[0], g: l.x[1], b: l.x[2], a: l.x[3] };
            if space == MixSpace::Srgb {
                quantize(Rgba { r: lerp(x.x[0], y.x[0]), g: lerp(x.x[1], y.x[1]), b: lerp(x.x[2], y.x[2]), a: lerp(x.x[3], y.x[3]) })
            } else {
                quantize(space.mix(rgba(&x), rgba(&y), p))
            }
        }
        DialType::Vec2 | DialType::Vec3 => {
            let mut xs = [0.0; 3];
            for (i, o) in xs.iter_mut().enumerate().take(x.len) {
                *o = lerp(x.x[i], y.x[i]);
            }
            pipe.finish_vec(&xs[..x.len])
        }
        DialType::Camera3d => {
            let mut fields = [0.0; 4];
            for (i, o) in fields.iter_mut().enumerate() {
                let delta = if i < 2 { wrap_degrees(y.x[i] - x.x[i]) } else { y.x[i] - x.x[i] };
                *o = x.x[i] + delta * p;
            }
            pipe.finish_camera(fields, [lerp(x.x[4], y.x[4]), lerp(x.x[5], y.x[5]), lerp(x.x[6], y.x[6])])
        }
        DialType::Bool | DialType::Choice | DialType::Seed => discrete,
    }
}

// MARK: - Base values

/// A node's base value (`node_base`, already resolved) three ways: as the state machine reads it
/// (`raw`: `Machine::evaluate` resolves its base once more), that clamped again (`clamped`: what a
/// layer at rest shows, and so what a transition from there starts from), and packed as a look with
/// no states shows it (`one`: the pass's one clamp).
#[derive(Clone, Copy, Debug)]
struct BaseVals {
    raw: Val,
    clamped: Val,
    one: Packed,
}

impl BaseVals {
    fn of(spec: &DialSpec, base: &Value) -> Result<Self, PlanError> {
        let machine = clamp(spec, base);
        Ok(Self {
            raw: Val::of(spec, &machine)?,
            clamped: Val::of(spec, &clamp(spec, &machine))?,
            one: packed_lanes(spec, &machine),
        })
    }

    fn shown(shown: Packed) -> Self {
        Self { raw: Val::shown(shown), clamped: Val::shown(shown), one: shown }
    }
}

/// Where a dial's base comes from until the next prepare.
#[derive(Clone, Debug)]
enum BaseSrc {
    Fixed(Box<BaseVals>),
    /// A number a driver's lag filter moves on the transition clock.
    Number(LagState),
    /// A bool, choice or seed a driver's lag filter sets: `[false, true, unusable]`; the options by
    /// index then the unusable value; the unusable value.
    Bool(LagState, Box<[BaseVals; 3]>),
    Choice(LagState, Vec<BaseVals>),
    Seed(LagState, Box<BaseVals>),
}

impl BaseSrc {
    fn new(spec: &DialSpec, base: &Value, lag: Option<LagState>) -> Result<Self, PlanError> {
        let unusable = || BaseVals::of(spec, &clamp(spec, &Value::Null));
        Ok(match (lag, spec.ty) {
            (Some(lag), DialType::Number) => Self::Number(lag),
            (Some(lag), DialType::Bool) => Self::Bool(
                lag,
                Box::new([BaseVals::of(spec, &Value::Bool(false))?, BaseVals::of(spec, &Value::Bool(true))?, unusable()?]),
            ),
            (Some(lag), DialType::Choice) => {
                let mut vals = Vec::new();
                for option in spec.options.iter().flatten() {
                    vals.push(BaseVals::of(spec, &Value::String(option.clone()))?);
                }
                vals.push(unusable()?);
                Self::Choice(lag, vals)
            }
            (Some(lag), DialType::Seed) => Self::Seed(lag, Box::new(unusable()?)),
            // A colour, vector or camera reads a driver's number as unusable: its base stays put.
            _ => Self::Fixed(Box::new(BaseVals::of(spec, base)?)),
        })
    }

    /// The base at `transition_secs`, as `node_base` resolves it.
    fn at(&self, pipe: &Pipe, transition_secs: f64) -> BaseVals {
        let whole = |v: f64| (v.is_finite() && v == v.trunc() && v.abs() <= MAX_EXACT).then_some(v as i64);
        match self {
            Self::Fixed(vals) => **vals,
            Self::Number(lag) => {
                // `node_base` writes the filter's value through JSON and resolves it; the machine
                // resolves it again; a layer clamps it; the pass clamps it.
                let c = &pipe.num;
                let base = c.apply(NumVal::json(lag.value_at(transition_secs)));
                let machine = c.apply(base);
                let rest = c.apply(machine);
                let pack = |n: NumVal| {
                    let mut out = [0.0; 8];
                    out[0] = n.num.unwrap_or(0.0);
                    out
                };
                BaseVals {
                    raw: Val::number(machine, pack(c.apply(rest))),
                    clamped: Val::number(rest, pack(c.apply(c.apply(rest)))),
                    one: pack(machine),
                }
            }
            Self::Bool(lag, vals) => {
                let v = lag.value_at(transition_secs);
                if v.is_finite() {
                    vals[usize::from(v != 0.0)]
                } else {
                    vals[2]
                }
            }
            Self::Choice(lag, vals) => {
                let last = vals.len() - 1;
                match whole(lag.value_at(transition_secs)) {
                    Some(i) if i >= 0 && (i as u64) < last as u64 => vals[i as usize],
                    _ => vals[last],
                }
            }
            Self::Seed(lag, unusable) => match whole(lag.value_at(transition_secs)) {
                Some(i) => {
                    let mut shown = [0.0; 8];
                    for (lane, f) in shown.iter_mut().zip(seed_of_whole(i)) {
                        *lane = f64::from(f);
                    }
                    BaseVals::shown(shown)
                }
                None => **unusable,
            },
        }
    }
}

/// `seed_to_vec4(&i.to_string())`, the decimal digits written on the stack.
fn seed_of_whole(i: i64) -> [f32; 4] {
    let mut buf = [0u8; 20];
    let mut at = buf.len();
    let mut u = i.unsigned_abs();
    loop {
        at -= 1;
        buf[at] = b'0' + (u % 10) as u8;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    if i < 0 {
        at -= 1;
        buf[at] = b'-';
    }
    seed_to_vec4(std::str::from_utf8(&buf[at..]).unwrap_or_default())
}

// MARK: - Compiled layers

/// Where a value in a closed form comes from.
#[derive(Clone, Debug)]
enum Src {
    Fixed(Val),
    /// The node's base for this dial, this frame.
    Base,
    /// The base clamped once more.
    BaseClamped,
}

/// A state's value for one dial (its own, else the base), and that value clamped.
#[derive(Clone, Debug)]
struct Target {
    raw: Src,
    clamped: Src,
}

#[derive(Clone, Copy, Debug)]
enum LaneKind {
    Cut,
    Curve { curve: Curve, duration: f64, delay: f64 },
    Spring { spring: PhysicalSpring, delay: f64 },
}

#[derive(Clone, Debug)]
enum LaneFrom {
    /// Absolute lanes (a carried lane transition).
    Lanes(Lanes),
    /// The lanes of a value: the state a chained transition left, clamped.
    Clamped(Src),
}

/// One dial's motion in a skin transition.
#[derive(Clone, Debug)]
struct LaneMotion {
    kind: LaneKind,
    from: LaneFrom,
    v0: Lanes,
}

impl LaneMotion {
    fn carried(m: &DialMotion) -> Self {
        match m {
            DialMotion::Cut => Self { kind: LaneKind::Cut, from: LaneFrom::Lanes(Lanes::zero(0)), v0: Lanes::zero(0) },
            DialMotion::Curve { from, curve, duration, delay } => Self {
                kind: LaneKind::Curve { curve: *curve, duration: *duration, delay: *delay },
                from: LaneFrom::Lanes(*from),
                v0: Lanes::zero(MAX_LANES),
            },
            DialMotion::Spring { from, v0, spring, delay } => {
                Self { kind: LaneKind::Spring { spring: *spring, delay: *delay }, from: LaneFrom::Lanes(*from), v0: *v0 }
            }
        }
    }
}

/// What an arrival at rest in a state fires.
#[derive(Clone, Debug)]
enum Fire {
    /// A zero-length transition, or a skin one where every dial cuts: at rest in `to` at once.
    Instant(usize),
    Legacy { to: usize, duration: f64, curve: Curve },
    Lanes { to: usize, motions: Vec<Option<LaneMotion>> },
}

/// A layer's motion as an evaluation starts it.
#[derive(Clone, Debug)]
enum Start {
    /// At rest in the initial state (or none, the last index), checks still to run.
    Initial(usize),
    /// A resumed rest: its checks have run.
    Rest(usize),
    Legacy { from: Vec<Src>, to: usize, start: f64, duration: f64, curve: Curve },
    Lanes { to: usize, start: f64, motions: Vec<Option<LaneMotion>> },
}

/// Where a running transition's starting values come from.
#[derive(Clone, Copy, Debug)]
enum Origin {
    Start,
    /// The state the chain fired it from.
    Arrived(usize),
}

/// A layer's motion during one frame's evaluation.
#[derive(Clone, Copy, Debug)]
enum Live {
    Rest(usize),
    Legacy { from: Origin, to: usize, start: f64, duration: f64, curve: Curve },
    Lanes { from: Origin, to: usize, start: f64 },
}

/// One state layer's tables. State `n` (one past the last) is "no state".
#[derive(Clone, Debug)]
struct LayerTable {
    /// Look dial indices this layer owns, in layer order.
    dials: Vec<usize>,
    /// `(states + 1) * dials`.
    targets: Vec<Target>,
    /// By state: what an arrival there fires.
    on_arrive: Vec<Option<Fire>>,
    start: Start,
}

#[derive(Clone, Debug)]
struct StateLayer {
    table: LayerTable,
    /// Scratch for lap skipping: the last arrival time by state (NaN: none yet).
    arrivals: Vec<f64>,
}

/// A blend layer: one state's targets, or two mixed at a fixed position.
#[derive(Clone, Debug)]
struct BlendLayer {
    dials: Vec<usize>,
    a: Vec<Src>,
    b: Option<(Vec<Src>, f64)>,
}

/// A frozen scene pass's lanes for one dial: its floats (std140 blends), and its value as
/// `blend_pass` mixes values (FlatDials blends).
#[derive(Clone, Copy, Debug)]
struct Frozen {
    floats: Packed,
    num: Option<f64>,
    mix: Option<Lanes>,
    packed: Packed,
    yaw: Option<f64>,
    pitch: Option<f64>,
}

/// Shared reads while a node evaluates.
struct Ctx<'a> {
    pipes: &'a [Pipe],
    space: MixSpace,
    base: &'a [BaseVals],
}

impl Ctx<'_> {
    fn val<'v>(&'v self, src: &'v Src, dial: usize) -> &'v Val {
        match src {
            Src::Fixed(v) => v,
            Src::Base => &self.base[dial].raw,
            Src::BaseClamped => &self.base[dial].clamped,
        }
    }

    fn start_lanes(&self, m: &LaneMotion, dial: usize) -> Option<Lanes> {
        match &m.from {
            LaneFrom::Lanes(l) => Some(*l),
            LaneFrom::Clamped(src) => space_lanes(self.pipes[dial].ty, self.val(src, dial), self.space),
        }
    }
}

impl LayerTable {
    fn target(&self, state: usize, k: usize) -> &Target {
        &self.targets[state * self.dials.len() + k]
    }

    fn motions(&self, from: Origin) -> &[Option<LaneMotion>] {
        match from {
            Origin::Start => match &self.start {
                Start::Lanes { motions, .. } => motions,
                _ => &[],
            },
            Origin::Arrived(s) => match &self.on_arrive[s] {
                Some(Fire::Lanes { motions, .. }) => motions,
                _ => &[],
            },
        }
    }

    fn legacy_from(&self, from: Origin, k: usize) -> &Src {
        match (from, &self.start) {
            (Origin::Start, Start::Legacy { from, .. }) => &from[k],
            (Origin::Arrived(s), _) => &self.target(s, k).clamped,
            // A start that isn't legacy never runs a legacy origin.
            (Origin::Start, _) => &self.target(self.on_arrive.len() - 1, k).raw,
        }
    }

    /// `LayerRun::check` at rest with no trigger: fire what arriving there fires, chaining through
    /// zero-length transitions.
    fn check(&self, live: &mut Live, steps: &mut u32, time: f64) {
        while *steps < MAX_STEPS {
            let Live::Rest(s) = *live else {
                return;
            };
            let Some(fire) = &self.on_arrive[s] else {
                return;
            };
            *steps += 1;
            match fire {
                Fire::Instant(to) => *live = Live::Rest(*to),
                Fire::Legacy { to, duration, curve } => {
                    *live = Live::Legacy { from: Origin::Arrived(s), to: *to, start: time, duration: *duration, curve: *curve };
                    return;
                }
                Fire::Lanes { to, .. } => {
                    *live = Live::Lanes { from: Origin::Arrived(s), to: *to, start: time };
                    return;
                }
            }
        }
    }

    /// Seconds from a lane transition's start until its last dial is at rest for good.
    #[allow(clippy::needless_range_loop)] // lane i also picks its period and span
    fn lanes_end(&self, ctx: &Ctx<'_>, from: Origin, to: usize) -> f64 {
        let mut end = 0.0f64;
        for (k, m) in self.motions(from).iter().enumerate() {
            let Some(m) = m else {
                continue;
            };
            let d = self.dials[k];
            let pipe = &ctx.pipes[d];
            let dial_end = match m.kind {
                LaneKind::Cut => 0.0,
                LaneKind::Curve { duration, delay, .. } => delay + duration,
                LaneKind::Spring { spring, delay } => {
                    match (space_lanes(pipe.ty, ctx.val(&self.target(to, k).raw, d), ctx.space), ctx.start_lanes(m, d)) {
                        (Some(g), Some(f)) => {
                            let mut settle = 0.0f64;
                            for i in 0..g.len.min(f.len) {
                                let d0 = shortest_delta(f.x[i] - g.x[i], pipe.period[i]);
                                settle = settle.max(spring.lane(d0, m.v0.x[i], pipe.span[i]).settle);
                            }
                            delay + settle
                        }
                        // No starting lanes: the dial cuts.
                        _ => 0.0,
                    }
                }
            };
            end = end.max(dial_end);
        }
        end
    }

    fn arrival(&self, ctx: &Ctx<'_>, live: &Live) -> Option<(usize, f64)> {
        match *live {
            Live::Rest(_) => None,
            Live::Legacy { to, start, duration, .. } => Some((to, start + duration)),
            Live::Lanes { from, to, start } => Some((to, start + self.lanes_end(ctx, from, to))),
        }
    }

    /// `LayerRun::advance`: finish transitions that end by `time`, each arrival firing the next,
    /// whole laps of a loop skipped.
    fn advance(&self, ctx: &Ctx<'_>, arrivals: &mut [f64], live: &mut Live, steps: &mut u32, time: f64) {
        arrivals.fill(f64::NAN);
        loop {
            let (to, end) = match self.arrival(ctx, live) {
                Some((to, end)) if end <= time && *steps < MAX_STEPS => (to, end),
                _ => break,
            };
            let mut arrived = end;
            let last = arrivals[to];
            if arrived > last {
                let lap = arrived - last;
                let mut laps = ((time - arrived) / lap).floor();
                if arrived + laps * lap > time {
                    laps -= 1.0;
                }
                if laps >= 1.0 {
                    arrived += laps * lap;
                    arrivals.fill(f64::NAN);
                }
            }
            arrivals[to] = arrived;
            *live = Live::Rest(to);
            self.check(live, steps, arrived);
        }
    }

    /// The layer's dials at `time`, each clamped twice and packed, into `out` by look dial index.
    fn values(&self, ctx: &Ctx<'_>, live: &Live, time: f64, out: &mut [Packed]) {
        match *live {
            Live::Rest(s) => {
                for (k, &d) in self.dials.iter().enumerate() {
                    out[d] = ctx.val(&self.target(s, k).raw, d).shown;
                }
            }
            Live::Legacy { from, to, start, duration, curve } => {
                let p = curve.eval(swift_min(1.0, swift_max(0.0, (time - start) / duration)));
                for (k, &d) in self.dials.iter().enumerate() {
                    let b = ctx.val(&self.target(to, k).raw, d);
                    let a = ctx.val(self.legacy_from(from, k), d);
                    out[d] = mix_vals(&ctx.pipes[d], a, b, p, true, ctx.space);
                }
            }
            Live::Lanes { from, to, start } => {
                let motions = self.motions(from);
                for (k, &d) in self.dials.iter().enumerate() {
                    let g = ctx.val(&self.target(to, k).raw, d);
                    out[d] = match motions.get(k).and_then(Option::as_ref) {
                        Some(m) => lane_shown(ctx, m, g, d, time - start),
                        None => g.shown,
                    };
                }
            }
        }
    }
}

/// `lane_value` then both clamps and packing.
#[allow(clippy::needless_range_loop)] // lane i also picks its period and span
fn lane_shown(ctx: &Ctx<'_>, m: &LaneMotion, goal: &Val, dial: usize, t: f64) -> Packed {
    let pipe = &ctx.pipes[dial];
    let Some(g) = space_lanes(pipe.ty, goal, ctx.space) else {
        return goal.shown;
    };
    let from = match m.kind {
        LaneKind::Cut => return goal.shown,
        _ => match ctx.start_lanes(m, dial) {
            Some(f) => f,
            None => return goal.shown,
        },
    };
    let mut x = g;
    let n = g.len.min(from.len);
    match m.kind {
        LaneKind::Cut => {}
        LaneKind::Curve { curve, duration, delay } => {
            let p = curve.eval(clamp01((t - delay) / duration));
            for i in 0..n {
                x.x[i] = from.x[i] + shortest_delta(g.x[i] - from.x[i], pipe.period[i]) * p;
            }
        }
        LaneKind::Spring { spring, delay } => {
            let te = t - delay;
            for i in 0..n {
                if te <= 0.0 {
                    x.x[i] = from.x[i];
                    continue;
                }
                let lane = spring.lane(shortest_delta(from.x[i] - g.x[i], pipe.period[i]), m.v0.x[i], pipe.span[i]);
                x.x[i] = g.x[i] + spring.lane_at(&lane, te).0;
            }
        }
    }
    pipe.finish_lanes(&x, ctx.space)
}

impl StateLayer {
    fn run(&mut self, ctx: &Ctx<'_>, time: f64, out: &mut [Packed]) {
        let t = &self.table;
        let mut steps = 0u32;
        let mut live = match &t.start {
            Start::Initial(s) | Start::Rest(s) => Live::Rest(*s),
            Start::Legacy { to, start, duration, curve, .. } => {
                Live::Legacy { from: Origin::Start, to: *to, start: *start, duration: *duration, curve: *curve }
            }
            Start::Lanes { to, start, .. } => Live::Lanes { from: Origin::Start, to: *to, start: *start },
        };
        if matches!(t.start, Start::Initial(_)) {
            t.check(&mut live, &mut steps, 0.0);
        }
        t.advance(ctx, &mut self.arrivals, &mut live, &mut steps, time);
        t.values(ctx, &live, time, out);
    }
}

/// One node compiled for frames until the next prepare, with its scratch.
#[derive(Clone, Debug)]
struct NodeProg {
    /// The states clock's start on the cue clock (`None`: stopped at 0) and the epoch on it.
    clock_start: Option<f64>,
    epoch: f64,
    has_states: bool,
    bases: Vec<BaseSrc>,
    state_layers: Vec<StateLayer>,
    blend_layers: Vec<BlendLayer>,
    frozen: Option<Vec<Frozen>>,
    base: Vec<BaseVals>,
    out: Vec<Packed>,
}

impl NodeProg {
    /// Every dial's packed lanes at this frame, before any scene blend, into `out`.
    fn fill(&mut self, pipes: &[Pipe], space: MixSpace, clock: &FrameClock) {
        for ((slot, src), pipe) in self.base.iter_mut().zip(&self.bases).zip(pipes) {
            *slot = src.at(pipe, clock.transition_secs);
        }
        if !self.has_states {
            for (o, b) in self.out.iter_mut().zip(&self.base) {
                *o = b.one;
            }
            return;
        }
        // `StateRun::canvas_time`, then the machine's time since the epoch.
        let canvas = self.clock_start.map_or(0.0, |start| swift_max(0.0, clock.cue_clock.secs - start));
        let time = swift_max(0.0, canvas - self.epoch);
        let ctx = Ctx { pipes, space, base: &self.base };
        for layer in &mut self.state_layers {
            layer.run(&ctx, time, &mut self.out);
        }
        for blend in &self.blend_layers {
            for (k, &d) in blend.dials.iter().enumerate() {
                let a = ctx.val(&blend.a[k], d);
                self.out[d] = match &blend.b {
                    Some((b, p)) => mix_vals(&pipes[d], a, ctx.val(&b[k], d), *p, false, space),
                    None => a.shown,
                };
            }
        }
    }
}

// MARK: - The plan

#[derive(Clone, Debug)]
struct CompiledPass {
    layout: PassLayout,
    module: String,
    fingerprint: u64,
    space: MixSpace,
    pipes: Vec<Pipe>,
    /// Each dial's (offset, width) in floats in the params block.
    slots: Vec<(usize, usize)>,
    /// Each dial's (offset, width) in a pass's canonical packed floats (a frozen scene pass's).
    reflected: Vec<(usize, usize)>,
    scratch: Vec<f32>,
    last: Vec<u8>,
    primed: bool,
    last_pixels: Option<[u32; 2]>,
}

#[derive(Clone, Copy, Debug)]
struct SceneProg {
    start: f64,
    duration: f64,
    progress: Progress,
    /// It settled, or a calm frame landed it: it stays landed, as the runtime drops it.
    ended: bool,
}

#[derive(Clone, Debug)]
struct Prepared {
    nodes: Vec<NodeProg>,
    scene: Option<SceneProg>,
}

/// A document's live passes compiled for the hot path. See the module docs.
#[derive(Clone, Debug)]
pub struct FramePlan {
    passes: Vec<CompiledPass>,
    writes: Vec<PassWrite>,
    arena_len: usize,
    y_sign: f32,
    prepared: Option<Prepared>,
}

/// `n` rounded up to a multiple of `align` (a power of two), or `None` past `usize::MAX`.
fn align_up(n: usize, align: usize) -> Option<usize> {
    Some(n.checked_add(align - 1)? & !(align - 1))
}

impl FramePlan {
    /// Compile `passes` for `doc`, in drawing order: at open and at every reload. `emitted` holds
    /// the packed layouts the bundle's compiled shaders carry, by shader key
    /// ([`ParamsTable::from_shader_bundle`]); a pass takes its [`PassSpec::shader`]'s, else its
    /// node's module's, and one without any is from a bundle before packed layouts and packs by
    /// reflection. A pass may sample only passes drawn before it ([`InputSource::Pass`]). `y_sign`
    /// is +1 (WebGL2, GLES3) or -1 (Metal, WebGPU, Vulkan); `offset_alignment` is the device's
    /// uniform offset alignment (a power of two, at least 16). Every offset and the arena's length
    /// are worked out with checked arithmetic first, so a layout that doesn't fit is refused whole.
    pub fn compile(
        doc: &RenderDocument,
        modules: &ModuleSet,
        passes: &[PassSpec],
        emitted: &BTreeMap<String, ParamsTable>,
        y_sign: f32,
        offset_alignment: usize,
    ) -> Result<Self, PlanError> {
        Self::check_device(y_sign, offset_alignment)?;
        let too_large = || PlanError::new(format!("The passes don't fit in an arena at an offset alignment of {offset_alignment}."));
        let mut compiled = Vec::with_capacity(passes.len());
        let mut at = 0usize;
        for (i, spec) in passes.iter().enumerate() {
            if passes[..i].iter().any(|p| p.id == spec.id) {
                return Err(PlanError::new(format!("Two passes are called {}.", spec.id)));
            }
            if ![1.0, 0.5, 0.25].contains(&spec.scale) {
                return Err(PlanError::new(format!("Pass {} has scale {}; a pass scale is 1, 0.5 or 0.25.", spec.id, spec.scale)));
            }
            spec.check_inputs(i, passes)?;
            let node = doc
                .node(&spec.node)
                .ok_or_else(|| PlanError::new(format!("Pass {} draws node {}, which the document doesn't have.", spec.id, spec.node)))?;
            let module = modules
                .get(&node.module)
                .ok_or_else(|| PlanError::new(format!("Pass {} needs module {}, which isn't loaded.", spec.id, node.module)))?;
            let look = &module.look;
            if let Some((i, d)) = look.dials.iter().enumerate().find(|(i, d)| look.dials[..*i].iter().any(|e| e.id == d.id)) {
                return Err(PlanError::new(format!("Module {} has two params called {} (the second at {i}).", node.module, d.id)));
            }
            let reflected = ParamsTable::reflect(look);
            let (slots, bytes) = match spec.packing {
                ParamPacking::Std140 => {
                    let key = spec.shader.as_deref().unwrap_or(&node.module);
                    let table = match emitted.get(key) {
                        Some(table) => {
                            table.check(key, look)?;
                            table
                        }
                        None => &reflected,
                    };
                    (table.slots(look), table.size)
                }
                ParamPacking::Float4PerDial => {
                    ((0..look.dials.len()).map(|i| (4 * i, 4)).collect(), 16 * look.dials.len().max(1))
                }
            };
            let frame_start = align_up(at, offset_alignment).ok_or_else(too_large)?;
            let frame_end = frame_start.checked_add(FRAME_RECORD_BYTES).ok_or_else(too_large)?;
            let params_start = align_up(frame_end, offset_alignment).ok_or_else(too_large)?;
            let params_end = params_start.checked_add(bytes).ok_or_else(too_large)?;
            at = params_end;
            compiled.push(CompiledPass {
                layout: PassLayout { spec: spec.clone(), frame: frame_start..frame_end, params: params_start..params_end },
                module: node.module.clone(),
                fingerprint: module.fingerprint,
                space: look.mix_space,
                pipes: look.dials.iter().map(Pipe::new).collect(),
                slots,
                reflected: reflected.slots(look),
                scratch: Vec::new(),
                last: Vec::new(),
                primed: false,
                last_pixels: None,
            });
        }
        if at > isize::MAX as usize {
            return Err(too_large());
        }
        for pass in &mut compiled {
            let bytes = pass.layout.params.len();
            pass.scratch = vec![0.0; bytes / 4];
            pass.last = vec![0; bytes];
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
        Ok(Self { passes: compiled, writes, arena_len: at, y_sign, prepared: None })
    }

    /// Why a device's `y_sign` and uniform `offset_alignment` can't take a plan, if they can't:
    /// a sign that isn't +1 or -1, or an alignment that isn't a power of two of at least 16. Past
    /// this, [`FramePlan::compile`] refuses an alignment only when the passes at it would overrun
    /// the address space.
    pub fn check_device(y_sign: f32, offset_alignment: usize) -> Result<(), PlanError> {
        if y_sign != 1.0 && y_sign != -1.0 {
            return Err(PlanError::new(format!("y_sign is +1 or -1, not {y_sign}.")));
        }
        if !offset_alignment.is_power_of_two() || offset_alignment < 16 {
            return Err(PlanError::new(format!("An offset alignment of {offset_alignment} isn't a power of two of at least 16.")));
        }
        Ok(())
    }

    /// Bytes a frame writes: the arena must be at least this long.
    pub fn arena_len(&self) -> usize {
        self.arena_len
    }

    /// Every pass's place in the arena, in pass order. Fixed for the plan's life.
    pub fn layouts(&self) -> impl Iterator<Item = &PassLayout> {
        self.passes.iter().map(|p| &p.layout)
    }

    /// Whether [`FramePlan::eval_frame`] can run.
    pub fn is_prepared(&self) -> bool {
        self.prepared.is_some()
    }

    /// The next frame clears every feedback pass's previous frame (after a seek).
    pub fn restart_feedback(&mut self) {
        for pass in &mut self.passes {
            pass.last_pixels = None;
        }
    }

    /// Land in `runtime` a scene transition this plan's frames saw settle or end in calm, as the
    /// evaluation of such a frame drops it. Call it on the runtime the plan was prepared from,
    /// before a control changes that runtime (not after replacing it, as a seek does), so the
    /// control finds what a host drawing canonical frames would have left. Returns whether it
    /// landed one.
    pub fn land_ended(&self, runtime: &mut LiveRuntime) -> bool {
        let Some(scene) = self.prepared.as_ref().and_then(|p| p.scene).filter(|s| s.ended) else {
            return false;
        };
        let same = runtime.scene_motion().is_some_and(|(start, duration, ..)| start == scene.start && duration == scene.duration);
        same && runtime.land_transition()
    }

    /// Bring the runtime up to `clock` (one canonical evaluation, as [`LiveRuntime::evaluate`])
    /// and compile every pass's node into the closed forms frames run until the next prepare.
    /// Call it after compiling and after every control (with [`FramePlan::land_ended`] before the
    /// control); it allocates, frames don't. On an error the plan is left unprepared.
    pub fn prepare(
        &mut self,
        runtime: &mut LiveRuntime,
        doc: &RenderDocument,
        modules: &ModuleSet,
        clock: &FrameClock,
        surface: &Surface,
    ) -> Result<(), PlanError> {
        self.prepared = None;
        for pass in &self.passes {
            if modules.fingerprint(&pass.module) != Some(pass.fingerprint) {
                return Err(PlanError::new(format!(
                    "Module {} changed since the frame plan was compiled: compile it again.",
                    pass.module
                )));
            }
        }
        runtime.evaluate(doc, modules, clock, surface);
        let motion = runtime.scene_motion();
        let mut nodes = Vec::with_capacity(self.passes.len());
        for pass in &self.passes {
            nodes.push(prepare_node(pass, runtime, doc, modules, clock, motion.map(|(_, _, _, from)| from))?);
        }
        let scene = motion.map(|(start, duration, progress, _)| SceneProg { start, duration, progress, ended: false });
        self.prepared = Some(Prepared { nodes, scene });
        Ok(())
    }

    /// Evaluate one frame at `clock` on `surface` into `arena`, with no heap allocation.
    /// `frame_index` is the host's monotonic frame counter ([`ClockState`]). The arena's length,
    /// the plan's preparation and every module's content are checked before a byte is written.
    pub fn eval_frame(
        &mut self,
        modules: &ModuleSet,
        clock: &FrameClock,
        surface: &Surface,
        frame_index: u32,
        arena: &mut [u8],
    ) -> Result<FrameWrite<'_>, FrameError> {
        if arena.len() < self.arena_len {
            return Err(FrameError::TooSmall { needed: self.arena_len, got: arena.len() });
        }
        let Some(prepared) = self.prepared.as_mut() else {
            return Err(FrameError::Unprepared);
        };
        if let Some(pass) = self.passes.iter().position(|p| modules.fingerprint(&p.module) != Some(p.fingerprint)) {
            return Err(FrameError::Stale { pass });
        }
        let mut blend: Option<(f64, f64)> = None;
        if let Some(scene) = prepared.scene.as_mut().filter(|s| !s.ended) {
            let tau = if scene.duration > 0.0 { (clock.transition_secs - scene.start) / scene.duration } else { f64::INFINITY };
            if clock.calm || tau >= scene.progress.settle() {
                scene.ended = true;
            } else {
                blend = Some((scene.progress.at(tau), clock.transition_secs - scene.start));
            }
        }
        for ((pass, node), write) in self.passes.iter_mut().zip(prepared.nodes.iter_mut()).zip(self.writes.iter_mut()) {
            let scale = pass.layout.spec.scale;
            let pixels = pass_pixels(surface, scale);
            let record = FrameRecord {
                resolution: [pixels[0] as f32, pixels[1] as f32],
                backing_scale: surface.backing_scale as f32,
                mm_per_px: (surface.mm_per_px.unwrap_or(DEFAULT_MM_PER_PX) / scale) as f32,
                ambient_secs: clock.ambient_secs as f32,
                cue_secs: clock.since_last_input_secs as f32,
                transition_secs: blend.map_or(0.0, |(_, elapsed)| elapsed) as f32,
                calm: if clock.calm { 1.0 } else { 0.0 },
                aspect: if pixels[1] > 0 { (f64::from(pixels[0]) / f64::from(pixels[1])) as f32 } else { 0.0 },
                y_sign: self.y_sign,
                frame_index,
            };
            arena[pass.layout.frame.clone()].copy_from_slice(&record.to_bytes());
            node.fill(&pass.pipes, pass.space, clock);
            pass.pack(node, blend.map(|(p, _)| p));
            let out = &mut arena[pass.layout.params.clone()];
            for (chunk, f) in out.chunks_exact_mut(4).zip(&pass.scratch) {
                chunk.copy_from_slice(&f.to_le_bytes());
            }
            write.params_dirty = !pass.primed || pass.last.as_slice() != &*out;
            if write.params_dirty {
                pass.last.copy_from_slice(out);
                pass.primed = true;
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
        Ok(FrameWrite { passes: &self.writes })
    }
}

impl CompiledPass {
    /// Fill `scratch` with this frame's params: the node's lanes, blended with the frozen scene
    /// pass at `scene` progress.
    fn pack(&mut self, node: &NodeProg, scene: Option<f64>) {
        self.scratch.fill(0.0);
        let packing = self.layout.spec.packing;
        for (d, pipe) in self.pipes.iter().enumerate() {
            let live = node.out[d];
            let lanes = match (scene, node.frozen.as_ref()) {
                (Some(p), Some(frozen)) => {
                    let f = &frozen[d];
                    // `unwrap_arcs`: the live yaw and pitch moved by whole turns to within half a
                    // turn of the frozen ones (the floats as is; the values through JSON).
                    let mut floats = live;
                    let mut values = live;
                    if pipe.ty == DialType::Camera3d {
                        for (lane, from) in [(0, f.yaw), (1, f.pitch)] {
                            if let Some(a) = from {
                                let unwrapped = a + wrap_degrees(live[lane] - a);
                                floats[lane] = unwrapped;
                                values[lane] = json_lane(unwrapped);
                            }
                        }
                    }
                    match packing {
                        ParamPacking::Std140 => blend_floats(pipe.ty, &f.floats, &floats, p, self.space),
                        ParamPacking::Float4PerDial => blend_values(pipe.ty, f, &values, p, self.space),
                    }
                }
                _ => live,
            };
            let (offset, width) = self.slots[d];
            for (k, lane) in lanes.iter().take(width).enumerate() {
                if let Some(slot) = self.scratch.get_mut(offset + k) {
                    *slot = *lane as f32;
                }
            }
        }
    }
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
#[allow(clippy::needless_range_loop)] // lane i of both ends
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

/// `blend_pass` on values, for `FlatDials`: numbers as `blend_scalar`, colours mixed (in the mix
/// space) and written as hex, vectors linearly, cameras along the shorter arc, the rest (and any
/// value that doesn't mix) as the nearer end.
#[allow(clippy::needless_range_loop)] // lane i of both ends
fn blend_values(ty: DialType, f: &Frozen, to: &Packed, p: f64, space: MixSpace) -> Packed {
    if p == 0.0 {
        return f.packed;
    }
    // `snap`: the frozen value until halfway (a NaN progress stays frozen); `mix`'s discrete pick:
    // the frozen value below halfway (a NaN progress takes the live one).
    let snap = if p >= 0.5 { *to } else { f.packed };
    let pick = |q: f64| if q < 0.5 { f.packed } else { *to };
    let mut out = [0.0; 8];
    match ty {
        DialType::Number => match f.num {
            Some(a) => out[0] = json_lane(blend_scalar(a, to[0], p)),
            None => return snap,
        },
        DialType::Color => {
            let pc = clamp01(p);
            let Some(a) = f.mix else {
                return pick(pc);
            };
            let a = Rgba { r: a.x[0], g: a.x[1], b: a.x[2], a: a.x[3] };
            let b = Rgba { r: to[0], g: to[1], b: to[2], a: to[3] };
            let lerp = |u: f64, v: f64| u + (v - u) * pc;
            return if space == MixSpace::Srgb {
                quantize(Rgba { r: lerp(a.r, b.r), g: lerp(a.g, b.g), b: lerp(a.b, b.b), a: lerp(a.a, b.a) })
            } else {
                quantize(space.mix(a, b, pc))
            };
        }
        DialType::Vec2 | DialType::Vec3 => {
            let Some(a) = f.mix else {
                return pick(p);
            };
            for i in 0..a.len {
                out[i] = json_lane(a.x[i] + (to[i] - a.x[i]) * p);
            }
        }
        DialType::Camera3d => {
            let Some(a) = f.mix else {
                return snap;
            };
            for i in 0..7 {
                let delta = if i < 2 { wrap_degrees(to[i] - a.x[i]) } else { to[i] - a.x[i] };
                out[i] = json_lane(a.x[i] + delta * p);
            }
        }
        DialType::Bool | DialType::Choice | DialType::Seed => return snap,
    }
    out
}

// MARK: - Preparing a node

/// The motion a skin transition gives a dial whose starting value has lanes.
fn lane_kind(motion: MotionSpec) -> LaneKind {
    match motion {
        MotionSpec::Spring { duration, bounce, delay } => {
            PhysicalSpring::new(duration, bounce).map_or(LaneKind::Cut, |spring| LaneKind::Spring { spring, delay: delay.max(0.0) })
        }
        MotionSpec::Curve { curve, duration, delay } if duration > 0.0 => LaneKind::Curve { curve, duration, delay: delay.max(0.0) },
        _ => LaneKind::Cut,
    }
}

/// Whether a value a transition starts from has lanes (`lanes_of` is `Some`), known at prepare.
fn has_lanes(src: &Src, base: &BaseSrc) -> bool {
    match (src, base) {
        (Src::Fixed(v), _) => v.mix.is_some(),
        (Src::Base, BaseSrc::Fixed(b)) => b.raw.mix.is_some(),
        (Src::BaseClamped, BaseSrc::Fixed(b)) => b.clamped.mix.is_some(),
        (_, BaseSrc::Number(_)) => true,
        _ => false,
    }
}

fn frozen_of(pass: &CompiledPass, look: &Look, from: &EvaluatedPass, floats: usize) -> Option<Vec<Frozen>> {
    if from.module_id != pass.module || from.packed.floats.len() != floats {
        return None;
    }
    let mut out = Vec::with_capacity(look.dials.len());
    for (spec, &(offset, width)) in look.dials.iter().zip(&pass.reflected) {
        let value = from.value(&spec.id)?;
        let mut lanes = [0.0; 8];
        for (lane, f) in lanes.iter_mut().zip(from.packed.floats.get(offset..offset + width)?) {
            *lane = f64::from(*f);
        }
        let field = |name: &str| value.get(name).and_then(number);
        let mix = match spec.ty {
            // A camera mixes with a live one (a three-number target) only with a target of three.
            DialType::Camera3d => {
                let fields: Option<Vec<f64>> = CAMERA_FIELDS.iter().map(|f| field(f)).collect();
                let target = value.get("target").and_then(Value::as_array).filter(|t| t.len() == 3);
                match (fields, target) {
                    (Some(fields), Some(t)) if t.iter().all(|i| number(i).is_some()) => {
                        let mut l = Lanes::zero(7);
                        for (o, x) in l.x.iter_mut().zip(fields.into_iter().chain(t.iter().filter_map(number))) {
                            *o = x;
                        }
                        Some(l)
                    }
                    _ => None,
                }
            }
            _ => Val::of(spec, value).ok()?.mix,
        };
        let camera = spec.ty == DialType::Camera3d;
        out.push(Frozen {
            floats: lanes,
            num: number(value),
            mix,
            packed: packed_lanes(spec, value),
            yaw: if camera { field("yaw_deg") } else { None },
            pitch: if camera { field("pitch_deg") } else { None },
        });
    }
    Some(out)
}

/// Compile one pass's node from the runtime as it stands after prepare's evaluation.
fn prepare_node(
    pass: &CompiledPass,
    runtime: &LiveRuntime,
    doc: &RenderDocument,
    modules: &ModuleSet,
    clock: &FrameClock,
    scene_from: Option<&[EvaluatedPass]>,
) -> Result<NodeProg, PlanError> {
    let node_id = pass.layout.spec.node.as_str();
    let node = doc.node(node_id).ok_or_else(|| PlanError::new(format!("The document has no node {node_id}.")))?;
    let module = modules.get(&pass.module).ok_or_else(|| PlanError::new(format!("Module {} isn't loaded.", pass.module)))?;
    let look = &module.look;
    let run = runtime.state_run(node_id).ok_or_else(|| PlanError::new(format!("Node {node_id} wasn't evaluated.")))?;
    let base_map = runtime.base_at(doc, look, node, clock.transition_secs);
    let mut bases = Vec::with_capacity(look.dials.len());
    for spec in &look.dials {
        // The last binding with a filter wins, as `node_base` writes them in order.
        let lag = doc.drivers.iter().rev().filter(|b| b.node == node.id && b.param == spec.id).find_map(|b| runtime.lag(&b.id));
        bases.push(BaseSrc::new(spec, base_map.get(&spec.id).unwrap_or(&spec.default), lag)?);
    }
    let base: Vec<BaseVals> = bases.iter().zip(&pass.pipes).map(|(b, pipe)| b.at(pipe, clock.transition_secs)).collect();
    let frozen = scene_from
        .and_then(|from| from.iter().find(|p| p.node_id == node_id))
        .and_then(|f| frozen_of(pass, look, f, module.layout.floats));
    let mut prog = NodeProg {
        clock_start: run.clock_start(),
        epoch: run.epoch(),
        has_states: !look.states.is_empty(),
        bases,
        state_layers: Vec::new(),
        blend_layers: Vec::new(),
        frozen,
        out: base.iter().map(|b| b.one).collect(),
        base,
    };
    if !prog.has_states {
        return Ok(prog);
    }
    let (epoch_inputs, carry, events) = run.epoch_parts();
    if !events.is_empty() {
        return Err(PlanError::new(format!(
            "Node {node_id} has input events after the prepared time; prepare the frame plan at or after them."
        )));
    }
    let machine = run.machine();
    let index_of = |id: &str| look.dials.iter().position(|d| d.id == id);
    for (index, layer) in machine.layers().iter().enumerate() {
        let dials: Vec<usize> = layer.dials.iter().filter_map(|d| index_of(d)).collect();
        let mut names: Vec<&str> = layer.states.keys().map(String::as_str).collect();
        names.sort_unstable();
        let none = names.len();
        let state = |s: Option<&str>| s.and_then(|s| names.iter().position(|n| *n == s)).unwrap_or(none);
        let mut targets = Vec::with_capacity((none + 1) * dials.len());
        for s in 0..=none {
            let values = names.get(s).and_then(|name| layer.states.get(*name)).map(|st| &st.values);
            for &d in &dials {
                let spec = &look.dials[d];
                targets.push(match values.and_then(|v| v.get(&spec.id)) {
                    Some(v) => Target { raw: Src::Fixed(Val::of(spec, v)?), clamped: Src::Fixed(Val::of(spec, &clamp(spec, v))?) },
                    None => Target { raw: Src::Base, clamped: Src::BaseClamped },
                });
            }
        }
        let width = dials.len();
        let (motion, inputs, resumed) = machine.start(index, epoch_inputs, &base_map, carry);
        if layer.blend.is_some() {
            let (a, b, p) = machine.blend_pick(index, &inputs);
            let row = |s: Option<&str>| -> Vec<Src> {
                let s = state(s);
                (0..width).map(|k| targets[s * width + k].raw.clone()).collect()
            };
            let b = match (b, p) {
                (Some(b), Some(p)) => Some((row(Some(b.as_str())), p)),
                _ => None,
            };
            prog.blend_layers.push(BlendLayer { a: row(a.as_deref()), b, dials });
            continue;
        }
        let mut on_arrive = Vec::with_capacity(none + 1);
        for s in 0..=none {
            let from_state = names.get(s).copied();
            let Some(t) = machine.rest_candidate(index, from_state, &inputs, &base_map) else {
                on_arrive.push(None);
                continue;
            };
            let transition = &layer.transitions[t];
            let to = state(Some(transition.to.as_str()));
            let fire = match &transition.motion {
                None if transition.duration == 0.0 => Fire::Instant(to),
                None => Fire::Legacy { to, duration: transition.duration, curve: transition.curve },
                Some(_) => {
                    let mut motions = Vec::with_capacity(width);
                    let mut all_cut = true;
                    for (k, &d) in dials.iter().enumerate() {
                        let from = targets[s * width + k].clamped.clone();
                        let kind = if has_lanes(&from, &prog.bases[d]) {
                            lane_kind(machine.dial_motion_spec(index, t, from_state, &look.dials[d].id))
                        } else {
                            LaneKind::Cut
                        };
                        all_cut &= matches!(kind, LaneKind::Cut);
                        motions.push(Some(LaneMotion { kind, from: LaneFrom::Clamped(from), v0: Lanes::zero(MAX_LANES) }));
                    }
                    if all_cut {
                        Fire::Instant(to)
                    } else {
                        Fire::Lanes { to, motions }
                    }
                }
            };
            on_arrive.push(Some(fire));
        }
        let start = if !resumed {
            Start::Initial(state(layer.initial.as_deref()))
        } else {
            match motion {
                Motion::Rest(s) => Start::Rest(state(s.as_deref())),
                Motion::Moving { to, start, duration, curve, .. } => {
                    // Resuming keeps the carry's own starting values and starts the rest from the base.
                    let own = match carry.get(&layer.id).map(|c| &c.motion) {
                        Some(Motion::Moving { from, .. }) => Some(from),
                        _ => None,
                    };
                    let mut from = Vec::with_capacity(width);
                    for &d in &dials {
                        let spec = &look.dials[d];
                        from.push(match own.and_then(|o| o.get(&spec.id)) {
                            Some(v) => Src::Fixed(Val::of(spec, v)?),
                            None => Src::Base,
                        });
                    }
                    Start::Legacy { from, to: state(Some(to.as_str())), start, duration, curve }
                }
                Motion::Lanes(lt) => Start::Lanes {
                    to: state(Some(lt.to.as_str())),
                    start: lt.start,
                    motions: dials.iter().map(|&d| lt.dial(&look.dials[d].id).map(LaneMotion::carried)).collect(),
                },
            }
        };
        prog.state_layers.push(StateLayer {
            table: LayerTable { dials, targets, on_arrive, start },
            arrivals: vec![f64::NAN; none + 1],
        });
    }
    Ok(prog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_of_whole_numbers_hash_their_decimal_text() {
        for i in [0i64, 7, -7, 42, 1 << 53, -(1 << 53), i64::MIN, i64::MAX] {
            assert_eq!(seed_of_whole(i), seed_to_vec4(&i.to_string()), "{i}");
        }
    }

    #[test]
    fn quantize_writes_hex_as_to_hex_rgba_does() {
        for c in [
            Rgba { r: 0.5, g: -1.0, b: 2.0, a: 0.5 },
            Rgba { r: f64::NAN, g: 0.25, b: 0.75, a: f64::NAN },
            Rgba { r: 0.1, g: 0.2, b: 0.3, a: 1.0 },
        ] {
            let hex = HexColor::to_hex_rgba(c.r, c.g, c.b, c.a);
            let back = HexColor::parse(&hex).unwrap();
            assert_eq!(quantize(c)[..4], [back.r, back.g, back.b, back.a], "{hex}");
        }
    }

    #[test]
    fn number_clamps_match_the_dial_clamp() {
        let specs = [
            DialSpec::new("n", DialType::Number, json!(0.5)).with_range(Some(0.0), Some(1.0), Some(0.1)),
            DialSpec::new("m", DialType::Number, json!(3)).with_range(Some(-2.0), None, None),
        ];
        for spec in &specs {
            let c = NumClamp::new(spec);
            for v in [json!(0.30000000000000004), json!(-0.0), json!(true), json!("x"), json!(1.06), json!(-7.5), Value::Null] {
                let canonical = NumVal::of(&clamp(spec, &v));
                assert_eq!(c.apply(NumVal::of(&v)), canonical, "{} {v}", spec.id);
            }
        }
    }
}

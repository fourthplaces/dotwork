//! `dotwork-player-ffi`: the lean native Dotwork player core (Phase 1).
//!
//! A [`Player`] plays one precompiled, pure-data bundle: a `.dotwork` ([`DotworkBundle`]: skin,
//! config and baked outputs) or a `render-bundle/v2` ([`PublishedBundle`]). It links dotwork-schema
//! (the typed bundle) and dotwork-eval (states, springs, scenes, cues, drivers, seeded rolls and
//! uniform packing, its spring kernel from the pure, zero-I/O dotwork-core), over serde and
//! serde_json, and nothing else: no shader compiler, GPU API, renderer, studio, export or Brushwork
//! code.
//! Shaders arrive compiled inside the bundle ([`Player::shader`]: MSL, GLSL ES 3.0, WGSL); the host
//! draws them.
//!
//! Each frame the host:
//! 1. moves the clock, by the display link's step ([`Player::advance`]) or to a controlled,
//!    frame-exact time ([`Player::set_time`]);
//! 2. evaluates the frame ([`Player::frame`]): the passes in drawing order, any scene transition and
//!    the schedule;
//! 3. uploads each pass's uniforms from [`Player::packed_rows`] (WGSL `Params` as `vec4<f32>` rows),
//!    [`Player::write_packed`] or [`Player::lt_dials`], reads that allocate nothing;
//! 4. asks [`Player::frame_rate`] whether to keep ticking: idle, ambient or interactive.
//!
//! **The native hot path.** Instead of steps 2 and 3, a host that owns a uniform arena opens a
//! [`FramePlan`] once ([`Player::open_frame_plan`]) and each frame calls
//! [`Player::eval_frame_into`], which writes every pass's 48-byte frame record and packed params
//! straight into the arena with no heap allocation. The plan is prepared again on every control,
//! seek and replayed control (that work allocates; frames don't), and its params equal
//! [`Player::frame`]'s bit for bit. A package skin's passes are its recipe's live passes (their
//! order, scale, format, colour space, feedback and what each input samples); a bundle without a
//! recipe draws one pass per node. Params go where each pass's compiled shader's packed layout
//! puts them, read and checked when the bundle loads ([`Player::packed_layout`]).
//!
//! Between frames it drives the bundle's public interface: params (held to their sweet range by
//! default), colour roles, slots, scenes, layer states, cues, drivers and seeded rolls; and it polls
//! [`Player::take_events`] for what happened, such as cues fired by a driver crossing. It tells the
//! player the view's size ([`Player::set_surface`]), which sets the built-in `aspect` driver
//! ([`ASPECT_DRIVER`]) a skin binds to adapt its framing, while millimetres per point keep grain and
//! halftones at their physical size whatever the backing scale.
//!
//! **Controlled time.** The player keeps every control the host makes with the time it was made at.
//! A frame for any time is a replay of those controls from the bundle's loaded state, each at its own
//! time, so it never depends on which frames were shown before or in what order:
//! [`Player::render_frame_at`] makes the frame for a time without changing the player (video, print
//! and SSR capture, `renderFrameAt(t)`), and [`Player::set_time`] seeks to one. Scene transitions,
//! springs interrupted mid-flight, cue history, rolls and pauses come back exactly.
//! [`PlayerOptions::history_secs`] bounds how far back the kept controls reach.
//!
//! **Media.** [`Player::media`] lists the bundle's assets with what each is for (the poster, a slot's
//! fill, a shader binary), its size and when to load it (`initial`, `lazy`, `all`), so a host can
//! fetch what the first frame needs before it draws and the rest as scenes approach.
//!
//! **Capabilities.** A `.dotwork` says what a player must run: `wgsl`, `brushwork-gpu`,
//! `brushwork-js`, `web-frame` (docs/skin-dsl-and-springs.md, section 7, crack 1). For a bundle from
//! before that declaration, its recipe and runtime class say instead
//! ([`DotworkBundle::required_capabilities`]). [`Player::from_dotwork`], [`Player::from_json`] and
//! [`Player::from_bytes`] load for a native host ([`NATIVE_CAPABILITIES`]) and refuse a bundle that
//! needs `brushwork-js` or `web-frame`. A host that runs more, such as the web through WASM, lists
//! what it runs in the `_supporting` entries. [`Player::preflight`] says before loading what's
//! missing and which poster to show instead.
//!
//! Platform duties stay with the host SDKs, which Phase 3 builds on a C ABI over this crate: pausing
//! the display link and draining GPU work when the app leaves the foreground ([`Player::pause`]),
//! reduced motion, low power and battery saver ([`Player::set_calm`]), the poster on frame 0
//! ([`Player::poster`]), shader caches, fetching and decoding assets, and unpacking ZIP `.dotwork`
//! containers.
//!
//! The player is `Send`, holds no threads, timers or I/O, and is deterministic: the same bundle and
//! the same calls give the same frames.



use std::collections::BTreeMap;
use std::fmt;

use crate::eval::plan::CueAction;
use crate::eval::value::{from_f64, number};
use crate::eval::{
    check, clamp, CueClock, CueClockMode, FrameClock, FrameError, HexColor, InputKind, LiveRuntime, ModuleSet,
    RenderDocument, SpecError,
};
use crate::schema::skin::{
    split_port, ColorSpace as RecipeColorSpace, OnResize as RecipeOnResize, Pass as RecipePass, PassKind,
    Skin as Recipe, Stage as RecipeStage,
};
use crate::schema::{PublicInterface, SkinConfig, SlotSpec, SpirvTarget, DOTWORK_FORMAT};
use serde_json::{json, Map, Value};

pub use crate::eval::{
    Curve, DialSpec, DialType, FeedbackFrame, FeedbackSpec, FramePlan, FrameRecord, FrameWrite, InputSource, NodeRoll,
    OnResize, ParamPacking, ParamsTable, PassColorSpace, PassFormat, PassInput, PassLayout, PassSpec, PassWrite,
    RenderPlan, RollMode, SceneTransitionRequest, Schedule, Surface, ASPECT_DRIVER, DEFAULT_OFFSET_ALIGNMENT,
    FEEDBACK_INPUT, FRAME_RECORD_BYTES,
};

/// The key of a package skin's `unknown` that holds its whole `dotwork.skin/v1` recipe (passes,
/// edges, slots, params), where the schema and export workers persist it.
pub const RECIPE_KEY: &str = "recipe";
/// The key of a compiled shader's `unknown` that describes the recipe pass it runs, as the export's
/// shader stage writes it: `{id, output: {id, format, scale, color_space}, feedback}`. The pass's
/// stage, `onResize` and `warmupFrames` are host policy, read from the recipe.
pub const PASS_KEY: &str = "pass";
pub use crate::schema::bundle::{RequiredCapabilities, CAPABILITIES_KEY};
pub use crate::schema::skin::Capability;
pub use crate::schema::{
    BundleAsset, CompiledShaderBundle, DotworkBundle, Preload, PublishedBundle, SlotInputValue,
};

/// The capabilities the native Apple and Android players have: compiled WGSL and the GPU
/// Brushwork engine. A bundle that needs `brushwork-js` or `web-frame`, or a capability this build
/// doesn't know, shows its poster plus a capability error instead (section 7, crack 1).
/// [`Player::from_dotwork`], [`Player::from_json`] and [`Player::from_bytes`] load for exactly these.
/// The native frame plan still draws only `wgsl` and `metal` passes
/// ([`Player::open_frame_plan`]).
pub const NATIVE_CAPABILITIES: &[Capability] = &[Capability::Wgsl, Capability::BrushworkGpu];

// MARK: - Errors

/// What kind of refusal a [`PlayerError`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Not a bundle, or a bundle that isn't closed and playable. This includes a malformed
    /// capability declaration.
    InvalidBundle,
    /// A bundle that needs a capability the host doesn't have ([`Player::preflight`] says which
    /// ones, and gives the poster to show instead). For a native host ([`NATIVE_CAPABILITIES`])
    /// that means a bundle needing `brushwork-js` or `web-frame`: `web-frame` bundles carry
    /// scripts and belong in a sandboxed web view. Also a live pass the native frame plan can't
    /// draw (only `wgsl` and `metal` passes have uniforms it writes).
    UnsupportedRuntime,
    /// A ZIP `.dotwork` container: the host SDK unpacks it and passes the bundle's JSON.
    UnsupportedContainer,
    /// No public param, role or slot, and no scene, state, cue or driver, has that id.
    UnknownId,
    /// The value doesn't fit what it sets.
    InvalidValue,
}

impl ErrorKind {
    /// A stable number for the C ABI.
    pub fn code(self) -> i32 {
        match self {
            Self::InvalidBundle => 1,
            Self::UnsupportedRuntime => 2,
            Self::UnsupportedContainer => 3,
            Self::UnknownId => 4,
            Self::InvalidValue => 5,
        }
    }
}

/// Why the player refused a bundle or a call. Nothing changes when a call is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerError {
    pub kind: ErrorKind,
    /// One or more plain sentences.
    pub message: String,
}

impl PlayerError {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlayerError {}

fn invalid_bundle(message: impl Into<String>) -> PlayerError {
    PlayerError::new(ErrorKind::InvalidBundle, message)
}

fn unknown(message: impl Into<String>) -> PlayerError {
    PlayerError::new(ErrorKind::UnknownId, message)
}

fn invalid_value(message: impl Into<String>) -> PlayerError {
    PlayerError::new(ErrorKind::InvalidValue, message)
}

fn spec_error(e: SpecError) -> PlayerError {
    invalid_bundle(e.message)
}

// MARK: - Capabilities

/// What a host makes of a `.dotwork` before loading it ([`Player::preflight`], section 7, crack 1):
/// what the bundle needs, what of that the host lacks, and the poster to show in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Preflight<'a> {
    /// What the bundle needs, and whether it declares it
    /// ([`DotworkBundle::required_capabilities`]).
    pub required: RequiredCapabilities,
    /// What of that the host lacks, in the same order. Empty when the host can play the bundle.
    pub missing: Vec<Capability>,
    /// The bundle's poster, as its key and asset, when it names one it carries. A host that can't
    /// play the bundle shows this instead, along with what's missing.
    pub poster: Option<(&'a str, &'a BundleAsset)>,
}

impl Preflight<'_> {
    /// Whether the host has every capability the bundle needs.
    pub fn playable(&self) -> bool {
        self.missing.is_empty()
    }
}

/// The refusal of a bundle that needs capabilities the host lacks.
fn unsupported_capabilities(missing: &[Capability]) -> PlayerError {
    let words: Vec<&str> = missing.iter().map(Capability::as_str).collect();
    let mut message = format!("This bundle needs {}, which this host doesn't run: show its poster instead.", words.join(", "));
    if missing.contains(&Capability::WebFrame) {
        message.push_str(" A web-frame bundle runs scripts, so only a sandboxed web view shows it.");
    }
    PlayerError::new(ErrorKind::UnsupportedRuntime, message)
}

// MARK: - Public interface

/// A public param: the id a host sets and the dial it sets.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamControl {
    pub id: String,
    pub label: Option<String>,
    pub node: String,
    pub param: String,
    /// The dial: type, range, step, default, sweet spot, options.
    pub spec: DialSpec,
}

impl ParamControl {
    /// The range the sweet-spot guard holds a host's number to: a number param's `[lo, hi]` sweet
    /// range. Colours and choices have none (roles re-skin to any colour; choices take their options).
    pub fn sweet_range(&self) -> Option<(f64, f64)> {
        if self.spec.ty != DialType::Number {
            return None;
        }
        match self.spec.sweet.as_deref() {
            Some([lo, hi]) => Some((number(lo)?, number(hi)?)).filter(|(lo, hi)| lo <= hi),
            _ => None,
        }
    }

    pub fn to_value(&self) -> Value {
        let s = &self.spec;
        json!({
            "id": self.id,
            "label": self.label.as_deref().or(s.label.as_deref()),
            "node": self.node,
            "param": self.param,
            "kind": s.ty.as_str(),
            "default": s.default,
            "min": s.min.map(from_f64),
            "max": s.max.map(from_f64),
            "step": s.step.map(from_f64),
            "sweet": s.sweet,
            "options": s.options,
        })
    }
}

/// A colour role and the params it sets.
#[derive(Clone, Debug, PartialEq)]
pub struct RoleControl {
    pub role: String,
    /// `(node, param)`, each a colour param.
    pub targets: Vec<(String, String)>,
}

/// A medium slot a host can fill.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotControl {
    pub id: String,
    pub label: Option<String>,
    /// `text`, `image`, `mask`, ...
    pub kind: String,
    pub node: String,
    /// The node input it fills.
    pub port: String,
    /// Text for a text slot, or an asset key for an image or mask slot, shown until the host fills it.
    pub fallback: Option<String>,
}

/// A driver a host may set.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverControl {
    pub id: String,
    pub label: Option<String>,
    /// `scalar`, `vec2`, ...
    pub kind: String,
}

/// A cue or scene: an id and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedControl {
    pub id: String,
    pub label: Option<String>,
}

/// Everything a host can touch, read once from the bundle's public interface.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Interface {
    pub params: Vec<ParamControl>,
    pub roles: Vec<RoleControl>,
    pub slots: Vec<SlotControl>,
    pub cues: Vec<NamedControl>,
    pub drivers: Vec<DriverControl>,
    pub scenes: Vec<NamedControl>,
}

impl Interface {
    fn read(
        public: &PublicInterface,
        skin_slots: &[SlotSpec],
        doc: &RenderDocument,
        modules: &ModuleSet,
    ) -> Result<Self, PlayerError> {
        let dial = |what: &str, node_id: &str, param: &str| -> Result<DialSpec, PlayerError> {
            let node = doc
                .node(node_id)
                .ok_or_else(|| invalid_bundle(format!("{what} points at node \"{node_id}\", which isn't in the bundle.")))?;
            let module = modules.get(&node.module).ok_or_else(|| {
                invalid_bundle(format!("Node \"{node_id}\" uses module \"{}\", which the bundle doesn't include.", node.module))
            })?;
            module.look.dial(param).cloned().ok_or_else(|| {
                invalid_bundle(format!("{what} points at \"{param}\" on node \"{node_id}\", which its module doesn't have."))
            })
        };
        let mut params = Vec::with_capacity(public.params.len());
        for p in &public.params {
            let what = format!("Public param \"{}\"", p.id);
            params.push(ParamControl {
                id: p.id.clone(),
                label: p.label.clone(),
                node: p.target.node.clone(),
                param: p.target.param.clone(),
                spec: dial(&what, &p.target.node, &p.target.param)?,
            });
        }
        let mut roles = Vec::with_capacity(public.roles.len());
        for r in &public.roles {
            let what = format!("Role \"{}\"", r.role);
            for t in &r.targets {
                if dial(&what, &t.node, &t.param)?.ty != DialType::Color {
                    return Err(invalid_bundle(format!("{what} points at \"{}\" on node \"{}\", which isn't a colour.", t.param, t.node)));
                }
            }
            roles.push(RoleControl {
                role: r.role.clone(),
                targets: r.targets.iter().map(|t| (t.node.clone(), t.param.clone())).collect(),
            });
        }
        let mut slots: Vec<SlotControl> = public
            .slots
            .iter()
            .map(|s| SlotControl {
                id: s.id.clone(),
                label: s.label.clone(),
                kind: s.kind.as_str().to_owned(),
                node: s.target.node.clone(),
                port: s.target.port.clone(),
                fallback: None,
            })
            .collect();
        // The skin's slots add their fallbacks, and any slot with a target the interface left out.
        for spec in skin_slots {
            match slots.iter_mut().find(|s| s.id == spec.id) {
                Some(slot) => slot.fallback.clone_from(&spec.fallback),
                None => {
                    if let Some(target) = &spec.target {
                        slots.push(SlotControl {
                            id: spec.id.clone(),
                            label: spec.label.clone(),
                            kind: spec.kind.as_str().to_owned(),
                            node: target.node.clone(),
                            port: target.port.clone(),
                            fallback: spec.fallback.clone(),
                        });
                    }
                }
            }
        }
        Ok(Self {
            params,
            roles,
            slots,
            cues: public.cues.iter().map(|c| NamedControl { id: c.id.clone(), label: c.label.clone() }).collect(),
            drivers: public
                .drivers
                .iter()
                .map(|d| DriverControl { id: d.id.clone(), label: d.label.clone(), kind: d.kind.clone() })
                .collect(),
            scenes: doc.scenes.iter().map(|s| NamedControl { id: s.id.clone(), label: s.label.clone() }).collect(),
        })
    }

    pub fn param(&self, id: &str) -> Option<&ParamControl> {
        self.params.iter().find(|p| p.id == id)
    }

    pub fn role(&self, role: &str) -> Option<&RoleControl> {
        self.roles.iter().find(|r| r.role == role)
    }

    pub fn slot(&self, id: &str) -> Option<&SlotControl> {
        self.slots.iter().find(|s| s.id == id)
    }

    /// The interface as JSON, for SDK code generation and hosts that speak JSON.
    pub fn to_value(&self) -> Value {
        let named = |items: &[NamedControl]| -> Vec<Value> {
            items.iter().map(|c| json!({ "id": c.id, "label": c.label })).collect()
        };
        json!({
            "params": self.params.iter().map(ParamControl::to_value).collect::<Vec<Value>>(),
            "roles": self.roles.iter().map(|r| json!({
                "role": r.role,
                "targets": r.targets.iter().map(|(node, param)| json!({ "node": node, "param": param })).collect::<Vec<Value>>(),
            })).collect::<Vec<Value>>(),
            "slots": self.slots.iter().map(|s| json!({
                "id": s.id, "label": s.label, "kind": s.kind, "node": s.node, "port": s.port, "fallback": s.fallback,
            })).collect::<Vec<Value>>(),
            "cues": named(&self.cues),
            "drivers": self.drivers.iter().map(|d| json!({ "id": d.id, "label": d.label, "kind": d.kind })).collect::<Vec<Value>>(),
            "scenes": named(&self.scenes),
        })
    }
}

// MARK: - Options, events, frame rate

/// How a player treats its host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerOptions {
    /// Hold a host's number params to their sweet range: the production safety contract. `false` is
    /// `allowOutsideSweet` (the dial's own `min`/`max` still hold). Default `true`.
    pub sweet_guard: bool,
    /// The most backing pixels per point the player draws at, whatever the screen offers (mobile
    /// GPU budgets). Default 2.
    pub max_scale: f64,
    /// How many seconds of player time back the host's controls stay replayable: how far into the
    /// past [`Player::set_time`] and [`Player::render_frame_at`] reach. `None`, the default, keeps
    /// every control, so any time since load renders again exactly (controlled capture, scrubbing,
    /// SSR); the kept controls then grow with every call. A live host that only moves forward sets a
    /// few seconds, so a long session (a driver set every frame for hours) keeps flat memory:
    /// controls older than that fold into the player's starting point, and the earliest time it can
    /// show again moves up with them ([`Player::earliest_time`]).
    pub history_secs: Option<f64>,
}

impl Default for PlayerOptions {
    fn default() -> Self {
        Self { sweet_guard: true, max_scale: 2.0, history_secs: None }
    }
}

/// Who fired a cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueSource {
    /// The host called [`Player::fire_cue`].
    Host,
    /// A driver crossed the cue's `at_progress`.
    Crossing,
}

/// Something that happened, for the host's UI (captions, scene pills) to follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerEvent {
    Cue { id: String, source: CueSource },
    /// A scene became active (its transition may still be running).
    Scene { id: String },
}

/// An event and the player time it happened at.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedEvent {
    /// Seconds, to the nanosecond.
    pub secs: f64,
    pub event: PlayerEvent,
}

/// How often the host should draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRate {
    /// Nothing moves: draw nothing until the next call into the player.
    Idle,
    /// Ambient motion (state loops, continuous modules): an ordinary display rate.
    Ambient,
    /// Motion the viewer is steering (scene transitions, drivers following scroll or touch), or an
    /// input not yet drawn: the display's fastest rate.
    Interactive,
}

impl FrameRate {
    /// A suggested rate in Hz (0 for idle).
    pub fn hz(self) -> u32 {
        match self {
            Self::Idle => 0,
            Self::Ambient => 60,
            Self::Interactive => 120,
        }
    }
}

/// The frame for a controlled time, made by [`Player::render_frame_at`].
#[derive(Clone, Debug, PartialEq)]
pub struct FrameAt {
    /// The time it shows, in seconds, to the nanosecond.
    pub secs: f64,
    pub plan: RenderPlan,
    /// What the kept controls did up to `secs`, oldest first, each with its time. An exporter
    /// stepping frame by frame takes the ones after the previous frame's `secs`
    /// ([`FrameAt::events_after`]).
    pub events: Vec<TimedEvent>,
}

impl FrameAt {
    /// Copy a node's packed WGSL `Params` floats into a host buffer ([`RenderPlan::write_packed`]).
    /// Returns how many floats the node has. Allocates nothing.
    pub fn write_packed(&self, node: &str, out: &mut [f32]) -> Option<usize> {
        self.plan.write_packed(node, out)
    }

    /// The events after `secs`: pass the previous frame's own [`FrameAt::secs`].
    pub fn events_after(&self, secs: f64) -> impl Iterator<Item = &TimedEvent> {
        self.events.iter().filter(move |e| e.secs > secs)
    }
}

// MARK: - Clock

/// The largest step [`Player::advance`] takes, so a host resuming after a stall doesn't leap ahead.
pub const MAX_STEP_SECS: f64 = 0.25;

const NANOS_PER_SEC: f64 = 1e9;

fn to_nanos(secs: f64) -> u64 {
    if secs.is_finite() && secs > 0.0 {
        (secs * NANOS_PER_SEC).round() as u64
    } else {
        0
    }
}

fn to_secs(nanos: u64) -> f64 {
    nanos as f64 / NANOS_PER_SEC
}

/// The player's clocks in whole nanoseconds, so time never drifts with the number of steps that
/// built it and stays exact for months of running (2^53 ns is 104 days).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Clock {
    /// Scene transitions, driver filters, input timing.
    transition: u64,
    /// Module states (taps, loops): runs while playing.
    cue: u64,
    /// Ambient motion for continuous modules: runs while playing and not calm.
    ambient: u64,
    last_input: u64,
    playing: bool,
    calm: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self { transition: 0, cue: 0, ambient: 0, last_input: 0, playing: true, calm: false }
    }
}

impl Clock {
    fn step(&mut self, nanos: u64) {
        self.transition = self.transition.saturating_add(nanos);
        if self.playing {
            self.cue = self.cue.saturating_add(nanos);
            if !self.calm {
                self.ambient = self.ambient.saturating_add(nanos);
            }
        }
    }

    /// Step on to a later transition time (an earlier one is now).
    fn step_to(&mut self, transition: u64) {
        self.step(transition.saturating_sub(self.transition));
    }

    fn frame_clock(&self) -> FrameClock {
        FrameClock {
            transition_secs: to_secs(self.transition),
            cue_clock: CueClock {
                mode: if self.playing { CueClockMode::FreeRunning } else { CueClockMode::Paused },
                secs: to_secs(self.cue),
            },
            ambient_secs: to_secs(self.ambient),
            since_last_input_secs: to_secs(self.transition.saturating_sub(self.last_input)),
            calm: self.calm,
        }
    }
}

// MARK: - Controls and replay

/// One call that changes what plays, as the host made it.
#[derive(Clone, Debug)]
enum Control {
    Param { id: String, value: Value },
    ClearParam { id: String },
    Role { role: String, colour: String },
    Slot { id: String, value: SlotInputValue },
    Scene { id: String, request: SceneTransitionRequest },
    States { pins: Vec<(String, String)> },
    Cue { id: String },
    Driver { id: String, value: f64 },
    Roll { seed: Option<String>, mode: RollMode },
    Playing(bool),
    Calm(bool),
    /// The surface as held (scale capped, physical scale per backing pixel).
    Surface(Surface),
}

/// A control and the transition-clock time it was made at.
#[derive(Clone, Debug)]
struct Timed {
    at: u64,
    control: Control,
}

/// What carrying out a control did.
#[derive(Debug, Default)]
struct Outcome {
    /// The value a param took, or the colour a role took.
    applied: Value,
    /// Whether a cue changed something.
    changed: bool,
    rolls: Vec<NodeRoll>,
    events: Vec<PlayerEvent>,
}

/// What a bundle fixes at load and no call changes.
#[derive(Clone, Debug)]
struct Setup {
    modules: ModuleSet,
    interface: Interface,
    options: PlayerOptions,
    /// The bundle's scene transition: its config's override, else Smooth.
    transition: SceneTransitionRequest,
    /// The scene active when the bundle loaded.
    start_scene: Option<String>,
    /// The packed `Params` layouts the bundle's compiled shaders carry, by shader key (a module
    /// id, or a recipe pass's), each read at load and checked against its module's params (a
    /// pass's against its node's module when the plan compiles). A shader from before packed
    /// layouts has none and packs by reflection.
    layouts: BTreeMap<String, ParamsTable>,
    /// The bytes of `FrameUniforms` each compiled shader reads, by shader key, from its emitted
    /// frame layout (48 canonical, 32 legacy), checked against [`FrameRecord`] at load.
    frames: BTreeMap<String, usize>,
    /// The live passes the hot path draws, in drawing order, worked out and compiled once at load:
    /// a package skin's recipe passes ([`RECIPE_KEY`]), else one full-size pass per document node.
    /// A bundle whose passes can't be drawn still plays through [`Player::frame`]; opening the
    /// hot path reports why.
    passes: Result<Vec<PassSpec>, PlayerError>,
}

/// What loading read from a bundle's shaders and recipe for the hot path (see [`Setup`]).
struct Shaders {
    layouts: BTreeMap<String, ParamsTable>,
    frames: BTreeMap<String, usize>,
    passes: Result<Vec<PassSpec>, PlayerError>,
}

/// What a bundle's compiled shaders say about filling them, by shader key: the packed `Params`
/// layouts and the `FrameUniforms` sizes, as the shader compiler emitted them with each shader. A
/// layout that doesn't read, a params layout that doesn't fit its module's params, or a frame
/// layout that isn't [`FrameRecord`]'s refuses the bundle.
#[allow(clippy::type_complexity)]
fn shader_layouts(
    shaders: &BTreeMap<String, CompiledShaderBundle>,
    modules: &ModuleSet,
) -> Result<(BTreeMap<String, ParamsTable>, BTreeMap<String, usize>), PlayerError> {
    let mut tables = BTreeMap::new();
    let mut frames = BTreeMap::new();
    for (id, shader) in shaders {
        let failed = |e: crate::eval::PlanError| invalid_bundle(format!("Shader {id}: {}", e.message));
        if let Some(bytes) = FrameRecord::emitted_bytes(shader).map_err(failed)? {
            frames.insert(id.clone(), bytes);
        }
        let Some(table) = ParamsTable::from_shader_bundle(shader).map_err(failed)? else {
            continue;
        };
        // A module's own shader is checked now; a recipe pass's, against the node it draws.
        if let Some(module) = modules.get(id) {
            table.check(id, &module.look).map_err(|e| invalid_bundle(e.message))?;
        }
        tables.insert(id.clone(), table);
    }
    Ok((tables, frames))
}

/// A recipe that can't be drawn, in one sentence.
fn undrawable(why: impl std::fmt::Display) -> PlayerError {
    invalid_bundle(format!("The skin's recipe can't be drawn: {why}."))
}

/// The texture slot each named input of a compiled shader is bound at, from its emitted binding
/// map: `None` for a shader without one. A texture the shader was compiled with by the binding
/// rule alone (no layout, so `input: null`) names no input and is left to the host.
fn texture_slots(key: &str, shader: &CompiledShaderBundle) -> Result<Option<BTreeMap<String, u32>>, PlayerError> {
    let bad = |why: &str| invalid_bundle(format!("Shader {key}'s binding map {why}."));
    let items = match shader.unknown.get("binding_map") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(items)) => items,
        Some(_) => return Err(bad("isn't a list")),
    };
    let mut out = BTreeMap::new();
    for item in items {
        if item.get("resource").and_then(Value::as_str) != Some("texture") {
            continue;
        }
        let Some(input) = item.get("input").and_then(Value::as_str) else {
            continue;
        };
        let Some(slot) = item.get("slot").and_then(Value::as_u64).and_then(|k| u32::try_from(k).ok()) else {
            return Err(bad(&format!("binds input {input} at no texture slot")));
        };
        if out.insert(input.to_owned(), slot).is_some() {
            return Err(bad(&format!("binds input {input} twice")));
        }
    }
    Ok(Some(out))
}

/// The compiled shader that runs a recipe pass: the one whose pass record names it, else the one
/// keyed by the pass's id. `None` when the bundle carries none (a `metal` pass's look).
fn pass_shader<'b>(
    pass: &RecipePass,
    shaders: &'b BTreeMap<String, CompiledShaderBundle>,
) -> Result<Option<&'b String>, PlayerError> {
    let named: Vec<&String> = shaders
        .iter()
        .filter(|(_, s)| {
            s.pass
                .as_ref()
                .or_else(|| s.unknown.get(PASS_KEY))
                .and_then(|r| r.get("id"))
                .and_then(Value::as_str)
                == Some(pass.id.as_str())
        })
        .map(|(key, _)| key)
        .collect();
    match named.as_slice() {
        [key] => Ok(Some(*key)),
        [] => Ok(shaders.get_key_value(&pass.id).map(|(key, _)| key)),
        _ => Err(undrawable(format!("shaders {named:?} all say they run pass {}", pass.id))),
    }
}

/// The document node whose params a recipe pass draws with: the node named after the pass, else
/// the one node running its shader's module, else the node named after its shader, else the one
/// node running a module named after the pass, else the document's only node.
fn pass_node(pass: &RecipePass, shader: Option<&String>, doc: &RenderDocument) -> Option<String> {
    let by_id = |id: &str| doc.nodes.iter().find(|n| n.id == id);
    let by_module = |module: &str| {
        let mut running = doc.nodes.iter().filter(|n| n.module == module);
        match (running.next(), running.next()) {
            (Some(node), None) => Some(node),
            _ => None,
        }
    };
    let only = match doc.nodes.as_slice() {
        [only] => Some(only),
        _ => None,
    };
    by_id(pass.id.as_str())
        .or_else(|| shader.and_then(|key| by_module(key.as_str())))
        .or_else(|| shader.and_then(|key| by_id(key.as_str())))
        .or_else(|| by_module(pass.id.as_str()))
        .or(only)
        .map(|node| node.id.clone())
}

/// Refuse a compiled shader whose pass record ([`PASS_KEY`]) disagrees with the recipe's pass: the
/// bundle was baked from another recipe, and its shader would sample or size what isn't drawn.
///
/// The record is what the export's shader stage writes: `{id, output: {id, format, scale,
/// color_space}, feedback}`, the shader's own facts. The pass's stage, `onResize` and
/// `warmupFrames` are host policy, read from the recipe alone. Each field the record carries must
/// be the recipe's (numbers compared as numbers); a field it doesn't carry isn't compared.
fn check_pass_record(pass: &RecipePass, key: &str, shader: &CompiledShaderBundle) -> Result<(), PlayerError> {
    let Some(record) = shader.pass.as_ref().or_else(|| shader.unknown.get(PASS_KEY)) else {
        return Ok(());
    };
    if !record.is_object() {
        return Err(invalid_bundle(format!("Shader {key}'s pass record isn't an object: compile the bundle again.")));
    }
    let output = record.get("output");
    let field = |name: &str| output.and_then(|o| o.get(name));
    let said: [(&str, Option<&Value>, Value); 5] = [
        ("output id", field("id"), json!(pass.output_id())),
        ("output format", field("format"), json!(pass.output_format().as_str())),
        ("output scale", field("scale"), json!(pass.output_scale())),
        ("colour space", field("color_space"), json!(pass.effective_color_space().as_str())),
        ("feedback", record.get("feedback"), json!(pass.has_feedback())),
    ];
    for (what, got, want) in said {
        let Some(got) = got else {
            continue;
        };
        let same = match (got.as_f64(), want.as_f64()) {
            (Some(a), Some(b)) => a == b,
            _ => *got == want,
        };
        if !same {
            return Err(invalid_bundle(format!(
                "Shader {key} was compiled for pass {} with {what} {got}, but the recipe says {want}: compile the bundle again.",
                pass.id
            )));
        }
    }
    Ok(())
}

/// A package skin's live passes in drawing order (docs/skin-dsl-and-springs.md, sections 4.2,
/// 4.3 and 7): each `live` pass after every live pass it samples (else in the recipe's order),
/// with its node, compiled shader, output, format, scale, colour space, feedback (`onResize`,
/// `warmupFrames`) and what each input samples, at the texture slot its shader's binding map gives
/// it. `prepare` and `bake` passes are never drawn: a live pass samples their baked outputs.
fn recipe_passes(
    recipe: &Recipe,
    shaders: &BTreeMap<String, CompiledShaderBundle>,
    doc: &RenderDocument,
) -> Result<Vec<PassSpec>, PlayerError> {
    let mut live: Vec<&RecipePass> = Vec::new();
    for (i, pass) in recipe.passes.iter().enumerate() {
        if recipe.passes[..i].iter().any(|p| p.id == pass.id) {
            return Err(undrawable(format!("two passes are called {}", pass.id)));
        }
        match pass.effective_stage() {
            RecipeStage::Live => live.push(pass),
            RecipeStage::Prepare | RecipeStage::Bake => {}
            RecipeStage::Other(word) => {
                return Err(undrawable(format!("pass {} runs at stage {word}, which this player doesn't know", pass.id)))
            }
        }
    }
    let live_index = |id: &str| live.iter().position(|p| p.id == id);
    // What fills each live pass's inputs, in edge order: (input, "pass.port" or a slot id).
    let mut feeds: Vec<Vec<(&str, &str)>> = vec![Vec::new(); live.len()];
    for edge in &recipe.edges {
        let Some((to, port)) = split_port(&edge.to) else {
            return Err(undrawable(format!("an edge goes to {}, which isn't a pass.port", edge.to)));
        };
        if recipe.pass(to).is_none() {
            return Err(undrawable(format!("an edge feeds {to}, which isn't a pass")));
        }
        let from_live = split_port(&edge.from).and_then(|(pass, _)| live_index(pass)).is_some();
        match live_index(to) {
            Some(i) => feeds[i].push((port, edge.from.as_str())),
            None if from_live => {
                return Err(undrawable(format!("{to} is baked before any frame, but samples {}, a live output", edge.from)))
            }
            None => {}
        }
    }
    // The single-pass shorthand: the only pass, fed by no edge, reads every slot.
    if recipe.passes.len() == 1 && live.len() == 1 && feeds[0].is_empty() {
        feeds[0] = recipe.slots.iter().map(|slot| (slot.id.as_str(), slot.id.as_str())).collect();
    }
    // Drawing order: each pass after the live passes it samples.
    let mut needs: Vec<Vec<usize>> = vec![Vec::new(); live.len()];
    for (i, inputs) in feeds.iter().enumerate() {
        for (_, from) in inputs {
            if let Some(j) = split_port(from).and_then(|(pass, _)| live_index(pass)) {
                if j == i {
                    return Err(undrawable(format!(
                        "pass {} samples its own output; feedback reads the last frame as {FEEDBACK_INPUT}",
                        live[i].id
                    )));
                }
                needs[i].push(j);
            }
        }
    }
    let mut order: Vec<usize> = Vec::with_capacity(live.len());
    while order.len() < live.len() {
        match (0..live.len()).find(|i| !order.contains(i) && needs[*i].iter().all(|j| order.contains(j))) {
            Some(i) => order.push(i),
            None => return Err(undrawable("its live passes sample each other in a cycle")),
        }
    }
    if order.is_empty() {
        return Err(undrawable("it has no live pass"));
    }

    let mut specs: Vec<PassSpec> = Vec::with_capacity(order.len());
    for &i in &order {
        let pass = live[i];
        let packing = match &pass.kind {
            PassKind::Wgsl => ParamPacking::Std140,
            PassKind::Metal => ParamPacking::Float4PerDial,
            other => {
                return Err(PlayerError::new(
                    ErrorKind::UnsupportedRuntime,
                    format!("Pass {} is a {other} pass; the native frame plan draws wgsl and metal passes.", pass.id),
                ))
            }
        };
        let shader = pass_shader(pass, shaders)?;
        let node = pass_node(pass, shader, doc).ok_or_else(|| {
            undrawable(format!("pass {} draws no node of the document (no node or module is named after it or its shader)", pass.id))
        })?;
        let format = PassFormat::parse(pass.output_format().as_str())
            .ok_or_else(|| undrawable(format!("pass {} draws {}, a format this player doesn't know", pass.id, pass.output_format())))?;
        let color_space = match pass.effective_color_space() {
            RecipeColorSpace::Srgb => PassColorSpace::Srgb,
            RecipeColorSpace::Linear => PassColorSpace::Linear,
            RecipeColorSpace::Other(word) => {
                return Err(undrawable(format!("pass {} is in colour space {word}, which this player doesn't know", pass.id)))
            }
        };
        let feedback = match (pass.has_feedback(), pass.effective_on_resize()) {
            (false, _) => None,
            (true, RecipeOnResize::Clear) => Some(OnResize::Clear),
            (true, RecipeOnResize::Resample) => Some(OnResize::Resample),
            (true, RecipeOnResize::Other(word)) => {
                return Err(undrawable(format!("pass {} resizes by {word}, which this player doesn't know", pass.id)))
            }
        }
        .map(|on_resize| FeedbackSpec { on_resize, warmup_frames: pass.warmup_frames.unwrap_or(0) });
        let slots = match shader {
            Some(key) => {
                check_pass_record(pass, key, &shaders[key])?;
                texture_slots(key, &shaders[key])?
            }
            None => None,
        };
        let slot_of = |input: &str| slots.as_ref().and_then(|s| s.get(input).copied());
        let mut inputs = Vec::with_capacity(feeds[i].len() + 1);
        for &(port, from) in &feeds[i] {
            let source = match split_port(from) {
                Some((p, out)) if recipe.pass(p).is_some() => match live_index(p) {
                    Some(j) => InputSource::Pass {
                        pass: order.iter().position(|&k| k == j).unwrap_or(usize::MAX),
                        port: out.to_owned(),
                    },
                    None => InputSource::Baked { pass: p.to_owned(), port: out.to_owned() },
                },
                _ if recipe.slot(from).is_some() => InputSource::Slot(from.to_owned()),
                _ => {
                    return Err(undrawable(format!(
                        "pass {}'s input {port} is fed by {from}, neither a pass's output nor a slot",
                        pass.id
                    )))
                }
            };
            inputs.push(PassInput { port: port.to_owned(), texture_slot: slot_of(port), from: source });
        }
        if feedback.is_some() {
            inputs.push(PassInput {
                port: FEEDBACK_INPUT.to_owned(),
                texture_slot: slot_of(FEEDBACK_INPUT),
                from: InputSource::Feedback,
            });
        }
        // The shader binds a texture only for an input the recipe fills.
        if let Some((input, k)) = slots.iter().flatten().find(|(input, _)| !inputs.iter().any(|x| x.port == **input)) {
            return Err(invalid_bundle(format!(
                "Pass {}'s compiled shader samples {input} at texture slot {k}, which the recipe doesn't feed: compile the bundle again.",
                pass.id
            )));
        }
        specs.push(PassSpec {
            id: pass.id.clone(),
            node,
            output: pass.output_id().to_owned(),
            shader: shader.cloned(),
            packing,
            format,
            scale: pass.output_scale(),
            color_space: Some(color_space),
            feedback,
            inputs,
        });
    }
    Ok(specs)
}

/// The passes of a bundle without a recipe (a `render-bundle/v2`, or a `.dotwork` from module
/// manifests): one full-size `rgba8_unorm` std140 pass per document node, in drawing order.
fn node_passes(doc: &RenderDocument) -> Vec<PassSpec> {
    doc.node_order().into_iter().map(|i| PassSpec::live(doc.nodes[i].id.clone(), doc.nodes[i].id.clone())).collect()
}

/// The hot path's passes for a bundle, compiled once at the default alignment, so opening it later
/// can only fail on the device's own arguments.
fn frame_passes(
    recipe: Option<&Recipe>,
    shaders: &BTreeMap<String, CompiledShaderBundle>,
    doc: &RenderDocument,
    modules: &ModuleSet,
    layouts: &BTreeMap<String, ParamsTable>,
) -> Result<Vec<PassSpec>, PlayerError> {
    let passes = match recipe {
        Some(recipe) => recipe_passes(recipe, shaders, doc)?,
        None => node_passes(doc),
    };
    FramePlan::compile(doc, modules, &passes, layouts, 1.0, DEFAULT_OFFSET_ALIGNMENT).map_err(|e| invalid_bundle(e.message))?;
    Ok(passes)
}

/// Everything the host's controls change, with the clock they run on.
#[derive(Clone, Debug, Default)]
struct Stage {
    doc: RenderDocument,
    runtime: LiveRuntime,
    /// What the host set through params and roles, by node: shown over scenes.
    host_values: BTreeMap<String, Map<String, Value>>,
    seed: String,
    surface: Surface,
    clock: Clock,
}

impl Stage {
    fn evaluate(&mut self, modules: &ModuleSet) -> RenderPlan {
        let clock = self.clock.frame_clock();
        self.runtime.evaluate(&self.doc, modules, &clock, &self.surface)
    }

    fn show_host_values(&mut self, node: &str) {
        let values = self.host_values.get(node).cloned().unwrap_or_default();
        self.runtime.set_overlay(node, values);
    }

    /// Carry out one control at the stage's clock. Every check comes first, so a refused control
    /// changes nothing, and no check depends on the time, so a kept control does the same whenever
    /// it is replayed.
    fn apply(&mut self, setup: &Setup, control: &Control) -> Result<Outcome, PlayerError> {
        let clock = self.clock.frame_clock();
        let modules = &setup.modules;
        let mut out = Outcome::default();
        match control {
            Control::Param { id, value } => {
                let control = setup.interface.param(id).ok_or_else(|| unknown(format!("No public param {id}.")))?;
                if let Some(problem) = check(&control.spec, value) {
                    return Err(invalid_value(format!("{id}: {problem}.")));
                }
                let guarded = match (setup.options.sweet_guard, control.sweet_range(), number(value)) {
                    (true, Some((lo, hi)), Some(x)) => from_f64(x.clamp(lo, hi)),
                    _ => value.clone(),
                };
                let applied = clamp(&control.spec, &guarded);
                self.host_values.entry(control.node.clone()).or_default().insert(control.param.clone(), applied.clone());
                self.show_host_values(&control.node);
                out.applied = applied;
            }
            Control::ClearParam { id } => {
                let control = setup.interface.param(id).ok_or_else(|| unknown(format!("No public param {id}.")))?;
                if let Some(values) = self.host_values.get_mut(&control.node) {
                    values.remove(&control.param);
                }
                self.show_host_values(&control.node);
            }
            Control::Role { role, colour } => {
                let targets = &setup.interface.role(role).ok_or_else(|| unknown(format!("No colour role {role}.")))?.targets;
                let hex = canonical_colour(role, colour)?;
                for (node, param) in targets {
                    self.host_values.entry(node.clone()).or_default().insert(param.clone(), Value::String(hex.clone()));
                }
                for (node, _) in targets {
                    self.show_host_values(node);
                }
                out.applied = Value::String(hex);
            }
            Control::Slot { id, value } => {
                let slot = setup.interface.slot(id).ok_or_else(|| unknown(format!("No slot {id}.")))?;
                let wire = serde_json::to_value(value).map_err(|e| invalid_value(format!("{id}: {e}.")))?;
                self.runtime.set_slot(&slot.node, &slot.port, wire);
            }
            Control::Scene { id, request } => {
                self.runtime.go_to_scene(&self.doc, modules, id, request, &clock).map_err(|e| unknown(e.message))?;
                out.events.push(PlayerEvent::Scene { id: id.clone() });
            }
            Control::States { pins } => {
                for (layer, state) in pins {
                    let known = self.doc.nodes.iter().filter_map(|n| modules.get(&n.module)).any(|m| {
                        m.look.states.iter().any(|s| s.id == *state && s.layer.as_deref().unwrap_or("default") == layer.as_str())
                    });
                    if !known {
                        return Err(unknown(format!("No layer {layer} with a state {state}.")));
                    }
                }
                for node in &self.doc.nodes {
                    self.runtime.pin_states(&self.doc, modules, &node.id, pins, &clock);
                }
            }
            Control::Cue { id } => {
                let listed = self.doc.cue(id).is_some();
                out.changed = self.runtime.fire_cue(&self.doc, modules, id, &clock).map_err(|e| {
                    if listed {
                        invalid_bundle(e.message)
                    } else {
                        unknown(e.message)
                    }
                })?;
                out.events.push(PlayerEvent::Cue { id: id.clone(), source: CueSource::Host });
                note_scene_cue(&self.doc, id, &mut out.events);
            }
            Control::Driver { id, value } => {
                if id == ASPECT_DRIVER {
                    return Err(invalid_value("aspect follows the surface: set the view's size with set_surface."));
                }
                let known = self.doc.drivers.iter().any(|b| b.driver == *id)
                    || setup.interface.drivers.iter().any(|d| d.id == *id)
                    || self.doc.nodes.iter().filter_map(|n| modules.get(&n.module)).any(|m| {
                        m.look.input(id).is_some_and(|i| i.kind == InputKind::Number)
                    });
                if !known {
                    return Err(unknown(format!("No driver {id}.")));
                }
                if !value.is_finite() {
                    return Err(invalid_value(format!("{id} takes a number.")));
                }
                let outcome =
                    self.runtime.set_driver(&self.doc, modules, id, *value, &clock).map_err(|e| invalid_value(e.message))?;
                for cue in outcome.crossed {
                    out.events.push(PlayerEvent::Cue { id: cue.clone(), source: CueSource::Crossing });
                    note_scene_cue(&self.doc, &cue, &mut out.events);
                }
            }
            Control::Roll { seed, mode } => {
                let seed = seed.clone().unwrap_or_else(|| self.seed.clone());
                let rolls = self.runtime.roll(&self.doc, modules, &seed, *mode, &clock);
                for r in &rolls {
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == r.node) {
                        for rolled in &r.result.rolled {
                            node.params.insert(rolled.id.clone(), rolled.value.clone());
                        }
                    }
                }
                self.seed = seed;
                out.rolls = rolls;
            }
            // The lifecycle and the view aren't the viewer's input: they leave `since_last_input`.
            Control::Playing(playing) => {
                self.clock.playing = *playing;
                return Ok(out);
            }
            Control::Calm(calm) => {
                self.clock.calm = *calm;
                // A calm frame would land it anyway; landing it now means a replay, which draws no
                // frames between controls, shows the same as a host that drew one before calm ended.
                if *calm {
                    self.runtime.land_transition();
                }
                return Ok(out);
            }
            Control::Surface(surface) => {
                self.surface = *surface;
                self.runtime.follow_surface(&self.doc, modules, surface, &clock);
                return Ok(out);
            }
        }
        self.clock.last_input = self.clock.transition;
        Ok(out)
    }
}

/// A scene event for a cue that goes to a scene.
fn note_scene_cue(doc: &RenderDocument, cue: &str, events: &mut Vec<PlayerEvent>) {
    if let Some(CueAction::GoToScene { scene }) = doc.cue(cue).map(|c| &c.action) {
        events.push(PlayerEvent::Scene { id: scene.clone() });
    }
}

/// A stage that has taken in the first `taken` kept controls, each at its own time, and evaluated
/// no frames: exactly where a replay to any time at or after its last control starts.
#[derive(Clone, Debug)]
struct Replay {
    stage: Stage,
    taken: usize,
    /// What those controls did, each with the index of the control that did it.
    events: Vec<(usize, TimedEvent)>,
}

impl Replay {
    fn start(stage: Stage) -> Self {
        Self { stage, taken: 0, events: Vec::new() }
    }

    /// Whether it took in no control later than `t`, so a replay to `t` can go on from it.
    fn reaches_only(&self, timeline: &[Timed], t: u64) -> bool {
        self.taken == 0 || timeline.get(self.taken - 1).is_some_and(|c| c.at <= t)
    }

    /// Take in the next kept controls made at or before `until`, in order, each at its own time.
    fn take_in(&mut self, setup: &Setup, timeline: &[Timed], until: u64) {
        while let Some(next) = timeline.get(self.taken).filter(|c| c.at <= until) {
            self.stage.clock.step_to(next.at);
            // A kept control passed its checks when the host made it, and they don't depend on time.
            if let Ok(outcome) = self.stage.apply(setup, &next.control) {
                let (index, secs) = (self.taken, to_secs(next.at));
                self.events.extend(outcome.events.into_iter().map(|event| (index, TimedEvent { secs, event })));
            }
            self.taken += 1;
        }
    }
}

// MARK: - Media

/// What an asset is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetUse {
    /// The picture shown before the first frame.
    Poster,
    /// It fills this slot when the bundle loads: the config's fill, else the slot's fallback (a
    /// `render-bundle/v2`'s `slot_assets`).
    Slot(String),
    /// This module's compiled SPIR-V shader (Vulkan on Android), kept as a binary asset.
    Shader(String),
}

impl AssetUse {
    pub fn to_value(&self) -> Value {
        match self {
            Self::Poster => json!({ "use": "poster" }),
            Self::Slot(slot) => json!({ "use": "slot", "slot": slot }),
            Self::Shader(module) => json!({ "use": "shader", "module": module }),
        }
    }
}

/// An asset a host fetches, decodes or uploads: where its bytes are, what it is for and when it is
/// wanted. Read straight from the bundle; nothing is fetched or decoded here.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaAsset<'a> {
    /// Its key in the bundle's assets.
    pub key: &'a str,
    pub mime_type: &'a str,
    /// Its content hash. A `render-bundle/v2` asset has none (its key is how slots name it).
    pub hash: Option<&'a str>,
    /// The bytes, inline, as base64.
    pub data_base64: Option<&'a str>,
    /// Where the bytes are instead: a ZIP entry or a content-hashed sibling file, relative to the
    /// bundle.
    pub chunk: Option<&'a str>,
    /// Its size in bytes, for progress: as the bundle states it, else the inline data's decoded
    /// length. `None` for a chunk of unstated size.
    pub bytes: Option<u64>,
    /// When to load it: the bundle's own `preload` when it says; else `lazy` for an asset only a
    /// later scene needs (prefetch it a scene ahead), and `initial` for everything else: the poster,
    /// shader binaries, what fills a slot at load, and anything not tied to a later scene.
    pub preload: Preload,
    /// The scene that first needs it.
    pub scene: Option<&'a str>,
    pub uses: Vec<AssetUse>,
}

impl MediaAsset<'_> {
    /// The asset as JSON for hosts that speak it, without its inline bytes (`inline` says whether
    /// the bundle carries them).
    pub fn to_value(&self) -> Value {
        json!({
            "key": self.key,
            "mimeType": self.mime_type,
            "hash": self.hash,
            "chunk": self.chunk,
            "inline": self.data_base64.is_some(),
            "bytes": self.bytes,
            "preload": self.preload.as_str(),
            "scene": self.scene,
            "uses": self.uses.iter().map(AssetUse::to_value).collect::<Vec<Value>>(),
        })
    }
}

/// How many bytes base64 text decodes to (padding and line breaks allowed).
fn base64_len(text: &str) -> u64 {
    let symbols = text.bytes().filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_')).count();
    symbols as u64 * 3 / 4
}

// MARK: - Player

#[derive(Clone, Debug)]
enum Source {
    Dotwork(Box<DotworkBundle>),
    Published(Box<PublishedBundle>),
}

/// One bundle, playing.
#[derive(Clone, Debug)]
pub struct Player {
    source: Source,
    setup: Setup,
    /// The stage at load (its config applied), or at the earliest time kept.
    origin: Stage,
    /// The controls the host made since `origin`, in time order (ties in the order made).
    timeline: Vec<Timed>,
    /// The last seek's replay, kept so a later seek goes on from it.
    replay: Replay,
    /// What frames are made from: `origin` with the first `applied` kept controls taken in, at the
    /// player's time. Every kept control after those is later than that time.
    live: Stage,
    applied: usize,
    plan: Option<RenderPlan>,
    /// An input arrived since the last frame.
    dirty: bool,
    events: Vec<PlayerEvent>,
    /// The native hot path, once opened: prepared again whenever `live` changes.
    hot: Option<FramePlan>,
    /// Why the last prepare of `hot` failed, if it did.
    hot_error: Option<String>,
    /// The next `frame_index` the hot path writes.
    frame_index: u32,
}

impl Player {
    // MARK: Loading

    /// Checks, before loading, whether a host with the capabilities in `supported` can play a
    /// `.dotwork` (section 7, crack 1). It reads only the bundle.
    ///
    /// A native Apple or Android host passes [`NATIVE_CAPABILITIES`]. A web host passes what it
    /// runs, or routes on [`Preflight::required`] itself. When [`Preflight::missing`] is not empty,
    /// the host shows [`Preflight::poster`] and names what's missing. Otherwise it loads the bundle
    /// with [`Player::from_dotwork_supporting`] and the same capabilities.
    ///
    /// A malformed capability declaration, or a recipe that doesn't read, is
    /// [`ErrorKind::InvalidBundle`].
    pub fn preflight<'a>(bundle: &'a DotworkBundle, supported: &[Capability]) -> Result<Preflight<'a>, PlayerError> {
        let required = bundle.required_capabilities().map_err(|e| invalid_bundle(e.to_string()))?;
        let missing = required.missing(supported);
        let poster = bundle
            .baked
            .poster
            .as_deref()
            .and_then(|key| bundle.baked.assets.get_key_value(key))
            .map(|(key, asset)| (key.as_str(), asset));
        Ok(Preflight { required, missing, poster })
    }

    /// A bundle as bytes: a JSON `.dotwork` or `render-bundle/v2`. ZIP containers are refused
    /// ([`ErrorKind::UnsupportedContainer`]): the host unpacks them. Loads for a native host
    /// ([`NATIVE_CAPABILITIES`]); see [`Player::from_bytes_supporting`].
    pub fn from_bytes(bytes: &[u8], options: PlayerOptions) -> Result<Self, PlayerError> {
        Self::from_bytes_supporting(bytes, options, NATIVE_CAPABILITIES)
    }

    /// [`Player::from_bytes`] for a host with the capabilities in `supported`
    /// ([`Player::from_dotwork_supporting`]).
    pub fn from_bytes_supporting(bytes: &[u8], options: PlayerOptions, supported: &[Capability]) -> Result<Self, PlayerError> {
        if bytes.starts_with(b"PK\x03\x04") {
            return Err(PlayerError::new(
                ErrorKind::UnsupportedContainer,
                "This .dotwork is a ZIP container. The host SDK unpacks it and passes the bundle's JSON.",
            ));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| invalid_bundle("The bundle isn't UTF-8 JSON."))?;
        Self::from_json_supporting(text, options, supported)
    }

    /// A bundle's JSON: a `.dotwork` (`format: dotwork.bundle`) or a `render-bundle/v2`. Loads for a
    /// native host ([`NATIVE_CAPABILITIES`]); see [`Player::from_json_supporting`].
    pub fn from_json(text: &str, options: PlayerOptions) -> Result<Self, PlayerError> {
        Self::from_json_supporting(text, options, NATIVE_CAPABILITIES)
    }

    /// [`Player::from_json`] for a host with the capabilities in `supported`
    /// ([`Player::from_dotwork_supporting`]). A `render-bundle/v2` declares no capabilities and
    /// loads as before.
    pub fn from_json_supporting(text: &str, options: PlayerOptions, supported: &[Capability]) -> Result<Self, PlayerError> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| invalid_bundle(format!("The bundle isn't JSON: {e}.")))?;
        let is_dotwork =
            value.get("format").and_then(Value::as_str) == Some(DOTWORK_FORMAT) || value.get("skin").is_some();
        if is_dotwork {
            let bundle: DotworkBundle = serde_json::from_value(value)
                .map_err(|e| invalid_bundle(format!("The .dotwork bundle can't be read: {e}.")))?;
            return Self::from_dotwork_supporting(bundle, options, supported);
        }
        #[cfg(feature = "legacy-codecs")]
        if value.get("document").is_some() {
            let bundle: PublishedBundle = serde_json::from_value(value)
                .map_err(|e| invalid_bundle(format!("The render bundle can't be read: {e}.")))?;
            return Self::from_published(bundle, options);
        }
        Err(invalid_bundle("This is neither a .dotwork bundle nor a render-bundle/v2."))
    }

    /// A typed `.dotwork`, loaded for a native host ([`NATIVE_CAPABILITIES`]): a bundle that needs
    /// `brushwork-js` or `web-frame` is refused ([`ErrorKind::UnsupportedRuntime`]; its poster and
    /// what's missing are in [`Player::preflight`]). Otherwise it is checked to be closed and
    /// playable, then started with its saved config (tuned params, colour roles, locks, seed,
    /// transition, slots, scene and layer states).
    pub fn from_dotwork(bundle: DotworkBundle, options: PlayerOptions) -> Result<Self, PlayerError> {
        Self::from_dotwork_supporting(bundle, options, NATIVE_CAPABILITIES)
    }

    /// [`Player::from_dotwork`] for a host with the capabilities in `supported`. Use this on the
    /// web, through WASM: the host lists `brushwork-js` when it mounts the JS Brushwork engine, and
    /// `web-frame` when it mounts a sandboxed frame. The player itself never runs a script; it
    /// evaluates the document while the host draws. A bundle that needs anything else is refused
    /// with [`ErrorKind::UnsupportedRuntime`] before anything else is checked.
    pub fn from_dotwork_supporting(
        bundle: DotworkBundle,
        options: PlayerOptions,
        supported: &[Capability],
    ) -> Result<Self, PlayerError> {
        let missing = Self::preflight(&bundle, supported)?.missing;
        if !missing.is_empty() {
            return Err(unsupported_capabilities(&missing));
        }
        let problems = bundle.problems();
        if !problems.is_empty() {
            return Err(invalid_bundle(problems.join(" ")));
        }
        let doc = RenderDocument::from_schema(&bundle.skin.document).map_err(spec_error)?;
        let modules = ModuleSet::from_skin(&bundle.skin).map_err(spec_error)?;
        let interface = Interface::read(&bundle.skin.document.interface, &bundle.skin.slots, &doc, &modules)?;
        let (layouts, frames) = shader_layouts(&bundle.baked.shaders, &modules)?;
        let recipe = match bundle.skin.recipe.as_ref().or_else(|| bundle.skin.unknown.get(RECIPE_KEY)) {
            None => None,
            Some(value) => Some(
                Recipe::from_value(value.clone()).map_err(|e| invalid_bundle(format!("The skin's recipe doesn't read: {e}")))?,
            ),
        };
        let passes = frame_passes(recipe.as_ref(), &bundle.baked.shaders, &doc, &modules, &layouts);
        let config = bundle.config.clone();
        let shaders = Shaders { layouts, frames, passes };
        let mut player = Self::start(Source::Dotwork(Box::new(bundle)), doc, modules, interface, shaders, options);
        player.apply_config(&config)?;
        player.loaded();
        Ok(player)
    }

    /// A typed `render-bundle/v2`. It has no config: the document plays as written.
    pub fn from_published(bundle: PublishedBundle, options: PlayerOptions) -> Result<Self, PlayerError> {
        let doc = RenderDocument::from_schema(&bundle.document).map_err(spec_error)?;
        let modules = ModuleSet::from_bundle(&bundle).map_err(spec_error)?;
        if let Some(node) = doc.nodes.iter().find(|n| modules.get(&n.module).is_none()) {
            return Err(invalid_bundle(format!(
                "Node \"{}\" uses module \"{}\", which the bundle doesn't include.",
                node.id, node.module
            )));
        }
        let interface = Interface::read(&bundle.document.interface, &[], &doc, &modules)?;
        let (layouts, frames) = shader_layouts(&bundle.shaders, &modules)?;
        let passes = frame_passes(None, &bundle.shaders, &doc, &modules, &layouts);
        let shaders = Shaders { layouts, frames, passes };
        let mut player = Self::start(Source::Published(Box::new(bundle)), doc, modules, interface, shaders, options);
        player.fill_slot_fallbacks();
        player.loaded();
        Ok(player)
    }

    fn start(
        source: Source,
        doc: RenderDocument,
        modules: ModuleSet,
        interface: Interface,
        shaders: Shaders,
        options: PlayerOptions,
    ) -> Self {
        let stage = Stage { doc, seed: "dotwork".to_owned(), ..Stage::default() };
        Self {
            source,
            setup: Setup {
                modules,
                interface,
                options,
                transition: SceneTransitionRequest::default(),
                start_scene: None,
                layouts: shaders.layouts,
                frames: shaders.frames,
                passes: shaders.passes,
            },
            origin: Stage::default(),
            timeline: Vec::new(),
            replay: Replay::start(Stage::default()),
            live: stage,
            applied: 0,
            plan: None,
            dirty: true,
            events: Vec::new(),
            hot: None,
            hot_error: None,
            frame_index: 0,
        }
    }

    /// Loading is done: what plays now is where every replay starts.
    fn loaded(&mut self) {
        self.setup.start_scene = self.live.runtime.active_scene().map(str::to_owned);
        self.origin = self.live.clone();
        self.replay = Replay::start(self.live.clone());
    }

    fn apply_config(&mut self, config: &SkinConfig) -> Result<(), PlayerError> {
        let doc = &mut self.live.doc;
        // Saved taste is the node's own values: scenes may override it, as in the designer.
        for (node_id, values) in &config.params {
            if let Some(node) = doc.nodes.iter_mut().find(|n| n.id == *node_id) {
                for (param, value) in values {
                    node.params.insert(param.clone(), value.clone());
                }
            }
        }
        for (role, colour) in &config.roles {
            let hex = canonical_colour(role, colour)?;
            let targets = self.setup.interface.role(role).map(|r| r.targets.as_slice()).unwrap_or_default();
            for (node_id, param) in targets {
                if let Some(node) = doc.nodes.iter_mut().find(|n| n.id == *node_id) {
                    node.params.insert(param.clone(), Value::String(hex.clone()));
                }
            }
        }
        doc.locked.extend(config.locks.iter().map(|t| (t.node.clone(), t.param.clone())));
        if let Some(seed) = &config.seed {
            self.live.seed.clone_from(seed);
        }
        if let Some(t) = &config.transition {
            if let Some(duration) = t.duration.filter(|d| d.is_finite() && *d >= 0.0) {
                self.setup.transition.duration_secs = duration;
            }
            if let Some(curve) = t.curve.as_deref() {
                self.setup.transition.curve = Curve::parse_transition(curve).unwrap_or_default();
            }
        }
        self.fill_slot_fallbacks();
        for (slot, value) in &config.slots {
            self.live.apply(&self.setup, &Control::Slot { id: slot.clone(), value: value.clone() })?;
        }
        let clock = self.live.clock.frame_clock();
        if let Some(scene) = &config.scene {
            let cut = SceneTransitionRequest { mode: "cut".to_owned(), ..SceneTransitionRequest::default() };
            self.live
                .runtime
                .go_to_scene(&self.live.doc, &self.setup.modules, scene, &cut, &clock)
                .map_err(|e| invalid_bundle(e.message))?;
        }
        for (node, layers) in &config.states {
            let pins: Vec<(String, String)> = layers.iter().map(|(l, s)| (l.clone(), s.clone())).collect();
            self.live.runtime.pin_states(&self.live.doc, &self.setup.modules, node, &pins, &clock);
        }
        Ok(())
    }

    /// Text slots show their fallback text, image and mask slots their fallback asset, until filled.
    fn fill_slot_fallbacks(&mut self) {
        for slot in &self.setup.interface.slots {
            let Some(fallback) = &slot.fallback else {
                continue;
            };
            let value = if slot.kind == "text" {
                SlotInputValue::Text { text: fallback.clone() }
            } else {
                match self.asset(fallback) {
                    Some(asset) => SlotInputValue::Asset { hash: asset.hash.clone() },
                    None => continue,
                }
            };
            if let Ok(value) = serde_json::to_value(&value) {
                self.live.runtime.set_slot(&slot.node, &slot.port, value);
            }
        }
    }

    // MARK: The bundle

    /// Which renderer the host mounts: `sandboxed-gpu` or `brushwork`, or `web-frame` when the host
    /// loaded the bundle with that capability. A `render-bundle/v2` is `sandboxed-gpu`.
    pub fn runtime_class(&self) -> &str {
        match &self.source {
            Source::Dotwork(b) => b.runtime_class.as_str(),
            Source::Published(_) => "sandboxed-gpu",
        }
    }

    /// The `.dotwork`'s skin hash.
    pub fn skin_hash(&self) -> Option<&str> {
        match &self.source {
            Source::Dotwork(b) => Some(&b.skin_hash),
            Source::Published(_) => None,
        }
    }

    pub fn dotwork(&self) -> Option<&DotworkBundle> {
        match &self.source {
            Source::Dotwork(b) => Some(b.as_ref()),
            Source::Published(_) => None,
        }
    }

    pub fn published(&self) -> Option<&PublishedBundle> {
        match &self.source {
            Source::Dotwork(_) => None,
            Source::Published(b) => Some(b.as_ref()),
        }
    }

    pub fn interface(&self) -> &Interface {
        &self.setup.interface
    }

    /// A module's compiled shaders, as the bundle carries them.
    pub fn shader(&self, module: &str) -> Option<&CompiledShaderBundle> {
        match &self.source {
            Source::Dotwork(b) => b.baked.shaders.get(module),
            Source::Published(b) => b.shaders.get(module),
        }
    }

    /// A `.dotwork` asset by key.
    pub fn asset(&self, key: &str) -> Option<&BundleAsset> {
        self.dotwork().and_then(|b| b.baked.assets.get(key))
    }

    /// The poster to show before the first frame: its key and asset.
    pub fn poster(&self) -> Option<(&str, &BundleAsset)> {
        let b = self.dotwork()?;
        let key = b.baked.poster.as_deref()?;
        Some((key, b.baked.assets.get(key)?))
    }

    /// Every asset in the bundle, by key, with where its bytes are, its size, what it is for and
    /// when to load it ([`MediaAsset::preload`]): a host preloading `initial` fetches what the first
    /// frame and the poster need before drawing, then the `lazy` ones a scene ahead of
    /// [`MediaAsset::scene`]; `all` asks for everything up front. A slot's fill is matched by asset
    /// key, or by content hash for a config's `{kind: asset, hash}`. Reads only the bundle.
    pub fn media(&self) -> Vec<MediaAsset<'_>> {
        let mut items: Vec<(MediaAsset<'_>, Option<&Preload>)> = Vec::new();
        // (asset key or content hash, what it is for)
        let mut uses: Vec<(&str, AssetUse)> = Vec::new();
        let shaders = match &self.source {
            Source::Dotwork(b) => {
                for (key, a) in &b.baked.assets {
                    let asset = MediaAsset {
                        key: key.as_str(),
                        mime_type: a.mime_type.as_str(),
                        hash: Some(a.hash.as_str()),
                        data_base64: a.data_base64.as_deref(),
                        chunk: a.chunk.as_deref(),
                        bytes: a.bytes.or_else(|| a.data_base64.as_deref().map(base64_len)),
                        preload: Preload::Initial,
                        scene: a.scene.as_deref(),
                        uses: Vec::new(),
                    };
                    items.push((asset, a.preload.as_ref()));
                }
                if let Some(poster) = &b.baked.poster {
                    uses.push((poster.as_str(), AssetUse::Poster));
                }
                for slot in self.setup.interface.slots.iter().filter(|s| s.kind != "text") {
                    let fill = match b.config.slots.get(&slot.id) {
                        Some(SlotInputValue::Asset { hash }) => Some(hash.as_str()),
                        Some(_) => None,
                        None => slot.fallback.as_deref(),
                    };
                    if let Some(fill) = fill {
                        uses.push((fill, AssetUse::Slot(slot.id.clone())));
                    }
                }
                &b.baked.shaders
            }
            Source::Published(b) => {
                for (key, a) in &b.assets {
                    let asset = MediaAsset {
                        key: key.as_str(),
                        mime_type: a.mime_type.as_str(),
                        hash: None,
                        data_base64: Some(a.data_base64.as_str()),
                        chunk: None,
                        bytes: Some(base64_len(&a.data_base64)),
                        preload: Preload::Initial,
                        scene: None,
                        uses: Vec::new(),
                    };
                    items.push((asset, None));
                }
                if let Some(poster) = &b.poster {
                    uses.push((poster.as_str(), AssetUse::Poster));
                }
                for (slot, key) in b.slot_assets.iter().flatten() {
                    uses.push((key.as_str(), AssetUse::Slot(slot.clone())));
                }
                &b.shaders
            }
        };
        for (module, shader) in shaders {
            if let Some(SpirvTarget::Asset(binary)) = &shader.targets.spirv {
                uses.push((binary.asset.as_str(), AssetUse::Shader(module.clone())));
            }
        }
        for (reference, what) in uses {
            let found = items
                .iter()
                .position(|(a, _)| a.key == reference)
                .or_else(|| items.iter().position(|(a, _)| a.hash == Some(reference)));
            if let Some(i) = found {
                if !items[i].0.uses.contains(&what) {
                    items[i].0.uses.push(what);
                }
            }
        }
        let start = self.setup.start_scene.as_deref();
        items
            .into_iter()
            .map(|(mut asset, stated)| {
                asset.preload = match stated {
                    Some(preload) => preload.clone(),
                    None if asset.uses.is_empty() && asset.scene.is_some_and(|s| Some(s) != start) => Preload::Lazy,
                    None => Preload::Initial,
                };
                asset
            })
            .collect()
    }

    // MARK: Clock, lifecycle, surface

    /// Move the clock on by a display step, at most [`MAX_STEP_SECS`]. A step that isn't a finite,
    /// positive number of seconds is ignored. Module states move only while playing; ambient motion
    /// only while playing and not calm; scene transitions and driver filters always (so a paused
    /// player still lands what the host asked for). Controls kept for later times (after a seek back)
    /// play again as the clock passes them, with their events.
    pub fn advance(&mut self, dt_secs: f64) {
        let dt = if dt_secs.is_finite() { dt_secs.clamp(0.0, MAX_STEP_SECS) } else { 0.0 };
        let target = self.live.clock.transition.saturating_add(to_nanos(dt));
        let replaying = self.timeline.get(self.applied).is_some_and(|c| c.at <= target);
        if replaying {
            self.land_hot_scene();
        }
        while let Some(next) = self.timeline.get(self.applied).filter(|c| c.at <= target) {
            self.live.clock.step_to(next.at);
            if let Ok(outcome) = self.live.apply(&self.setup, &next.control) {
                self.events.extend(outcome.events);
            }
            self.applied += 1;
            self.dirty = true;
        }
        self.live.clock.step_to(target);
        if replaying {
            self.prepare_hot();
        }
        self.fold_history();
    }

    /// Seek to a controlled time: the player becomes exactly the replay of every kept control made
    /// at or before `secs`, each at its own time, from the bundle's loaded state. So the frame at a
    /// time is the same whichever times were shown before and in what order, even across a spring
    /// that has since landed or cues that have since fired. The transition clock reads `secs`;
    /// module states count the time spent playing by then, ambient motion the time spent playing and
    /// not calm. Moving forward reports the events of the controls it passes ([`Player::take_events`]);
    /// controls kept for later times play again as the clock reaches them. A time that isn't a
    /// finite, non-negative number of seconds, or is before [`Player::earliest_time`], is the
    /// earliest time.
    pub fn set_time(&mut self, secs: f64) {
        let t = to_nanos(secs).max(self.origin.clock.transition);
        let (from, passed_from) = (self.live.clock.transition, self.applied);
        if !self.replay.reaches_only(&self.timeline, t) {
            self.replay = Replay::start(self.origin.clone());
        }
        self.replay.take_in(&self.setup, &self.timeline, t);
        self.live = self.replay.stage.clone();
        self.live.clock.step_to(t);
        self.applied = self.replay.taken;
        if t > from {
            let passed = self.replay.events.iter().filter(|(index, _)| *index >= passed_from);
            self.events.extend(passed.map(|(_, e)| e.event.clone()));
        }
        self.dirty = true;
        // A seek is a cut: feedback passes start from clear, and the plan follows the new stage.
        if let Some(plan) = self.hot.as_mut() {
            plan.restart_feedback();
        }
        self.prepare_hot();
        self.fold_history();
    }

    /// The frame at a controlled time (`renderFrameAt(t)`), made without changing the player: the
    /// replay of every kept control made at or before `secs` from the bundle's loaded state, then
    /// the plan at `secs`, as [`Player::set_time`] then [`Player::frame`] would make it. The same
    /// time gives the same frame, events and packed uniforms whatever was rendered or seeked before,
    /// in any order, so a video or print exporter may step frames forward, backward or in parallel
    /// over clones. It costs a replay of the kept controls up to `secs` (from the last seek's replay
    /// when that is no later), plus one plan. Refuses a time that isn't a finite, non-negative number
    /// of seconds, or that is before [`Player::earliest_time`].
    pub fn render_frame_at(&self, secs: f64) -> Result<FrameAt, PlayerError> {
        if !(secs.is_finite() && secs >= 0.0) {
            return Err(invalid_value(format!("A frame's time is a number of seconds from 0; {secs} isn't one.")));
        }
        let t = to_nanos(secs);
        let earliest = self.origin.clock.transition;
        if t < earliest {
            return Err(invalid_value(format!(
                "{secs} s is before {} s, the earliest time this player keeps (PlayerOptions::history_secs).",
                to_secs(earliest)
            )));
        }
        let mut replay =
            if self.replay.reaches_only(&self.timeline, t) { self.replay.clone() } else { Replay::start(self.origin.clone()) };
        replay.take_in(&self.setup, &self.timeline, t);
        replay.stage.clock.step_to(t);
        let plan = replay.stage.evaluate(&self.setup.modules);
        Ok(FrameAt { secs: to_secs(t), plan, events: replay.events.into_iter().map(|(_, e)| e).collect() })
    }

    /// The earliest time [`Player::set_time`] and [`Player::render_frame_at`] reach: 0, until
    /// [`PlayerOptions::history_secs`] folds old controls into the starting point.
    pub fn earliest_time(&self) -> f64 {
        to_secs(self.origin.clock.transition)
    }

    /// How many controls the player keeps for replay.
    pub fn kept_controls(&self) -> usize {
        self.timeline.len()
    }

    /// With [`PlayerOptions::history_secs`] set, fold the controls made before that long ago into
    /// the starting point (the replay of them all, so later frames are unchanged).
    fn fold_history(&mut self) {
        let Some(keep) = self.setup.options.history_secs.filter(|s| s.is_finite() && *s >= 0.0) else {
            return;
        };
        let horizon = self.live.clock.transition.saturating_sub(to_nanos(keep));
        let n = self.timeline[..self.applied].partition_point(|c| c.at < horizon);
        if n == 0 {
            return;
        }
        let mut origin = Replay::start(std::mem::take(&mut self.origin));
        origin.take_in(&self.setup, &self.timeline[..n], u64::MAX);
        self.origin = origin.stage;
        self.timeline.drain(..n);
        self.applied -= n;
        if self.replay.taken >= n {
            self.replay.taken -= n;
            self.replay.events.retain(|(index, _)| *index >= n);
            for (index, _) in &mut self.replay.events {
                *index -= n;
            }
        } else {
            self.replay = Replay::start(self.origin.clone());
        }
    }

    /// The player's time in seconds (the transition clock).
    pub fn time(&self) -> f64 {
        to_secs(self.live.clock.transition)
    }

    /// Resume module states and ambient motion.
    pub fn play(&mut self) {
        self.set_playing(true);
    }

    /// Hold module states and ambient motion where they are (the app left the foreground, or the
    /// view scrolled away). Scene transitions the host starts still land.
    pub fn pause(&mut self) {
        self.set_playing(false);
    }

    fn set_playing(&mut self, playing: bool) {
        if self.live.clock.playing != playing {
            // Lifecycle controls can't be refused.
            let _ = self.control(Control::Playing(playing));
        }
        self.dirty = true;
    }

    pub fn is_playing(&self) -> bool {
        self.live.clock.playing
    }

    /// Reduced motion, low power or battery saver: transitions land at once and ambient motion
    /// stops; states and drivers still apply.
    pub fn set_calm(&mut self, calm: bool) {
        if self.live.clock.calm != calm {
            let _ = self.control(Control::Calm(calm));
        }
        self.dirty = true;
    }

    pub fn is_calm(&self) -> bool {
        self.live.clock.calm
    }

    /// The view's size in points, the screen's pixels per point (held to
    /// [`PlayerOptions::max_scale`]) and, when the host knows it, millimetres per point. A new width
    /// / height ratio sets the built-in [`ASPECT_DRIVER`] (the ratio itself, landscape ratios above
    /// 1 included) for skins that bind it; a view with no height keeps the last ratio. Millimetres
    /// per point stay physical: the frame's `mm_per_px` is per backing pixel at the held scale, so
    /// grain and halftones keep their real size, and no knob moves, whatever the backing scale.
    pub fn set_surface(&mut self, width_pts: f64, height_pts: f64, scale: f64, mm_per_point: Option<f64>) {
        let positive = |x: f64| if x.is_finite() && x > 0.0 { x } else { 0.0 };
        let cap = if self.setup.options.max_scale.is_finite() && self.setup.options.max_scale > 0.0 {
            self.setup.options.max_scale
        } else {
            f64::INFINITY
        };
        let scale = if scale.is_finite() && scale > 0.0 { scale.min(cap) } else { 1.0 };
        let surface = Surface {
            width: positive(width_pts),
            height: positive(height_pts),
            backing_scale: scale,
            mm_per_px: mm_per_point.filter(|mm| mm.is_finite() && *mm > 0.0).map(|mm| mm / scale),
        };
        if surface != self.live.surface {
            // A surface can't be refused.
            let _ = self.control(Control::Surface(surface));
        }
        self.dirty = true;
    }

    pub fn surface(&self) -> Surface {
        self.live.surface
    }

    /// The drawable's size in pixels at the held backing scale.
    pub fn drawable_size(&self) -> (u32, u32) {
        let s = self.live.surface;
        ((s.width * s.backing_scale).round() as u32, (s.height * s.backing_scale).round() as u32)
    }

    // MARK: Frames

    /// Evaluate the frame at the current clock: passes in drawing order (each with its values, packed
    /// uniforms and layer states), any scene transition, the dice ledger and the schedule. This builds
    /// the whole plan, so it allocates; the uniform reads after it don't.
    pub fn frame(&mut self) -> &RenderPlan {
        let plan = self.live.evaluate(&self.setup.modules);
        self.dirty = false;
        self.plan.insert(plan)
    }

    /// The last frame [`Player::frame`] evaluated.
    pub fn last_frame(&self) -> Option<&RenderPlan> {
        self.plan.as_ref()
    }

    /// How often to draw from here: interactive after an input the last frame hasn't shown, else
    /// from the last frame's schedule.
    pub fn frame_rate(&self) -> FrameRate {
        if self.dirty {
            return FrameRate::Interactive;
        }
        match self.plan.as_ref().map(|p| &p.schedule) {
            None => FrameRate::Interactive,
            Some(Schedule::Idle) => FrameRate::Idle,
            Some(Schedule::Animate(reason)) if reason == "state_transition" || reason == "continuous" => {
                FrameRate::Ambient
            }
            Some(Schedule::Animate(_)) => FrameRate::Interactive,
        }
    }

    /// A node's WGSL `Params` from the last frame as `vec4<f32>` rows. Allocates nothing. Read the
    /// packed uniforms right after [`Player::frame`]: a seek, or a call that evaluates on its own
    /// (going to a scene), may leave them from another moment until the next frame.
    pub fn packed_rows(&self, node: &str) -> Option<&[[f32; 4]]> {
        self.live.runtime.packed_rows(node)
    }

    /// [`Player::packed_rows`] as flat floats. Allocates nothing.
    pub fn packed_floats(&self, node: &str) -> Option<&[f32]> {
        self.live.runtime.packed_floats(node)
    }

    /// A node's FlatDials from the last frame: one `float4` per dial. Allocates nothing.
    pub fn lt_dials(&self, node: &str) -> Option<&[[f32; 4]]> {
        self.live.runtime.lt_dials(node)
    }

    /// Copy a node's packed floats into a host buffer; returns the node's full float count.
    /// Allocates nothing.
    pub fn write_packed(&self, node: &str, out: &mut [f32]) -> Option<usize> {
        self.live.runtime.write_packed(node, out)
    }

    // MARK: The native hot path

    /// Open the native hot path (docs/skin-dsl-and-springs.md, sections 3.1, 3.2, 4.3 and 7): a
    /// [`FramePlan`] for the bundle's live passes in drawing order. A package skin's are its
    /// recipe's ([`RECIPE_KEY`]): each `live` pass after the passes it samples, at its own scale,
    /// format, colour space and feedback (`onResize`, `warmupFrames`), drawing its node's params
    /// into its compiled shader's packed layout, with what each input samples
    /// ([`PassSpec::inputs`]: an earlier pass's output, a baked `prepare` or `bake` output, a slot
    /// or its own last frame) at the texture slot the shader's binding map gives it. `prepare` and
    /// `bake` passes are never drawn. A bundle without a recipe draws one full-size std140 pass
    /// per node.
    ///
    /// Each pass's 48-byte [`FrameRecord`] and params block start on `offset_alignment`, the
    /// device's uniform offset alignment (a power of two, at least 16; [`DEFAULT_OFFSET_ALIGNMENT`]
    /// is WebGPU's). `y_sign` is +1 for GLES and WebGL2, -1 for Metal, WebGPU and Vulkan. Returns
    /// the bytes the host's uniform arena needs; [`FramePlan::layouts`] says where each pass's
    /// bytes go.
    ///
    /// From here every control, seek and replayed control prepares the plan again, so each
    /// [`Player::eval_frame_into`] allocates nothing. Opening again replaces the plan (and its
    /// feedback history).
    ///
    /// Refuses ([`ErrorKind::InvalidValue`]) a sign or alignment a device can't have, or one whose
    /// arena would overrun the address space; ([`ErrorKind::InvalidBundle`],
    /// [`ErrorKind::UnsupportedRuntime`]) passes the bundle can't draw, found at load.
    pub fn open_frame_plan(&mut self, y_sign: f32, offset_alignment: usize) -> Result<usize, PlayerError> {
        FramePlan::check_device(y_sign, offset_alignment).map_err(|e| invalid_value(e.message))?;
        let passes = self.setup.passes.as_ref().map_err(Clone::clone)?;
        // The passes compiled at load, so all compile can refuse now is the arena at this
        // alignment.
        let mut plan =
            FramePlan::compile(&self.live.doc, &self.setup.modules, passes, &self.setup.layouts, y_sign, offset_alignment)
                .map_err(|e| invalid_value(e.message))?;
        let clock = self.live.clock.frame_clock();
        plan.prepare(&mut self.live.runtime, &self.live.doc, &self.setup.modules, &clock, &self.live.surface)
            .map_err(|e| invalid_bundle(e.message))?;
        let len = plan.arena_len();
        self.hot = Some(plan);
        self.hot_error = None;
        Ok(len)
    }

    /// The open hot path: each pass's place in the arena ([`FramePlan::layouts`]) and the bytes it
    /// needs ([`FramePlan::arena_len`]).
    pub fn frame_plan(&self) -> Option<&FramePlan> {
        self.hot.as_ref()
    }

    /// The packed `Params` layout a compiled shader carries, by its key in the bundle's shaders (a
    /// module id or a recipe pass's), as read and checked at load (`None` for a shader from before
    /// packed layouts, which packs by reflection).
    pub fn packed_layout(&self, shader: &str) -> Option<&ParamsTable> {
        self.setup.layouts.get(shader)
    }

    /// The bytes of each pass's [`FrameRecord`] a compiled shader reads, from its emitted frame
    /// layout as checked at load: 48 (`canonical`) or 32 (`legacy`, the first seven fields). The
    /// arena always holds the full 48-byte record; a host binds this many. `None` for a shader
    /// without a frame layout.
    pub fn frame_layout_bytes(&self, shader: &str) -> Option<usize> {
        self.setup.frames.get(shader).copied()
    }

    /// The live passes [`Player::open_frame_plan`] draws, in drawing order, or why the bundle's
    /// passes can't be drawn natively.
    pub fn frame_passes(&self) -> Result<&[PassSpec], &PlayerError> {
        self.setup.passes.as_deref()
    }

    /// Write the frame at the player's clock into the host's uniform arena (a mapped `MTLBuffer`,
    /// a `ByteBuffer`, a `Float32Array`'s buffer), with no heap allocation: every pass's frame
    /// record (its `frame_index` counting the hot path's frames) and packed params, each pass
    /// saying whether its params changed and what its feedback texture needs. The arena must hold
    /// [`FramePlan::arena_len`] bytes; a refused frame writes nothing.
    pub fn eval_frame_into<'a>(&'a mut self, arena: &mut [u8]) -> Result<FrameWrite<'a>, PlayerError> {
        let clock = self.live.clock.frame_clock();
        let Some(plan) = self.hot.as_mut() else {
            return Err(invalid_value("The hot path isn't open: call open_frame_plan first."));
        };
        if let Some(reason) = &self.hot_error {
            return Err(invalid_bundle(format!("The frame plan can't follow this player's state: {reason}")));
        }
        match plan.eval_frame(&self.setup.modules, &clock, &self.live.surface, self.frame_index, arena) {
            Ok(write) => {
                self.frame_index = self.frame_index.wrapping_add(1);
                self.dirty = false;
                Ok(write)
            }
            Err(e @ FrameError::TooSmall { .. }) => Err(invalid_value(e.to_string())),
            Err(e) => Err(invalid_bundle(e.to_string())),
        }
    }

    /// Prepare the open hot path for the live stage as it is now. A failure leaves it unprepared,
    /// with the reason for [`Player::eval_frame_into`].
    fn prepare_hot(&mut self) {
        let Some(plan) = self.hot.as_mut() else {
            return;
        };
        let clock = self.live.clock.frame_clock();
        self.hot_error = plan
            .prepare(&mut self.live.runtime, &self.live.doc, &self.setup.modules, &clock, &self.live.surface)
            .err()
            .map(|e| e.message);
    }

    /// Before a control changes the live runtime: land a scene transition the hot path's frames
    /// saw end, as canonical frames would have.
    fn land_hot_scene(&mut self) {
        if let Some(plan) = &self.hot {
            plan.land_ended(&mut self.live.runtime);
        }
    }

    // MARK: The public interface

    /// Carry out a control now and keep it, with its time, for replay.
    fn control(&mut self, control: Control) -> Result<Outcome, PlayerError> {
        self.land_hot_scene();
        let mut outcome = self.live.apply(&self.setup, &control)?;
        // Every kept control before `applied` is at or before now, and every one after it later.
        self.timeline.insert(self.applied, Timed { at: self.live.clock.transition, control });
        self.applied += 1;
        self.events.append(&mut outcome.events);
        self.dirty = true;
        self.prepare_hot();
        Ok(outcome)
    }

    /// Set a public param. The value must fit the param's type; a number is held to its sweet range
    /// (unless the guard is off) and then to the dial's range and step. What the host sets shows over
    /// scenes. Returns the value applied.
    pub fn set_param(&mut self, id: &str, value: Value) -> Result<Value, PlayerError> {
        Ok(self.control(Control::Param { id: id.to_owned(), value })?.applied)
    }

    /// Let a public param go back to the bundle's own value.
    pub fn clear_param(&mut self, id: &str) -> Result<(), PlayerError> {
        self.control(Control::ClearParam { id: id.to_owned() })?;
        Ok(())
    }

    /// Set a colour role (`#rrggbb` or `#rrggbbaa`) on every param it targets. Returns the colour as
    /// applied (lowercase).
    pub fn set_role(&mut self, role: &str, colour: &str) -> Result<String, PlayerError> {
        let applied = self.control(Control::Role { role: role.to_owned(), colour: colour.to_owned() })?.applied;
        Ok(applied.as_str().unwrap_or_default().to_owned())
    }

    /// Fill a slot (text, an asset by hash, JSON data) or clear it.
    pub fn set_slot(&mut self, id: &str, value: &SlotInputValue) -> Result<(), PlayerError> {
        self.control(Control::Slot { id: id.to_owned(), value: value.clone() })?;
        Ok(())
    }

    /// Go to a scene with the bundle's transition (its config's override, else Smooth), or the one
    /// given. Interrupting a transition keeps its motion; calm lands at once.
    pub fn go_to_scene(&mut self, id: &str, transition: Option<&SceneTransitionRequest>) -> Result<(), PlayerError> {
        let request = transition.unwrap_or(&self.setup.transition).clone();
        self.control(Control::Scene { id: id.to_owned(), request })?;
        Ok(())
    }

    pub fn active_scene(&self) -> Option<&str> {
        self.live.runtime.active_scene()
    }

    /// Set layer states, `(layer, state)`, on every node whose module has them (`default` names a
    /// module's default layer). Each arrives now and runs on from there. Every pair must name a state
    /// some node has.
    pub fn set_states(&mut self, pins: &[(&str, &str)]) -> Result<(), PlayerError> {
        let pins = pins.iter().map(|(l, s)| ((*l).to_owned(), (*s).to_owned())).collect();
        self.control(Control::States { pins })?;
        Ok(())
    }

    /// Fire a cue: a document cue, or a trigger input of that name on every node that has one.
    /// Returns whether something changed.
    pub fn fire_cue(&mut self, id: &str) -> Result<bool, PlayerError> {
        Ok(self.control(Control::Cue { id: id.to_owned() })?.changed)
    }

    /// Set a driver (`scroll`, `progress`, ...). Bindings follow through their lag filters; a
    /// module's own input of that name takes it otherwise; cues whose `at_progress` it crosses fire
    /// (see [`Player::take_events`]). Cheap enough to call every frame. The built-in
    /// [`ASPECT_DRIVER`] follows [`Player::set_surface`] and is refused here.
    pub fn set_driver(&mut self, id: &str, value: f64) -> Result<(), PlayerError> {
        self.control(Control::Driver { id: id.to_owned(), value })?;
        Ok(())
    }

    /// The value a driver was last set to (by the host, or by the surface for [`ASPECT_DRIVER`]).
    pub fn driver_value(&self, id: &str) -> Option<f64> {
        self.live.runtime.driver_value(id)
    }

    /// Roll every visible, unlocked param no state is setting, from `seed` (the bundle's seed when
    /// `None`), and apply the values. The rolls and the dice ledger read back what was rolled; what
    /// the host set through params and roles still shows over them.
    pub fn roll(&mut self, seed: Option<&str>, mode: RollMode) -> Vec<NodeRoll> {
        self.control(Control::Roll { seed: seed.map(str::to_owned), mode }).map(|o| o.rolls).unwrap_or_default()
    }

    pub fn seed(&self) -> &str {
        &self.live.seed
    }

    /// What happened since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }

    /// What the last frame showed and how to make it again (`getSnapshot()`): time, scene, seed, skin
    /// hash, every pass with its values and layer states, and the dice ledger.
    pub fn snapshot(&self) -> Value {
        let plan = self.plan.as_ref().map(RenderPlan::to_value);
        json!({
            "time": from_f64(self.time()),
            "runtimeClass": self.runtime_class(),
            "skinHash": self.skin_hash(),
            "scene": self.active_scene(),
            "transitioning": self.live.runtime.is_transitioning(),
            "seed": self.live.seed,
            "passes": plan.as_ref().map_or(Value::Null, |p| p["passes"].clone()),
            "diceLedger": plan.as_ref().map_or(Value::Null, |p| p["dice_ledger"].clone()),
        })
    }
}

/// `#rrggbb` / `#rrggbbaa`, lowercased; anything else is refused.
fn canonical_colour(role: &str, colour: &str) -> Result<String, PlayerError> {
    HexColor::canonical(colour)
        .filter(|_| colour.trim_start().starts_with('#'))
        .ok_or_else(|| invalid_value(format!("{role} takes a colour, \"#rrggbb\" or \"#rrggbbaa\"; {colour:?} isn't one.")))
}

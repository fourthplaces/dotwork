//! `dotwork-eval`: Dotwork's pure evaluator, shared by the Dotwork macOS app (through
//! dotwork-ffi), the Dotwork Web Designer (through dotwork-wasm) and the `dotwork` CLI.
//! See docs/unified-engine-and-designers-plan.md, section 4.3 (Crate 2).
//!
//! - [`dials`]: clamp, check, resolved, overrides, seeded rolls (`sweet_only`, `explore15`,
//!   `full_range`), roll/reset plans, and the FNV-1a seed hash.
//! - [`curves`]: the engine's curves bit for bit, and natural springs that carry velocity into an
//!   interruption.
//! - [`state_machine`]: Dotwork's states, transitions, blends and layers as a pure function.
//! - [`state_run`]: the O(1) epoch + carry runtime around it.
//! - [`pack`]: FlatDials (`float4` per dial) and WGSL `Params` uniform packing.
//! - [`plan`]: a render document's RenderPlan per frame (scenes, transitions with velocity carry and
//!   shortest-arc cameras, cues, drivers and the built-in `aspect` driver, dice ledger, schedule).
//! - [`motion`]: section 5's physical springs, shortest-arc lanes and the Enter/Change/Exit
//!   motion tree.
//! - [`frame`]: the native hot path: a precompiled plan that writes each pass's frame record and
//!   packed params into a caller-owned uniform arena with no allocation per frame.
//! - [`timeline`]: a project sequence at a time.
//! - [`typed`]: dotwork-schema's typed documents, studio documents, manifests, bundles, skins and
//!   sequences read into the runtime structs.
//!
//! DotworkEval (Swift) and libs/bridge/dotwork-bridge.js are the reference: every case, curve and
//! clamp in libs/bridge/states.vectors.json is checked by tests/states_vectors.rs. The one raw wire
//! format is `serde_json::Value`; looks and documents are read once into typed runtime structs
//! ([`spec::Look`], [`plan::RenderDocument`]), from a `Value` or from dotwork-schema's types.


pub mod color;
pub mod curves;
pub mod dials;
pub mod frame;
pub mod motion;
pub mod num;
pub mod pack;
pub mod plan;
pub mod rng;
pub mod spec;
pub mod state_machine;
pub mod state_run;
#[cfg(feature = "legacy-codecs")]
pub mod timeline;
pub mod typed;
pub mod value;

pub use color::{HexColor, MixSpace, Rgba};
pub use curves::{Curve, NaturalSpring, Progress, SpringPreset};
pub use frame::{
    pass_pixels, warmup_times, ClockState, FeedbackFrame, FeedbackSpec, FrameError, FramePlan, FrameRecord, FrameWrite,
    InputSource, OnResize, ParamPacking, ParamSlot, ParamsTable, PassColorSpace, PassFormat, PassInput, PassLayout,
    PassSpec, PassWrite, DEFAULT_MM_PER_PX, DEFAULT_OFFSET_ALIGNMENT, FEEDBACK_INPUT, FRAME_RECORD_BYTES, PARAMS_PACKING,
    WARMUP_DT,
};
pub use motion::{
    rest_span, shortest_delta, Damping, FluidField, MotionNode, MotionSpec, MotionTree, Phase, PhysicalSpring, SpringLane,
    TransitionSlots,
};
pub use dials::{
    check, clamp, overrides, reset_plan, resolved, roll, roll_one, roll_plan, seed_to_vec4, RollMode, RollPlan,
    RollResult, RolledDial,
};
pub use pack::{
    pack_lt_dials, pack_lt_dials_into, pack_wgsl_params, pack_wgsl_params_into, pack_wgsl_params_rows_into,
    wgsl_params_layout, PackedDials, PackedField, WgslLayout,
};
pub use plan::{
    evaluate_render_plan, look_fingerprint, CueClock, CueClockMode, DriverOutcome, EvaluatedPass, FrameClock,
    LiveRuntime, Module, ModuleSet, NodeRoll, PlanError, RenderDocument, RenderPlan, SceneTransitionRequest, Schedule,
    Surface, ASPECT_DRIVER,
};
pub use rng::Rng;
pub use spec::{DialSpec, DialType, InputKind, InputSpec, Look, SpecError};
pub use state_machine::{
    evaluate, Carries, Carry, DialMotion, Evaluation, InputEvent, LaneTransition, Lanes, LayerStatus, Machine, Motion,
};
pub use state_run::{DialDriver, Refresh, StateRun};
#[cfg(feature = "legacy-codecs")]
pub use timeline::{evaluate_project_timeline, SequenceFrame, SequenceItem};

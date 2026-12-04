//! Pure, zero-I/O Dotwork domain core (`dotwork.skin/v1`).
//!
//! Designed to compile cleanly to WASM, Apple (macOS/iOS), Android, and native CLI
//! with zero filesystem, network, UI, or GPU-driver dependencies.

pub mod dials;
pub mod layout;
pub mod skin;
pub mod spring;

pub use dials::{
    clamp_number, hex_to_rgba, resolve_value_stack, roll_dials, seed_floats, DialValue,
};
pub use layout::{
    FrameUniforms, PackedField, PackedFieldKind, ParamsLayout, FRAME_UNIFORMS_BYTES,
};
pub use skin::{
    Blend, BlendStop, Capability, ColorMixSpace, ColorSpace, Edge, Expose, ExposeAs,
    FeedbackResize, Layer, MotionSpec, MotionWire, Param, ParamCost, ParamType, Pass, PassKind, PassOutput,
    PassStage, RuntimeClass, RuntimePassKind, Scene, Signal, SignalKind, Skin, Slot, SlotKind,
    State, TemporalMode, Transition, TransitionSlots, ValidationIssue,
};
pub use spring::{PhysicalSpring, SpringSample, SpringState};

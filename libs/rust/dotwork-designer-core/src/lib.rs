//! Pure, zero-I/O portable designer interaction core shared across Web (WASM),
//! Apple (SwiftUI/Metal XCFramework), and embedded/minimal Studio surfaces.
//!
//! Architectural boundaries:
//! - Strictly pure deterministic transitions (`(state, event, ctx) -> next_state`).
//! - Zero filesystem, network, process, DOM, or GPU dependencies.
//! - Surface hosts own layout, rendering, and picking (`StageInteractionHost`);
//!   this crate owns canonical identity, selection/scope policy, gesture transitions,
//!   5-tuple async hit-test fencing, and authoritative single-layer Escape arbitration.

pub mod cancellation;
pub mod gesture;
pub mod identity;
pub mod selection;

pub use cancellation::{decide_escape, EscapeContext, EscapeDecision, SelectionUnwindAction};
pub use gesture::{
    transition_tool, Box2D, CanvasToolEvent, CanvasToolState, Point2D,
};
pub use identity::{
    canonical_match_index, canonical_node_eq, remap_node_ref, remap_scoped_id, validate_hit_fence,
    ComponentRef, HitFence, NodeRef, SlotState,
};
pub use selection::{
    transition_selection, EditingScope, EditingScopeKind, MarqueeOriginSnapshot,
    MarqueeResolvedHit, SelectionContext, SelectionEvent, SelectionMode, SelectionState,
    SelectionTransitionResult, WorkshopViewMode,
};

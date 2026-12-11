//! Registered target-specific [`crate::surface_runner::SurfaceRunnerBackend`] adapters.
//!
//! Each target lives in its own leaf module so `surface_runner.rs`, `session_routes.rs`, and
//! Studio stay 100% blind to platform toolchains.

pub mod compose;
pub mod ios_simulator;
pub mod swiftui;

use crate::surface_runner::SurfaceRunnerBackend;

pub fn resolve_runner_backend(target_id: &str) -> Option<&'static dyn SurfaceRunnerBackend> {
    match target_id {
        "swiftui" => Some(&swiftui::SWIFTUI_RUNNER_BACKEND),
        "compose" => Some(&compose::COMPOSE_RUNNER_BACKEND),
        _ => None,
    }
}

//! Registered target-specific [`crate::surface_runner::SurfaceRunnerBackend`] adapters and
//! target-blind native snapshot dispatcher.
//!
//! Each target lives in its own leaf module so `surface_runner.rs`, `session_routes.rs`, and
//! Studio stay 100% blind to platform toolchains (`swiftc`, `simctl`, `kotlinc`, etc.).

pub mod compose;
pub mod ios_simulator;
pub mod swiftui;

use std::sync::Arc;

use serde_json::{json, Value};

use crate::cdp_pool::ChromeCdpPool;
use crate::native_preview::{NativePreviewError, NativePreviewRequest, NativePreviewResult};
use crate::surface_runner::SurfaceRunnerBackend;

pub fn resolve_runner_backend(target_id: &str) -> Option<&'static dyn SurfaceRunnerBackend> {
    match target_id {
        "swiftui" => Some(&swiftui::SWIFTUI_RUNNER_BACKEND),
        "compose" => Some(&compose::COMPOSE_RUNNER_BACKEND),
        _ => None,
    }
}

/// Target-agnostic native snapshot preview request passed by HTTP routes.
pub struct NativeSnapshotRequest {
    pub target_id: String,
    pub payload: Value,
    pub requested_component: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub color_scheme: String,
    pub mode: Option<String>,
    pub asset_files: Vec<(String, Vec<u8>)>,
}

/// Target-agnostic native snapshot preview outcome returned to HTTP routes.
pub struct NativeSnapshotOutput {
    pub target_id: String,
    pub render_mode: String,
    pub toolchain_available: bool,
    pub components: Vec<String>,
    pub preview: NativePreviewResult,
}

/// Error classifying whether a target is unsupported (`400`), unavailable (`501`), or failed (`422`).
pub enum NativeSnapshotError {
    UnsupportedTarget(String),
    Preview(NativePreviewError),
}

fn resolve_target_components(
    payload: &Value,
    requested_component: Option<&str>,
    target_label: &str,
) -> Result<(Vec<String>, String), NativePreviewError> {
    let components: Vec<String> = payload
        .get("previewableComponents")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let requested = requested_component
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref req_comp) = requested {
        if !components.is_empty() && !components.iter().any(|c| c == req_comp) {
            return Err(NativePreviewError {
                error: format!(
                    "Component \"{req_comp}\" not found in compiled {target_label} module. Available: {}",
                    components.join(", ")
                ),
                diagnostics: Vec::new(),
                unavailable: false,
            });
        }
    }
    let default_component = payload
        .get("defaultComponent")
        .and_then(Value::as_str)
        .map(str::to_string);
    let chosen = requested
        .or(default_component)
        .or_else(|| components.last().cloned())
        .ok_or_else(|| NativePreviewError {
            error: format!("No previewable public {target_label} component found in this .pc file."),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
    Ok((components, chosen))
}

/// Dispatches a native snapshot preview to the appropriate leaf target runner without leaking
/// any platform toolchain details into HTTP routing or Tokio async worker threads.
pub async fn render_native_snapshot(
    req: NativeSnapshotRequest,
    cdp_pool: Arc<ChromeCdpPool>,
) -> Result<NativeSnapshotOutput, NativeSnapshotError> {
    match req.target_id.as_str() {
        "compose" => {
            let kotlin = req
                .payload
                .get("kotlin")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .ok_or_else(|| {
                    NativeSnapshotError::Preview(NativePreviewError {
                        error: "Compiled Compose payload missing kotlin source.".to_string(),
                        diagnostics: Vec::new(),
                        unavailable: false,
                    })
                })?;
            let (components, component) =
                resolve_target_components(&req.payload, req.requested_component.as_deref(), "Compose")
                    .map_err(NativeSnapshotError::Preview)?;
            let toolchain = tokio::task::spawn_blocking(compose::probe_compose_toolchain)
                .await
                .unwrap_or_default();
            let compose_req = compose::ComposePreviewRequest {
                kotlin,
                component,
                available_components: components.clone(),
                width: req.width,
                height: req.height,
                scale: req.scale,
                color_scheme: req.color_scheme,
            };
            let preview = compose::render_compose_preview(&compose_req, &cdp_pool)
                .await
                .map_err(NativeSnapshotError::Preview)?;
            Ok(NativeSnapshotOutput {
                target_id: "compose".to_string(),
                render_mode: "material3-preview".to_string(),
                toolchain_available: toolchain.has_kotlin_compiler() || toolchain.gradle.is_some(),
                components,
                preview,
            })
        }
        "swiftui" => {
            let instrumented_swift = req
                .payload
                .get("instrumentedSwift")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .ok_or_else(|| {
                    NativeSnapshotError::Preview(NativePreviewError {
                        error: "Compiled SwiftUI payload missing instrumentedSwift source."
                            .to_string(),
                        diagnostics: Vec::new(),
                        unavailable: false,
                    })
                })?;
            let (components, component) =
                resolve_target_components(&req.payload, req.requested_component.as_deref(), "SwiftUI")
                    .map_err(NativeSnapshotError::Preview)?;
            let mut companion_sources: Vec<(String, String)> = req
                .payload
                .get("companionSources")
                .and_then(Value::as_object)
                .map(|obj| {
                    obj.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            companion_sources.sort_by(|a, b| a.0.cmp(&b.0));

            let mode = req
                .mode
                .as_deref()
                .map(str::trim)
                .unwrap_or("auto")
                .to_ascii_lowercase();
            let mut asset_files = req.asset_files;
            let mut seen_assets: std::collections::BTreeSet<String> =
                asset_files.iter().map(|(k, _)| k.clone()).collect();
            if let Some(mounted) = req.payload.get("mountedArtifacts").and_then(Value::as_object) {
                use base64::Engine as _;
                for art in mounted.values() {
                    let Some(payload) = art.get("payload").and_then(Value::as_object) else {
                        continue;
                    };
                    if let Some(lottie_obj) = payload.get("lottieBaked").and_then(Value::as_object) {
                        if let (Some(filename), Some(json_str)) = (
                            lottie_obj.get("filename").and_then(Value::as_str),
                            lottie_obj.get("jsonString").and_then(Value::as_str),
                        ) {
                            if !filename.contains('/')
                                && !filename.contains("..")
                                && filename.ends_with(".json")
                                && seen_assets.insert(filename.to_string())
                            {
                                asset_files.push((filename.to_string(), json_str.as_bytes().to_vec()));
                            }
                        }
                    }
                    if let Some(bundle_obj) = payload.get("appleBundle").and_then(Value::as_object) {
                        if let (Some(filename), Some(b64)) = (
                            bundle_obj.get("filename").and_then(Value::as_str),
                            bundle_obj.get("bundleBase64").and_then(Value::as_str),
                        ) {
                            if !filename.contains('/')
                                && !filename.contains("..")
                                && filename.ends_with(".dotwork")
                                && seen_assets.insert(filename.to_string())
                            {
                                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                                    asset_files.push((filename.to_string(), bytes));
                                }
                            }
                        }
                    }
                }
            }
            let native_req = NativePreviewRequest {
                instrumented_swift,
                component,
                available_components: components.clone(),
                width: req.width,
                height: req.height,
                scale: req.scale,
                color_scheme: req.color_scheme,
                companion_sources,
                asset_files,
            };

            // Run ALL simulator probing & native compilation strictly on a blocking worker thread.
            let blocking_res = tokio::task::spawn_blocking(move || {
                match mode.as_str() {
                    "ios-simulator" | "ios" | "simulator" => {
                        ios_simulator::render_ios_simulator_preview(&native_req)
                            .map(|preview| ("ios-simulator".to_string(), true, preview))
                    }
                    "macos" | "appkit" => {
                        crate::native_preview::render_swiftui_native_preview(native_req)
                            .map(|preview| ("macos-appkit".to_string(), true, preview))
                    }
                    _ => {
                        if ios_simulator::requires_ios_simulator(
                            &native_req.instrumented_swift,
                            &native_req.companion_sources,
                        ) {
                            if let Some(dev) = ios_simulator::discover_ios_simulator_device() {
                                return ios_simulator::render_ios_simulator_preview_on_device(
                                    &native_req,
                                    &dev,
                                )
                                .map(|preview| ("ios-simulator".to_string(), true, preview));
                            }
                        }
                        crate::native_preview::render_swiftui_native_preview(native_req)
                            .map(|preview| ("macos-appkit".to_string(), true, preview))
                    }
                }
            })
            .await
            .map_err(|join_err| {
                NativeSnapshotError::Preview(NativePreviewError {
                    error: format!("Native preview worker failed: {join_err}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                })
            })?
            .map_err(NativeSnapshotError::Preview)?;

            Ok(NativeSnapshotOutput {
                target_id: "swiftui".to_string(),
                render_mode: blocking_res.0,
                toolchain_available: blocking_res.1,
                components,
                preview: blocking_res.2,
            })
        }
        other => Err(NativeSnapshotError::UnsupportedTarget(format!(
            "Native preview supports targets \"swiftui\" and \"compose\" (got \"{other}\")."
        ))),
    }
}

/// Formats a [`NativeSnapshotOutput`] into the canonical HTTP response JSON envelope.
pub fn native_snapshot_response_json(
    session_id: &str,
    path: &str,
    out: NativeSnapshotOutput,
) -> Value {
    json!({
        "ok": true,
        "targetId": out.target_id,
        "renderMode": out.render_mode,
        "toolchainAvailable": out.toolchain_available,
        "sessionId": session_id,
        "path": path,
        "components": out.components,
        "preview": out.preview,
    })
}

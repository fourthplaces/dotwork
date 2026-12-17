//! Leaf Android Jetpack Compose [`SurfaceRunnerBackend`] metadata & toolchain probe (T63).
//!
//! Keeps `surface_runner.rs`, `session_routes.rs`, and Studio 100% blind to Kotlin/Android
//! toolchains:
//! 1. Probes local Kotlin/Android toolchains (`kotlinc`, `gradle`, `java`, `ANDROID_HOME`/`adb`).
//! 2. Exposes canonical Android device presets (`pixel9`, `fold`, `tablet`) and Compose primitives
//!    (`Column`, `Row`, `Box`, `Text`, `Icon`) via `SurfaceRunnerDescriptor`.
//! 3. Honestly reports `supports_stream: false` and `supports_snapshot: false` until an external
//!    Compose Desktop runner is configured in `engines/compose/runner.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::native_preview::NativePreviewDiagnostic;
use crate::surface_runner::{
    PreparedRunner, SurfacePresetDescriptor, SurfacePrimitivesDescriptor, SurfaceRunnerBackend,
    SurfaceRunnerDescriptor, SurfaceRunnerError, SurfaceRunnerLaunch,
};

pub struct ComposeRunnerBackend;

pub static COMPOSE_RUNNER_BACKEND: ComposeRunnerBackend = ComposeRunnerBackend;

/// Discovered local Kotlin / Android toolchain availability.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeToolchainInfo {
    pub kotlinc: Option<PathBuf>,
    pub gradle: Option<PathBuf>,
    pub java: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub android_home: Option<PathBuf>,
}

impl ComposeToolchainInfo {
    pub fn has_kotlin_compiler(&self) -> bool {
        self.kotlinc.is_some()
    }
}

fn find_on_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Probes host availability of Kotlin / Gradle / Java / Android SDK tools without failing.
pub fn probe_compose_toolchain() -> ComposeToolchainInfo {
    let android_home = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .filter(|p| p.is_dir());
    let adb = find_on_path("adb").or_else(|| {
        android_home
            .as_ref()
            .map(|h| h.join("platform-tools/adb"))
            .filter(|p| p.is_file())
    });
    ComposeToolchainInfo {
        kotlinc: find_on_path("kotlinc"),
        gradle: find_on_path("gradle"),
        java: find_on_path("java"),
        adb,
        android_home,
    }
}

/// Parses `kotlinc` stderr diagnostics (`path/File.kt:12:5: error: message`) into structured entries.
pub fn parse_kotlinc_diagnostics(stderr: &str) -> Vec<NativePreviewDiagnostic> {
    let mut out = Vec::new();
    for line in stderr.lines() {
        let trimmed = line.trim();
        for sev in ["error:", "warning:"] {
            if let Some((prefix, msg)) = trimmed.split_once(&format!(": {sev} ")) {
                let parts: Vec<&str> = prefix.rsplitn(3, ':').collect();
                let (col, ln, file) = if parts.len() == 3 {
                    (
                        parts[0].parse::<u32>().ok(),
                        parts[1].parse::<u32>().ok(),
                        Some(
                            Path::new(parts[2])
                                .file_name()
                                .and_then(|f| f.to_str())
                                .unwrap_or(parts[2])
                                .to_string(),
                        ),
                    )
                } else {
                    (None, None, None)
                };
                out.push(NativePreviewDiagnostic {
                    severity: sev.trim_end_matches(':').to_string(),
                    file,
                    line: ln,
                    column: col,
                    message: msg.trim().to_string(),
                });
                break;
            }
        }
    }
    out
}

impl SurfaceRunnerBackend for ComposeRunnerBackend {
    fn target_id(&self) -> &'static str {
        "compose"
    }

    fn descriptor(&self) -> SurfaceRunnerDescriptor {
        SurfaceRunnerDescriptor {
            target_id: "compose".to_string(),
            label: "Jetpack Compose".to_string(),
            category_label: "Android / Kotlin".to_string(),
            plural_label: "Compose Screens".to_string(),
            // Both live streaming and snapshot previews require an external Compose Desktop
            // runner configured in `engines/compose/runner.json`.
            supports_stream: false,
            supports_snapshot: false,
            presets: vec![
                SurfacePresetDescriptor {
                    id: "pixel9".to_string(),
                    label: "Pixel 9".to_string(),
                    width: 412,
                    height: 915,
                    scale: 2.0,
                    corner_radius: 36,
                },
                SurfacePresetDescriptor {
                    id: "fold".to_string(),
                    label: "Pixel Fold".to_string(),
                    width: 673,
                    height: 841,
                    scale: 2.0,
                    corner_radius: 24,
                },
                SurfacePresetDescriptor {
                    id: "tablet".to_string(),
                    label: "Android Tablet".to_string(),
                    width: 800,
                    height: 1280,
                    scale: 2.0,
                    corner_radius: 18,
                },
            ],
            primitives: Some(SurfacePrimitivesDescriptor {
                stack: "Column".to_string(),
                row: "Row".to_string(),
                overlay: Some("Box".to_string()),
                text: "Text".to_string(),
                icon: Some("Icon".to_string()),
                icon_arg_name: Some("imageVector".to_string()),
            }),
        }
    }

    fn prepare(&self, req: &SurfaceRunnerLaunch) -> Result<PreparedRunner, SurfaceRunnerError> {
        let kotlin = req
            .compiled_payload
            .get("kotlin")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| SurfaceRunnerError {
                message: "Compiled Compose payload missing `kotlin` source.".to_string(),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
        let _ = kotlin;

        Err(SurfaceRunnerError {
            message: "Jetpack Compose live streaming requires an external Compose Desktop runner in `engines/compose/runner.json`.".to_string(),
            diagnostics: Vec::new(),
            unavailable: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_backend_exposes_android_presets_and_primitives() {
        let desc = COMPOSE_RUNNER_BACKEND.descriptor();
        assert_eq!(desc.target_id, "compose");
        assert!(
            !desc.supports_stream,
            "built-in backend must not advertise unimplemented stream"
        );
        assert!(
            !desc.supports_snapshot,
            "built-in backend must not advertise fake HTML snapshot previews"
        );
        assert!(desc.presets.iter().any(|p| p.id == "pixel9"));
        let prims = desc.primitives.expect("compose primitives");
        assert_eq!(prims.stack, "Column");
        assert_eq!(prims.row, "Row");
        assert_eq!(prims.overlay.as_deref(), Some("Box"));
    }

    #[test]
    fn parses_kotlinc_error_and_warning_diagnostics() {
        let stderr = "/tmp/App.kt:14:9: error: unresolved reference: FooBar\n/tmp/App.kt:22:3: warning: unused parameter";
        let diags = parse_kotlinc_diagnostics(stderr);
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, "error");
        assert_eq!(diags[0].file.as_deref(), Some("App.kt"));
        assert_eq!(diags[0].line, Some(14));
        assert_eq!(diags[0].column, Some(9));
        assert_eq!(diags[1].severity, "warning");
    }
}

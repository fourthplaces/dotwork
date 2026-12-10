//! Leaf SwiftUI live-streaming [`SurfaceRunnerBackend`] adapter (macOS Apple Silicon / x86_64).
//!
//! Compiles Paperclip-generated `instrumentedSwift` (+ any sibling companion `*.swift` controller
//! files next to the `.pc` file) together with [`swiftui_stream_harness.swift`] via `swiftc -Onone`,
//! caching compiled runner binaries by SHA-256.

#[cfg(target_os = "macos")]
use std::collections::BTreeMap;
#[cfg_attr(not(target_os = "macos"), allow(unused_imports))]
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "macos")]
use serde_json::{json, Value};
#[cfg(target_os = "macos")]
use sha2::{Digest, Sha256};

#[cfg(target_os = "macos")]
use crate::native_preview::parse_swiftc_diagnostics;
#[cfg_attr(not(target_os = "macos"), allow(unused_imports))]
use crate::native_preview::strip_swift_imports;
use crate::surface_runner::{
    PreparedRunner, SurfacePresetDescriptor, SurfacePrimitivesDescriptor, SurfaceRunnerBackend,
    SurfaceRunnerDescriptor, SurfaceRunnerError, SurfaceRunnerLaunch,
};

pub struct SwiftUiRunnerBackend;

pub static SWIFTUI_RUNNER_BACKEND: SwiftUiRunnerBackend = SwiftUiRunnerBackend;

#[cfg(target_os = "macos")]
const HARNESS_VERSION: &str = "dw-swiftui-stream-v3";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const SWIFTUI_HARNESS_TEMPLATE: &str = include_str!("swiftui_stream_harness.swift");
#[cfg(target_os = "macos")]
const SURFACE_STREAM_CORE_SWIFT: &str = surface_stream::SWIFT_STREAM_CORE;

impl SurfaceRunnerBackend for SwiftUiRunnerBackend {
    fn target_id(&self) -> &'static str {
        "swiftui"
    }

    fn descriptor(&self) -> SurfaceRunnerDescriptor {
        SurfaceRunnerDescriptor {
            target_id: "swiftui".to_string(),
            label: "SwiftUI Native".to_string(),
            category_label: "iOS / macOS".to_string(),
            plural_label: "SwiftUI Views".to_string(),
            supports_stream: cfg!(target_os = "macos"),
            supports_snapshot: cfg!(target_os = "macos"),
            presets: vec![
                SurfacePresetDescriptor {
                    id: "iphone".to_string(),
                    label: "iPhone 17 Pro".to_string(),
                    width: 393,
                    height: 852,
                    scale: 2.0,
                    corner_radius: 40,
                },
                SurfacePresetDescriptor {
                    id: "ipad".to_string(),
                    label: "iPad Pro".to_string(),
                    width: 820,
                    height: 1180,
                    scale: 2.0,
                    corner_radius: 22,
                },
                SurfacePresetDescriptor {
                    id: "macos".to_string(),
                    label: "macOS".to_string(),
                    width: 960,
                    height: 640,
                    scale: 2.0,
                    corner_radius: 12,
                },
            ],
            primitives: Some(SurfacePrimitivesDescriptor {
                stack: "VStack".to_string(),
                row: "HStack".to_string(),
                overlay: Some("ZStack".to_string()),
                text: "Text".to_string(),
                icon: Some("Image".to_string()),
                icon_arg_name: Some("systemName".to_string()),
            }),
        }
    }

    fn prepare(&self, req: &SurfaceRunnerLaunch) -> Result<PreparedRunner, SurfaceRunnerError> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = req;
            return Err(SurfaceRunnerError {
                message: "Live SwiftUI surface streaming requires macOS (swiftc + AppKit + VideoToolbox)."
                    .to_string(),
                diagnostics: Vec::new(),
                unavailable: true,
            });
        }

        #[cfg(target_os = "macos")]
        prepare_macos_swiftui_runner(req)
    }
}

#[cfg(target_os = "macos")]
fn prepare_macos_swiftui_runner(
    req: &SurfaceRunnerLaunch,
) -> Result<PreparedRunner, SurfaceRunnerError> {
    let instrumented_swift = req
        .compiled_payload
        .get("instrumentedSwift")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SurfaceRunnerError {
            message: "Compiled SwiftUI payload missing instrumentedSwift source.".to_string(),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

    let mut components: Vec<String> = req
        .compiled_payload
        .get("previewableComponents")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter(|name| is_valid_swift_ident(name))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    // Prefer virtual in-memory `TreeView` companion `.swift` controllers when supplied in
    // `compiled_payload.companionSources` (zero `std::fs` read for historical beats & DAG Takes!),
    // falling back to live sibling disk controllers only when absent.
    let companion_sources = match req
        .compiled_payload
        .get("companionSources")
        .and_then(Value::as_object)
    {
        Some(obj) if !obj.is_empty() => {
            let mut list: Vec<(String, String)> = obj
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect();
            list.sort_by(|a, b| a.0.cmp(&b.0));
            list
        }
        _ => load_sibling_swift_controllers(req.pc_path.as_deref()),
    };
    let has_interactive_root = companion_sources
        .iter()
        .any(|(_, src)| src.contains("struct DotworkPreviewRoot"));

    if has_interactive_root && !components.iter().any(|c| c == "DotworkPreviewRoot") {
        components.insert(0, "DotworkPreviewRoot".to_string());
    }

    if components.is_empty() {
        return Err(SurfaceRunnerError {
            message: "No previewable public SwiftUI component found in this .pc file.".to_string(),
            diagnostics: Vec::new(),
            unavailable: false,
        });
    }

    let default_component = if has_interactive_root {
        "DotworkPreviewRoot".to_string()
    } else {
        req.compiled_payload
            .get("defaultComponent")
            .and_then(Value::as_str)
            .filter(|s| components.iter().any(|c| c == s))
            .map(str::to_string)
            .unwrap_or_else(|| components.last().cloned().unwrap_or_default())
    };

    let mut hasher = Sha256::new();
    hasher.update(HARNESS_VERSION.as_bytes());
    hasher.update(SURFACE_STREAM_CORE_SWIFT.as_bytes());
    hasher.update(SWIFTUI_HARNESS_TEMPLATE.as_bytes());
    hasher.update(b"\n---SWIFT---\n");
    hasher.update(instrumented_swift.as_bytes());
    for (name, src) in &companion_sources {
        hasher.update(b"\n---COMPANION:");
        hasher.update(name.as_bytes());
        hasher.update(b"---\n");
        hasher.update(src.as_bytes());
    }
    for comp in &components {
        hasher.update(b"\n---COMP:");
        hasher.update(comp.as_bytes());
    }
    let hash_hex = format!("{:x}", hasher.finalize());
    let short_hash = &hash_hex[..20];

    let cache_dir = std::env::temp_dir().join("dotwork-surface-runners");
    std::fs::create_dir_all(&cache_dir).map_err(|e| SurfaceRunnerError {
        message: format!("Failed to create runner cache dir: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;

    let bin_path = cache_dir.join(format!("swiftui-{short_hash}"));
    if !bin_path.is_file() {
        let build_dir = cache_dir.join(format!("build-{short_hash}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&build_dir);
        let core_swift_path = build_dir.join("SurfaceStreamCore.swift");
        let main_swift_path = build_dir.join("main.swift");

        std::fs::write(&core_swift_path, SURFACE_STREAM_CORE_SWIFT).map_err(|e| {
            SurfaceRunnerError {
                message: format!("Failed to write SurfaceStreamCore.swift: {e}"),
                diagnostics: Vec::new(),
                unavailable: false,
            }
        })?;

        let harness_src = build_swiftui_stream_harness(
            instrumented_swift,
            &companion_sources,
            &components,
            &default_component,
        );
        std::fs::write(&main_swift_path, harness_src).map_err(|e| SurfaceRunnerError {
            message: format!("Failed to write SwiftUI stream runner source: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

        let tmp_bin = build_dir.join("runner");
        let output = Command::new("swiftc")
            .arg("-Onone")
            .arg("-parse-as-library")
            .arg(&core_swift_path)
            .arg(&main_swift_path)
            .arg("-o")
            .arg(&tmp_bin)
            .args([
                "-framework", "AppKit",
                "-framework", "SwiftUI",
                "-framework", "VideoToolbox",
                "-framework", "CoreMedia",
                "-framework", "CoreVideo",
                "-framework", "QuartzCore",
                "-framework", "Network",
            ])
            .output()
            .map_err(|e| SurfaceRunnerError {
                message: format!("Failed to invoke swiftc: {e}"),
                diagnostics: Vec::new(),
                unavailable: e.kind() == std::io::ErrorKind::NotFound,
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let diags: Vec<Value> = parse_swiftc_diagnostics(&stderr)
                .into_iter()
                .map(|d| {
                    json!({
                        "severity": d.severity,
                        "file": d.file,
                        "line": d.line,
                        "column": d.column,
                        "message": d.message,
                    })
                })
                .collect();
            let _ = std::fs::remove_dir_all(&build_dir);
            return Err(SurfaceRunnerError {
                message: format!("SwiftUI live runner compilation failed: {}", stderr.trim()),
                diagnostics: diags,
                unavailable: false,
            });
        }

        if std::fs::rename(&tmp_bin, &bin_path).is_err() && !bin_path.is_file() {
            let _ = std::fs::copy(&tmp_bin, &bin_path);
        }
        let _ = std::fs::remove_dir_all(&build_dir);
    }

    Ok(PreparedRunner {
        cache_key: format!("swiftui:{short_hash}"),
        program: bin_path,
        args: vec!["{port}".to_string()],
        cwd: None,
        env: BTreeMap::new(),
    })
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_valid_swift_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn load_sibling_swift_controllers(pc_path: Option<&Path>) -> Vec<(String, String)> {
    let Some(pc_file) = pc_path else {
        return Vec::new();
    };
    let Some(parent) = pc_file.parent() else {
        return Vec::new();
    };
    let pc_stem = pc_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_entry_file = matches!(pc_stem.as_str(), "app" | "main" | "index");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            if !p.is_file() || p.extension().and_then(|ext| ext.to_str()) != Some("swift") {
                return false;
            }
            let file_name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if file_name.starts_with('.') {
                return false;
            }
            if is_entry_file {
                return true;
            }
            let swift_stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            swift_stem == pc_stem || swift_stem == format!("{pc_stem}controller")
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            let src = std::fs::read_to_string(&p).ok()?;
            Some((name, src))
        })
        .collect()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn build_swiftui_stream_harness(
    instrumented_swift: &str,
    companion_sources: &[(String, String)],
    components: &[String],
    default_component: &str,
) -> String {
    let body_swift = strip_swift_imports(instrumented_swift);

    let mut companion_joined = String::new();
    for (name, src) in companion_sources {
        companion_joined.push_str(&format!("\n// --- Companion Controller: {name} ---\n"));
        companion_joined.push_str(&strip_swift_imports(src));
        companion_joined.push('\n');
    }

    let mut switch_cases = String::new();
    for comp in components {
        switch_cases.push_str(&format!(
            "        case \"{comp}\":\n            {comp}()\n"
        ));
    }
    let comp_list_swift = components
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");

    SWIFTUI_HARNESS_TEMPLATE
        .replace("/*__DW_GENERATED_SWIFT__*/", &body_swift)
        .replace(
            "/*__DW_VIEWPORT_MOD__*/",
            if body_swift.contains("func paperclipViewport(") {
                ".paperclipViewport(CGSize(width: model.logicalWidth, height: model.logicalHeight))"
            } else {
                ""
            },
        )
        .replace("/*__DW_COMPANION_SWIFT__*/", &companion_joined)
        .replace("/*__DW_SWITCH_CASES__*/", &switch_cases)
        .replace("/*__DW_COMPONENT_LIST__*/", &comp_list_swift)
        .replace("__DW_DEFAULT_COMPONENT__", default_component)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_swift_identifiers_filter_injections() {
        assert!(is_valid_swift_ident("PulseDashboardScreen"));
        assert!(is_valid_swift_ident("DotworkPreviewRoot"));
        assert!(is_valid_swift_ident("_Helper2"));
        assert!(!is_valid_swift_ident(""));
        assert!(!is_valid_swift_ident("123Bad"));
        assert!(!is_valid_swift_ident("Foo(); exit(1)"));
    }

    #[test]
    fn companion_controller_discovery_and_harness_wiring() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pc_file = dir.path().join("app.pc");
        std::fs::write(&pc_file, "target swiftui\n").unwrap();
        std::fs::write(
            dir.path().join("PulseController.swift"),
            "import SwiftUI\npublic struct DotworkPreviewRoot: View { public var body: some View { Text(\"Hi\") } }\n",
        )
        .unwrap();
        std::fs::write(dir.path().join(".hidden.swift"), "bad").unwrap();

        let found = load_sibling_swift_controllers(Some(&pc_file));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "PulseController.swift");

        let harness = build_swiftui_stream_harness(
            "import SwiftUI\npublic struct PulseCard: View { public var body: some View { Text(\"Card\") } }",
            &found,
            &["DotworkPreviewRoot".to_string(), "PulseCard".to_string()],
            "DotworkPreviewRoot",
        );
        assert!(harness.contains("case \"DotworkPreviewRoot\":"));
        assert!(harness.contains("case \"PulseCard\":"));
        assert!(harness.contains("DotworkStreamHost"));
        assert!(surface_stream::SWIFT_STREAM_CORE.contains("kVTProfileLevel_H264_Baseline_AutoLevel"));
        assert!(harness.contains("NSApp.postEvent"));
        assert!(harness.contains("restoreState"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn prism_phone_compiles_real_studio_live_stream_binary() {
        use crate::surface_runner::RunnerClientIdentity;
        use dotwork_paperclip::paperclip_native;

        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let ios_pc = repo_root.join("examples/prism-phone/pc/ios/app.pc");
        let graph = paperclip::PcGraph::load_fs(&ios_pc).expect("load prism-phone ios/app.pc");
        let compiled = paperclip_native::compile_swiftui_with_options(
            &graph,
            &paperclip_native::SwiftUiOptions {
                instrument_bounds: true,
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile instrumented prism-phone SwiftUI");

        let launch = SurfaceRunnerLaunch {
            target_id: "swiftui".to_string(),
            pc_path: Some(ios_pc),
            compiled_payload: json!({
                "instrumentedSwift": compiled.swift,
                "previewableComponents": compiled.previewable_components,
                "defaultComponent": "FeedStoryCard",
            }),
            component: Some("DotworkPreviewRoot".to_string()),
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "light".to_string(),
            client_identity: RunnerClientIdentity::default(),
        };
        let prepared = SWIFTUI_RUNNER_BACKEND
            .prepare(&launch)
            .expect("Studio SwiftUI live-stream binary for prism-phone must compile cleanly");
        assert!(
            prepared.program.is_file(),
            "expected compiled live-stream runner binary at {:?}",
            prepared.program
        );
    }
}

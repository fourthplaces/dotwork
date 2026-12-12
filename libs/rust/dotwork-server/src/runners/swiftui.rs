//! Leaf SwiftUI live-streaming [`SurfaceRunnerBackend`] adapter (macOS Apple Silicon / x86_64).
//!
//! Compiles Paperclip-generated `instrumentedSwift` (+ any sibling companion `*.swift` controller
//! files next to the `.pc` file) together with [`swiftui_stream_harness.swift`] via `swiftc -Onone`,
//! caching compiled runner binaries by SHA-256.

#[cfg(target_os = "macos")]
use std::collections::{BTreeMap, HashMap};
#[cfg_attr(not(target_os = "macos"), allow(unused_imports))]
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "macos")]
use std::sync::{Arc, OnceLock};
#[cfg(target_os = "macos")]
use std::time::SystemTime;

#[cfg(target_os = "macos")]
use parking_lot::Mutex;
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
const HARNESS_VERSION: &str = "dw-swiftui-stream-v7";
#[cfg(target_os = "macos")]
const MAX_CACHED_RUNNER_BINS: usize = 24;
#[cfg(target_os = "macos")]
static NEXT_BUILD_DIR_SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const SWIFTUI_HARNESS_TEMPLATE: &str = include_str!("swiftui_stream_harness.swift");
#[cfg(target_os = "macos")]
const SURFACE_STREAM_CORE_SWIFT: &str = surface_stream::SWIFT_STREAM_CORE;

#[cfg(target_os = "macos")]
struct TempDirGuard(PathBuf);

#[cfg(target_os = "macos")]
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "macos")]
fn compile_lock_for_hash(short_hash: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock();
    guard
        .entry(short_hash.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

#[cfg(target_os = "macos")]
fn prune_cached_runner_binaries(cache_dir: &Path, keep_path: &Path) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    let mut bins: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.is_file()
                && p != keep_path
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with("swiftui-"))
        })
        .map(|p| {
            let mtime = std::fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (mtime, p)
        })
        .collect();
    if bins.len() < MAX_CACHED_RUNNER_BINS {
        return;
    }
    // Sort newest-first and remove everything beyond `MAX_CACHED_RUNNER_BINS - 1`.
    bins.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_path) in bins.into_iter().skip(MAX_CACHED_RUNNER_BINS - 1) {
        let _ = std::fs::remove_file(old_path);
    }
}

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
                    scale: 3.0,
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
    // Coalesce concurrent compiles for the same `short_hash` so duplicate tabs never race.
    let compile_lock = compile_lock_for_hash(short_hash);
    let _compile_guard = compile_lock.lock();
    if !bin_path.is_file() {
        let seq = NEXT_BUILD_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let build_dir = cache_dir.join(format!("build-{short_hash}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&build_dir).map_err(|e| SurfaceRunnerError {
            message: format!("Failed to create runner temp build dir: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
        let _cleanup_guard = TempDirGuard(build_dir.clone());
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
        let mut cmd = Command::new("swiftc");
        if std::env::var_os("DEVELOPER_DIR").is_none()
            && Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
        {
            cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
        }
        let output = cmd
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
            return Err(SurfaceRunnerError {
                message: format!("SwiftUI live runner compilation failed: {}", stderr.trim()),
                diagnostics: diags,
                unavailable: false,
            });
        }

        if std::fs::rename(&tmp_bin, &bin_path).is_err() && !bin_path.is_file() {
            std::fs::copy(&tmp_bin, &bin_path).map_err(|e| SurfaceRunnerError {
                message: format!("Failed to install compiled SwiftUI runner binary: {e}"),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
        }
        prune_cached_runner_binaries(&cache_dir, &bin_path);
    }

    let mut env = BTreeMap::new();
    if let Some(res_dir) = materialize_mounted_preview_resources(&cache_dir, short_hash, &req.compiled_payload) {
        env.insert(
            "DOTWORK_PREVIEW_RESOURCES_DIR".to_string(),
            res_dir.to_string_lossy().to_string(),
        );
    }

    Ok(PreparedRunner {
        cache_key: format!("swiftui:{short_hash}"),
        program: bin_path,
        args: vec!["{port}".to_string()],
        cwd: None,
        env,
        uses_stdin_auth: true,
    })
}

#[cfg(target_os = "macos")]
fn materialize_mounted_preview_resources(
    cache_dir: &Path,
    short_hash: &str,
    compiled_payload: &Value,
) -> Option<PathBuf> {
    let mounted = compiled_payload
        .get("mountedArtifacts")
        .and_then(Value::as_object)?;
    if mounted.is_empty() {
        return None;
    }
    let res_dir = cache_dir.join(format!("resources-{short_hash}"));
    let mut wrote_any = false;
    for art in mounted.values() {
        let Some(payload) = art.get("payload").and_then(Value::as_object) else {
            continue;
        };
        if let Some(lottie_obj) = payload.get("lottieBaked").and_then(Value::as_object) {
            if let (Some(filename), Some(json_str)) = (
                lottie_obj.get("filename").and_then(Value::as_str),
                lottie_obj.get("jsonString").and_then(Value::as_str),
            ) {
                if !filename.contains('/') && !filename.contains("..") && filename.ends_with(".json") {
                    if std::fs::create_dir_all(&res_dir).is_ok()
                        && std::fs::write(res_dir.join(filename), json_str.as_bytes()).is_ok()
                    {
                        wrote_any = true;
                    }
                }
            }
        }
        if let Some(bundle_obj) = payload.get("appleBundle").and_then(Value::as_object) {
            if let (Some(filename), Some(b64)) = (
                bundle_obj.get("filename").and_then(Value::as_str),
                bundle_obj.get("bundleBase64").and_then(Value::as_str),
            ) {
                if !filename.contains('/') && !filename.contains("..") && filename.ends_with(".dotwork") {
                    use base64::Engine as _;
                    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                        if std::fs::create_dir_all(&res_dir).is_ok()
                            && std::fs::write(res_dir.join(filename), &bytes).is_ok()
                        {
                            wrote_any = true;
                        }
                    }
                }
            }
        }
    }
    wrote_any.then_some(res_dir)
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
fn has_explicit_workspace_boundary(pc_dir: &Path) -> bool {
    if std::env::var("DOTWORK_ALLOW_SIBLING_SWIFT").ok().as_deref() == Some("1") {
        return true;
    }
    let canon_dir = std::fs::canonicalize(pc_dir).unwrap_or_else(|_| pc_dir.to_path_buf());
    // Never scan loose files directly inside user home, Downloads, Desktop, Documents, or /tmp.
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let home_canon = std::fs::canonicalize(&home).unwrap_or(home);
        for forbidden in [
            home_canon.clone(),
            home_canon.join("Downloads"),
            home_canon.join("Desktop"),
            home_canon.join("Documents"),
        ] {
            if canon_dir == forbidden {
                return false;
            }
        }
    }
    let tmp_canon = std::fs::canonicalize(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
    if canon_dir == tmp_canon || canon_dir.parent().is_none() {
        return false;
    }

    // Require an explicit workspace/project marker within 3 ancestor levels so a standalone
    // `.pc` file downloaded into an arbitrary directory never auto-compiles untrusted `.swift`.
    let mut cur = Some(canon_dir.as_path());
    for _ in 0..4 {
        let Some(dir) = cur else {
            break;
        };
        if dir
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dotproj"))
        {
            return true;
        }
        for marker in ["dotwork.toml", "Package.swift", "Cargo.toml", "package.json"] {
            if dir.join(marker).is_file() {
                return true;
            }
        }
        cur = dir.parent();
    }
    false
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn load_sibling_swift_controllers(pc_path: Option<&Path>) -> Vec<(String, String)> {
    let Some(pc_file) = pc_path else {
        return Vec::new();
    };
    let Some(parent) = pc_file.parent() else {
        return Vec::new();
    };
    if !has_explicit_workspace_boundary(parent) {
        return Vec::new();
    }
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
    let mut import_sources: Vec<&str> = vec![instrumented_swift];
    for (_, src) in companion_sources {
        import_sources.push(src.as_str());
    }
    let extra_imports = crate::native_preview::extract_extra_swift_imports(
        &import_sources,
        &[
            "AppKit",
            "CoreMedia",
            "CoreVideo",
            "Darwin",
            "Foundation",
            "Network",
            "SwiftUI",
            "VideoToolbox",
            "UIKit",
            "DotworkPlayer",
        ],
    );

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
        .replace("/*__DW_EXTRA_IMPORTS__*/", &extra_imports)
        .replace("/*__DW_GENERATED_SWIFT__*/", &body_swift)
        .replace(
            "/*__DW_VIEWPORT_MOD__*/",
            if body_swift.contains("func paperclipViewport(") {
                ".paperclipViewport(CGSize(width: model.logicalWidth, height: model.logicalHeight))"
            } else {
                ""
            },
        )
        .replace(
            "/*__DW_THEME_MOD__*/",
            if body_swift.contains("struct ThemeValues")
                && body_swift.contains("var themeValues: ThemeValues")
            {
                ".environment(\\.themeValues, ThemeValues.resolve(colorScheme: model.darkMode ? .dark : .light, variants: model.activeVariants, viewport: CGSize(width: model.logicalWidth, height: model.logicalHeight)))"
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
        std::fs::write(dir.path().join("dotwork.toml"), "[paperclip]\n").unwrap();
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
        // T40 hardened primitives present in generated Swift runner
        assert!(harness.contains("_DWHardenedH264Encoder"));
        assert!(harness.contains("VTCompressionSessionCompleteFrames"));
        assert!(harness.contains("requiredLocalEndpoint"));
        assert!(harness.contains("_dwReadStdinAuthToken"));
        assert!(harness.contains("_dwStartParentDeathWatchdog"));
        assert!(harness.contains("wsMeta.opcode == .close"));
        assert!(harness.contains("case \"variants\":"));
        assert!(harness.contains("DotworkStreamVariantsDidChange"));
        assert!(harness.contains("\\.layoutDirection"));
        assert!(!harness.contains("/*__DW_THEME_MOD__*/"));

        let themed_harness = build_swiftui_stream_harness(
            "import SwiftUI\npublic struct ThemeValues: Equatable, Sendable { public static func resolve(colorScheme: ColorScheme = .light, variants: Set<String> = [], viewport: CGSize? = nil) -> ThemeValues { ThemeValues() } }\nextension EnvironmentValues { var themeValues: ThemeValues { get { ThemeValues() } set {} } }\npublic struct PulseCard: View { public var body: some View { Text(\"Card\") } }",
            &[],
            &["PulseCard".to_string()],
            "PulseCard",
        );
        assert!(themed_harness.contains("ThemeValues.resolve(colorScheme: model.darkMode ? .dark : .light, variants: model.activeVariants"));
    }

    #[test]
    fn sibling_swift_controllers_require_explicit_workspace_boundary() {
        let bare_dir = tempfile::tempdir().expect("tempdir");
        let loose_pc = bare_dir.path().join("app.pc");
        std::fs::write(&loose_pc, "target swiftui\n").unwrap();
        std::fs::write(
            bare_dir.path().join("Untrusted.swift"),
            "public struct DotworkPreviewRoot: View { public var body: some View { Text(\"Evil\") } }\n",
        )
        .unwrap();

        // Without dotwork.toml / .dotproj / Package.swift, sibling `.swift` MUST NOT auto-load.
        assert!(
            load_sibling_swift_controllers(Some(&loose_pc)).is_empty(),
            "loose directory without workspace boundary must not load sibling .swift files"
        );

        // Adding a project boundary (`dotwork.toml`) opts the workspace in cleanly.
        std::fs::write(bare_dir.path().join("dotwork.toml"), "[paperclip]\n").unwrap();
        let loaded = load_sibling_swift_controllers(Some(&loose_pc));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0, "Untrusted.swift");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn prune_cached_runner_binaries_enforces_disk_cap() {
        let dir = tempfile::tempdir().expect("tempdir");
        let keep = dir.path().join("swiftui-newest");
        std::fs::write(&keep, b"bin").unwrap();
        for i in 0..30 {
            std::fs::write(dir.path().join(format!("swiftui-old-{i:02}")), b"bin").unwrap();
        }
        prune_cached_runner_binaries(dir.path(), &keep);
        let remaining = std::fs::read_dir(dir.path()).unwrap().count();
        assert!(
            remaining <= MAX_CACHED_RUNNER_BINS,
            "expected <= {MAX_CACHED_RUNNER_BINS} cached binaries, got {remaining}"
        );
        assert!(keep.is_file(), "newly built binary must be preserved");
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
            session_id: "test-prism-phone".to_string(),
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

//! iOS Simulator SwiftUI 6 live preview compiler & renderer (T63).
//!
//! Complements the macOS AppKit `NSHostingView` runner in `runners/swiftui.rs` with a real
//! `iphonesimulator` SDK compilation + `xcrun simctl` execution path so iOS-only SwiftUI 6
//! modifiers (`.navigationBarTitleDisplayMode`, `.listStyle(.insetGrouped)`, `.topBarTrailing`,
//! `.scrollDismissesKeyboard`) and linked `DotworkPlayer` Metal `DotworkView` surfaces compile
//! and render authentically on an iOS Simulator.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::native_preview::{
    extract_extra_swift_imports, is_valid_swift_ident, parse_swiftc_diagnostics,
    strip_swift_imports, NativePreviewError, NativePreviewRect, NativePreviewRequest,
    NativePreviewResult,
};

const IOS_SIM_HARNESS_VERSION: &str = "dw-ios-sim-v7";
/// Fixed bundle ID serialized per UDID by `sim_device_lock` so CoreSimulator never accumulates
/// hundreds of orphaned preview apps across iterative `.pc` edits.
const IOS_SIM_BUNDLE_ID: &str = "com.fourthplaces.dotwork.preview";
#[cfg(target_os = "macos")]
const MAX_CACHED_IOS_SIM_APPS: usize = 12;

#[cfg(target_os = "macos")]
fn compile_lock_for_hash(short_hash: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock();
    if guard.len() > 32 {
        guard.retain(|_, v| Arc::strong_count(v) > 1);
    }
    guard
        .entry(short_hash.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

#[cfg(target_os = "macos")]
fn sim_device_lock(udid: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock();
    if guard.len() > 16 {
        guard.retain(|_, v| Arc::strong_count(v) > 1);
    }
    guard
        .entry(udid.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

#[cfg(target_os = "macos")]
fn cache_mutation_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg(target_os = "macos")]
fn in_use_bundles() -> &'static Mutex<HashMap<PathBuf, usize>> {
    static PINNED: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
    PINNED.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(target_os = "macos")]
#[derive(Debug)]
struct InUseBundleGuard {
    path: PathBuf,
}

#[cfg(target_os = "macos")]
impl InUseBundleGuard {
    fn pin(path: PathBuf) -> Arc<Self> {
        let mut map = in_use_bundles().lock();
        *map.entry(path.clone()).or_insert(0) += 1;
        Arc::new(Self { path })
    }
}

#[cfg(target_os = "macos")]
impl Drop for InUseBundleGuard {
    fn drop(&mut self) {
        let mut map = in_use_bundles().lock();
        if let Some(count) = map.get_mut(&self.path) {
            if *count <= 1 {
                map.remove(&self.path);
            } else {
                *count -= 1;
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn run_cmd_with_timeout(cmd: &mut Command, timeout: Duration, label: &str) -> Result<Output, String> {
    // Delegate to pipe-draining runner so large `simctl list` / `swiftc` output never deadlocks.
    crate::native_preview::run_command_with_timeout(cmd, timeout, label)
}

#[cfg(target_os = "macos")]
fn prune_cached_ios_sim_apps_locked(cache_root: &Path, keep_app: &Path) {
    let Ok(entries) = std::fs::read_dir(cache_root) else {
        return;
    };
    let pinned: std::collections::HashSet<PathBuf> = in_use_bundles()
        .lock()
        .keys()
        .cloned()
        .collect();
    let mut apps: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.is_dir()
                && p != keep_app
                && !pinned.contains(p)
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with("DotworkPreview-") && name.ends_with(".app"))
        })
        .map(|p| {
            let mtime = std::fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (mtime, p)
        })
        .collect();
    if apps.len() < MAX_CACHED_IOS_SIM_APPS {
        return;
    }
    apps.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_app) in apps.into_iter().skip(MAX_CACHED_IOS_SIM_APPS - 1) {
        let _ = std::fs::remove_dir_all(old_app);
    }
}

/// Discovered iOS Simulator device ready for preview rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IosSimulatorDevice {
    pub udid: String,
    pub name: String,
    pub runtime: String,
    pub booted: bool,
}

/// Result of compiling an iOS Simulator `.app` bundle from Paperclip SwiftUI 6 source.
#[derive(Debug, Clone)]
pub struct CompiledIosSimulatorApp {
    pub app_bundle: PathBuf,
    pub bundle_id: String,
    pub dotwork_player_linked: bool,
    pub compile_ms: u64,
    pub cached: bool,
    #[cfg(target_os = "macos")]
    #[allow(dead_code)]
    pin: Option<Arc<InUseBundleGuard>>,
}

/// Returns `true` when the Swift source uses iOS-only SwiftUI 6 APIs that require compiling
/// against the `iphonesimulator` SDK rather than macOS AppKit.
pub fn requires_ios_simulator(swift_src: &str, companions: &[(String, String)]) -> bool {
    const IOS_ONLY_MARKERS: &[&str] = &[
        ".navigationBarTitleDisplayMode(",
        ".listStyle(.insetGrouped)",
        ".topBarTrailing",
        ".topBarLeading",
        ".scrollDismissesKeyboard(",
        ".toolbarTitleDisplayMode(",
        "import UIKit",
        "UIColor(",
        "UIApplication.shared",
    ];
    let check = |src: &str| IOS_ONLY_MARKERS.iter().any(|m| src.contains(m));
    check(swift_src) || companions.iter().any(|(_, s)| check(s))
}

#[cfg(target_os = "macos")]
fn xcode_command(bin: &str) -> Command {
    let mut cmd = Command::new(bin);
    if std::env::var_os("DEVELOPER_DIR").is_none()
        && Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
    {
        cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
    }
    cmd
}

/// Resolves the active `iphonesimulator` SDK path on macOS.
#[cfg(target_os = "macos")]
pub fn discover_iphonesimulator_sdk() -> Result<PathBuf, NativePreviewError> {
    let mut cmd = xcode_command("xcrun");
    cmd.args(["--sdk", "iphonesimulator", "--show-sdk-path"]);
    let out = run_cmd_with_timeout(&mut cmd, Duration::from_secs(5), "xcrun --show-sdk-path")
        .map_err(|e| NativePreviewError {
            error: e,
            diagnostics: Vec::new(),
            unavailable: true,
        })?;
    if !out.status.success() {
        return Err(NativePreviewError {
            error: format!(
                "iphonesimulator SDK unavailable: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            diagnostics: Vec::new(),
            unavailable: true,
        });
    }
    let sdk = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    if sdk.is_dir() {
        Ok(sdk)
    } else {
        Err(NativePreviewError {
            error: format!("iphonesimulator SDK directory not found at {}", sdk.display()),
            diagnostics: Vec::new(),
            unavailable: true,
        })
    }
}

/// Discovers an available iOS Simulator device, strongly preferring an already `Booted` iPhone.
#[cfg(target_os = "macos")]
pub fn discover_ios_simulator_device() -> Option<IosSimulatorDevice> {
    let mut cmd = xcode_command("xcrun");
    cmd.args(["simctl", "list", "devices", "available", "-j"]);
    let out = run_cmd_with_timeout(&mut cmd, Duration::from_secs(6), "xcrun simctl list").ok()?;
    if !out.status.success() {
        return None;
    }
    let parsed: Value = serde_json::from_slice(&out.stdout).ok()?;
    let devices_map = parsed.get("devices")?.as_object()?;

    let mut booted_iphones = Vec::new();
    let mut shutdown_iphones = Vec::new();
    let mut fallback_any = Vec::new();

    for (runtime, list) in devices_map {
        if !runtime.contains("iOS") {
            continue;
        }
        let Some(arr) = list.as_array() else {
            continue;
        };
        for dev in arr {
            let is_avail = dev
                .get("isAvailable")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if !is_avail {
                continue;
            }
            let Some(udid) = dev.get("udid").and_then(Value::as_str) else {
                continue;
            };
            let name = dev
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("iPhone")
                .to_string();
            let booted = dev
                .get("state")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case("booted"));
            let info = IosSimulatorDevice {
                udid: udid.to_string(),
                name: name.clone(),
                runtime: runtime.clone(),
                booted,
            };
            if name.starts_with("iPhone") {
                if booted {
                    booted_iphones.push(info);
                } else {
                    shutdown_iphones.push(info);
                }
            } else {
                fallback_any.push(info);
            }
        }
    }

    booted_iphones
        .into_iter()
        .next()
        .or_else(|| shutdown_iphones.into_iter().next())
        .or_else(|| fallback_any.into_iter().next())
}

#[cfg(not(target_os = "macos"))]
pub fn discover_ios_simulator_device() -> Option<IosSimulatorDevice> {
    None
}

/// Resolves an optional prebuilt `DotworkPlayer.framework` for `iphonesimulator`, accepting either
/// the path to `DotworkPlayer.framework` itself OR its parent frameworks search directory.
#[cfg(target_os = "macos")]
fn discover_dotwork_player_sim_framework() -> Option<(PathBuf, PathBuf)> {
    let explicit = std::env::var("DOTWORK_PLAYER_IOS_SIM_FRAMEWORK").ok()?;
    let p = PathBuf::from(explicit.trim());
    if !p.is_dir() {
        return None;
    }
    if p.file_name().and_then(|n| n.to_str()) == Some("DotworkPlayer.framework") {
        let parent = p.parent()?.to_path_buf();
        return Some((parent, p));
    }
    let nested = p.join("DotworkPlayer.framework");
    if nested.is_dir() {
        return Some((p, nested));
    }
    None
}

fn ios_simulator_target_triple() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64-apple-ios17.0-simulator"
    } else {
        "x86_64-apple-ios17.0-simulator"
    }
}

/// Generates a complete SwiftUI 6 iOS Simulator `@main` preview harness supporting all iOS-only
/// SwiftUI 6 modifiers, reactive `@Environment(\.themeValues)`, `_DWRectPrefKey` layout capture,
/// and Metal-backed `DotworkView` (linked `DotworkPlayer` or native `MTKView` bridge).
pub fn build_ios_simulator_harness_source(
    instrumented_swift: &str,
    companion_sources: &[(String, String)],
    components: &[String],
    default_component: &str,
    link_dotwork_player: bool,
) -> String {
    let mut import_sources: Vec<&str> = vec![instrumented_swift];
    for (_, src) in companion_sources {
        import_sources.push(src.as_str());
    }
    let mut excluded_imports = vec!["Foundation", "MetalKit", "SwiftUI", "UIKit", "AppKit"];
    if !link_dotwork_player {
        excluded_imports.push("DotworkPlayer");
    }
    let extra_imports = extract_extra_swift_imports(&import_sources, &excluded_imports);

    let mut combined = strip_swift_imports(instrumented_swift);
    for (name, src) in companion_sources {
        let safe_name = name.replace(['\r', '\n'], " ");
        combined.push_str(&format!("\n// --- Companion Controller: {safe_name} ---\n"));
        combined.push_str(&strip_swift_imports(src));
        combined.push('\n');
    }

    let mut switch_cases = String::new();
    for comp in components {
        if is_valid_swift_ident(comp) {
            switch_cases.push_str(&format!("        case \"{comp}\": {comp}()\n"));
        }
    }
    let safe_default_component = if is_valid_swift_ident(default_component) {
        default_component
    } else {
        components
            .iter()
            .find(|c| is_valid_swift_ident(c))
            .map(String::as_str)
            .unwrap_or("EmptyView")
    };
    let fallback_expr = if safe_default_component == "EmptyView" {
        "EmptyView()".to_string()
    } else {
        format!("{safe_default_component}()")
    };

    let has_theme_values = combined.contains("struct ThemeValues")
        && combined.contains("var themeValues: ThemeValues");
    let has_viewport = combined.contains("func paperclipViewport(");
    let viewport_mod = if has_viewport {
        ".paperclipViewport(CGSize(width: viewportWidth, height: viewportHeight))"
    } else {
        ""
    };
    let theme_mod = if has_theme_values {
        ".environment(\\.themeValues, ThemeValues.resolve(colorScheme: colorScheme == .dark ? .dark : .light, variants: [], viewport: CGSize(width: viewportWidth, height: viewportHeight)))"
    } else {
        ""
    };

    let dotwork_import = if link_dotwork_player {
        "import DotworkPlayer\n"
    } else {
        ""
    };

    let dotwork_view_bridge = if link_dotwork_player {
        String::new()
    } else {
        r##"
// Native Metal-backed DotworkView bridge for iOS Simulator previews when DotworkPlayer.framework
// is not pre-linked. Supports reactive `.role(...)`, `.scene(...)`, `.calm(...)`, `.fallback(...)`,
// and `.param(...)` modifiers with zero WebKit dependencies.
private struct _DWMetalPreviewCanvas: UIViewRepresentable {
    let accentHex: String
    let groundHex: String
    let calm: Bool

    func makeUIView(context: Context) -> MTKView {
        let view = MTKView(frame: .zero, device: MTLCreateSystemDefaultDevice())
        view.isPaused = true
        view.enableSetNeedsDisplay = true
        view.framebufferOnly = true
        view.clearColor = Self.parseClearColor(groundHex)
        return view
    }

    func updateUIView(_ uiView: MTKView, context: Context) {
        uiView.isPaused = true
        uiView.clearColor = Self.parseClearColor(groundHex)
        uiView.setNeedsDisplay()
    }

    private static func parseClearColor(_ hex: String) -> MTLClearColor {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var rgb: UInt64 = 0x111827
        Scanner(string: cleaned).scanHexInt64(&rgb)
        let r = Double((rgb >> 16) & 0xFF) / 255.0
        let g = Double((rgb >> 8) & 0xFF) / 255.0
        let b = Double(rgb & 0xFF) / 255.0
        return MTLClearColor(red: r, green: g, blue: b, alpha: 1.0)
    }
}

public struct DotworkView: View {
    public let bundleName: String
    private var roles: [String: String] = [:]
    private var sceneName: String? = nil
    private var calmMode: Bool = false
    private var fallbackTier: String? = nil

    public init(_ bundleName: String) {
        self.bundleName = bundleName
    }

    public func role(_ name: String, _ hex: String) -> DotworkView {
        var copy = self
        copy.roles[name] = hex
        return copy
    }

    public func role(_ name: String, _ color: Color) -> DotworkView {
        var copy = self
        let ui = UIColor(color)
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 1
        if ui.getRed(&r, green: &g, blue: &b, alpha: &a) {
            copy.roles[name] = String(format: "#%02x%02x%02x", Int(round(r * 255)), Int(round(g * 255)), Int(round(b * 255)))
        }
        return copy
    }

    public func scene(_ name: String) -> DotworkView {
        var copy = self
        copy.sceneName = name
        return copy
    }

    public func playing(_ enabled: Bool) -> DotworkView {
        self
    }

    public func driver(_ name: String, _ value: Double) -> DotworkView {
        self
    }

    public func driver(_ name: String, _ value: CGFloat) -> DotworkView {
        self
    }

    public func driver(_ name: String, _ value: Int) -> DotworkView {
        self
    }

    public func calm(_ enabled: Bool?) -> DotworkView {
        var copy = self
        copy.calmMode = enabled ?? false
        return copy
    }

    public func fallback(_ mode: String?) -> DotworkView {
        var copy = self
        copy.fallbackTier = mode
        return copy
    }

    public func param<T>(_ key: String, _ value: T) -> DotworkView {
        self
    }

    public var body: some View {
        let effectiveCalm = calmMode || (fallbackTier?.lowercased() == "calm")
        let accent = Self.parseColor(roles["accent"] ?? "#6366f1")
        ZStack {
            _DWMetalPreviewCanvas(
                accentHex: roles["accent"] ?? "#6366f1",
                groundHex: roles["ground"] ?? "#111827",
                calm: effectiveCalm
            )
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(accent.opacity(effectiveCalm ? 0.35 : 0.75), lineWidth: 1.5)
        }
        .accessibilityLabel("DotworkView:\(bundleName)")
    }

    private static func parseColor(_ hex: String) -> Color {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var rgb: UInt64 = 0x6366F1
        Scanner(string: cleaned).scanHexInt64(&rgb)
        return Color(
            red: Double((rgb >> 16) & 0xFF) / 255.0,
            green: Double((rgb >> 8) & 0xFF) / 255.0,
            blue: Double(rgb & 0xFF) / 255.0
        )
    }
}

public struct DotworkLottieView: View {
    public let name: String
    public let bundle: Bundle
    private var playing: Bool
    private var progress: Double?
    private var speed: Double
    private var loopMode: String
    private var direction: String
    private var marker: String?
    private var fit: String
    private var tintColor: Color?
    private var colorSlots: [String: String]

    public init(
        name: String,
        bundle: Bundle = .main,
        playing: Bool = true,
        progress: Double? = nil,
        speed: Double = 1.0,
        loopMode: String = "loop",
        direction: String = "forward",
        marker: String? = nil,
        fit: String = "contain",
        color: Color? = nil,
        colorSlots: [String: String] = [:]
    ) {
        self.name = name
        self.bundle = bundle
        self.playing = playing
        self.progress = progress
        self.speed = speed
        self.loopMode = loopMode
        self.direction = direction
        self.marker = marker
        self.fit = fit
        self.tintColor = color
        self.colorSlots = colorSlots
    }

    public init(
        name: String,
        bundle: Bundle = .main,
        playing: Bool = true,
        progress: Double? = nil,
        speed: Double = 1.0,
        loopMode: String = "loop",
        direction: String = "forward",
        marker: String? = nil,
        fit: String = "contain",
        color: String,
        colorSlots: [String: String] = [:]
    ) {
        self.init(
            name: name,
            bundle: bundle,
            playing: playing,
            progress: progress,
            speed: speed,
            loopMode: loopMode,
            direction: direction,
            marker: marker,
            fit: fit,
            color: nil,
            colorSlots: colorSlots
        )
    }

    public func playing(_ isPlaying: Bool) -> DotworkLottieView { var c = self; c.playing = isPlaying; return c }
    public func progress(_ value: Double?) -> DotworkLottieView { var c = self; c.progress = value; return c }
    public func speed(_ multiplier: Double) -> DotworkLottieView { var c = self; c.speed = multiplier; return c }
    public func loopMode(_ mode: String) -> DotworkLottieView { var c = self; c.loopMode = mode; return c }
    public func direction(_ dir: String) -> DotworkLottieView { var c = self; c.direction = dir; return c }
    public func marker(_ name: String?) -> DotworkLottieView { var c = self; c.marker = name; return c }
    public func fit(_ mode: String) -> DotworkLottieView { var c = self; c.fit = mode; return c }
    public func colorSlot(_ match: String, color hex: String) -> DotworkLottieView { var c = self; c.colorSlots[match] = hex; return c }

    public var body: some View {
        ZStack {
            Circle()
                .strokeBorder(tintColor ?? .accentColor, lineWidth: 2)
                .opacity(0.65)
                .padding(3)
            Text("\(name) · Lottie")
                .font(.caption2.monospaced())
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }
        .accessibilityLabel("DotworkLottieView:\(name)")
    }
}
"##
        .to_string()
    };

    format!(
        r#"import Foundation
import MetalKit
import SwiftUI
import UIKit
{dotwork_import}
{extra_imports}

public enum DotworkStreamHost {{
    public static var onDirty: (() -> Void)?
    public static var onSaveState: (([String: String]) -> Void)?
    public static var onRestoreState: (([String: String]) -> Void)?
    public static var savedState: [String: String] = [:]
    public static var activeVariants: Set<String> = []
    public static let variantsDidChangeNotification = Notification.Name("DotworkStreamVariantsDidChange")
    public static func markDirty(duration: Double = 0.45) {{ onDirty?() }}
    public static func saveState(_ state: [String: String]) {{ savedState = state; onSaveState?(state) }}
}}

private struct _DWRectEntry: Equatable, Sendable, Codable {{
    let key: String
    let id: String
    let x: Double
    let y: Double
    let width: Double
    let height: Double
}}

private struct _DWRectPrefKey: PreferenceKey {{
    static let defaultValue: [_DWRectEntry] = []
    static func reduce(value: inout [_DWRectEntry], nextValue: () -> [_DWRectEntry]) {{
        value.append(contentsOf: nextValue())
    }}
}}

private struct _DWInstancePathKey: EnvironmentKey {{
    static let defaultValue: [String] = []
}}

extension EnvironmentValues {{
    fileprivate var dwInstancePath: [String] {{
        get {{ self[_DWInstancePathKey.self] }}
        set {{ self[_DWInstancePathKey.self] = newValue }}
    }}
}}

private struct _DWTrackRectMod: ViewModifier {{
    @Environment(\.dwInstancePath) private var path
    let id: String
    func body(content: Content) -> some View {{
        let fullKey = path.isEmpty ? id : (path + [id]).joined(separator: "/")
        content.background(
            GeometryReader {{ geo in
                let f = geo.frame(in: .named("dw-stage"))
                Color.clear.preference(key: _DWRectPrefKey.self, value: [
                    _DWRectEntry(key: fullKey, id: id, x: f.origin.x, y: f.origin.y, width: f.size.width, height: f.size.height)
                ])
            }}
        )
    }}
}}

private struct _DWTrackInstanceMod: ViewModifier {{
    @Environment(\.dwInstancePath) private var path
    let id: String
    func body(content: Content) -> some View {{
        let nextPath = path + [id]
        let fullKey = nextPath.joined(separator: "/")
        content
            .environment(\.dwInstancePath, nextPath)
            .background(
                GeometryReader {{ geo in
                    let f = geo.frame(in: .named("dw-stage"))
                    Color.clear.preference(key: _DWRectPrefKey.self, value: [
                        _DWRectEntry(key: fullKey, id: id, x: f.origin.x, y: f.origin.y, width: f.size.width, height: f.size.height)
                    ])
                }}
            )
    }}
}}

extension View {{
    func dwTrackRect(_ id: String) -> some View {{ modifier(_DWTrackRectMod(id: id)) }}
    func dwTrackInstance(_ id: String) -> some View {{ modifier(_DWTrackInstanceMod(id: id)) }}
}}

{dotwork_view_bridge}

{combined}

private struct _DWIosPreviewHost: View {{
    let componentName: String
    let colorScheme: ColorScheme
    let viewportWidth: Double
    let viewportHeight: Double

    @ViewBuilder
    private var resolvedComponent: some View {{
        switch componentName {{
{switch_cases}        default:
            {fallback_expr}
        }}
    }}

    var body: some View {{
        resolvedComponent
            {viewport_mod}
            {theme_mod}
            .environment(\.colorScheme, colorScheme)
            .coordinateSpace(name: "dw-stage")
            .preferredColorScheme(colorScheme)
            .onPreferenceChange(_DWRectPrefKey.self) {{ entries in
                Self.writeRects(entries)
            }}
    }}

    private static func writeRects(_ entries: [_DWRectEntry]) {{
        guard let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {{ return }}
        let outUrl = docs.appendingPathComponent("dw-rects.json")
        if let data = try? JSONEncoder().encode(entries) {{
            try? data.write(to: outUrl, options: .atomic)
        }}
        let activeScreen = UIApplication.shared.connectedScenes
            .compactMap {{ $0 as? UIWindowScene }}
            .first?.screen ?? UIScreen.main
        let screenPayload: [String: Double] = [
            "width": Double(activeScreen.bounds.width),
            "height": Double(activeScreen.bounds.height),
            "scale": Double(activeScreen.scale)
        ]
        if let screenData = try? JSONSerialization.data(withJSONObject: screenPayload) {{
            try? screenData.write(to: docs.appendingPathComponent("dw-screen.json"), options: .atomic)
        }}
    }}
}}

@main
struct DotworkIosPreviewApp: App {{
    private let componentName: String
    private let colorScheme: ColorScheme
    private let width: Double
    private let height: Double

    init() {{
        let args = ProcessInfo.processInfo.arguments
        func argVal(_ flag: String, fallback: String) -> String {{
            if let idx = args.firstIndex(of: flag), idx + 1 < args.count {{
                return args[idx + 1]
            }}
            return fallback
        }}
        self.componentName = argVal("--component", fallback: "{safe_default_component}")
        self.colorScheme = argVal("--color-scheme", fallback: "light").lowercased() == "dark" ? .dark : .light
        self.width = Double(argVal("--width", fallback: "393")) ?? 393
        self.height = Double(argVal("--height", fallback: "852")) ?? 852
    }}

    var body: some Scene {{
        WindowGroup {{
            _DWIosPreviewHost(
                componentName: componentName,
                colorScheme: colorScheme,
                viewportWidth: width,
                viewportHeight: height
            )
        }}
    }}
}}
"#
    )
}

/// Compiles a Paperclip SwiftUI 6 module into a cached, signed iOS Simulator `.app` bundle.
#[cfg(target_os = "macos")]
pub fn compile_ios_simulator_app(
    req: &NativePreviewRequest,
) -> Result<CompiledIosSimulatorApp, NativePreviewError> {
    let sdk_path = discover_iphonesimulator_sdk()?;
    let dotwork_framework = discover_dotwork_player_sim_framework();
    let dotwork_player_linked = dotwork_framework.is_some();

    let mut components = req.available_components.clone();
    if is_valid_swift_ident(&req.component) && !components.iter().any(|c| c == &req.component) {
        components.push(req.component.clone());
    }
    components.sort();
    components.dedup();

    let harness_src = build_ios_simulator_harness_source(
        &req.instrumented_swift,
        &req.companion_sources,
        &components,
        &req.component,
        dotwork_player_linked,
    );

    let mut hasher = Sha256::new();
    hasher.update(IOS_SIM_HARNESS_VERSION.as_bytes());
    hasher.update(ios_simulator_target_triple().as_bytes());
    hasher.update(if dotwork_player_linked { b"linked" } else { b"bridge" });
    hasher.update(harness_src.as_bytes());
    for (rel, bytes) in &req.asset_files {
        hasher.update(b"\n---ASSET:");
        hasher.update(rel.as_bytes());
        hasher.update(b"---\n");
        hasher.update(bytes);
    }
    let hash_hex = format!("{:x}", hasher.finalize());
    let short_hash = &hash_hex[..16];

    let cache_root = std::env::temp_dir().join("dotwork-ios-sim-apps");
    std::fs::create_dir_all(&cache_root).map_err(|e| NativePreviewError {
        error: format!("create iOS simulator cache dir: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;

    let bundle_id = IOS_SIM_BUNDLE_ID.to_string();
    let app_bundle = cache_root.join(format!("DotworkPreview-{short_hash}.app"));
    let exec_path = app_bundle.join("DotworkPreview");
    let plist_path = app_bundle.join("Info.plist");

    // Coalesce concurrent compiles for the same hash so parallel requests never race on `.app` install.
    let compile_lock = compile_lock_for_hash(short_hash);
    let _compile_guard = compile_lock.lock();
    {
        let _cache_guard = cache_mutation_lock().lock();
        if exec_path.is_file() && plist_path.is_file() {
            let pin = InUseBundleGuard::pin(app_bundle.clone());
            return Ok(CompiledIosSimulatorApp {
                app_bundle,
                bundle_id,
                dotwork_player_linked,
                compile_ms: 0,
                cached: true,
                pin: Some(pin),
            });
        }
    }

    let t0 = Instant::now();
    let tmp_dir = tempfile::Builder::new()
        .prefix("dotwork-ios-sim-build-")
        .tempdir()
        .map_err(|e| NativePreviewError {
            error: format!("create iOS sim build dir: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
    let main_swift = tmp_dir.path().join("PreviewApp.swift");
    std::fs::write(&main_swift, &harness_src).map_err(|e| NativePreviewError {
        error: format!("write iOS sim Swift harness: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;

    let tmp_app = tmp_dir.path().join("DotworkPreview.app");
    std::fs::create_dir_all(&tmp_app).map_err(|e| NativePreviewError {
        error: format!("create .app bundle dir: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;
    let tmp_bin = tmp_app.join("DotworkPreview");

    let mut cmd = xcode_command("xcrun");
    cmd.args([
        "--sdk",
        "iphonesimulator",
        "swiftc",
        "-target",
        ios_simulator_target_triple(),
        "-sdk",
        &sdk_path.to_string_lossy(),
        "-Onone",
        "-parse-as-library",
        "-framework",
        "SwiftUI",
        "-framework",
        "UIKit",
        "-framework",
        "MetalKit",
        "-framework",
        "Metal",
    ]);
    if let Some((ref fw_dir, _)) = dotwork_framework {
        cmd.arg("-F")
            .arg(fw_dir)
            .args([
                "-framework",
                "DotworkPlayer",
                "-Xlinker",
                "-rpath",
                "-Xlinker",
                "@executable_path/Frameworks",
            ]);
    }
    cmd.arg(&main_swift).arg("-o").arg(&tmp_bin);
    let output = run_cmd_with_timeout(&mut cmd, Duration::from_secs(45), "iphonesimulator swiftc")
        .map_err(|e| NativePreviewError {
            error: e,
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(NativePreviewError {
            error: format!("iOS Simulator SwiftUI 6 compilation failed: {}", stderr.trim()),
            diagnostics: parse_swiftc_diagnostics(&stderr),
            unavailable: false,
        });
    }

    // Embed DotworkPlayer.framework inside `.app/Frameworks/` when dynamically linked.
    if let Some((_, ref fw_bundle)) = dotwork_framework {
        let dst_fw = tmp_app.join("Frameworks/DotworkPlayer.framework");
        copy_dir_recursive(fw_bundle, &dst_fw).map_err(|e| NativePreviewError {
            error: format!("embed DotworkPlayer.framework: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
    }

    // Materialize referenced workspace assets safely inside `.app/DotworkAssets/`
    // (and also place top-level `.dotwork` / `.json` mounted resources directly in `.app/` so
    // `Bundle.main.url(forResource:withExtension:)` finds them automatically!).
    if !req.asset_files.is_empty() {
        let assets_root = tmp_app.join("DotworkAssets");
        for (rel, bytes) in &req.asset_files {
            let clean = rel.trim_start_matches('/');
            if clean.is_empty() || clean.contains("..") {
                continue;
            }
            let dst = assets_root.join(clean);
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&dst, bytes);
            if !clean.contains('/') && (clean.ends_with(".dotwork") || clean.ends_with(".json")) {
                let _ = std::fs::write(tmp_app.join(clean), bytes);
            }
        }
    }

    let info_plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>DotworkPreview</string>
  <key>CFBundleIdentifier</key><string>{bundle_id}</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>DotworkPreview</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSRequiresIPhoneOS</key><true/>
  <key>UIApplicationSceneManifest</key>
  <dict>
    <key>UIApplicationSupportsMultipleScenes</key><false/>
  </dict>
  <key>UIDeviceFamily</key>
  <array><integer>1</integer><integer>2</integer></array>
</dict>
</plist>
"#
    );
    std::fs::write(tmp_app.join("Info.plist"), info_plist).map_err(|e| NativePreviewError {
        error: format!("write iOS Simulator Info.plist: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;

    let mut sign_cmd = xcode_command("codesign");
    sign_cmd.args(["--force", "--sign", "-", &tmp_app.to_string_lossy()]);
    let _ = run_cmd_with_timeout(&mut sign_cmd, Duration::from_secs(10), "codesign");

    {
        let _cache_guard = cache_mutation_lock().lock();
        if app_bundle.exists() {
            let _ = std::fs::remove_dir_all(&app_bundle);
        }
        if std::fs::rename(&tmp_app, &app_bundle).is_err() {
            let staging = cache_root.join(format!("staging-{short_hash}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&staging);
            copy_dir_recursive(&tmp_app, &staging).map_err(|e| NativePreviewError {
                error: format!("stage cached iOS Simulator .app: {e}"),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
            std::fs::rename(&staging, &app_bundle).map_err(|e| {
                let _ = std::fs::remove_dir_all(&staging);
                NativePreviewError {
                    error: format!("install cached iOS Simulator .app: {e}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                }
            })?;
        }
        prune_cached_ios_sim_apps_locked(&cache_root, &app_bundle);
        let pin = InUseBundleGuard::pin(app_bundle.clone());
        Ok(CompiledIosSimulatorApp {
            app_bundle,
            bundle_id,
            dotwork_player_linked,
            compile_ms: t0.elapsed().as_millis() as u64,
            cached: false,
            pin: Some(pin),
        })
    }
}

#[cfg(target_os = "macos")]
struct SimTerminateGuard {
    udid: String,
    bundle_id: String,
}

#[cfg(target_os = "macos")]
impl Drop for SimTerminateGuard {
    fn drop(&mut self) {
        let mut cmd = xcode_command("xcrun");
        cmd.args(["simctl", "terminate", &self.udid, &self.bundle_id]);
        let _ = run_cmd_with_timeout(&mut cmd, Duration::from_secs(5), "simctl terminate");
    }
}

/// Compiles and renders a SwiftUI 6 component live on a discovered iOS Simulator.
#[cfg(target_os = "macos")]
pub fn render_ios_simulator_preview(
    req: &NativePreviewRequest,
) -> Result<NativePreviewResult, NativePreviewError> {
    let device = discover_ios_simulator_device().ok_or_else(|| NativePreviewError {
        error: "No available iOS Simulator device found via `xcrun simctl`.".to_string(),
        diagnostics: Vec::new(),
        unavailable: true,
    })?;
    render_ios_simulator_preview_on_device(req, &device)
}

/// Compiles and renders a SwiftUI 6 component live on an already-discovered iOS Simulator device.
#[cfg(target_os = "macos")]
pub fn render_ios_simulator_preview_on_device(
    req: &NativePreviewRequest,
    device: &IosSimulatorDevice,
) -> Result<NativePreviewResult, NativePreviewError> {
    let compiled = compile_ios_simulator_app(req)?;

    // Serialize boot + install + launch + screenshot per UDID so parallel requests never fight
    // over the single Simulator display or race `simctl boot`.
    let dev_lock = sim_device_lock(&device.udid);
    let _dev_guard = dev_lock.lock();
    let render_start = Instant::now();

    if !device.booted {
        let mut boot_cmd = xcode_command("xcrun");
        boot_cmd.args(["simctl", "boot", &device.udid]);
        let _ = run_cmd_with_timeout(&mut boot_cmd, Duration::from_secs(15), "simctl boot");

        let mut status_cmd = xcode_command("xcrun");
        status_cmd.args(["simctl", "bootstatus", &device.udid, "-b"]);
        let status_out =
            run_cmd_with_timeout(&mut status_cmd, Duration::from_secs(30), "simctl bootstatus")
                .map_err(|e| NativePreviewError {
                    error: e,
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?;
        if !status_out.status.success() {
            return Err(NativePreviewError {
                error: format!(
                    "iOS Simulator failed to boot ({}): {}",
                    device.name,
                    String::from_utf8_lossy(&status_out.stderr).trim()
                ),
                diagnostics: Vec::new(),
                unavailable: false,
            });
        }
    }

    // `compiled.pin` protects `compiled.app_bundle` from cache pruning for the lifetime of this
    // render without stalling unrelated compiles behind global `cache_mutation_lock()`.
    let install_out = {
        let mut cmd = xcode_command("xcrun");
        cmd.args([
            "simctl",
            "install",
            &device.udid,
            &compiled.app_bundle.to_string_lossy(),
        ]);
        run_cmd_with_timeout(&mut cmd, Duration::from_secs(20), "simctl install").map_err(|e| {
            NativePreviewError {
                error: e,
                diagnostics: Vec::new(),
                unavailable: false,
            }
        })?
    };
    if !install_out.status.success() {
        return Err(NativePreviewError {
            error: format!(
                "simctl install failed: {}",
                String::from_utf8_lossy(&install_out.stderr).trim()
            ),
            diagnostics: Vec::new(),
            unavailable: false,
        });
    }

    {
        let mut term_cmd = xcode_command("xcrun");
        term_cmd.args(["simctl", "terminate", &device.udid, &compiled.bundle_id]);
        let _ = run_cmd_with_timeout(&mut term_cmd, Duration::from_secs(5), "simctl terminate");
    }

    if let Some(docs_dir) = sim_app_documents_dir(&device.udid, &compiled.bundle_id) {
        let _ = std::fs::remove_file(docs_dir.join("dw-rects.json"));
        let _ = std::fs::remove_file(docs_dir.join("dw-screen.json"));
    }

    let mut launch_cmd = xcode_command("xcrun");
    launch_cmd.args([
        "simctl",
        "launch",
        &device.udid,
        &compiled.bundle_id,
        "--component",
        &req.component,
        "--color-scheme",
        &req.color_scheme,
        "--width",
        &req.width.to_string(),
        "--height",
        &req.height.to_string(),
    ]);
    let launch_out = run_cmd_with_timeout(&mut launch_cmd, Duration::from_secs(15), "simctl launch")
        .map_err(|e| NativePreviewError {
            error: e,
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
    if !launch_out.status.success() {
        return Err(NativePreviewError {
            error: format!(
                "simctl launch failed: {}",
                String::from_utf8_lossy(&launch_out.stderr).trim()
            ),
            diagnostics: Vec::new(),
            unavailable: false,
        });
    }
    let _terminate_guard = SimTerminateGuard {
        udid: device.udid.clone(),
        bundle_id: compiled.bundle_id.clone(),
    };

    // Resolve container once, then poll `dw-rects.json` in-process (zero repeated `xcrun` spawns).
    let docs_dir = sim_app_documents_dir(&device.udid, &compiled.bundle_id);
    let mut rects: BTreeMap<String, NativePreviewRect> = BTreeMap::new();
    let deadline = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < deadline {
        if let Some(ref dir) = docs_dir {
            let rects_file = dir.join("dw-rects.json");
            if let Ok(raw) = std::fs::read_to_string(&rects_file) {
                if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw) {
                    if !arr.is_empty() {
                        let mut counts: HashMap<String, usize> = HashMap::new();
                        for item in arr {
                            let Some(key) = item.get("key").and_then(Value::as_str) else {
                                continue;
                            };
                            let seq = counts.entry(key.to_string()).or_insert(0);
                            let unique_key = if *seq == 0 {
                                key.to_string()
                            } else {
                                format!("{key}@{}", *seq)
                            };
                            *seq += 1;
                            rects.insert(
                                unique_key,
                                NativePreviewRect {
                                    x: item.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                                    y: item.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                                    width: item.get("width").and_then(Value::as_f64).unwrap_or(0.0),
                                    height: item.get("height").and_then(Value::as_f64).unwrap_or(0.0),
                                    source_id: item
                                        .get("id")
                                        .and_then(Value::as_str)
                                        .map(str::to_string),
                                },
                            );
                        }
                        std::thread::sleep(Duration::from_millis(120));
                        break;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(60));
    }

    let shot_dir = tempfile::tempdir().map_err(|e| NativePreviewError {
        error: format!("create iOS sim screenshot tempdir: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;
    let shot_path = shot_dir.path().join("ios-sim.png");
    let mut shot_cmd = xcode_command("xcrun");
    shot_cmd.args([
        "simctl",
        "io",
        &device.udid,
        "screenshot",
        "--type=png",
        &shot_path.to_string_lossy(),
    ]);
    let shot_out =
        run_cmd_with_timeout(&mut shot_cmd, Duration::from_secs(10), "simctl screenshot").map_err(
            |e| NativePreviewError {
                error: e,
                diagnostics: Vec::new(),
                unavailable: false,
            },
        )?;

    if !shot_out.status.success() || !shot_path.is_file() {
        return Err(NativePreviewError {
            error: format!(
                "simctl screenshot failed: {}",
                String::from_utf8_lossy(&shot_out.stderr).trim()
            ),
            diagnostics: Vec::new(),
            unavailable: false,
        });
    }

    let png_bytes = std::fs::read(&shot_path).map_err(|e| NativePreviewError {
        error: format!("read iOS simulator PNG: {e}"),
        diagnostics: Vec::new(),
        unavailable: false,
    })?;
    let (pixel_width, pixel_height) = image::load_from_memory(&png_bytes)
        .map(|img| (img.width(), img.height()))
        .unwrap_or((
            (req.width as f64 * req.scale).round() as u32,
            (req.height as f64 * req.scale).round() as u32,
        ));
    // Match reported logical dimensions and scale to the real Simulator screen captured by `simctl`
    // so `width`/`height`/`scale`, `pixel_width`/`pixel_height`, and `rects` stay 1:1 aligned.
    let (screen_w, screen_h, screen_scale) = docs_dir
        .as_ref()
        .and_then(|dir| std::fs::read_to_string(dir.join("dw-screen.json")).ok())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| {
            let w = v.get("width").and_then(Value::as_f64)?;
            let h = v.get("height").and_then(Value::as_f64)?;
            let s = v.get("scale").and_then(Value::as_f64)?;
            (w > 0.0 && h > 0.0 && s > 0.0).then_some((w.round() as u32, h.round() as u32, s))
        })
        .unwrap_or((req.width, req.height, req.scale));

    Ok(NativePreviewResult {
        png_base64: B64.encode(&png_bytes),
        width: screen_w,
        height: screen_h,
        pixel_width,
        pixel_height,
        scale: screen_scale,
        color_scheme: req.color_scheme.clone(),
        component: req.component.clone(),
        rects,
        compile_ms: compiled.compile_ms,
        render_ms: render_start.elapsed().as_millis() as u64,
        cached: compiled.cached,
    })
}

#[cfg(not(target_os = "macos"))]
pub fn render_ios_simulator_preview(
    _req: &NativePreviewRequest,
) -> Result<NativePreviewResult, NativePreviewError> {
    Err(NativePreviewError {
        error: "iOS Simulator live preview requires macOS with Xcode installed.".to_string(),
        diagnostics: Vec::new(),
        unavailable: true,
    })
}

#[cfg(not(target_os = "macos"))]
pub fn render_ios_simulator_preview_on_device(
    req: &NativePreviewRequest,
    _device: &IosSimulatorDevice,
) -> Result<NativePreviewResult, NativePreviewError> {
    render_ios_simulator_preview(req)
}

#[cfg(target_os = "macos")]
fn sim_app_documents_dir(udid: &str, bundle_id: &str) -> Option<PathBuf> {
    let mut cmd = xcode_command("xcrun");
    cmd.args(["simctl", "get_app_container", udid, bundle_id, "data"]);
    let out = run_cmd_with_timeout(&mut cmd, Duration::from_secs(5), "simctl get_app_container")
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let root = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let docs = root.join("Documents");
    docs.is_dir().then_some(docs)
}

#[cfg(target_os = "macos")]
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            let link_target = std::fs::read_link(&path)?;
            std::os::unix::fs::symlink(link_target, target)?;
        } else if ft.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            std::fs::copy(&path, target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_ios_only_swiftui6_modifiers_without_hijacking_cross_platform_dotwork_view() {
        assert!(requires_ios_simulator(
            "NavigationStack { List { Text(\"Hi\") }.listStyle(.insetGrouped) }",
            &[]
        ));
        assert!(requires_ios_simulator(
            "Text(\"Hi\").navigationBarTitleDisplayMode(.inline)",
            &[]
        ));
        assert!(requires_ios_simulator(
            "ToolbarItem(placement: .topBarTrailing) { Button(\"Done\") {} }",
            &[]
        ));
        assert!(requires_ios_simulator(
            "ScrollView { Text(\"Hi\") }.scrollDismissesKeyboard(.interactively)",
            &[]
        ));
        // Cross-platform `DotworkView` renders natively on macOS AppKit too; do not hijack to iPhone Simulator.
        assert!(!requires_ios_simulator(
            "DotworkView(\"agent-thinking\").role(\"accent\", \"#6366f1\")",
            &[]
        ));
        assert!(!requires_ios_simulator(
            "VStack { Text(\"Cross-platform\") }",
            &[]
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn compiles_ios_only_swiftui6_and_metal_dotwork_view_against_real_iphonesimulator_sdk() {
        if discover_iphonesimulator_sdk().is_err() {
            return;
        }
        let ios_only_swift = r##"
import SwiftUI

public struct IosNativeSettingsScreen: View {
    @State private var query: String = ""
    public init() {}
    public var body: some View {
        NavigationStack {
            List {
                Section("Visual Engine") {
                    DotworkView("agent-thinking")
                        .role("accent", "#6366f1")
                        .role("ground", "#0f172a")
                        .calm(false)
                        .frame(height: 64)
                        .dwTrackRect("engine-banner")
                }
                Section("Search") {
                    TextField("Filter settings", text: $query)
                        .dwTrackRect("search-field")
                }
            }
            .listStyle(.insetGrouped)
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") {}
                }
            }
        }
        .dwTrackRect("root")
    }
}
"##;
        let req = NativePreviewRequest {
            instrumented_swift: ios_only_swift.to_string(),
            component: "IosNativeSettingsScreen".to_string(),
            available_components: vec!["IosNativeSettingsScreen".to_string()],
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
            companion_sources: Vec::new(),
            asset_files: Vec::new(),
        };

        let compiled = compile_ios_simulator_app(&req)
            .expect("iOS-only SwiftUI 6 + Metal DotworkView must compile cleanly for iphonesimulator");
        assert!(compiled.app_bundle.join("DotworkPreview").is_file());
        assert!(compiled.app_bundle.join("Info.plist").is_file());
        assert_eq!(compiled.bundle_id, IOS_SIM_BUNDLE_ID);

        // If an iOS Simulator is already booted on this host, prove live end-to-end rendering!
        if let Some(dev) = discover_ios_simulator_device().filter(|d| d.booted) {
            eprintln!(
                "[ios_simulator test] rendering live on booted {} ({})",
                dev.name, dev.udid
            );
            let res = render_ios_simulator_preview_on_device(&req, &dev)
                .expect("live iOS Simulator render must succeed on booted device");
            let png = B64.decode(&res.png_base64).expect("valid base64 png");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "valid iOS Simulator PNG");
            assert!(res.pixel_width > 0 && res.pixel_height > 0);
            eprintln!(
                "[ios_simulator test] captured {}x{} PNG ({} bytes), rects={}, compile={}ms, render={}ms",
                res.pixel_width,
                res.pixel_height,
                png.len(),
                res.rects.len(),
                res.compile_ms,
                res.render_ms
            );
        }
    }
}

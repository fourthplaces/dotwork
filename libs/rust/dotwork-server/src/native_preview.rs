//! Live native SwiftUI preview compiler & renderer (`Surface::Native`) for `dotwork-server`.
//!
//! Compiles Paperclip-generated Swift 6 SwiftUI source with `.dwTrackRect("<source_id>")`
//! bounds instrumentation via `swiftc -Onone`, renders Retina PNG pixels via `ImageRenderer`,
//! extracts exact SwiftUI layout `CGRect`s via `PreferenceKey`, and caches results by SHA-256.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

const MAX_CACHE_ENTRIES: usize = 512;
const MAX_BINARY_CACHE_ENTRIES: usize = 12;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePreviewRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePreviewDiagnostic {
    pub severity: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct NativePreviewRequest {
    pub instrumented_swift: String,
    pub component: String,
    /// Optional list of all previewable components in this `.pc` module so a single compiled
    /// preview binary serves every screen/device/color-scheme with zero redundant `swiftc` builds.
    pub available_components: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub color_scheme: String,
    /// Companion `.swift` controller files projected directly from `TreeView` (zero `std::fs`!).
    pub companion_sources: Vec<(String, String)>,
    /// Referenced `assets/*` blobs projected directly from `TreeView` and materialized into
    /// `DOTWORK_ASSETS_DIR` for sandboxed SwiftUI preview execution.
    pub asset_files: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePreviewResult {
    pub png_base64: String,
    pub width: u32,
    pub height: u32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub scale: f64,
    pub color_scheme: String,
    pub component: String,
    pub rects: BTreeMap<String, NativePreviewRect>,
    pub compile_ms: u64,
    pub render_ms: u64,
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePreviewError {
    pub error: String,
    pub diagnostics: Vec<NativePreviewDiagnostic>,
    pub unavailable: bool,
}

struct TempPreviewDir {
    path: PathBuf,
}

impl TempPreviewDir {
    fn create() -> Result<Self, String> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dotwork-swiftui-preview-{pid}-{seq}"));
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("Failed to create native preview temp dir: {e}"))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempPreviewDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Validate a Swift component identifier strictly so query params can never inject Swift code.
pub fn is_valid_swift_ident(raw: &str) -> bool {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn normalize_color_scheme(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("light") => "light".to_string(),
        _ => "dark".to_string(),
    }
}

pub fn clamp_dimensions(width: Option<u32>, height: Option<u32>, scale: Option<f64>) -> (u32, u32, f64) {
    let w = width.unwrap_or(393).clamp(120, 1920);
    let h = height.unwrap_or(852).clamp(120, 2560);
    let s = scale.unwrap_or(2.0);
    let safe_s = if s.is_finite() { s.clamp(1.0, 3.0) } else { 2.0 };
    (w, h, safe_s)
}

/// Strip top-level Swift `import` statements before embedding into a combined harness.
pub(crate) fn strip_swift_imports(src: &str) -> String {
    src.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.starts_with("import ") && !trimmed.starts_with("@_exported import ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extracts and deduplicates extra `import <Module>` lines from generated/companion Swift
/// sources so valid framework imports (`simd`, `MapKit`, `Charts`, `Combine`, etc.) are
/// preserved at the top of combined preview harnesses while filtering platform-inappropriate
/// or already-emitted modules.
pub(crate) fn extract_extra_swift_imports(sources: &[&str], excluded_modules: &[&str]) -> String {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = String::new();
    for src in sources {
        let lines: Vec<&str> = src.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            let rest = trimmed
                .strip_prefix("@_exported import ")
                .or_else(|| trimmed.strip_prefix("import "));
            let Some(module_expr) = rest else {
                continue;
            };
            let module_root = module_expr
                .split(|c: char| c.is_whitespace() || c == '.' || c == ';')
                .next()
                .unwrap_or("")
                .trim();
            if module_root.is_empty()
                || excluded_modules.iter().any(|ex| ex == &module_root)
                || !module_root
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            let guarded_by_can_import = idx > 0
                && lines[idx - 1]
                    .trim()
                    .starts_with(&format!("#if canImport({module_root})"));
            let emitted = if guarded_by_can_import {
                format!("#if canImport({module_root})\n{trimmed}\n#endif")
            } else {
                trimmed.to_string()
            };
            if seen.insert(emitted.clone()) {
                out.push_str(&emitted);
                out.push('\n');
            }
        }
    }
    out
}

pub fn parse_swiftc_diagnostics(stderr: &str) -> Vec<NativePreviewDiagnostic> {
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
    if out.is_empty() && !stderr.trim().is_empty() {
        out.push(NativePreviewDiagnostic {
            severity: "error".to_string(),
            file: Some("Preview.swift".to_string()),
            line: None,
            column: None,
            message: stderr.trim().lines().take(6).collect::<Vec<_>>().join("\n"),
        });
    }
    out
}

fn preview_cache() -> &'static Mutex<VecDeque<(String, NativePreviewResult)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(String, NativePreviewResult)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn cache_lookup(key: &str) -> Option<NativePreviewResult> {
    let guard = preview_cache().lock().ok()?;
    guard.iter().find(|(k, _)| k == key).map(|(_, v)| {
        let mut hit = v.clone();
        hit.cached = true;
        hit.compile_ms = 0;
        hit.render_ms = 0;
        hit
    })
}

fn cache_insert(key: String, val: NativePreviewResult) {
    if let Ok(mut guard) = preview_cache().lock() {
        guard.retain(|(k, _)| k != &key);
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.pop_front();
        }
        guard.push_back((key, val));
    }
}

#[cfg(target_os = "macos")]
fn compile_flight_lock(module_key: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > 64 {
        guard.retain(|_, v| Arc::strong_count(v) > 1);
    }
    guard
        .entry(module_key.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

#[cfg(target_os = "macos")]
fn persistent_binary_cache_root() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join("Library/Caches/Dotwork/native-preview-bins")
    } else {
        std::env::temp_dir().join("dotwork-native-preview-bins")
    }
}

#[cfg(target_os = "macos")]
fn persistent_binary_path(module_key: &str) -> PathBuf {
    let short_key = &module_key[..24.min(module_key.len())];
    persistent_binary_cache_root().join(format!("preview-{short_key}"))
}

#[cfg(target_os = "macos")]
fn prune_persistent_binary_cache(root: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_str()?;
            if !name.starts_with("preview-") || name.contains(".tmp-") {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    if entries.len() <= keep {
        return;
    }
    entries.sort_by_key(|(t, _)| *t);
    let to_remove = entries.len() - keep;
    for (_, p) in entries.into_iter().take(to_remove) {
        let _ = std::fs::remove_file(p);
    }
}

fn normalized_dispatch_components(req: &NativePreviewRequest) -> Vec<String> {
    let mut set = BTreeSet::new();
    for c in &req.available_components {
        if is_valid_swift_ident(c) {
            set.insert(c.clone());
        }
    }
    if req
        .companion_sources
        .iter()
        .any(|(_, src)| src.contains("struct DotworkPreviewRoot"))
    {
        set.insert("DotworkPreviewRoot".to_string());
    }
    if is_valid_swift_ident(&req.component) {
        set.insert(req.component.clone());
    }
    set.into_iter().collect()
}

fn build_shared_harness_source(
    instrumented_swift: &str,
    companion_sources: &[(String, String)],
    components: &[String],
) -> String {
    let mut combined_swift = instrumented_swift.to_string();
    for (name, src) in companion_sources {
        combined_swift.push_str(&format!("\n// --- Companion Controller: {name} ---\n"));
        combined_swift.push_str(&strip_swift_imports(src));
        combined_swift.push('\n');
    }
    let instrumented_swift = combined_swift.as_str();
    let fallback = components
        .first()
        .map(String::as_str)
        .unwrap_or("EmptyView");
    let mut cases = String::new();
    for comp in components {
        cases.push_str(&format!("    case \"{comp}\": {comp}()\n"));
    }
    let default_expr = if fallback == "EmptyView" {
        "EmptyView()".to_string()
    } else {
        format!("{fallback}()")
    };
    let companion_refs: Vec<&str> = companion_sources.iter().map(|(_, s)| s.as_str()).collect();
    let extra_imports = extract_extra_swift_imports(
        &companion_refs,
        &[
            "SwiftUI",
            "AppKit",
            "Foundation",
            "ImageIO",
            "UniformTypeIdentifiers",
            "UIKit",
            "DotworkPlayer",
        ],
    );
    format!(
        r#"import AppKit
import Compression
import ImageIO
import UniformTypeIdentifiers
{extra_imports}

public enum DotworkStreamHost {{
    public static var onDirty: (() -> Void)?
    public static var onSaveState: (([String: String]) -> Void)?
    public static var onRestoreState: (([String: String]) -> Void)?
    public static var savedState: [String: String] = [:]
    public static var activeVariants: Set<String> = []
    public static let variantsDidChangeNotification = Notification.Name("DotworkStreamVariantsDidChange")

    public static func markDirty(duration: Double = 0.45) {{
        onDirty?()
    }}

    public static func saveState(_ state: [String: String]) {{
        savedState = state
        onSaveState?(state)
    }}
}}

private struct _DWRectEntry: Equatable, Sendable {{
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
                    _DWRectEntry(
                        key: fullKey,
                        id: id,
                        x: f.origin.x,
                        y: f.origin.y,
                        width: f.size.width,
                        height: f.size.height
                    )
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
                        _DWRectEntry(
                            key: fullKey,
                            id: id,
                            x: f.origin.x,
                            y: f.origin.y,
                            width: f.size.width,
                            height: f.size.height
                        )
                    ])
                }}
            )
    }}
}}

private struct _DWLinearProgressStyle: ProgressViewStyle {{
    func makeBody(configuration: Configuration) -> some View {{
        let fraction = max(0.0, min(1.0, configuration.fractionCompleted ?? 0.0))
        GeometryReader {{ geo in
            ZStack(alignment: .leading) {{
                Capsule()
                    .fill(Color.white.opacity(0.14))
                Capsule()
                    .fill(Color(red: 0.32, green: 1.0, blue: 0.85))
                    .frame(width: max(6.0, geo.size.width * fraction))
            }}
        }}
        .frame(height: 6)
    }}
}}

extension View {{
    func dwTrackRect(_ id: String) -> some View {{
        modifier(_DWTrackRectMod(id: id))
    }}

    func dwTrackInstance(_ id: String) -> some View {{
        modifier(_DWTrackInstanceMod(id: id))
    }}
}}

#if !canImport(DotworkPlayer)
public struct DotworkView: View {{
    public let bundleName: String
    private var roleColors: [String: Color] = [:]
    private var isCalm: Bool = false
    private var fallbackTier: String? = nil

    public init(_ name: String) {{
        self.bundleName = name
    }}

    public func role(_ name: String, _ hex: String) -> DotworkView {{
        var copy = self
        copy.roleColors[name] = Self.parseHex(hex)
        return copy
    }}

    public func role(_ name: String, _ color: Color) -> DotworkView {{
        var copy = self
        copy.roleColors[name] = color
        return copy
    }}

    public func param(_ name: String, _ value: Color) -> DotworkView {{
        var copy = self
        copy.roleColors[name] = value
        return copy
    }}

    public func param<T>(_ name: String, _ value: T) -> DotworkView {{ self }}
    public func driver(_ name: String, _ value: Double) -> DotworkView {{ self }}
    public func driver(_ name: String, _ value: CGFloat) -> DotworkView {{ self }}
    public func driver(_ name: String, _ value: Int) -> DotworkView {{ self }}
    public func playing(_ enabled: Bool) -> DotworkView {{ self }}
    public func scene(_ name: String) -> DotworkView {{ self }}

    public func fallback(_ tier: String?) -> DotworkView {{
        var copy = self
        copy.fallbackTier = tier
        return copy
    }}

    public func calm(_ enabled: Bool?) -> DotworkView {{
        var copy = self
        copy.isCalm = enabled ?? false
        return copy
    }}

    public var body: some View {{
        let effectiveCalm = isCalm || (fallbackTier?.lowercased() == "calm")
        let info = Self.inspectBundle(named: bundleName)
        let accent = roleColors["accent"] ?? info?.accent ?? Color.accentColor
        let ground = roleColors["ground"] ?? info?.ground ?? Color.black.opacity(0.18)
        let label = info.map {{ "\($0.title) · \($0.engine)" }} ?? "\(bundleName) · Metal"
        ZStack {{
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(LinearGradient(colors: [ground, accent.opacity(effectiveCalm ? 0.28 : 0.55), ground], startPoint: .topLeading, endPoint: .bottomTrailing))
            Text(label)
                .font(.caption.monospaced())
                .foregroundStyle(.primary.opacity(0.88))
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(.ultraThinMaterial, in: Capsule())
        }}
    }}

    private static func inspectBundle(named name: String) -> (engine: String, title: String, ground: Color?, accent: Color?)? {{
        let base = name.hasSuffix(".dotwork") ? String(name.dropLast(".dotwork".count)) : name
        guard let dir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !dir.isEmpty else {{ return nil }}
        let url = URL(fileURLWithPath: dir, isDirectory: true).appendingPathComponent("\(base).dotwork")
        guard let raw = try? Data(contentsOf: url), !raw.isEmpty else {{ return nil }}
        let manifestData: Data? = (raw.count >= 4 && raw[0] == 0x50 && raw[1] == 0x4B)
            ? extractBundleJsonFromZip(raw)
            : (raw.first == 0x7B ? raw : nil)
        if let jsonBytes = manifestData, let obj = try? JSONSerialization.jsonObject(with: jsonBytes) as? [String: Any] {{
            let rc = (obj["runtimeClass"] as? String) ?? (obj["kind"] as? String) ?? "skin"
            let title = (obj["title"] as? String) ?? (obj["id"] as? String) ?? base
            let eng = rc == "portable-gpu" ? "Metal GPU" : (rc == "brushwork" ? "Brushwork Metal" : "Skin Metal")
            return (eng, title, nil, nil)
        }}
        if raw.count >= 4, raw[0] == 0x50, raw[1] == 0x4B {{
            return ("Metal Bundle", base, nil, nil)
        }}
        return nil
    }}

    private static func extractBundleJsonFromZip(_ data: Data) -> Data? {{
        let bytes = [UInt8](data)
        let n = bytes.count
        guard n >= 22 else {{ return nil }}
        let minOff = max(0, n - 65557)
        var eocd = -1
        for i in stride(from: n - 22, through: minOff, by: -1) {{
            if bytes[i] == 0x50, bytes[i + 1] == 0x4B, bytes[i + 2] == 0x05, bytes[i + 3] == 0x06 {{ eocd = i; break }}
        }}
        guard eocd >= 0 else {{ return nil }}
        func u16(_ o: Int) -> Int {{ Int(bytes[o]) | (Int(bytes[o + 1]) << 8) }}
        func u32(_ o: Int) -> Int {{ Int(bytes[o]) | (Int(bytes[o + 1]) << 8) | (Int(bytes[o + 2]) << 16) | (Int(bytes[o + 3]) << 24) }}
        let total = u16(eocd + 10); let cdSize = u32(eocd + 12); let cdOff = u32(eocd + 16)
        guard cdOff >= 0, cdSize >= 0, cdOff + cdSize <= n else {{ return nil }}
        var pos = cdOff
        for _ in 0..<total {{
            guard pos + 46 <= cdOff + cdSize else {{ return nil }}
            let method = u16(pos + 10); let compSize = u32(pos + 20); let uncompSize = u32(pos + 24)
            let nameLen = u16(pos + 28); let extraLen = u16(pos + 30); let commentLen = u16(pos + 32)
            let localOff = u32(pos + 42)
            let nameEnd = pos + 46 + nameLen
            guard nameEnd <= n else {{ return nil }}
            let name = String(decoding: bytes[(pos + 46)..<nameEnd], as: UTF8.self)
            pos = nameEnd + extraLen + commentLen
            guard name == "bundle.json", localOff + 30 <= n, uncompSize <= 16 * 1024 * 1024 else {{ continue }}
            let dataStart = localOff + 30 + u16(localOff + 26) + u16(localOff + 28)
            let dataEnd = dataStart + compSize
            guard dataStart >= 0, dataEnd <= n else {{ return nil }}
            if method == 0 {{ return Data(bytes[dataStart..<dataEnd]) }}
            if method == 8 {{
                var dst = [UInt8](repeating: 0, count: max(uncompSize + 1, 64))
                let src = Array(bytes[dataStart..<dataEnd])
                let decoded = src.withUnsafeBufferPointer {{ sb in
                    dst.withUnsafeMutableBufferPointer {{ db in
                        compression_decode_buffer(db.baseAddress!, db.count, sb.baseAddress!, sb.count, nil, COMPRESSION_ZLIB)
                    }}
                }}
                return decoded == uncompSize ? Data(dst.prefix(decoded)) : nil
            }}
        }}
        return nil
    }}

    private static func parseHex(_ raw: String) -> Color {{
        let s = raw.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard s.count == 6, let n = UInt64(s, radix: 16) else {{ return .accentColor }}
        return Color(red: Double((n >> 16) & 0xFF) / 255.0, green: Double((n >> 8) & 0xFF) / 255.0, blue: Double(n & 0xFF) / 255.0)
    }}
}}

public struct DotworkLottieView: View {{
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
    ) {{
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
    }}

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
    ) {{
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
    }}

    public func playing(_ isPlaying: Bool) -> DotworkLottieView {{ var c = self; c.playing = isPlaying; return c }}
    public func progress(_ value: Double?) -> DotworkLottieView {{ var c = self; c.progress = value; return c }}
    public func speed(_ multiplier: Double) -> DotworkLottieView {{ var c = self; c.speed = multiplier; return c }}
    public func loopMode(_ mode: String) -> DotworkLottieView {{ var c = self; c.loopMode = mode; return c }}
    public func direction(_ dir: String) -> DotworkLottieView {{ var c = self; c.direction = dir; return c }}
    public func marker(_ name: String?) -> DotworkLottieView {{ var c = self; c.marker = name; return c }}
    public func fit(_ mode: String) -> DotworkLottieView {{ var c = self; c.fit = mode; return c }}
    public func colorSlot(_ match: String, color hex: String) -> DotworkLottieView {{ var c = self; c.colorSlots[match] = hex; return c }}

    public var body: some View {{
        ZStack {{
            Circle()
                .strokeBorder(tintColor ?? .accentColor, lineWidth: 2)
                .opacity(0.65)
                .padding(3)
            Text("\(name) · Lottie")
                .font(.caption2.monospaced())
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }}
        .accessibilityLabel("DotworkLottieView:\(name)")
    }}
}}
#endif

{swift}

@ViewBuilder
private func _dwSelectView(_ name: String) -> some View {{
    switch name {{
{cases}    default: {default_expr}
    }}
}}

@MainActor
private final class _DWRectCollector {{
    var entries: [_DWRectEntry] = []
}}

@MainActor
private func _dwRenderNativePreview() throws {{
    let args = CommandLine.arguments
    guard args.count >= 8 else {{
        fputs("Usage: preview-runner <component> <width> <height> <scale> <colorScheme> <pngPath> <rectsPath>\n", stderr)
        exit(1)
    }}
    let compName = args[1]
    let width = CGFloat(Double(args[2]) ?? 393.0)
    let height = CGFloat(Double(args[3]) ?? 852.0)
    let scale = CGFloat(Double(args[4]) ?? 2.0)
    let isLight = args[5].lowercased() == "light"
    let pngPath = args[6]
    let rectsPath = args[7]

    let scheme: ColorScheme = isLight ? .light : .dark
    let bg = isLight
        ? Color(red: 0.96, green: 0.97, blue: 0.99)
        : Color(red: 0.04, green: 0.06, blue: 0.11)

    let _ = NSApplication.shared
    let collector = _DWRectCollector()
    let root = _dwSelectView(compName)
        .progressViewStyle(_DWLinearProgressStyle())
        .frame(width: width, height: height, alignment: .topLeading)
        .background(bg)
        .clipped()
        .preferredColorScheme(scheme)
        .environment(\.colorScheme, scheme)
        .coordinateSpace(name: "dw-stage")
        .onPreferenceChange(_DWRectPrefKey.self) {{ entries in
            collector.entries = entries
        }}

    let hosting = NSHostingView(rootView: root)
    hosting.frame = NSRect(x: 0, y: 0, width: width, height: height)
    hosting.layoutSubtreeIfNeeded()

    let renderer = ImageRenderer(content: root)
    renderer.scale = scale
    guard let cgImage = renderer.cgImage else {{
        fputs("ImageRenderer produced nil CGImage\n", stderr)
        exit(2)
    }}

    let pngURL = URL(fileURLWithPath: pngPath)
    guard let dest = CGImageDestinationCreateWithURL(
        pngURL as CFURL,
        UTType.png.identifier as CFString,
        1,
        nil
    ) else {{
        fputs("Failed to open PNG destination\n", stderr)
        exit(3)
    }}
    CGImageDestinationAddImage(dest, cgImage, nil)
    guard CGImageDestinationFinalize(dest) else {{
        fputs("Failed to finalize PNG destination\n", stderr)
        exit(4)
    }}

    var counts: [String: Int] = [:]
    for entry in collector.entries {{
        if entry.width > 0 || entry.height > 0 {{
            counts[entry.key, default: 0] += 1
        }}
    }}
    var seen: [String: Int] = [:]
    var rectDict: [String: [String: Any]] = [:]
    for entry in collector.entries {{
        if entry.width > 0 || entry.height > 0 {{
            let total = counts[entry.key] ?? 1
            let idx = seen[entry.key, default: 0]
            seen[entry.key] = idx + 1
            let key = total > 1 ? "\(entry.key)@\(idx)" : entry.key
            rectDict[key] = [
                "x": (entry.x * 100.0).rounded() / 100.0,
                "y": (entry.y * 100.0).rounded() / 100.0,
                "width": (entry.width * 100.0).rounded() / 100.0,
                "height": (entry.height * 100.0).rounded() / 100.0,
                "sourceId": entry.id,
            ]
        }}
    }}
    let meta: [String: Any] = [
        "pixelWidth": cgImage.width,
        "pixelHeight": cgImage.height,
        "rects": rectDict,
    ]
    let jsonData = try JSONSerialization.data(withJSONObject: meta, options: [])
    try jsonData.write(to: URL(fileURLWithPath: rectsPath))
}}

do {{
    try MainActor.assumeIsolated {{
        try _dwRenderNativePreview()
    }}
}} catch {{
    fputs("Native preview runtime error: \(error)\n", stderr)
    exit(5)
}}
"#,
        swift = instrumented_swift,
        cases = cases,
        default_expr = default_expr,
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarnessMetaJson {
    pixel_width: u32,
    pixel_height: u32,
    rects: BTreeMap<String, NativePreviewRect>,
}

/// Compile and cache a small standalone macOS Swift helper binary under
/// `~/Library/Caches/Dotwork/<name>`, serialized across concurrent callers via a process-wide
/// mutex, compiled to a unique temp path with `DEVELOPER_DIR` fallback + 45s timeout, and
/// installed via atomic rename.
#[cfg(target_os = "macos")]
pub(crate) async fn compile_cached_swift_helper(
    name: &str,
    code: &str,
    extra_args: &[&str],
) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    static COMPILE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let home = std::env::var("HOME").map_err(|_| "HOME env not set".to_string())?;
    let cache_dir = PathBuf::from(home).join("Library/Caches/Dotwork");
    tokio::fs::create_dir_all(&cache_dir)
        .await
        .map_err(|e| format!("create cache dir: {e}"))?;
    let bin_path = cache_dir.join(name);
    if bin_path.is_file() {
        return Ok(bin_path);
    }

    let _guard = COMPILE_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;
    if bin_path.is_file() {
        return Ok(bin_path);
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let swift_src = cache_dir.join(format!("{name}.{pid}.{seq}.swift"));
    let tmp_bin = cache_dir.join(format!("{name}.{pid}.{seq}.tmp"));
    tokio::fs::write(&swift_src, code)
        .await
        .map_err(|e| format!("write Swift helper {name}: {e}"))?;

    let mut cmd = tokio::process::Command::new("/usr/bin/swiftc");
    cmd.kill_on_drop(true);
    if std::env::var_os("DEVELOPER_DIR").is_none()
        && Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
    {
        cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
    }
    cmd.arg("-O")
        .args(extra_args)
        .arg(&swift_src)
        .arg("-o")
        .arg(&tmp_bin);

    let output = tokio::time::timeout(std::time::Duration::from_secs(45), cmd.output())
        .await
        .map_err(|_| {
            format!("swiftc timed out compiling helper {name} after 45s")
        })?
        .map_err(|e| format!("compile Swift helper {name}: {e}"))?;
    let _ = tokio::fs::remove_file(&swift_src).await;
    if !output.status.success() {
        let _ = tokio::fs::remove_file(&tmp_bin).await;
        return Err(format!(
            "swiftc failed compiling helper {name}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    tokio::fs::rename(&tmp_bin, &bin_path)
        .await
        .map_err(|e| format!("install Swift helper {name}: {e}"))?;
    Ok(bin_path)
}

#[cfg(target_os = "macos")]
fn build_preview_sandbox_profile(tmp_dir: &Path) -> String {
    let escape = |p: &Path| -> String {
        p.to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
    };
    let tmp_canon = tmp_dir.canonicalize().unwrap_or_else(|_| tmp_dir.to_path_buf());
    let mut profile = format!(
        "(version 1)\n\
         (allow default)\n\
         (deny network*)\n\
         (deny process-fork)\n\
         (deny file-write*)\n\
         (allow file-write* (subpath \"{}\") (literal \"/dev/null\"))\n",
        escape(&tmp_canon)
    );
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(home);
        for sensitive in [".ssh", ".aws", ".gnupg", ".kube", ".netrc", ".npmrc"] {
            let p = home_path.join(sensitive);
            let canon = p.canonicalize().unwrap_or(p);
            profile.push_str(&format!("(deny file-read* (subpath \"{}\"))\n", escape(&canon)));
        }
    }
    profile
}

#[cfg(target_os = "macos")]
pub(crate) fn run_command_with_timeout(
    cmd: &mut Command,
    timeout: std::time::Duration,
    label: &str,
) -> Result<std::process::Output, String> {
    use std::io::Read as _;
    use std::process::Stdio;

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke {label}: {e}"))?;

    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = out_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = err_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(format!(
                        "{label} timed out after {}s and was terminated.",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Error waiting for {label}: {e}"));
            }
        }
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

/// Compile and render a Paperclip-generated SwiftUI view natively on macOS, returning a
/// Retina PNG (base64) and pixel-accurate SwiftUI layout `rects` keyed by Paperclip `sourceId`.
pub fn render_swiftui_native_preview(
    req: NativePreviewRequest,
) -> Result<NativePreviewResult, NativePreviewError> {
    if !is_valid_swift_ident(&req.component) {
        return Err(NativePreviewError {
            error: format!("Invalid SwiftUI component identifier \"{}\".", req.component),
            diagnostics: Vec::new(),
            unavailable: false,
        });
    }

    let mut companion_fp = String::new();
    for (name, src) in &req.companion_sources {
        companion_fp.push_str(name);
        companion_fp.push(':');
        companion_fp.push_str(&crate::dotproj::sha256_hex(src.as_bytes()));
        companion_fp.push('\n');
    }
    let mut asset_fp = String::new();
    for (name, bytes) in &req.asset_files {
        asset_fp.push_str(name);
        asset_fp.push(':');
        asset_fp.push_str(&crate::dotproj::sha256_hex(bytes));
        asset_fp.push('\n');
    }

    let cache_key = crate::dotproj::sha256_hex(
        format!(
            "v3|{}|{}|{}x{}@{:.2}|{}|{}|{}",
            req.component,
            req.color_scheme,
            req.width,
            req.height,
            req.scale,
            req.instrumented_swift,
            companion_fp,
            asset_fp,
        )
        .as_bytes(),
    );
    if let Some(hit) = cache_lookup(&cache_key) {
        return Ok(hit);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (normalized_dispatch_components, build_shared_harness_source);
        return Err(NativePreviewError {
            error: "Native SwiftUI live preview requires macOS with the Apple Swift toolchain."
                .to_string(),
            diagnostics: Vec::new(),
            unavailable: true,
        });
    }

    #[cfg(target_os = "macos")]
    {
        let dispatch_components = normalized_dispatch_components(&req);
        let source = build_shared_harness_source(
            &req.instrumented_swift,
            &req.companion_sources,
            &dispatch_components,
        );
        let module_key = crate::dotproj::sha256_hex(
            format!("v7-bin|{companion_fp}|{source}").as_bytes(),
        );

        // Compile ONE shared content-addressed preview binary per rendered harness source
        // under ~/Library/Caches/Dotwork/native-preview-bins/ with single-flight deduplication
        // and atomic rename so parallel multi-screen requests & server restarts incur 0 ms compile!
        let cached_bin_path = persistent_binary_path(&module_key);
        let (bin_path, compile_ms) = if cached_bin_path.is_file() {
            (cached_bin_path, 0u64)
        } else {
            let flight = compile_flight_lock(&module_key);
            let _flight_guard = flight.lock().unwrap_or_else(|e| e.into_inner());
            if cached_bin_path.is_file() {
                (cached_bin_path, 0u64)
            } else {
                let cache_root = persistent_binary_cache_root();
                std::fs::create_dir_all(&cache_root).map_err(|e| NativePreviewError {
                    error: format!("Failed to create native preview cache dir: {e}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?;
                let build_tmp = TempPreviewDir::create().map_err(|e| NativePreviewError {
                    error: e,
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?;
                let swift_path = build_tmp.path().join("Preview.swift");
                let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
                let pid = std::process::id();
                let staged_bin_path = cache_root.join(format!(
                    "preview-{}.tmp-{pid}-{seq}",
                    &module_key[..24.min(module_key.len())]
                ));

                std::fs::write(&swift_path, &source).map_err(|e| NativePreviewError {
                    error: format!("Failed to write Swift preview source: {e}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?;

                let mut compile_cmd = Command::new("swiftc");
                compile_cmd
                    .arg("-Onone")
                    .arg(&swift_path)
                    .arg("-o")
                    .arg(&staged_bin_path);
                if std::env::var_os("DEVELOPER_DIR").is_none()
                    && Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
                {
                    compile_cmd.env(
                        "DEVELOPER_DIR",
                        "/Applications/Xcode.app/Contents/Developer",
                    );
                }

                let t_compile = Instant::now();
                let compile_out = run_command_with_timeout(
                    &mut compile_cmd,
                    std::time::Duration::from_secs(45),
                    "swiftc (is Xcode installed?)",
                )
                .map_err(|e| {
                    let _ = std::fs::remove_file(&staged_bin_path);
                    NativePreviewError {
                        error: e,
                        diagnostics: Vec::new(),
                        unavailable: true,
                    }
                })?;
                let compile_ms = t_compile.elapsed().as_millis() as u64;

                if !compile_out.status.success() {
                    let _ = std::fs::remove_file(&staged_bin_path);
                    let stderr = String::from_utf8_lossy(&compile_out.stderr);
                    let diagnostics = parse_swiftc_diagnostics(&stderr);
                    return Err(NativePreviewError {
                        error: diagnostics
                            .first()
                            .map(|d| d.message.clone())
                            .unwrap_or_else(|| "SwiftUI compilation failed.".to_string()),
                        diagnostics,
                        unavailable: false,
                    });
                }

                // Atomic install so concurrent processes/restarts never observe a partial binary.
                if let Err(e) = std::fs::rename(&staged_bin_path, &cached_bin_path) {
                    let _ = std::fs::remove_file(&staged_bin_path);
                    if !cached_bin_path.is_file() {
                        return Err(NativePreviewError {
                            error: format!("Failed to install SwiftUI preview binary: {e}"),
                            diagnostics: Vec::new(),
                            unavailable: false,
                        });
                    }
                }
                prune_persistent_binary_cache(&cache_root, MAX_BINARY_CACHE_ENTRIES);
                (cached_bin_path, compile_ms)
            }
        };

        let tmp = TempPreviewDir::create().map_err(|e| NativePreviewError {
            error: e,
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
        let png_path = tmp.path().join("preview.png");
        let rects_path = tmp.path().join("rects.json");
        let assets_dir = tmp.path().join("assets");
        if !req.asset_files.is_empty() {
            let _ = std::fs::create_dir_all(&assets_dir);
            for (rel, bytes) in &req.asset_files {
                let clean = rel
                    .trim_start_matches('/')
                    .trim_start_matches("assets/")
                    .replace("..", "");
                if clean.is_empty() {
                    continue;
                }
                let dest = assets_dir.join(&clean);
                if let Some(parent) = dest.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&dest, bytes);
            }
        }

        let t_render = Instant::now();
        let mut run_cmd = if Path::new("/usr/bin/sandbox-exec").is_file() {
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.arg("-p")
                .arg(build_preview_sandbox_profile(tmp.path()))
                .arg(&bin_path);
            c
        } else {
            Command::new(&bin_path)
        };
        if !req.asset_files.is_empty() {
            run_cmd.env("DOTWORK_ASSETS_DIR", &assets_dir);
            run_cmd.env("DOTWORK_PREVIEW_RESOURCES_DIR", &assets_dir);
        }
        run_cmd
            .arg(&req.component)
            .arg(req.width.to_string())
            .arg(req.height.to_string())
            .arg(format!("{:.2}", req.scale))
            .arg(&req.color_scheme)
            .arg(&png_path)
            .arg(&rects_path);
        let run_out = run_command_with_timeout(
            &mut run_cmd,
            std::time::Duration::from_secs(25),
            "native SwiftUI preview binary",
        )
        .map_err(|e| NativePreviewError {
            error: e,
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
        let render_ms = t_render.elapsed().as_millis() as u64;

        if !run_out.status.success() {
            let stderr = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
            return Err(NativePreviewError {
                error: if stderr.is_empty() {
                    format!("Native SwiftUI renderer exited with status {}", run_out.status)
                } else {
                    stderr
                },
                diagnostics: Vec::new(),
                unavailable: false,
            });
        }

        let png_bytes = std::fs::read(&png_path).map_err(|e| NativePreviewError {
            error: format!("Failed to read rendered SwiftUI PNG: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
        let rects_raw = std::fs::read_to_string(&rects_path).map_err(|e| NativePreviewError {
            error: format!("Failed to read SwiftUI layout rects JSON: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;
        let meta: HarnessMetaJson =
            serde_json::from_str(&rects_raw).map_err(|e| NativePreviewError {
                error: format!("Invalid SwiftUI rects JSON: {e}"),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;

        let result = NativePreviewResult {
            png_base64: B64.encode(&png_bytes),
            width: req.width,
            height: req.height,
            pixel_width: meta.pixel_width,
            pixel_height: meta.pixel_height,
            scale: req.scale,
            color_scheme: req.color_scheme,
            component: req.component,
            rects: meta.rects,
            compile_ms,
            render_ms,
            cached: false,
        };
        cache_insert(cache_key, result.clone());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotwork_paperclip::paperclip_native;

    #[test]
    fn validates_swift_identifiers_and_parses_swiftc_diagnostics() {
        assert!(is_valid_swift_ident("PulseDashboardView"));
        assert!(is_valid_swift_ident("_Root2"));
        assert!(!is_valid_swift_ident(""));
        assert!(!is_valid_swift_ident("123Bad"));
        assert!(!is_valid_swift_ident("View(); exit(0)"));

        let diags = parse_swiftc_diagnostics(
            "/tmp/foo/Preview.swift:42:18: error: cannot find 'BogusToken' in scope\n",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file.as_deref(), Some("Preview.swift"));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[0].column, Some(18));
        assert!(diags[0].message.contains("BogusToken"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_preview_renders_real_swiftui_png_and_rects_with_cache_hit() {
        let pc_src = r#"
target swiftui

public component NativePreviewTestCard {
  prop headline = "Hello Native SwiftUI"
  render VStack {
    style { padding: 20px; gap: 12px; background: #0d1322; borderRadius: 16px }
    HStack {
      Image(systemName: "bolt.fill") { style { color: #52ffd8 } }
      Text { style { fontSize: 22px; fontWeight: 700; color: #f8fafc } text headline }
    }
    ProgressView(value: 0.8, total: 1.0)
  }
}

public component NativePreviewSecondScreen {
  render VStack {
    style { padding: 20px; background: #111827 }
    Text { style { fontSize: 18px; color: #52ffd8 } text "Second Screen" }
  }
}
"#;
        let loader = paperclip::MemoryFileLoader::default().with_file("app.pc", pc_src);
        let graph = paperclip::PcGraph::load("app.pc", &loader).expect("load pc");
        let compiled = paperclip_native::compile_swiftui_with_options(
            &graph,
            &paperclip_native::SwiftUiOptions {
                instrument_bounds: true,
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile swiftui");

        let shared_components = vec![
            "NativePreviewTestCard".to_string(),
            "NativePreviewSecondScreen".to_string(),
        ];
        let req = NativePreviewRequest {
            instrumented_swift: compiled.swift.clone(),
            component: "NativePreviewTestCard".to_string(),
            available_components: shared_components.clone(),
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "dark".to_string(),
            companion_sources: Vec::new(),
            asset_files: Vec::new(),
        };

        let first = render_swiftui_native_preview(req.clone()).expect("render native swiftui");
        assert!(!first.cached);
        assert_eq!(first.pixel_width, 786);
        assert_eq!(first.pixel_height, 1704);
        let png_bytes = B64.decode(&first.png_base64).expect("decode png base64");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "must emit valid PNG");
        assert!(
            first.rects.len() >= 3,
            "expected SwiftUI PreferenceKey rects for tracked Paperclip nodes, got {:?}",
            first.rects
        );

        let second = render_swiftui_native_preview(req).expect("cached render");
        assert!(second.cached, "identical request must hit SHA-256 preview cache");
        assert_eq!(second.png_base64, first.png_base64);

        // Rendering a 2nd screen & light scheme in the same `.pc` file reuses the exact same
        // compiled Swift binary with 0 ms compile overhead!
        let other_screen = render_swiftui_native_preview(NativePreviewRequest {
            instrumented_swift: compiled.swift,
            component: "NativePreviewSecondScreen".to_string(),
            available_components: shared_components,
            width: 393,
            height: 852,
            scale: 2.0,
            color_scheme: "light".to_string(),
            companion_sources: Vec::new(),
            asset_files: Vec::new(),
        })
        .expect("render 2nd screen from shared binary");
        assert!(!other_screen.cached);
        assert_eq!(other_screen.compile_ms, 0, "2nd screen must reuse compiled shared binary");
        assert!(!other_screen.rects.is_empty());
    }
}

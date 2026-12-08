//! Leaf SwiftUI live-streaming [`SurfaceRunnerBackend`] adapter (macOS Apple Silicon / x86_64).
//!
//! Compiles Paperclip-generated `instrumentedSwift` (+ any sibling companion `*.swift` controller
//! files next to the `.pc` file) together with Dotwork's headless 60 fps `VideoToolbox` H.264 +
//! lossless PNG idle-settle + `PreferenceKey` `CGRect` WebSocket runner harness, caching binaries
//! by SHA-256.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::native_preview::{parse_swiftc_diagnostics, strip_swift_imports};
use crate::surface_runner::{
    PreparedRunner, SurfaceRunnerBackend, SurfaceRunnerError, SurfaceRunnerLaunch,
};

pub struct SwiftUiRunnerBackend;

pub static SWIFTUI_RUNNER_BACKEND: SwiftUiRunnerBackend = SwiftUiRunnerBackend;

const HARNESS_VERSION: &str = "dw-swiftui-stream-v1";

impl SurfaceRunnerBackend for SwiftUiRunnerBackend {
    fn target_id(&self) -> &'static str {
        "swiftui"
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

    // Auto-discover optional sibling companion Swift controllers (View .pc + Controller .swift)
    let companion_sources = load_sibling_swift_controllers(req.pc_path.as_deref());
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
        let main_swift_path = build_dir.join("main.swift");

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
            .arg(&main_swift_path)
            .arg("-o")
            .arg(&tmp_bin)
            .arg("-framework")
            .arg("AppKit")
            .arg("-framework")
            .arg("SwiftUI")
            .arg("-framework")
            .arg("VideoToolbox")
            .arg("-framework")
            .arg("CoreMedia")
            .arg("-framework")
            .arg("CoreVideo")
            .arg("-framework")
            .arg("QuartzCore")
            .arg("-framework")
            .arg("Network")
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

        // Atomic move into cache so concurrent requests never observe a half-written binary.
        if let Err(_) = std::fs::rename(&tmp_bin, &bin_path) {
            if !bin_path.is_file() {
                let _ = std::fs::copy(&tmp_bin, &bin_path);
            }
        }
        let _ = std::fs::remove_dir_all(&build_dir);
    }

    Ok(PreparedRunner {
        cache_key: format!("swiftui:{short_hash}"),
        program: bin_path,
        args: vec!["{port}".to_string()],
        cwd: None,
        env: std::collections::BTreeMap::new(),
    })
}

fn is_valid_swift_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn load_sibling_swift_controllers(pc_path: Option<&Path>) -> Vec<(String, String)> {
    let Some(pc_file) = pc_path else {
        return Vec::new();
    };
    let Some(parent) = pc_file.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|ext| ext.to_str()) == Some("swift")
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .starts_with('.')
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

    format!(
        r#"import AppKit
import CoreMedia
import CoreVideo
import Foundation
import Network
import SwiftUI
import VideoToolbox

// MARK: - Dotwork Stream Host Hook (allows companion Swift controllers to wake 60fps on timers)
public enum DotworkStreamHost {{
    public static var onDirty: (() -> Void)?
    public static func markDirty(duration: Double = 0.45) {{
        onDirty?()
    }}
}}

// MARK: - Bounds Collector
private struct _DWBoundsKey: PreferenceKey {{
    static var defaultValue: [String: CGRect] = [:]
    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {{
        value.merge(nextValue(), uniquingKeysWith: {{ _, new in new }})
    }}
}}

extension View {{
    func dwTrackRect(_ id: String) -> some View {{
        background(
            GeometryReader {{ geo in
                Color.clear.preference(
                    key: _DWBoundsKey.self,
                    value: [id: geo.frame(in: .named("_dw_root"))]
                )
            }}
        )
    }}
}}

private struct _DWLinearProgressStyle: ProgressViewStyle {{
    func makeBody(configuration: Configuration) -> some View {{
        let fraction = min(max(configuration.fractionCompleted ?? 0, 0), 1)
        GeometryReader {{ geo in
            ZStack(alignment: .leading) {{
                Capsule().fill(Color.white.opacity(0.14))
                Capsule()
                    .fill(
                        LinearGradient(
                            colors: [
                                Color(red: 0.32, green: 1.0, blue: 0.85),
                                Color(red: 0.65, green: 0.55, blue: 0.98)
                            ],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                    )
                    .frame(width: max(4, geo.size.width * fraction))
            }}
        }}
        .frame(height: 6)
    }}
}}

// --- Generated Paperclip SwiftUI Source ---
{body_swift}

{companion_joined}

// MARK: - Offscreen Key-Capable Window (Zero Desktop Clutter, Zero Focus Steal)
private final class _DWOffscreenWindow: NSWindow {{
    override var canBecomeKey: Bool {{ true }}
    override var canBecomeMain: Bool {{ false }}
}}

private final class _DWRunnerModel: ObservableObject {{
    @Published var componentName: String = "{default_component}"
    @Published var darkMode: Bool = true
    @Published var logicalWidth: CGFloat = 393
    @Published var logicalHeight: CGFloat = 852
    var rects: [String: CGRect] = [:]
    var onRectsChanged: (() -> Void)?
}}

private struct _DWRootStageView: View {{
    @ObservedObject var model: _DWRunnerModel

    @ViewBuilder
    private var activeScreen: some View {{
        switch model.componentName {{
{switch_cases}        default:
            {default_component}()
        }}
    }}

    var body: some View {{
        ZStack(alignment: .topLeading) {{
            (model.darkMode
                ? Color(red: 0.043, green: 0.055, blue: 0.078)
                : Color(red: 0.96, green: 0.97, blue: 0.985))
            activeScreen
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }}
        .frame(width: model.logicalWidth, height: model.logicalHeight, alignment: .topLeading)
        .clipped()
        .progressViewStyle(_DWLinearProgressStyle())
        .preferredColorScheme(model.darkMode ? .dark : .light)
        .coordinateSpace(name: "_dw_root")
        .onPreferenceChange(_DWBoundsKey.self) {{ rects in
            model.rects = rects
            model.onRectsChanged?()
        }}
    }}
}}

// MARK: - Universal 12-byte Binary Wire Framing
// 0x01 = VideoConfig (avcC), 0x02 = LosslessPng, 0x03 = H264Chunk (AVCC)
private func _dwPackVideoConfig(width: UInt16, height: UInt16, profile: UInt8, compat: UInt8, level: UInt8, avcC: Data) -> Data {{
    var out = Data(capacity: 12 + avcC.count)
    out.append(0x01)
    out.append(0x00)
    out.append(0x00)
    out.append(0x00)
    var wLE = width.littleEndian
    var hLE = height.littleEndian
    withUnsafeBytes(of: &wLE) {{ out.append(contentsOf: $0) }}
    withUnsafeBytes(of: &hLE) {{ out.append(contentsOf: $0) }}
    out.append(profile)
    out.append(compat)
    out.append(level)
    out.append(0x00)
    out.append(avcC)
    return out
}}

private func _dwPackLosslessPng(width: UInt16, height: UInt16, seq: UInt32, png: Data) -> Data {{
    var out = Data(capacity: 12 + png.count)
    out.append(0x02)
    out.append(0x00)
    out.append(0x00)
    out.append(0x00)
    var wLE = width.littleEndian
    var hLE = height.littleEndian
    var seqLE = seq.littleEndian
    withUnsafeBytes(of: &wLE) {{ out.append(contentsOf: $0) }}
    withUnsafeBytes(of: &hLE) {{ out.append(contentsOf: $0) }}
    withUnsafeBytes(of: &seqLE) {{ out.append(contentsOf: $0) }}
    out.append(png)
    return out
}}

private func _dwPackH264Chunk(isKey: Bool, seq: UInt32, tsUs: UInt32, avccBytes: Data) -> Data {{
    var out = Data(capacity: 12 + avccBytes.count)
    out.append(0x03)
    out.append(isKey ? 0x01 : 0x00)
    out.append(0x00)
    out.append(0x00)
    var seqLE = seq.littleEndian
    var tsLE = tsUs.littleEndian
    withUnsafeBytes(of: &seqLE) {{ out.append(contentsOf: $0) }}
    withUnsafeBytes(of: &tsLE) {{ out.append(contentsOf: $0) }}
    out.append(avccBytes)
    return out
}}

private func _dwBuildAvcC(sps: Data, pps: Data) -> (avcC: Data, profile: UInt8, compat: UInt8, level: UInt8) {{
    let profile: UInt8 = sps.count > 1 ? sps[1] : 0x42
    let compat: UInt8 = sps.count > 2 ? sps[2] : 0x00
    let level: UInt8 = sps.count > 3 ? sps[3] : 0x2a
    var avcC = Data()
    avcC.append(1)
    avcC.append(profile)
    avcC.append(compat)
    avcC.append(level)
    avcC.append(0xFF)
    avcC.append(0xE1)
    var spsLenBE = UInt16(sps.count).bigEndian
    withUnsafeBytes(of: &spsLenBE) {{ avcC.append(contentsOf: $0) }}
    avcC.append(sps)
    avcC.append(1)
    var ppsLenBE = UInt16(pps.count).bigEndian
    withUnsafeBytes(of: &ppsLenBE) {{ avcC.append(contentsOf: $0) }}
    avcC.append(pps)
    return (avcC, profile, compat, level)
}}

// MARK: - VideoToolbox Real-Time H.264 Encoder
private final class _DWH264Encoder {{
    private var session: VTCompressionSession?
    let width: Int32
    let height: Int32
    private var seq: UInt32 = 0
    private var lastConfigSent: Data?
    var onPacket: ((Data) -> Void)?
    var totalEncoded: Int = 0
    var totalEncodeMs: Double = 0

    init(width: Int32, height: Int32, fps: Int32 = 60) throws {{
        self.width = width
        self.height = height
        var s: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: kCFAllocatorDefault,
            width: width,
            height: height,
            codecType: kCMVideoCodecType_H264,
            encoderSpecification: nil,
            imageBufferAttributes: nil,
            compressedDataAllocator: nil,
            outputCallback: {{ refCon, _, status, _, sampleBuffer in
                guard let refCon else {{ return }}
                let enc = Unmanaged<_DWH264Encoder>.fromOpaque(refCon).takeUnretainedValue()
                enc.handleEncoded(status: status, sampleBuffer: sampleBuffer)
            }},
            refcon: Unmanaged.passUnretained(self).toOpaque(),
            compressionSessionOut: &s
        )
        guard status == noErr, let session = s else {{
            throw NSError(domain: "DWH264Encoder", code: Int(status))
        }}
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AllowFrameReordering, value: kCFBooleanFalse)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_MaxFrameDelayCount, value: 1 as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_ProfileLevel, value: kVTProfileLevel_H264_Baseline_AutoLevel)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_ExpectedFrameRate, value: fps as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AverageBitRate, value: 8_000_000 as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_MaxKeyFrameInterval, value: 120 as CFNumber)
        VTCompressionSessionPrepareToEncodeFrames(session)
        self.session = session
    }}

    deinit {{ invalidate() }}

    func invalidate() {{
        if let s = session {{
            VTCompressionSessionInvalidate(s)
            session = nil
        }}
    }}

    func resetConfigFlag() {{ lastConfigSent = nil }}

    func encode(pixelBuffer: CVPixelBuffer, ptsUs: UInt64, forceKey: Bool) {{
        guard let session else {{ return }}
        let t0 = CFAbsoluteTimeGetCurrent()
        var props: CFDictionary? = nil
        if forceKey {{
            props = [kVTEncodeFrameOptionKey_ForceKeyFrame: kCFBooleanTrue] as CFDictionary
        }}
        let pts = CMTime(value: Int64(ptsUs), timescale: 1_000_000)
        VTCompressionSessionEncodeFrame(
            session,
            imageBuffer: pixelBuffer,
            presentationTimeStamp: pts,
            duration: CMTime(value: 16_666, timescale: 1_000_000),
            frameProperties: props,
            sourceFrameRefcon: nil,
            infoFlagsOut: nil
        )
        totalEncodeMs += (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
    }}

    private func handleEncoded(status: OSStatus, sampleBuffer: CMSampleBuffer?) {{
        guard status == noErr, let sampleBuffer else {{ return }}
        var isKey = false
        if let attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false) as? [[CFString: Any]],
           let first = attachments.first {{
            isKey = !((first[kCMSampleAttachmentKey_NotSync] as? Bool) ?? false)
        }}
        if isKey, let fmt = CMSampleBufferGetFormatDescription(sampleBuffer) {{
            var spsPtr: UnsafePointer<UInt8>?, ppsPtr: UnsafePointer<UInt8>?
            var spsSize = 0, ppsSize = 0
            let s1 = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(fmt, parameterSetIndex: 0, parameterSetPointerOut: &spsPtr, parameterSetSizeOut: &spsSize, parameterSetCountOut: nil, nalUnitHeaderLengthOut: nil)
            let s2 = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(fmt, parameterSetIndex: 1, parameterSetPointerOut: &ppsPtr, parameterSetSizeOut: &ppsSize, parameterSetCountOut: nil, nalUnitHeaderLengthOut: nil)
            if s1 == noErr, s2 == noErr, let spsPtr, let ppsPtr, spsSize > 0, ppsSize > 0 {{
                let built = _dwBuildAvcC(sps: Data(bytes: spsPtr, count: spsSize), pps: Data(bytes: ppsPtr, count: ppsSize))
                let cfg = _dwPackVideoConfig(width: UInt16(width), height: UInt16(height), profile: built.profile, compat: built.compat, level: built.level, avcC: built.avcC)
                if cfg != lastConfigSent {{
                    lastConfigSent = cfg
                    onPacket?(cfg)
                }}
            }}
        }}
        guard let block = CMSampleBufferGetDataBuffer(sampleBuffer) else {{ return }}
        let len = CMBlockBufferGetDataLength(block)
        guard len > 0 else {{ return }}
        var raw = Data(count: len)
        let copyStatus = raw.withUnsafeMutableBytes {{ ptr -> OSStatus in
            guard let base = ptr.baseAddress else {{ return -1 }}
            return CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: len, destination: base)
        }}
        guard copyStatus == noErr else {{ return }}
        let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
        let tsUs: UInt32 = pts.isValid && pts.timescale > 0
            ? UInt32(truncatingIfNeeded: Int64(Double(pts.value) / Double(pts.timescale) * 1_000_000.0))
            : 0
        seq &+= 1
        totalEncoded += 1
        onPacket?(_dwPackH264Chunk(isKey: isKey, seq: seq, tsUs: tsUs, avccBytes: raw))
    }}
}}

private func _dwClampEven(_ v: Int) -> Int {{
    let c = max(64, min(4096, v))
    return c - (c % 2)
}}

private func _dwMakePixelBuffer(width: Int, height: Int) -> CVPixelBuffer {{
    var pb: CVPixelBuffer?
    let attrs: [CFString: Any] = [
        kCVPixelBufferCGImageCompatibilityKey: true,
        kCVPixelBufferCGBitmapContextCompatibilityKey: true,
        kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
    ]
    let st = CVPixelBufferCreate(kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA, attrs as CFDictionary, &pb)
    precondition(st == kCVReturnSuccess && pb != nil)
    return pb!
}}

private func _dwCaptureView(_ view: NSView, into pb: CVPixelBuffer, scaleX: CGFloat, scaleY: CGFloat) -> Double {{
    let t0 = CFAbsoluteTimeGetCurrent()
    let w = CVPixelBufferGetWidth(pb)
    let h = CVPixelBufferGetHeight(pb)
    CVPixelBufferLockBaseAddress(pb, [])
    defer {{ CVPixelBufferUnlockBaseAddress(pb, []) }}
    guard let base = CVPixelBufferGetBaseAddress(pb) else {{ return 0 }}
    let bpr = CVPixelBufferGetBytesPerRow(pb)
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
    guard let ctx = CGContext(data: base, width: w, height: h, bitsPerComponent: 8, bytesPerRow: bpr, space: cs, bitmapInfo: bitmapInfo) else {{ return 0 }}
    ctx.scaleBy(x: scaleX, y: scaleY)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
    view.displayIgnoringOpacity(view.bounds, in: NSGraphicsContext.current!)
    NSGraphicsContext.restoreGraphicsState()
    return (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
}}

private func _dwChecksum(_ pb: CVPixelBuffer) -> UInt64 {{
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer {{ CVPixelBufferUnlockBaseAddress(pb, .readOnly) }}
    guard let ptr = CVPixelBufferGetBaseAddress(pb)?.assumingMemoryBound(to: UInt8.self) else {{ return 0 }}
    let len = CVPixelBufferGetBytesPerRow(pb) * CVPixelBufferGetHeight(pb)
    var hash: UInt64 = 14695981039346656037
    var i = 0
    while i < len {{
        hash ^= UInt64(ptr[i])
        hash = hash &* 1099511628211
        i += 48
    }}
    return hash
}}

private func _dwEncodePng(_ pb: CVPixelBuffer) -> Data? {{
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer {{ CVPixelBufferUnlockBaseAddress(pb, .readOnly) }}
    let w = CVPixelBufferGetWidth(pb)
    let h = CVPixelBufferGetHeight(pb)
    let bpr = CVPixelBufferGetBytesPerRow(pb)
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
    guard let base = CVPixelBufferGetBaseAddress(pb),
          let ctx = CGContext(data: base, width: w, height: h, bitsPerComponent: 8, bytesPerRow: bpr, space: cs, bitmapInfo: bitmapInfo),
          let cgImg = ctx.makeImage() else {{ return nil }}
    let rep = NSBitmapImageRep(cgImage: cgImg)
    return rep.representation(using: .png, properties: [:])
}}

private final class _DWStreamRunnerServer {{
    let model = _DWRunnerModel()
    let components: [String] = [{comp_list_swift}]
    let hosting: NSHostingView<_DWRootStageView>
    let window: _DWOffscreenWindow
    var scale: CGFloat = 2.0
    var pixelW: Int
    var pixelH: Int
    var pb: CVPixelBuffer
    var encoder: _DWH264Encoder
    let ioQueue = DispatchQueue(label: "dw.swiftui.ws.io")
    var listener: NWListener?
    var connections: [ObjectIdentifier: NWConnection] = [:]
    var timer: Timer?
    var cachedWindowNumber: Int = 0
    var cachedLogicalHeight: CGFloat = 852

    var startTime = CFAbsoluteTimeGetCurrent()
    var activeUntil: CFAbsoluteTime = 0
    var lastFrameHash: UInt64 = 0
    var stableTicks: Int = 0
    var isIdle: Bool = false
    var forceNextKey: Bool = true
    var trailingPFrames: Int = 0
    var sendImmediatePng: Bool = true
    var pngSeq: UInt32 = 0
    var rectsDirty: Bool = true
    var eventNumber: Int = 1
    var totalCaptures: Int = 0
    var totalCaptureMs: Double = 0
    var activeModifiers: NSEvent.ModifierFlags = []
    var lastStatsPush: CFAbsoluteTime = 0

    init(port: UInt16) throws {{
        pixelW = _dwClampEven(Int((model.logicalWidth * scale).rounded()))
        pixelH = _dwClampEven(Int((model.logicalHeight * scale).rounded()))
        pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
        encoder = try _DWH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60)

        hosting = NSHostingView(rootView: _DWRootStageView(model: model))
        hosting.frame = NSRect(x: 0, y: 0, width: model.logicalWidth, height: model.logicalHeight)
        hosting.wantsLayer = true

        window = _DWOffscreenWindow(
            contentRect: NSRect(x: -20000, y: -20000, width: model.logicalWidth, height: model.logicalHeight),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.contentView = hosting
        window.isReleasedWhenClosed = false
        window.orderBack(nil)
        cachedWindowNumber = window.windowNumber
        cachedLogicalHeight = model.logicalHeight

        model.onRectsChanged = {{ [weak self] in
            self?.rectsDirty = true
        }}
        DotworkStreamHost.onDirty = {{ [weak self] in
            DispatchQueue.main.async {{
                self?.wake(duration: 0.5)
            }}
        }}
        wireEncoderCallback()
        try startListener(port: port)
        startLoop()
    }}

    private func wireEncoderCallback() {{
        encoder.onPacket = {{ [weak self] pkt in
            DispatchQueue.main.async {{
                self?.broadcastBinary(pkt)
            }}
        }}
    }}

    private func startListener(port: UInt16) throws {{
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let params = NWParameters(tls: nil, tcp: tcp)
        let wsOpts = NWProtocolWebSocket.Options()
        wsOpts.autoReplyPing = true
        params.defaultProtocolStack.applicationProtocols.insert(wsOpts, at: 0)

        let nwPort = NWEndpoint.Port(rawValue: port)!
        let listener = try NWListener(using: params, on: nwPort)
        listener.stateUpdateHandler = {{ state in
            if case .ready = state, let actual = listener.port?.rawValue {{
                print("READY port=\(actual)")
                fflush(stdout)
            }}
        }}
        listener.newConnectionHandler = {{ [weak self] conn in
            self?.accept(conn)
        }}
        listener.start(queue: ioQueue)
        self.listener = listener
    }}

    private func accept(_ conn: NWConnection) {{
        let id = ObjectIdentifier(conn)
        DispatchQueue.main.async {{
            self.connections[id] = conn
        }}
        conn.stateUpdateHandler = {{ [weak self] st in
            guard let self else {{ return }}
            switch st {{
            case .ready:
                DispatchQueue.main.async {{
                    self.sendHello(to: conn)
                    self.sendRects(to: conn)
                    self.encoder.resetConfigFlag()
                    self.sendImmediatePng = true
                    self.wake(duration: 0.45, forceKey: true)
                }}
            case .failed, .cancelled:
                DispatchQueue.main.async {{
                    self.connections.removeValue(forKey: id)
                }}
            default:
                break
            }}
        }}
        receiveLoop(conn)
        conn.start(queue: ioQueue)
    }}

    private func receiveLoop(_ conn: NWConnection) {{
        conn.receiveMessage {{ [weak self] data, ctx, _, err in
            guard let self else {{ return }}
            if err != nil {{
                DispatchQueue.main.async {{
                    self.connections.removeValue(forKey: ObjectIdentifier(conn))
                }}
                conn.cancel()
                return
            }}
            if let data, !data.isEmpty,
               let wsMeta = ctx?.protocolMetadata(definition: NWProtocolWebSocket.definition) as? NWProtocolWebSocket.Metadata,
               wsMeta.opcode == .text {{
                self.handleClientJsonFromIoQueue(data, from: conn)
            }}
            self.receiveLoop(conn)
        }}
    }}

    private func sendText(_ obj: [String: Any], to conn: NWConnection) {{
        guard let data = try? JSONSerialization.data(withJSONObject: obj) else {{ return }}
        let meta = NWProtocolWebSocket.Metadata(opcode: .text)
        let ctx = NWConnection.ContentContext(identifier: "txt", metadata: [meta])
        conn.send(content: data, contentContext: ctx, isComplete: true, completion: .idempotent)
    }}

    private func broadcastText(_ obj: [String: Any]) {{
        for conn in connections.values {{
            sendText(obj, to: conn)
        }}
    }}

    private func broadcastBinary(_ data: Data) {{
        let meta = NWProtocolWebSocket.Metadata(opcode: .binary)
        let ctx = NWConnection.ContentContext(identifier: "bin", metadata: [meta])
        for conn in connections.values {{
            conn.send(content: data, contentContext: ctx, isComplete: true, completion: .idempotent)
        }}
    }}

    private func sendHello(to conn: NWConnection) {{
        sendText([
            "type": "hello",
            "target": "swiftui",
            "capabilities": [
                "h264": true,
                "losslessSettle": true,
                "input": true,
                "rects": true,
            ],
            "components": components,
            "component": model.componentName,
            "width": Int(model.logicalWidth),
            "height": Int(model.logicalHeight),
            "pixelWidth": pixelW,
            "pixelHeight": pixelH,
            "scale": Double(scale),
            "colorScheme": model.darkMode ? "dark" : "light",
        ], to: conn)
    }}

    private func rectsPayload() -> [String: Any] {{
        var mapped: [String: [String: Double]] = [:]
        for (k, r) in model.rects {{
            mapped[k] = [
                "x": Double(r.origin.x),
                "y": Double(r.origin.y),
                "width": Double(r.size.width),
                "height": Double(r.size.height),
            ]
        }}
        return [
            "type": "rects",
            "component": model.componentName,
            "width": Int(model.logicalWidth),
            "height": Int(model.logicalHeight),
            "scale": Double(scale),
            "rects": mapped,
        ]
    }}

    private func sendRects(to conn: NWConnection) {{ sendText(rectsPayload(), to: conn) }}

    private func pushStats() {{
        let avgCap = totalCaptures > 0 ? totalCaptureMs / Double(totalCaptures) : 0
        let avgEnc = encoder.totalEncoded > 0 ? encoder.totalEncodeMs / Double(encoder.totalEncoded) : 0
        broadcastText([
            "type": "stats",
            "idle": isIdle,
            "framesEncoded": encoder.totalEncoded,
            "avgCaptureMs": (avgCap * 100).rounded() / 100,
            "avgEncodeMs": (avgEnc * 100).rounded() / 100,
        ])
    }}

    func wake(duration: Double = 0.75, forceKey: Bool = false) {{
        let now = CFAbsoluteTimeGetCurrent()
        activeUntil = max(activeUntil, now + duration)
        isIdle = false
        stableTicks = 0
        if forceKey {{ forceNextKey = true }}
    }}

    private func handleClientJsonFromIoQueue(_ data: Data, from conn: NWConnection) {{
        guard let msg = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let type = msg["type"] as? String else {{ return }}

        if type == "pointer" {{
            let action = (msg["action"] as? String) ?? "click"
            let x = CGFloat((msg["x"] as? Double) ?? 0)
            let y = CGFloat((msg["y"] as? Double) ?? 0)
            let pt = NSPoint(x: x, y: cachedLogicalHeight - y)
            let winNum = cachedWindowNumber
            let now = ProcessInfo.processInfo.systemUptime
            let mods = activeModifiers
            if action == "click" {{
                eventNumber += 1
                let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 1.0)
                eventNumber += 1
                let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now + 0.015, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 0.0)
                if let down {{ NSApp.postEvent(down, atStart: false) }}
                if let up {{ NSApp.postEvent(up, atStart: false) }}
            }} else if action == "down" {{
                eventNumber += 1
                if let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 1.0) {{
                    NSApp.postEvent(down, atStart: false)
                }}
            }} else if action == "drag" {{
                eventNumber += 1
                if let dr = NSEvent.mouseEvent(with: .leftMouseDragged, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 0, pressure: 1.0) {{
                    NSApp.postEvent(dr, atStart: false)
                }}
            }} else if action == "up" {{
                eventNumber += 1
                if let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 0.0) {{
                    NSApp.postEvent(up, atStart: false)
                }}
            }} else if action == "move" {{
                eventNumber += 1
                if let mv = NSEvent.mouseEvent(with: .mouseMoved, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 0, pressure: 0.0) {{
                    NSApp.postEvent(mv, atStart: false)
                }}
            }}
            DispatchQueue.main.async {{ self.wake(duration: 0.9) }}
            return
        }}

        DispatchQueue.main.async {{
            self.handleClientJsonOnMain(msg, type: type, from: conn)
        }}
    }}

    private func handleClientJsonOnMain(_ msg: [String: Any], type: String, from conn: NWConnection) {{
        switch type {{
        case "wheel":
            let x = CGFloat((msg["x"] as? Double) ?? Double(model.logicalWidth / 2))
            let y = CGFloat((msg["y"] as? Double) ?? Double(model.logicalHeight / 2))
            let dy = CGFloat((msg["deltaY"] as? Double) ?? 0)
            let dx = CGFloat((msg["deltaX"] as? Double) ?? 0)
            let pt = NSPoint(x: x, y: model.logicalHeight - y)
            let hit = hosting.hitTest(pt)
            if let sv = (hit as? NSScrollView) ?? hit?.enclosingScrollView,
               let doc = sv.documentView {{
                let clip = sv.contentView
                let cur = clip.bounds.origin
                let maxY = max(0, doc.frame.height - clip.bounds.height)
                let maxX = max(0, doc.frame.width - clip.bounds.width)
                let nextY = max(0, min(maxY, cur.y + dy))
                let nextX = max(0, min(maxX, cur.x + dx))
                clip.scroll(to: NSPoint(x: nextX, y: nextY))
                sv.reflectScrolledClipView(clip)
                rectsDirty = true
            }}
            wake(duration: 0.4)

        case "key":
            let action = (msg["action"] as? String) ?? "text"
            if action == "releaseModifiers" {{
                activeModifiers = []
                return
            }}
            let text = (msg["text"] as? String) ?? ""
            let now = ProcessInfo.processInfo.systemUptime
            if action == "text", !text.isEmpty {{
                if let tv = window.firstResponder as? NSTextView {{
                    tv.insertText(text, replacementRange: tv.selectedRange())
                }} else if let ev = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: activeModifiers, timestamp: now, windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: 0) {{
                    window.sendEvent(ev)
                }}
                wake(duration: 0.5)
            }} else if action == "backspace" {{
                if let tv = window.firstResponder as? NSTextView {{
                    tv.deleteBackward(nil)
                }} else if let ev = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: now, windowNumber: window.windowNumber, context: nil, characters: "\u{{7f}}", charactersIgnoringModifiers: "\u{{7f}}", isARepeat: false, keyCode: 51) {{
                    window.sendEvent(ev)
                }}
                wake(duration: 0.5)
            }} else if action == "enter" {{
                if let tv = window.firstResponder as? NSTextView {{
                    tv.insertNewline(nil)
                }}
                wake(duration: 0.5)
            }} else if action == "escape" {{
                window.makeFirstResponder(nil)
                wake(duration: 0.3)
            }}

        case "resize":
            let newW = max(120, min(2048, CGFloat((msg["width"] as? Double) ?? 393)))
            let newH = max(120, min(2048, CGFloat((msg["height"] as? Double) ?? 852)))
            let newScale = max(1.0, min(3.0, CGFloat((msg["scale"] as? Double) ?? 2.0)))
            applyResize(width: newW, height: newH, scale: newScale)

        case "colorScheme":
            let v = (msg["value"] as? String) ?? "dark"
            model.darkMode = (v != "light")
            sendImmediatePng = true
            wake(duration: 0.45, forceKey: true)

        case "component":
            if let name = msg["name"] as? String, components.contains(name) {{
                model.componentName = name
                rectsDirty = true
                sendImmediatePng = true
                for c in connections.values {{ sendHello(to: c) }}
                wake(duration: 0.45, forceKey: true)
            }}

        case "requestKeyframe":
            encoder.resetConfigFlag()
            sendImmediatePng = true
            wake(duration: 0.35, forceKey: true)

        default:
            break
        }}
    }}

    private func applyResize(width: CGFloat, height: CGFloat, scale: CGFloat) {{
        self.scale = scale
        model.logicalWidth = width
        model.logicalHeight = height
        cachedLogicalHeight = height
        let newPixelW = _dwClampEven(Int((width * scale).rounded()))
        let newPixelH = _dwClampEven(Int((height * scale).rounded()))
        hosting.frame = NSRect(x: 0, y: 0, width: width, height: height)
        window.setContentSize(NSSize(width: width, height: height))
        hosting.layoutSubtreeIfNeeded()
        if newPixelW != pixelW || newPixelH != pixelH {{
            pixelW = newPixelW
            pixelH = newPixelH
            pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
            encoder.invalidate()
            if let nextEnc = try? _DWH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60) {{
                encoder = nextEnc
                wireEncoderCallback()
            }}
        }}
        rectsDirty = true
        sendImmediatePng = true
        for conn in connections.values {{
            sendHello(to: conn)
        }}
        wake(duration: 0.5, forceKey: true)
    }}

    private func startLoop() {{
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) {{ [weak self] _ in
            self?.tick()
        }}
        RunLoop.main.add(timer!, forMode: .common)
    }}

    private func tick() {{
        guard !connections.isEmpty else {{ return }}
        let now = CFAbsoluteTimeGetCurrent()
        if isIdle && now > activeUntil {{
            return
        }}

        let scaleX = CGFloat(pixelW) / max(1, model.logicalWidth)
        let scaleY = CGFloat(pixelH) / max(1, model.logicalHeight)
        let capMs = _dwCaptureView(hosting, into: pb, scaleX: scaleX, scaleY: scaleY)
        totalCaptures += 1
        totalCaptureMs += capMs

        // PNG-first on initial connect / resize / theme switch -> instant 1-frame razor-sharp paint!
        if sendImmediatePng {{
            sendImmediatePng = false
            if let png = _dwEncodePng(pb) {{
                pngSeq &+= 1
                broadcastBinary(_dwPackLosslessPng(width: UInt16(pixelW), height: UInt16(pixelH), seq: pngSeq, png: png))
            }}
            if rectsDirty {{
                rectsDirty = false
                broadcastText(rectsPayload())
            }}
        }}

        let h = _dwChecksum(pb)
        let changed = (h != lastFrameHash) || forceNextKey || trailingPFrames > 0

        if changed {{
            lastFrameHash = h
            stableTicks = 0
            let isKey = forceNextKey
            let ptsUs = UInt64((now - startTime) * 1_000_000.0)
            encoder.encode(pixelBuffer: pb, ptsUs: ptsUs, forceKey: isKey)
            forceNextKey = false
            if isKey {{
                trailingPFrames = 2
            }} else if trailingPFrames > 0 {{
                trailingPFrames -= 1
            }}
            if rectsDirty {{
                rectsDirty = false
                broadcastText(rectsPayload())
            }}
        }} else {{
            stableTicks += 1
            if now > activeUntil && stableTicks >= 8 {{
                if let png = _dwEncodePng(pb) {{
                    pngSeq &+= 1
                    broadcastBinary(_dwPackLosslessPng(width: UInt16(pixelW), height: UInt16(pixelH), seq: pngSeq, png: png))
                }}
                if rectsDirty {{
                    rectsDirty = false
                    broadcastText(rectsPayload())
                }}
                isIdle = true
                pushStats()
                return
            }}
        }}

        if now - lastStatsPush > 0.3 {{
            lastStatsPush = now
            pushStats()
        }}
    }}
}}

@main
struct _DWStreamRunnerMain {{
    static func main() {{
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let portArg: UInt16 = CommandLine.arguments.count > 1 ? (UInt16(CommandLine.arguments[1]) ?? 0) : 0
        do {{
            let server = try _DWStreamRunnerServer(port: portArg)
            withExtendedLifetime(server) {{
                app.run()
            }}
        }} catch {{
            fputs("Runner startup error: \(error)\n", stderr)
            exit(1)
        }}
    }}
}}
"#
    )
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
        // Hidden swift files must be ignored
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
        assert!(harness.contains("kVTProfileLevel_H264_Baseline_AutoLevel"));
        assert!(harness.contains("NSApp.postEvent"));
    }
}


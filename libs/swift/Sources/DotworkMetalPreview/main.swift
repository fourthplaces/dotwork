import CoreGraphics
import DotworkPlayer
import Foundation
import ImageIO
import UniformTypeIdentifiers

#if os(macOS)
import AppKit
import SwiftUI
#endif

struct PreviewArgs {
    var bundlePath: String?
    var outPath: String?
    var wsURL: String?
    var sceneName: String?
    var storyboard: Double?
    var width: Int?
    var height: Int?
    var frames: Int = 1
    var headless: Bool = false

    var resolvedHeadlessWidth: Int { width ?? 512 }
    var resolvedHeadlessHeight: Int { height ?? 512 }
    var resolvedWindowWidth: Int { width ?? 1200 }
    var resolvedWindowHeight: Int { height ?? 760 }

    static func parse(_ argv: [String]) -> PreviewArgs {
        var args = PreviewArgs()
        var i = 1
        while i < argv.count {
            let arg = argv[i]
            switch arg {
            case "--bundle":
                if i + 1 < argv.count { args.bundlePath = argv[i + 1]; i += 1 }
            case "--out":
                if i + 1 < argv.count { args.outPath = argv[i + 1]; i += 1 }
            case "--ws":
                if i + 1 < argv.count { args.wsURL = argv[i + 1]; i += 1 }
            case "--scene":
                if i + 1 < argv.count { args.sceneName = argv[i + 1]; i += 1 }
            case "--storyboard":
                if i + 1 < argv.count, let v = Double(argv[i + 1]) { args.storyboard = v; i += 1 }
            case "--width":
                if i + 1 < argv.count, let v = Int(argv[i + 1]) { args.width = max(1, v); i += 1 }
            case "--height":
                if i + 1 < argv.count, let v = Int(argv[i + 1]) { args.height = max(1, v); i += 1 }
            case "--frames":
                if i + 1 < argv.count, let v = Int(argv[i + 1]) { args.frames = max(1, v); i += 1 }
            case "--headless":
                args.headless = true
            default:
                if !arg.hasPrefix("-"), args.bundlePath == nil {
                    args.bundlePath = arg
                }
            }
            i += 1
        }
        return args
    }
}

func makeCGImage(rgba8 pixels: [UInt8], width: Int, height: Int) throws -> CGImage {
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
    guard let provider = CGDataProvider(data: Data(pixels) as CFData),
          let image = CGImage(
              width: width,
              height: height,
              bitsPerComponent: 8,
              bitsPerPixel: 32,
              bytesPerRow: width * 4,
              space: colorSpace,
              bitmapInfo: CGBitmapInfo(rawValue: bitmapInfo),
              provider: provider,
              decode: nil,
              shouldInterpolate: false,
              intent: .defaultIntent
          ) else {
        throw DotworkError.render("Failed to build CGImage from RGBA8 Metal pixels.")
    }
    return image
}

func writePNG(_ image: CGImage, to url: URL) throws {
    guard let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
        throw DotworkError.render("Failed to create PNG destination at \(url.path).")
    }
    CGImageDestinationAddImage(dest, image, nil)
    guard CGImageDestinationFinalize(dest) else {
        throw DotworkError.render("Failed to finalize PNG at \(url.path).")
    }
}

func runHeadless(args: PreviewArgs) throws {
    guard let path = args.bundlePath else {
        throw DotworkError.render("Usage: dotwork-metal-preview --bundle <file.dotwork> [--headless --out <file.png>] [--width 512] [--height 512] [--frames 1]")
    }
    let width = args.resolvedHeadlessWidth
    let height = args.resolvedHeadlessHeight
    let bundleURL = URL(fileURLWithPath: path)
    let bundle = try DotworkBundle(url: bundleURL)

    let image: CGImage
    if bundle.kind == .brushwork, let spec = bundle.portableGpuSpec, let bookData = bundle.brushworkBookJSON {
        let renderer = try DotworkPortableGpuRenderer(passes: spec.passes)
        let engine = try DotworkBrushworkMetalEngine(bookData: bookData, maxInstances: spec.maxInstances)
        let dt = 1.0 / 60.0
        var lastCount = 0
        var lastScene = ""
        let pixels = try renderer.renderOffscreenRGBA8(
            width: width,
            height: height,
            frames: args.frames
        ) { frameIdx in
            let simTime = Double(frameIdx) * dt
            let out = engine.step(
                time: simTime,
                dt: dt,
                width: Double(width),
                height: Double(height),
                sceneId: args.sceneName,
                storyboard: args.storyboard
            )
            lastCount = out.instanceCount
            lastScene = out.sceneName
            var frameU: [Float] = [Float(width), Float(height), Float(simTime), Float(dt)]
            let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
            return (frameData, out.paramsUniforms, out.instanceBytes, out.instanceCount)
        }
        print("native metal brushwork: scene=\"\(lastScene)\", brushstrokes=\(lastCount)")
        image = try makeCGImage(rgba8: pixels, width: width, height: height)
    } else if bundle.kind == .portableGpu, let spec = bundle.portableGpuSpec {
        let renderer = try DotworkPortableGpuRenderer(passes: spec.passes)
        let scriptHost = try DotworkGpuScriptHost(
            scriptSource: spec.scriptSource,
            maxInstances: spec.maxInstances,
            strideBytes: spec.strideBytes,
            fixedStepSecs: spec.fixedStepSecs,
            seed: spec.seed
        )
        let pixels = try renderer.renderOffscreenRGBA8(
            width: width,
            height: height,
            frames: args.frames
        ) { _ in
            let step = scriptHost.stepSync(width: Double(width), height: Double(height))
            var frameU: [Float] = [
                Float(width),
                Float(height),
                Float(step?.time ?? 0),
                Float(spec.fixedStepSecs),
            ]
            let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
            let paramsData = (step?.uniforms ?? [Float](repeating: 0, count: 16)).withUnsafeBytes { Data($0) }
            return (frameData, paramsData, step?.instanceBytes, step?.instanceCount ?? 0)
        }
        image = try makeCGImage(rgba8: pixels, width: width, height: height)
    } else {
        let session = try DotworkSession(bundle: bundle)
        let renderer = try DotworkMetalRenderer(session: session)
        let dt = 1.0 / 60.0
        var rendered = try renderer.renderOffscreen(width: width, height: height, scale: 1.0)
        if args.frames > 1 {
            for _ in 1..<args.frames {
                session.advance(dt: dt)
                rendered = try renderer.renderOffscreen(width: width, height: height, scale: 1.0)
            }
        }
        image = rendered
    }

    if let outPath = args.outPath {
        try writePNG(image, to: URL(fileURLWithPath: outPath))
        print("rendered metal png: \(outPath) (\(image.width)x\(image.height), kind=\(bundle.kind.rawValue))")
    } else {
        print("rendered metal frame: \(image.width)x\(image.height) (kind=\(bundle.kind.rawValue), frames=\(args.frames))")
    }
}

#if os(macOS)
@MainActor
final class LiveReloadController: ObservableObject {
    @Published var reloadNonce: Int = 0
    private var wsTask: URLSessionWebSocketTask?

    func connect(wsURLString: String?) {
        guard let str = wsURLString, let url = URL(string: str) else { return }
        let task = URLSession.shared.webSocketTask(with: url)
        self.wsTask = task
        task.resume()
        receiveNext()
    }

    private func receiveNext() {
        wsTask?.receive { [weak self] result in
            guard let self else { return }
            if case let .success(msg) = result {
                let text: String?
                switch msg {
                case let .string(s): text = s
                case let .data(d): text = String(data: d, encoding: .utf8)
                @unknown default: text = nil
                }
                if let text, text.contains("engine_updated") || text.contains("session_updated") {
                    Task { @MainActor in
                        self.reloadNonce += 1
                    }
                }
                Task { @MainActor in
                    self.receiveNext()
                }
            }
        }
    }

    func disconnect() {
        wsTask?.cancel(with: .normalClosure, reason: nil)
        wsTask = nil
    }
}

private struct PreviewBundleMetadata {
    let kind: DotworkBundleKind
    let title: String
    let scenes: [String]
    let totalDots: Int

    static func load(url: URL) -> PreviewBundleMetadata {
        guard let bundle = try? DotworkBundle(url: url) else {
            return PreviewBundleMetadata(kind: .skin, title: url.lastPathComponent, scenes: [], totalDots: 0)
        }
        if bundle.kind == .brushwork {
            var scenes = bundle.brushworkInterface?.scenes.map(\.id) ?? []
            var dots = 0
            if let bookData = bundle.brushworkBookJSON,
               let eng = try? DotworkBrushworkMetalEngine(bookData: bookData) {
                if scenes.isEmpty { scenes = eng.sceneNames }
                dots = eng.totalPaintingDots
            }
            let title = bundle.brushworkInterface?.title ?? url.deletingPathExtension().lastPathComponent
            return PreviewBundleMetadata(kind: .brushwork, title: title, scenes: scenes, totalDots: dots)
        }
        return PreviewBundleMetadata(
            kind: bundle.kind,
            title: bundle.portableGpuSpec?.title ?? url.deletingPathExtension().lastPathComponent,
            scenes: [],
            totalDots: 0
        )
    }
}

private struct LivePreviewRootView: View {
    let url: URL
    let initialScene: String?
    let initialStoryboard: Double?
    let minWidth: CGFloat
    let minHeight: CGFloat
    @ObservedObject var reload: LiveReloadController

    @State private var metadata: PreviewBundleMetadata
    @State private var storyboard: Double
    @State private var playing: Bool = true
    @State private var showHUD: Bool = true
    @State private var scrollMonitor: Any?
    @State private var keyMonitor: Any?

    init(
        url: URL,
        initialScene: String?,
        initialStoryboard: Double?,
        minWidth: CGFloat,
        minHeight: CGFloat,
        reload: LiveReloadController
    ) {
        self.url = url
        self.initialScene = initialScene
        self.initialStoryboard = initialStoryboard
        self.minWidth = minWidth
        self.minHeight = minHeight
        self.reload = reload
        let meta = PreviewBundleMetadata.load(url: url)
        _metadata = State(initialValue: meta)
        let startSB: Double
        if let sb = initialStoryboard {
            startSB = min(1.0, max(0.0, sb))
        } else if let scene = initialScene,
                  let idx = meta.scenes.firstIndex(of: scene),
                  meta.scenes.count > 1 {
            startSB = Double(idx) / Double(meta.scenes.count - 1)
        } else {
            startSB = 0.0
        }
        _storyboard = State(initialValue: startSB)
    }

    private var activeSceneIndex: Int {
        guard metadata.scenes.count > 1 else { return 0 }
        return min(metadata.scenes.count - 1, max(0, Int((storyboard * Double(metadata.scenes.count - 1)).rounded())))
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            if metadata.kind == .brushwork {
                DotworkView(url: url)
                    .driver("storyboard", storyboard)
                    .playing(playing)
                    .id(reload.reloadNonce)
            } else {
                DotworkView(url: url)
                    .playing(playing)
                    .id(reload.reloadNonce)
            }

            if metadata.kind == .brushwork && !metadata.scenes.isEmpty {
                if showHUD {
                    brushworkControlBar
                        .padding(.horizontal, 18)
                        .padding(.bottom, 16)
                } else {
                    HStack {
                        Spacer()
                        Button {
                            withAnimation(.easeOut(duration: 0.18)) { showHUD = true }
                        } label: {
                            Text("Controls")
                                .font(.system(size: 11, weight: .semibold))
                                .padding(.horizontal, 12)
                                .padding(.vertical, 6)
                                .background(.ultraThinMaterial, in: Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(14)
                }
            }
        }
        .frame(minWidth: minWidth, minHeight: minHeight)
        .onChange(of: reload.reloadNonce) { _, _ in
            metadata = PreviewBundleMetadata.load(url: url)
        }
        .onAppear {
            guard metadata.kind == .brushwork else { return }
            scrollMonitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { event in
                let delta = Double(event.scrollingDeltaY)
                let scale = event.hasPreciseScrollingDeltas ? 0.00055 : 0.018
                storyboard = min(1.0, max(0.0, storyboard - delta * scale))
                return event
            }
            keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
                switch event.keyCode {
                case 49: // Space
                    playing.toggle()
                    return nil
                case 4: // H
                    showHUD.toggle()
                    return nil
                case 123: // Left arrow
                    stepScene(by: -1)
                    return nil
                case 124: // Right arrow
                    stepScene(by: 1)
                    return nil
                default:
                    return event
                }
            }
        }
        .onDisappear {
            if let m = scrollMonitor { NSEvent.removeMonitor(m); scrollMonitor = nil }
            if let m = keyMonitor { NSEvent.removeMonitor(m); keyMonitor = nil }
        }
    }

    private func stepScene(by delta: Int) {
        guard metadata.scenes.count > 1 else { return }
        let next = min(metadata.scenes.count - 1, max(0, activeSceneIndex + delta))
        withAnimation(.easeInOut(duration: 0.25)) {
            storyboard = Double(next) / Double(metadata.scenes.count - 1)
        }
    }

    private var brushworkControlBar: some View {
        VStack(spacing: 10) {
            HStack(spacing: 10) {
                Text(metadata.title)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.92))
                Text("METAL · RUST ENGINE")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.cyan.opacity(0.9))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(.white.opacity(0.08), in: Capsule())
                if metadata.totalDots > 0 {
                    Text("\(metadata.totalDots.formatted()) strokes")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(.white.opacity(0.62))
                }
                Spacer()
                Text("Swipe or drag to part paint · Scroll to scrub · Space to pause")
                    .font(.system(size: 11))
                    .foregroundStyle(.white.opacity(0.55))
                Button {
                    playing.toggle()
                } label: {
                    Image(systemName: playing ? "pause.fill" : "play.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.white)
                        .frame(width: 26, height: 24)
                        .background(.white.opacity(0.14), in: RoundedRectangle(cornerRadius: 7))
                }
                .buttonStyle(.plain)
                Button {
                    withAnimation(.easeOut(duration: 0.18)) { showHUD = false }
                } label: {
                    Image(systemName: "eye.slash")
                        .font(.system(size: 11))
                        .foregroundStyle(.white.opacity(0.8))
                        .frame(width: 26, height: 24)
                        .background(.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 7))
                }
                .buttonStyle(.plain)
            }

            HStack(spacing: 10) {
                Slider(value: $storyboard, in: 0.0...1.0)
                    .tint(.cyan)
                Text(String(format: "%.2f", storyboard))
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(.white.opacity(0.75))
                    .frame(width: 34, alignment: .trailing)
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(Array(metadata.scenes.enumerated()), id: \.offset) { idx, name in
                        let isActive = idx == activeSceneIndex
                        Button {
                            let target = metadata.scenes.count > 1 ? Double(idx) / Double(metadata.scenes.count - 1) : 0.0
                            withAnimation(.easeInOut(duration: 0.3)) {
                                storyboard = target
                            }
                        } label: {
                            Text("\(idx + 1). \(name)")
                                .font(.system(size: 11, weight: isActive ? .semibold : .medium))
                                .foregroundStyle(isActive ? Color.black : Color.white.opacity(0.84))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(
                                    isActive ? Color.white.opacity(0.92) : Color.white.opacity(0.10),
                                    in: Capsule()
                                )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(.ultraThinMaterial.opacity(0.92), in: RoundedRectangle(cornerRadius: 16))
        .overlay(
            RoundedRectangle(cornerRadius: 16)
                .stroke(.white.opacity(0.14), lineWidth: 1)
        )
        .shadow(color: .black.opacity(0.35), radius: 18, y: 8)
    }
}

@MainActor
final class PreviewAppDelegate: NSObject, NSApplicationDelegate {
    let args: PreviewArgs
    let reload = LiveReloadController()
    var window: NSWindow?

    init(args: PreviewArgs) {
        self.args = args
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let path = args.bundlePath else {
            NSApp.terminate(nil)
            return
        }
        let url = URL(fileURLWithPath: path)
        let winW = args.resolvedWindowWidth
        let winH = args.resolvedWindowHeight
        reload.connect(wsURLString: args.wsURL)
        let rootView = LivePreviewRootView(
            url: url,
            initialScene: args.sceneName,
            initialStoryboard: args.storyboard,
            minWidth: min(CGFloat(winW), 512),
            minHeight: min(CGFloat(winH), 384),
            reload: reload
        )
        let hosting = NSHostingController(rootView: rootView)
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: winW, height: winH),
            styleMask: [.titled, .closable, .resizable, .miniaturizable],
            backing: .buffered,
            defer: false
        )
        win.title = "Dotwork Metal Preview — \(url.lastPathComponent)"
        win.contentViewController = hosting
        win.center()
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        self.window = win
    }

    func applicationWillTerminate(_ notification: Notification) {
        reload.disconnect()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}
#endif

let parsed = PreviewArgs.parse(CommandLine.arguments)
do {
    if parsed.headless || parsed.outPath != nil {
        try runHeadless(args: parsed)
    } else {
        #if os(macOS)
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let delegate = PreviewAppDelegate(args: parsed)
        app.delegate = delegate
        app.run()
        #else
        try runHeadless(args: parsed)
        #endif
    }
} catch {
    fputs("dotwork-metal-preview error: \(error)\n", stderr)
    exit(1)
}

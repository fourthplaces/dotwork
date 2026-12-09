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
    var width: Int = 512
    var height: Int = 512
    var frames: Int = 1
    var headless: Bool = false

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
            width: args.width,
            height: args.height,
            frames: args.frames
        ) { frameIdx in
            let simTime = Double(frameIdx) * dt
            let out = engine.step(
                time: simTime,
                dt: dt,
                width: Double(args.width),
                height: Double(args.height),
                sceneId: args.sceneName,
                storyboard: args.storyboard
            )
            lastCount = out.instanceCount
            lastScene = out.sceneName
            var frameU: [Float] = [Float(args.width), Float(args.height), Float(simTime), Float(dt)]
            let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
            return (frameData, out.paramsUniforms, out.instanceBytes, out.instanceCount)
        }
        print("native metal brushwork: scene=\"\(lastScene)\", brushstrokes=\(lastCount)")
        image = try makeCGImage(rgba8: pixels, width: args.width, height: args.height)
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
            width: args.width,
            height: args.height,
            frames: args.frames
        ) { _ in
            let step = scriptHost.stepSync(width: Double(args.width), height: Double(args.height))
            var frameU: [Float] = [
                Float(args.width),
                Float(args.height),
                Float(step?.time ?? 0),
                Float(spec.fixedStepSecs),
            ]
            let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
            let paramsData = (step?.uniforms ?? [Float](repeating: 0, count: 16)).withUnsafeBytes { Data($0) }
            return (frameData, paramsData, step?.instanceBytes, step?.instanceCount ?? 0)
        }
        image = try makeCGImage(rgba8: pixels, width: args.width, height: args.height)
    } else {
        let session = try DotworkSession(bundle: bundle)
        let renderer = try DotworkMetalRenderer(session: session)
        let dt = 1.0 / 60.0
        var rendered = try renderer.renderOffscreen(width: args.width, height: args.height, scale: 1.0)
        if args.frames > 1 {
            for _ in 1..<args.frames {
                session.advance(dt: dt)
                rendered = try renderer.renderOffscreen(width: args.width, height: args.height, scale: 1.0)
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

private struct LivePreviewRootView: View {
    let url: URL
    let minWidth: CGFloat
    let minHeight: CGFloat
    @ObservedObject var reload: LiveReloadController

    var body: some View {
        DotworkView(url: url)
            .id(reload.reloadNonce)
            .frame(minWidth: minWidth, minHeight: minHeight)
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
        reload.connect(wsURLString: args.wsURL)
        let rootView = LivePreviewRootView(
            url: url,
            minWidth: CGFloat(args.width),
            minHeight: CGFloat(args.height),
            reload: reload
        )
        let hosting = NSHostingController(rootView: rootView)
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: args.width, height: args.height),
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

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
    let session = try DotworkSession(bundle: bundle)
    let renderer = try DotworkMetalRenderer(session: session)
    let dt = 1.0 / 60.0
    var image = try renderer.renderOffscreen(width: args.width, height: args.height, scale: 1.0)
    if args.frames > 1 {
        for _ in 1..<args.frames {
            session.advance(dt: dt)
            image = try renderer.renderOffscreen(width: args.width, height: args.height, scale: 1.0)
        }
    }
    if let outPath = args.outPath {
        try writePNG(image, to: URL(fileURLWithPath: outPath))
        print("rendered metal png: \(outPath) (\(image.width)x\(image.height))")
    } else {
        print("rendered metal frame: \(image.width)x\(image.height) (frames=\(args.frames))")
    }
}

#if os(macOS)
@MainActor
final class PreviewAppDelegate: NSObject, NSApplicationDelegate {
    let args: PreviewArgs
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
        let rootView = DotworkView(url: url)
            .frame(minWidth: CGFloat(args.width), minHeight: CGFloat(args.height))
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

#if os(macOS)
import AppKit
#endif
import CoreGraphics
import DotworkPlayer
import Foundation
import ImageIO
import SwiftUI
import SwiftUIArcadeLib
import UniformTypeIdentifiers

struct DemoCLIArgs {
    var snapshotPath: String?
    var bundlePath: String?
    var width: Double = 1120
    var height: Double = 700
    var mission: ArcadeMission = .dreadnought

    static func parse(_ argv: [String]) -> DemoCLIArgs {
        var args = DemoCLIArgs()
        var i = 1
        while i < argv.count {
            switch argv[i] {
            case "--snapshot":
                if i + 1 < argv.count { args.snapshotPath = argv[i + 1]; i += 1 }
            case "--bundle":
                if i + 1 < argv.count { args.bundlePath = argv[i + 1]; i += 1 }
            case "--width":
                if i + 1 < argv.count, let v = Double(argv[i + 1]) { args.width = max(480, v); i += 1 }
            case "--height":
                if i + 1 < argv.count, let v = Double(argv[i + 1]) { args.height = max(360, v); i += 1 }
            case "--mission":
                if i + 1 < argv.count {
                    let raw = argv[i + 1].lowercased()
                    if raw == "nebula" { args.mission = .nebula }
                    else if raw == "asteroids" { args.mission = .asteroids }
                    else { args.mission = .dreadnought }
                    i += 1
                }
            default:
                break
            }
            i += 1
        }
        return args
    }
}

@MainActor
func writePNG(_ image: CGImage, to path: String) throws {
    let url = URL(fileURLWithPath: path)
    try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    guard let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
        throw NSError(domain: "SwiftUIArcadeDemo", code: 1, userInfo: [NSLocalizedDescriptionKey: "Failed to create PNG destination"])
    }
    CGImageDestinationAddImage(dest, image, nil)
    guard CGImageDestinationFinalize(dest) else {
        throw NSError(domain: "SwiftUIArcadeDemo", code: 2, userInfo: [NSLocalizedDescriptionKey: "Failed to write PNG"])
    }
}

@MainActor
func runApp() {
    let args = DemoCLIArgs.parse(CommandLine.arguments)
    let controller = ArcadeController()
    controller.selectMission(args.mission)

    let loadedBundleURL = args.bundlePath.map { URL(fileURLWithPath: $0) }

    if let snapshotPath = args.snapshotPath {
        // Advance a few frames + fire a volley so the rendered screenshot shows live action!
        controller.fireVolley()
        for _ in 0..<14 {
            controller.step(dt: 1.0 / 60.0)
        }
        let view = ArcadeRootView(controller: controller, metalBundleURL: nil, animateLive: false)
            .frame(width: args.width, height: args.height)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 2.0
        guard let cgImage = renderer.cgImage else {
            fputs("Error: ImageRenderer returned nil CGImage\n", stderr)
            exit(1)
        }
        do {
            try writePNG(cgImage, to: snapshotPath)
            print("Rendered native SwiftUI snapshot (\(cgImage.width)x\(cgImage.height)) to \(snapshotPath)")
            exit(0)
        } catch {
            fputs("Error writing snapshot: \(error)\n", stderr)
            exit(1)
        }
    }

    #if os(macOS)
    // Launch real interactive macOS native SwiftUI window
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let rootView = ArcadeRootView(controller: controller, metalBundleURL: loadedBundleURL, animateLive: true)
    let hosting = NSHostingView(rootView: rootView)
    let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: args.width, height: args.height),
        styleMask: [.titled, .closable, .miniaturizable, .resizable],
        backing: .buffered,
        defer: false
    )
    window.title = "Star Drifter — Native SwiftUI 6 (Compiled from Paperclip .pc)"
    window.center()
    window.contentView = hosting
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    app.run()
    #else
    print("SwiftUIArcadeDemo CLI requires macOS; embed ArcadeRootView directly in your iOS SwiftUI App.")
    #endif
}

MainActor.assumeIsolated {
    runApp()
}

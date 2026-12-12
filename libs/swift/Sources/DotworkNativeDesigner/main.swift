import DotworkDesigner
import DotworkDesignerWebSurface
import DotworkPlayer
import Foundation

#if os(macOS)
import AppKit
import SwiftUI

private let demoBookJSON = """
{
  "palette": { "ground": "#0f1522" },
  "paintings": {
    "sky": {
      "width": 640, "height": 480,
      "palette": ["#162238", "#1f3252"],
      "x": [0, 210, 420, 640, 120, 520],
      "y": [40, 120, 100, 60, 280, 260],
      "c": [0, 1, 1, 0, 0, 1],
      "p": [0, 0, 0, 0, 0, 0],
      "a": [0, 0, 0, 0, 0, 0],
      "w": [180, 160, 170, 180, 190, 190],
      "rl": [24, 24, 24, 24, 24, 24]
    },
    "gull": {
      "width": 200, "height": 120,
      "palette": ["#f5f1e6", "#d8c8ad"],
      "parts": ["body", "wing"],
      "x": [65, 85, 100, 115, 135, 100, 100],
      "y": [56, 60, 62, 60, 56, 44, 76],
      "c": [0, 0, 0, 0, 0, 1, 1],
      "p": [1, 0, 0, 0, 1, 0, 0],
      "a": [14, 0, 0, 0, 166, 0, 0],
      "w": [42, 48, 52, 48, 42, 34, 34],
      "rl": [14, 16, 16, 16, 14, 12, 12]
    },
    "boat": {
      "width": 220, "height": 140,
      "palette": ["#e6a56c", "#f3ede2"],
      "x": [80, 100, 120, 140, 110, 110],
      "y": [95, 98, 98, 95, 62, 42],
      "c": [0, 0, 0, 0, 1, 1],
      "p": [0, 0, 0, 0, 0, 0],
      "a": [0, 0, 0, 0, 90, 90],
      "w": [44, 52, 52, 44, 36, 26],
      "rl": [14, 15, 15, 14, 16, 14]
    }
  },
  "entities": {
    "sky": {
      "brush": 0.9,
      "forms": { "main": { "painting": "sky" } }
    },
    "seagull": {
      "brush": 0.45,
      "forms": {
        "gliding": {
          "painting": "gull",
          "runs": { "by": [1.0, 0.0], "speed": 0.14, "round": true },
          "swing": [{ "part": "wing", "about": [0.0, 0.0], "angle": 0.28, "duration": 1.4, "phase": 0.0, "lag": 0.2 }]
        }
      }
    },
    "sailboat": {
      "brush": 0.55,
      "forms": {
        "drifting": {
          "painting": "boat",
          "runs": { "by": [-1.0, 0.0], "speed": 0.06, "round": true }
        }
      }
    }
  },
  "scenes": [
    {
      "name": "dusk",
      "ground": "#101829",
      "holds": {
        "sky": { "at": [0.0, 0.0], "size": 1.35, "depth": 0.9, "order": 0, "alpha": 1.0 },
        "sailboat": { "as": "drifting", "at": [0.18, 0.16], "size": 0.34, "depth": 0.2, "order": 1, "alpha": 1.0 },
        "seagull": { "as": "gliding", "at": [-0.12, -0.14], "size": 0.28, "depth": 0.1, "order": 2, "alpha": 1.0 }
      }
    },
    {
      "name": "dawn",
      "ground": "#20273a",
      "holds": {
        "sky": { "at": [0.0, 0.0], "size": 1.35, "depth": 0.9, "order": 0, "alpha": 0.85 },
        "sailboat": { "as": "drifting", "at": [-0.15, 0.18], "size": 0.38, "depth": 0.2, "order": 1, "alpha": 1.0 },
        "seagull": { "as": "gliding", "at": [0.10, -0.18], "size": 0.32, "depth": 0.1, "order": 2, "alpha": 1.0 }
      }
    }
  ]
}
"""

@MainActor
final class NativeDesignerAppDelegate: NSObject, NSApplicationDelegate {
    var window: NSWindow?
    var store: NativeStudioStore?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let args = Array(CommandLine.arguments.dropFirst())
        var argPath: String?
        var serverURL: URL?
        var projectPath: String?
        var i = 0
        while i < args.count {
            switch args[i] {
            case "--server":
                if i + 1 < args.count { serverURL = URL(string: args[i + 1]); i += 1 }
            case "--project":
                if i + 1 < args.count { projectPath = args[i + 1]; i += 1 }
            default:
                if !args[i].hasPrefix("-"), argPath == nil { argPath = args[i] }
            }
            i += 1
        }
        let title: String
        let bookData: Data
        var passes = DotworkBrushworkDefaultPasses.makePasses()

        if let argPath, let bundle = try? DotworkBundle(url: URL(fileURLWithPath: argPath)),
           let bData = bundle.brushworkBookJSON {
            title = URL(fileURLWithPath: argPath).deletingPathExtension().lastPathComponent
            bookData = bData
            if let spec = bundle.portableGpuSpec, !spec.passes.isEmpty {
                passes = spec.passes
            }
        } else if let projectPath {
            title = URL(fileURLWithPath: projectPath).deletingPathExtension().lastPathComponent
            bookData = Data(demoBookJSON.utf8)
        } else {
            title = "Brushwork Native Studio"
            bookData = Data(demoBookJSON.utf8)
        }

        do {
            let engine = try DotworkBrushworkMetalEngine(bookData: bookData, maxInstances: 32_768)
            let adapter = BrushworkAuthoringAdapter(engine: engine)
            let store = NativeStudioStore(title: title, adapter: adapter)
            self.store = store

            if let serverURL, let projectPath {
                store.dispatch(.connectToServer(serverURL: serverURL, projectPath: projectPath))
            }

            let rootView = DotworkDesignerView(
                store: store,
                passes: passes,
                htmlSurfaceBuilder: { ctx in
                    AnyView(
                        DotworkWebStageView(
                            url: ctx.url,
                            allowedOrigin: serverURL ?? ctx.url,
                            selectedVirtId: ctx.selectedVirtId,
                            zoom: ctx.zoom,
                            revision: ctx.revision,
                            onSelectVirtId: ctx.onSelectVirtId
                        )
                    )
                }
            )
            let win = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 1440, height: 900),
                styleMask: [.titled, .closable, .miniaturizable, .resizable],
                backing: .buffered,
                defer: false
            )
            win.title = "Dotwork — \(title) (Native Studio)"
            win.center()
            win.contentView = NSHostingView(rootView: rootView)
            win.makeKeyAndOrderFront(nil)
            win.orderFrontRegardless()
            self.window = win
            NSRunningApplication.current.activate(options: [.activateAllWindows])
            NSApp.activate(ignoringOtherApps: true)
        } catch {
            fputs("dotwork-native-designer error: \(error)\n", stderr)
            NSApp.terminate(nil)
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = NativeDesignerAppDelegate()
app.delegate = delegate
app.run()
#endif

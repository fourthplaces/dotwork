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
    /// Shared with `DotworkDesignerView` so menu commands and toolbar controls drive the same sheets / preview.
    let shell = NativeShellPresentation()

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
                shell: shell,
                htmlSurfaceBuilder: { ctx in
                    AnyView(
                        DotworkWebStageView(
                            url: ctx.url,
                            allowedOrigin: serverURL ?? ctx.url,
                            selectedVirtId: ctx.selectedVirtId,
                            zoom: ctx.zoom,
                            revision: ctx.revision,
                            input: ctx.input,
                            onSelectVirtId: ctx.onSelectVirtId
                        )
                    )
                }
            )
            let win = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 1440, height: 900),
                styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                backing: .buffered,
                defer: false
            )
            // Title stays set for accessibility, the Window menu, and Mission Control; it is only hidden visually.
            win.title = "Dotwork — \(title) (Native Studio)"
            // Chromeless look: the titlebar blends into the canvas while keeping traffic lights and native
            // titlebar drag / double-click zoom. Content stays in the safe area so controls never sit under
            // the traffic lights.
            win.titleVisibility = .hidden
            win.titlebarAppearsTransparent = true
            win.titlebarSeparatorStyle = .none
            win.backgroundColor = NSColor(ThemeValues.default.bgCanvas)
            win.center()
            win.contentView = NSHostingView(
                rootView: rootView.background(ThemeValues.default.bgCanvas.ignoresSafeArea())
            )
            win.makeKeyAndOrderFront(nil)
            win.orderFrontRegardless()
            self.window = win
            installKeyForwarding(window: win, store: store)
            NSRunningApplication.current.activate(options: [.activateAllWindows])
            NSApp.activate(ignoringOtherApps: true)
        } catch {
            fputs("dotwork-native-designer error: \(error)\n", stderr)
            NSApp.terminate(nil)
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    // MARK: Workspace key forwarding

    private var keyMonitor: Any?
    private var blurObserver: NSObjectProtocol?

    /// Forwards key down / up for the Studio window to the Rust workspace keymap. A key is consumed only
    /// when Rust reports `keyHandled`; everything else (typing, menu key equivalents, native field
    /// editing) continues through AppKit untouched. No shortcut policy lives in the host.
    private func installKeyForwarding(window: NSWindow, store: NativeStudioStore) {
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak window, weak store] event in
            guard let window, let store, event.window === window, window.isKeyWindow else { return event }
            let input = DesignerKeyEventInput(event, isTyping: window.firstResponder is NSText)
            let forwarded: DesignerWorkspaceEvent = event.type == .keyDown
                ? .keyDown(event: input)
                : .keyUp(event: input)
            return store.dispatchWorkspaceKey(forwarded) ? nil : event
        }
        // Losing key status (window switch, app deactivation) releases held keys / temporary tools.
        blurObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didResignKeyNotification,
            object: window,
            queue: .main
        ) { [weak store] _ in
            MainActor.assumeIsolated {
                store?.dispatch(.workspace(.windowBlurred))
            }
        }
    }
}

private extension Array {
    subscript(safe index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}

// MARK: - NSEvent → DOM `KeyboardEvent` shape (`key` / `code`) for the Rust keymap

private extension DesignerKeyEventInput {
    init(_ event: NSEvent, isTyping: Bool) {
        let flags = event.modifierFlags
        self.init(
            key: WebKeyNames.key[event.keyCode] ?? event.charactersIgnoringModifiers ?? "",
            code: WebKeyNames.code[event.keyCode] ?? "",
            metaKey: flags.contains(.command),
            ctrlKey: flags.contains(.control),
            altKey: flags.contains(.option),
            shiftKey: flags.contains(.shift),
            repeat: event.isARepeat,
            isTyping: isTyping
        )
    }
}

/// macOS virtual key codes (ANSI layout) → DOM `KeyboardEvent.key` (named keys) / `.code` (physical).
private enum WebKeyNames {
    static let key: [UInt16: String] = [
        36: "Enter", 76: "Enter", 48: "Tab", 49: " ", 51: "Backspace", 53: "Escape", 117: "Delete",
        123: "ArrowLeft", 124: "ArrowRight", 125: "ArrowDown", 126: "ArrowUp",
        115: "Home", 119: "End", 116: "PageUp", 121: "PageDown",
    ]

    static let code: [UInt16: String] = [
        0: "KeyA", 11: "KeyB", 8: "KeyC", 2: "KeyD", 14: "KeyE", 3: "KeyF", 5: "KeyG", 4: "KeyH",
        34: "KeyI", 38: "KeyJ", 40: "KeyK", 37: "KeyL", 46: "KeyM", 45: "KeyN", 31: "KeyO", 35: "KeyP",
        12: "KeyQ", 15: "KeyR", 1: "KeyS", 17: "KeyT", 32: "KeyU", 9: "KeyV", 13: "KeyW", 7: "KeyX",
        16: "KeyY", 6: "KeyZ",
        29: "Digit0", 18: "Digit1", 19: "Digit2", 20: "Digit3", 21: "Digit4", 23: "Digit5",
        22: "Digit6", 26: "Digit7", 28: "Digit8", 25: "Digit9",
        24: "Equal", 27: "Minus", 33: "BracketLeft", 30: "BracketRight", 39: "Quote", 41: "Semicolon",
        42: "Backslash", 43: "Comma", 44: "Slash", 47: "Period", 50: "Backquote",
        36: "Enter", 76: "NumpadEnter", 48: "Tab", 49: "Space", 51: "Backspace", 53: "Escape",
        117: "Delete", 123: "ArrowLeft", 124: "ArrowRight", 125: "ArrowDown", 126: "ArrowUp",
        115: "Home", 119: "End", 116: "PageUp", 121: "PageDown",
    ]
}

// MARK: - Main menu (standard AppKit items + Studio commands routed through `store.dispatch`)

extension NativeDesignerAppDelegate: NSMenuItemValidation {
    /// Focused native text editor (field editor / text view), if any. While text is being edited, undo /
    /// redo belong exclusively to its own stack and never reach the server.
    private var focusedText: NSText? {
        NSApp.keyWindow?.firstResponder as? NSText
    }

    @objc func designerUndo(_ sender: Any?) {
        if let text = focusedText {
            if let um = text.undoManager, um.canUndo { um.undo() }
        } else {
            store?.dispatch(.workspace(.undoRequested))
        }
    }

    @objc func designerRedo(_ sender: Any?) {
        if let text = focusedText {
            if let um = text.undoManager, um.canRedo { um.redo() }
        } else {
            store?.dispatch(.workspace(.redoRequested))
        }
    }

    @objc func toggleLeftPanel(_ sender: Any?) { store?.dispatch(.toggleLeftPanel) }
    @objc func toggleRightPanel(_ sender: Any?) { store?.dispatch(.toggleRightPanel) }
    @objc func toggleQuickFind(_ sender: Any?) { store?.dispatch(.toggleQuickFind) }
    @objc func togglePlayback(_ sender: Any?) { store?.dispatch(.togglePlayback) }
    @objc func zoomStageIn(_ sender: Any?) {
        store?.dispatch(.workspace(.stageZoomStepped(direction: .in, anchor: nil)))
    }
    @objc func zoomStageOut(_ sender: Any?) {
        store?.dispatch(.workspace(.stageZoomStepped(direction: .out, anchor: nil)))
    }
    @objc func zoomStageReset(_ sender: Any?) { store?.dispatch(.workspace(.stageZoomReset)) }
    @objc func openProjectPanel(_ sender: Any?) { shell.projectPanelOpen = true }
    @objc func toggleShortcuts(_ sender: Any?) { shell.shortcutsOpen.toggle() }
    @objc func selectPreviewDevice(_ sender: NSMenuItem) {
        if let device = NativePreviewDevice.allCases[safe: sender.tag] { shell.device = device }
    }
    @objc func togglePreviewInteract(_ sender: Any?) {
        shell.mode = shell.mode == .interact ? .design : .interact
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        guard let state = store?.state else { return false }
        switch item.action {
        case #selector(designerUndo(_:)):
            if let text = focusedText { return text.undoManager?.canUndo == true }
            return state.workspace.canUndo
        case #selector(designerRedo(_:)):
            if let text = focusedText { return text.undoManager?.canRedo == true }
            return state.workspace.canRedo
        case #selector(toggleLeftPanel(_:)):
            item.state = state.leftPanelOpen ? .on : .off
        case #selector(toggleRightPanel(_:)):
            item.state = state.rightPanelOpen ? .on : .off
        case #selector(toggleQuickFind(_:)):
            item.state = state.quickFindOpen ? .on : .off
        case #selector(togglePlayback(_:)):
            item.title = state.playing ? "Pause" : "Play"
            return state.activeSurfaceKind == .brushworkMetal
        case #selector(toggleShortcuts(_:)):
            item.state = shell.shortcutsOpen ? .on : .off
        case #selector(selectPreviewDevice(_:)):
            item.state = NativePreviewDevice.allCases[safe: item.tag] == shell.device ? .on : .off
        case #selector(togglePreviewInteract(_:)):
            item.state = shell.mode == .interact ? .on : .off
        default:
            break
        }
        return true
    }
}

@MainActor
private func makeMainMenu(delegate: NativeDesignerAppDelegate) -> NSMenu {
    let appName = Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String ?? "Dotwork Designer"

    func item(_ title: String, _ action: Selector?, _ key: String = "",
              _ mods: NSEvent.ModifierFlags = .command, target: AnyObject? = nil) -> NSMenuItem {
        let it = NSMenuItem(title: title, action: action, keyEquivalent: key)
        it.keyEquivalentModifierMask = mods
        it.target = target
        return it
    }
    func menu(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
        let sub = NSMenu(title: title)
        for it in items { sub.addItem(it) }
        let root = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        root.submenu = sub
        return root
    }

    let windowMenu = menu("Window", [
        item("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"),
        item("Zoom", #selector(NSWindow.performZoom(_:))),
        .separator(),
        item("Bring All to Front", #selector(NSApplication.arrangeInFront(_:))),
    ])
    NSApp.windowsMenu = windowMenu.submenu

    let main = NSMenu()
    [
        menu(appName, [
            item("About \(appName)", #selector(NSApplication.orderFrontStandardAboutPanel(_:))),
            .separator(),
            item("Hide \(appName)", #selector(NSApplication.hide(_:)), "h"),
            item("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
            item("Show All", #selector(NSApplication.unhideAllApplications(_:))),
            .separator(),
            item("Quit \(appName)", #selector(NSApplication.terminate(_:)), "q"),
        ]),
        menu("File", [
            item("Project…", #selector(NativeDesignerAppDelegate.openProjectPanel(_:)), "o", [.command, .shift], target: delegate),
            .separator(),
            item("Close Window", #selector(NSWindow.performClose(_:)), "w"),
        ]),
        menu("Edit", [
            item("Undo", #selector(NativeDesignerAppDelegate.designerUndo(_:)), "z", target: delegate),
            item("Redo", #selector(NativeDesignerAppDelegate.designerRedo(_:)), "z", [.command, .shift], target: delegate),
            .separator(),
            item("Cut", #selector(NSText.cut(_:)), "x"),
            item("Copy", #selector(NSText.copy(_:)), "c"),
            item("Paste", #selector(NSText.paste(_:)), "v"),
            item("Delete", #selector(NSText.delete(_:))),
            item("Select All", #selector(NSText.selectAll(_:)), "a"),
        ]),
        menu("View", [
            item("Layers Panel", #selector(NativeDesignerAppDelegate.toggleLeftPanel(_:)), "[", target: delegate),
            item("Inspector Panel", #selector(NativeDesignerAppDelegate.toggleRightPanel(_:)), "]", target: delegate),
            item("Quick Find", #selector(NativeDesignerAppDelegate.toggleQuickFind(_:)), "/", target: delegate),
            {
                // ⌘K alias: hidden, key equivalent still live.
                let alias = item("Quick Find", #selector(NativeDesignerAppDelegate.toggleQuickFind(_:)), "k", target: delegate)
                alias.isHidden = true
                alias.allowsKeyEquivalentWhenHidden = true
                return alias
            }(),
            item("Keyboard Shortcuts", #selector(NativeDesignerAppDelegate.toggleShortcuts(_:)), "?", target: delegate),
            .separator(),
            menu("Preview", NativePreviewDevice.allCases.enumerated().map { index, device in
                let it = item(device.title, #selector(NativeDesignerAppDelegate.selectPreviewDevice(_:)),
                              "\(index + 1)", [.command, .option], target: delegate)
                it.tag = index
                return it
            } + [
                .separator(),
                item("Interact", #selector(NativeDesignerAppDelegate.togglePreviewInteract(_:)), "i", [.command, .option], target: delegate),
            ]),
            .separator(),
            item("Zoom In", #selector(NativeDesignerAppDelegate.zoomStageIn(_:)), "=", target: delegate),
            item("Zoom Out", #selector(NativeDesignerAppDelegate.zoomStageOut(_:)), "-", target: delegate),
            item("Actual Size", #selector(NativeDesignerAppDelegate.zoomStageReset(_:)), "0", target: delegate),
            .separator(),
            item("Play", #selector(NativeDesignerAppDelegate.togglePlayback(_:)), target: delegate),
            .separator(),
            item("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]),
        ]),
        windowMenu,
    ].forEach { main.addItem($0) }
    return main
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = NativeDesignerAppDelegate()
app.delegate = delegate
app.mainMenu = makeMainMenu(delegate: delegate)
app.run()
#endif

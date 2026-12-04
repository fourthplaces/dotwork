import AppKit
import SwiftUI
import LayerThingEngine

/// What LayerThing ▸ Settings… keeps, in the app's defaults. Headless test runs read the same values and
/// never write them.
enum AppSettings {
    enum Key {
        static let newCanvasSize = "LTNewCanvasSize"
        static let boardsAsTabs = "LTBoardsAsTabs"
        static let liveWebCanvases = "LTLiveWebCanvases"
    }

    static let liveWebRange = 4...24

    /// The size of a new canvas whose look names none.
    static func newCanvasSize(_ defaults: UserDefaults = .standard) -> SizePreset {
        defaults.string(forKey: Key.newCanvasSize).flatMap(SizePreset.named) ?? SizePreset.named("1:1")!
    }

    /// Boards open as tabs of one window (the default), or each in its own window.
    static func boardsAsTabs(_ defaults: UserDefaults = .standard) -> Bool {
        defaults.object(forKey: Key.boardsAsTabs) as? Bool ?? true
    }

    /// How many web canvases keep a live web view at once. The rest show their last picture.
    static func liveWebCanvases(_ defaults: UserDefaults = .standard) -> Int {
        let stored = defaults.integer(forKey: Key.liveWebCanvases)
        return stored == 0 ? FreezePolicy.webCap : min(max(stored, liveWebRange.lowerBound), liveWebRange.upperBound)
    }

    /// The `mcpServers` entry that points Claude at this build's `layerthing` tool, as JSON text.
    static func mcpConfig(cli: String) -> String {
        """
        {
          "mcpServers": {
            "layerthing": {
              "command": "\(cli)",
              "args": ["mcp"]
            }
          }
        }
        """
    }

    /// The release `layerthing` tool beside this build's source, when the build has one.
    static var cliPath: String? {
        guard let path = AppDelegate.sourceRoot?.appendingPathComponent("designers/layerthing-macos/Engine/.build/release/layerthing").path,
              FileManager.default.isExecutableFile(atPath: path) else { return nil }
        return path
    }
}

/// The Settings window: one pane, three groups.
struct SettingsPane: View {
    @AppStorage(AppSettings.Key.newCanvasSize) private var newCanvasSize = "1:1"
    @AppStorage(AppSettings.Key.boardsAsTabs) private var boardsAsTabs = true
    @AppStorage(AppSettings.Key.liveWebCanvases) private var liveWebCanvases = FreezePolicy.webCap
    @State private var socketProblem = AppDelegate.shared?.socketProblem
    @State private var copied = false

    var body: some View {
        Form {
            Section("Boards") {
                Picker("Open boards in", selection: $boardsAsTabs) {
                    Text("Tabs").tag(true)
                    Text("Separate windows").tag(false)
                }
                Picker("New canvas size", selection: $newCanvasSize) {
                    ForEach(SizePreset.all) { preset in
                        Text("\(preset.label)  \(Int(preset.width)) × \(Int(preset.height))").tag(preset.id)
                    }
                }
                .help("Used when a look names no size of its own")
            }
            Section {
                Stepper(value: $liveWebCanvases, in: AppSettings.liveWebRange) {
                    LabeledContent("Live web canvases", value: "\(liveWebCanvases)")
                }
            } header: {
                Text("Performance")
            } footer: {
                Text("Web canvases past this number show their last picture until you look at them. Each live one uses about 48 MB.")
            }
            Section("Claude") {
                LabeledContent("Connection") {
                    Text(socketProblem ?? "Listening")
                        .foregroundStyle(socketProblem == nil ? .secondary : .primary)
                }
                LabeledContent("Socket") {
                    Text(AppDelegate.shared?.socketURL.path ?? "")
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                if let cli = AppSettings.cliPath {
                    LabeledContent("MCP config") {
                        Button(copied ? "Copied" : "Copy") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(AppSettings.mcpConfig(cli: cli), forType: .string)
                            copied = true
                        }
                        .help("Copy the mcpServers entry for Claude's .mcp.json")
                    }
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .fixedSize(horizontal: false, vertical: true)
        .onReceive(NotificationCenter.default.publisher(for: AppDelegate.socketStatusDidChange)) { _ in
            socketProblem = AppDelegate.shared?.socketProblem
        }
        .onChange(of: boardsAsTabs) { _, _ in BoardWindowController.applyTabbingSetting() }
    }
}

final class SettingsWindowController: NSWindowController {
    static let shared = SettingsWindowController()

    private init() {
        let host = NSHostingController(rootView: SettingsPane())
        let window = NSWindow(contentViewController: host)
        window.title = "Settings"
        window.styleMask = [.titled, .closable]
        window.tabbingMode = .disallowed
        window.setFrameAutosaveName("Settings")
        super.init(window: window)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func show() {
        if window?.isVisible != true { window?.center() }
        showWindow(nil)
        window?.makeKeyAndOrderFront(nil)
    }
}

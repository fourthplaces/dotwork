import DotworkDesigner
import DotworkDesignerWebSurface
import DotworkPlayer
import SwiftUI

/// iOS / iPadOS host for the real `DotworkDesignerView` (same store, reducer, and surfaces as
/// macOS `dotwork-native-designer`). This file only wires the store and adds a connection form;
/// all Studio layout lives in `DotworkDesigner`.
@main
struct DotworkDesignerApp: App {
    @AppStorage("dotwork.designer.serverURL") private var serverURL = "http://127.0.0.1:8651"
    @AppStorage("dotwork.designer.projectPath") private var projectPath = ""
    @State private var boot = DesignerBoot.make()

    var body: some Scene {
        WindowGroup {
            switch boot {
            case .success(let store):
                DesignerRoot(store: store, serverURL: $serverURL, projectPath: $projectPath)
            case .failure(let error):
                Text("Dotwork Designer failed to start: \(error.localizedDescription)")
                    .padding()
            }
        }
    }
}

// MARK: - Store bootstrap (side-effectful setup kept out of views)

@MainActor
enum DesignerBoot {
    /// Minimal starter Brushwork book so the Metal surface has something to edit before pairing.
    private static let starterBookJSON = """
    {
      "palette": { "ground": "#0f1522" },
      "paintings": {
        "sky": {
          "width": 640, "height": 480, "palette": ["#162238", "#1f3252"],
          "x": [0, 320, 640, 160, 480], "y": [60, 120, 60, 300, 300],
          "c": [0, 1, 0, 1, 0], "p": [0, 0, 0, 0, 0], "a": [0, 0, 0, 0, 0],
          "w": [180, 180, 180, 190, 190], "rl": [24, 24, 24, 24, 24]
        }
      },
      "entities": { "sky": { "brush": 0.9, "forms": { "main": { "painting": "sky" } } } },
      "scenes": [
        { "name": "main", "ground": "#101829",
          "holds": { "sky": { "at": [0.0, 0.0], "size": 1.35, "depth": 0.9, "order": 0, "alpha": 1.0 } } }
      ]
    }
    """

    static func make() -> Result<NativeStudioStore, Error> {
        Result {
            let engine = try DotworkBrushworkMetalEngine(bookData: Data(starterBookJSON.utf8), maxInstances: 32_768)
            return NativeStudioStore(title: "Dotwork Designer", adapter: BrushworkAuthoringAdapter(engine: engine))
        }
    }
}

// MARK: - Root: real Designer view + adaptive touch affordances

struct DesignerRoot: View {
    @ObservedObject var store: NativeStudioStore
    @Binding var serverURL: String
    @Binding var projectPath: String
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var showConnection = false

    var body: some View {
        let state = store.state
        DotworkDesignerView(store: store, htmlSurfaceBuilder: { ctx in
            AnyView(
                DotworkWebStageView(
                    url: ctx.url,
                    allowedOrigin: state.connectedServerURL ?? ctx.url,
                    selectedVirtId: ctx.selectedVirtId,
                    zoom: ctx.zoom,
                    revision: ctx.revision,
                    input: ctx.input,
                    onSelectVirtId: ctx.onSelectVirtId
                )
            )
        })
        // Pinch / pan are owned by the Designer stage viewport (one workspace commit per gesture).
        .overlay(alignment: .bottomTrailing) {
            ConnectionButton(status: state.serverStatus) { showConnection = true }
                .padding(16)
        }
        .sheet(isPresented: $showConnection) {
            ConnectionForm(
                serverURL: $serverURL,
                projectPath: $projectPath,
                status: state.serverStatus,
                onConnect: {
                    guard let url = URL(string: serverURL) else { return }
                    store.dispatch(.connectToServer(serverURL: url, projectPath: projectPath))
                },
                onDisconnect: { store.dispatch(.disconnectFromServer) }
            )
        }
        .onAppear { for event in compactLayoutEvents(store.state, sizeClass) { store.dispatch(event) } }
        .onChange(of: sizeClass) { newClass in
            for event in compactLayoutEvents(store.state, newClass) { store.dispatch(event) }
        }
    }
}

/// iPhone / compact iPad split view: start with floating panels closed so the stage stays usable.
func compactLayoutEvents(_ state: NativeStudioState, _ sizeClass: UserInterfaceSizeClass?) -> [NativeStudioEvent] {
    guard sizeClass == .compact else { return [] }
    var events: [NativeStudioEvent] = []
    if state.leftPanelOpen { events.append(.toggleLeftPanel) }
    if state.rightPanelOpen { events.append(.toggleRightPanel) }
    return events
}

extension NativeStudioState {
    var connectedServerURL: URL? {
        if case .connected(_, let url, _) = serverStatus { return url }
        return nil
    }
}

// MARK: - Pure connection views (state in, events out)

struct ConnectionButton: View {
    let status: DotworkServerConnectionStatus
    let onTap: () -> Void

    var body: some View {
        Button(action: onTap) {
            Image(systemName: "point.3.connected.trianglepath.dotted")
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(tint)
                .frame(width: 44, height: 44)
                .background(.ultraThinMaterial, in: Circle())
        }
        .accessibilityLabel("Project connection")
    }

    private var tint: Color {
        switch status {
        case .connected: return .green
        case .connecting: return .yellow
        case .failed: return .red
        case .offline: return .secondary
        }
    }
}

struct ConnectionForm: View {
    @Binding var serverURL: String
    @Binding var projectPath: String
    let status: DotworkServerConnectionStatus
    let onConnect: () -> Void
    let onDisconnect: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section("Dotwork server") {
                    TextField("http://127.0.0.1:8651", text: $serverURL)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    TextField("Project path on server", text: $projectPath)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Section("Status") { Text(statusText) }
                Section {
                    if case .offline = status {
                        Button("Connect", action: onConnect).disabled(URL(string: serverURL) == nil || projectPath.isEmpty)
                    } else if case .failed = status {
                        Button("Retry", action: onConnect)
                    } else {
                        Button("Disconnect", role: .destructive, action: onDisconnect)
                    }
                }
            }
            .navigationTitle("Project")
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
    }

    private var statusText: String {
        switch status {
        case .offline: return "Offline"
        case .connecting(let url): return "Connecting to \(url.absoluteString)…"
        case .connected(let sid, let url, let rev): return "Paired \(url.host ?? "") · session \(sid) · rev \(rev)"
        case .failed(let message): return "Failed: \(message)"
        }
    }
}

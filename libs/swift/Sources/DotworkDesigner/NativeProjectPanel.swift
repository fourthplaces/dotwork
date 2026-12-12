import SwiftUI

/// Wave 4/5 native Project screen: project switcher, tokens/components/assets, `.pc` creation,
/// `.dotwork` export, source preview, and the Exploration tab.
///
/// Pure SwiftUI: renders `NativeStudioState` + `NativeProjectService` published state. All I/O is
/// delegated to `NativeProjectService` (main-actor); switching projects dispatches
/// `.connectToServer(serverURL:projectPath:)` into the shared reducer.
struct NativeProjectPanel: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void
    let dismiss: @MainActor () -> Void

    @StateObject private var service = NativeProjectService()
    @State private var tab: Tab = .project
    @State private var newPcName: String = ""
    @State private var previewPath: String?

    enum Tab: String, CaseIterable, Identifiable {
        case project = "Project"
        case resources = "Resources"
        case source = "Source"
        case explore = "Explore"
        var id: String { rawValue }
    }

    init(
        state: NativeStudioState,
        dispatch: @escaping @MainActor (NativeStudioEvent) -> Void,
        dismiss: @escaping @MainActor () -> Void
    ) {
        self.state = state
        self.dispatch = dispatch
        self.dismiss = dismiss
    }

    private var handle: DotworkServerSessionHandle? { state.sessionHandle }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            KitTabBar(spread: .even, trailing: { EmptyView() }) {
                ForEach(Tab.allCases) { t in
                    Button { tab = t } label: {
                        KitTab(active: tab == t, grow: true, icon: { EmptyView() }) { Text(t.rawValue) }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(tab == t ? .isSelected : [])
                }
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    switch tab {
                    case .project: projectTab
                    case .resources: resourcesTab
                    case .source: sourceTab
                    case .explore:
                        NativeExplorationPanel(
                            handle: handle,
                            exploration: service.exploration,
                            status: service.explorationStatus,
                            lastStartAck: service.lastStartAck,
                            pollStatus: service.pollStatus,
                            onAppearResume: { h in service.resumePollingIfNeeded(handle: h) },
                            onDisappearStop: { service.stopPolling(reason: "Paused while hidden.") },
                            onDescribe: { h in Task { await service.describeExploration(handle: h) } },
                            onSelectTarget: { h, id in service.selectExplorationTarget(handle: h, targetId: id) },
                            onCount: { h, n in service.setExplorationCount(handle: h, count: n) },
                            onStart: { h, text in Task { await service.startExploration(handle: h, instruction: text) } },
                            onFocus: { h, id in service.focusCandidate(handle: h, candidateId: id) },
                            onPromote: { h in Task { await service.promoteFocused(handle: h) } }
                        )
                    }
                }
                .padding(16)
            }
        }
        .frame(minWidth: 380, idealWidth: 460, minHeight: 420, idealHeight: 620)
        .task(id: handle?.sessionId) {
            // Session changed (or first appear): never keep polling a previous session.
            service.stopPolling(reason: nil)
            await reload()
        }
        .onDisappear { service.stopPolling(reason: nil) }
        .fileExporter(
            isPresented: Binding(
                get: { service.pendingExport != nil },
                set: { if !$0 { service.pendingExport = nil } }
            ),
            document: service.pendingExport,
            contentType: NativeDotworkFileDocument.dotworkType,
            defaultFilename: service.pendingExportName
        ) { result in
            service.finishExport(result)
        }
    }

    // MARK: Header

    private var header: some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                KitText(role: .body, tone: .primary, weight: .semibold) {
                    Text(handle?.title ?? "No project")
                }
                KitText(role: .caption, tone: .muted) {
                    Text(handle.map { "\($0.target) · rev \($0.rev)" } ?? "Not connected to a Dotwork server")
                }
            }
            Spacer(minLength: 0)
            Button { dismiss() } label: {
                KitButton(tone: .ghost, size: .xs, icon: { EmptyView() }) { Text("Done") }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .keyboardShortcut(.cancelAction)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
    }

    private func reload() async {
        guard let handle else { return }
        await service.loadProjects(serverURL: handle.serverBaseURL)
        await service.loadResources(handle: handle)
    }

    // MARK: Project tab

    @ViewBuilder
    private var projectTab: some View {
        if let handle {
            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Projects") } },
                       actions: { smallButton("Refresh") { Task { await service.loadProjects(serverURL: handle.serverBaseURL) } } }) {
                NativeLoadStateView(state: service.projects) { resp in
                    if resp.projects.isEmpty {
                        muted("No projects in the server's allowed roots.")
                    } else {
                        ForEach(resp.projects) { p in
                            NativeProjectRow(
                                project: p,
                                isCurrent: p.path == handle.projectPath,
                                isOpen: resp.sessions.contains { $0.sourcePath == p.path }
                            ) {
                                dispatch(.connectToServer(serverURL: handle.serverBaseURL, projectPath: p.path))
                            }
                        }
                    }
                }
            }

            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("New Paperclip file") } },
                       actions: { EmptyView() }) {
                HStack(spacing: 8) {
                    TextField("Name", text: $newPcName)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { createPc(handle) }
                    smallButton("Create", tone: .accent) { createPc(handle) }
                        .disabled(newPcName.trimmingCharacters(in: .whitespaces).isEmpty || service.createState == .loading)
                }
                NativeLoadStateView(state: service.createState) { path in
                    KitText(role: .caption, tone: .live) { Text("Created \(path)") }
                }
            }

            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Export") } },
                       actions: { EmptyView() }) {
                HStack(spacing: 8) {
                    smallButton("Export .dotwork…", tone: .solid) {
                        Task { await service.exportDotwork(handle: handle) }
                    }
                    .disabled(service.exportState == .loading)
                    Spacer(minLength: 0)
                }
                NativeLoadStateView(state: service.exportState) { msg in
                    KitText(role: .caption, tone: .muted) { Text(msg) }
                }
            }
        } else {
            notConnected
        }
    }

    private func createPc(_ handle: DotworkServerSessionHandle) {
        let name = newPcName
        Task {
            await service.createPcFile(handle: handle, name: name)
            if case .loaded(let path) = service.createState {
                newPcName = ""
                previewPath = path
                await service.loadResources(handle: handle)
            }
        }
    }

    // MARK: Resources tab

    @ViewBuilder
    private var resourcesTab: some View {
        if handle != nil {
            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Tokens") } },
                       actions: { EmptyView() }) {
                NativeLoadStateView(state: service.interface) { iface in
                    if iface.tokens.isEmpty { muted("No tokens in \(iface.entry.isEmpty ? "entry" : iface.entry).") }
                    ForEach(iface.tokens) { t in
                        HStack(spacing: 8) {
                            KitText(role: .mono, tone: .primary) { Text(t.name) }
                            Spacer(minLength: 8)
                            KitText(role: .mono, tone: .muted) { Text(t.valueText).lineLimit(1) }
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Components") } },
                       actions: { EmptyView() }) {
                NativeLoadStateView(state: service.interface) { iface in
                    if iface.components.isEmpty { muted("No components.") }
                    ForEach(iface.components) { c in
                        Button {
                            previewPath = c.file
                            tab = .source
                        } label: {
                            HStack(spacing: 8) {
                                KitText(role: .body, tone: c.isPublic ? .primary : .muted) { Text(c.name) }
                                Spacer(minLength: 8)
                                KitText(role: .caption, tone: .faint) { Text("\(c.target) · \(c.file)").lineLimit(1) }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            KitSection(title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Assets") } },
                       actions: { EmptyView() }) {
                NativeLoadStateView(state: service.assets) { items in
                    if items.isEmpty { muted("No source assets.") }
                    ForEach(items) { a in
                        HStack(spacing: 8) {
                            KitText(role: .body, tone: .primary) { Text(a.filename).lineLimit(1) }
                            Spacer(minLength: 8)
                            KitText(role: .caption, tone: .muted) {
                                Text([a.role, a.mediaType, ByteCountFormatter.string(fromByteCount: Int64(a.bytesLen), countStyle: .file)]
                                    .compactMap { $0 }.joined(separator: " · "))
                            }
                        }
                    }
                }
            }
        } else {
            notConnected
        }
    }

    // MARK: Source tab

    @ViewBuilder
    private var sourceTab: some View {
        if let handle {
            let path = previewPath ?? handle.activePcPath
            if let path {
                HStack {
                    KitText(role: .mono, tone: .secondary) { Text(path) }
                    Spacer(minLength: 0)
                    smallButton("Reload") { Task { await service.loadSource(handle: handle, pcPath: path) } }
                }
                NativeLoadStateView(state: service.source) { text in
                    Text(text)
                        .font(.system(.footnote, design: .monospaced))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .task(id: path) { await service.loadSource(handle: handle, pcPath: path) }
            } else {
                muted("No active .pc file. Pick a component in Resources to preview its source.")
            }
        } else {
            notConnected
        }
    }

    // MARK: Helpers

    private var notConnected: some View {
        KitBanner(tone: .warn, icon: { EmptyView() }, action: { EmptyView() }) {
            Text("Connect to a Dotwork server project to browse projects, resources, and exploration.")
        }
    }

    private func muted(_ s: String) -> some View {
        KitText(role: .caption, tone: .muted) { Text(s) }
    }

    private func smallButton(_ title: String, tone: KitButtonTone = .subtle, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            KitButton(tone: tone, size: .xs, icon: { EmptyView() }) { Text(title) }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
    }
}

// MARK: - Subviews

struct NativeProjectRow: View {
    let project: NativeProjectListing
    let isCurrent: Bool
    let isOpen: Bool
    let onOpen: () -> Void

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    KitText(role: .body, tone: isCurrent ? .accent : .primary, weight: isCurrent ? .semibold : .regular) {
                        Text(project.title)
                    }
                    KitText(role: .caption, tone: .faint) { Text(project.path).lineLimit(1).truncationMode(.middle) }
                }
                Spacer(minLength: 8)
                KitBadge(icon: { EmptyView() }) { Text(project.kind) }
                if isOpen && !isCurrent {
                    KitText(role: .micro, tone: .live) { Text("open") }
                }
            }
            .padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(isCurrent)
        .accessibilityLabel("\(project.title), \(project.kind)\(isCurrent ? ", current" : "")")
    }
}

/// Renders a `NativeLoadState` uniformly (spinner / error / graceful unsupported).
struct NativeLoadStateView<Value: Equatable & Sendable, Content: View>: View {
    let state: NativeLoadState<Value>
    @ViewBuilder let content: (Value) -> Content

    var body: some View {
        switch state {
        case .idle:
            EmptyView()
        case .loading:
            ProgressView().controlSize(.small)
        case .loaded(let v):
            content(v)
        case .failed(let msg):
            KitText(role: .caption, tone: .warn) { Text(msg) }
        case .unsupported(let msg):
            KitText(role: .caption, tone: .faint) { Text(msg) }
        }
    }
}

import DotworkPlayer
import SwiftUI

/// Context passed to an isolated HTML surface provider (e.g. `DotworkDesignerWebSurface`).
public struct HtmlSurfaceContext {
    public let url: URL?
    public let selectedVirtId: String?
    public let zoom: Double
    public let revision: UInt64
    public let onSelectVirtId: @MainActor (String?, Bool) -> Void

    public init(
        url: URL?,
        selectedVirtId: String?,
        zoom: Double,
        revision: UInt64,
        onSelectVirtId: @escaping @MainActor (String?, Bool) -> Void
    ) {
        self.url = url
        self.selectedVirtId = selectedVirtId
        self.zoom = zoom
        self.revision = revision
        self.onSelectVirtId = onSelectVirtId
    }
}

/// Pure `UI = f(state)` native Apple SwiftUI Designer Shell (macOS & iOS, zero `WebKit`).
///
/// Architectural contract (mechanically enforced by Wall 15d):
/// - Tokens & chrome primitives (`ThemeTokens`, `KitPanel`, `KitBadge`, `KitKbd`, `KitDivider`,
///   `KitEmptyState`, `KitFloatingPill`) are compiled directly from Web Studio's real Paperclip
///   design system (`libs/ui/src/studio-ui.dotproj/pc/studio-workspace.pc`) via `pc-swift`.
/// - Supports the capability-negotiated Hybrid Stage:
///   - `html` -> isolated live Paperclip HTML canvas (`HtmlSurfaceContext`, zero duplicate web sidebars)
///   - `dotwork/brushwork` -> 120Hz `BrushworkMetalStageView` (Metal)
///   - `swiftui` -> native `PcSwiftUIStageView` (pure SwiftUI, zero WebKit)
/// - Zero references to `Metal`, `MetalKit`, `WebKit`, `BrushworkAuthoringAdapter`, or Rust FFI inside UI subviews.
public struct DotworkDesignerView: View {
    @ObservedObject private var store: NativeStudioStore
    private let passes: [DotworkPortablePassDescriptor]
    private let htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)?

    public init(
        store: NativeStudioStore,
        passes: [DotworkPortablePassDescriptor] = DotworkBrushworkDefaultPasses.makePasses(),
        htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)? = nil
    ) {
        self.store = store
        self.passes = passes
        self.htmlSurfaceBuilder = htmlSurfaceBuilder
    }

    public var body: some View {
        ZStack {
            // 1. Full-bleed interactive Stage (matches Web Studio's StudioWorkspace full-bleed canvas)
            DesignerHybridStage(
                store: store,
                passes: passes,
                htmlSurfaceBuilder: htmlSurfaceBuilder
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(ThemeTokens.bgCanvas)

            // 2. Floating Top-Center Mode Pill
            VStack {
                DesignerTopModePill(
                    state: store.state,
                    telemetry: store.overlayTelemetry,
                    dispatch: store.dispatch
                )
                .padding(.top, 12)
                Spacer()
            }

            // 3. Floating Left & Right Obsidian Panels (exact Web Studio spatial rhythm)
            HStack(alignment: .top, spacing: 0) {
                if store.state.leftPanelOpen {
                    DesignerLeftPanel(state: store.state, dispatch: store.dispatch)
                        .padding(.leading, 12)
                        .padding(.vertical, 12)
                }

                Spacer(minLength: 0)

                if store.state.rightPanelOpen {
                    DesignerInspectorPanel(state: store.state, dispatch: store.dispatch)
                        .padding(.trailing, 12)
                        .padding(.vertical, 12)
                }
            }

            // 4. Floating Bottom-Center Stage Dock (Zoom + Active Board / Telemetry)
            VStack {
                Spacer()
                DesignerBottomDock(
                    state: store.state,
                    telemetry: store.overlayTelemetry,
                    dispatch: store.dispatch
                )
                .padding(.bottom, 12)
            }

            // 5. Spotlight Quick Find Modal (⌘/)
            if store.state.quickFindOpen {
                DesignerQuickFindOverlay(state: store.state, dispatch: store.dispatch)
            }
        }
        .background(ThemeTokens.bgCanvas)
        .preferredColorScheme(.dark)
        #if os(macOS)
        .onExitCommand {
            store.dispatch(.escapePressed)
        }
        #endif
    }
}

// MARK: - Capability-Negotiated Hybrid Stage

private struct DesignerHybridStage: View {
    @ObservedObject var store: NativeStudioStore
    let passes: [DotworkPortablePassDescriptor]
    let htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)?

    var body: some View {
        switch store.state.activeSurfaceKind {
        case .brushworkMetal:
            BrushworkMetalStageView(store: store, passes: passes)
        case .paperclipSwiftUI:
            PcSwiftUIStageView(
                tree: store.state.pcTree ?? Self.defaultSwiftUIPreviewTree,
                selection: store.state.selection,
                committedParamsByEntity: store.state.committedParamsByEntity,
                activeEditEntityId: store.state.activeEditEntityId,
                livePreviewParams: store.state.activeEditEntityId != nil ? store.state.inspectedParams : nil,
                dispatch: store.dispatch
            )
        case .paperclipHTML:
            if let builder = htmlSurfaceBuilder {
                builder(HtmlSurfaceContext(
                    url: store.state.studioEmbedURL,
                    selectedVirtId: store.state.selection.entityId,
                    zoom: store.state.stageZoom,
                    revision: store.state.surfaceRevision,
                    onSelectVirtId: { virtId, additive in
                        store.dispatch(.layerSelected(entityId: virtId, mode: additive ? "toggle" : "replace"))
                    }
                ))
            } else {
                VStack {
                    KitEmptyState(
                        icon: {
                            Image(systemName: "globe")
                                .font(.system(size: 16))
                                .foregroundColor(ThemeTokens.inkMuted)
                        },
                        title: {
                            Text("HTML Surface Plugin Not Linked")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundColor(ThemeTokens.inkPrimary)
                        },
                        caption: {
                            Text("Link DotworkDesignerWebSurface and pass htmlSurfaceBuilder to edit HTML / CSS .pc documents natively.")
                                .font(.system(size: 11))
                                .foregroundColor(ThemeTokens.inkMuted)
                        },
                        action: { EmptyView() }
                    )
                    .frame(maxWidth: 360)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(ThemeTokens.bgCanvas)
            }
        }
    }

    private static let defaultSwiftUIPreviewTree = PcLayerTreeSnapshot(
        entry: "studio-workspace.pc",
        target: "swiftui",
        version: 1,
        nodes: [
            PcLayerNodeSnapshot(
                virtId: "swiftui::HeroCard",
                label: "HeroCard",
                kind: "component",
                tag: "VStack",
                styles: ["background": "#181d26", "padding": "20px", "border-radius": "14px", "gap": "10px", "width": "320px"],
                children: [
                    PcLayerNodeSnapshot(
                        virtId: "swiftui::HeroCard::Title",
                        label: "Title",
                        kind: "text",
                        tag: "Text",
                        textContent: "Native SwiftUI .pc Stage",
                        styles: ["color": "#eef2f6", "font-size": "16px", "font-weight": "700", "padding": "4px"]
                    ),
                    PcLayerNodeSnapshot(
                        virtId: "swiftui::HeroCard::Subtitle",
                        label: "Subtitle",
                        kind: "text",
                        tag: "Text",
                        textContent: "Click any layer to select via Rust dotwork-designer-core and scrub live overrides.",
                        styles: ["color": "#b8c2ce", "font-size": "12px", "padding": "4px"]
                    ),
                    PcLayerNodeSnapshot(
                        virtId: "swiftui::HeroCard::PrimaryCTA",
                        label: "PrimaryCTA",
                        kind: "text",
                        tag: "Text",
                        textContent: "Launch Native Preview",
                        styles: ["background": "#85aed1", "color": "#11151a", "font-size": "12px", "font-weight": "600", "padding": "10px", "border-radius": "8px"]
                    ),
                ]
            ),
        ]
    )
}

// MARK: - Paperclip-Backed Chrome Helpers

private struct StudioBadgePill: View {
    let label: String
    var tone: KitBadgeTone = .neutral

    var body: some View {
        KitBadge(
            tone: tone,
            icon: { EmptyView() },
            content: {
                Text(label)
                    .font(.system(size: 9, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 6)
            }
        )
        .clipShape(RoundedRectangle(cornerRadius: 4))
    }
}

private struct StudioKbdPill: View {
    let keys: String

    var body: some View {
        KitKbd {
            Text(keys)
                .font(.system(size: 10, weight: .medium, design: .monospaced))
                .padding(.horizontal, 5)
        }
        .overlay(RoundedRectangle(cornerRadius: 4).stroke(ThemeTokens.border, lineWidth: 1))
        .clipShape(RoundedRectangle(cornerRadius: 4))
    }
}

// MARK: - Floating Top-Center Mode Pill (Paperclip `KitFloatingPill`)

private struct DesignerTopModePill: View {
    let state: NativeStudioState
    @ObservedObject var telemetry: NativeStageOverlayTelemetry
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private var isServerConnected: Bool {
        if case .connected = state.serverStatus { return true }
        return false
    }

    var body: some View {
        KitFloatingPill {
            HStack(spacing: 8) {
                Button(action: { dispatch(.toggleLeftPanel) }) {
                    Image(systemName: "sidebar.left")
                        .font(.system(size: 12))
                        .foregroundColor(state.leftPanelOpen ? ThemeTokens.accent : ThemeTokens.inkMuted)
                        .frame(width: 24, height: 24)
                        .background(state.leftPanelOpen ? ThemeTokens.accentSoft : Color.clear)
                        .cornerRadius(6)
                }
                .buttonStyle(.plain)
                .keyboardShortcut("[", modifiers: .command)

                // Capability-negotiated stage surface switcher
                HStack(spacing: 2) {
                    ForEach(StageSurfaceKind.allCases, id: \.self) { kind in
                        let active = kind == state.activeSurfaceKind
                        Button(kind.displayBadge) {
                            dispatch(.surfaceKindSelected(kind))
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 10, weight: active ? .bold : .medium, design: .monospaced))
                        .foregroundColor(active ? ThemeTokens.inkPrimary : ThemeTokens.inkMuted)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(active ? ThemeTokens.accentSoft : Color.clear)
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .stroke(active ? ThemeTokens.accentBorder : Color.clear, lineWidth: 1)
                        )
                        .cornerRadius(6)
                    }
                }
                .padding(2)
                .background(ThemeTokens.bgWell)
                .cornerRadius(8)

                if state.activeSurfaceKind == .brushworkMetal && !state.scenes.isEmpty {
                    Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 18)
                    HStack(spacing: 2) {
                        ForEach(state.scenes, id: \.self) { scene in
                            let active = scene == state.activeSceneName
                            Button(scene) {
                                dispatch(.sceneSelected(scene))
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 11, weight: active ? .semibold : .regular))
                            .foregroundColor(active ? ThemeTokens.inkPrimary : ThemeTokens.inkMuted)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 4)
                            .background(active ? ThemeTokens.bgWellActive : Color.clear)
                            .cornerRadius(5)
                        }
                    }
                }

                Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 18)

                if isServerConnected {
                    StudioBadgePill(label: "PAIRED", tone: .live)

                    Button(action: { dispatch(.serverUndoRequested) }) {
                        Image(systemName: "arrow.uturn.backward")
                            .font(.system(size: 11))
                            .foregroundColor(ThemeTokens.inkSecondary)
                            .frame(width: 24, height: 24)
                            .background(ThemeTokens.bgWell)
                            .cornerRadius(6)
                    }
                    .buttonStyle(.plain)
                    .keyboardShortcut("z", modifiers: .command)

                    Button(action: { dispatch(.serverRedoRequested) }) {
                        Image(systemName: "arrow.uturn.forward")
                            .font(.system(size: 11))
                            .foregroundColor(ThemeTokens.inkSecondary)
                            .frame(width: 24, height: 24)
                            .background(ThemeTokens.bgWell)
                            .cornerRadius(6)
                    }
                    .buttonStyle(.plain)
                    .keyboardShortcut("z", modifiers: [.command, .shift])
                }

                if state.activeSurfaceKind == .brushworkMetal {
                    Button(action: { dispatch(.togglePlayback) }) {
                        Image(systemName: state.playing ? "pause.fill" : "play.fill")
                            .font(.system(size: 10))
                            .foregroundColor(ThemeTokens.inkPrimary)
                            .frame(width: 24, height: 24)
                            .background(ThemeTokens.bgWell)
                            .cornerRadius(6)
                    }
                    .buttonStyle(.plain)
                }

                Button(action: { dispatch(.toggleQuickFind) }) {
                    HStack(spacing: 5) {
                        Image(systemName: "magnifyingglass")
                            .font(.system(size: 10))
                        Text("Find")
                            .font(.system(size: 11, weight: .medium))
                        StudioKbdPill(keys: "⌘/")
                    }
                    .foregroundColor(ThemeTokens.inkPrimary)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(ThemeTokens.bgWell)
                    .overlay(RoundedRectangle(cornerRadius: 6).stroke(ThemeTokens.border, lineWidth: 1))
                    .cornerRadius(6)
                }
                .buttonStyle(.plain)
                .keyboardShortcut("/", modifiers: .command)

                Button(action: { dispatch(.toggleRightPanel) }) {
                    Image(systemName: "sidebar.right")
                        .font(.system(size: 12))
                        .foregroundColor(state.rightPanelOpen ? ThemeTokens.accent : ThemeTokens.inkMuted)
                        .frame(width: 24, height: 24)
                        .background(state.rightPanelOpen ? ThemeTokens.accentSoft : Color.clear)
                        .cornerRadius(6)
                }
                .buttonStyle(.plain)
                .keyboardShortcut("]", modifiers: .command)
            }
            .padding(.horizontal, 10)
        }
        .clipShape(Capsule())
        .overlay(Capsule().stroke(ThemeTokens.borderStrong, lineWidth: 1))
        .shadow(color: ThemeTokens.shadowPanel, radius: 16, y: 8)
    }
}

// MARK: - Floating Bottom-Center Stage Dock

private struct DesignerBottomDock: View {
    let state: NativeStudioState
    @ObservedObject var telemetry: NativeStageOverlayTelemetry
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        KitFloatingPill {
            HStack(spacing: 10) {
                if state.activeSurfaceKind == .paperclipHTML {
                    HStack(spacing: 4) {
                        Button(action: { dispatch(.stageZoomStepped(-0.1)) }) {
                            Image(systemName: "minus")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(ThemeTokens.inkSecondary)
                                .frame(width: 22, height: 22)
                                .background(ThemeTokens.bgWell)
                                .cornerRadius(5)
                        }
                        .buttonStyle(.plain)

                        Button("\(Int((state.stageZoom * 100).rounded()))%") {
                            dispatch(.stageZoomReset)
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkPrimary)
                        .frame(minWidth: 42)

                        Button(action: { dispatch(.stageZoomStepped(0.1)) }) {
                            Image(systemName: "plus")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(ThemeTokens.inkSecondary)
                                .frame(width: 22, height: 22)
                                .background(ThemeTokens.bgWell)
                                .cornerRadius(5)
                        }
                        .buttonStyle(.plain)
                    }

                    Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 16)

                    Text(state.activePcPath ?? "No board selected")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkSecondary)
                        .lineLimit(1)
                } else if state.activeSurfaceKind == .brushworkMetal {
                    StudioBadgePill(label: "METAL 120HZ", tone: .motion)
                    Text("\(Int(telemetry.fps.rounded())) FPS")
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkPrimary)
                    Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 16)
                    Text("Scene: \(state.activeSceneName)")
                        .font(.system(size: 11))
                        .foregroundColor(ThemeTokens.inkSecondary)
                } else {
                    StudioBadgePill(label: "SWIFTUI STAGE", tone: .accent)
                    Text(state.pcTree?.entry ?? "studio-workspace.pc")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkSecondary)
                }

                if case .connected(_, _, let rev) = state.serverStatus {
                    Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 16)
                    Text("rev \(rev)")
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkMuted)
                } else {
                    Rectangle().fill(ThemeTokens.borderHairline).frame(width: 1, height: 16)
                    Text("\(state.committedHistory.count) tx")
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkMuted)
                }
            }
            .padding(.horizontal, 12)
        }
        .clipShape(Capsule())
        .overlay(Capsule().stroke(ThemeTokens.border, lineWidth: 1))
        .shadow(color: ThemeTokens.shadowPanel, radius: 14, y: 6)
    }
}

// MARK: - Floating Left Panel (Paperclip `KitPanel`: Layers & Files)

private struct DesignerLeftPanel: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private var isServerConnected: Bool {
        if case .connected = state.serverStatus { return true }
        return false
    }

    var body: some View {
        KitPanel(
            placement: .left,
            overrides: KitPanelOverrides(
                root: PaperclipPartOverride(
                    style: PaperclipStylePatch(width: ThemeTokens.leftPanelW)
                )
            )
        ) {
            VStack(alignment: .leading, spacing: 0) {
                // Panel Header
                HStack(spacing: 8) {
                    Circle()
                        .fill(isServerConnected ? ThemeTokens.live : ThemeTokens.accent)
                        .frame(width: 7, height: 7)
                    Text(state.documentTitle)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(ThemeTokens.inkPrimary)
                        .lineLimit(1)
                    Spacer()
                    StudioBadgePill(
                        label: state.leftTab == .layers
                            ? "\(state.activeLayerRows.count)"
                            : "\(state.pcFiles.count)",
                        tone: .neutral
                    )
                }
                .padding(.horizontal, 12)
                .frame(height: ThemeTokens.panelHeadH)

                KitDivider()

                // Layers | Files Tab Bar
                HStack(spacing: 4) {
                    ForEach(LeftSidebarTab.allCases, id: \.self) { tab in
                        let active = state.leftTab == tab
                        Button {
                            dispatch(.leftTabSelected(tab))
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: tab == .layers ? "square.3.layers.3d" : "doc.text")
                                    .font(.system(size: 10))
                                Text(tab.rawValue)
                                    .font(.system(size: 11, weight: active ? .semibold : .medium))
                            }
                            .foregroundColor(active ? ThemeTokens.inkPrimary : ThemeTokens.inkMuted)
                            .frame(maxWidth: .infinity)
                            .frame(height: 26)
                            .background(active ? ThemeTokens.bgWellActive : Color.clear)
                            .cornerRadius(6)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 6)

                KitDivider()

                // Body
                if state.leftTab == .layers {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 2) {
                            ForEach(state.activeLayerRows) { row in
                                let selected = state.selection.entityIds.contains(row.virtId)
                                let hasOverride = state.committedParamsByEntity[row.virtId] != nil
                                Button {
                                    dispatch(.layerSelected(entityId: row.virtId, mode: "replace"))
                                } label: {
                                    HStack(spacing: 6) {
                                        Image(systemName: Self.iconName(for: row.kind))
                                            .font(.system(size: 10))
                                            .foregroundColor(Self.iconColor(for: row.kind, selected: selected))
                                            .frame(width: 14)
                                        Text(row.label)
                                            .font(.system(size: 11, weight: selected ? .semibold : .regular))
                                            .foregroundColor(selected ? ThemeTokens.inkPrimary : ThemeTokens.inkSecondary)
                                            .lineLimit(1)
                                            .truncationMode(.tail)
                                        Spacer(minLength: 4)
                                        if hasOverride {
                                            Circle()
                                                .fill(ThemeTokens.prop)
                                                .frame(width: 5, height: 5)
                                        }
                                    }
                                    .padding(.leading, CGFloat(8 + row.depth * 12))
                                    .padding(.trailing, 8)
                                    .padding(.vertical, 5)
                                    .background(selected ? ThemeTokens.accentSoft : Color.clear)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 5)
                                            .stroke(selected ? ThemeTokens.accentBorder : Color.clear, lineWidth: 1)
                                    )
                                    .cornerRadius(5)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .padding(6)
                    }
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 2) {
                            if state.pcFiles.isEmpty {
                                Text("No .pc files in workspace")
                                    .font(.system(size: 11))
                                    .foregroundColor(ThemeTokens.inkMuted)
                                    .padding(12)
                            } else {
                                ForEach(state.pcFiles) { file in
                                    let active = file.path == state.activePcPath
                                    Button {
                                        dispatch(.pcFileSelected(file.path))
                                    } label: {
                                        HStack(spacing: 7) {
                                            Image(systemName: "doc.richtext")
                                                .font(.system(size: 10))
                                                .foregroundColor(active ? ThemeTokens.accent : ThemeTokens.inkMuted)
                                            VStack(alignment: .leading, spacing: 1) {
                                                Text(file.label)
                                                    .font(.system(size: 11, weight: active ? .semibold : .regular))
                                                    .foregroundColor(active ? ThemeTokens.inkPrimary : ThemeTokens.inkSecondary)
                                                    .lineLimit(1)
                                                Text(file.path)
                                                    .font(.system(size: 9, design: .monospaced))
                                                    .foregroundColor(ThemeTokens.inkMuted)
                                                    .lineLimit(1)
                                            }
                                            Spacer(minLength: 4)
                                        }
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 6)
                                        .background(active ? ThemeTokens.accentSoft : Color.clear)
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 5)
                                                .stroke(active ? ThemeTokens.accentBorder : Color.clear, lineWidth: 1)
                                        )
                                        .cornerRadius(5)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                        .padding(6)
                    }
                }

                KitDivider()

                // Panel Footer
                HStack(spacing: 6) {
                    Text(state.activePcPath ?? (state.activeSurfaceKind == .brushworkMetal ? "Brushwork Book" : "Offline"))
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(ThemeTokens.inkMuted)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer()
                    if !state.pcFiles.isEmpty {
                        Text("\(state.pcFiles.count) .pc")
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundColor(ThemeTokens.inkFaint)
                    }
                }
                .padding(.horizontal, 10)
                .frame(height: ThemeTokens.panelFootH)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(ThemeTokens.border, lineWidth: 1))
        .shadow(color: ThemeTokens.shadowPanel, radius: 18, y: 8)
    }

    private static func iconName(for kind: String) -> String {
        switch kind {
        case "component": return "diamond.fill"
        case "instance": return "diamond"
        case "text": return "textformat"
        case "brushwork": return "paintbrush.pointed.fill"
        default: return "square"
        }
    }

    private static func iconColor(for kind: String, selected: Bool) -> Color {
        if selected { return ThemeTokens.accent }
        switch kind {
        case "component", "instance": return ThemeTokens.componentInk
        case "text": return ThemeTokens.inkSecondary
        case "brushwork": return ThemeTokens.motion
        default: return ThemeTokens.inkMuted
        }
    }
}

// MARK: - Floating Right Design Inspector (Paperclip `KitPanel`)

private struct DesignerInspectorPanel: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        KitPanel(
            placement: .right,
            overrides: KitPanelOverrides(
                root: PaperclipPartOverride(
                    style: PaperclipStylePatch(width: ThemeTokens.rightPanelW)
                )
            )
        ) {
            VStack(alignment: .leading, spacing: 0) {
                // Header
                HStack(spacing: 6) {
                    Text("DESIGN INSPECTOR")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .tracking(0.8)
                        .foregroundColor(ThemeTokens.inkMuted)
                    Spacer()
                    if state.activeEditId != nil {
                        StudioBadgePill(label: "LIVE EDIT", tone: .warn)
                    } else if let inspected = state.inspectedNode {
                        StudioBadgePill(label: inspected.kind.uppercased(), tone: .accent)
                    } else {
                        StudioBadgePill(label: "\(state.committedHistory.count) tx", tone: .neutral)
                    }
                }
                .padding(.horizontal, 12)
                .frame(height: ThemeTokens.panelHeadH)

                KitDivider()

                if state.activeSurfaceKind == .brushworkMetal {
                    brushworkInspectorBody
                } else {
                    paperclipInspectorBody
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(ThemeTokens.border, lineWidth: 1))
        .shadow(color: ThemeTokens.shadowPanel, radius: 18, y: 8)
    }

    @ViewBuilder
    private var paperclipInspectorBody: some View {
        if let node = state.inspectedNode {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    // Identity block
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(node.name)
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundColor(ThemeTokens.inkPrimary)
                                .lineLimit(1)
                            Spacer()
                            StudioBadgePill(label: node.kind.uppercased(), tone: .prop)
                        }
                        if let src = node.sourceFile {
                            Text(src)
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundColor(ThemeTokens.inkMuted)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                    }

                    KitDivider()

                    // Layout section
                    InspectorSectionBox(title: "LAYOUT") {
                        InspectorSegmentedRow(
                            label: "Display",
                            options: ["block", "flex", "grid", "inline", "none"],
                            selected: node.activeStyles["display"] ?? "",
                            onSelect: { dispatch(.pcStyleEdited(property: "display", value: $0)) }
                        )
                        InspectorSegmentedRow(
                            label: "Direction",
                            options: ["row", "column"],
                            selected: node.activeStyles["flex-direction"] ?? "",
                            onSelect: { dispatch(.pcStyleEdited(property: "flex-direction", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Gap",
                            property: "gap",
                            value: node.activeStyles["gap"] ?? "",
                            placeholder: "0px",
                            onCommit: { dispatch(.pcStyleEdited(property: "gap", value: $0)) }
                        )
                    }

                    KitDivider()

                    // Size & Spacing section
                    InspectorSectionBox(title: "SIZE & SPACING") {
                        HStack(spacing: 6) {
                            InspectorCssCompactField(
                                label: "W",
                                value: node.activeStyles["width"] ?? "",
                                placeholder: "auto",
                                onCommit: { dispatch(.pcStyleEdited(property: "width", value: $0)) }
                            )
                            InspectorCssCompactField(
                                label: "H",
                                value: node.activeStyles["height"] ?? "",
                                placeholder: "auto",
                                onCommit: { dispatch(.pcStyleEdited(property: "height", value: $0)) }
                            )
                        }
                        InspectorCssFieldRow(
                            label: "Padding",
                            property: "padding",
                            value: node.activeStyles["padding"] ?? "",
                            placeholder: "0px",
                            onCommit: { dispatch(.pcStyleEdited(property: "padding", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Margin",
                            property: "margin",
                            value: node.activeStyles["margin"] ?? "",
                            placeholder: "0px",
                            onCommit: { dispatch(.pcStyleEdited(property: "margin", value: $0)) }
                        )
                    }

                    KitDivider()

                    // Fill & Appearance section
                    InspectorSectionBox(title: "APPEARANCE") {
                        InspectorCssFieldRow(
                            label: "Fill",
                            property: "background",
                            value: node.activeStyles["background"] ?? node.activeStyles["background-color"] ?? "",
                            placeholder: "transparent",
                            showSwatch: true,
                            onCommit: { dispatch(.pcStyleEdited(property: "background", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Radius",
                            property: "border-radius",
                            value: node.activeStyles["border-radius"] ?? "",
                            placeholder: "0px",
                            onCommit: { dispatch(.pcStyleEdited(property: "border-radius", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Opacity",
                            property: "opacity",
                            value: node.activeStyles["opacity"] ?? "",
                            placeholder: "1",
                            onCommit: { dispatch(.pcStyleEdited(property: "opacity", value: $0)) }
                        )
                    }

                    KitDivider()

                    // Typography section
                    InspectorSectionBox(title: "TYPOGRAPHY") {
                        InspectorCssFieldRow(
                            label: "Size",
                            property: "font-size",
                            value: node.activeStyles["font-size"] ?? "",
                            placeholder: "14px",
                            onCommit: { dispatch(.pcStyleEdited(property: "font-size", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Weight",
                            property: "font-weight",
                            value: node.activeStyles["font-weight"] ?? "",
                            placeholder: "400",
                            onCommit: { dispatch(.pcStyleEdited(property: "font-weight", value: $0)) }
                        )
                        InspectorCssFieldRow(
                            label: "Color",
                            property: "color",
                            value: node.activeStyles["color"] ?? "",
                            placeholder: "inherit",
                            showSwatch: true,
                            onCommit: { dispatch(.pcStyleEdited(property: "color", value: $0)) }
                        )
                    }

                    if !node.activeStyles.isEmpty {
                        KitDivider()
                        InspectorSectionBox(title: "COMPUTED STYLES (\(node.activeStyles.count))") {
                            VStack(alignment: .leading, spacing: 4) {
                                ForEach(node.activeStyles.keys.sorted(), id: \.self) { prop in
                                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                                        Text(prop)
                                            .font(.system(size: 10, design: .monospaced))
                                            .foregroundColor(ThemeTokens.accent)
                                            .lineLimit(1)
                                        Spacer(minLength: 4)
                                        Text(node.activeStyles[prop] ?? "")
                                            .font(.system(size: 10, design: .monospaced))
                                            .foregroundColor(ThemeTokens.inkSecondary)
                                            .lineLimit(1)
                                            .truncationMode(.tail)
                                    }
                                    .padding(.vertical, 2)
                                }
                            }
                        }
                    }
                }
                .padding(12)
            }
        } else if let eid = state.selection.entityId {
            VStack(alignment: .leading, spacing: 8) {
                Text(eid)
                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                    .foregroundColor(ThemeTokens.inkPrimary)
                    .lineLimit(2)
                Text("Fetching live styles from dotwork-server…")
                    .font(.system(size: 11))
                    .foregroundColor(ThemeTokens.inkMuted)
                Spacer()
            }
            .padding(12)
        } else {
            VStack {
                KitEmptyState(
                    icon: {
                        Image(systemName: "cursorarrow.click.2")
                            .font(.system(size: 15))
                            .foregroundColor(ThemeTokens.inkMuted)
                    },
                    title: {
                        Text("No Layer Selected")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(ThemeTokens.inkPrimary)
                    },
                    caption: {
                        Text("Click any element on the canvas or choose a layer in the sidebar to inspect and edit live CSS.")
                            .font(.system(size: 11))
                            .foregroundColor(ThemeTokens.inkMuted)
                            .multilineTextAlignment(.leading)
                    },
                    action: { EmptyView() }
                )
                Spacer()
            }
        }
    }

    @ViewBuilder
    private var brushworkInspectorBody: some View {
        if let eid = state.selection.entityId {
            let params = state.inspectedParams
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    HStack {
                        Text(eid)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(ThemeTokens.inkPrimary)
                        Spacer()
                        Button("Reset") {
                            dispatch(.resetEntityParams(entityId: eid))
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(ThemeTokens.accent)
                    }

                    InspectorSliderRow(
                        label: "Scale",
                        value: params.scale,
                        range: 0.25...2.5,
                        format: "%.2fx",
                        onScrub: { nextVal in
                            var next = params
                            next.scale = nextVal
                            dispatch(.paramScrubbed(entityId: eid, params: next))
                        },
                        onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                    )

                    InspectorSliderRow(
                        label: "Opacity",
                        value: params.alpha,
                        range: 0.0...1.5,
                        format: "%.2f",
                        onScrub: { nextVal in
                            var next = params
                            next.alpha = nextVal
                            dispatch(.paramScrubbed(entityId: eid, params: next))
                        },
                        onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                    )

                    InspectorSliderRow(
                        label: "Offset X",
                        value: params.offsetX,
                        range: -0.5...0.5,
                        format: "%+.2f",
                        onScrub: { nextVal in
                            var next = params
                            next.offsetX = nextVal
                            dispatch(.paramScrubbed(entityId: eid, params: next))
                        },
                        onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                    )

                    InspectorSliderRow(
                        label: "Offset Y",
                        value: params.offsetY,
                        range: -0.5...0.5,
                        format: "%+.2f",
                        onScrub: { nextVal in
                            var next = params
                            next.offsetY = nextVal
                            dispatch(.paramScrubbed(entityId: eid, params: next))
                        },
                        onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                    )

                    if state.activeEditId != nil {
                        HStack(spacing: 8) {
                            Button("Cancel (Esc)") {
                                dispatch(.escapePressed)
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(ThemeTokens.danger)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 5)
                            .background(ThemeTokens.dangerSoft)
                            .cornerRadius(5)

                            Button("Commit") {
                                dispatch(.paramScrubEnded(entityId: eid))
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(ThemeTokens.inkOnSolid)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(ThemeTokens.accent)
                            .cornerRadius(5)
                        }
                    }
                }
                .padding(12)
            }
        } else {
            VStack {
                KitEmptyState(
                    icon: {
                        Image(systemName: "paintbrush.pointed")
                            .font(.system(size: 15))
                            .foregroundColor(ThemeTokens.motion)
                    },
                    title: {
                        Text("No Brushwork Entity Selected")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(ThemeTokens.inkPrimary)
                    },
                    caption: {
                        Text("Click seagull, sailboat, or sky on the Metal stage, or pick an entity from Layers.")
                            .font(.system(size: 11))
                            .foregroundColor(ThemeTokens.inkMuted)
                    },
                    action: { EmptyView() }
                )
                Spacer()
            }
        }
    }
}

// MARK: - Inspector Sub-Controls

private struct InspectorSectionBox<Content: View>: View {
    let title: String
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.system(size: 9, weight: .bold, design: .monospaced))
                .tracking(0.8)
                .foregroundColor(ThemeTokens.inkMuted)
            content()
        }
    }
}

private struct InspectorSegmentedRow: View {
    let label: String
    let options: [String]
    let selected: String
    let onSelect: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.system(size: 10, weight: .medium))
                .foregroundColor(ThemeTokens.inkSecondary)
            HStack(spacing: 2) {
                ForEach(options, id: \.self) { opt in
                    let isSel = selected.lowercased() == opt
                    Button(opt) {
                        onSelect(opt)
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 10, weight: isSel ? .semibold : .regular))
                    .foregroundColor(isSel ? ThemeTokens.inkPrimary : ThemeTokens.inkMuted)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                    .background(isSel ? ThemeTokens.accentSoft : Color.clear)
                    .overlay(
                        RoundedRectangle(cornerRadius: 4)
                            .stroke(isSel ? ThemeTokens.accentBorder : Color.clear, lineWidth: 1)
                    )
                    .cornerRadius(4)
                }
            }
            .padding(2)
            .background(ThemeTokens.bgWell)
            .cornerRadius(6)
        }
    }
}

private struct InspectorCssFieldRow: View {
    let label: String
    let property: String
    let value: String
    let placeholder: String
    var showSwatch: Bool = false
    let onCommit: (String) -> Void

    @State private var draft: String = ""

    var body: some View {
        HStack(spacing: 8) {
            Text(label)
                .font(.system(size: 10, weight: .medium))
                .foregroundColor(ThemeTokens.inkSecondary)
                .frame(width: ThemeTokens.fieldLabelW, alignment: .leading)

            HStack(spacing: 5) {
                if showSwatch {
                    RoundedRectangle(cornerRadius: 3)
                        .fill(Self.parseSwatchColor(draft.isEmpty ? value : draft) ?? ThemeTokens.bgWellHover)
                        .frame(width: 12, height: 12)
                        .overlay(RoundedRectangle(cornerRadius: 3).stroke(ThemeTokens.borderStrong, lineWidth: 1))
                }
                TextField(placeholder, text: $draft, onCommit: {
                    let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !trimmed.isEmpty {
                        onCommit(trimmed)
                    }
                })
                .textFieldStyle(.plain)
                .font(.system(size: 11, design: .monospaced))
                .foregroundColor(ThemeTokens.inkPrimary)
            }
            .padding(.horizontal, 7)
            .frame(height: ThemeTokens.controlSm)
            .background(ThemeTokens.bgWell)
            .overlay(RoundedRectangle(cornerRadius: 5).stroke(ThemeTokens.border, lineWidth: 1))
            .cornerRadius(5)
        }
        .onAppear { draft = value }
        .onChange(of: value) { _, newValue in
            draft = newValue
        }
    }

    private static func parseSwatchColor(_ raw: String) -> Color? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard s.hasPrefix("#") else { return nil }
        let hex = String(s.dropFirst())
        var rgb: UInt64 = 0
        guard Scanner(string: hex).scanHexInt64(&rgb) else { return nil }
        if hex.count == 6 {
            return Color(
                red: Double((rgb >> 16) & 0xff) / 255.0,
                green: Double((rgb >> 8) & 0xff) / 255.0,
                blue: Double(rgb & 0xff) / 255.0
            )
        }
        if hex.count == 3 {
            let r = (rgb >> 8) & 0xf
            let g = (rgb >> 4) & 0xf
            let b = rgb & 0xf
            return Color(red: Double(r) / 15.0, green: Double(g) / 15.0, blue: Double(b) / 15.0)
        }
        return nil
    }
}

private struct InspectorCssCompactField: View {
    let label: String
    let value: String
    let placeholder: String
    let onCommit: (String) -> Void

    @State private var draft: String = ""

    var body: some View {
        HStack(spacing: 5) {
            Text(label)
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundColor(ThemeTokens.inkMuted)
            TextField(placeholder, text: $draft, onCommit: {
                let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    onCommit(trimmed)
                }
            })
            .textFieldStyle(.plain)
            .font(.system(size: 11, design: .monospaced))
            .foregroundColor(ThemeTokens.inkPrimary)
        }
        .padding(.horizontal, 7)
        .frame(height: ThemeTokens.controlSm)
        .background(ThemeTokens.bgWell)
        .overlay(RoundedRectangle(cornerRadius: 5).stroke(ThemeTokens.border, lineWidth: 1))
        .cornerRadius(5)
        .onAppear { draft = value }
        .onChange(of: value) { _, newValue in
            draft = newValue
        }
    }
}

private struct InspectorSliderRow: View {
    let label: String
    let value: Float
    let range: ClosedRange<Float>
    let format: String
    let onScrub: (Float) -> Void
    let onCommit: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(label)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(ThemeTokens.inkSecondary)
                Spacer()
                Text(String(format: format, value))
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(ThemeTokens.inkPrimary)
            }
            Slider(
                value: Binding(
                    get: { Double(value) },
                    set: { onScrub(Float($0)) }
                ),
                in: Double(range.lowerBound)...Double(range.upperBound),
                onEditingChanged: { editing in
                    if !editing {
                        onCommit()
                    }
                }
            )
            .tint(ThemeTokens.accent)
        }
    }
}

// MARK: - Pure Spotlight QuickFind Overlay (`UI = f(state)`)

private struct DesignerQuickFindOverlay: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        ZStack {
            ThemeTokens.bgBackdrop
                .ignoresSafeArea()
                .onTapGesture {
                    dispatch(.escapePressed)
                }

            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .foregroundColor(ThemeTokens.accent)
                    TextField(
                        "Jump to .pc file, component, scene, or command…",
                        text: Binding(
                            get: { state.quickFindQuery },
                            set: { dispatch(.quickFindQueryChanged($0)) }
                        )
                    )
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundColor(ThemeTokens.inkPrimary)

                    Button {
                        dispatch(.escapePressed)
                    } label: {
                        StudioKbdPill(keys: "Esc")
                    }
                    .buttonStyle(.plain)
                }
                .padding(12)

                KitDivider()

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        ForEach(state.quickFindResults) { hit in
                            Button {
                                dispatch(.executeQuickFindEntry(hit.id))
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(hit.name)
                                            .font(.system(size: 12, weight: .medium))
                                            .foregroundColor(ThemeTokens.inkPrimary)
                                        Text(hit.path)
                                            .font(.system(size: 10, design: .monospaced))
                                            .foregroundColor(ThemeTokens.inkMuted)
                                    }
                                    Spacer()
                                    if let bucket = hit.matchedBucketLabel {
                                        StudioBadgePill(label: bucket, tone: .prop)
                                    }
                                    if let sub = hit.subtitle {
                                        StudioBadgePill(label: sub, tone: .neutral)
                                    }
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 7)
                                .background(ThemeTokens.bgWell)
                                .cornerRadius(6)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(8)
                }
                .frame(maxHeight: 300)
            }
            .frame(width: 480)
            .background(ThemeTokens.bgPanel)
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(ThemeTokens.borderStrong, lineWidth: 1))
            .cornerRadius(12)
            .shadow(color: ThemeTokens.shadowOverlay, radius: 24, y: 12)
        }
    }
}

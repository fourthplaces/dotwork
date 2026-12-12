import DotworkPlayer
import SwiftUI

/// Context passed to an isolated HTML surface provider (e.g. `DotworkDesignerWebSurface`).
public struct HtmlSurfaceContext {
    public let url: URL?
    public let selectedVirtId: String?
    public let zoom: Double
    public let revision: UInt64
    /// Host-owned tool / pan / selection + committed-intent sink. The HTML surface applies pan and
    /// scale itself, so hosts forward this unchanged to `DotworkWebStageView(input:)`.
    public let input: NativeCanvasInput
    public let onSelectVirtId: @MainActor (String?, Bool) -> Void

    public init(
        url: URL?,
        selectedVirtId: String?,
        zoom: Double,
        revision: UInt64,
        input: NativeCanvasInput = NativeCanvasInput(),
        onSelectVirtId: @escaping @MainActor (String?, Bool) -> Void
    ) {
        self.url = url
        self.selectedVirtId = selectedVirtId
        self.zoom = zoom
        self.revision = revision
        self.input = input
        self.onSelectVirtId = onSelectVirtId
    }
}

/// Pure `UI = f(state)` native Apple SwiftUI Designer Shell (macOS & iOS, zero `WebKit`).
///
/// Architectural contract (mechanically enforced by Wall 15d):
/// - The shell is the compiled `StudioWorkspace` from the strict `target swiftui` sources
///   (`libs/ui/src/studio-ui.dotproj/swift/studio-workspace.pc`), which mirror Web Studio's component APIs with
///   real SwiftUI components (no approximated HTML). This view only fills its `stage`, `leftPanel`, `topBar`,
///   `bottomDock`, `rightPanel` and `overlays` slots; geometry, panel widths, radii, borders, shadows and tokens
///   all come from the compiled Kit
///   (`KitPanel`, `KitPanelHeader`, `KitTabBar` / `KitTab`, `KitPanelFooter`, `KitTreeRow`, `KitSection`,
///   `KitFieldRow`, `KitInput`, `KitSegmentBar` / `KitSegmentItem`, `KitColorField`, `KitBoxModel`, `KitSidecar`,
///   `KitModal`, `KitMenuItem`, `KitFloatingPill`, `KitBadge`, `KitKbd`, `KitText`).
/// - Compiled Kit views are presentation-only. Interaction lives in the SwiftUI controls that host them
///   (`Button`, `TextField`, `Slider`, drag gestures), which only `dispatch` `NativeStudioEvent`s.
/// - Undo / Redo / Quick Find / Zoom / panel key equivalents are owned by the macOS app main menu (not
///   duplicated here), so focused text fields keep their native editing shortcuts. Tool / hold keys are
///   resolved by the Rust workspace keymap via the host's key forwarding (no shortcut policy in views).
/// - Viewport (zoom / pan / size / tool) and undo availability are Rust `DesignerWorkspaceState` (`state.workspace`); continuous
///   pinch / hand-drag stay local to `NativeCanvasViewport` and commit once through `.workspace` on end.
/// - Supports the capability-negotiated Hybrid Stage:
///   - `html` -> isolated live Paperclip HTML canvas (`HtmlSurfaceContext`, zero duplicate web sidebars)
///   - `dotwork/brushwork` -> 120Hz `BrushworkMetalStageView` (Metal)
///   - `swiftui` -> native `PcSwiftUIStageView` (pure SwiftUI, zero WebKit)
/// - Zero references to `Metal`, `MetalKit`, `WebKit`, `BrushworkAuthoringAdapter`, or Rust FFI inside UI subviews.
public struct DotworkDesignerView: View {
    @ObservedObject private var store: NativeStudioStore
    private let passes: [DotworkPortablePassDescriptor]
    private let htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)?
    private let externalShell: NativeShellPresentation?
    @StateObject private var ownShell = NativeShellPresentation()

    /// - Parameter shell: pass the same presentation model to the app menu so menu commands and the
    ///   view stay in sync; omitted, the view owns one.
    public init(
        store: NativeStudioStore,
        passes: [DotworkPortablePassDescriptor] = DotworkBrushworkDefaultPasses.makePasses(),
        shell: NativeShellPresentation? = nil,
        htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)? = nil
    ) {
        self.store = store
        self.passes = passes
        self.externalShell = shell
        self.htmlSurfaceBuilder = htmlSurfaceBuilder
    }

    public var body: some View {
        DesignerShell(
            store: store,
            shell: externalShell ?? ownShell,
            passes: passes,
            htmlSurfaceBuilder: htmlSurfaceBuilder
        )
    }
}

private struct DesignerShell: View {
    @ObservedObject var store: NativeStudioStore
    @ObservedObject var shell: NativeShellPresentation
    let passes: [DotworkPortablePassDescriptor]
    let htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)?
    /// Measured world-space content bounds per native surface (layout measurement, used by Fit).
    @State private var stageContentBounds: [StageSurfaceKind: CGRect] = [:]
    /// Live CSS scrub shared by the inspector and stage hosts (begin/end only through Rust EditSession).
    @StateObject private var cssScrub = NativeCssScrub()
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var compact: Bool { sizeClass == .compact }
    #else
    private let compact = false
    #endif

    var body: some View {
        let state = store.state
        let dispatch = store.dispatch
        let telemetry = store.overlayTelemetry
        let store = store
        let shell = shell
        let passes = passes
        let htmlSurfaceBuilder = htmlSurfaceBuilder
        let contentBounds = stageContentBounds[state.activeSurfaceKind]
        let boundsBinding = $stageContentBounds
        let compact = compact
        let cssScrub = cssScrub

        StudioWorkspace(
            stage: {
                DesignerHybridStage(
                    store: store,
                    passes: passes,
                    htmlSurfaceBuilder: htmlSurfaceBuilder,
                    interact: shell.mode == .interact,
                    cssScrub: cssScrub,
                    onContentBounds: { kind, bounds in
                        if boundsBinding.wrappedValue[kind] != bounds {
                            boundsBinding.wrappedValue[kind] = bounds
                        }
                    }
                )
                .modifier(NativePreviewFrame(device: shell.device))
            },
            leftPanel: {
                if state.leftPanelOpen {
                    DesignerLeftPanel(state: state, dispatch: dispatch)
                }
            },
            topBar: {
                DesignerTopModeBar(state: state, shell: shell, dispatch: dispatch)
            },
            bottomDock: {
                DesignerBottomDock(
                    state: state,
                    contentBounds: contentBounds,
                    telemetry: telemetry,
                    dispatch: dispatch
                )
            },
            rightPanel: {
                if state.rightPanelOpen && !compact {
                    DesignerInspectorPanel(state: state, dispatch: dispatch)
                }
            },
            overlays: {
                if let feedback = state.pcAuthoringFeedback {
                    NativeAuthoringFeedbackBanner(feedback: feedback, dispatch: dispatch)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                }
                if state.quickFindOpen {
                    DesignerQuickFindModal(state: state, dispatch: dispatch)
                }
            }
        )
        .preferredColorScheme(.dark)
        .sheet(isPresented: self.$shell.projectPanelOpen) {
            NativeProjectPanel(state: store.state, dispatch: dispatch, dismiss: { shell.projectPanelOpen = false })
        }
        .background(
            // Separate anchor: SwiftUI presents one sheet per view.
            Color.clear.sheet(isPresented: self.$shell.shortcutsOpen) {
                NativeShortcutsSheet(state: store.state, dispatch: dispatch, dismiss: { shell.shortcutsOpen = false })
                    .preferredColorScheme(.dark)
            }
        )
        .background(
            // Compact width (iPhone / split iPad): the same generated inspector, presented as a sheet.
            Color.clear.sheet(isPresented: Binding(
                get: { compact && store.state.rightPanelOpen },
                set: { open in
                    if !open && store.state.rightPanelOpen { store.dispatch(.toggleRightPanel) }
                }
            )) {
                DesignerInspectorPanel(state: store.state, dispatch: dispatch)
                    .environment(\.nativeCssScrub, cssScrub)
                    .preferredColorScheme(.dark)
            }
        )
        .environment(\.nativeCssScrub, cssScrub)
        // Scrub cancels (restores originals, never commits) on document / surface / selection / file change.
        .onAppear { cssScrub.sync(docGeneration: state.docGeneration, surfaceId: state.surfaceId) }
        .onChange(of: state.docGeneration) { gen in cssScrub.sync(docGeneration: gen, surfaceId: store.state.surfaceId) }
        .onChange(of: state.surfaceId) { id in cssScrub.sync(docGeneration: store.state.docGeneration, surfaceId: id) }
        .onChange(of: state.selection.entityIds) { _ in cssScrub.cancel() }
        .onChange(of: state.activePcPath) { _ in cssScrub.cancel() }
        .onDisappear { cssScrub.cancel() }
        #if os(iOS)
        .background(iPadKeyCommands(dispatch: dispatch, shell: shell))
        #endif
        #if os(macOS)
        .onExitCommand {
            escape(dispatch)
        }
        #endif
    }

    /// Esc first cancels a live scrub (clean restore, no commit); otherwise the reducer decides.
    private func escape(_ dispatch: @MainActor (NativeStudioEvent) -> Void) {
        if cssScrub.active != nil {
            cssScrub.cancel()
        } else {
            dispatch(.escapePressed)
        }
    }

    #if os(iOS)
    /// iOS has no menu bar: hardware-keyboard commands live on hidden buttons (macOS: app main menu).
    private func iPadKeyCommands(
        dispatch: @escaping @MainActor (NativeStudioEvent) -> Void,
        shell: NativeShellPresentation
    ) -> some View {
        Group {
            Button("Quick Find") { dispatch(.toggleQuickFind) }
                .keyboardShortcut("k", modifiers: .command)
            Button("Quick Find") { dispatch(.toggleQuickFind) }
                .keyboardShortcut("/", modifiers: .command)
            Button("Keyboard Shortcuts") { shell.shortcutsOpen.toggle() }
                .keyboardShortcut("?", modifiers: .command)
            if cssScrub.active != nil {
                Button("Cancel Scrub") { cssScrub.cancel() }
                    .keyboardShortcut(.cancelAction)
            }
            // ⌘Z / ⇧⌘Z stay with focused text fields; document undo is the top-bar buttons.
        }
        .opacity(0)
        .frame(width: 0, height: 0)
        .accessibilityHidden(true)
    }
    #endif
}

// MARK: - Capability-Negotiated Hybrid Stage (`StudioWorkspace.stage` slot)

private struct DesignerHybridStage: View {
    @ObservedObject var store: NativeStudioStore
    let passes: [DotworkPortablePassDescriptor]
    let htmlSurfaceBuilder: ((HtmlSurfaceContext) -> AnyView)?
    /// Preview Interact mode: editing gestures off, events pass through to content.
    let interact: Bool
    let cssScrub: NativeCssScrub
    let onContentBounds: @MainActor (StageSurfaceKind, CGRect) -> Void
    /// One-shot per stage: the first measured HTML bounds may seed the default viewport's pan.
    @State private var htmlOriginSeeded = false

    var body: some View {
        let state = store.state
        let workspace = state.workspace
        let kind = state.activeSurfaceKind
        let store = store
        NativeCanvasViewport(
            zoom: workspace.stageZoom,
            pan: CGPoint(x: workspace.stagePan.x, y: workspace.stagePan.y),
            tool: workspace.effectiveTool,
            // HTML pans / scales itself from `NativeCanvasInput`; native surfaces get the host transform.
            transformsContent: kind != .paperclipHTML,
            onResize: { size in
                let current = store.state.workspace.stageViewport
                let width = Double(size.width).rounded()
                let height = Double(size.height).rounded()
                guard width != current.width || height != current.height else { return }
                store.dispatch(.workspace(.stageViewportResized(width: width, height: height)))
            },
            onCommit: { zoom, pan in
                store.dispatch(.workspace(.stageViewportCommitted(
                    zoom: zoom,
                    pan: DesignerWorkspacePoint(x: Double(pan.x), y: Double(pan.y))
                )))
            },
            onContentBounds: { bounds in onContentBounds(kind, bounds) }
        ) {
            surface(state: state, input: canvasInput(state))
        }
    }

    /// Canvas input derived purely from state; surfaces only emit committed intents through `send`.
    private func canvasInput(_ state: NativeStudioState) -> NativeCanvasInput {
        let store = store
        let report = onContentBounds
        let kind = state.activeSurfaceKind
        let seeded = $htmlOriginSeeded
        return NativeCanvasInput(
            tool: state.workspace.effectiveTool.rawValue,
            pan: CGPoint(x: state.workspace.stagePan.x, y: state.workspace.stagePan.y),
            selectedIds: state.selection.entityIds,
            interact: interact,
            send: { action in store.dispatch(.canvasAction(action)) },
            cssScrub: cssScrub,
            // HTML measures itself (viewport doesn't transform it): settled bounds feed Fit.
            onContentBounds: { bounds in
                report(kind, bounds)
                // First HTML measurement only: the document's natural inset (clearing the floating
                // panels) is world space, so the default zoom would scale it under the left sidebar.
                // Pan by origin·(1 − zoom) so the measured origin stays at its original inset. Only
                // while the viewport is still untouched (default zoom, zero pan) on the HTML surface.
                guard !seeded.wrappedValue else { return }
                seeded.wrappedValue = true
                let live = store.state.workspace
                guard kind == .paperclipHTML,
                      store.state.activeSurfaceKind == .paperclipHTML,
                      live.stageZoom == DesignerWorkspaceConstants.defaultStageZoom,
                      live.stagePan.x == 0, live.stagePan.y == 0,
                      bounds.minX.isFinite, bounds.minY.isFinite else { return }
                let zoom = live.stageZoom
                store.dispatch(.workspace(.stageViewportCommitted(
                    zoom: zoom,
                    pan: DesignerWorkspacePoint(
                        x: Double(bounds.minX) * (1 - zoom),
                        y: Double(bounds.minY) * (1 - zoom)
                    )
                )))
            }
        )
    }

    @ViewBuilder
    private func surface(state: NativeStudioState, input: NativeCanvasInput) -> some View {
        switch state.activeSurfaceKind {
        case .brushworkMetal:
            BrushworkMetalStageView(store: store, passes: passes)
        case .paperclipSwiftUI:
            PcSwiftUIStageView(
                tree: state.pcTree ?? Self.defaultSwiftUIPreviewTree,
                selection: state.selection,
                committedParamsByEntity: state.committedParamsByEntity,
                activeEditEntityId: state.activeEditEntityId,
                livePreviewParams: state.activeEditEntityId != nil ? state.inspectedParams : nil,
                input: input,
                dispatch: store.dispatch
            )
        case .paperclipHTML:
            if let builder = htmlSurfaceBuilder {
                builder(HtmlSurfaceContext(
                    url: state.studioEmbedURL,
                    selectedVirtId: state.selection.entityId,
                    zoom: state.workspace.stageZoom,
                    revision: state.surfaceRevision,
                    input: input,
                    onSelectVirtId: { virtId, additive in
                        store.dispatch(.layerSelected(entityId: virtId, mode: additive ? "toggle" : "replace"))
                    }
                ))
            } else {
                KitEmptyState(
                    icon: { KitGlyph(systemName: "globe", scale: .md) },
                    title: {
                        KitText(role: .body, tone: .primary, weight: .semibold) {
                            Text("HTML Surface Plugin Not Linked")
                        }
                    },
                    caption: {
                        KitText(role: .caption, tone: .muted) {
                            Text("Link DotworkDesignerWebSurface and pass htmlSurfaceBuilder to edit HTML / CSS .pc documents natively.")
                        }
                    },
                    action: { EmptyView() }
                )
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

// MARK: - Shared Kit Hosting Helpers (interaction + accessibility only; all visuals are compiled Kit)

/// SF Symbol stand-in for `kit-icons.pc` glyphs (the compiled `Icon*` views do not emit vector paths yet),
/// sized to the Kit icon scale (`xs` / `sm` / `md`). Decorative: the hosting control carries the label.
struct KitGlyph: View {
    enum Scale {
        case xs
        case sm
        case md
    }

    let systemName: String
    var scale: Scale = .sm

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: pointSize))
            .accessibilityHidden(true)
    }

    private var pointSize: CGFloat {
        switch scale {
        case .xs: return 10
        case .sm: return 12
        case .md: return 15
        }
    }
}

/// Compiled `KitIconButton` hosted in a real SwiftUI `Button` (action, optional shortcut, tooltip, VoiceOver).
struct ChromeIconButton: View {
    let systemImage: String
    let label: String
    var tone: KitIconButtonTone = .ghost
    var size: KitIconButtonSize = .pill
    var isOn: Bool? = nil
    var enabled: Bool = true
    /// Only applied where no app menu owns the key equivalent (see `menuOwnedShortcut`).
    var shortcut: KeyboardShortcut? = nil
    let action: @MainActor () -> Void

    var body: some View {
        if let shortcut {
            button.keyboardShortcut(shortcut)
        } else {
            button
        }
    }

    /// macOS: the app main menu owns these key equivalents (one source, no double-fire); iOS / iPadOS
    /// has no menu bar, so the hosting control keeps them for hardware keyboards.
    static func menuOwnedShortcut(_ shortcut: KeyboardShortcut) -> KeyboardShortcut? {
        #if os(macOS)
        return nil
        #else
        return shortcut
        #endif
    }

    private var button: some View {
        Button {
            action()
        } label: {
            KitIconButton(tone: tone, size: size) {
                KitGlyph(systemName: systemImage, scale: size == .xs ? .xs : .sm)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAddTraits(isOn == true ? .isSelected : [])
    }
}

/// Compiled `KitSegmentItem` hosted in a SwiftUI `Button` (used inside `KitSegmentBar`).
private struct SegmentChoice: View {
    let title: String
    let active: Bool
    var grow: Bool = false
    let action: @MainActor () -> Void

    var body: some View {
        Button {
            action()
        } label: {
            KitSegmentItem(active: active, grow: grow, icon: { EmptyView() }) {
                Text(title)
                    .lineLimit(1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

/// Workspace tool as a compiled `KitSegmentItem` (glyph-only) hosted in a SwiftUI `Button`.
private struct ToolSegmentChoice: View {
    let tool: DesignerWorkspaceTool
    let active: Bool
    let action: @MainActor () -> Void

    var body: some View {
        Button {
            action()
        } label: {
            KitSegmentItem(active: active, icon: { KitGlyph(systemName: Self.glyph(tool)) }) {
                EmptyView()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(Self.title(tool))
        .accessibilityLabel(Self.title(tool))
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private static func glyph(_ tool: DesignerWorkspaceTool) -> String {
        switch tool {
        case .select: return "cursorarrow"
        case .hand: return "hand.raised"
        case .box: return "rectangle"
        case .text: return "textformat"
        }
    }

    /// Display hint only; key handling is resolved by the Rust workspace keymap.
    private static func title(_ tool: DesignerWorkspaceTool) -> String {
        switch tool {
        case .select: return "Select (V)"
        case .hand: return "Hand (H)"
        case .box: return "Rectangle (R)"
        case .text: return "Text (T)"
        }
    }
}

struct SectionTitle: View {
    let text: String

    var body: some View {
        KitSectionTitle {
            Text(text).lineLimit(1)
        }
        .accessibilityAddTraits(.isHeader)
    }
}

/// The 1×16 hairline `sep` used between groups inside `KitTopModeBar` / `KitBottomDock` (`kit-chrome.pc`).
private struct ChromePillSeparator: View {
    @Environment(\.themeValues) private var theme

    var body: some View {
        theme.borderHairline
            .frame(width: 1, height: 16)
            .accessibilityHidden(true)
    }
}

// MARK: - Top Mode Bar (`StudioWorkspace.topBar` slot · `KitFloatingPill`)

private struct DesignerTopModeBar: View {
    let state: NativeStudioState
    @ObservedObject var shell: NativeShellPresentation
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private var isServerConnected: Bool {
        if case .connected = state.serverStatus { return true }
        return false
    }

    var body: some View {
        KitFloatingPill {
            ChromeIconButton(
                systemImage: "sidebar.left",
                label: state.leftPanelOpen ? "Hide Layers Panel" : "Show Layers Panel",
                tone: state.leftPanelOpen ? .active : .ghost,
                isOn: state.leftPanelOpen,
                shortcut: ChromeIconButton.menuOwnedShortcut(KeyboardShortcut("[", modifiers: .command))
            ) {
                dispatch(.toggleLeftPanel)
            }

            // Capability-negotiated stage surface switcher
            KitSegmentBar {
                ForEach(StageSurfaceKind.allCases, id: \.self) { kind in
                    SegmentChoice(title: kind.displayBadge, active: kind == state.activeSurfaceKind) {
                        dispatch(.surfaceKindSelected(kind))
                    }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Stage Surface")

            if state.activeSurfaceKind == .brushworkMetal && !state.scenes.isEmpty {
                ChromePillSeparator()
                KitSegmentBar {
                    ForEach(state.scenes, id: \.self) { scene in
                        SegmentChoice(title: scene, active: scene == state.activeSceneName) {
                            dispatch(.sceneSelected(scene))
                        }
                    }
                }
                .accessibilityElement(children: .contain)
                .accessibilityLabel("Scene")
            }

            ChromePillSeparator()

            if isServerConnected {
                KitBadge(tone: .live, icon: { EmptyView() }) {
                    Text("PAIRED")
                }
                .accessibilityLabel("Paired with dotwork-server")

                ChromeIconButton(
                    systemImage: "arrow.uturn.backward",
                    label: "Undo",
                    enabled: state.workspace.canUndo
                ) {
                    dispatch(.workspace(.undoRequested))
                }

                ChromeIconButton(
                    systemImage: "arrow.uturn.forward",
                    label: "Redo",
                    enabled: state.workspace.canRedo
                ) {
                    dispatch(.workspace(.redoRequested))
                }
            }

            if state.activeSurfaceKind == .brushworkMetal {
                ChromeIconButton(
                    systemImage: state.playing ? "pause.fill" : "play.fill",
                    label: state.playing ? "Pause" : "Play",
                    tone: state.playing ? .active : .ghost,
                    isOn: state.playing
                ) {
                    dispatch(.togglePlayback)
                }
            }

            ChromeIconButton(systemImage: "folder", label: "Project", isOn: shell.projectPanelOpen) {
                shell.projectPanelOpen = true
            }

            NativePreviewMenu(shell: shell)

            ChromeIconButton(systemImage: "keyboard", label: "Keyboard Shortcuts", isOn: shell.shortcutsOpen) {
                shell.shortcutsOpen = true
            }

            Button {
                dispatch(.toggleQuickFind)
            } label: {
                KitButton(
                    tone: .subtle,
                    size: .xs,
                    shape: .pill,
                    icon: { KitGlyph(systemName: "magnifyingglass", scale: .xs) }
                ) {
                    Text("Find")
                    KitKbd {
                        Text("⌘/")
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Quick Find (⌘/)")
            .accessibilityLabel("Quick Find")

            ChromeIconButton(
                systemImage: "sidebar.right",
                label: state.rightPanelOpen ? "Hide Inspector" : "Show Inspector",
                tone: state.rightPanelOpen ? .active : .ghost,
                isOn: state.rightPanelOpen,
                shortcut: ChromeIconButton.menuOwnedShortcut(KeyboardShortcut("]", modifiers: .command))
            ) {
                dispatch(.toggleRightPanel)
            }
        }
    }
}

// MARK: - Bottom Stage Dock (`StudioWorkspace.bottomDock` slot · `KitFloatingPill`)

private struct DesignerBottomDock: View {
    let state: NativeStudioState
    /// Measured world-space content bounds of the active native surface (`nil`: Fit unavailable).
    let contentBounds: CGRect?
    @ObservedObject var telemetry: NativeStageOverlayTelemetry
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private var zoomPercent: Int {
        Int((state.workspace.stageZoom * 100).rounded())
    }

    var body: some View {
        KitFloatingPill {
            KitSegmentBar {
                ForEach(DesignerWorkspaceTool.allCases, id: \.self) { tool in
                    ToolSegmentChoice(tool: tool, active: tool == state.workspace.effectiveTool) {
                        dispatch(.workspace(.toolSelected(tool: tool)))
                    }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Tools")

            ChromePillSeparator()

            ChromeIconButton(systemImage: "minus", label: "Zoom Out") {
                dispatch(.workspace(.stageZoomStepped(direction: .out, anchor: nil)))
            }

            KitText(role: .mono, tone: .secondary) {
                Text("\(zoomPercent)%")
            }
            .accessibilityLabel("Zoom")
            .accessibilityValue("\(zoomPercent) percent")

            ChromeIconButton(systemImage: "plus", label: "Zoom In") {
                dispatch(.workspace(.stageZoomStepped(direction: .in, anchor: nil)))
            }

            KitSegmentBar {
                SegmentChoice(title: "Fit", active: false) {
                    guard let bounds = contentBounds else { return }
                    dispatch(.workspace(.stageZoomFit(content: DesignerWorkspaceRect(
                        x: Double(bounds.minX),
                        y: Double(bounds.minY),
                        width: Double(bounds.width),
                        height: Double(bounds.height)
                    ))))
                }
                .disabled(contentBounds == nil)
                .help("Zoom to Fit")

                SegmentChoice(title: "100%", active: zoomPercent == 100) {
                    dispatch(.workspace(.stageZoomReset))
                }
                .help("Actual Size")
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Zoom Presets")

            ChromePillSeparator()

            switch state.activeSurfaceKind {
            case .paperclipHTML:
                KitText(role: .mono, tone: .secondary) {
                    Text(state.activePcPath ?? "No board selected")
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            case .brushworkMetal:
                KitBadge(tone: .motion, icon: { EmptyView() }) {
                    Text("METAL 120HZ")
                }
                KitText(role: .mono, tone: .primary, weight: .semibold) {
                    Text("\(Int(telemetry.fps.rounded())) FPS")
                }
                ChromePillSeparator()
                KitText(role: .small, tone: .secondary) {
                    Text("Scene: \(state.activeSceneName)")
                }
            case .paperclipSwiftUI:
                KitBadge(tone: .accent, icon: { EmptyView() }) {
                    Text("SWIFTUI STAGE")
                }
                KitText(role: .mono, tone: .secondary) {
                    Text(state.pcTree?.entry ?? "studio-workspace.pc")
                }
            }

            ChromePillSeparator()

            if case .connected(_, _, let rev) = state.serverStatus {
                KitText(role: .mono, tone: .muted) {
                    Text("rev \(rev)")
                }
            } else {
                KitText(role: .mono, tone: .muted) {
                    Text("\(state.committedHistory.count) tx")
                }
            }
        }
    }
}

// MARK: - Left Panel (`StudioWorkspace.leftPanel` slot · `KitPanel(placement: .left)`)

private struct DesignerLeftPanel: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void
    @Environment(\.themeValues) private var theme

    private var isServerConnected: Bool {
        if case .connected = state.serverStatus { return true }
        return false
    }

    private var footerLabel: String {
        state.activePcPath ?? (state.activeSurfaceKind == .brushworkMetal ? "Brushwork Book" : "Offline")
    }

    var body: some View {
        KitPanel(placement: .left) {
            KitPanelHeader(
                left: {
                    KitDot(tone: isServerConnected ? .live : .accent)
                        .accessibilityLabel(isServerConnected ? "Paired with dotwork-server" : "Offline")
                    KitText(role: .caption, tone: .primary, weight: .semibold) {
                        Text(state.documentTitle)
                            .lineLimit(1)
                    }
                },
                right: {
                    KitBadge(icon: { EmptyView() }) {
                        Text(state.leftTab == .layers
                            ? "\(state.activeLayerRows.count)"
                            : "\(state.pcFiles.count)")
                    }
                    ChromeIconButton(systemImage: "sidebar.left", label: "Hide Layers Panel", size: .xs) {
                        dispatch(.toggleLeftPanel)
                    }
                }
            )

            KitTabBar(spread: .even, trailing: { EmptyView() }) {
                ForEach(LeftSidebarTab.allCases, id: \.self) { tab in
                    let active = state.leftTab == tab
                    Button {
                        dispatch(.leftTabSelected(tab))
                    } label: {
                        KitTab(
                            active: active,
                            grow: true,
                            icon: { KitGlyph(systemName: tab == .layers ? "square.3.layers.3d" : "doc.text", scale: .xs) },
                            content: {
                                Text(tab == .layers ? "Layers" : "Files")
                                    .lineLimit(1)
                            }
                        )
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(tab.rawValue)
                    .accessibilityLabel(tab.rawValue)
                    .accessibilityAddTraits(active ? .isSelected : [])
                }
            }

            ScrollView {
                if state.leftTab == .layers {
                    layersSection
                } else {
                    filesSection
                }
            }

            KitPanelFooter(
                left: {
                    KitText(role: .small, tone: .muted) {
                        Text(footerLabel)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                },
                right: {
                    if !state.pcFiles.isEmpty {
                        KitBadge(icon: { EmptyView() }) {
                            Text("\(state.pcFiles.count) .pc")
                        }
                    }
                }
            )
        }
    }

    private var layersSection: some View {
        KitSection(
            title: { SectionTitle(text: "LAYERS") },
            actions: {
                if state.activeSurfaceKind != .brushworkMetal {
                    NativeInsertNodeButton(state: state, dispatch: dispatch)
                }
            }
        ) {
            NativeLayerTree(state: state, dispatch: dispatch)
        }
    }

    private var filesSection: some View {
        KitSection(
            title: { SectionTitle(text: "FILES") },
            actions: { EmptyView() }
        ) {
            if state.pcFiles.isEmpty {
                KitEmptyState(
                    icon: { KitGlyph(systemName: "doc.text", scale: .md) },
                    title: {
                        KitText(role: .caption, tone: .primary, weight: .semibold) {
                            Text("No .pc Files")
                        }
                    },
                    caption: {
                        KitText(role: .small, tone: .muted) {
                            Text("No .pc files in workspace")
                        }
                    },
                    action: { EmptyView() }
                )
            } else {
                LazyVStack(alignment: .leading, spacing: theme.space1) {
                    ForEach(state.pcFiles) { file in
                        FileTreeRowButton(file: file, active: file.path == state.activePcPath) {
                            dispatch(.pcFileSelected(file.path))
                        }
                    }
                }
            }
        }
    }
}

private struct FileTreeRowButton: View {
    let file: PcFileEntry
    let active: Bool
    let onSelect: @MainActor () -> Void
    @Environment(\.themeValues) private var theme

    var body: some View {
        Button {
            onSelect()
        } label: {
            KitTreeRow(
                state: active ? .selected : .idle,
                indent: .d0,
                icon: {
                    KitGlyph(systemName: "doc.richtext", scale: .xs)
                        .foregroundStyle(active ? theme.accent : theme.inkMuted)
                },
                label: {
                    Text(file.label)
                        .lineLimit(1)
                        .truncationMode(.middle)
                },
                meta: { EmptyView() }
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(file.path)
        .accessibilityLabel(file.label)
        .accessibilityHint(file.path)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

// MARK: - Right Design Inspector (`StudioWorkspace.rightPanel` slot · `KitPanel(placement: .right)`)

private struct DesignerInspectorPanel: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        KitPanel(placement: .right) {
            KitPanelHeader(
                left: {
                    SectionTitle(text: "INSPECTOR")
                        .lineLimit(1)
                },
                right: {
                    statusBadge
                    ChromeIconButton(systemImage: "sidebar.right", label: "Hide Inspector", size: .xs) {
                        dispatch(.toggleRightPanel)
                    }
                }
            )

            if state.activeSurfaceKind == .brushworkMetal {
                BrushworkInspectorBody(state: state, dispatch: dispatch)
            } else {
                PaperclipInspectorBody(state: state, dispatch: dispatch)
            }
        }
    }

    @ViewBuilder
    private var statusBadge: some View {
        if state.activeEditId != nil {
            KitBadge(tone: .warn, icon: { EmptyView() }) {
                Text("LIVE EDIT")
            }
        } else if let inspected = state.inspectedNode {
            KitBadge(tone: .accent, icon: { EmptyView() }) {
                Text(inspected.kind.uppercased())
            }
        } else {
            KitBadge(icon: { EmptyView() }) {
                Text("\(state.committedHistory.count) tx")
            }
        }
    }
}

private struct PaperclipInspectorBody: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        if let node = state.inspectedNode {
            ScrollView {
                PaperclipNodeInspector(node: node, activePcPath: state.activePcPath, dispatch: dispatch)
            }
        } else if let eid = state.selection.entityId {
            KitSection(
                title: { SectionTitle(text: "SELECTION") },
                actions: { EmptyView() }
            ) {
                KitText(role: .mono, tone: .primary, weight: .semibold) {
                    Text(eid)
                        .lineLimit(2)
                }
                KitText(role: .small, tone: .muted) {
                    Text("Fetching live styles from dotwork-server…")
                }
            }
        } else {
            KitEmptyState(
                icon: { KitGlyph(systemName: "cursorarrow.click.2", scale: .md) },
                title: {
                    KitText(role: .body, tone: .primary, weight: .semibold) {
                        Text("No Layer Selected")
                    }
                },
                caption: {
                    KitText(role: .caption, tone: .muted) {
                        Text("Click any element on the canvas or choose a layer in the sidebar to inspect and edit live CSS.")
                    }
                },
                action: { EmptyView() }
            )
        }
    }
}

// MARK: - Brushwork Entity Inspector

private struct BrushworkInspectorBody: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        if let eid = state.selection.entityId {
            let params = state.inspectedParams
            let provenance: KitFieldRowProvenance = state.committedParamsByEntity[eid] != nil ? .overridden : .default
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    KitSection(
                        title: { SectionTitle(text: "ENTITY") },
                        actions: {
                            Button {
                                dispatch(.resetEntityParams(entityId: eid))
                            } label: {
                                KitButton(tone: .ghost, size: .xs, icon: { EmptyView() }) {
                                    Text("Reset")
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Reset \(eid) parameters")
                        }
                    ) {
                        KitText(role: .caption, tone: .primary, weight: .semibold) {
                            Text(eid)
                                .lineLimit(1)
                        }
                    }

                    KitSection(
                        title: { SectionTitle(text: "TRANSFORM") },
                        actions: { EmptyView() }
                    ) {
                        ParamSliderRow(
                            label: "Scale",
                            value: params.scale,
                            range: 0.25...2.5,
                            format: "%.2fx",
                            provenance: provenance,
                            onScrub: { nextVal in
                                var next = params
                                next.scale = nextVal
                                dispatch(.paramScrubbed(entityId: eid, params: next))
                            },
                            onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                        )

                        ParamSliderRow(
                            label: "Opacity",
                            value: params.alpha,
                            range: 0.0...1.5,
                            format: "%.2f",
                            provenance: provenance,
                            onScrub: { nextVal in
                                var next = params
                                next.alpha = nextVal
                                dispatch(.paramScrubbed(entityId: eid, params: next))
                            },
                            onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                        )

                        ParamSliderRow(
                            label: "Offset X",
                            value: params.offsetX,
                            range: -0.5...0.5,
                            format: "%+.2f",
                            provenance: provenance,
                            onScrub: { nextVal in
                                var next = params
                                next.offsetX = nextVal
                                dispatch(.paramScrubbed(entityId: eid, params: next))
                            },
                            onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                        )

                        ParamSliderRow(
                            label: "Offset Y",
                            value: params.offsetY,
                            range: -0.5...0.5,
                            format: "%+.2f",
                            provenance: provenance,
                            onScrub: { nextVal in
                                var next = params
                                next.offsetY = nextVal
                                dispatch(.paramScrubbed(entityId: eid, params: next))
                            },
                            onCommit: { dispatch(.paramScrubEnded(entityId: eid)) }
                        )
                    }

                    if state.activeEditId != nil {
                        KitSection(
                            title: { SectionTitle(text: "LIVE EDIT") },
                            actions: {
                                Button {
                                    dispatch(.escapePressed)
                                } label: {
                                    KitButton(tone: .danger, size: .xs, icon: { EmptyView() }) {
                                        Text("Cancel (Esc)")
                                    }
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Cancel live edit")

                                Button {
                                    dispatch(.paramScrubEnded(entityId: eid))
                                } label: {
                                    KitButton(tone: .accent, size: .xs, icon: { EmptyView() }) {
                                        Text("Commit")
                                    }
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Commit live edit")
                            }
                        ) {
                            EmptyView()
                        }
                    }
                }
            }
        } else {
            KitEmptyState(
                icon: { KitGlyph(systemName: "paintbrush.pointed", scale: .md) },
                title: {
                    KitText(role: .body, tone: .primary, weight: .semibold) {
                        Text("No Brushwork Entity Selected")
                    }
                },
                caption: {
                    KitText(role: .caption, tone: .muted) {
                        Text("Click seagull, sailboat, or sky on the Metal stage, or pick an entity from Layers.")
                    }
                },
                action: { EmptyView() }
            )
        }
    }
}

private struct ParamSliderRow: View {
    let label: String
    let value: Float
    let range: ClosedRange<Float>
    let format: String
    let provenance: KitFieldRowProvenance
    let onScrub: (Float) -> Void
    let onCommit: () -> Void
    @Environment(\.themeValues) private var theme

    private var readout: String {
        String(format: format, value)
    }

    var body: some View {
        KitFieldRow(provenance: provenance, label: { Text(label) }) {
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
            .tint(theme.accent)
            .accessibilityLabel(label)
            .accessibilityValue(readout)

            KitText(role: .mono, tone: .secondary) {
                Text(readout)
            }
            .accessibilityHidden(true)
        }
    }
}

// MARK: - Inspector Field Controls (`KitFieldRow` + `KitInput` / `KitSegmentBar` / `KitBoxModel` / `KitColorField`)

private struct InspectorStyleField: View {
    let label: String
    let value: String
    let placeholder: String
    let provenance: KitFieldRowProvenance
    var isColor: Bool = false
    let onCommit: @MainActor (String) -> Void

    var body: some View {
        KitFieldRow(provenance: provenance, label: { Text(label) }) {
            if isColor {
                StyleColorInput(label: label, value: value, placeholder: placeholder, onCommit: onCommit)
            } else {
                StyleValueInput(label: label, value: value, placeholder: placeholder, onCommit: onCommit)
            }
        }
    }
}

/// Editable CSS value hosted in the compiled `KitInput` (focus drives the Kit `focused` state; Return commits).
struct StyleValueInput<Leading: View>: View {
    let label: String
    let value: String
    let placeholder: String
    let onCommit: @MainActor (String) -> Void
    private let leading: () -> Leading

    @State private var draft: String = ""
    @FocusState private var focused: Bool

    init(
        label: String,
        value: String,
        placeholder: String,
        onCommit: @escaping @MainActor (String) -> Void,
        @ViewBuilder leading: @escaping () -> Leading
    ) {
        self.label = label
        self.value = value
        self.placeholder = placeholder
        self.onCommit = onCommit
        self.leading = leading
    }

    var body: some View {
        KitInput(
            state: focused ? .focused : .idle,
            leading: leading,
            trailing: { EmptyView() }
        ) {
            TextField(placeholder, text: $draft)
                .textFieldStyle(.plain)
                .focused($focused)
                .onSubmit {
                    commit()
                }
                .accessibilityLabel(label)
        }
        .onAppear { draft = value }
        .onChange(of: value) { newValue in
            draft = newValue
        }
    }

    private func commit() {
        let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            onCommit(trimmed)
        }
    }
}

extension StyleValueInput where Leading == EmptyView {
    init(
        label: String,
        value: String,
        placeholder: String,
        onCommit: @escaping @MainActor (String) -> Void
    ) {
        self.init(label: label, value: value, placeholder: placeholder, onCommit: onCommit) {
            EmptyView()
        }
    }
}

/// CSS color value: editable `KitInput` whose leading `KitSwatch` opens a live `KitColorField` editor.
struct StyleColorInput: View {
    let label: String
    let value: String
    let placeholder: String
    let onCommit: @MainActor (String) -> Void

    @State private var pickerOpen = false

    var body: some View {
        StyleValueInput(label: label, value: value, placeholder: placeholder, onCommit: onCommit) {
            Button {
                pickerOpen.toggle()
            } label: {
                ColorValueSwatch(value: value)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Edit \(label) color")
            .accessibilityLabel("Edit \(label) color")
            .popover(isPresented: $pickerOpen, arrowEdge: .leading) {
                ColorEditorSidecar(
                    title: label,
                    initialValue: value,
                    onCommit: onCommit,
                    onClose: { pickerOpen = false }
                )
            }
        }
    }
}

/// Compiled `KitSwatch` filled with the live CSS value (falls back to the Kit `panel` tone when not a hex color).
private struct ColorValueSwatch: View {
    let value: String

    var body: some View {
        if let parsed = HSBA.parse(value) {
            KitSwatch(overrides: KitSwatchOverrides(
                root: PaperclipPartOverride(style: PaperclipStylePatch(background: parsed.color))
            ))
        } else {
            KitSwatch(tone: .panel)
        }
    }
}

/// Functional color editor: compiled `KitSidecar` + `KitColorField`. Dragging the spectrum sets
/// saturation/brightness, the hue rail sets hue, the alpha rail sets opacity; each gesture commits a
/// CSS hex value through `onCommit` (same `pcStyleEdited` path as the text field). Hex entry commits on Return.
private struct ColorEditorSidecar: View {
    let title: String
    let onCommit: @MainActor (String) -> Void
    let onClose: @MainActor () -> Void

    @State private var hsba: HSBA
    @State private var hexDraft: String
    @State private var dragRegion: ColorFieldRegion?
    @FocusState private var hexFocused: Bool
    @Environment(\.themeValues) private var theme

    init(
        title: String,
        initialValue: String,
        onCommit: @escaping @MainActor (String) -> Void,
        onClose: @escaping @MainActor () -> Void
    ) {
        self.title = title
        self.onCommit = onCommit
        self.onClose = onClose
        let parsed = HSBA.parse(initialValue)
        _hsba = State(initialValue: parsed ?? .white)
        _hexDraft = State(initialValue: parsed?.hexString ?? initialValue)
    }

    var body: some View {
        KitSidecar(
            title: {
                KitText(role: .caption, tone: .primary, weight: .semibold) {
                    Text(title)
                }
            },
            close: {
                ChromeIconButton(systemImage: "xmark", label: "Close \(title) color editor", size: .xs) {
                    onClose()
                }
            },
            footer: { EmptyView() }
        ) {
            KitColorField()
                .overlay(
                    GeometryReader { proxy in
                        Color.clear
                            .contentShape(Rectangle())
                            .gesture(fieldDrag(in: proxy.size))
                    }
                )
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(title) color")
                .accessibilityValue(hsba.hexString)
                .accessibilityHint("Drag the spectrum for saturation and brightness, the hue rail for hue, or the alpha rail for opacity. Swipe up or down to adjust hue.")
                .accessibilityAdjustableAction { direction in
                    adjustHue(direction)
                }

            KitFieldRow(provenance: .local, label: { Text("Hex") }) {
                KitInput(
                    state: hexFocused ? .focused : .idle,
                    leading: {
                        KitSwatch(overrides: KitSwatchOverrides(
                            root: PaperclipPartOverride(style: PaperclipStylePatch(background: hsba.color))
                        ))
                        .accessibilityHidden(true)
                    },
                    trailing: {
                        KitText(role: .mono, tone: .muted) {
                            Text("\(Int((hsba.a * 100).rounded()))%")
                        }
                        .accessibilityLabel("Opacity \(Int((hsba.a * 100).rounded())) percent")
                    }
                ) {
                    TextField("#rrggbb", text: $hexDraft)
                        .textFieldStyle(.plain)
                        .focused($hexFocused)
                        .onSubmit {
                            submitHex()
                        }
                        .accessibilityLabel("\(title) hex value")
                }
            }
        }
    }

    private func fieldDrag(in size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { drag in
                let region = dragRegion
                    ?? KitColorFieldGeometry.region(atY: drag.startLocation.y, height: size.height, gap: theme.space4)
                dragRegion = region
                apply(region, at: drag.location, in: size)
            }
            .onEnded { drag in
                let region = dragRegion
                    ?? KitColorFieldGeometry.region(atY: drag.startLocation.y, height: size.height, gap: theme.space4)
                apply(region, at: drag.location, in: size)
                dragRegion = nil
                onCommit(hsba.hexString)
            }
    }

    private func apply(_ region: ColorFieldRegion, at point: CGPoint, in size: CGSize) {
        let x = Self.unit(point.x / max(size.width, 1))
        switch region {
        case .spectrum:
            let spectrumHeight = KitColorFieldGeometry.spectrum
                * KitColorFieldGeometry.scale(height: size.height, gap: theme.space4)
            hsba.s = x
            hsba.b = 1 - Self.unit(point.y / max(spectrumHeight, 1))
        case .hue:
            hsba.h = x
        case .alpha:
            hsba.a = x
        }
        hexDraft = hsba.hexString
    }

    private func adjustHue(_ direction: AccessibilityAdjustmentDirection) {
        let step = 1.0 / 36.0
        switch direction {
        case .increment:
            hsba.h = (hsba.h + step).truncatingRemainder(dividingBy: 1)
        case .decrement:
            hsba.h = (hsba.h - step + 1).truncatingRemainder(dividingBy: 1)
        @unknown default:
            return
        }
        hexDraft = hsba.hexString
        onCommit(hsba.hexString)
    }

    private func submitHex() {
        guard let parsed = HSBA.parse(hexDraft) else { return }
        hsba = parsed
        hexDraft = parsed.hexString
        onCommit(parsed.hexString)
    }

    private static func unit(_ v: CGFloat) -> Double {
        Double(min(max(v, 0), 1))
    }
}

private enum ColorFieldRegion {
    case spectrum
    case hue
    case alpha
}

/// Part geometry declared by `KitColorField` in `kit-inputs.pc` (126px spectrum, 10px hue / alpha rails,
/// `kt.space4` column gap). Only used to route a drag to the part under the pointer; scaled to the measured
/// field height so it follows the compiled layout.
private enum KitColorFieldGeometry {
    static let spectrum: CGFloat = 126
    static let rail: CGFloat = 10

    static func scale(height: CGFloat, gap: CGFloat) -> CGFloat {
        let natural = spectrum + rail * 2 + gap * 2
        return height > 0 ? height / natural : 1
    }

    static func region(atY y: CGFloat, height: CGFloat, gap: CGFloat) -> ColorFieldRegion {
        let k = scale(height: height, gap: gap)
        if y < (spectrum + gap / 2) * k { return .spectrum }
        if y < (spectrum + gap + rail + gap / 2) * k { return .hue }
        return .alpha
    }
}

/// Pure hue / saturation / brightness / alpha model with CSS hex parsing and formatting.
private struct HSBA: Equatable {
    var h: Double
    var s: Double
    var b: Double
    var a: Double

    static let white = HSBA(h: 0, s: 0, b: 1, a: 1)

    var color: Color {
        Color(hue: h, saturation: s, brightness: b, opacity: a)
    }

    var hexString: String {
        let (red, green, blue) = rgb
        var out = "#" + Self.hexByte(red) + Self.hexByte(green) + Self.hexByte(blue)
        if a < 0.999 {
            out += Self.hexByte(a)
        }
        return out
    }

    private var rgb: (Double, Double, Double) {
        let wrapped = h - h.rounded(.down)
        let sector = wrapped * 6
        let index = Int(sector.rounded(.down)) % 6
        let f = sector - sector.rounded(.down)
        let p = b * (1 - s)
        let q = b * (1 - s * f)
        let t = b * (1 - s * (1 - f))
        switch index {
        case 0: return (b, t, p)
        case 1: return (q, b, p)
        case 2: return (p, b, t)
        case 3: return (p, q, b)
        case 4: return (t, p, b)
        default: return (b, p, q)
        }
    }

    static func parse(_ raw: String) -> HSBA? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("#") else { return nil }
        var digits = Array(trimmed.dropFirst())
        guard [3, 4, 6, 8].contains(digits.count), digits.allSatisfy(\.isHexDigit) else { return nil }
        if digits.count <= 4 {
            digits = digits.flatMap { [$0, $0] }
        }
        var channels: [Double] = []
        var index = 0
        while index + 1 < digits.count {
            guard let byte = UInt8(String(digits[index...(index + 1)]), radix: 16) else { return nil }
            channels.append(Double(byte) / 255)
            index += 2
        }
        guard channels.count >= 3 else { return nil }
        return fromRGB(
            red: channels[0],
            green: channels[1],
            blue: channels[2],
            alpha: channels.count > 3 ? channels[3] : 1
        )
    }

    private static func fromRGB(red: Double, green: Double, blue: Double, alpha: Double) -> HSBA {
        let maxC = max(red, green, blue)
        let minC = min(red, green, blue)
        let delta = maxC - minC
        var hue = 0.0
        if delta > 0 {
            if maxC == red {
                hue = (green - blue) / delta
            } else if maxC == green {
                hue = (blue - red) / delta + 2
            } else {
                hue = (red - green) / delta + 4
            }
            hue /= 6
            if hue < 0 { hue += 1 }
        }
        return HSBA(h: hue, s: maxC > 0 ? delta / maxC : 0, b: maxC, a: alpha)
    }

    private static func hexByte(_ unit: Double) -> String {
        let byte = Int((min(max(unit, 0), 1) * 255).rounded())
        let hex = String(byte, radix: 16)
        return hex.count == 1 ? "0" + hex : hex
    }
}

/// `display` / `flex-direction` choices as a compiled `KitSegmentBar` of `KitSegmentItem`s.
struct StyleSegmentBar: View {
    let label: String
    let options: [String]
    let selected: String
    let onSelect: @MainActor (String) -> Void

    var body: some View {
        KitSegmentBar(full: true) {
            ForEach(options, id: \.self) { option in
                SegmentChoice(title: option, active: selected.lowercased() == option, grow: true) {
                    onSelect(option)
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

/// Compiled `KitBoxModel` with every margin / padding side editable. Values come from `NativeBoxSides`
/// (structured `{ x, y }` maps, explicit side properties, tokens, shorthand — never raw JSON); a side edit
/// sends one `.setStyles` that rewrites only that side and keeps the authored shape.
struct InspectorBoxModel: View {
    let node: PcInspectedNodeSnapshot
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private var coreLabel: String {
        let width = CssPropertyInfo(node: node, property: "width").resolved
        let height = CssPropertyInfo(node: node, property: "height").resolved
        return "\(width.isEmpty ? "Auto" : width) × \(height.isEmpty ? "Auto" : height)"
    }

    var body: some View {
        let padding = NativeBoxSides.resolve(property: "padding", node: node)
        let margin = NativeBoxSides.resolve(property: "margin", node: node)
        KitBoxModel(
            marginTop: { side(.top, of: margin) },
            marginLeft: { side(.left, of: margin) },
            padTop: { side(.top, of: padding) },
            padLeft: { side(.left, of: padding) },
            core: {
                KitText(role: .mono, tone: .muted) {
                    Text(coreLabel)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                }
            },
            padRight: { side(.right, of: padding) },
            padBottom: { side(.bottom, of: padding) },
            marginRight: { side(.right, of: margin) },
            marginBottom: { side(.bottom, of: margin) }
        )
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Box model")
    }

    private func side(_ edge: NativeBoxEdge, of sides: NativeBoxSides) -> some View {
        let dispatch = dispatch
        return BoxSideField(
            label: "\(sides.property.capitalized) \(edge.rawValue)",
            resting: sides.restingDisplay(edge),
            authored: sides.display(edge)
        ) { newValue in
            guard let expr = NativeBoxSides.parseValue(newValue) else { return }
            dispatch(.pcAuthoring(.setStyles(sides.assignments(setting: edge, to: expr))))
        }
    }
}

/// One box-model side: compact fixed width, one line. At rest it shows the short resolved scalar
/// (`12px`); focusing swaps in the authored expression (`theme.spacing04`) for editing. Only Return
/// commits — losing focus discards the draft.
private struct BoxSideField: View {
    let label: String
    let resting: String
    let authored: String
    let onCommit: @MainActor (String) -> Void

    /// Compact side cell width (fits ~4 chars of `kt.fontMono` small); keeps the panel from widening.
    private static let cellWidth: CGFloat = 32

    @State private var draft: String = ""
    @FocusState private var focused: Bool

    var body: some View {
        TextField("0", text: $draft)
            .textFieldStyle(.plain)
            .multilineTextAlignment(.center)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(width: Self.cellWidth)
            .focused($focused)
            .onSubmit {
                commit()
                focused = false
            }
            .help(authored == resting || authored.isEmpty ? label : "\(label): \(authored) = \(resting)")
            .accessibilityLabel(label)
            .accessibilityValue(authored == resting || authored.isEmpty ? resting : "\(authored), \(resting)")
            .onAppear { draft = resting }
            .onChange(of: focused) { isFocused in
                draft = isFocused ? authored : resting
            }
            .onChange(of: resting) { newValue in
                if !focused { draft = newValue }
            }
    }

    private func commit() {
        let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed != authored else { return }
        onCommit(trimmed)
    }
}


// MARK: - Quick Find (`StudioWorkspace.overlays` slot · `KitModal`)

private struct DesignerQuickFindModal: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    @FocusState private var queryFocused: Bool
    @Environment(\.themeValues) private var theme

    private var resultSummary: String {
        let count = state.quickFindResults.count
        return count == 1 ? "1 result" : "\(count) results"
    }

    var body: some View {
        ZStack {
            theme.bgBackdrop
                .ignoresSafeArea()
                .onTapGesture {
                    dispatch(.escapePressed)
                }
                .accessibilityLabel("Dismiss Quick Find")
                .accessibilityAddTraits(.isButton)

            KitModal(
                size: .md,
                title: {
                    KitText(role: .body, tone: .primary, weight: .semibold) {
                        Text("Quick Find")
                    }
                },
                close: {
                    ChromeIconButton(systemImage: "xmark", label: "Close Quick Find", size: .xs) {
                        dispatch(.escapePressed)
                    }
                },
                footerLeft: {
                    KitText(role: .small, tone: .muted) {
                        Text(resultSummary)
                    }
                },
                footerRight: {
                    Button {
                        dispatch(.escapePressed)
                    } label: {
                        KitKbd {
                            Text("Esc")
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Close Quick Find")
                }
            ) {
                KitInput(
                    state: queryFocused ? .focused : .idle,
                    leading: { KitGlyph(systemName: "magnifyingglass") },
                    trailing: { EmptyView() }
                ) {
                    TextField(
                        "Jump to .pc file, component, scene, or command…",
                        text: Binding(
                            get: { state.quickFindQuery },
                            set: { dispatch(.quickFindQueryChanged($0)) }
                        )
                    )
                    .textFieldStyle(.plain)
                    .focused($queryFocused)
                    .accessibilityLabel("Quick Find")
                }

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: theme.space1) {
                        ForEach(state.quickFindResults) { hit in
                            QuickFindResultRow(hit: hit) {
                                dispatch(.executeQuickFindEntry(hit.id))
                            }
                        }
                    }
                }
                .frame(maxHeight: 300)
            }
            .accessibilityAddTraits(.isModal)
        }
    }
}

private struct QuickFindResultRow: View {
    let hit: NativeQuickFindEntry
    let onExecute: @MainActor () -> Void

    var body: some View {
        Button {
            onExecute()
        } label: {
            KitMenuItem(
                icon: { EmptyView() },
                label: {
                    Text(hit.name)
                        .lineLimit(1)
                },
                trailing: {
                    KitText(role: .mono, tone: .faint) {
                        Text(hit.path)
                            .lineLimit(1)
                            .truncationMode(.head)
                    }
                    if let bucket = hit.matchedBucketLabel {
                        KitBadge(tone: .prop, icon: { EmptyView() }) {
                            Text(bucket)
                        }
                    }
                    if let subtitle = hit.subtitle {
                        KitBadge(icon: { EmptyView() }) {
                            Text(subtitle)
                        }
                    }
                }
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(hit.name)
        .accessibilityHint(hit.path)
    }
}

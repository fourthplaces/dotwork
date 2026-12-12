import SwiftUI
#if os(macOS)
import AppKit
#endif

/// Native Apple SwiftUI stage renderer for `target swiftui` Paperclip (`.pc`) live layer trees.
/// Zero `WebKit`, pure SwiftUI `UI = f(state)`, direct click/tap picking into Rust `dotwork-designer-core`,
/// and live reversible `EditSession` transform/opacity preview.
///
/// Canvas gestures (marquee, box/text insert, move/reparent, resize, inline text edit) read the
/// host's `NativeCanvasInput` and emit committed `NativeCanvasAction`s only. Stage zoom/pan is
/// applied by the outer host, not here.
public struct PcSwiftUIStageView: View {
    public let tree: PcLayerTreeSnapshot
    public let selection: SelectionState
    public let committedParamsByEntity: [String: BrushworkEntityParams]
    public let activeEditEntityId: String?
    public let livePreviewParams: BrushworkEntityParams?
    public let input: NativeCanvasInput
    public let dispatch: @MainActor (NativeStudioEvent) -> Void

    @State private var frames = StageFrames()
    @State private var draft: CGRect?
    @State private var editing: StageTextEdit?
    @State private var scrubStyles: [String: [String: String]] = [:]

    public init(
        tree: PcLayerTreeSnapshot,
        selection: SelectionState,
        committedParamsByEntity: [String: BrushworkEntityParams],
        activeEditEntityId: String?,
        livePreviewParams: BrushworkEntityParams?,
        input: NativeCanvasInput = .init(),
        dispatch: @escaping @MainActor (NativeStudioEvent) -> Void
    ) {
        self.tree = tree
        self.selection = selection
        self.committedParamsByEntity = committedParamsByEntity
        self.activeEditEntityId = activeEditEntityId
        self.livePreviewParams = livePreviewParams
        self.input = input
        self.dispatch = dispatch
    }

    private var canvasActive: Bool {
        !input.interact && ["select", "box", "text"].contains(input.tool)
    }

    public var body: some View {
        let canvas = StageCanvas(
            input: input, roots: tree.nodes, frames: frames, editing: $editing, styleOverrides: scrubStyles
        )
        ScrollView([.horizontal, .vertical]) {
            HStack(alignment: .top, spacing: 28) {
                ForEach(tree.nodes) { rootNode in
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(spacing: 6) {
                            Text(rootNode.label)
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundColor(ThemeTokens.prose)
                            KitBadge(tone: .live, icon: { EmptyView() }, content: { Text("SWIFTUI") })
                        }
                        PcSwiftUINodeRenderer(
                            node: rootNode,
                            selection: selection,
                            committedParamsByEntity: committedParamsByEntity,
                            activeEditEntityId: activeEditEntityId,
                            livePreviewParams: livePreviewParams,
                            dispatch: dispatch,
                            canvas: canvas
                        )
                    }
                }
            }
            .padding(36)
            .frame(minWidth: 640, minHeight: 460, alignment: .topLeading)
            .overlay(alignment: .topLeading) {
                if let draft {
                    Rectangle()
                        .fill(ThemeTokens.accent.opacity(0.08))
                        .overlay(Rectangle().stroke(ThemeTokens.accent, lineWidth: 1))
                        .frame(width: draft.width, height: draft.height)
                        .offset(x: draft.minX, y: draft.minY)
                        .allowsHitTesting(false)
                }
            }
            .coordinateSpace(name: pcStageSpace)
            .onPreferenceChange(NodeFramesKey.self) { [frames] in frames.rects = $0 }
            .contentShape(Rectangle())
            .gesture(canvasDrag, including: canvasActive ? .all : .subviews)
        }
        .background(ThemeTokens.bgCanvas)
        .onAppear { attachScrubHost() }
        .onDisappear {
            input.cssScrub?.cancel()
            input.cssScrub?.detachHost(Self.scrubHostKey)
        }
        .gesture(
            TapGesture().onEnded { dispatch(.layerSelected(entityId: nil, mode: "replace")) },
            including: input.interact ? .subviews : .all
        )
    }

    private static let scrubHostKey = "swiftui"

    /// CSS scrub preview: a local style override per node; restore/release drop it.
    private func attachScrubHost() {
        let overrides = $scrubStyles
        input.cssScrub?.attachHost(Self.scrubHostKey) { command in
            switch command {
            case let .apply(id, property, value):
                overrides.wrappedValue[id, default: [:]][property] = value
            case let .restore(id, property), let .release(id, property):
                overrides.wrappedValue[id]?[property] = nil
                if overrides.wrappedValue[id]?.isEmpty == true { overrides.wrappedValue[id] = nil }
            }
        }
    }

    /// Marquee (select tool) or insert rubber band (box/text). `draft` is local visual state only.
    private var canvasDrag: some Gesture {
        DragGesture(minimumDistance: input.tool == "select" ? 4 : 0, coordinateSpace: .named(pcStageSpace))
            .onChanged { draft = rectBetween($0.startLocation, $0.location) }
            .onEnded { value in
                draft = nil
                let rect = rectBetween(value.startLocation, value.location)
                let rects = frames.rects
                if input.tool == "select" {
                    let ids = StageHit.contained(in: rect, nodes: tree.nodes, rects: rects)
                    input.emit(.marquee(ids: ids, additive: isShiftHeld()))
                } else {
                    let parent = StageHit.deepest(at: value.startLocation, in: tree.nodes, rects: rects) { !StageHit.isText($0) }
                    input.emit(.insert(parent: parent?.virtId, tool: input.tool, size: rect.size))
                }
            }
    }
}

private struct PcSwiftUINodeRenderer: View {
    let node: PcLayerNodeSnapshot
    let selection: SelectionState
    let committedParamsByEntity: [String: BrushworkEntityParams]
    let activeEditEntityId: String?
    let livePreviewParams: BrushworkEntityParams?
    let dispatch: @MainActor (NativeStudioEvent) -> Void
    let canvas: StageCanvas

    @GestureState private var moveOffset: CGSize = .zero
    @FocusState private var editorFocused: Bool

    private var effectiveParams: BrushworkEntityParams {
        if activeEditEntityId == node.virtId, let live = livePreviewParams {
            return live
        }
        return committedParamsByEntity[node.virtId] ?? .identity
    }

    private var isSelected: Bool {
        selection.entityIds.contains(node.virtId) || selection.entityId == node.virtId
    }

    /// Host-input selection drives move/resize affordances (highlight still follows `selection`).
    private var isInputSelected: Bool {
        canvas.selecting && canvas.input.selectedIds.contains(node.virtId)
    }

    var body: some View {
        let p = effectiveParams
        let styles = canvas.styles(for: node)
        let bgColor = PcSwiftUIStyleParser.parseColor(styles["background"] ?? styles["background-color"])
        let fgColor = PcSwiftUIStyleParser.parseColor(styles["color"]) ?? ThemeTokens.ink
        let pad = PcSwiftUIStyleParser.parseLength(styles["padding"]) ?? (node.kind == "component" ? 18 : 8)
        let radius = PcSwiftUIStyleParser.parseLength(styles["border-radius"] ?? styles["radius"]) ?? (node.kind == "component" ? 14 : 6)
        let gap = PcSwiftUIStyleParser.parseLength(styles["gap"]) ?? 8
        let fontSize = PcSwiftUIStyleParser.parseLength(styles["font-size"] ?? styles["fontSize"]) ?? 13
        let styleOpacity = Double(styles["opacity"] ?? "") ?? 1.0
        let width = PcSwiftUIStyleParser.parseLength(styles["width"])
        let height = PcSwiftUIStyleParser.parseLength(styles["height"])
        let isHorizontal = (node.tag == "HStack") || (styles["flex-direction"] == "row") || (styles["flexDirection"] == "row")
        let isText = StageHit.isText(node)

        Group {
            if let edit = Binding(canvas.editing), edit.wrappedValue.id == node.virtId {
                TextField("", text: edit.text)
                    .textFieldStyle(.plain)
                    .font(.system(size: fontSize))
                    .foregroundColor(fgColor)
                    .padding(pad)
                    .focused($editorFocused)
                    .onAppear { editorFocused = true }
                    .onSubmit { endEdit(commit: true) }
                    #if os(macOS)
                    .onExitCommand { endEdit(commit: false) }
                    #endif
            } else if isText {
                Text(node.textContent ?? node.label)
                    .font(.system(size: fontSize, weight: styles["font-weight"] == "700" || styles["font-weight"] == "600" ? .semibold : .regular))
                    .foregroundColor(fgColor)
                    .padding(pad)
                    .background(bgColor ?? Color.clear)
                    .cornerRadius(radius)
            } else if isHorizontal {
                HStack(alignment: .center, spacing: gap) {
                    childViews
                }
                .padding(pad)
                .frame(width: width, height: height, alignment: .leading)
                .background(bgColor ?? (node.kind == "component" ? ThemeTokens.surface : ThemeTokens.bgWell))
                .cornerRadius(radius)
            } else {
                VStack(alignment: .leading, spacing: gap) {
                    if node.children.isEmpty, let text = node.textContent {
                        Text(text)
                            .font(.system(size: fontSize))
                            .foregroundColor(fgColor)
                    } else {
                        childViews
                    }
                }
                .padding(pad)
                .frame(width: width, height: height, alignment: .topLeading)
                .background(bgColor ?? (node.kind == "component" ? ThemeTokens.surface : ThemeTokens.bgWell))
                .cornerRadius(radius)
            }
        }
        .overlay(
            RoundedRectangle(cornerRadius: radius)
                .stroke(isSelected ? ThemeTokens.accent : ThemeTokens.borderHairline, lineWidth: isSelected ? 2 : 1)
        )
        .overlay(alignment: .topLeading) {
            if isSelected {
                Text(node.label)
                    .font(.system(size: 9, weight: .bold, design: .monospaced))
                    .foregroundColor(ThemeTokens.bg)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 2)
                    .background(ThemeTokens.accent)
                    .cornerRadius(3)
                    .offset(y: -18)
            }
        }
        .overlay {
            if isInputSelected {
                GeometryReader { geo in
                    ResizeHandles(size: geo.size) { canvas.input.emit(.resize(id: node.virtId, size: $0)) }
                }
            }
        }
        .background(
            GeometryReader { geo in
                Color.clear.preference(key: NodeFramesKey.self, value: [node.virtId: geo.frame(in: .named(pcStageSpace))])
            }
        )
        .scaleEffect(CGFloat(p.scale))
        .opacity(max(0.0, min(1.0, styleOpacity * Double(p.alpha))))
        .offset(x: CGFloat(p.offsetX) * 240.0, y: CGFloat(p.offsetY) * 240.0)
        .offset(moveOffset)
        .contentShape(Rectangle())
        .gesture(moveGesture, including: isInputSelected ? .all : .subviews)
        .gesture(
            TapGesture(count: 2).onEnded { beginEdit() },
            including: canvas.selecting && isText ? .all : .subviews
        )
        .gesture(
            TapGesture().onEnded {
                dispatch(.layerSelected(entityId: node.virtId, mode: isShiftHeld() ? "toggle" : "replace"))
            },
            including: canvas.selecting ? .all : .subviews
        )
    }

    @ViewBuilder
    private var childViews: some View {
        ForEach(node.children) { child in
            PcSwiftUINodeRenderer(
                node: child,
                selection: selection,
                committedParamsByEntity: committedParamsByEntity,
                activeEditEntityId: activeEditEntityId,
                livePreviewParams: livePreviewParams,
                dispatch: dispatch,
                canvas: canvas
            )
        }
    }

    /// Drag a selected node; on release emit one `move` relative to the node under the pointer
    /// (top/bottom quarter → before/after, middle of a non-text node → inside).
    private var moveGesture: some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(pcStageSpace))
            .updating($moveOffset) { value, state, _ in state = value.translation }
            .onEnded { value in
                let point = value.location
                let rects = canvas.frames.rects
                guard let target = StageHit.deepest(at: point, in: canvas.roots, rects: rects, include: { $0.virtId != node.virtId }),
                      let rect = rects[target.virtId] else { return }
                let f = (point.y - rect.minY) / max(1, rect.height)
                let position = !StageHit.isText(target) && f > 0.25 && f < 0.75 ? "inside" : (f < 0.5 ? "before" : "after")
                canvas.input.emit(.move(id: node.virtId, target: target.virtId, position: position))
            }
    }

    private func beginEdit() {
        let text = node.textContent ?? node.label
        canvas.editing.wrappedValue = StageTextEdit(id: node.virtId, original: text, text: text)
    }

    /// Clears edit state before emitting, so submit + exit can never double-send.
    private func endEdit(commit: Bool) {
        guard let edit = canvas.editing.wrappedValue, edit.id == node.virtId else { return }
        canvas.editing.wrappedValue = nil
        if commit, edit.text != edit.original {
            canvas.input.emit(.setText(id: edit.id, value: edit.text))
        }
    }
}

/// Right / bottom / corner resize handles; dashed preview while dragging, one `commit` on release.
private struct ResizeHandles: View {
    let size: CGSize
    let commit: @MainActor (CGSize) -> Void
    @GestureState private var preview: CGSize?

    var body: some View {
        ZStack(alignment: .topLeading) {
            if let preview {
                Rectangle()
                    .stroke(ThemeTokens.accent, style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
                    .frame(width: preview.width, height: preview.height)
                    .allowsHitTesting(false)
            }
            handle(CGVector(dx: 1, dy: 0))
            handle(CGVector(dx: 0, dy: 1))
            handle(CGVector(dx: 1, dy: 1))
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
    }

    private func handle(_ axis: CGVector) -> some View {
        RoundedRectangle(cornerRadius: 2)
            .fill(ThemeTokens.bg)
            .overlay(RoundedRectangle(cornerRadius: 2).stroke(ThemeTokens.accent, lineWidth: 1.5))
            .frame(width: 8, height: 8)
            .position(x: axis.dx == 1 ? size.width : size.width / 2, y: axis.dy == 1 ? size.height : size.height / 2)
            .gesture(
                DragGesture(minimumDistance: 1)
                    .updating($preview) { value, state, _ in state = resized(value.translation, axis) }
                    .onEnded { commit(resized($0.translation, axis)) }
            )
    }

    private func resized(_ t: CGSize, _ axis: CGVector) -> CGSize {
        CGSize(width: max(1, size.width + t.width * axis.dx), height: max(1, size.height + t.height * axis.dy))
    }
}

private let pcStageSpace = "dwPcStage"

private struct StageCanvas {
    let input: NativeCanvasInput
    let roots: [PcLayerNodeSnapshot]
    let frames: StageFrames
    let editing: Binding<StageTextEdit?>
    /// Live CSS scrub preview overrides (`virtId → property → value`); local only, never committed.
    let styleOverrides: [String: [String: String]]

    func styles(for node: PcLayerNodeSnapshot) -> [String: String] {
        guard let override = styleOverrides[node.virtId] else { return node.styles }
        return node.styles.merging(override) { $1 }
    }
    var selecting: Bool { !input.interact && input.tool == "select" }
}

private struct StageTextEdit: Equatable {
    let id: String
    let original: String
    var text: String
}

/// Node frames in `pcStageSpace`, read only when a gesture ends (never drives re-render).
/// Written from `onPreferenceChange` on the main thread.
private final class StageFrames: @unchecked Sendable {
    var rects: [String: CGRect] = [:]
}

private struct NodeFramesKey: PreferenceKey {
    static let defaultValue: [String: CGRect] = [:]
    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {
        value.merge(nextValue()) { $1 }
    }
}

private enum StageHit {
    static func isText(_ node: PcLayerNodeSnapshot) -> Bool { node.kind == "text" || node.tag == "Text" }

    /// Deepest (topmost-sibling-first) node containing `point`; subtrees failing `include` are pruned.
    static func deepest(
        at point: CGPoint,
        in nodes: [PcLayerNodeSnapshot],
        rects: [String: CGRect],
        include: (PcLayerNodeSnapshot) -> Bool
    ) -> PcLayerNodeSnapshot? {
        for node in nodes.reversed() where include(node) {
            guard let rect = rects[node.virtId], rect.contains(point) else { continue }
            return deepest(at: point, in: node.children, rects: rects, include: include) ?? node
        }
        return nil
    }

    /// Outermost nodes fully inside `rect`.
    static func contained(in rect: CGRect, nodes: [PcLayerNodeSnapshot], rects: [String: CGRect]) -> [String] {
        nodes.flatMap { node -> [String] in
            if let r = rects[node.virtId], rect.contains(r) { return [node.virtId] }
            return contained(in: rect, nodes: node.children, rects: rects)
        }
    }
}

private func rectBetween(_ a: CGPoint, _ b: CGPoint) -> CGRect {
    CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
}

@MainActor
private func isShiftHeld() -> Bool {
    #if os(macOS)
    NSEvent.modifierFlags.contains(.shift)
    #else
    false
    #endif
}

enum PcSwiftUIStyleParser {
    static func parseLength(_ raw: String?) -> CGFloat? {
        guard let raw else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.hasSuffix("px") {
            return Double(trimmed.dropLast(2)).map { CGFloat($0) }
        }
        return Double(trimmed).map { CGFloat($0) }
    }

    static func parseColor(_ raw: String?) -> Color? {
        guard let raw else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("#") else { return nil }
        let hex = String(trimmed.dropFirst())
        guard hex.count == 6, let val = UInt32(hex, radix: 16) else { return nil }
        let r = Double((val >> 16) & 0xFF) / 255.0
        let g = Double((val >> 8) & 0xFF) / 255.0
        let b = Double(val & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }
}

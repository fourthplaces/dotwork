import SwiftUI

/// Native Apple SwiftUI stage renderer for `target swiftui` Paperclip (`.pc`) live layer trees.
/// Zero `WebKit`, pure SwiftUI `UI = f(state)`, direct click/tap picking into Rust `dotwork-designer-core`,
/// and live reversible `EditSession` transform/opacity preview.
public struct PcSwiftUIStageView: View {
    public let tree: PcLayerTreeSnapshot
    public let selection: SelectionState
    public let committedParamsByEntity: [String: BrushworkEntityParams]
    public let activeEditEntityId: String?
    public let livePreviewParams: BrushworkEntityParams?
    public let dispatch: @MainActor (NativeStudioEvent) -> Void

    public init(
        tree: PcLayerTreeSnapshot,
        selection: SelectionState,
        committedParamsByEntity: [String: BrushworkEntityParams],
        activeEditEntityId: String?,
        livePreviewParams: BrushworkEntityParams?,
        dispatch: @escaping @MainActor (NativeStudioEvent) -> Void
    ) {
        self.tree = tree
        self.selection = selection
        self.committedParamsByEntity = committedParamsByEntity
        self.activeEditEntityId = activeEditEntityId
        self.livePreviewParams = livePreviewParams
        self.dispatch = dispatch
    }

    public var body: some View {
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
                            dispatch: dispatch
                        )
                    }
                }
            }
            .padding(36)
            .frame(minWidth: 640, minHeight: 460, alignment: .topLeading)
        }
        .background(ThemeTokens.bgCanvas)
        .onTapGesture {
            dispatch(.layerSelected(entityId: nil, mode: "replace"))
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

    private var effectiveParams: BrushworkEntityParams {
        if activeEditEntityId == node.virtId, let live = livePreviewParams {
            return live
        }
        return committedParamsByEntity[node.virtId] ?? .identity
    }

    private var isSelected: Bool {
        selection.entityIds.contains(node.virtId) || selection.entityId == node.virtId
    }

    var body: some View {
        let p = effectiveParams
        let bgColor = PcSwiftUIStyleParser.parseColor(node.styles["background"] ?? node.styles["background-color"])
        let fgColor = PcSwiftUIStyleParser.parseColor(node.styles["color"]) ?? ThemeTokens.ink
        let pad = PcSwiftUIStyleParser.parseLength(node.styles["padding"]) ?? (node.kind == "component" ? 18 : 8)
        let radius = PcSwiftUIStyleParser.parseLength(node.styles["border-radius"] ?? node.styles["radius"]) ?? (node.kind == "component" ? 14 : 6)
        let gap = PcSwiftUIStyleParser.parseLength(node.styles["gap"]) ?? 8
        let fontSize = PcSwiftUIStyleParser.parseLength(node.styles["font-size"] ?? node.styles["fontSize"]) ?? 13
        let styleOpacity = Double(node.styles["opacity"] ?? "") ?? 1.0
        let width = PcSwiftUIStyleParser.parseLength(node.styles["width"])
        let height = PcSwiftUIStyleParser.parseLength(node.styles["height"])
        let isHorizontal = (node.tag == "HStack") || (node.styles["flex-direction"] == "row") || (node.styles["flexDirection"] == "row")

        Group {
            if node.kind == "text" || node.tag == "Text" {
                Text(node.textContent ?? node.label)
                    .font(.system(size: fontSize, weight: node.styles["font-weight"] == "700" || node.styles["font-weight"] == "600" ? .semibold : .regular))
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
        .scaleEffect(CGFloat(p.scale))
        .opacity(max(0.0, min(1.0, styleOpacity * Double(p.alpha))))
        .offset(x: CGFloat(p.offsetX) * 240.0, y: CGFloat(p.offsetY) * 240.0)
        .contentShape(Rectangle())
        .onTapGesture {
            dispatch(.layerSelected(entityId: node.virtId, mode: "replace"))
        }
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
                dispatch: dispatch
            )
        }
    }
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

import SwiftUI
import LayerThingEngine

/// One node of the node view: a title, an optional note, and its dials as the panel's own rows,
/// so editing on a node is editing in the panel. Hovering a node highlights its rows in the panel;
/// hovering a row in the panel outlines its node. Zoomed out below `GraphZoom.compactBelow`, the card
/// shows its title only, large enough to read, and its rows take no clicks.
struct GraphNodeCard: View {
    let node: GraphSpec.Node
    let canvas: CanvasModel
    let viewport: GraphViewport
    /// Titles of the nodes wired into and out of this one, for VoiceOver.
    let from: [String]
    let to: [String]
    /// A click on the title focuses the graph.
    var onFocus: () -> Void = {}

    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 10)
        let compact = viewport.isCompact
        // The full card is always laid out, so its measured height and the layout stay put across the zoom.
        VStack(alignment: .leading, spacing: 0) {
            Text(node.title)
                .font(.subheadline.bold())
                .lineLimit(1)
                .padding(.horizontal, 12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(height: GraphLayout.titleHeight)
                .contentShape(.rect)
                .onTapGesture(perform: onFocus)
                .accessibilityAddTraits(.isHeader)
            if node.note != nil || !entries.isEmpty {
                Divider()
                VStack(alignment: .leading, spacing: 12) {
                    if let note = node.note {
                        Text(note)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    ForEach(entries, id: \.id) { entry in
                        if let spec = entry.spec {
                            DialRow(spec: spec, canvas: canvas)
                        } else {
                            UnknownDialRow(id: entry.id)
                        }
                    }
                }
                .padding(12)
                // The rows of the node under the pointer would all light up; the panel's are enough.
                .environment(\.showsDialHighlight, !hovering)
            }
        }
        .opacity(compact ? 0 : 1)
        .accessibilityHidden(compact)
        .overlay(alignment: .topLeading) {
            if compact { CompactTitle(title: node.title, viewport: viewport) }
        }
        .background(SwiftUI.Color(nsColor: .windowBackgroundColor), in: shape)
        .overlay {
            shape.strokeBorder(isHighlighted ? AnyShapeStyle(.tint) : AnyShapeStyle(.separator), lineWidth: isHighlighted ? 2 : 1)
        }
        // Too small to aim at: clicks and drags go to the background, which focuses and pans.
        .allowsHitTesting(!compact)
        .onHover { inside in
            hovering = inside
            let ids = Set(node.dials)
            if inside { canvas.highlightedDials = ids } else if canvas.highlightedDials == ids { canvas.highlightedDials = [] }
        }
        // A row inside lights only itself while hovered and clears on the way out; the node keeps its own
        // highlight while the pointer is anywhere inside it.
        .onChange(of: canvas.highlightedDials) { _, dials in
            let ids = Set(node.dials)
            if hovering, dials != ids { canvas.highlightedDials = ids }
        }
        // A card that stops taking the pointer may never hear it leave.
        .onChange(of: compact) { _, compact in
            guard compact, hovering else { return }
            hovering = false
            if canvas.highlightedDials == Set(node.dials) { canvas.highlightedDials = [] }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(node.title)
        .accessibilityValue(wiring)
    }

    /// The node's dials in its order: ones the canvas knows, and ids it doesn't, marked.
    /// Hidden dials stay hidden here too.
    private var entries: [(id: String, spec: DialSpec?)] {
        node.dials.compactMap { id in
            guard let spec = canvas.spec(for: id) else { return (id, nil) }
            return spec.hidden == true ? nil : (id, spec)
        }
    }

    /// A row elsewhere is hovered and this node holds that dial.
    private var isHighlighted: Bool {
        !hovering && !canvas.highlightedDials.isDisjoint(with: node.dials)
    }

    /// "From Path and Inks. To Riso print."
    private var wiring: String {
        var parts: [String] = []
        if !from.isEmpty { parts.append("From \(from.formatted(.list(type: .and))).") }
        if !to.isEmpty { parts.append("To \(to.formatted(.list(type: .and))).") }
        return parts.joined(separator: " ")
    }
}

/// A card's title when zoomed out: sized to read at about the panel's text size on screen.
private struct CompactTitle: View {
    let title: String
    let viewport: GraphViewport

    var body: some View {
        let scale = 1 / max(viewport.magnification, 0.05)
        Text(title)
            .font(.system(size: 12 * scale, weight: .semibold))
            .lineLimit(3)
            .minimumScaleFactor(0.5)
            .padding(6 * scale)
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .accessibilityHidden(true)
    }
}

/// A dial id graph.json names that the look doesn't have.
private struct UnknownDialRow: View {
    let id: String

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "exclamationmark.triangle.fill")
                .symbolRenderingMode(.multicolor)
                .accessibilityHidden(true)
            Text(id)
                .font(.subheadline.monospaced())
                .lineLimit(1)
            Spacer(minLength: 4)
            Text("Not in the look")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .help("graph.json names a dial the look doesn't have")
        .accessibilityElement(children: .combine)
    }
}

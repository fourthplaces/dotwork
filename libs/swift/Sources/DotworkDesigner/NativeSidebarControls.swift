import Foundation
import SwiftUI

/// Collapsible Paperclip layer tree hosted in compiled `KitTreeRow`s.
///
/// - Selection is always by `virtId` (`.layerSelected`); every structural edit is a single
///   `.pcAuthoring(NativePcAuthoringIntent)` that the reducer validates and plans.
/// - Disclosure / rename draft / in-flight drag source are view-local presentation state only.
/// - Selecting a layer (canvas, Quick Find, or sidebar) expands its collapsed ancestors and scrolls it into view.
struct NativeLayerTree: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    @State private var collapsed: Set<String> = []
    @State private var renamingVirtId: String?
    @State private var renameDraft = ""
    @State private var draggingVirtId: String?
    @FocusState private var renameFocused: Bool
    @Environment(\.themeValues) private var theme

    /// Drop hit-band math only (`KitTreeRow` height is `kt.controlSm`); never used for styling.
    private static let rowHitHeight: CGFloat = 26

    var body: some View {
        let rows = state.activeLayerRows
        let parents = Self.parentIds(rows)
        ScrollViewReader { proxy in
            // Lazy: real documents carry 700+ layer rows.
            LazyVStack(alignment: .leading, spacing: theme.space1) {
                ForEach(Self.visibleRows(rows, collapsed: collapsed)) { row in
                    rowView(row, hasChildren: parents.contains(row.virtId))
                        .id(row.virtId)
                }
            }
            .onAppear { reveal(state.selection.entityId, proxy: proxy) }
            .onChange(of: state.selection.entityId) { virtId in
                reveal(virtId, proxy: proxy)
            }
            .onChange(of: renameFocused) { focused in
                if !focused { renamingVirtId = nil }
            }
        }
    }

    // MARK: Row

    @ViewBuilder
    private func rowView(_ row: NativeLayerRowItem, hasChildren: Bool) -> some View {
        let selected = state.selection.entityIds.contains(row.virtId)
        let isCollapsed = collapsed.contains(row.virtId)
        KitTreeRow(
            state: selected ? .selected : .idle,
            indent: LayerGlyph.indent(forDepth: row.depth),
            icon: {
                disclosure(row, hasChildren: hasChildren, isCollapsed: isCollapsed)
                KitGlyph(systemName: LayerGlyph.iconName(for: row.kind), scale: .xs)
                    .foregroundStyle(LayerGlyph.color(for: row.kind, selected: selected, theme: theme))
            },
            label: { label(row) },
            meta: {
                if state.committedParamsByEntity[row.virtId] != nil {
                    KitDot(tone: .prop)
                }
            }
        )
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { beginRename(row) }
        .onTapGesture { select(row.virtId) }
        .contextMenu { contextActions(row) }
        .onDrag {
            draggingVirtId = row.virtId
            return Self.layerDragProvider(virtId: row.virtId)
        }
        // Only our process-local layer type is accepted; external text / files never trigger moves.
        .onDrop(of: [.init(importedAs: Self.layerDragType)], isTargeted: nil) { providers, location in
            drop(providers, on: row, at: location)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(row.label), \(row.kind)")
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { select(row.virtId) }
        .accessibilityAction(named: isCollapsed ? "Expand" : "Collapse") {
            if hasChildren { toggle(row.virtId) }
        }
        .accessibilityAction(named: "Rename") { beginRename(row) }
    }

    @ViewBuilder
    private func disclosure(_ row: NativeLayerRowItem, hasChildren: Bool, isCollapsed: Bool) -> some View {
        if hasChildren {
            Button {
                toggle(row.virtId)
            } label: {
                KitGlyph(systemName: isCollapsed ? "chevron.right" : "chevron.down", scale: .xs)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(isCollapsed ? "Expand" : "Collapse")
        } else {
            KitGlyph(systemName: "chevron.right", scale: .xs)
                .hidden()
        }
    }

    @ViewBuilder
    private func label(_ row: NativeLayerRowItem) -> some View {
        if renamingVirtId == row.virtId {
            TextField("Layer name", text: $renameDraft)
                .textFieldStyle(.plain)
                .focused($renameFocused)
                .onSubmit { commitRename() }
                .onAppear { renameFocused = true }
                .accessibilityLabel("Rename \(row.label)")
        } else {
            Text(row.label)
                .lineLimit(1)
                .truncationMode(.tail)
        }
    }

    @ViewBuilder
    private func contextActions(_ row: NativeLayerRowItem) -> some View {
        Button("Rename") { beginRename(row) }
        Button("Duplicate") { act(on: row, .duplicate) }
        Button("Wrap in Box") { act(on: row, .wrap) }
        Button("Unwrap") { act(on: row, .unwrap) }
        if canMove(state.selection.entityId, onto: row.virtId) {
            Divider()
            Button("Move Selection Before") {
                author(.move(virtId: nil, targetVirtId: row.virtId, position: .before))
            }
            Button("Move Selection After") {
                author(.move(virtId: nil, targetVirtId: row.virtId, position: .after))
            }
            Button("Move Selection Into") {
                author(.move(virtId: nil, targetVirtId: row.virtId, position: .inside))
            }
        }
        Divider()
        Button("Delete", role: .destructive) { act(on: row, .delete) }
    }

    // MARK: Actions

    private func author(_ intent: NativePcAuthoringIntent) {
        dispatch(.pcAuthoring(intent))
    }

    private func select(_ virtId: String) {
        dispatch(.layerSelected(entityId: virtId, mode: "replace"))
    }

    /// Selection-scoped intents (duplicate / delete / wrap / unwrap / rename) target the clicked row.
    private func act(on row: NativeLayerRowItem, _ intent: NativePcAuthoringIntent) {
        if state.selection.entityId != row.virtId || state.selection.entityIds.count != 1 {
            select(row.virtId)
        }
        author(intent)
    }

    private func toggle(_ virtId: String) {
        if collapsed.contains(virtId) {
            collapsed.remove(virtId)
        } else {
            collapsed.insert(virtId)
        }
    }

    private func beginRename(_ row: NativeLayerRowItem) {
        select(row.virtId)
        renameDraft = row.label
        renamingVirtId = row.virtId
    }

    private func commitRename() {
        guard let virtId = renamingVirtId else { return }
        renamingVirtId = nil
        let name = renameDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let current = state.activeLayerRows.first { $0.virtId == virtId }?.label
        guard !name.isEmpty, name != current,
              let row = state.activeLayerRows.first(where: { $0.virtId == virtId }) else { return }
        act(on: row, .rename(name))
    }

    /// Valid move: a source other than the target that is not one of the target's ancestors.
    private func canMove(_ source: String?, onto target: String) -> Bool {
        guard let source, source != target else { return false }
        if let tree = state.pcTree, tree.isAncestor(source, of: target) { return false }
        return true
    }

    /// Top third: before · middle: into · bottom third: after. The move is only dispatched when the
    /// dropped payload is exactly the drag this tree started, and the target is still a valid destination.
    private func drop(_ providers: [NSItemProvider], on row: NativeLayerRowItem, at location: CGPoint) -> Bool {
        let expected = draggingVirtId
        draggingVirtId = nil
        guard let source = expected,
              state.activeLayerRows.contains(where: { $0.virtId == row.virtId }),
              canMove(source, onto: row.virtId),
              providers.count == 1,
              let provider = providers.first,
              provider.hasItemConformingToTypeIdentifier(Self.layerDragType) else { return false }
        let band = Self.rowHitHeight / 3
        let position: PcMovePosition = location.y < band ? .before : (location.y > band * 2 ? .after : .inside)
        let intent = NativePcAuthoringIntent.move(virtId: source, targetVirtId: row.virtId, position: position)
        let dispatch = dispatch
        _ = provider.loadDataRepresentation(forTypeIdentifier: Self.layerDragType) { data, _ in
            guard let data, String(decoding: data, as: UTF8.self) == source else { return }
            Task { @MainActor in
                dispatch(.pcAuthoring(intent))
            }
        }
        return true
    }

    /// Process-local drag type: never exported to other apps, never matches external text.
    static let layerDragType = "dev.dotwork.designer.layer-virtid"

    static func layerDragProvider(virtId: String) -> NSItemProvider {
        let provider = NSItemProvider()
        provider.registerDataRepresentation(forTypeIdentifier: layerDragType, visibility: .ownProcess) { completion in
            completion(Data(virtId.utf8), nil)
            return nil
        }
        return provider
    }

    private func reveal(_ virtId: String?, proxy: ScrollViewProxy) {
        guard let virtId else { return }
        let ancestors = Self.ancestorIds(of: virtId, in: state.activeLayerRows)
        if !collapsed.isDisjoint(with: ancestors) {
            collapsed.subtract(ancestors)
        }
        proxy.scrollTo(virtId, anchor: .center)
    }

    // MARK: Pure tree math over the flattened rows

    static func parentIds(_ rows: [NativeLayerRowItem]) -> Set<String> {
        var out: Set<String> = []
        for index in rows.indices.dropLast() where rows[index + 1].depth > rows[index].depth {
            out.insert(rows[index].virtId)
        }
        return out
    }

    static func visibleRows(_ rows: [NativeLayerRowItem], collapsed: Set<String>) -> [NativeLayerRowItem] {
        guard !collapsed.isEmpty else { return rows }
        var out: [NativeLayerRowItem] = []
        var hiddenBelowDepth: Int?
        for row in rows {
            if let depth = hiddenBelowDepth {
                if row.depth > depth { continue }
                hiddenBelowDepth = nil
            }
            out.append(row)
            if collapsed.contains(row.virtId) {
                hiddenBelowDepth = row.depth
            }
        }
        return out
    }

    static func ancestorIds(of virtId: String, in rows: [NativeLayerRowItem]) -> Set<String> {
        guard let index = rows.firstIndex(where: { $0.virtId == virtId }) else { return [] }
        var out: Set<String> = []
        var depth = rows[index].depth
        for candidate in rows[..<index].reversed() where candidate.depth < depth {
            out.insert(candidate.virtId)
            depth = candidate.depth
        }
        return out
    }
}

/// Insert Box / Text / Component into (or at root when nothing is selected) via `.pcAuthoring(.insert)`.
struct NativeInsertNodeButton: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    @State private var open = false
    @State private var componentName = ""
    @State private var importPath = ""
    @Environment(\.themeValues) private var theme

    private var trimmedName: String {
        componentName.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    var body: some View {
        ChromeIconButton(systemImage: "plus", label: "Insert Layer", size: .xs) {
            open.toggle()
        }
        .popover(isPresented: $open, arrowEdge: .trailing) {
            form
        }
    }

    private var form: some View {
        KitSidecar(
            title: {
                KitText(role: .caption, tone: .primary, weight: .semibold) {
                    Text(state.selection.entityId == nil ? "Insert at Root" : "Insert into Selection")
                }
            },
            close: {
                ChromeIconButton(systemImage: "xmark", label: "Close Insert", size: .xs) {
                    open = false
                }
            },
            footer: { EmptyView() }
        ) {
            HStack(spacing: theme.space2) {
                action("Box") { insert(.box) }
                action("Text") { insert(.text("Text")) }
            }
            KitFieldRow(provenance: .default, label: { Text("Name") }) {
                KitInput(state: .idle, leading: { EmptyView() }, trailing: { EmptyView() }) {
                    TextField("Card or ui.Card", text: $componentName)
                        .textFieldStyle(.plain)
                        .onSubmit { insertComponent() }
                        .accessibilityLabel("Component name")
                }
            }
            KitFieldRow(provenance: .default, label: { Text("Import") }) {
                KitInput(state: .idle, leading: { EmptyView() }, trailing: { EmptyView() }) {
                    TextField("./card.pc (optional)", text: $importPath)
                        .textFieldStyle(.plain)
                        .onSubmit { insertComponent() }
                        .accessibilityLabel("Component import path")
                }
            }
            action("Insert Component", tone: .accent) { insertComponent() }
                .disabled(trimmedName.isEmpty)
        }
    }

    private func action(_ title: String, tone: KitButtonTone = .subtle, perform: @escaping @MainActor () -> Void) -> some View {
        Button {
            perform()
        } label: {
            KitButton(tone: tone, size: .xs, icon: { EmptyView() }) {
                Text(title)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
    }

    private func insertComponent() {
        guard !trimmedName.isEmpty else { return }
        let path = importPath.trimmingCharacters(in: .whitespacesAndNewlines)
        insert(.component(name: trimmedName, importPath: path.isEmpty ? nil : path))
        componentName = ""
        importPath = ""
    }

    private func insert(_ kind: NativePcInsertKind) {
        let placement = state.selection.entityId.map { NativePcInsertPlacement.inside(virtId: $0) }
        dispatch(.pcAuthoring(.insert(kind: kind, placement: placement, initialStyles: [])))
        open = false
    }
}

/// Shared layer glyph / indent / tint mapping (Kit has three indent steps; deeper rows share `d2`).
enum LayerGlyph {
    static func indent(forDepth depth: Int) -> KitTreeRowIndent {
        if depth <= 0 { return .d0 }
        if depth == 1 { return .d1 }
        return .d2
    }

    static func iconName(for kind: String) -> String {
        switch kind {
        case "component": return "diamond.fill"
        case "instance": return "diamond"
        case "text": return "textformat"
        case "brushwork": return "paintbrush.pointed.fill"
        default: return "square"
        }
    }

    static func color(for kind: String, selected: Bool, theme: ThemeValues) -> Color {
        if selected { return theme.accent }
        switch kind {
        case "component", "instance": return theme.componentInk
        case "text": return theme.inkSecondary
        case "brushwork": return theme.motion
        default: return theme.inkMuted
        }
    }
}

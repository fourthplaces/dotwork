import AppKit
import SwiftUI
import LayerThingEngine

/// The drawer's Activity tab: every change by the designer or Claude, and file changes and failures, newest
/// first. Revert shows on the row under the pointer and on selected rows, and in the context menu.
/// Selecting one row selects its canvas; ⌘C copies the selected rows.
struct ActivityTable: View {
    let board: BoardModel
    @Binding var selection: Set<ActivityEntry.ID>
    @State private var hovered: ActivityEntry.ID?

    var body: some View {
        if board.activity.isEmpty {
            QuietEmpty("No Activity", message: "Changes by you and Claude appear here.")
        } else {
            Table(board.activity, selection: $selection) {
                TableColumn("Who") { entry in
                    Text(Self.who(entry.origin))
                        .rowHover(entry.id, $hovered)
                }
                .width(min: 40, ideal: 52, max: 64)
                TableColumn("Time") { entry in
                    DrawerTime(date: entry.date)
                        .rowHover(entry.id, $hovered)
                }
                .width(min: 56, ideal: 72, max: 96)
                TableColumn("Change") { entry in
                    Text(entry.summary)
                        .lineLimit(1)
                        .help(entry.summary)
                        .rowHover(entry.id, $hovered)
                        .accessibilityActions {
                            if entry.canRevert { Button("Revert") { board.revert(entry) } }
                        }
                }
                TableColumn("Canvas") { entry in
                    CanvasName(id: entry.canvasID, title: board.canvas(entry.canvasID)?.title)
                        .rowHover(entry.id, $hovered)
                }
                .width(min: 48, ideal: 140, max: 220)
                TableColumn("Revert") { entry in
                    if entry.canRevert {
                        let shown = hovered == entry.id || selection.contains(entry.id)
                        Button("Revert") { board.revert(entry) }
                            .buttonStyle(.bordered)
                            .opacity(shown ? 1 : 0)
                            .allowsHitTesting(shown)
                            .accessibilityHidden(!shown)
                            .accessibilityLabel("Revert \(entry.summary)")
                            .rowHover(entry.id, $hovered)
                    }
                }
                .width(min: 60, ideal: 64, max: 80)
            }
            .tableColumnHeaders(.hidden)
            .contextMenu(forSelectionType: ActivityEntry.ID.self) { ids in
                Button("Copy") { Self.copy(entries(ids), board: board) }
                    .disabled(ids.isEmpty)
                Button("Revert") { revert(ids) }
                    .disabled(!entries(ids).contains(where: \.canRevert))
            }
            .onCopyCommand {
                let text = Self.copiedText(entries(selection), board: board)
                return text.isEmpty ? [] : [NSItemProvider(object: text as NSString)]
            }
            .onChange(of: selection) { _, ids in
                guard ids.count == 1, let entry = entries(ids).first, board.canvas(entry.canvasID) != nil else { return }
                board.selectedID = entry.canvasID
            }
            .background(TableScrollAnchor(ids: board.activity.map(\.id)))
        }
    }

    /// The entries with these ids, in the table's order (newest first).
    private func entries(_ ids: Set<ActivityEntry.ID>) -> [ActivityEntry] {
        board.activity.filter { ids.contains($0.id) }
    }

    /// Newest first, as an undo would go.
    private func revert(_ ids: Set<ActivityEntry.ID>) {
        for entry in entries(ids) where entry.canRevert { board.revert(entry) }
    }

    /// File changes and compile results have no author.
    static func who(_ origin: EditOrigin?) -> String {
        switch origin {
        case .designer?: "You"
        case .claude?: "Claude"
        case nil: ""
        }
    }

    /// Time, canvas, who and change for each entry, tab-separated, one line each.
    static func copiedText(_ entries: [ActivityEntry], board: BoardModel) -> String {
        DrawerRowText.copiedRows(entries.map { entry in
            [DrawerRowText.clock(entry.date),
             DrawerRowText.canvasName(id: entry.canvasID, title: board.canvas(entry.canvasID)?.title),
             who(entry.origin),
             entry.summary]
        })
    }

    private static func copy(_ entries: [ActivityEntry], board: BoardModel) {
        let text = copiedText(entries, board: board)
        guard !text.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

/// A row's time in both tables: clock time, with how long ago as help.
struct DrawerTime: View {
    let date: Date

    var body: some View {
        Text(DrawerRowText.clock(date))
            .monospacedDigit()
            .foregroundStyle(.secondary)
            .help(DrawerRowText.relative(date))
    }
}

/// A canvas in the drawer's tables: its title, then its id in a capsule. The id alone once it's gone.
struct CanvasName: View {
    let id: String
    let title: String?

    var body: some View {
        HStack(spacing: 4) {
            if let title, title != id {
                Text(title)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            CanvasIDChip(id: id)
        }
        .help(title ?? id)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(DrawerRowText.canvasName(id: id, title: title))
    }
}

extension View {
    /// Report the pointer over any part of a row, so the row can show its hover-only controls.
    func rowHover<ID: Hashable>(_ id: ID, _ hovered: Binding<ID?>) -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(.rect)
            .onHover { inside in
                if inside { hovered.wrappedValue = id } else if hovered.wrappedValue == id { hovered.wrappedValue = nil }
            }
    }
}

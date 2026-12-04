import AppKit
import SwiftUI
import LayerThingEngine

/// Which log lines the Log tab shows.
enum LogFilter: String, CaseIterable, Sendable {
    case all, errors
}

/// The drawer's Log tab: what's wrong across every canvas right now (failures and the validator's
/// warnings), then page log lines, newest first. Selecting one row selects its canvas and shows its whole
/// text below the table, wrapped and selectable; ⌘C copies the selected rows.
struct BoardLogTable: View {
    let board: BoardModel
    let filter: LogFilter
    @Binding var selection: Set<Row.ID>

    struct Row: Identifiable, Equatable {
        enum Level { case error, warning, info }
        let id: String
        let level: Level
        /// Nil for a problem that holds now rather than something that happened.
        let date: Date?
        let canvasID: String
        let text: String
    }

    var body: some View {
        let rows = Self.rows(board.canvases, filter: filter)
        if rows.isEmpty {
            if filter == .errors {
                QuietEmpty("No Errors")
            } else {
                QuietEmpty("No Messages", message: "Page logs, warnings and errors from every canvas appear here.")
            }
        } else {
            VStack(spacing: 0) {
                table(rows)
                if selection.count == 1, let row = rows.first(where: { selection.contains($0.id) }) {
                    Divider()
                    ScrollView {
                        Text(row.text)
                            .font(.callout.monospaced())
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                    }
                    .frame(height: 80)
                    .accessibilityLabel("Message")
                }
            }
        }
    }

    private func table(_ rows: [Row]) -> some View {
        Table(rows, selection: $selection) {
            TableColumn("Level") { row in
                Self.symbol(row.level)
                    .accessibilityLabel(Self.name(row.level))
            }
            .width(16)
            TableColumn("Time") { row in
                if let date = row.date { DrawerTime(date: date) }
            }
            .width(min: 56, ideal: 72, max: 96)
            TableColumn("Canvas") { row in
                CanvasName(id: row.canvasID, title: board.canvas(row.canvasID)?.title)
            }
            .width(min: 48, ideal: 140, max: 220)
            TableColumn("Message") { row in
                Text(row.text)
                    .lineLimit(1)
                    .help(row.text)
            }
        }
        .tableColumnHeaders(.hidden)
        .onChange(of: selection) { _, ids in
            guard ids.count == 1, let row = rows.first(where: { ids.contains($0.id) }), board.canvas(row.canvasID) != nil else { return }
            board.selectedID = row.canvasID
        }
        .contextMenu(forSelectionType: Row.ID.self) { ids in
            Button("Copy") { Self.copy(rows.filter { ids.contains($0.id) }, board: board) }
                .disabled(ids.isEmpty)
        }
        .onCopyCommand {
            let text = Self.copiedText(rows.filter { selection.contains($0.id) }, board: board)
            return text.isEmpty ? [] : [NSItemProvider(object: text as NSString)]
        }
        .background(TableScrollAnchor(ids: rows.map(\.id)))
    }

    /// Problems that hold now first, then log lines newest first. A line's id stays the same while it's
    /// kept, so selection and scroll survive new lines and old ones dropping off.
    static func rows(_ canvases: [CanvasModel], filter: LogFilter) -> [Row] {
        var now: [Row] = []
        var lines: [Row] = []
        for canvas in canvases {
            if case .failed(let message) = canvas.status {
                now.append(Row(id: "\(canvas.id)/failed", level: .error, date: nil, canvasID: canvas.id, text: message))
            }
            for (index, warning) in canvas.warnings.enumerated() {
                now.append(Row(id: "\(canvas.id)/warning/\(index)", level: .warning, date: nil, canvasID: canvas.id, text: warning))
            }
            for line in canvas.logs {
                let level: Row.Level = line.level == "error" ? .error : line.level.hasPrefix("warn") ? .warning : .info
                lines.append(Row(id: "\(canvas.id)/log/\(line.id.uuidString)", level: level, date: line.date, canvasID: canvas.id, text: line.text))
            }
        }
        // Newest first; lines that came at the same moment keep their order, later first.
        let newest = lines.enumerated().sorted { a, b in
            let (da, db) = (a.element.date ?? .distantPast, b.element.date ?? .distantPast)
            return da != db ? da > db : a.offset > b.offset
        }.map(\.element)
        let all = now + newest
        switch filter {
        case .all: return all
        case .errors: return all.filter { $0.level == .error }
        }
    }

    /// Time, canvas, level and message for each row, tab-separated, one line each.
    static func copiedText(_ rows: [Row], board: BoardModel) -> String {
        DrawerRowText.copiedRows(rows.map { row in
            [row.date.map { DrawerRowText.clock($0) } ?? "",
             DrawerRowText.canvasName(id: row.canvasID, title: board.canvas(row.canvasID)?.title),
             name(row.level),
             row.text]
        })
    }

    private static func copy(_ rows: [Row], board: BoardModel) {
        let text = copiedText(rows, board: board)
        guard !text.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    /// The shared problem symbols: a red octagon for an error, a multicolour triangle for a warning.
    @ViewBuilder private static func symbol(_ level: Row.Level) -> some View {
        switch level {
        case .error: Image(systemName: "xmark.octagon.fill").foregroundStyle(.red)
        case .warning: Image(systemName: "exclamationmark.triangle.fill").symbolRenderingMode(.multicolor)
        case .info: Image(systemName: "info.circle").foregroundStyle(.secondary)
        }
    }

    static func name(_ level: Row.Level) -> String {
        switch level {
        case .error: "Error"
        case .warning: "Warning"
        case .info: "Message"
        }
    }
}

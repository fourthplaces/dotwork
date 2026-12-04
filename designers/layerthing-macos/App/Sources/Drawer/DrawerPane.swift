import SwiftUI
import LayerThingEngine

/// The drawer's tabs. The raw value is what's remembered.
enum DrawerTab: String, CaseIterable, Sendable {
    case activity, log
}

/// The drawer's state for one window: which tab it shows (remembered across launches), the Log filter, and
/// each table's selection, kept here so switching tabs and back keeps them. The drawer controller and the
/// view share it.
@Observable
final class DrawerState {
    static let tabKey = "DrawerTab"

    var tab: DrawerTab {
        didSet { UserDefaults.standard.set(tab.rawValue, forKey: Self.tabKey) }
    }
    var logFilter = LogFilter.all
    var activitySelection: Set<ActivityEntry.ID> = []
    var logSelection: Set<BoardLogTable.Row.ID> = []

    init() {
        tab = UserDefaults.standard.string(forKey: Self.tabKey).flatMap(DrawerTab.init) ?? .activity
    }
}

/// The drawer under the board: Activity and Log, with one bar on top.
struct DrawerPane: View {
    let board: BoardModel
    @Bindable var state: DrawerState

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DrawerTabPicker(selection: $state.tab, tabs: [
                    (.activity, "Activity"), (.log, board.problemCount > 0 ? "Log (\(board.problemCount))" : "Log"),
                ])
                switch state.tab {
                case .activity:
                    Spacer()
                case .log:
                    Spacer()
                    Button("Clear") { board.clearLogs() }
                        .disabled(!board.canvases.contains { !$0.logs.isEmpty })
                    Picker("Show", selection: $state.logFilter) {
                        Text("All").tag(LogFilter.all)
                        Text("Errors").tag(LogFilter.errors)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                    .help("Show all lines or errors only")
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            Divider()
            switch state.tab {
            case .activity: ActivityTable(board: board, selection: $state.activitySelection)
            case .log: BoardLogTable(board: board, filter: state.logFilter, selection: $state.logSelection)
            }
        }
        .controlSize(.small)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// A canvas id in a small capsule, as in the drawer's tables.
struct CanvasIDChip: View {
    let id: String

    var body: some View {
        Text(id)
            .font(.caption.monospaced())
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .padding(.horizontal, 5)
            .background(.quaternary, in: .capsule)
            .fixedSize()
            .accessibilityLabel("Canvas \(id)")
    }
}

#if DEBUG
#Preview("Drawer") {
    DrawerPane(board: DialPanelSample.board(), state: DrawerState())
        .frame(width: 900, height: 520)
}

#Preview("Drawer, nothing selected") {
    DrawerPane(board: DialPanelSample.board(selected: false), state: DrawerState())
        .frame(width: 600, height: 300)
}
#endif

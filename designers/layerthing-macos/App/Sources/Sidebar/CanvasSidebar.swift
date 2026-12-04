import AppKit
import SwiftUI
import LayerThingEngine

/// The left sidebar, split in two: the board's pages on top, and under them every canvas on the page
/// that's showing, so errors and Claude's new canvases are one glance away even off screen. A click on a
/// page shows it. Canvas selection follows the board both ways: a click here brings the canvas into view,
/// a selection on the board scrolls its row into view. Double-click zooms to the canvas.
struct CanvasSidebar: View {
    let board: BoardModel

    var body: some View {
        VStack(spacing: 0) {
            PageList(board: board)
                .frame(height: PageList.height(rows: board.pages.count))
            // Held in from the sides as the dial panel's rules are.
            Divider()
                .padding(.horizontal, PanelStyle.inset)
            canvases
        }
    }

    @ViewBuilder private var canvases: some View {
        let shown = board.pageCanvases
        if shown.isEmpty {
            // The dial panel offers Add Look and Add Web Page; saying "No Canvases" twice adds nothing.
            Color.clear
        } else {
            ScrollViewReader { rows in
                List(selection: Binding { board.selectedID } set: { id in
                    board.selectedID = id
                    if let id { board.reveal(id) }
                }) {
                    Section {
                        ForEach(shown) { canvas in
                            CanvasSidebarRow(canvas: canvas, isSelected: board.selectedID == canvas.id).tag(canvas.id)
                        }
                        .onMove { board.moveCanvases(from: $0, to: $1) }
                    } header: {
                        Text("Canvases").sectionHeading()
                    }
                }
                .listStyle(.sidebar)
                .onDeleteCommand { if let id = board.selectedID { board.remove(id) } }
                .contextMenu(forSelectionType: String.self) { ids in
                    if let id = ids.first, let canvas = board.canvas(id) {
                        Button("Reload Canvas") { canvas.requestReload() }
                        Button("Roll Dials") { canvas.roll(canvas.rollableDialIDs) }
                            .disabled(!canvas.canRoll)
                        Button("Duplicate Canvas") { board.duplicate(id) }
                        if board.pages.count > 1 {
                            Menu("Move to Page") {
                                ForEach(board.pages.filter { $0.id != canvas.spec.page }) { page in
                                    Button(page.name) { board.move(id, toPage: page.id) }
                                }
                            }
                        }
                        Divider()
                        Button("Close Canvas") { board.remove(id) }
                    }
                } primaryAction: { ids in
                    guard let id = ids.first else { return }
                    board.selectedID = id
                    if !NSApp.sendAction(#selector(SharedActions.zoomToSelection(_:)), to: nil, from: nil) { board.reveal(id) }
                }
                .onChange(of: board.selectedID) { _, id in
                    if let id { rows.scrollTo(id) }
                }
            }
        }
    }
}

/// The board's pages. The showing page is the selected row; a click shows another. Drag to reorder,
/// double-click to rename.
private struct PageList: View {
    let board: BoardModel
    @State private var renaming: String?
    @State private var draft = ""
    @FocusState private var nameFocused: Bool

    /// Tall enough for the header and every row, up to eight rows; more scroll.
    static func height(rows: Int) -> CGFloat { 38 + CGFloat(min(max(rows, 1), 8)) * 28 }

    var body: some View {
        List(selection: Binding<String?> { board.pageID } set: { id in
            if let id { board.showPage(id) }
        }) {
            Section {
                ForEach(board.pages) { page in
                    row(page).tag(page.id)
                }
                .onMove { board.movePages(from: $0, to: $1) }
            } header: {
                HStack {
                    Text("Pages").sectionHeading()
                    Spacer()
                    Button { board.addPage() } label: { Image(systemName: "plus") }
                        .buttonStyle(.borderless)
                        .help("New Page")
                        .accessibilityLabel("New Page")
                }
            }
        }
        .listStyle(.sidebar)
        .contextMenu(forSelectionType: String.self) { ids in
            if let id = ids.first, let page = board.page(id) {
                Button("Rename…") { beginRename(page) }
                Button("Delete Page") { board.removePage(id) }
                    .disabled(board.pages.count < 2)
                Divider()
            }
            Button("New Page") { board.addPage() }
        } primaryAction: { ids in
            if let id = ids.first, let page = board.page(id) { beginRename(page) }
        }
    }

    @ViewBuilder private func row(_ page: PageSpec) -> some View {
        if renaming == page.id {
            TextField("Page name", text: $draft)
                .textFieldStyle(.plain)
                .focused($nameFocused)
                .onSubmit { commitRename() }
                .onExitCommand { renaming = nil }
                .onChange(of: nameFocused) { _, focused in if !focused { commitRename() } }
        } else {
            let count = board.canvases(onPage: page.id).count
            let canvases = count == 1 ? "1 canvas" : "\(count) canvases"
            HStack {
                Text(page.name)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 4)
                Text("\(count)")
                    .font(.caption)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
            .help("\(page.name) · \(canvases)")
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(page.name)
            .accessibilityValue(canvases)
        }
    }

    private func beginRename(_ page: PageSpec) {
        draft = page.name
        renaming = page.id
        nameFocused = true
    }

    private func commitRename() {
        guard let id = renaming else { return }
        renaming = nil
        board.renamePage(id, to: draft)
    }
}

/// One canvas: thumbnail, title and id, kind and size, and how it's doing.
private struct CanvasSidebarRow: View {
    let canvas: CanvasModel
    /// The selected canvas's name reads a step heavier, so it leads its row as the panel's header leads
    /// the dials.
    let isSelected: Bool

    var body: some View {
        HStack(spacing: 8) {
            thumbnail
            VStack(alignment: .leading, spacing: 1) {
                Text(canvas.panelTitle)
                    .fontWeight(isSelected ? .semibold : .regular)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(canvas.panelTitleHelp)
                detail
                    .font(.caption)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            statusMark
        }
        .padding(.vertical, 2)
        // The title, then the status when there's something to hear, then kind, size and id, which may
        // not all fit on screen.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(canvas.panelTitle)
        .accessibilityValue([accessibilityStatus, metadataSpoken].compactMap { $0 }.joined(separator: ", "))
    }

    /// The canvas's own pixels, small and whole, in the canvas's shape. A symbol stands in until the
    /// first frame.
    @ViewBuilder private var thumbnail: some View {
        let shape = RoundedRectangle(cornerRadius: 4)
        Group {
            if let image = canvas.thumbnail {
                Image(nsImage: image)
                    .resizable()
            } else {
                shape.fill(.quaternary)
                    .overlay {
                        Image(systemName: canvas.spec.url != nil ? "globe" : "paintpalette")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
            }
        }
        .aspectRatio(aspect, contentMode: .fit)
        .clipShape(shape)
        .overlay(shape.strokeBorder(.separator))
        .frame(width: 32, height: 32)
        .accessibilityHidden(true)
    }

    /// Width over height, as the canvas is drawn.
    private var aspect: CGFloat {
        let size = canvas.pixelSize
        return size.width > 0 && size.height > 0 ? size.width / size.height : 1
    }

    /// Kind and size, or the first line of what's wrong.
    @ViewBuilder private var detail: some View {
        if case .failed(let message) = canvas.status {
            Text(Self.firstLine(message))
                .foregroundStyle(.red)
                .lineLimit(1)
                .help(message)
        } else {
            // "Metal · 4:5 · dots": the id is what Claude calls the canvas. When the column is narrow the
            // line drops whole parts from the end rather than cutting them into each other; the help tag
            // and VoiceOver always have all three.
            let kind = canvas.kindName, size = shortSize
            ViewThatFits(in: .horizontal) {
                Text("\(kind) · \(size) · \(Text(canvas.id).monospaced())")
                Text("\(kind) · \(size)")
                Text(size).truncationMode(.tail)
            }
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .help("\(kind) · \(canvas.sizeText) · \(canvas.id)")
        }
    }

    /// Kind, size and id, spoken.
    private var metadataSpoken: String? {
        if case .failed = canvas.status { return "ID \(canvas.id)" }
        return "\(canvas.kindName), \(shortSize), ID \(canvas.id)"
    }

    /// "4:5" or "iPhone SE" when the size is a preset, else "1080 × 1350".
    private var shortSize: String {
        PanelText.shortSize(width: canvas.spec.width, height: canvas.spec.height) ?? canvas.sizeText
    }

    /// Only what needs attention: loading, Claude's new canvas, or a failure. A ready canvas shows nothing.
    @ViewBuilder private var statusMark: some View {
        switch canvas.status {
        case .loading:
            ProgressView().controlSize(.mini)
        case .ready:
            if canvas.isNewFromClaude {
                Text("New")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.tint)
                    .help("Claude added this canvas")
            }
        case .failed:
            ProblemSymbol(kind: .error)
                .font(.caption)
        }
    }

    /// Nil for a plain ready canvas.
    private var accessibilityStatus: String? {
        switch canvas.status {
        case .loading: "Loading"
        case .ready: canvas.isNewFromClaude ? "New from Claude" : nil
        case .failed(let message): "Error: \(Self.firstLine(message))"
        }
    }

    static func firstLine(_ text: String) -> String {
        text.split(whereSeparator: \.isNewline).first.map(String.init) ?? text
    }
}

private extension View {
    func sectionHeading() -> some View {
        font(Font(PanelStyle.sectionHeading)).foregroundStyle(.secondary)
    }
}

#if DEBUG
#Preview("Sidebar") {
    CanvasSidebar(board: DialPanelSample.board())
        .frame(width: 240, height: 400)
}

#Preview("Sidebar, empty") {
    CanvasSidebar(board: BoardModel(board: Board(), fileURL: nil))
        .frame(width: 240, height: 400)
}
#endif

import Foundation
import Observation
import LayerThingEngine

/// An open board: its canvases, the selection and the view.
@MainActor @Observable
final class BoardModel {
    /// The board file. Look paths in canvas specs are relative to its folder.
    var fileURL: URL?
    var canvases: [CanvasModel] = []
    var selectedID: String?
    /// The view of the page that's showing.
    var viewport: Viewport
    /// The board's pages, never empty. A board file with no `pages` has one, "Page 1".
    var pages: [PageSpec]
    /// The id of the page that's showing. Only its canvases are on the board view.
    private(set) var pageID: String
    /// Every page id this board has used, so a new page never takes the id of one that was deleted.
    @ObservationIgnored private var usedPageIDs: Set<String> = []
    /// Every change by the designer or Claude, and file changes and failures, newest first. See Activity.swift.
    var activity: [ActivityEntry] = []
    @ObservationIgnored var activityInverses: [UUID: ActivityInverse] = [:]
    @ObservationIgnored var activityKeys: [UUID: String] = [:]
    /// The canvas each entry is about, so Revert never acts on a different canvas that has the same id.
    @ObservationIgnored var activityTargets: [UUID: WeakCanvas] = [:]
    /// Every canvas id this board has used, so a new canvas never takes the id of one that was closed.
    @ObservationIgnored private var usedIDs: Set<String> = []
    /// The canvas `makeCanvas` is setting up: its first status reaches the activity log before it joins `canvases`.
    @ObservationIgnored private var adopting: CanvasModel?
    /// True when the showing page has no viewport yet, so the board view fits its canvases on first show.
    @ObservationIgnored var needsFit: Bool
    /// Board-level keys this build doesn't know, written back as they were read.
    @ObservationIgnored var unknownKeys: [String: JSONValue]

    /// Called when anything the board file stores has changed, so the document can save after a pause.
    @ObservationIgnored var onChange: (() -> Void)?
    /// Called when the viewport settles somewhere new. The board file keeps the viewport, but looking
    /// around isn't an edit, so this doesn't go through `onChange`.
    @ObservationIgnored var onViewportChange: (() -> Void)?
    /// Called to select and show a canvas that an undo or redo brought back or changed.
    @ObservationIgnored var onReveal: ((String) -> Void)?
    /// The document's undo manager. Every canvas registers its dial edits here.
    @ObservationIgnored weak var undoManager: UndoManager? {
        didSet { for canvas in canvases { canvas.undoManager = undoManager } }
    }

    init(board: Board, fileURL: URL?) {
        self.fileURL = fileURL
        let pages = Self.pages(of: board)
        let showing = pages.first { $0.id == board.page } ?? pages[0]
        self.pages = pages
        self.pageID = showing.id
        self.viewport = showing.viewport ?? Self.defaultViewport
        self.needsFit = showing.viewport == nil
        self.unknownKeys = board.unknown
        self.usedPageIDs = Set(pages.map(\.id))
        self.canvases = board.canvases.map { makeCanvas($0) }
    }

    static let defaultViewport = Viewport(center: [0, 0], zoom: 0.5)

    /// A board's pages as the model keeps them: at least one, ids unique, and the first takes the board's
    /// own viewport when it has none (a board saved before pages).
    static func pages(of board: Board) -> [PageSpec] {
        var seen: Set<String> = []
        var pages = (board.pages ?? []).filter { seen.insert($0.id).inserted }
        if pages.isEmpty { pages = [PageSpec(id: PageSpec.firstID, name: PageSpec.firstName)] }
        if pages[0].viewport == nil { pages[0].viewport = board.viewport }
        return pages
    }

    /// The board file's folder, symlinks resolved, so relative look paths are written and read against the
    /// same path (/private/tmp, not /tmp).
    var folder: URL? { fileURL.map { Self.real($0.deletingLastPathComponent()) } }

    /// The board file's name without extension, or "Untitled".
    var name: String { fileURL?.deletingPathExtension().lastPathComponent ?? "Untitled" }

    var selected: CanvasModel? { canvases.first { $0.id == selectedID } }

    // MARK: - Pages

    /// The canvases on the page that's showing, in stacking order.
    var pageCanvases: [CanvasModel] { canvases.filter { $0.spec.page == pageID } }

    var page: PageSpec { pages.first { $0.id == pageID } ?? pages[0] }

    func page(_ id: String) -> PageSpec? { pages.first { $0.id == id } }

    func canvases(onPage id: String) -> [CanvasModel] { canvases.filter { $0.spec.page == id } }

    func isShowing(_ canvas: CanvasModel) -> Bool { canvas.spec.page == pageID }

    /// A page by id, or by name when no id matches.
    func findPage(_ wanted: String) -> PageSpec? {
        page(wanted) ?? pages.first { $0.name == wanted }
    }

    /// Show another page. The page being left keeps its view; a canvas selected there is deselected.
    /// Looking around isn't an edit, so this isn't undoable.
    func showPage(_ id: String) {
        guard id != pageID, let next = page(id) else { return }
        stashViewport()
        pageID = id
        viewport = next.viewport ?? Self.defaultViewport
        needsFit = next.viewport == nil
        if let selected, !isShowing(selected) { selectedID = nil }
        onViewportChange?()
    }

    private func stashViewport() {
        guard let index = pages.firstIndex(where: { $0.id == pageID }) else { return }
        pages[index].viewport = needsFit ? nil : viewport
    }

    /// Add a page after the others and show it. Undoable: undo deletes it again.
    @discardableResult
    func addPage(name: String? = nil, show: Bool = true, origin: EditOrigin = .designer) -> PageSpec {
        var n = pages.count + 1
        while usedPageIDs.contains("p\(n)") { n += 1 }
        let id = "p\(n)"
        usedPageIDs.insert(id)
        var title = name?.trimmingCharacters(in: .whitespaces) ?? ""
        if title.isEmpty {
            var k = pages.count + 1
            while pages.contains(where: { $0.name == "Page \(k)" }) { k += 1 }
            title = "Page \(k)"
        }
        let page = PageSpec(id: id, name: title)
        pages.append(page)
        undoManager?.registerStep(origin.undoName("Add Page"), target: self) { $0.removePage(id, origin: origin) }
        if show { showPage(id) }
        onChange?()
        return page
    }

    /// Delete a page and close its canvases. The last page stays. Undoable: undo puts the page and its
    /// canvases back.
    func removePage(_ id: String, origin: EditOrigin = .designer) {
        guard pages.count > 1, let index = pages.firstIndex(where: { $0.id == id }) else { return }
        let wasShowing = pageID == id
        if wasShowing { stashViewport() }
        var closed: [(canvas: CanvasModel, index: Int)] = []
        for (i, canvas) in canvases.enumerated() where canvas.spec.page == id {
            canvas.endInteractiveMove(cancel: true)
            canvas.endAllHolds()
            closed.append((canvas, i))
        }
        let page = pages.remove(at: index)
        canvases.removeAll { $0.spec.page == id }
        if wasShowing {
            let next = pages[min(index, pages.count - 1)]
            pageID = next.id
            viewport = next.viewport ?? Self.defaultViewport
            needsFit = next.viewport == nil
            selectedID = nil
        }
        undoManager?.registerStep(origin.undoName("Delete Page"), target: self) { board in
            board.restorePage(page, at: index, canvases: closed, show: wasShowing, origin: origin)
        }
        refreshRevertability()
        onChange?()
    }

    private func restorePage(_ page: PageSpec, at index: Int, canvases closed: [(canvas: CanvasModel, index: Int)],
                             show: Bool, origin: EditOrigin) {
        guard self.page(page.id) == nil else { return }
        pages.insert(page, at: min(index, pages.count))
        for (canvas, i) in closed where self.canvas(canvas.id) == nil {
            canvases.insert(canvas, at: min(i, canvases.count))
        }
        undoManager?.registerStep(origin.undoName("Delete Page"), target: self) { $0.removePage(page.id, origin: origin) }
        if show { showPage(page.id) }
        refreshRevertability()
        onChange?()
    }

    /// Rename a page. Undoable. An empty name is ignored.
    func renamePage(_ id: String, to name: String, origin: EditOrigin = .designer) {
        let name = name.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty, let index = pages.firstIndex(where: { $0.id == id }), pages[index].name != name else { return }
        let old = pages[index].name
        pages[index].name = name
        undoManager?.registerStep(origin.undoName("Rename Page"), target: self) { $0.renamePage(id, to: old, origin: origin) }
        onChange?()
    }

    /// Put a canvas on another page, at the same place on it. Undoable.
    func move(_ canvasID: String, toPage id: String, origin: EditOrigin = .designer) {
        guard let canvas = canvas(canvasID), page(id) != nil, let old = canvas.spec.page, old != id else { return }
        if origin == .claude && canvas.isBeingMoved { return }
        canvas.endInteractiveMove(cancel: true)
        canvas.endAllHolds()
        canvas.spec.page = id
        if selectedID == canvasID, id != pageID { selectedID = nil }
        undoManager?.registerStep(origin.undoName("Move Canvas to Page"), target: self) { $0.move(canvasID, toPage: old, origin: origin) }
        onChange?()
    }

    /// Move pages in the list, as a drag in the sidebar does. Undoable.
    func movePages(from offsets: IndexSet, to destination: Int) {
        let before = pages
        var moved = pages
        let picked = offsets.map { moved[$0] }
        let insertAt = destination - offsets.filter { $0 < destination }.count
        moved.removeAll { page in picked.contains { $0.id == page.id } }
        moved.insert(contentsOf: picked, at: min(max(insertAt, 0), moved.count))
        setPageOrder(moved.map(\.id), undoTo: before.map(\.id))
    }

    private func setPageOrder(_ ids: [String], undoTo old: [String]) {
        guard ids != pages.map(\.id), Set(ids) == Set(pages.map(\.id)) else { return }
        pages = ids.compactMap { page($0) }
        undoManager?.registerStep("Reorder Pages", target: self) { $0.setPageOrder(old, undoTo: ids) }
        onChange?()
    }

    /// The one number for "errors on this board": failed canvases, plus error lines each canvas logged
    /// since it last started loading.
    var problemCount: Int {
        canvases.reduce(0) { $0 + ($1.status.isFailure ? 1 : 0) + $1.errorsSinceLoad.count }
    }

    func canvas(_ id: String) -> CanvasModel? { canvases.first { $0.id == id } }

    /// Forget every canvas's log lines, as the Log tab's Clear does.
    func clearLogs() {
        for canvas in canvases { canvas.clearLogs() }
    }

    /// The board as it should be written to disk.
    var board: Board { board(relativeTo: folder) }

    /// The board with look paths relative to `folder`, or absolute when `folder` is nil (an untitled board).
    func board(relativeTo folder: URL?) -> Board {
        let specs = canvases.map { canvas -> CanvasSpec in
            var spec = canvas.spec
            // A dial the designer is dragging right now is in `savedDials` before it's in `spec`.
            spec.dials = canvas.savedDials
            if let lookFolder = canvas.lookFolder { spec.look = Self.lookPath(lookFolder, from: folder) }
            return spec
        }
        var pages = pages
        if let index = pages.firstIndex(where: { $0.id == pageID }) { pages[index].viewport = needsFit ? nil : viewport }
        var board: Board
        // One page with the first page's id and name is a board as it was before pages: written the old way.
        if pages.count == 1, pages[0].id == PageSpec.firstID, pages[0].name == PageSpec.firstName, pages[0].unknown.isEmpty {
            board = Board(canvases: specs.map { var spec = $0; spec.page = nil; return spec }, viewport: pages[0].viewport)
        } else {
            board = Board(canvases: specs, pages: pages, page: pageID)
        }
        board.unknown = unknownKeys
        return board
    }

    /// Resolve a canvas spec's look folder and read its look.json. Failures become the canvas status,
    /// and reach the activity log.
    func makeCanvas(_ spec: CanvasSpec) -> CanvasModel {
        var spec = spec
        // No page, or one the board doesn't have: the canvas goes on the first page.
        if spec.page.flatMap({ page($0) }) == nil { spec.page = pages[0].id }
        var folder: URL?
        var look: Look?
        var failure: String?
        if let path = spec.look {
            let url = URL(fileURLWithPath: path, relativeTo: self.folder ?? URL(fileURLWithPath: FileManager.default.currentDirectoryPath))
                .standardizedFileURL
            folder = url
            do { look = try LookFile.loadLook(folder: url) } catch { failure = "Can't read \(url.path)/look.json: \(Self.describe(error))" }
        } else if spec.url == nil {
            failure = "This canvas has no look and no url in the board file."
        }
        usedIDs.insert(spec.id)
        let model = CanvasModel(spec: spec, lookFolder: folder, look: look)
        model.onSpecChanged = { [weak self] in self?.onChange?() }
        model.onActivity = { [weak self, weak model] record in
            guard let self, let model, canvas(model.id) === model || adopting === model else { return }
            self.record(record, canvas: model)
        }
        model.onReveal = { [weak self, weak model] in
            guard let self, let model, canvas(model.id) === model else { return }
            reveal(model.id)
        }
        model.undoManager = undoManager
        if let failure {
            adopting = model
            model.status = .failed(failure)
            adopting = nil
        }
        model.reloadGraph()
        return model
    }

    /// An id no canvas on this board has had, even ones closed since.
    func nextCanvasID() -> String {
        let used = usedIDs.union(canvases.map(\.id))
        var n = canvases.count + 1
        while used.contains("c\(n)") { n += 1 }
        return "c\(n)"
    }

    /// Add a canvas on top, on the showing page unless the spec names another. Undoable: undo closes it again.
    @discardableResult
    func add(_ spec: CanvasSpec, origin: EditOrigin = .designer) -> CanvasModel {
        var spec = spec
        if spec.page == nil { spec.page = pageID }
        let canvas = makeCanvas(spec)
        canvases.append(canvas)
        undoManager?.registerStep(origin.undoName("Add Canvas"), target: self) { board in
            board.remove(canvas.id, origin: origin)
        }
        record(ActivityRecord(kind: .spawn, origin: origin, summary: "Added \(canvas.title)", inverse: .remove), canvas: canvas)
        refreshRevertability()
        onChange?()
        return canvas
    }

    /// A copy of a canvas beside it on the same page: same look, size, dials and locks, a new id.
    /// Undoable like any added canvas.
    @discardableResult
    func duplicate(_ id: String, origin: EditOrigin = .designer) -> CanvasModel? {
        guard let source = canvas(id) else { return nil }
        var spec = source.spec
        spec.id = nextCanvasID()
        spec.dials = source.savedDials
        spec.position = [source.spec.x + source.spec.width + BoardActions.gap, source.spec.y]
        let copy = add(spec, origin: origin)
        reveal(copy.id)
        return copy
    }

    /// Change the stacking order of the showing page's canvases, as a drag in the sidebar does. Later
    /// canvases draw on top. Undoable.
    func moveCanvases(from offsets: IndexSet, to destination: Int) {
        let shown = pageCanvases
        var moved = shown
        let picked = offsets.filter { shown.indices.contains($0) }.map { shown[$0] }
        let insertAt = destination - offsets.filter { $0 < destination }.count
        moved.removeAll { canvas in picked.contains { $0 === canvas } }
        moved.insert(contentsOf: picked, at: min(max(insertAt, 0), moved.count))
        // The page's canvases take their new order in the slots they already hold among all canvases.
        var next = moved.makeIterator()
        let ids = canvases.map { isShowing($0) ? next.next()!.id : $0.id }
        setCanvasOrder(ids, undoTo: canvases.map(\.id))
    }

    private func setCanvasOrder(_ ids: [String], undoTo old: [String]) {
        guard ids != canvases.map(\.id), Set(ids) == Set(canvases.map(\.id)) else { return }
        canvases = ids.compactMap { canvas($0) }
        undoManager?.registerStep("Reorder Canvases", target: self) { $0.setCanvasOrder(old, undoTo: ids) }
        onChange?()
    }

    /// Close a canvas. Undoable: undo puts the same canvas back, with its id, its place in the stack,
    /// its dials and its selection. A drag of it is cancelled and its held dials let go first. Claude's
    /// close of a canvas the designer is dragging is dropped (see `CanvasModel.checkNotMoving`).
    func remove(_ id: String, origin: EditOrigin = .designer) {
        guard let index = canvases.firstIndex(where: { $0.id == id }) else { return }
        if origin == .claude && canvases[index].isBeingMoved { return }
        canvases[index].endInteractiveMove(cancel: true)
        canvases[index].endAllHolds()
        let canvas = canvases.remove(at: index)
        let wasSelected = selectedID == id
        if wasSelected { selectedID = nil }
        undoManager?.registerStep(origin.undoName("Close Canvas"), target: self) { board in
            board.restore(canvas, at: index, selected: wasSelected, origin: origin)
        }
        record(ActivityRecord(kind: .close, origin: origin, summary: "Closed \(canvas.title)",
                              inverse: .putBack(canvas, index: index, selected: wasSelected)), canvas: canvas)
        refreshRevertability()
        onChange?()
    }

    /// Put a closed canvas back where it was. Undoable: undo closes it again. As the undo of a close it
    /// keeps that step's name; from Activity's Revert it's "Restore Canvas", and logged.
    func restore(_ canvas: CanvasModel, at index: Int, selected: Bool, origin: EditOrigin = .designer) {
        guard self.canvas(canvas.id) == nil else { return }
        if canvas.spec.page.flatMap({ page($0) }) == nil { canvas.spec.page = pageID }
        canvases.insert(canvas, at: min(index, canvases.count))
        undoManager?.registerStep(origin.undoName("Restore Canvas"), target: self) { board in
            board.remove(canvas.id, origin: origin)
        }
        record(ActivityRecord(kind: .spawn, origin: origin, summary: "Restored \(canvas.title)", inverse: .remove), canvas: canvas)
        if let page = canvas.spec.page { showPage(page) }
        if selected { selectedID = canvas.id }
        refreshRevertability()
        onReveal?(canvas.id)
        onChange?()
    }

    /// The board file was read again (Revert To, or changed on disk): take its canvases, keep the view, and
    /// keep the selection when its canvas is still there. Activity from before stays listed but can't be
    /// reverted any more, since it points at canvases that were replaced.
    /// Undo steps go too: they act on the canvases that were replaced.
    func replace(with board: Board) {
        let selection = selectedID
        stashViewport()
        let kept = Dictionary(pages.map { ($0.id, $0.viewport) }) { first, _ in first }
        // The file's pages, each keeping the view it has here.
        pages = Self.pages(of: board).map { page in
            var page = page
            if let viewport = kept[page.id] ?? nil { page.viewport = viewport }
            return page
        }
        usedPageIDs.formUnion(pages.map(\.id))
        if page(pageID) == nil {
            pageID = pages[0].id
            viewport = pages[0].viewport ?? Self.defaultViewport
            needsFit = pages[0].viewport == nil
        }
        canvases = board.canvases.map { makeCanvas($0) }
        unknownKeys = board.unknown
        selectedID = selection.flatMap { id in canvas(id).map(isShowing) == true ? id : nil }
        activityInverses.removeAll()
        activityTargets.removeAll()
        undoManager?.removeAllActions()
        refreshRevertability()
    }

    /// Select a canvas and ask the board view to show it.
    func reveal(_ id: String) {
        guard let canvas = canvas(id) else { return }
        if let page = canvas.spec.page { showPage(page) }
        if selectedID != id { selectedID = id }
        onReveal?(id)
    }

    func setViewport(_ new: Viewport) {
        guard new != viewport else { return }
        viewport = new
        onViewportChange?()
    }

    /// The board file moved, was renamed, or an untitled board got its first file.
    /// A look that still exists where it was keeps pointing there; a look that vanished is looked up again
    /// relative to the new place, which is what happens when the whole look folder moves.
    func fileURLDidChange(to url: URL?) {
        guard url?.standardizedFileURL != fileURL?.standardizedFileURL else { return }
        fileURL = url
        guard let folder else { return }
        for canvas in canvases {
            let stillThere = canvas.lookFolder.map { Self.hasLook($0) } ?? false
            if !stillThere, let path = canvas.spec.look, !path.hasPrefix("/") {
                let moved = URL(fileURLWithPath: path, relativeTo: folder).standardizedFileURL
                if Self.hasLook(moved) {
                    canvas.lookFolder = moved
                    _ = try? canvas.reloadLook()
                    canvas.reloadGraph()
                }
            }
            if let lookFolder = canvas.lookFolder { canvas.spec.look = Self.lookPath(lookFolder, from: folder) }
        }
    }

    // MARK: - Paths

    /// How a board in `folder` names a look folder: relative when the board has a folder, else absolute.
    static func lookPath(_ look: URL, from folder: URL?) -> String {
        guard let folder else { return look.standardizedFileURL.path }
        return relativePath(from: folder, to: look)
    }

    static func relativePath(from base: URL, to target: URL) -> String {
        let b = real(base).pathComponents
        let t = real(target).pathComponents
        var common = 0
        while common < min(b.count, t.count) && b[common] == t[common] { common += 1 }
        let parts = Array(repeating: "..", count: b.count - common) + t[common...]
        return parts.isEmpty ? "." : parts.joined(separator: "/")
    }

    /// The path with symlinks resolved. `URL.resolvingSymlinksInPath` strips /private instead, which puts
    /// a relative path one level off when it's resolved against the real folder.
    static func real(_ url: URL) -> URL {
        let path = url.standardizedFileURL.path
        guard let resolved = realpath(path, nil) else { return url.standardizedFileURL }
        defer { free(resolved) }
        return URL(fileURLWithPath: String(cString: resolved), isDirectory: url.hasDirectoryPath)
    }

    static func hasLook(_ folder: URL) -> Bool {
        FileManager.default.fileExists(atPath: folder.appendingPathComponent(LookFile.lookName).path)
    }

    /// A short, readable reason for a failed read or decode.
    nonisolated static func describe(_ error: Error) -> String {
        switch error {
        case DecodingError.dataCorrupted(let context):
            let underlying = (context.underlyingError as NSError?)?.userInfo[NSDebugDescriptionErrorKey] as? String
            return underlying ?? context.debugDescription
        case DecodingError.keyNotFound(let key, let context):
            return "missing \"\(key.stringValue)\"" + at(context.codingPath)
        case DecodingError.typeMismatch(_, let context), DecodingError.valueNotFound(_, let context):
            return context.debugDescription + at(context.codingPath)
        default:
            return error.localizedDescription
        }
    }

    nonisolated private static func at(_ path: [CodingKey]) -> String {
        path.isEmpty ? "" : " at " + path.map { $0.intValue.map(String.init) ?? $0.stringValue }.joined(separator: ".")
    }
}

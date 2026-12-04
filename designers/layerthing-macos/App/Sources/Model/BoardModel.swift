import Foundation
import LayerThingEngine
import Observation

/// An open board: its pages and canvases, which page shows, what's selected, and what changed. The board
/// file is written from `board`.
@Observable
final class BoardModel {
    /// The view of a page that has never been looked at, before it's fitted to its canvases.
    static let defaultViewport = Viewport(center: [0, 0], zoom: 1)

    var fileURL: URL?
    var canvases: [CanvasModel] = []
    var selectedID: String? = nil
    var pages: [PageSpec]
    private(set) var pageID: String
    /// Newest first.
    var activity: [ActivityEntry] = []

    @ObservationIgnored var activityInverses: [UUID: ActivityInverse] = [:]
    @ObservationIgnored var activityKeys: [UUID: String] = [:]
    @ObservationIgnored var activityTargets: [UUID: WeakCanvas] = [:]
    /// When each entry was last written, counted per board; `activity.list` cursors are these counts.
    @ObservationIgnored var activityRevisions: [UUID: Int] = [:]
    @ObservationIgnored var activityRevision = 0
    /// The showing page has no saved view yet: fit its canvases when it shows.
    @ObservationIgnored var needsFit: Bool
    /// Board-level keys this build doesn't know, written back as they were read.
    @ObservationIgnored var unknownKeys: [String: JSONValue]
    /// Something the board file keeps changed (an edit): write it soon.
    @ObservationIgnored var onChange: (() -> Void)?
    /// Only the view changed (a pan, a zoom, another page shown): write it quietly.
    @ObservationIgnored var onViewportChange: (() -> Void)?
    @ObservationIgnored var onReveal: ((String) -> Void)?
    @ObservationIgnored weak var undoManager: UndoManager? {
        didSet { for canvas in canvases { canvas.undoManager = undoManager } }
    }

    @ObservationIgnored private var canvasCounter = 0
    @ObservationIgnored private var pageCounter = 0

    init(board: Board, fileURL: URL?) {
        self.fileURL = fileURL
        let pages = Self.pages(of: board)
        self.pages = pages
        let shown = board.page.flatMap { id in pages.first { $0.id == id } } ?? pages[0]
        pageID = shown.id
        needsFit = shown.viewport == nil
        unknownKeys = board.unknown
        pageCounter = pages.compactMap { Self.number(in: $0.id, prefix: "p") }.max() ?? 0
        canvasCounter = board.canvases.compactMap { Self.number(in: $0.id, prefix: "c") }.max() ?? 0
        canvases = board.canvases.map { makeCanvas(placed($0)) }
    }

    /// A board file's pages, or for a file with none, the one page every board has.
    static func pages(of board: Board) -> [PageSpec] {
        if let listed = board.pages, !listed.isEmpty {
            var seen = Set<String>()
            return listed.filter { seen.insert($0.id).inserted }
        }
        return [PageSpec(id: PageSpec.firstID, name: PageSpec.firstName, viewport: board.viewport)]
    }

    var folder: URL? { fileURL?.deletingLastPathComponent() }

    /// The board's name: its file name without the extension.
    var name: String { fileURL?.deletingPathExtension().lastPathComponent ?? "Untitled" }

    var selected: CanvasModel? {
        guard let selectedID else { return nil }
        return canvas(selectedID)
    }

    // MARK: - Pages

    /// The showing page's canvases, in list order.
    var pageCanvases: [CanvasModel] { canvases(onPage: pageID) }

    /// The showing page.
    var page: PageSpec { pages.first { $0.id == pageID } ?? pages[0] }

    func page(_ id: String) -> PageSpec? { pages.first { $0.id == id } }

    /// The page a canvas is on. One naming a page the board lacks is on the first page.
    func pageOf(_ canvas: CanvasModel) -> String {
        if let id = canvas.spec.page, pages.contains(where: { $0.id == id }) { return id }
        return pages[0].id
    }

    func canvases(onPage id: String) -> [CanvasModel] {
        canvases.filter { pageOf($0) == id }
    }

    func isShowing(_ canvas: CanvasModel) -> Bool { pageOf(canvas) == pageID }

    /// A page by id, else by name (exactly, then ignoring case).
    func findPage(_ wanted: String) -> PageSpec? {
        let text = wanted.trimmingCharacters(in: .whitespacesAndNewlines)
        return pages.first { $0.id == text }
            ?? pages.first { $0.name == text }
            ?? pages.first { $0.name.compare(text, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }
    }

    /// Shows another page. A selection left on the page that hid is dropped.
    func showPage(_ id: String) {
        guard id != pageID, let shown = page(id) else { return }
        pageID = id
        needsFit = shown.viewport == nil
        if let selected, !isShowing(selected) { selectedID = nil }
        onViewportChange?()
    }

    @discardableResult
    func addPage(name: String? = nil, show: Bool = true, origin: EditOrigin = .designer) -> PageSpec {
        let before = layout
        let trimmed = name?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let new = PageSpec(id: nextPageID(), name: trimmed.isEmpty ? freshPageName() : trimmed)
        pages.append(new)
        if show { showPage(new.id) }
        registerLayout(origin.undoName("Add Page"), before: before)
        changed()
        return new
    }

    /// Deletes a page and closes its canvases. The last page stays.
    func removePage(_ id: String, origin: EditOrigin = .designer) {
        guard pages.count > 1, let index = pages.firstIndex(where: { $0.id == id }) else { return }
        let doomed = canvases(onPage: id)
        for canvas in doomed {
            canvas.endInteractiveMove(cancel: true)
            canvas.endAllHolds()
        }
        let before = layout
        let places = doomed.map { canvas in canvases.firstIndex { $0 === canvas } ?? 0 }
        canvases.removeAll { canvas in doomed.contains { $0 === canvas } }
        pages.remove(at: index)
        if pageID == id {
            let next = pages[max(0, index - 1)]
            pageID = next.id
            needsFit = next.viewport == nil
            onViewportChange?()
        }
        if let selected = selectedID, canvas(selected) == nil { selectedID = nil }
        registerLayout(origin.undoName("Delete Page"), before: before)
        for (canvas, place) in zip(doomed, places) {
            record(ActivityRecord(kind: .close, origin: origin, summary: "Closed \(canvas.title)",
                                  inverse: .putBack(canvas, index: place, selected: false)), canvas: canvas)
        }
        refreshRevertability()
        changed()
    }

    /// Renames a page; a blank name changes nothing.
    func renamePage(_ id: String, to name: String, origin: EditOrigin = .designer) {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let index = pages.firstIndex(where: { $0.id == id }), pages[index].name != trimmed else { return }
        let before = layout
        pages[index].name = trimmed
        registerLayout(origin.undoName("Rename Page"), before: before)
        changed()
    }

    /// Moves a canvas to another page. If it was selected and that page isn't showing, nothing is.
    func move(_ canvasID: String, toPage id: String, origin: EditOrigin = .designer) {
        guard let canvas = canvas(canvasID), page(id) != nil, pageOf(canvas) != id else { return }
        if origin == .claude && canvas.isBeingMoved { return }
        putOnPage(canvas, id, name: origin.undoName("Move to Page"))
    }

    private func putOnPage(_ canvas: CanvasModel, _ id: String, name: String) {
        let before = pageOf(canvas)
        canvas.spec.page = id
        if selectedID == canvas.id && !isShowing(canvas) { selectedID = nil }
        undoManager?.registerStep(name, target: self) { $0.putOnPage(canvas, before, name: name) }
        changed()
    }

    /// The sidebar's drag of pages.
    func movePages(from offsets: IndexSet, to destination: Int) {
        let reordered = Self.moving(pages, from: offsets, to: destination)
        guard reordered.map(\.id) != pages.map(\.id) else { return }
        let before = layout
        pages = reordered
        registerLayout("Move Page", before: before)
        changed()
    }

    private func nextPageID() -> String {
        repeat { pageCounter += 1 } while page("p\(pageCounter)") != nil
        return "p\(pageCounter)"
    }

    private func freshPageName() -> String {
        var number = pages.count + 1
        while pages.contains(where: { $0.name == "Page \(number)" }) { number += 1 }
        return "Page \(number)"
    }

    // MARK: - Canvases

    /// Failed canvases plus the error lines logged since each canvas last loaded.
    var problemCount: Int {
        canvases.reduce(0) { $0 + ($1.status.isFailure ? 1 : 0) + $1.errorsSinceLoad.count }
    }

    func canvas(_ id: String) -> CanvasModel? { canvases.first { $0.id == id } }

    func clearLogs() {
        for canvas in canvases { canvas.clearLogs() }
    }

    /// A model for a canvas spec, tied to this board: its look read from the folder the spec names. A canvas
    /// that can't load says why in its status, which Activity logs.
    func makeCanvas(_ spec: CanvasSpec) -> CanvasModel {
        let (canvas, problem) = build(spec)
        if let problem { canvas.status = .failed(problem) }
        return canvas
    }

    private func build(_ spec: CanvasSpec) -> (CanvasModel, String?) {
        var folder: URL?
        var look: Look?
        var problem: String?
        if spec.url == nil {
            if let path = spec.look, !path.isEmpty {
                let url = lookURL(path)
                folder = url
                var isFolder: ObjCBool = false
                if !FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) || !isFolder.boolValue {
                    problem = LookProblem.folderGone(url)
                } else {
                    do {
                        look = try LookFile.loadLook(folder: url)
                    } catch {
                        problem = LookProblem.unreadable(url, error)
                    }
                }
            } else {
                problem = "This canvas has no look and no url in the board file."
            }
        }
        let canvas = CanvasModel(spec: spec, lookFolder: folder, look: look)
        attach(canvas)
        return (canvas, problem)
    }

    /// A look path from the board file as a folder: absolute, or relative to the board file.
    func lookURL(_ path: String) -> URL {
        let expanded = (path as NSString).expandingTildeInPath
        if expanded.hasPrefix("/") { return URL(fileURLWithPath: expanded, isDirectory: true).standardizedFileURL }
        let base = folder ?? URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
        return base.appendingPathComponent(expanded, isDirectory: true).standardizedFileURL
    }

    private func attach(_ canvas: CanvasModel) {
        canvas.board = self
        canvas.undoManager = undoManager
        canvas.onActivity = { [weak self, weak canvas] record in
            guard let self, let canvas else { return }
            self.record(record, canvas: canvas)
        }
        canvas.onReveal = { [weak self, weak canvas] in
            guard let self, let canvas else { return }
            self.reveal(canvas.id)
        }
    }

    /// A canvas spec with a page this board has: the given one, else the first.
    private func placed(_ spec: CanvasSpec, on fallback: String? = nil) -> CanvasSpec {
        var spec = spec
        if spec.page.flatMap({ self.page($0) }) == nil { spec.page = fallback ?? pages[0].id }
        return spec
    }

    /// A canvas id this board has never used: ids from the file and ids handed out are never given again.
    func nextCanvasID() -> String {
        repeat { canvasCounter += 1 } while canvas("c\(canvasCounter)") != nil
        return "c\(canvasCounter)"
    }

    private func noteCanvasID(_ id: String) {
        if let number = Self.number(in: id, prefix: "c") { canvasCounter = max(canvasCounter, number) }
    }

    private static func number(in id: String, prefix: String) -> Int? {
        guard id.hasPrefix(prefix), let number = Int(id.dropFirst(prefix.count)), number > 0 else { return nil }
        return number
    }

    /// Adds a canvas, on the showing page unless its spec names another.
    @discardableResult
    func add(_ spec: CanvasSpec, origin: EditOrigin = .designer) -> CanvasModel {
        insertNew(spec, origin: origin, action: "Add Canvas")
    }

    private func insertNew(_ spec: CanvasSpec, origin: EditOrigin, action: String) -> CanvasModel {
        noteCanvasID(spec.id)
        let (canvas, problem) = build(placed(spec, on: pageID))
        canvases.append(canvas)
        let name = origin.undoName(action)
        undoManager?.registerStep(name, target: self) { $0.takeOut(canvas, name: name) }
        record(ActivityRecord(kind: .spawn, origin: origin, summary: "Added \(canvas.title)", inverse: .remove), canvas: canvas)
        if let problem { canvas.status = .failed(problem) }
        refreshRevertability()
        changed()
        return canvas
    }

    /// A copy of a canvas beside it, with its size, dials, locks and page, selected.
    @discardableResult
    func duplicate(_ id: String, origin: EditOrigin = .designer) -> CanvasModel? {
        guard let original = canvas(id) else { return nil }
        var spec = original.spec
        spec.id = nextCanvasID()
        spec.position = [original.spec.x + original.spec.width + BoardActions.gap, original.spec.y]
        spec.dials = original.savedDials
        spec.locked = original.locked.isEmpty ? nil : original.locked.sorted()
        spec.page = pageOf(original)
        if spec.url == nil, let folder = original.lookFolder { spec.look = folder.path }
        let copy = insertNew(spec, origin: origin, action: "Duplicate Canvas")
        selectedID = copy.id
        return copy
    }

    /// The sidebar's drag of the showing page's canvases. Canvases on other pages keep their places.
    func moveCanvases(from offsets: IndexSet, to destination: Int) {
        let shown = pageCanvases
        let reordered = Self.moving(shown, from: offsets, to: destination)
        guard !zip(reordered, shown).allSatisfy({ $0 === $1 }) else { return }
        let before = layout
        var all = canvases
        let slots = all.indices.filter { isShowing(all[$0]) }
        for (slot, canvas) in zip(slots, reordered) { all[slot] = canvas }
        canvases = all
        registerLayout("Reorder Canvases", before: before)
        changed()
    }

    /// Closes a canvas. A drag of it is cancelled and its holds end first; Claude can't close a canvas the
    /// designer is dragging.
    func remove(_ id: String, origin: EditOrigin = .designer) {
        guard let canvas = canvas(id) else { return }
        if origin == .claude && canvas.isBeingMoved { return }
        canvas.endInteractiveMove(cancel: true)
        canvas.endAllHolds()
        guard let index = canvases.firstIndex(where: { $0 === canvas }) else { return }
        let wasSelected = selectedID == id
        canvases.remove(at: index)
        if wasSelected { selectedID = nil }
        let name = origin.undoName("Close Canvas")
        undoManager?.registerStep(name, target: self) { $0.putBack(canvas, at: index, selected: wasSelected, name: name) }
        record(ActivityRecord(kind: .close, origin: origin, summary: "Closed \(canvas.title)",
                              inverse: .putBack(canvas, index: index, selected: wasSelected)), canvas: canvas)
        refreshRevertability()
        changed()
    }

    /// Puts a closed canvas back (Revert of a close).
    func restore(_ canvas: CanvasModel, at index: Int, selected: Bool, origin: EditOrigin = .designer) {
        guard !canvases.contains(where: { $0 === canvas }), self.canvas(canvas.id) == nil else { return }
        noteCanvasID(canvas.id)
        attach(canvas)
        canvases.insert(canvas, at: min(max(0, index), canvases.count))
        if selected { selectedID = canvas.id }
        let name = origin.undoName("Restore Canvas")
        undoManager?.registerStep(name, target: self) { $0.takeOut(canvas, name: name) }
        record(ActivityRecord(kind: .spawn, origin: origin, summary: "Restored \(canvas.title)", inverse: .remove), canvas: canvas)
        refreshRevertability()
        changed()
    }

    /// Undo of an add, redo of a close.
    private func takeOut(_ canvas: CanvasModel, name: String) {
        guard let index = canvases.firstIndex(where: { $0 === canvas }) else { return }
        canvas.endInteractiveMove(cancel: true)
        let wasSelected = selectedID == canvas.id
        canvases.remove(at: index)
        if wasSelected { selectedID = nil }
        undoManager?.registerStep(name, target: self) { $0.putBack(canvas, at: index, selected: wasSelected, name: name) }
        refreshRevertability()
        changed()
    }

    /// Undo of a close, redo of an add.
    private func putBack(_ canvas: CanvasModel, at index: Int, selected: Bool, name: String) {
        guard !canvases.contains(where: { $0 === canvas }) else { return }
        attach(canvas)
        canvases.insert(canvas, at: min(max(0, index), canvases.count))
        if selected { selectedID = canvas.id }
        undoManager?.registerStep(name, target: self) { $0.takeOut(canvas, name: name) }
        refreshRevertability()
        changed()
    }

    /// The board file was read again (Revert To, or it changed on disk): every canvas is a new model, and
    /// undo steps about the old ones go.
    func replace(with board: Board) {
        if let undoManager {
            undoManager.removeAllActions(withTarget: self)
            for canvas in canvases { undoManager.removeAllActions(withTarget: canvas) }
        }
        for canvas in canvases {
            canvas.endInteractiveMove(cancel: true)
            canvas.onActivity = nil
            canvas.onReveal = nil
            canvas.board = nil
        }
        let shownBefore = pageID
        let selectedBefore = selectedID
        let newPages = Self.pages(of: board)
        pages = newPages
        let shown = board.page.flatMap { id in newPages.first { $0.id == id } }
            ?? newPages.first { $0.id == shownBefore } ?? newPages[0]
        pageID = shown.id
        needsFit = shown.viewport == nil
        unknownKeys = board.unknown
        pageCounter = max(pageCounter, newPages.compactMap { Self.number(in: $0.id, prefix: "p") }.max() ?? 0)
        canvasCounter = max(canvasCounter, board.canvases.compactMap { Self.number(in: $0.id, prefix: "c") }.max() ?? 0)
        canvases = board.canvases.map { makeCanvas(placed($0)) }
        if let selectedBefore, canvas(selectedBefore) == nil { selectedID = nil }
        refreshRevertability()
    }

    /// Shows a canvas's page, selects it, and asks the board view to bring it into view.
    func reveal(_ id: String) {
        guard let canvas = canvas(id) else { return }
        if !isShowing(canvas) { showPage(pageOf(canvas)) }
        if selectedID != id { selectedID = id }
        onReveal?(id)
    }

    // MARK: - View

    /// The showing page's view.
    var viewport: Viewport {
        get { page.viewport ?? Self.defaultViewport }
        set { setViewport(newValue) }
    }

    func setViewport(_ new: Viewport) {
        guard let index = pages.firstIndex(where: { $0.id == pageID }), pages[index].viewport != new else { return }
        pages[index].viewport = new
        onViewportChange?()
    }

    // MARK: - The file

    /// The board as its file keeps it, look paths relative to the board's folder.
    var board: Board { board(relativeTo: folder) }

    /// The board as a file in `folder` keeps it. Live dial values count, even mid-drag. A board with one
    /// page still called "Page 1" is written the way boards were before pages.
    func board(relativeTo folder: URL?) -> Board {
        let onePage = pages.count == 1 && pages[0].id == PageSpec.firstID && pages[0].name == PageSpec.firstName
            && pages[0].unknown.isEmpty
        var file = Board(canvases: canvases.map { canvas in
            var spec = canvas.spec
            spec.dials = canvas.savedDials
            spec.locked = canvas.locked.isEmpty ? nil : canvas.locked.sorted()
            if spec.url == nil, let look = canvas.lookFolder { spec.look = Self.lookPath(look, from: folder) }
            spec.page = onePage ? nil : pageOf(canvas)
            return spec
        })
        if onePage {
            file.viewport = pages[0].viewport
        } else {
            file.pages = pages
            file.page = pageID
        }
        file.unknown = unknownKeys
        return file
    }

    /// The board file moved: look paths now count from its new folder.
    func fileURLDidChange(to url: URL?) {
        guard url != fileURL else { return }
        fileURL = url
        let base = folder
        for canvas in canvases where canvas.spec.url == nil {
            guard let look = canvas.lookFolder else { continue }
            let path = Self.lookPath(look, from: base)
            if canvas.spec.look != path { canvas.spec.look = path }
        }
    }

    /// How the board file names a look folder: relative to the board's folder when they share more than the
    /// root, else absolute.
    static func lookPath(_ look: URL, from folder: URL?) -> String {
        guard let folder else { return look.standardizedFileURL.path }
        return relativePath(from: folder, to: look)
    }

    static func relativePath(from base: URL, to target: URL) -> String {
        let from = real(base).pathComponents
        let to = real(target).pathComponents
        var common = 0
        while common < from.count, common < to.count, from[common] == to[common] { common += 1 }
        guard common > 1 else { return real(target).path }
        let parts = Array(repeating: "..", count: from.count - common) + Array(to[common...])
        return parts.isEmpty ? "." : parts.joined(separator: "/")
    }

    /// A file URL with `..` and symbolic links resolved, so two paths to one place compare equal.
    static func real(_ url: URL) -> URL {
        url.standardizedFileURL.resolvingSymlinksInPath()
    }

    static func hasLook(_ folder: URL) -> Bool {
        FileManager.default.fileExists(atPath: folder.appendingPathComponent(LookFile.lookName).path)
    }

    /// An error in words a designer can act on: a command's own message, where a file's JSON went wrong, or
    /// the system's description.
    nonisolated static func describe(_ error: Error) -> String {
        if let command = error as? CommandError { return command.message }
        if let decoding = error as? DecodingError { return describe(decoding: decoding) }
        let ns = error as NSError
        if ns.domain == NSCocoaErrorDomain, ns.code == NSFileReadNoSuchFileError || ns.code == NSFileNoSuchFileError {
            if let path = (ns.userInfo[NSFilePathErrorKey] as? String) ?? (ns.userInfo[NSURLErrorKey] as? URL)?.path {
                return "There's no file at \(path)."
            }
        }
        return ns.localizedDescription
    }

    nonisolated private static func describe(decoding error: DecodingError) -> String {
        func path(_ keys: [any CodingKey]) -> String {
            var text = ""
            for key in keys {
                if let index = key.intValue {
                    text += "[\(index)]"
                } else {
                    text += text.isEmpty ? key.stringValue : ".\(key.stringValue)"
                }
            }
            return text
        }
        func at(_ keys: [any CodingKey], _ message: String) -> String {
            let place = path(keys)
            return place.isEmpty ? message : "\(place): \(message)"
        }
        if case .keyNotFound(let key, let context) = error {
            return at(context.codingPath, "\"\(key.stringValue)\" is missing")
        }
        if case .typeMismatch(let type, let context) = error {
            return at(context.codingPath, "expected \(kind(of: type))")
        }
        if case .valueNotFound(let type, let context) = error {
            return at(context.codingPath, "expected \(kind(of: type)), found null")
        }
        if case .dataCorrupted(let context) = error {
            if let underlying = context.underlyingError as NSError?,
               let detail = underlying.userInfo[NSDebugDescriptionErrorKey] as? String {
                return at(context.codingPath, "not valid JSON (\(detail))")
            }
            return at(context.codingPath, context.debugDescription)
        }
        return error.localizedDescription
    }

    nonisolated private static func kind(of type: Any.Type) -> String {
        let name = String(describing: type)
        if name.hasPrefix("String") { return "text" }
        if name.hasPrefix("Double") || name.hasPrefix("Int") || name.hasPrefix("Float") { return "a number" }
        if name.hasPrefix("Bool") { return "true or false" }
        if name.hasPrefix("Array") { return "a list" }
        if name.hasPrefix("Dictionary") { return "an object" }
        return name
    }

    // MARK: - Changes and undo

    private func changed() {
        onChange?()
    }

    /// A canvas's spec changed: the board file needs writing.
    func canvasDidChange(_ canvas: CanvasModel) {
        changed()
    }

    /// Pages, the showing page, the canvas list and the selection, for undoing page and order edits.
    private struct Layout {
        var pages: [PageSpec]
        var pageID: String
        var canvases: [CanvasModel]
        var selectedID: String?
    }

    private var layout: Layout {
        Layout(pages: pages, pageID: pageID, canvases: canvases, selectedID: selectedID)
    }

    private func registerLayout(_ name: String, before: Layout) {
        undoManager?.registerStep(name, target: self) { $0.putLayout(before, name: name) }
    }

    /// Puts a layout back. Pages keep the views they have now; only names, order and membership go back.
    private func putLayout(_ old: Layout, name: String) {
        let now = layout
        var views: [String: Viewport?] = [:]
        for page in pages { views.updateValue(page.viewport, forKey: page.id) }
        pages = old.pages.map { page in
            var page = page
            if let view = views[page.id] { page.viewport = view }
            return page
        }
        canvases = old.canvases
        for canvas in canvases { attach(canvas) }
        let shown = pages.contains { $0.id == old.pageID } ? old.pageID : pages[0].id
        if shown != pageID {
            pageID = shown
            needsFit = page.viewport == nil
            onViewportChange?()
        }
        selectedID = old.selectedID.flatMap { id in canvas(id) != nil ? id : nil }
        registerLayout(name, before: now)
        refreshRevertability()
        changed()
    }

    /// `items` with the ones at `offsets` moved to `destination`, as a list's drag reorders it.
    static func moving<T>(_ items: [T], from offsets: IndexSet, to destination: Int) -> [T] {
        let picked = offsets.filter { items.indices.contains($0) }
        let moved = picked.map { items[$0] }
        var rest: [T] = []
        for (index, item) in items.enumerated() where !picked.contains(index) { rest.append(item) }
        let shift = picked.filter { $0 < destination }.count
        rest.insert(contentsOf: moved, at: min(max(0, destination - shift), rest.count))
        return rest
    }
}

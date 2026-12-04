import AppKit
import LayerThingEngine

/// A board file (`*.layerthing`) open in a window. Edits are written back on their own a moment after they
/// stop; a change only to the view (a pan, a zoom, another page shown) is written quietly, and never over a
/// file someone else changed since this document read or wrote it.
final class BoardDocument: NSDocument {
    /// The document type in Info.plist.
    static let typeName = "cool.wizard.layerthing.board"
    /// How long after the last change the file is written.
    static let savePause: Duration = .seconds(1)

    let model: BoardModel
    /// A write failed and the designer was told; later failures stay quiet until a write succeeds.
    private(set) var saveFailureShown = false

    private var pendingSave: Task<Void, Never>?
    /// The pending write is only for the view, so it yields to a file changed elsewhere.
    private var pendingIsQuiet = true
    /// Where a save in progress is writing (Save As may write somewhere new), so look paths count from there.
    private let saveTarget = SaveTarget()
    /// The file's modification date when this document last read or wrote it itself.
    private var knownDate: Date?

    override init() {
        model = BoardModel(board: Board(), fileURL: nil)
        super.init()
        model.undoManager = undoManager
        model.onChange = { [weak self] in self?.scheduleSave(quiet: false) }
        model.onViewportChange = { [weak self] in self?.scheduleSave(quiet: true) }
    }

    nonisolated override class var autosavesInPlace: Bool { true }

    override func makeWindowControllers() {
        addWindowController(BoardWindowController(document: self))
    }

    /// Headless runs park the window off screen and see-through, so canvases still draw and screenshot
    /// with nothing showing. A board opened while LayerThing is in the background goes behind other windows
    /// and never takes focus.
    override func showWindows() {
        if AppDelegate.headless {
            for controller in windowControllers {
                guard let window = controller.window else { continue }
                window.alphaValue = 0
                window.ignoresMouseEvents = true
                window.setFrameOrigin(NSPoint(x: -30000, y: -30000))
                window.orderBack(nil)
            }
            return
        }
        if NSApp.isActive {
            super.showWindows()
        } else {
            for controller in windowControllers { controller.window?.orderBack(nil) }
        }
    }

    var boardViewController: BoardViewController? {
        (windowControllers.first as? BoardWindowController)?.boardViewController
    }

    // MARK: - Reading and writing

    nonisolated override func read(from url: URL, ofType typeName: String) throws {
        let board = try LookFile.loadBoard(url)
        let date = Self.modificationDate(of: url)
        MainActor.assumeIsolated {
            self.load(board, from: url, date: date)
        }
    }

    private func load(_ board: Board, from url: URL, date: Date?) {
        cancelScheduledSave()
        knownDate = date
        model.fileURL = url
        model.replace(with: board)
    }

    nonisolated override func writeSafely(to url: URL, ofType typeName: String,
                                          for saveOperation: NSDocument.SaveOperationType) throws {
        saveTarget.url = url
        defer { saveTarget.url = nil }
        try super.writeSafely(to: url, ofType: typeName, for: saveOperation)
    }

    override func data(ofType typeName: String) throws -> Data {
        let folder = saveTarget.url?.deletingLastPathComponent() ?? model.folder
        return try LookFile.encodeBoard(model.board(relativeTo: folder))
    }

    /// The file moved (Save As, Move To, a rename in the Finder): look paths now count from its new folder,
    /// so it's written again for them to follow.
    nonisolated override var fileURL: URL? {
        get { super.fileURL }
        set {
            let old = super.fileURL
            super.fileURL = newValue
            guard old != newValue else { return }
            if Thread.isMainThread {
                MainActor.assumeIsolated { self.fileDidMove(from: old, to: newValue) }
            } else {
                Task { @MainActor in self.fileDidMove(from: old, to: newValue) }
            }
        }
    }

    private func fileDidMove(from old: URL?, to new: URL?) {
        let oldFolder = model.folder.map(BoardModel.real)
        model.fileURLDidChange(to: new)
        for controller in windowControllers {
            (controller as? BoardWindowController)?.boardFileDidChange(to: new)
        }
        let newFolder = new.map { BoardModel.real($0.deletingLastPathComponent()) }
        if old != nil, newFolder != nil, oldFolder != newFolder { scheduleSave(quiet: true) }
    }

    // MARK: - Writing on its own

    private func scheduleSave(quiet: Bool) {
        guard fileURL != nil else { return }
        pendingIsQuiet = pendingSave == nil ? quiet : (pendingIsQuiet && quiet)
        pendingSave?.cancel()
        pendingSave = Task { [weak self] in
            try? await Task.sleep(for: Self.savePause)
            guard !Task.isCancelled else { return }
            self?.writePending()
        }
    }

    /// Drops a write that hasn't happened yet.
    func cancelScheduledSave() {
        pendingSave?.cancel()
        pendingSave = nil
        pendingIsQuiet = true
    }

    private func writePending() {
        let quiet = pendingIsQuiet
        pendingSave = nil
        pendingIsQuiet = true
        guard let url = fileURL else { return }
        if quiet && changedElsewhere(url) { return }
        do {
            try write(to: url)
            if !quiet { updateChangeCount(.changeAutosaved) }
        } catch {
            reportSaveFailure(error)
        }
    }

    /// Writes the board now (`board.save`) and returns where.
    @discardableResult
    func saveNow() throws -> URL {
        guard let url = fileURL else {
            throw CommandError("\(model.name) has no file yet. Save it in LayerThing first (File ▸ Save).")
        }
        cancelScheduledSave()
        try write(to: url)
        updateChangeCount(.changeCleared)
        return url
    }

    private func write(to url: URL) throws {
        let data = try data(ofType: fileType ?? Self.typeName)
        var coordination: NSError?
        var failure: Error?
        NSFileCoordinator(filePresenter: self).coordinate(writingItemAt: url, options: .forReplacing, error: &coordination) { target in
            do {
                try data.write(to: target, options: .atomic)
            } catch {
                failure = error
            }
        }
        if let error = coordination ?? failure { throw error }
        let written = Self.modificationDate(of: url)
        knownDate = written
        fileModificationDate = written
        saveFailureShown = false
    }

    /// The file on disk isn't the one this document last read or wrote (or it's gone). The newer of its own
    /// note and NSDocument's counts, since NSDocument's saves and reverts move only its own.
    private func changedElsewhere(_ url: URL) -> Bool {
        guard let onDisk = Self.modificationDate(of: url) else { return true }
        let known = [knownDate, fileModificationDate].compactMap { $0 }.max()
        guard let known else { return false }
        return abs(onDisk.timeIntervalSince(known)) > 0.01
    }

    nonisolated private static func modificationDate(of url: URL) -> Date? {
        (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date
    }

    private func reportSaveFailure(_ error: Error) {
        NSLog("LayerThing: couldn’t write %@: %@", fileURL?.path ?? model.name, BoardModel.describe(error))
        guard !saveFailureShown else { return }
        saveFailureShown = true
        guard !AppDelegate.headless, let window = windowControllers.first?.window else { return }
        presentError(error, modalFor: window, delegate: nil, didPresent: nil, contextInfo: nil)
    }
}

/// The URL a save is writing to, readable from whichever thread NSDocument writes on.
private nonisolated final class SaveTarget: @unchecked Sendable {
    private let lock = NSLock()
    private var value: URL?

    var url: URL? {
        get { lock.withLock { value } }
        set { lock.withLock { value = newValue } }
    }
}

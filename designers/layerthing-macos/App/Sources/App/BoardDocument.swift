import AppKit
import LayerThingEngine

/// A `.layerthing` board index. Double-clicking one opens it here.
/// Saves itself a moment after each change; look paths are written relative to wherever the file goes.
final class BoardDocument: NSDocument {
    static let typeName = "cool.wizard.layerthing.board"

    private(set) var model = BoardModel(board: Board(), fileURL: nil) {
        didSet { wire() }
    }

    /// How long changes settle before the board is written.
    static let savePause: Duration = .seconds(1)

    private var saveTask: Task<Void, Never>?
    /// A write failed and the designer has been told; they aren't told again until a write works.
    private(set) var saveFailureShown = false
    /// The folder the file being written will live in; nil while writing an untitled board's autosave,
    /// whose look paths stay absolute.
    private var writeFolder: URL??

    override init() {
        super.init()
        wire()
    }

    nonisolated override class var autosavesInPlace: Bool { true }

    /// "first-board", not "first-board.layerthing", in the title bar and the Window menu.
    override var displayName: String! {
        get { fileURL?.deletingPathExtension().lastPathComponent ?? super.displayName }
        set { super.displayName = newValue }
    }

    override func makeWindowControllers() {
        addWindowController(BoardWindowController(document: self))
    }

    /// A board opened while LayerThing is in the background goes behind every other window instead of over
    /// whatever the designer is doing. That leaves only Claude's opens over the control socket behind: boards opened
    /// from Finder or another app are brought to the front by AppDelegate once LayerThing comes forward.
    /// Headless test runs park the window where nothing shows.
    override func showWindows() {
        if AppDelegate.headless {
            windowControllers.compactMap(\.window).forEach(Self.park)
        } else if NSApp.isActive {
            super.showWindows()
        } else {
            windowControllers.compactMap(\.window).forEach { $0.orderBack(nil) }
        }
    }

    /// Off every screen (BoardWindow doesn't pull it back), transparent, click-through, out of Mission
    /// Control and window cycling, and never saved or restored. The window keeps its title bar and toolbar,
    /// so the board lays out as it does on screen, and it stays ordered in, so WebKit and Metal keep
    /// rendering for screenshots.
    private static func park(_ window: NSWindow) {
        window.setFrameAutosaveName("")
        window.isRestorable = false
        window.alphaValue = 0
        window.ignoresMouseEvents = true
        window.hasShadow = false
        window.collectionBehavior.formUnion([.transient, .ignoresCycle])
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderBack(nil)
    }

    var boardViewController: BoardViewController? {
        windowControllers.lazy.compactMap { ($0 as? BoardWindowController)?.boardViewController }.first
    }

    // AppKit reads documents on the main thread unless canConcurrentlyReadDocuments says otherwise.
    nonisolated override func read(from url: URL, ofType typeName: String) throws {
        let board: Board
        do {
            board = try LookFile.decodeBoard(Data(contentsOf: url))
        } catch {
            // NSDocument's own message for a decode failure is "The data is missing."
            throw CommandError("Can't read \(url.lastPathComponent): \(BoardModel.describe(error))")
        }
        MainActor.assumeIsolated {
            if windowControllers.isEmpty {
                model = BoardModel(board: board, fileURL: fileURL ?? url)
            } else {
                // Revert To, or the file changed on disk: the open window keeps its model and shows the file's canvases.
                model.replace(with: board)
            }
        }
    }

    nonisolated override func writeSafely(to url: URL, ofType typeName: String, for saveOperation: NSDocument.SaveOperationType) throws {
        try MainActor.assumeIsolated {
            writeFolder = saveOperation == .autosaveElsewhereOperation ? .some(nil) : url.deletingLastPathComponent()
            defer { writeFolder = nil }
            try super.writeSafely(to: url, ofType: typeName, for: saveOperation)
        }
    }

    override func data(ofType typeName: String) throws -> Data {
        try LookFile.encode(model.board(relativeTo: writeFolder ?? model.folder))
    }

    nonisolated override var fileURL: URL? {
        didSet {
            let url = fileURL
            let changed = { @MainActor [weak self] in
                guard let self else { return }
                let old = model.fileURL
                model.fileURLDidChange(to: url)
                for controller in windowControllers { (controller as? BoardWindowController)?.boardFileDidChange(to: url) }
                // Move To… or a move in Finder: the file on disk still names looks from the old folder.
                if let old, let url, old.deletingLastPathComponent().standardizedFileURL != url.deletingLastPathComponent().standardizedFileURL,
                   model.canvases.contains(where: { $0.lookFolder != nil }) {
                    scheduleSave()
                }
            }
            if Thread.isMainThread {
                MainActor.assumeIsolated { changed() }
            } else {
                DispatchQueue.main.async { changed() }
            }
        }
    }

    private func wire() {
        model.onChange = { [weak self] in self?.boardDidChange() }
        model.onViewportChange = { [weak self] in self?.viewportDidChange() }
        model.undoManager = undoManager
    }

    /// Write once things settle. Every edit registers an undo step, and the document counts those
    /// itself (done, undone, redone), so counting here too would mean undoing back to the saved board
    /// still read as edited.
    private func boardDidChange() {
        scheduleSave()
    }

    /// Looking around isn't an edit, so the document isn't marked edited; but the board file keeps the
    /// view, so once the view settles it's written quietly.
    private func viewportDidChange() {
        scheduleSave()
    }

    /// Write once things settle: an autosave when there are edits (it carries the view too), else a quiet
    /// write of the view and anything else that isn't an edit. Untitled boards keep their view until
    /// they're saved. The quiet write skips when someone else (Claude, git) changed the file since it was
    /// read or written: the document reads that change in instead. (NSDocument would refuse the write
    /// anyway, with a conflict error that isn't worth an alert for a moved view.)
    private func scheduleSave() {
        saveTask?.cancel()
        saveTask = Task { [weak self] in
            try? await Task.sleep(for: Self.savePause)
            guard !Task.isCancelled, let self else { return }
            if self.hasUnautosavedChanges {
                self.autosave(withImplicitCancellability: false) { [weak self] in self?.saveDidFinish($0) }
            } else if let url = self.fileURL, let type = self.fileType {
                guard !self.fileChangedOnDisk else { return }
                self.save(to: url, ofType: type, for: .autosaveInPlaceOperation) { [weak self] in self?.saveDidFinish($0) }
            }
        }
    }

    /// The file's modification date is later than the one this document last read or wrote.
    private var fileChangedOnDisk: Bool {
        guard let url = fileURL, let known = fileModificationDate,
              let current = (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date else { return false }
        return current > known
    }

    /// Drop a write that's waiting for things to settle.
    func cancelScheduledSave() {
        saveTask?.cancel()
        saveTask = nil
    }

    /// Say once, as a sheet on the board's window, that the board can't be written, so edits aren't
    /// silently lost; say it again only after a write has worked in between. Headless runs and a document
    /// with no window log it instead.
    private func saveDidFinish(_ error: Error?) {
        guard let error else {
            saveFailureShown = false
            return
        }
        let cancelled = (error as NSError).domain == NSCocoaErrorDomain && (error as NSError).code == NSUserCancelledError
        guard !cancelled, !saveFailureShown else { return }
        saveFailureShown = true
        if !AppDelegate.headless, let window = windowControllers.first?.window {
            presentError(error, modalFor: window, delegate: nil, didPresent: nil, contextInfo: nil)
        } else {
            NSLog("LayerThing: can't save %@: %@", displayName ?? "board", error.localizedDescription)
        }
    }
}

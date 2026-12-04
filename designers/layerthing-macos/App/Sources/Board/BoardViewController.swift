import AppKit
import LayerThingEngine

/// Keeps the board view in step with a `BoardModel`: one `CanvasItem` per canvas, captions, error plates and
/// the selection ring placed at screen scale, off-screen canvases put to sleep, canvases nobody is looking at
/// frozen to their last picture (`FreezePolicy`), and the viewport saved after a pause. In the responder chain right after the board view, it answers the View menu's zoom actions,
/// Delete, Close Canvas, Show in Finder and Select Next/Previous Canvas while the board has focus.
/// When the board's window closes, every canvas stops: display links, file watchers and web views go.
final class BoardViewController: NSViewController, BoardViewDelegate, NSMenuItemValidation {
    let model: BoardModel
    private var items: [String: CanvasItem] = [:]
    private var commitViewport: Task<Void, Never>?
    private var placedFirstViewport = false
    /// The page whose canvases and view the board view has now.
    private var shownPageID = ""
    /// The canvases `syncCanvases` last set up, in order.
    private var lastSynced: [ObjectIdentifier] = []
    /// The window closed and every canvas was torn down; nothing is built again.
    private(set) var isClosed = false
    private var freezePassQueued = false
    /// A pass once the view stops moving: pan and zoom move pictures, they don't wake pages.
    private var freezeAfterMove: Task<Void, Never>?
    /// How long the view rests before canvases wake or freeze for it.
    static let freezeRest: Duration = .milliseconds(250)
    /// The next look at canvases still lingering live, and when it's due.
    private var freezeCheck: (task: Task<Void, Never>, due: TimeInterval)?

    /// View points kept above a fitted rect for the captions: a caption line, its gap and the ring.
    static let captionRoom: CGFloat = 24

    /// Canvases this far outside the view (as a share of the view's size) still count as visible, so
    /// web views are awake before they slide into view.
    static let wakeMargin: CGFloat = 0.25

    init(model: BoardModel) {
        self.model = model
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    var boardView: BoardView { view as! BoardView }

    override func loadView() {
        let board = BoardView(frame: NSRect(x: 0, y: 0, width: 1000, height: 700))
        view = board
        let v = model.viewport
        board.setViewport(center: CGPoint(x: v.center.first ?? 0, y: v.center.dropFirst().first ?? 0), zoom: v.zoom)
        board.delegate = self
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        shownPageID = model.pageID
        // The showing page's canvases. Reading them touches every canvas's spec, so this fires on moves and
        // dial edits too; only a change in which canvases show does any work.
        track({ [weak self] in self?.model.pageCanvases.map { ObjectIdentifier($0) } }) { [weak self] shown in
            guard let self, shown != lastSynced || items.isEmpty else { return }
            lastSynced = shown
            syncCanvases()
        }
        track({ [weak self] in self?.model.pageID }) { [weak self] _ in self?.pageDidChange() }
        track({ [weak self] in self.map { $0.model.selectedID ?? "" } }) { [weak self] _ in
            self?.applySelection()
        }
        model.onReveal = { [weak self] id in self?.reveal(id) }
        boardView.overlay.onRingWidthChange = { [weak self] in self?.layoutOverlay() }
        // Object nil: the board's window isn't known yet, so each handler checks it's this one.
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(windowWillClose), name: NSWindow.willCloseNotification, object: nil)
        center.addObserver(self, selector: #selector(windowKeyChanged), name: NSWindow.didBecomeKeyNotification, object: nil)
        center.addObserver(self, selector: #selector(windowKeyChanged), name: NSWindow.didResignKeyNotification, object: nil)
    }

    @objc private func windowWillClose(_ note: Notification) {
        guard let window = note.object as? NSWindow, window === view.window else { return }
        tearDownAll()
    }

    @objc private func windowKeyChanged(_ note: Notification) {
        guard let window = note.object as? NSWindow, window === view.window else { return }
        applyEmphasis()
    }

    /// The ring and the selected caption go grey while the window isn't key.
    private func applyEmphasis() {
        let key = view.window?.isKeyWindow ?? false
        boardView.overlay.isEmphasized = key
        for item in items.values { item.caption.isEmphasized = key }
    }

    /// Stop every canvas for good: the board's window is closing.
    func tearDownAll() {
        guard !isClosed else { return }
        isClosed = true
        freezeCheck?.task.cancel()
        freezeCheck = nil
        freezeAfterMove?.cancel()
        for item in items.values { item.tearDown() }
        items.removeAll()
        boardView.world.subviews = []
    }

    /// Another page shows: its canvases replace the old page's, and the view goes where that page was last
    /// looked at, or fits its canvases the first time.
    private func pageDidChange() {
        guard model.pageID != shownPageID else { return }
        shownPageID = model.pageID
        // A view of the old page that hasn't been saved yet must not land on the new one.
        commitViewport?.cancel()
        syncCanvases()
        if model.needsFit {
            guard placedFirstViewport else { return }
            model.needsFit = false
            let v = BoardModel.defaultViewport
            boardView.setViewport(center: CGPoint(x: v.center[0], y: v.center[1]), zoom: v.zoom)
            zoomToFit()
        } else {
            let v = model.viewport
            boardView.setViewport(center: CGPoint(x: v.center.first ?? 0, y: v.center.dropFirst().first ?? 0), zoom: v.zoom)
        }
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        guard !placedFirstViewport, view.window != nil, view.bounds.width > 0 else { return }
        placedFirstViewport = true
        if model.needsFit {
            model.needsFit = false
            zoomToFit()
        }
        #if DEBUG
        PanBench.startIfAsked(self)
        #endif
    }

    /// How many canvases are awake (not culled).
    var awakeCount: Int { items.values.filter(\.isActive).count }
    /// How many web canvases have a live web view.
    var liveWebCount: Int { items.values.filter { $0.isWeb && $0.isLive }.count }
    /// Every canvas's GPU time for its latest frame, by id, for the Metal canvases that drew one.
    var gpuFrameTimes: [String: Double] { items.compactMapValues { $0.host?.gpuFrameTime } }

    // MARK: - Canvases

    func item(_ id: String) -> CanvasItem? {
        syncCanvases()
        return items[id]
    }

    private func syncCanvases() {
        guard !isClosed else { return }
        let canvases = model.pageCanvases
        lastSynced = canvases.map { ObjectIdentifier($0) }
        // Canvases that were closed or are on another page give up their views.
        for (id, item) in items where !canvases.contains(where: { $0 === item.canvas }) {
            item.tearDown()
            items[id] = nil
        }
        for canvas in canvases where items[canvas.id] == nil {
            let item = CanvasItem(canvas: canvas)
            item.onLayoutChange = { [weak self, weak item] in
                guard let self, let item else { return }
                self.updateCulling()
                self.scheduleFreezePass()
                self.place(item, among: self.items.values.filter(\.isActive))
                if self.model.selectedID == item.canvas.id { self.placeRing() }
            }
            item.onFreezeChange = { [weak self] in self?.scheduleFreezePass() }
            let element = item.accessibilityElement
            element.board = boardView
            element.isSelected = { [weak self, weak canvas] in self?.model.selectedID == canvas?.id }
            element.onSelect = { [weak self, weak canvas] in
                guard let self, let canvas else { return }
                model.selectedID = canvas.id
                reveal(canvas.id)
            }
            element.onZoom = { [weak self, weak canvas] in
                guard let self, let canvas else { return }
                model.selectedID = canvas.id
                zoomToSelection(nil)
            }
            element.onRoll = { [weak canvas] in
                guard let canvas else { return }
                _ = canvas.roll(canvas.rollableDialIDs)
            }
            element.canRoll = { [weak canvas] in canvas?.canRoll ?? false }
            element.onClose = { [weak self, weak canvas] in
                guard let self, let canvas else { return }
                model.remove(canvas.id)
            }
            item.caption.isEmphasized = view.window?.isKeyWindow ?? true
            items[canvas.id] = item
            boardView.overlay.addSubview(item.plate, positioned: .below, relativeTo: nil)
            boardView.overlay.addSubview(item.caption)
        }
        // Later canvases stack on top. Assigning `subviews` reorders without removing views that stay.
        let stack = canvases.compactMap { items[$0.id]?.container }
        if boardView.world.subviews != stack { boardView.world.subviews = stack }
        for item in items.values where item.canvas.isTransitioning { item.startTicking() }
        updateCulling()
        applyDisplayScale()
        scheduleFreezePass()
        layoutOverlay()
        applySelection()
    }

    // MARK: - Overlay

    private func layoutOverlay() {
        let awake = items.values.filter(\.isActive)
        for item in items.values { place(item, among: awake) }
        placeRing()
    }

    /// Put a canvas's caption just above it and its error plate across its top. Captions hide when the
    /// canvas is asleep, too narrow to name, or zoomed out so far that the caption would sit on another
    /// canvas. Only `awake` canvases can cover a caption, so a big board checks only what's near the view.
    private func place(_ item: CanvasItem, among awake: [CanvasItem]) {
        let r = boardView.viewRect(item.boardRect)
        let height = item.caption.height
        let frame = boardView.overlay.backingAlignedRect(
            CGRect(x: r.minX, y: r.minY - height - 4 - boardView.overlay.ringWidth, width: max(0, r.width), height: height),
            options: .alignAllEdgesNearest)
        if item.caption.frame != frame { item.caption.frame = frame }
        var hidden = !item.isActive || r.width < 32
        if !hidden {
            let above = (height + 4 + boardView.overlay.ringWidth) / boardView.zoom
            let board = CGRect(x: item.boardRect.minX, y: item.boardRect.minY - above, width: item.boardRect.width, height: above)
            hidden = awake.contains { $0 !== item && $0.boardRect.intersects(board) }
        }
        if item.caption.isHidden != hidden { item.caption.isHidden = hidden }
        item.plate.place(over: r, visible: item.isActive && item.canvas.status.isFailure)
    }

    private func placeRing() {
        let rect = model.selectedID.flatMap { items[$0] }.map { boardView.viewRect($0.boardRect) }
        boardView.overlay.placeRing(around: rect)
    }

    private func applySelection() {
        scheduleFreezePass()
        for (id, item) in items { item.caption.isSelected = id == model.selectedID }
        // Looked at now, so no longer new.
        if let selected = model.selected, selected.isNewFromClaude { selected.isNewFromClaude = false }
        placeRing()
        NSAccessibility.post(element: boardView, notification: .selectedChildrenChanged)
    }

    /// Wake canvases near the view, put the rest to sleep.
    private func updateCulling() {
        let visible = boardView.visibleBoardRect
        let margin = max(visible.width, visible.height) * Self.wakeMargin
        let awake = visible.insetBy(dx: -margin, dy: -margin)
        for item in items.values { item.setActive(awake.intersects(item.boardRect)) }
    }

    /// Tell every canvas how big it shows, once the view rests: Metal sizes its drawable to it, and
    /// meanwhile Core Animation scales the last frame.
    private func applyDisplayScale() {
        let scale = boardView.zoom * (view.window?.backingScaleFactor ?? 2)
        for item in items.values { item.setDisplayScale(scale) }
    }

    // MARK: - Freezing

    /// Decide again at the end of this turn of the run loop, once however many ask.
    private func scheduleFreezePass() {
        guard !freezePassQueued, !isClosed else { return }
        freezePassQueued = true
        Task { [weak self] in
            guard let self else { return }
            freezePassQueued = false
            applyFreezePolicy()
        }
    }

    /// Keep live the canvases that are wanted (in the view and at least `FreezePolicy.smallSide` points,
    /// selected, or being screenshotted) and those that need a picture, within the web view cap; freeze the
    /// rest once they've lingered.
    private func applyFreezePolicy() {
        guard !isClosed else { return }
        let now = CACurrentMediaTime()
        let bounds = boardView.bounds
        var candidates: [FreezePolicy.Candidate] = []
        for (id, item) in items where item.host != nil {
            let r = boardView.viewRect(item.boardRect)
            let shown = r.intersection(bounds)
            let area = shown.isNull ? 0 : shown.width * shown.height
            let first = item.holds > 0 || model.selectedID == id
            let wanted = first || (area > 0 && max(r.width, r.height) >= FreezePolicy.smallSide)
            if wanted { item.unwantedSince = nil } else if item.unwantedSince == nil { item.unwantedSince = now }
            // A page that hasn't shown a frame in a few seconds no longer holds a wake slot.
            let waking = item.wakingSince.map { now - $0 < 5 } ?? false
            candidates.append(FreezePolicy.Candidate(id: id, isWeb: item.isWeb, isLive: item.isLive, isWaking: waking, wanted: wanted,
                                                     needsPicture: item.needsPicture, weight: (first ? 1e12 : 0) + area,
                                                     unwantedSince: item.unwantedSince))
        }
        let plan = FreezePolicy.plan(candidates, now: now, webCap: AppSettings.liveWebCanvases())
        for (id, item) in items where item.host != nil { item.setLive(plan.live.contains(id)) }
        guard let due = plan.nextCheck else {
            freezeCheck?.task.cancel()
            freezeCheck = nil
            return
        }
        if let check = freezeCheck, abs(check.due - due) < 0.05 { return }
        freezeCheck?.task.cancel()
        let task = Task { [weak self] in
            try? await Task.sleep(for: .seconds(max(0, due - now) + 0.05))
            guard let self, !Task.isCancelled else { return }
            freezeCheck = nil
            applyFreezePolicy()
        }
        freezeCheck = (task, due)
    }

    // MARK: - BoardViewDelegate

    func boardViewDidChangeViewport(_ board: BoardView) {
        updateCulling()
        layoutOverlay()
        freezeAfterMove?.cancel()
        freezeAfterMove = Task { [weak self] in
            try? await Task.sleep(for: Self.freezeRest)
            guard let self, !Task.isCancelled else { return }
            applyDisplayScale()
            applyFreezePolicy()
        }
        commitViewport?.cancel()
        commitViewport = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            guard let self, !Task.isCancelled else { return }
            let c = boardView.center
            model.setViewport(Viewport(center: [c.x.rounded(), c.y.rounded()], zoom: (Double(boardView.zoom) * 10000).rounded() / 10000))
        }
    }

    func boardView(_ board: BoardView, titleAt point: CGPoint) -> String? {
        for canvas in model.pageCanvases.reversed() {
            guard let caption = items[canvas.id]?.caption, !caption.isHidden else { continue }
            var hit = caption.frame
            hit.size.width = caption.contentWidth
            if hit.contains(point) { return canvas.id }
        }
        return nil
    }

    func boardView(_ board: BoardView, canvasAt boardPoint: CGPoint) -> String? {
        model.pageCanvases.reversed().first { items[$0.id]?.boardRect.contains(boardPoint) ?? false }?.id
    }

    func boardView(_ board: BoardView, select id: String?) {
        if model.selectedID != id { model.selectedID = id }
    }

    func boardView(_ board: BoardView, beginMoving id: String) {
        model.canvas(id)?.beginInteractiveMove()
    }

    func boardView(_ board: BoardView, move id: String, by delta: CGSize) {
        guard let canvas = model.canvas(id) else { return }
        canvas.move(to: [canvas.spec.x + delta.width, canvas.spec.y + delta.height])
    }

    func boardView(_ board: BoardView, endMoving id: String, cancelled: Bool) {
        guard let canvas = model.canvas(id) else { return }
        if !cancelled { canvas.move(to: [canvas.spec.x.rounded(), canvas.spec.y.rounded()]) }
        canvas.endInteractiveMove(cancel: cancelled)
    }

    func boardView(_ board: BoardView, nudgeBy delta: CGSize) {
        guard let canvas = model.selected else { return }
        canvas.move(to: [(canvas.spec.x + delta.width).rounded(), (canvas.spec.y + delta.height).rounded()])
        reveal(canvas.id)
    }

    func boardView(_ board: BoardView, selectNext backwards: Bool) -> Bool {
        guard !model.pageCanvases.isEmpty else { return false }
        selectAdjacent(backwards: backwards)
        return true
    }

    func boardView(_ board: BoardView, toolTipFor id: String) -> String? {
        guard let canvas = model.canvas(id) else { return nil }
        return canvas.spec.url ?? canvas.lookFolder?.path
    }

    /// The canvas's commands, aimed at this board: its own actions here, the Canvas menu's at its window
    /// controller, so a right-click in a window behind still acts on the canvas clicked.
    func boardView(_ board: BoardView, menuFor id: String) -> NSMenu? {
        guard let canvas = model.canvas(id) else { return nil }
        let windowController = view.window?.windowController
        let menu = NSMenu(title: canvas.title)
        func add(_ title: String, _ action: Selector, to target: AnyObject?) -> NSMenuItem {
            let item = menu.addItem(withTitle: title, action: action, keyEquivalent: "")
            item.target = target
            return item
        }
        _ = add("Reload Canvas", #selector(BoardWindowController.reloadCanvas(_:)), to: windowController)
        _ = add("Roll Dials", #selector(BoardWindowController.rollDials(_:)), to: windowController)
        _ = add("Reset Dials", #selector(BoardWindowController.resetDials(_:)), to: windowController)
        menu.addItem(.separator())
        _ = add("Duplicate Canvas", #selector(BoardWindowController.duplicateCanvas(_:)), to: windowController)
        if model.pages.count > 1 {
            let pages = NSMenu(title: "Move to Page")
            for page in model.pages where page.id != canvas.spec.page {
                let item = pages.addItem(withTitle: page.name, action: #selector(BoardWindowController.moveCanvasToPage(_:)), keyEquivalent: "")
                item.representedObject = page.id
                item.target = windowController
            }
            menu.addItem(withTitle: "Move to Page", action: nil, keyEquivalent: "").submenu = pages
        }
        let sizes = NSMenu(title: "Size")
        for preset in SizePreset.all {
            let item = sizes.addItem(withTitle: preset.label, action: #selector(BoardWindowController.resizeCanvas(_:)), keyEquivalent: "")
            item.subtitle = "\(Int(preset.width)) × \(Int(preset.height))"
            item.representedObject = preset.id
            item.target = windowController
        }
        menu.addItem(withTitle: "Size", action: nil, keyEquivalent: "").submenu = sizes
        _ = add("Zoom to Selection", #selector(zoomToSelection(_:)), to: self)
        if canvas.spec.url == nil, canvas.lookFolder != nil {
            _ = add("Show in Finder", #selector(showInFinder(_:)), to: self)
        }
        menu.addItem(.separator())
        _ = add("Close Canvas", #selector(closeCanvas(_:)), to: self)
        return menu
    }

    func boardViewDeleteSelection(_ board: BoardView) {
        delete(nil)
    }

    func boardViewAccessibilityChildren(_ board: BoardView) -> [Any] {
        model.pageCanvases.compactMap { items[$0.id]?.accessibilityElement }
    }

    // MARK: - Actions (responder chain)

    /// Close the selected canvas. Undo brings it back. Edit ▸ Delete and the Delete key are the same act.
    @objc func closeCanvas(_ sender: Any?) {
        if let id = model.selectedID { model.remove(id) }
    }

    @objc func delete(_ sender: Any?) { closeCanvas(sender) }

    /// The selected look canvas's folder, selected in Finder.
    @objc func showInFinder(_ sender: Any?) {
        guard let canvas = model.selected, canvas.spec.url == nil, let folder = canvas.lookFolder else { return }
        NSWorkspace.shared.activateFileViewerSelecting([folder])
    }

    @objc func selectNextCanvas(_ sender: Any?) { selectAdjacent(backwards: false) }
    @objc func selectPreviousCanvas(_ sender: Any?) { selectAdjacent(backwards: true) }

    /// Walk the canvases in board order, wrapping, and show the one selected.
    private func selectAdjacent(backwards: Bool) {
        let ids = model.pageCanvases.map(\.id)
        guard !ids.isEmpty else { return }
        let next: Int
        if let current = model.selectedID.flatMap(ids.firstIndex(of:)) {
            next = (current + (backwards ? -1 : 1) + ids.count) % ids.count
        } else {
            next = backwards ? ids.count - 1 : 0
        }
        model.selectedID = ids[next]
        reveal(ids[next])
    }

    @objc func zoomIn(_ sender: Any?) { zoomIn() }
    @objc func zoomOut(_ sender: Any?) { zoomOut() }
    @objc func zoomToFit(_ sender: Any?) { zoomToFit() }
    @objc func zoomToActualSize(_ sender: Any?) { actualSize() }

    /// Fit the selected canvas, with room for its caption.
    @objc func zoomToSelection(_ sender: Any?) {
        guard let canvas = model.selected else { return }
        boardView.show(canvas.boardRect, captionRoom: Self.captionRoom, maxZoom: BoardView.zoomLimits.upperBound)
    }

    /// One canvas pixel per screen pixel.
    @objc func zoomToActualPixels(_ sender: Any?) {
        zoomKeyboard(to: 1 / (view.window?.backingScaleFactor ?? 2))
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let zoom = boardView.zoom
        switch item.action {
        case #selector(zoomIn(_:))?: return BoardGeometry.zoomStep(from: zoom, up: true) != nil
        case #selector(zoomOut(_:))?: return BoardGeometry.zoomStep(from: zoom, up: false) != nil
        case #selector(zoomToFit(_:))?: return !model.pageCanvases.isEmpty
        case #selector(zoomToSelection(_:))?, #selector(delete(_:))?, #selector(closeCanvas(_:))?: return model.selected != nil
        case #selector(showInFinder(_:))?: return model.selected.map { $0.spec.url == nil && $0.lookFolder != nil } ?? false
        case #selector(selectNextCanvas(_:))?, #selector(selectPreviousCanvas(_:))?: return !model.pageCanvases.isEmpty
        default: return true
        }
    }

    // MARK: - Viewport commands

    /// The next step up the zoom ladder (2% to 800%).
    func zoomIn() {
        if let z = BoardGeometry.zoomStep(from: boardView.zoom, up: true) { zoomKeyboard(to: z) }
    }

    func zoomOut() {
        if let z = BoardGeometry.zoomStep(from: boardView.zoom, up: false) { zoomKeyboard(to: z) }
    }

    func actualSize() { zoomKeyboard(to: 1) }

    /// Zoom from the keyboard or a menu: around the selected canvas when it's on screen, else around the
    /// middle of the view. Pinch and Command-scroll keep zooming around the pointer.
    private func zoomKeyboard(to zoom: CGFloat) {
        var anchor = CGPoint(x: boardView.safeAreaRect.midX, y: boardView.safeAreaRect.midY)
        if let canvas = model.selected {
            let rect = boardView.viewRect(canvas.boardRect)
            if rect.intersects(boardView.bounds) { anchor = CGPoint(x: rect.midX, y: rect.midY) }
        }
        boardView.zoom(to: zoom, around: anchor)
    }

    /// Fit every canvas, with room for the titles.
    func zoomToFit() {
        let rects = model.pageCanvases.map(\.boardRect)
        guard var all = rects.first else { return }
        for r in rects.dropFirst() { all = all.union(r) }
        boardView.show(all, captionRoom: Self.captionRoom)
    }

    /// Bring a canvas into view without changing the zoom: nothing happens while enough of it shows,
    /// otherwise the view pans to centre it. Undo, nudges, Tab and the sidebar all come through here.
    func reveal(_ id: String) {
        guard let canvas = model.canvas(id),
              let center = BoardGeometry.revealCenter(for: canvas.boardRect, visible: boardView.safeBoardRect) else { return }
        boardView.setViewport(center: center, zoom: boardView.zoom)
    }

    /// The canvas's pixels at full size. A sleeping canvas wakes for the shot and sleeps again after; a
    /// frozen one stays live for the shot and freezes again once it has lingered.
    func snapshot(_ id: String) async throws -> CGImage {
        if let canvas = model.canvas(id), !model.isShowing(canvas) {
            let page = canvas.spec.page.flatMap { model.page($0) }?.name ?? "another page"
            throw CommandError("Canvas \(id) is on \(page), which isn't showing, so it isn't drawn. Show it with page.show first.")
        }
        guard let item = item(id) else { throw CommandError("No canvas \(id)") }
        guard let host = item.host else {
            if case .failed(let message) = item.canvas.status { throw CommandError("Canvas \(id) can't show: \(message)") }
            throw CommandError("Canvas \(id) has nothing to show")
        }
        item.hold()
        defer { item.release() }
        let wasAsleep = !item.isActive
        if wasAsleep { item.setActive(true) }
        defer { if wasAsleep { updateCulling() } }
        // States between display ticks (or asleep) are behind the clock; show them as of now.
        item.canvas.refreshRendered()
        return try await host.snapshot()
    }
}

extension CanvasModel {
    var boardRect: CGRect { CGRect(x: spec.x, y: spec.y, width: pixelSize.width, height: pixelSize.height) }
}

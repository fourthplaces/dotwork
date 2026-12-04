import UniformTypeIdentifiers
import AppKit
import SwiftUI
import LayerThingEngine

/// One window per board: the canvas list as the sidebar, the board with its drawer (Graph, Activity, Log)
/// under it, and the dials as the inspector.
///
/// Handles the Canvas menu and the drawer items in the View menu wherever the focus is in the window.
/// The board answers its own actions (zoom, Delete, Select Next Canvas) while it has focus, and the graph
/// answers zoom while it has focus; from anywhere else, such as the sidebar or the dial panel, they reach
/// the board through `supplementalTarget(forAction:sender:)`.
final class BoardWindowController: NSWindowController, NSWindowDelegate, NSMenuItemValidation, NSToolbarItemValidation {
    private(set) var boardViewController: BoardViewController!
    private(set) var drawer: DrawerController!
    /// The middle of the window: the board, or the selected canvas's graph in its place.
    private(set) var boardArea: BoardAreaController!
    private var split: BoardSplitViewController!
    private var toolbarDelegate: BoardToolbar!

    /// Content size of a new window, before it's fitted to the screen.
    static let defaultContentSize = NSSize(width: 1440, height: 900)

    init(document: BoardDocument) {
        let window = BoardWindow(contentRect: NSRect(origin: .zero, size: Self.defaultContentSize),
                                 styleMask: BoardWindow.style, backing: .buffered, defer: false)
        super.init(window: window)
        shouldCascadeWindows = false   // placeWindow does it, from the board in front
        window.delegate = self
        // Boards open as tabs of one window. Window ▸ Move Tab to New Window pulls one out.
        window.tabbingMode = AppSettings.boardsAsTabs() ? .preferred : .disallowed
        window.tabbingIdentifier = "cool.wizard.LayerThing.board"

        let model = document.model
        let board = BoardViewController(model: model)
        let area = BoardAreaController(board: board, model: model)
        let drawer = DrawerController(board: area, model: model)
        let split = BoardSplitViewController()
        // The split view sizes these columns, never their SwiftUI content: with the default sizing options a
        // disclosure or a long line in the dials could widen its column and push the board around.
        let sidebarHost = NSHostingController(rootView: CanvasSidebar(board: model))
        sidebarHost.sizingOptions = []
        let sidebarItem = NSSplitViewItem(sidebarWithViewController: sidebarHost)
        sidebarItem.minimumThickness = 180
        sidebarItem.maximumThickness = 320
        let boardItem = NSSplitViewItem(viewController: drawer)
        boardItem.minimumThickness = 320
        let panelHost = DialsViewController(board: model)
        let panelItem = NSSplitViewItem(inspectorWithViewController: panelHost)
        panelItem.minimumThickness = 280
        panelItem.maximumThickness = 420
        split.addSplitViewItem(sidebarItem)
        split.addSplitViewItem(boardItem)
        split.addSplitViewItem(panelItem)
        // Room for every column at its narrowest, so the window never squeezes one below its minimum.
        let columns = [sidebarItem, boardItem, panelItem].reduce(0) { $0 + $1.minimumThickness }
        window.minSize = NSSize(width: columns + 2 * split.splitView.dividerThickness, height: 480)
        boardViewController = board
        boardArea = area
        self.drawer = drawer
        self.split = split
        let name = Self.autosaveName(for: document.fileURL)
        // Before the split view loads, so it opens as this board's window last had it.
        if let name { split.splitView.autosaveName = name }
        window.contentViewController = split

        toolbarDelegate = BoardToolbar(controller: self)
        // A new identifier since the Graph item joined, so a saved layout from before doesn't hide it.
        let toolbar = NSToolbar(identifier: "BoardToolbar2")
        toolbar.delegate = toolbarDelegate
        toolbar.displayMode = .iconOnly
        toolbar.allowsUserCustomization = true
        // Headless test runs share LayerThing's defaults, so they leave the saved layout alone.
        toolbar.autosavesConfiguration = !AppDelegate.headless
        window.toolbar = toolbar
        window.toolbarStyle = .unified

        placeWindow(autosaveName: name)
        window.makeFirstResponder(board.boardView)

        track({ [weak self] in self.map { $0.model.selectedID ?? "" } }) { [weak self] _ in self?.selectionDidChange() }
        track({ [weak self] in self?.model.problemCount }) { [weak self] count in
            self?.toolbarDelegate.showErrors(count)
        }
        // The world view's bounds change on every pan and zoom step.
        NotificationCenter.default.addObserver(self, selector: #selector(zoomDidChange),
                                               name: NSView.boundsDidChangeNotification, object: board.boardView.world)
        NotificationCenter.default.addObserver(self, selector: #selector(updateSubtitle),
                                               name: AppDelegate.socketStatusDidChange, object: nil)
        updateSubtitle()
        zoomDidChange()
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    private var model: BoardModel { boardViewController.model }

    /// Settings ▸ Open boards in: applies to boards opened from now on, and lets open ones merge or not.
    static func applyTabbingSetting() {
        let mode: NSWindow.TabbingMode = AppSettings.boardsAsTabs() ? .preferred : .disallowed
        for window in NSApp.windows where window.windowController is BoardWindowController && (window.tabbedWindows?.count ?? 1) < 2 {
            window.tabbingMode = mode
        }
    }

    // MARK: - Frames

    /// Each board keeps its own window frame and split layout, by file. Untitled boards and headless test
    /// runs keep none.
    static func autosaveName(for url: URL?) -> String? {
        guard let url, !AppDelegate.headless else { return nil }
        return "Board \(url.standardizedFileURL.path)"
    }

    /// Where this board's window last was; else stepped down from the board in front; else the top left of
    /// the screen. Never centred, so boards opened one after another don't land on top of each other.
    private func placeWindow(autosaveName name: String?) {
        guard let window else { return }
        if let name, window.setFrameUsingName(name) {
            window.setFrameAutosaveName(name)
            return
        }
        let front = NSApp.orderedWindows.first { $0 !== window && $0.isVisible && $0.windowController is BoardWindowController }
        let screen = front?.screen ?? NSScreen.main
        if let visible = screen?.visibleFrame {
            var frame = window.frame
            frame.size.width = min(frame.width, visible.width)
            frame.size.height = min(frame.height, visible.height)
            window.setFrame(frame, display: false)
            if let front {
                let next = NSPoint(x: front.frame.minX + Self.cascadeStep, y: front.frame.maxY - Self.cascadeStep)
                window.cascadeTopLeft(from: next)
            } else {
                window.setFrameTopLeftPoint(NSPoint(x: visible.minX, y: visible.maxY))
            }
        }
        if let name { window.setFrameAutosaveName(name) }
    }

    /// How far each new board window steps down and right from the one in front.
    static let cascadeStep: CGFloat = 28

    /// The board got a file, or its file moved: remember the frame and split layout under the new path.
    func boardFileDidChange(to url: URL?) {
        guard let window, let name = Self.autosaveName(for: url) else { return }
        window.setFrameAutosaveName(name)
        split.splitView.autosaveName = name
    }

    // MARK: - Status

    /// Claude's commands come in over the control socket; say so in the title bar when this LayerThing
    /// isn't listening on it.
    @objc private func updateSubtitle() {
        window?.subtitle = AppDelegate.shared?.socketProblem ?? ""
    }

    @objc private func zoomDidChange() {
        toolbarDelegate.showZoom(boardViewController.boardView.zoom)
    }

    private func selectionDidChange() {
        window?.invalidateRestorableState()
        window?.toolbar?.validateVisibleItems()
    }

    // MARK: - Restoration

    // The window's own place and size come back with it; these add the selected canvas and whether the
    // drawer is open, which belong to the window rather than the board file. The drawer's tab is kept in one
    // place only, by the drawer itself (DrawerState), so it opens on the tab it last showed.
    private enum RestoreKey {
        static let selection = "selectedCanvas"
        static let drawerShown = "drawerShown"
    }

    func window(_ window: NSWindow, willEncodeRestorableState state: NSCoder) {
        state.encode(model.selectedID as NSString?, forKey: RestoreKey.selection)
        state.encode(drawer.isDrawerShown, forKey: RestoreKey.drawerShown)
    }

    func window(_ window: NSWindow, didDecodeRestorableState state: NSCoder) {
        if let id = state.decodeObject(of: NSString.self, forKey: RestoreKey.selection) as String?, model.canvas(id).map(model.isShowing) == true {
            model.selectedID = id
        }
        if state.decodeBool(forKey: RestoreKey.drawerShown) { drawer.isDrawerShown = true }
    }

    // MARK: - View menu: the drawer

    /// Show or hide the drawer under the board. It opens on the tab it last showed.
    @objc func toggleDrawer(_ sender: Any?) {
        drawer.isDrawerShown.toggle()
        window?.invalidateRestorableState()
    }

    /// The drawer's tabs, for the View menu (⌥⌘ and the key). A menu item's tag is its place here.
    static let drawerTabs: [(tab: DrawerTab, title: String, key: String)] = [(.activity, "Activity", "a"), (.log, "Log", "l")]

    /// Open the drawer on the tab the sender's tag names.
    @objc func showDrawerTab(_ sender: Any?) {
        guard let tag = (sender as? NSMenuItem)?.tag, Self.drawerTabs.indices.contains(tag) else { return }
        drawer.showTab(Self.drawerTabs[tag].tab)
        window?.invalidateRestorableState()
    }

    /// The toolbar's Dials toggle: show or hide the dials, as View ▸ Show Dials does.
    @objc func toggleDials(_ sender: Any?) {
        split.toggleInspector(sender)
        window?.toolbar?.validateVisibleItems()
    }

    private var dialsShown: Bool { !(split.splitViewItems.first { $0.behavior == .inspector }?.isCollapsed ?? true) }

    /// View ▸ Show Graph (⌥⌘G): the selected canvas's graph takes the board's place; again brings the board back.
    @objc func toggleGraph(_ sender: Any?) {
        boardArea.setShowsGraph(!boardArea.showsGraph)
        let image = BoardToolbar.graphSymbol(showingGraph: boardArea.showsGraph)
        for item in window?.toolbar?.items ?? [] where item.itemIdentifier == BoardToolbar.graph { item.image = image }
        window?.toolbar?.validateVisibleItems()
    }

    /// The toolbar's error count: open the drawer on Log.
    @objc func showLog(_ sender: Any?) {
        drawer.openTab(.log)
        window?.invalidateRestorableState()
    }

    // MARK: - The board's own actions, from outside the board

    /// Zoom, Delete and Select Next/Previous Canvas from the sidebar, the dial panel or anywhere else off the
    /// board reach the board's view controller, which validates them too. Zoom with the focus in the drawer
    /// stays the drawer's: the graph answers it, and the board doesn't.
    override func supplementalTarget(forAction action: Selector, sender: Any?) -> Any? {
        if Self.boardActions.contains(action), boardViewController.responds(to: action),
           !(Self.zoomActions.contains(action) && focusIsInDrawer) {
            return boardViewController
        }
        return super.supplementalTarget(forAction: action, sender: sender)
    }

    private static let zoomActions: Set<Selector> = [
        #selector(SharedActions.zoomIn(_:)), #selector(SharedActions.zoomOut(_:)), #selector(SharedActions.zoomToFit(_:)),
        #selector(SharedActions.zoomToSelection(_:)), #selector(SharedActions.zoomToActualSize(_:)),
        #selector(SharedActions.zoomToActualPixels(_:)),
    ]
    private static let boardActions: Set<Selector> = zoomActions.union([
        #selector(SharedActions.selectNextCanvas(_:)), #selector(SharedActions.selectPreviousCanvas(_:)), #selector(NSText.delete(_:)),
    ])

    /// The focus is in the drawer's tabs (the graph, say), not on the board.
    private var focusIsInDrawer: Bool {
        guard let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: drawer.view) && !view.isDescendant(of: boardViewController.view)
    }

    // MARK: - Toolbar zoom

    /// A percentage from the toolbar's zoom menu, in the item's tag. Zooms around the middle of the view.
    @objc func zoomBoardTo(_ sender: NSMenuItem) {
        guard sender.tag > 0 else { return }
        let board = boardViewController.boardView
        board.setViewport(center: board.center, zoom: CGFloat(sender.tag) / 100)
    }

    // MARK: - Pages

    /// File ▸ New Page: add a page after the others and show it.
    @objc func newPage(_ sender: Any?) {
        model.addPage()
    }

    /// A page from a canvas menu's Move to Page: the selected canvas goes there.
    @objc func moveCanvasToPage(_ sender: NSMenuItem) {
        guard let page = sender.representedObject as? String, let id = model.selectedID else { return }
        model.move(id, toPage: page)
    }

    @objc func showNextPage(_ sender: Any?) { stepPage(by: 1) }
    @objc func showPreviousPage(_ sender: Any?) { stepPage(by: -1) }

    /// The page after or before the showing one in the sidebar's order. Stops at the ends.
    private func stepPage(by step: Int) {
        guard let index = model.pages.firstIndex(where: { $0.id == model.pageID }),
              model.pages.indices.contains(index + step) else { return }
        model.showPage(model.pages[index + step].id)
    }

    // MARK: - Canvas menu

    @objc func addLook(_ sender: Any?) {
        guard let window, let document = document as? BoardDocument else { return }
        AddLookPanel.run(for: document, in: window)
    }

    @objc func addWebPage(_ sender: Any?) {
        guard let window, let document = document as? BoardDocument else { return }
        AddWebPageSheet.run(for: document, in: window)
    }

    /// Canvas ▸ Close Canvas: close the selected canvas. Undo brings it back.
    @objc func closeCanvas(_ sender: Any?) {
        if let id = model.selectedID { model.remove(id) }
    }

    /// The dials Lock All covers: the ones the panel shows.
    private static func lockable(_ canvas: CanvasModel) -> [String] {
        canvas.dialSpecs.filter { $0.hidden != true }.map(\.id)
    }

    /// Canvas ▸ Lock All Dials: lock every dial the panel shows, or unlock them all when all are locked.
    @objc func lockAllDials(_ sender: Any?) {
        guard let canvas = model.selected else { return }
        let ids = Self.lockable(canvas)
        let lock = !ids.allSatisfy(canvas.locked.contains)
        for id in ids where canvas.locked.contains(id) != lock { canvas.setLock(id, lock) }
    }

    /// File ▸ Save Canvas as PNG…: the selected canvas's own pixels, lossless, where the designer picks.
    @objc func saveCanvasPNG(_ sender: Any?) {
        guard let canvas = model.selected, let window else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.png]
        panel.nameFieldStringValue = Self.pngName(title: canvas.title, width: canvas.spec.width, height: canvas.spec.height)
        panel.beginSheetModal(for: window) { [weak self] response in
            guard response == .OK, let url = panel.url, let self else { return }
            Task {
                do {
                    try CanvasImage.writePNG(try await self.boardViewController.snapshot(canvas.id), to: url)
                } catch {
                    let alert = NSAlert()
                    alert.messageText = "Can't save \(canvas.title)"
                    alert.informativeText = (error as? CommandError)?.message ?? error.localizedDescription
                    _ = await alert.beginSheetModal(for: window)
                }
            }
        }
    }

    /// "Flux-1080x1350.png": the canvas's title with anything a file name can't hold taken out.
    static func pngName(title: String, width: Double, height: Double) -> String {
        let safe = title.components(separatedBy: CharacterSet(charactersIn: "/:\\")).joined(separator: " ")
            .trimmingCharacters(in: .whitespaces)
        return "\(safe.isEmpty ? "Canvas" : safe)-\(Int(width))x\(Int(height)).png"
    }

    /// File ▸ Print…: the selected canvas's own pixels, fitted to the sheet.
    @objc func printCanvas(_ sender: Any?) {
        guard let canvas = model.selected, let window else { return }
        let title = canvas.title
        Task { [weak self] in
            guard let self else { return }
            do {
                CanvasPrinter.run(try await boardViewController.snapshot(canvas.id), title: title, in: window)
            } catch {
                let alert = NSAlert()
                alert.messageText = "Can't print \(title)"
                alert.informativeText = (error as? CommandError)?.message ?? error.localizedDescription
                _ = await alert.beginSheetModal(for: window)
            }
        }
    }

    /// Canvas ▸ Duplicate Canvas: a copy beside the selected canvas, selected.
    @objc func duplicateCanvas(_ sender: Any?) {
        if let id = model.selectedID { model.duplicate(id) }
    }

    @objc func reloadCanvas(_ sender: Any?) {
        model.selected?.requestReload()
    }

    /// Roll the dials the panel's Roll button covers: visible, live, not driven by a state. Locked dials stay.
    @objc func rollDials(_ sender: Any?) {
        guard let canvas = model.selected else { return }
        canvas.roll(canvas.rollableDialIDs)
    }

    /// Reset the dials the panel's Reset button covers: visible and unlocked.
    @objc func resetDials(_ sender: Any?) {
        guard let canvas = model.selected else { return }
        canvas.reset(canvas.resettableDialIDs)
    }

    @objc func resizeCanvas(_ sender: NSMenuItem) {
        guard let id = sender.representedObject as? String, let preset = SizePreset.named(id) else { return }
        model.selected?.resize(to: [preset.width, preset.height])
    }

    // MARK: - Validation

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        validate(item.action, menuItem: item)
    }

    func validateToolbarItem(_ item: NSToolbarItem) -> Bool {
        switch item.action {
        case #selector(toggleDrawer(_:)):
            item.toolTip = drawer.isDrawerShown ? "Hide the drawer" : "Show the drawer"
            return true
        case #selector(toggleGraph(_:)):
            item.toolTip = boardArea.showsGraph ? "Show the board" : "Show the selected canvas’s graph"
            return true
        case #selector(toggleDials(_:)):
            item.toolTip = dialsShown ? "Hide the dials" : "Show the dials"
            return true
        default:
            return validate(item.action, menuItem: nil)
        }
    }

    private func validate(_ action: Selector?, menuItem item: NSMenuItem?) -> Bool {
        guard let action else { return false }
        switch action {
        case #selector(reloadCanvas(_:)), #selector(closeCanvas(_:)), #selector(printCanvas(_:)), #selector(duplicateCanvas(_:)), #selector(saveCanvasPNG(_:)):
            return model.selected != nil
        case #selector(showNextPage(_:)):
            return model.pages.last?.id != model.pageID
        case #selector(showPreviousPage(_:)):
            return model.pages.first?.id != model.pageID
        case #selector(lockAllDials(_:)):
            let ids = model.selected.map(Self.lockable) ?? []
            let allLocked = !ids.isEmpty && ids.allSatisfy(model.selected!.locked.contains)
            item?.title = allLocked ? "Unlock All Dials" : "Lock All Dials"
            return !ids.isEmpty
        case #selector(rollDials(_:)):
            return model.selected?.canRoll ?? false
        case #selector(resetDials(_:)):
            return model.selected?.canReset ?? false
        case #selector(resizeCanvas(_:)):
            guard let canvas = model.selected, let id = item?.representedObject as? String, let preset = SizePreset.named(id) else {
                item?.state = .off
                return false
            }
            item?.state = canvas.spec.size == [preset.width, preset.height] ? .on : .off
            return true
        case #selector(zoomBoardTo(_:)):
            // Checked when the toolbar's title shows this size.
            if let item {
                let shown = BoardToolbar.percent(boardViewController.boardView.zoom)
                item.state = BoardToolbar.percent(CGFloat(item.tag) / 100) == shown ? .on : .off
            }
            return true
        case #selector(toggleDrawer(_:)):
            item?.title = drawer.isDrawerShown ? "Hide Drawer" : "Show Drawer"
            return true
        case #selector(toggleGraph(_:)):
            item?.title = boardArea.showsGraph ? "Show Board" : "Show Graph"
            return true
        case #selector(showDrawerTab(_:)):
            if let item, Self.drawerTabs.indices.contains(item.tag) {
                item.state = drawer.isDrawerShown && drawer.selectedTab == Self.drawerTabs[item.tag].tab ? .on : .off
            }
            return true
        default:
            return responds(to: action)
        }
    }
}

/// Board windows. Headless test runs park them off every screen, so there AppKit mustn't pull them back on.
final class BoardWindow: NSWindow {
    /// Full-size content view, so the sidebar and dials run under the toolbar and its sidebar and inspector
    /// tracking line up. Web canvases set their obscured insets to zero (WebCanvasHost.keepWholePage), or
    /// WebKit shrinks a page sitting under the toolbar.
    static let style: NSWindow.StyleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]

    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        AppDelegate.headless ? frameRect : super.constrainFrameRect(frameRect, to: screen)
    }
}

/// The window's columns: the canvas list, the board with its drawer, and the dials as the inspector.
final class BoardSplitViewController: NSSplitViewController {
    /// View ▸ Show Dials and the toolbar's toggle: the inspector is the dial panel, so they name it that.
    override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        let valid = super.validateUserInterfaceItem(item)
        if item.action == #selector(toggleInspector(_:)) {
            let shown = !(splitViewItems.first { $0.behavior == .inspector }?.isCollapsed ?? true)
            (item as? NSMenuItem)?.title = shown ? "Hide Dials" : "Show Dials"
            (item as? NSToolbarItem)?.toolTip = shown ? "Hide the dials" : "Show the dials"
        }
        return valid
    }
}


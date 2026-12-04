import AppKit

/// The board window's toolbar: the sidebar toggle over the canvas list; Add and Roll, the board's zoom and a
/// count of the board's problems over the board; the drawer and dials toggles over the dials. Every item is also a
/// menu command, so hiding or customizing the toolbar loses nothing.
///
/// Each call for an item makes a fresh one, since Customize Toolbar… asks for copies to show in its palette.
/// Updates go to the items in the toolbar, found by identifier.
final class BoardToolbar: NSObject, NSToolbarDelegate {
    static let add = NSToolbarItem.Identifier("add")
    static let roll = NSToolbarItem.Identifier("roll")
    static let zoom = NSToolbarItem.Identifier("zoom")
    static let errors = NSToolbarItem.Identifier("errors")
    static let drawer = NSToolbarItem.Identifier("drawer")
    static let graph = NSToolbarItem.Identifier("graph")
    /// Our own toggle for the dials. AppKit keeps renaming the system's inspector toggle "Inspector".
    static let dials = NSToolbarItem.Identifier("dials")

    static func graphSymbol(showingGraph: Bool) -> NSImage? {
        NSImage(systemSymbolName: showingGraph ? "rectangle.on.rectangle" : "point.3.connected.trianglepath.dotted",
                accessibilityDescription: showingGraph ? "Board" : "Graph")
    }

    /// The board's zoom levels in the zoom menu, in percent.
    static let zoomPresets = [25, 50, 100, 200]

    private weak var controller: BoardWindowController?
    private var zoomTitle = "100%"
    private var errorCount = 0

    init(controller: BoardWindowController) {
        self.controller = controller
        super.init()
    }

    // MARK: - Items

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.toggleSidebar, .sidebarTrackingSeparator, .flexibleSpace, Self.errors, Self.add, Self.roll, Self.zoom, Self.graph, Self.drawer,
         .inspectorTrackingSeparator, .flexibleSpace, Self.dials]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.toggleSidebar, .sidebarTrackingSeparator, Self.add, Self.roll, Self.zoom, Self.errors, Self.graph, Self.drawer,
         Self.dials, .inspectorTrackingSeparator, .space, .flexibleSpace]
    }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
                 willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        switch id {
        case Self.add:
            let item = NSMenuToolbarItem(itemIdentifier: id)
            item.image = symbol("plus", "Add")
            item.label = "Add"
            item.toolTip = "Add a look or a web page"
            let menu = NSMenu()
            menu.addItem(withTitle: "Add Look…", action: #selector(BoardWindowController.addLook(_:)), keyEquivalent: "")
            menu.addItem(withTitle: "Add Web Page…", action: #selector(BoardWindowController.addWebPage(_:)), keyEquivalent: "")
            item.menu = menu
            return item
        case Self.roll:
            let item = NSToolbarItem(itemIdentifier: id)
            item.image = symbol("dice", "Roll")
            item.label = "Roll"
            item.paletteLabel = "Roll Dials"
            item.toolTip = "Roll the selected canvas’s dials"
            item.action = #selector(BoardWindowController.rollDials(_:))
            return item
        case Self.zoom:
            return zoomItem(id)
        case Self.errors:
            let item = NSToolbarItem(itemIdentifier: id)
            item.view = errorButton()
            item.label = "Errors"
            item.paletteLabel = "Errors"
            let menuForm = NSMenuItem(title: "Show Log", action: #selector(BoardWindowController.showLog(_:)), keyEquivalent: "")
            menuForm.target = controller
            item.menuFormRepresentation = menuForm
            // The palette's copy stays visible, so it can be dragged in while nothing has failed.
            update(errors: item, live: flag)
            return item
        case Self.graph:
            let item = NSToolbarItem(itemIdentifier: id)
            item.image = Self.graphSymbol(showingGraph: controller?.boardArea?.showsGraph ?? false)
            item.label = "Graph"
            item.paletteLabel = "Graph"
            item.toolTip = "Show the selected canvas’s graph"
            item.action = #selector(BoardWindowController.toggleGraph(_:))
            return item
        case Self.dials:
            let item = NSToolbarItem(itemIdentifier: id)
            item.image = symbol("sidebar.trailing", "Dials")
            item.label = "Dials"
            item.paletteLabel = "Dials"
            item.toolTip = "Show or hide the dials"
            // Its own action: AppKit retitles any toolbar item whose action is toggleInspector:.
            item.action = #selector(BoardWindowController.toggleDials(_:))
            return item
        case Self.drawer:
            let item = NSToolbarItem(itemIdentifier: id)
            item.image = symbol("rectangle.bottomthird.inset.filled", "Drawer")
            item.label = "Drawer"
            item.paletteLabel = "Drawer"
            item.action = #selector(BoardWindowController.toggleDrawer(_:))
            return item
        default:
            return nil
        }
    }

    // MARK: - Zoom

    /// The zoom as a percentage that opens a menu, as Apple's document apps show it: the View menu's zoom
    /// commands, then set sizes. The board enables its own items; the window controller checks the size
    /// the board is at.
    private func zoomItem(_ id: NSToolbarItem.Identifier) -> NSToolbarItem {
        let item = NSMenuToolbarItem(itemIdentifier: id)
        item.title = zoomTitle
        item.label = "Zoom"
        item.paletteLabel = "Zoom"
        item.menu = zoomMenu()
        return item
    }

    private func zoomMenu() -> NSMenu {
        let menu = NSMenu()
        let board = controller?.boardViewController
        func add(_ title: String, _ action: Selector) {
            menu.addItem(withTitle: title, action: action, keyEquivalent: "").target = board
        }
        add("Zoom In", #selector(SharedActions.zoomIn(_:)))
        add("Zoom Out", #selector(SharedActions.zoomOut(_:)))
        add("Zoom to Fit", #selector(SharedActions.zoomToFit(_:)))
        add("Zoom to Selection", #selector(SharedActions.zoomToSelection(_:)))
        add("Actual Size", #selector(SharedActions.zoomToActualSize(_:)))
        add("Actual Pixels", #selector(SharedActions.zoomToActualPixels(_:)))
        menu.addItem(.separator())
        for percent in Self.zoomPresets {
            let item = menu.addItem(withTitle: "\(percent)%", action: #selector(BoardWindowController.zoomBoardTo(_:)), keyEquivalent: "")
            item.target = controller
            item.tag = percent
        }
        return menu
    }

    func showZoom(_ zoom: CGFloat) {
        let text = Self.percent(zoom)
        guard text != zoomTitle else { return }
        zoomTitle = text
        for case let item as NSMenuToolbarItem in liveItems(Self.zoom) { item.title = text }
    }

    /// A zoom as the toolbar shows it: "67%".
    static func percent(_ zoom: CGFloat) -> String {
        Double(zoom).formatted(.percent.precision(.fractionLength(0)))
    }

    // MARK: - Errors

    /// "2 Errors", shown only while the board has problems (`BoardModel.problemCount`: failed canvases and
    /// page errors since each last loaded). Clicking it opens the drawer on Log.
    func showErrors(_ count: Int) {
        errorCount = count
        for item in liveItems(Self.errors) { update(errors: item, live: true) }
    }

    private func update(errors item: NSToolbarItem, live: Bool) {
        (item.view as? NSButton)?.title = errorCount == 1 ? "1 Error" : "\(errorCount) Errors"
        if live { item.isHidden = errorCount == 0 }
    }

    /// Borderless, like the symbol buttons beside it, which the toolbar draws on its own glass.
    private func errorButton() -> NSButton {
        let button = NSButton()
        button.isBordered = false
        button.image = NSImage(systemSymbolName: "xmark.octagon.fill", accessibilityDescription: nil)
        button.imagePosition = .imageLeading
        button.contentTintColor = .systemRed
        button.target = controller
        button.action = #selector(BoardWindowController.showLog(_:))
        button.toolTip = "Show the log"
        return button
    }

    /// The items with this identifier in the window's toolbar, never the palette's copies.
    private func liveItems(_ id: NSToolbarItem.Identifier) -> [NSToolbarItem] {
        controller?.window?.toolbar?.items.filter { $0.itemIdentifier == id } ?? []
    }

    private func symbol(_ name: String, _ description: String) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: description)
    }
}

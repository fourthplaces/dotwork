import AppKit
import LayerThingEngine
import Testing

/// The menu bar and the window controller's menu commands, in a window that is never shown.
@MainActor
struct ShellMenuTests {
    private func menu(_ title: String) throws -> NSMenu {
        _ = NSApplication.shared
        return try #require(MainMenu.make().items.compactMap(\.submenu).first { $0.title == title })
    }

    private func item(_ menu: NSMenu, _ title: String) throws -> NSMenuItem {
        try #require(menu.items.first { $0.title == title })
    }

    @Test func closeCanvasHasItsOwnActionAndReloadNamesItsObject() throws {
        let canvas = try menu("Canvas")
        #expect(try item(canvas, "Close Canvas").action == #selector(BoardWindowController.closeCanvas(_:)))
        #expect(try item(canvas, "Reload Canvas").action == #selector(BoardWindowController.reloadCanvas(_:)))
    }

    @Test func drawerKeysFollowTheSharedDecision() throws {
        let view = try menu("View")
        let drawer = try item(view, "Show Drawer")
        #expect(drawer.keyEquivalent == "Y" && drawer.keyEquivalentModifierMask == .command)
        // The graph isn't a drawer tab: its key swaps it with the board.
        let graph = try item(view, "Show Graph")
        #expect(graph.action == #selector(BoardWindowController.toggleGraph(_:)))
        for (title, key) in [("Show Graph", "g"), ("Activity", "a"), ("Log", "l")] {
            let tab = try item(view, title)
            #expect(tab.keyEquivalent == key && tab.keyEquivalentModifierMask == [.command, .option])
        }
    }

    @Test func theGraphTakesTheBoardsPlaceAndGivesItBack() throws {
        _ = NSApplication.shared
        let controller = BoardWindowController(document: BoardDocument())
        let area = try #require(controller.boardArea)
        #expect(!area.showsGraph && !controller.boardViewController.view.isHidden)
        controller.toggleGraph(nil)
        #expect(area.showsGraph && controller.boardViewController.view.isHidden)
        let item = NSMenuItem(title: "Show Graph", action: #selector(BoardWindowController.toggleGraph(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(item) && item.title == "Show Board")
        controller.toggleGraph(nil)
        #expect(!area.showsGraph && !controller.boardViewController.view.isHidden)
    }

    @Test func closeCanvasClosesTheSelectionAndOnlyWithOne() throws {
        _ = NSApplication.shared
        let document = BoardDocument()
        let controller = BoardWindowController(document: document)
        #expect(controller.window?.tabbingMode == .preferred)
        let board = document.model
        let canvas = board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [100, 100], position: [0, 0]))
        let close = NSMenuItem(title: "Close Canvas", action: #selector(BoardWindowController.closeCanvas(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(close) == false)
        board.selectedID = canvas.id
        #expect(controller.validateMenuItem(close))
        controller.closeCanvas(close)
        #expect(board.canvases.isEmpty)
    }

    @Test func theWindowIsNeverNarrowerThanItsColumns() throws {
        _ = NSApplication.shared
        let controller = BoardWindowController(document: BoardDocument())
        let window = try #require(controller.window)
        let split = try #require(window.contentViewController as? NSSplitViewController)
        let columns = split.splitViewItems.reduce(0) { $0 + $1.minimumThickness }
        #expect(window.minSize.width >= columns)
    }

    /// ⌃⌘S and ⌃⌘I with the board focused: the drawer's own split view controller sits between the board and
    /// the window's, and has no sidebar or inspector. It must not answer them, or they'd be disabled there.
    @Test(arguments: [#selector(NSSplitViewController.toggleSidebar(_:)), #selector(NSSplitViewController.toggleInspector(_:))])
    func sidebarAndDialsTogglesWorkWithTheBoardFocused(action: Selector) throws {
        _ = NSApplication.shared
        let controller = BoardWindowController(document: BoardDocument())
        let window = try #require(controller.window)
        #expect(window.firstResponder === controller.boardViewController.boardView)
        var responder = window.firstResponder
        while let current = responder, !current.responds(to: action) { responder = current.nextResponder }
        let target = try #require(responder)
        #expect(!(target is DrawerController))
        let item = NSMenuItem(title: "", action: action, keyEquivalent: "")
        #expect((target as? NSUserInterfaceValidations)?.validateUserInterfaceItem(item) == true)
    }
}

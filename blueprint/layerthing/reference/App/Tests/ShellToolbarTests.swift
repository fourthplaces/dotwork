import AppKit
import LayerThingEngine
import Testing

/// The board window's toolbar, built in a window that is never shown.
@MainActor
struct ShellToolbarTests {
    private func makeWindow() -> (BoardWindowController, NSToolbar, BoardToolbar) {
        _ = NSApplication.shared
        let controller = BoardWindowController(document: BoardDocument())
        let toolbar = controller.window!.toolbar!
        return (controller, toolbar, toolbar.delegate as! BoardToolbar)
    }

    private func live(_ toolbar: NSToolbar, _ id: NSToolbarItem.Identifier) -> NSToolbarItem? {
        toolbar.items.first { $0.itemIdentifier == id }
    }

    @Test func paletteCopiesLeaveTheLiveZoomAndErrorItemsWorking() throws {
        let (_, toolbar, delegate) = makeWindow()
        let zoom = try #require(live(toolbar, BoardToolbar.zoom) as? NSMenuToolbarItem)
        let errors = try #require(live(toolbar, BoardToolbar.errors))
        // What Customize Toolbar… does to fill its palette.
        let paletteZoom = try #require(delegate.toolbar(toolbar, itemForItemIdentifier: BoardToolbar.zoom, willBeInsertedIntoToolbar: false) as? NSMenuToolbarItem)
        let paletteErrors = try #require(delegate.toolbar(toolbar, itemForItemIdentifier: BoardToolbar.errors, willBeInsertedIntoToolbar: false))
        #expect(paletteErrors.view !== errors.view)

        delegate.showZoom(2)
        delegate.showErrors(2)
        #expect(zoom.title == BoardToolbar.percent(2))
        #expect((errors.view as? NSButton)?.title == "2 Errors")
        #expect(errors.isHidden == false)
        #expect(paletteZoom.title != zoom.title)

        delegate.showErrors(0)
        #expect(errors.isHidden)
        #expect(paletteErrors.isHidden == false)
    }

    @Test func theZoomMenuMatchesTheViewMenuAndChecksTheShownSize() throws {
        let (controller, toolbar, _) = makeWindow()
        let zoom = try #require(live(toolbar, BoardToolbar.zoom) as? NSMenuToolbarItem)
        let titles = zoom.menu.items.filter { !$0.isSeparatorItem }.map(\.title)
        #expect(titles == ["Zoom In", "Zoom Out", "Zoom to Fit", "Zoom to Selection", "Actual Size", "Actual Pixels",
                           "25%", "50%", "100%", "200%"])

        controller.boardViewController.boardView.setViewport(center: .zero, zoom: 0.5)
        let presets = zoom.menu.items.filter { $0.action == #selector(BoardWindowController.zoomBoardTo(_:)) }
        for item in presets { _ = controller.validateMenuItem(item) }
        #expect(presets.filter { $0.state == .on }.map(\.tag) == [50])
    }
}

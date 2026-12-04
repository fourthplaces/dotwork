import AppKit
import LayerThingEngine
import SwiftUI
import Testing

/// The drawer's split view: tab keys open and close it, its height is the designer's alone to set, and the tab
/// picker's segments keep their widths. Everything is laid out in memory; no window is shown.
@MainActor
struct DrawerControllerTests {
    private func drawer() -> (DrawerController, UserDefaults) {
        let defaults = UserDefaults(suiteName: "DrawerControllerTests-\(UUID().uuidString)")!
        let board = NSViewController()
        board.view = NSView(frame: NSRect(x: 0, y: 0, width: 1000, height: 800))
        let drawer = DrawerController(board: board, model: BoardModel(board: Board(), fileURL: nil), defaults: defaults)
        drawer.view.frame = NSRect(x: 0, y: 0, width: 1000, height: 800)
        drawer.view.layoutSubtreeIfNeeded()
        return (drawer, defaults)
    }

    @Test func aHeightSavedUnderTheOldKeyMovesToTheNewOne() {
        let defaults = UserDefaults(suiteName: "DrawerControllerTests-\(UUID().uuidString)")!
        defaults.set(260.0, forKey: DrawerController.oldHeightKey)
        DrawerController.moveOldHeight(in: defaults)
        #expect(defaults.double(forKey: DrawerController.heightKey) == 260)
        #expect(defaults.object(forKey: DrawerController.oldHeightKey) == nil)
        // A newer height wins over an old one left behind.
        defaults.set(300.0, forKey: DrawerController.oldHeightKey)
        DrawerController.moveOldHeight(in: defaults)
        #expect(defaults.double(forKey: DrawerController.heightKey) == 260)
        #expect(defaults.object(forKey: DrawerController.oldHeightKey) == nil)
    }

    @Test func aTabKeyOpensItsTabAndClosesTheDrawerWhenThatTabShows() {
        let (drawer, _) = drawer()
        #expect(!drawer.isDrawerShown)
        drawer.showTab(.activity)
        #expect(drawer.isDrawerShown && drawer.selectedTab == .activity)
        drawer.showTab(.log)
        #expect(drawer.isDrawerShown && drawer.selectedTab == .log)
        drawer.showTab(.log)
        #expect(!drawer.isDrawerShown)
        #expect(drawer.selectedTab == .log)
    }

    @Test func showLogNeverClosesTheDrawer() {
        let (drawer, _) = drawer()
        drawer.openTab(.log)
        drawer.openTab(.log)
        #expect(drawer.isDrawerShown && drawer.selectedTab == .log)
    }

    @Test func theDrawerOpensAtTheStoredHeightAndOpeningDoesNotStoreOne() {
        let (drawer, defaults) = drawer()
        defaults.set(260.0, forKey: DrawerController.heightKey)
        drawer.openTab(.activity)
        drawer.view.layoutSubtreeIfNeeded()
        let height = drawer.splitViewItems[1].viewController.view.frame.height
        #expect(abs(height - 260) < 1)
        drawer.isDrawerShown = false
        drawer.isDrawerShown = true
        #expect(defaults.double(forKey: DrawerController.heightKey) == 260)
    }

    @Test func aWindowResizeDoesNotStoreTheHeight() {
        let (drawer, defaults) = drawer()
        drawer.openTab(.activity)
        #expect(defaults.object(forKey: DrawerController.heightKey) == nil, "stored by opening")
        drawer.view.layoutSubtreeIfNeeded()
        #expect(defaults.object(forKey: DrawerController.heightKey) == nil, "stored by the layout after opening")
        drawer.view.setFrameSize(NSSize(width: 1000, height: 420))
        drawer.view.layoutSubtreeIfNeeded()
        #expect(defaults.object(forKey: DrawerController.heightKey) == nil)
    }

    @Test func onlyADividerDragCountsAsTheDesignersHeight() {
        let moved = Notification(name: NSSplitView.didResizeSubviewsNotification, object: nil, userInfo: ["NSSplitViewDividerIndex": 0])
        let resize = Notification(name: NSSplitView.didResizeSubviewsNotification, object: nil, userInfo: nil)
        #expect(DrawerController.isDividerDrag(moved, during: .leftMouseDragged))
        #expect(!DrawerController.isDividerDrag(moved, during: nil))
        #expect(!DrawerController.isDividerDrag(moved, during: .keyDown))
        #expect(!DrawerController.isDividerDrag(resize, during: .leftMouseDragged))
    }

    @Test func theOpeningHeightLeavesTheBoardRoom() {
        #expect(DrawerController.openingHeight(stored: 320, room: 900, minimum: 140) == 320)
        #expect(DrawerController.openingHeight(stored: 800, room: 900, minimum: 140) == 900 - DrawerController.boardMinimum)
        #expect(DrawerController.openingHeight(stored: 50, room: 900, minimum: 140) == 140)
    }

    /// The slide open relies on this: a collapsed pane opens to the size its view was given.
    @Test func aCollapsedDrawerOpensToTheSizeItsViewWasGiven() {
        let (drawer, _) = drawer()
        let item = drawer.splitViewItems[1]
        item.viewController.view.setFrameSize(NSSize(width: 1000, height: 333))
        item.isCollapsed = false
        drawer.view.layoutSubtreeIfNeeded()
        #expect(abs(item.viewController.view.frame.height - 333) < 1)
    }

    /// The count on Log must not change the segments' widths.
    @Test func theLogCountDoesNotWidenItsSegment() throws {
        let board = BoardModel(board: Board(), fileURL: nil)
        let canvas = board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [1080, 1080], position: [0, 0]))
        let state = DrawerState()
        state.tab = .activity
        let host = NSHostingView(rootView: DrawerPane(board: board, state: state))
        // An offscreen window, never ordered front, so AppKit builds the real controls.
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 900, height: 300), styleMask: [.borderless], backing: .buffered, defer: true)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        let control = try #require(Self.segments(in: host).first)
        let before = (0..<control.segmentCount).map { control.width(forSegment: $0) }
        let frameBefore = control.frame.width

        canvas.log(level: "error", text: "broken")
        for _ in 0..<12 { canvas.log(level: "error", text: "broken again") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        host.layoutSubtreeIfNeeded()
        let after = try #require(Self.segments(in: host).first)
        #expect(after.label(forSegment: 1)?.contains("13") == true)
        // A set width, shared equally: the segments can't change size.
        #expect(after.frame.width == frameBefore)
        #expect(after.segmentDistribution == .fillEqually)
        _ = before
        window.contentView = nil
    }

    private static func segments(in view: NSView) -> [NSSegmentedControl] {
        (view as? NSSegmentedControl).map { [$0] } ?? view.subviews.flatMap(segments)
    }
}

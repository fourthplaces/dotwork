import AppKit
import LayerThingEngine
import Testing

/// The Dials pane's AppKit views, laid out in a window that is never shown.
@MainActor
struct DialsPaneTests {
    private func pane(_ board: BoardModel, width: CGFloat = 300, height: CGFloat = 900) -> (DialsViewController, NSWindow) {
        _ = NSApplication.shared
        let controller = DialsViewController(board: board)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: width, height: height), styleMask: [.borderless], backing: .buffered, defer: true)
        window.contentViewController = controller
        window.setContentSize(NSSize(width: width, height: height))
        controller.view.layoutSubtreeIfNeeded()
        return (controller, window)
    }

    private func all<T: NSView>(_ type: T.Type, in view: NSView) -> [T] {
        (view as? T).map { [$0] } ?? view.subviews.flatMap { all(type, in: $0) }
    }

    /// Rows hear about a change on the next turn of the main actor.
    private func settle(_ view: NSView) async throws {
        try await Task.sleep(for: .milliseconds(60))
        view.layoutSubtreeIfNeeded()
    }

    private func texts(in view: NSView) -> [String] {
        all(NSTextField.self, in: view).map(\.stringValue)
    }

    @Test func thereIsOneRowForEachVisibleDial() throws {
        let board = DialPanelSample.board()
        let canvas = try #require(board.selected)
        let (controller, window) = pane(board)
        let rows = all(DialRowView.self, in: controller.view)
        // The rows have most of the pane to scroll in; no separator has taken it.
        let scroll = try #require(all(NSScrollView.self, in: controller.view).first)
        #expect(scroll.frame.height > controller.view.bounds.height / 2)
        let rules = all(RuleView.self, in: controller.view)
        #expect(!rules.isEmpty)
        for rule in rules { #expect(rule.frame.height == 1) }
        #expect(rows.map(\.spec.id) == canvas.dialSpecs.filter { $0.hidden != true }.map(\.id))
        // No row is squeezed flat or pushed outside the pane.
        for row in rows {
            #expect(row.frame.height >= 20, "\(row.spec.id)")
            #expect(row.convert(row.bounds, to: controller.view).maxX <= controller.view.bounds.maxX + 0.5, "\(row.spec.id)")
        }
        window.contentViewController = nil
    }

    @Test func anEmptyBoardAndNoSelectionSayWhichItIs() {
        let (empty, w1) = pane(BoardModel(board: Board(), fileURL: nil))
        #expect(texts(in: empty.view).contains("No Canvases"))
        let board = BoardModel(board: Board(), fileURL: nil)
        board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [100, 100], position: [0, 0]))
        board.selectedID = nil
        let (unselected, w2) = pane(board)
        #expect(texts(in: unselected.view).contains("No Selection"))
        w1.contentViewController = nil
        w2.contentViewController = nil
    }

    @Test func selectingACanvasSwapsThePanesContent() async throws {
        let board = DialPanelSample.board(selected: false)
        let (controller, window) = pane(board)
        #expect(all(DialRowView.self, in: controller.view).isEmpty)
        board.selectedID = board.canvases.first?.id
        try await settle(controller.view)
        #expect(!all(DialRowView.self, in: controller.view).isEmpty)
        window.contentViewController = nil
    }

    @Test func aRowFollowsTheModel() async throws {
        let board = DialPanelSample.board()
        let canvas = try #require(board.selected)
        let (controller, window) = pane(board)
        let row = try #require(all(DialRowView.self, in: controller.view).first { $0.spec.id == "stripes" })
        let field = try #require(all(CommitTextField.self, in: row).first)
        #expect(field.stringValue == "30")
        canvas.set(["stripes": 12])
        try await settle(controller.view)
        #expect(field.stringValue == "12")
        #expect(try #require(all(NSSlider.self, in: row).first).doubleValue == 12)
        window.contentViewController = nil
    }

    @Test func aLockedDialCantBeRolledFromItsRow() async throws {
        let board = DialPanelSample.board()
        let canvas = try #require(board.selected)
        let (controller, window) = pane(board)
        let row = try #require(all(DialRowView.self, in: controller.view).first { $0.spec.id == "ink1" })
        let roll = try #require(all(NSButton.self, in: row).first { $0.accessibilityLabel()?.hasPrefix("Roll") == true })
        #expect(!roll.isEnabled)
        canvas.toggleLock("ink1")
        try await settle(controller.view)
        #expect(roll.isEnabled)
        window.contentViewController = nil
    }

    @Test func aFailedCanvasShowsItsErrorAndReload() {
        let board = DialPanelSample.board(status: .failed("look.metal:12:9: error: use of undeclared identifier 'ink3'"))
        let (controller, window) = pane(board)
        let text = all(NSTextView.self, in: controller.view).map(\.string)
        #expect(text.contains { $0.contains("undeclared identifier") })
        #expect(all(NSButton.self, in: controller.view).contains { $0.title == "Reload" })
        window.contentViewController = nil
    }

    @Test func aNarrowPaneDropsSwatchesBeforeItClipsTheRow() throws {
        let board = DialPanelSample.board()
        let (wide, w1) = pane(board, width: 420)
        let (narrow, w2) = pane(board, width: 280)
        func visibleSwatches(_ controller: DialsViewController) -> Int {
            all(SwatchButton.self, in: controller.view).filter { !$0.isHiddenOrHasHiddenAncestor }.count
        }
        #expect(visibleSwatches(narrow) <= visibleSwatches(wide))
        w1.contentViewController = nil
        w2.contentViewController = nil
    }

    /// Writes the pane to a PNG when the folder /tmp/lt-pane exists, for looking at it with no window on
    /// screen. A box behind it stands in for the window's background.
    @Test(arguments: [NSAppearance.Name.aqua, .darkAqua])
    func thePaneDrawsOffscreen(appearance: NSAppearance.Name) throws {
        let board = DialPanelSample.board()
        let (controller, window) = pane(board)
        window.appearance = NSAppearance(named: appearance)
        let box = NSBox(frame: controller.view.frame)
        box.boxType = .custom
        box.borderWidth = 0
        box.contentViewMargins = .zero
        box.fillColor = .windowBackgroundColor
        window.contentViewController = nil
        window.contentView = box
        controller.view.frame = box.bounds
        box.addSubview(controller.view)
        box.layoutSubtreeIfNeeded()
        let rep = try #require(box.bitmapImageRepForCachingDisplay(in: box.bounds))
        box.cacheDisplay(in: box.bounds, to: rep)
        #expect(rep.pixelsWide > 0)
        let folder = "/tmp/lt-pane"
        if FileManager.default.fileExists(atPath: folder) {
            try rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: "\(folder)/\(appearance.rawValue).png"))
        }
        window.contentView = nil
    }
}

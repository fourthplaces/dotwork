import AppKit
import LayerThingEngine
import Testing

/// What the menus and toolbar call things: the dials toggle is Dials, and each size reads once.
@MainActor
struct JoinMenuTests {
    @Test func theDialsToggleSaysDials() throws {
        _ = NSApplication.shared
        let controller = BoardWindowController(document: BoardDocument())
        let toolbar = try #require(controller.window?.toolbar)
        let item = try #require(toolbar.items.first { $0.itemIdentifier == BoardToolbar.dials })
        #expect(item.label == "Dials")
        #expect(item.toolTip?.contains("Inspector") != true)
        controller.toggleDials(nil)
        #expect(item.label == "Dials")
        #expect(item.toolTip?.contains("Inspector") != true)
    }

    @Test func eachSizeIsOneTitleWithItsPixels() {
        for preset in SizePreset.all {
            let item = MainMenu.sizeItem(preset)
            #expect(item.subtitle == nil)
            #expect(item.attributedTitle?.string == "\(preset.label)  \(Int(preset.width)) × \(Int(preset.height))")
            #expect(item.representedObject as? String == preset.id)
        }
    }
}

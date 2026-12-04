import AppKit
import LayerThingEngine
import Testing

/// What a board window saves for restoration, read back with secure coding.
@MainActor
struct ShellRestorationTests {
    @Test func theAppAsksForSecureRestorableState() {
        _ = NSApplication.shared
        #expect(AppDelegate().applicationSupportsSecureRestorableState(NSApp))
    }

    @Test func selectionAndDrawerComeBackAndTheTabIsNotSavedTwice() throws {
        _ = NSApplication.shared
        let document = BoardDocument()
        let canvas = document.model.add(CanvasSpec(id: document.model.nextCanvasID(), url: "http://localhost:1/", size: [100, 100], position: [0, 0]))
        document.model.selectedID = canvas.id
        let saved = BoardWindowController(document: document)
        saved.drawer.isDrawerShown = true

        let archiver = NSKeyedArchiver(requiringSecureCoding: true)
        saved.window(saved.window!, willEncodeRestorableState: archiver)
        archiver.finishEncoding()

        let unarchiver = try NSKeyedUnarchiver(forReadingFrom: archiver.encodedData)
        unarchiver.requiresSecureCoding = true
        #expect(unarchiver.containsValue(forKey: "drawerTab") == false)
        document.model.selectedID = nil
        let restored = BoardWindowController(document: document)
        restored.window(restored.window!, didDecodeRestorableState: unarchiver)
        #expect(document.model.selectedID == canvas.id)
        #expect(restored.drawer.isDrawerShown)
    }
}

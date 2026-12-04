import AppKit

/// LayerThing's document controller: AppKit's, except that headless test runs, which share LayerThing's
/// defaults, keep the boards they open out of File ▸ Open Recent.
final class BoardDocumentController: NSDocumentController {
    /// Whether boards opened or saved here go into Open Recent.
    var keepsRecents = !AppDelegate.headless

    override func noteNewRecentDocumentURL(_ url: URL) {
        guard keepsRecents else { return }
        super.noteNewRecentDocumentURL(url)
    }
}

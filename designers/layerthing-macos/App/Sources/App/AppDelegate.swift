import AppKit
import LayerThingEngine

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuItemValidation {
    /// The control socket Claude talks to. Nil when it couldn't start, for example when another
    /// LayerThing is already listening.
    private var control: ControlServer?
    /// Where the control socket listens.
    var socketURL = AppDelegate.socketPath ?? ControlPaths.socket
    /// Tries the socket again every so often while it isn't listening.
    private var retryTimer: Timer?
    static let socketRetryInterval: TimeInterval = 10

    /// Why Claude can't reach this LayerThing, shown under each board's title; nil while the control
    /// socket listens.
    private(set) var socketProblem: String? {
        didSet {
            guard socketProblem != oldValue else { return }
            NotificationCenter.default.post(name: Self.socketStatusDidChange, object: self)
        }
    }

    static let socketStatusDidChange = Notification.Name("LayerThingSocketStatusDidChange")

    static var shared: AppDelegate? { NSApp.delegate as? AppDelegate }

    /// `-LTHeadless YES`: for tests. No Dock icon, no panels, and board windows parked offscreen and
    /// transparent (see BoardDocument), so nothing appears on screen while canvases still render and screenshot.
    static let headless = UserDefaults.standard.bool(forKey: "LTHeadless")
    /// `-LTSocket <path>`: listen here instead of the usual control socket, so a test instance never
    /// answers for (or collides with) the LayerThing someone is using.
    static let socketPath = UserDefaults.standard.string(forKey: "LTSocket").map { URL(fileURLWithPath: $0) }

    /// Headless runs share LayerThing's saved windows with the copy the designer uses, so they neither restore
    /// their windows nor save over them, whether or not the launch says `-ApplePersistenceIgnoreState`.
    /// Registered, never written, so their own runs are unchanged.
    static func registerDefaults(headless: Bool) {
        guard headless else { return }
        UserDefaults.standard.register(defaults: ["ApplePersistenceIgnoreState": true])
    }

    /// The repo this build came from (`LTSourceRoot` in Info.plist), for Help and the first Open panel.
    /// Nil when the app runs away from its source.
    static let sourceRoot: URL? = {
        guard let path = Bundle.main.object(forInfoDictionaryKey: "LTSourceRoot") as? String, !path.isEmpty,
              FileManager.default.fileExists(atPath: path) else { return nil }
        return URL(fileURLWithPath: path, isDirectory: true)
    }()

    /// Show the Open panel the next time LayerThing comes forward, unless a board is open by then.
    private var openPanelOnActivation = false
    private weak var openPanel: NSOpenPanel?

    func applicationWillFinishLaunching(_ notification: Notification) {
        // The first document controller made becomes the shared one; this is before AppKit makes its own.
        _ = BoardDocumentController()
        // Boards open as tabs of one window (BoardWindowController sets the tabbing mode).
        NSWindow.allowsAutomaticWindowTabbing = true
        NSApp.mainMenu = MainMenu.make()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(Self.headless ? .accessory : .regular)
        startControl()
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        retryControl()
        bringOpenedBoardsForward()
        if openPanelOnActivation {
            openPanelOnActivation = false
            showOpenPanelIfNoBoards()
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        control?.stop()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    /// Saved windows are read back with secure coding (BoardWindowController decodes only strings and bools).
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    // MARK: - Launch and reopen

    /// Launched with nothing to open or restore: offer the Open panel rather than an empty board.
    func applicationShouldOpenUntitledFile(_ sender: NSApplication) -> Bool {
        offerOpenPanel()
        return false
    }

    /// The Dock icon was clicked, or LayerThing was opened again while running.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        retryControl()
        // With a board open (perhaps minimized), AppKit's usual reopen brings it back.
        guard !hasBoardWindow else { return true }
        offerOpenPanel()
        return false
    }

    /// Show the Open panel once LayerThing is in front. A launch in the background (`open -g`, how Claude's
    /// CLI starts it) or a reopen that doesn't activate stays quiet until the designer brings LayerThing forward,
    /// and headless test runs never show it.
    private func offerOpenPanel() {
        guard !Self.headless else { return }
        openPanelOnActivation = true
        // Activation may come before or after this; whichever is second shows the panel.
        DispatchQueue.main.async { [self] in
            guard NSApp.isActive, openPanelOnActivation else { return }
            openPanelOnActivation = false
            showOpenPanelIfNoBoards()
        }
    }

    /// Boards opened from Finder or another app; boards Claude opens over the socket don't come through here.
    /// BoardDocument puts a board opened while LayerThing is in the background behind other windows, so
    /// these are brought to the front once LayerThing is, since the designer chose them.
    func application(_ application: NSApplication, open urls: [URL]) {
        let documents = NSDocumentController.shared
        for url in urls {
            documents.openDocument(withContentsOf: url, display: true) { [weak self] document, _, error in
                if let error {
                    if Self.headless {
                        NSLog("LayerThing: couldn’t open %@: %@", url.path, error.localizedDescription)
                    } else {
                        NSApp.presentError(error)
                    }
                    return
                }
                guard let document, !Self.headless else { return }
                if NSApp.isActive {
                    document.showWindows()
                } else {
                    self?.boardsToBringForward.append(document)
                }
            }
        }
    }

    /// Boards opened from Finder before LayerThing came forward; shown in front when it does.
    private var boardsToBringForward: [NSDocument] = []

    private func bringOpenedBoardsForward() {
        let boards = boardsToBringForward
        boardsToBringForward = []
        for board in boards where !board.windowControllers.isEmpty { board.showWindows() }
    }

    private var hasBoardWindow: Bool {
        NSDocumentController.shared.documents.contains { !$0.windowControllers.isEmpty }
    }

    /// The standard Open panel, starting in the examples folder.
    private func showOpenPanelIfNoBoards() {
        guard !Self.headless, !hasBoardWindow else { return }
        if let openPanel {
            openPanel.makeKeyAndOrderFront(nil)
            return
        }
        let panel = NSOpenPanel()
        if let examples = Self.sourceRoot?.appendingPathComponent("examples", isDirectory: true),
           FileManager.default.fileExists(atPath: examples.path) {
            panel.directoryURL = examples
        }
        openPanel = panel
        let documents = NSDocumentController.shared
        documents.beginOpenPanel(panel, forTypes: [BoardDocument.typeName]) { result in
            guard result == NSApplication.ModalResponse.OK.rawValue else { return }
            for url in panel.urls {
                documents.openDocument(withContentsOf: url, display: true) { _, _, error in
                    if let error { NSApp.presentError(error) }
                }
            }
        }
    }

    // MARK: - Control socket

    func startControl() {
        let server = control ?? ControlServer(socketPath: socketURL, handler: AppCommandHandler())
        do {
            try server.start()
            control = server
            socketProblem = nil
            retryTimer?.invalidate()
            retryTimer = nil
        } catch {
            let message = (error as? CommandError)?.message ?? error.localizedDescription
            let problem = Self.socketProblem(for: message)
            if problem != socketProblem { NSLog("LayerThing: control socket not started: %@", message) }
            socketProblem = problem
            scheduleRetry()
        }
    }

    /// Try the socket again when it isn't listening: the LayerThing that held it may have quit since.
    func retryControl() {
        if control == nil { startControl() }
    }

    var isRetryingControl: Bool { retryTimer != nil }

    private func scheduleRetry() {
        guard retryTimer == nil else { return }
        let timer = Timer(timeInterval: Self.socketRetryInterval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.retryControl() }
        }
        timer.tolerance = Self.socketRetryInterval / 5
        RunLoop.main.add(timer, forMode: .common)
        retryTimer = timer
    }

    /// The window subtitle for a socket that didn’t start: what happened and what to do.
    static func socketProblem(for message: String) -> String {
        message.hasPrefix("Another LayerThing")
            ? "Claude is using another LayerThing. Quit that one to connect here."
            : "Claude can’t connect to this LayerThing yet. The reason is in Console."
    }

    // MARK: - Settings

    @objc func showSettings(_ sender: Any?) {
        SettingsWindowController.shared.show()
    }

    // MARK: - Help

    private static var helpFile: URL? {
        sourceRoot.map { $0.appendingPathComponent("designers/layerthing-macos/docs/HELP.md") }.flatMap { FileManager.default.fileExists(atPath: $0.path) ? $0 : nil }
    }

    /// Help ▸ LayerThing Help: docs/HELP.md from the repo, in whatever opens Markdown.
    @objc func showLayerThingHelp(_ sender: Any?) {
        guard let helpFile = Self.helpFile else { return }
        NSWorkspace.shared.open(helpFile)
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        item.action == #selector(showLayerThingHelp(_:)) ? Self.helpFile != nil : true
    }
}

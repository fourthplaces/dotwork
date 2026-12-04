import AppKit
import LayerThingEngine
import Testing

/// The control socket: retried while another LayerThing holds it, and the subtitle says what to do.
@MainActor
struct ShellSocketTests {
    @Test func subtitlesNameANextStepAndNoJargon() {
        let taken = AppDelegate.socketProblem(for: "Another LayerThing is already listening on /x.sock.")
        let other = AppDelegate.socketProblem(for: "Couldn't start the control socket. Permission denied")
        #expect(taken.contains("Quit"))
        for text in [taken, other] {
            #expect(!text.contains("socket"))
            #expect(!text.contains("'"))
        }
    }

    @Test func aTakenSocketIsRetriedUntilItIsFree() throws {
        let path = URL(fileURLWithPath: "/tmp/lt-shell-\(UUID().uuidString.prefix(8)).sock")
        let other = ControlServer(socketPath: path, handler: AppCommandHandler())
        try other.start()
        defer { other.stop() }

        let delegate = AppDelegate()
        delegate.socketURL = path
        delegate.startControl()
        #expect(delegate.socketProblem == AppDelegate.socketProblem(for: "Another LayerThing"))
        #expect(delegate.isRetryingControl)

        other.stop()
        delegate.retryControl()
        #expect(delegate.socketProblem == nil)
        #expect(!delegate.isRetryingControl)
        delegate.applicationWillTerminate(Notification(name: NSApplication.willTerminateNotification))
        #expect(!FileManager.default.fileExists(atPath: path.path))
    }
}

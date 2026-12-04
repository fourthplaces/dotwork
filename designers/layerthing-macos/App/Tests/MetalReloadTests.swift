import AppKit
import Foundation
import LayerThingEngine
import Metal
import Testing

/// Canvas ▸ Reload reads look.json once and reloads the host once; a Metal pipeline packs dials in the
/// layout it was compiled with; a Metal canvas's display link follows its window and its draws recover
/// from a missing drawable.
@MainActor
struct MetalReloadTests {
    // MARK: - Fixtures

    /// Counts what a canvas asks of its host.
    @MainActor
    final class RecordingHost: CanvasHosting {
        let view = NSView(frame: .zero)
        var isActive = true
        var isFrozen = false
        var onStale: (() -> Void)?
        var onFrame: (() -> Void)?
        private(set) var reloads: [Bool] = []
        private(set) var lookReloads = 0

        func reload(restartClock: Bool) { reloads.append(restartClock) }
        func dialsDidChange(_ ids: [String]) {}
        func lookDidReload(changed: [String]) { lookReloads += 1 }
        func filesDidChange(_ paths: Set<String>) {}
        func sizeDidChange() {}
        func snapshot() async throws -> CGImage { throw CommandError("no picture") }
        func thumbnail(maxSide: CGFloat) async throws -> CGImage { throw CommandError("no picture") }
        func tearDown() {}
        func freeze() async { isFrozen = true }
        func thaw() { isFrozen = false }
    }

    private static func write(_ text: String, _ name: String, in folder: URL) throws {
        try Data(text.utf8).write(to: folder.appendingPathComponent(name))
    }

    /// A look canvas on a temporary look folder, its spec naming `output` (nil: the look's first).
    private static func lookCanvas(json: String, output: OutputKind?) throws -> (CanvasModel, URL) {
        let folder = try ModelFixtures.lookFolder(json)
        let spec = CanvasSpec(id: "c1", look: folder.path, output: output, size: [100, 100], position: [0, 0])
        return (CanvasModel(spec: spec, lookFolder: folder, look: try LookFile.loadLook(folder: folder)), folder)
    }

    private static func lookJSON(kind: String) -> String {
        #"{"name": "Reload Look", "outputs": [{"kind": "\#(kind)", "entry": "look.\#(kind == "metal" ? "metal" : "html")"}], "dials": []}"#
    }

    static let dialA = #"{"id": "a", "type": "number", "min": 0, "max": 1, "default": 0.5}"#
    static let dialB = #"{"id": "b", "type": "number", "min": 0, "max": 1, "default": 0}"#

    /// Red is dial `a`.
    static let readsA = """
    fragment float4 look_main(LTVertexOut in [[stage_in]], constant LTFrame& frame [[buffer(0)]],
                              constant LTDials& d [[buffer(1)]]) {
        return float4(d.a.x, 0, 0, 1);
    }
    """

    private static func metalJSON(dials: [String], continuous: Bool) -> String {
        let flag = continuous ? #", "continuous": true"# : ""
        return #"{"name": "Metal Test", "outputs": [{"kind": "metal", "entry": "look.metal"\#(flag)}], "dials": ["#
            + dials.joined(separator: ", ") + "]}"
    }

    /// A Metal canvas reading dial `a`, and its host, on a temporary look folder. The host is the canvas's.
    private static func metalCanvas(continuous: Bool) throws -> (CanvasModel, MetalCanvasHost, URL) {
        let folder = try ModelFixtures.lookFolder(metalJSON(dials: [dialA], continuous: continuous))
        try write(readsA, "look.metal", in: folder)
        let spec = CanvasSpec(id: "m1", look: folder.path, output: .metal, size: [8, 8], position: [0, 0])
        let canvas = CanvasModel(spec: spec, lookFolder: folder, look: try LookFile.loadLook(folder: folder))
        let host = MetalCanvasHost(canvas: canvas)
        canvas.host = host
        return (canvas, host, folder)
    }

    private static func window(holding view: NSView) -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 64, height: 64), styleMask: [.borderless],
                              backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView?.addSubview(view)
        return window
    }

    /// The red channel, 0–255, of a picture filled with one colour.
    private static func red(_ image: CGImage) -> Int {
        var pixel = [UInt8](repeating: 0, count: 4)
        let space = image.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB)!
        pixel.withUnsafeMutableBytes { raw in
            let context = CGContext(data: raw.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                                    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            context?.draw(image, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        return Int(pixel[0])
    }

    /// Waits up to `seconds` for `condition`, letting the main actor run.
    private static func eventually(_ seconds: Double = 3, _ condition: () -> Bool) async -> Bool {
        let end = Date().addingTimeInterval(seconds)
        while !condition() {
            if Date() > end { return false }
            try? await Task.sleep(for: .milliseconds(10))
        }
        return true
    }

    // MARK: - Canvas ▸ Reload

    @Test func reloadReadsTheLookOnceAndReloadsTheHostOnce() throws {
        let (canvas, folder) = try Self.lookCanvas(json: ModelFixtures.lookJSON(), output: .web)
        defer { try? FileManager.default.removeItem(at: folder) }
        let host = RecordingHost()
        canvas.host = host
        canvas.status = .ready

        // Edited on disk with no watcher event: an explicit reload still picks it up.
        try Self.write(ModelFixtures.lookJSON(dials: ["ink"]), LookFile.lookName, in: folder)
        canvas.requestReload()

        #expect(canvas.look?.dials.map(\.id) == ["ink"])
        #expect(host.reloads == [true])
        #expect(host.lookReloads == 0)
        #expect(canvas.status == .loading)
    }

    @Test func anUnreadableLookFailsAndLeavesTheHostAlone() throws {
        let (canvas, folder) = try Self.lookCanvas(json: ModelFixtures.lookJSON(), output: .web)
        defer { try? FileManager.default.removeItem(at: folder) }
        let host = RecordingHost()
        canvas.host = host
        canvas.status = .ready

        try Self.write("{ not json", LookFile.lookName, in: folder)
        canvas.requestReload()

        guard case .failed(let message) = canvas.status else {
            Issue.record("expected a failure, got \(canvas.status)")
            return
        }
        #expect(message.hasPrefix("Can't read"))
        #expect(host.reloads.isEmpty)
        #expect(host.lookReloads == 0)
        // The last good look stays.
        #expect(canvas.look?.dials.count == 4)
    }

    @Test func aChangedOutputKindLeavesTheOldHostForTheBoardToReplace() throws {
        let (canvas, folder) = try Self.lookCanvas(json: Self.lookJSON(kind: "web"), output: nil)
        defer { try? FileManager.default.removeItem(at: folder) }
        let host = RecordingHost()
        canvas.host = host
        canvas.status = .ready
        #expect(canvas.clockRunning)

        try Self.write(Self.lookJSON(kind: "metal"), LookFile.lookName, in: folder)
        canvas.requestReload()

        #expect(canvas.output?.kind == .metal)
        // A web host isn't asked to load a Metal look; the new host reports the load and starts the clock.
        #expect(host.reloads.isEmpty)
        #expect(host.lookReloads == 0)
        #expect(canvas.status == .loading)
        #expect(!canvas.clockRunning)
    }

    @Test func aLookThatLostItsOutputFailsWithoutReloadingTheHost() throws {
        let (canvas, folder) = try Self.lookCanvas(json: Self.lookJSON(kind: "web"), output: .web)
        defer { try? FileManager.default.removeItem(at: folder) }
        let host = RecordingHost()
        canvas.host = host
        canvas.status = .ready

        try Self.write(Self.lookJSON(kind: "metal"), LookFile.lookName, in: folder)
        canvas.requestReload()

        guard case .failed(let message) = canvas.status else {
            Issue.record("expected a failure, got \(canvas.status)")
            return
        }
        #expect(message.contains("has no web output"))
        #expect(host.reloads.isEmpty)
    }

    @Test func anOffPageCanvasReadsItsLookAndClearsAnOldReadFailure() throws {
        let (canvas, folder) = try Self.lookCanvas(json: ModelFixtures.lookJSON(), output: .web)
        defer { try? FileManager.default.removeItem(at: folder) }
        canvas.status = .failed(LookProblem.unreadable(folder, CommandError("bad JSON")))

        try Self.write(ModelFixtures.lookJSON(dials: ["ink", "size"]), LookFile.lookName, in: folder)
        canvas.requestReload()

        #expect(canvas.look?.dials.map(\.id) == ["ink", "size"])
        // No host to say how it went: it loads when its page shows, with its clock restarted meanwhile.
        #expect(canvas.status == .loading)
        #expect(canvas.clockRunning)
    }

    // MARK: - Pipeline and dial layout

    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil, "needs a Metal device"))
    func theLastGoodPipelinePacksTheDialsItWasCompiledWith() async throws {
        let (canvas, host, folder) = try Self.metalCanvas(continuous: false)
        defer {
            host.tearDown()
            try? FileManager.default.removeItem(at: folder)
        }
        let first = try await host.snapshot()
        #expect(host.compiledDialIDs == ["a"])
        #expect(abs(Self.red(first) - 128) <= 2)

        // look.json puts a new dial first and the shader breaks: the old pipeline keeps drawing, and must
        // still find `a` where it was compiled to look for it, not `b` (0) in its place.
        try Self.write(Self.metalJSON(dials: [Self.dialB, Self.dialA], continuous: false), LookFile.lookName, in: folder)
        try Self.write("fragment float4 look_main() { return oops; }\n", "look.metal", in: folder)
        try canvas.reloadLook()
        let stale = try await host.snapshot()
        #expect(canvas.status.isFailure)
        #expect(host.compiledDialIDs == ["a"])
        #expect(abs(Self.red(stale) - 128) <= 2)

        // Fixed: the new pipeline comes with the new layout.
        try Self.write(Self.readsA, "look.metal", in: folder)
        host.filesDidChange(["look.metal"])
        let fixed = try await host.snapshot()
        #expect(canvas.status == .ready)
        #expect(host.compiledDialIDs == ["b", "a"])
        #expect(abs(Self.red(fixed) - 128) <= 2)
    }

    // MARK: - Display link

    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil, "needs a Metal device"))
    func aContinuousCanvasTicksOnlyWhileInAWindowAndLive() async throws {
        let (_, host, folder) = try Self.metalCanvas(continuous: true)
        defer {
            host.tearDown()
            try? FileManager.default.removeItem(at: folder)
        }
        _ = try await host.snapshot()
        // Built, but in no window: no link to tick on.
        #expect(!host.hasDisplayLink)

        let window = Self.window(holding: host.view)
        defer { window.close() }
        #expect(host.isDisplayLinkRunning)

        host.isActive = false
        #expect(!host.isDisplayLinkRunning)
        host.isActive = true
        #expect(host.isDisplayLinkRunning)

        await host.freeze()
        #expect(!host.isDisplayLinkRunning)
        host.thaw()
        #expect(host.isDisplayLinkRunning)

        // Leaving the window lets its link go; joining another makes one for it.
        host.view.removeFromSuperview()
        #expect(!host.hasDisplayLink)
        let other = Self.window(holding: host.view)
        defer { other.close() }
        #expect(host.isDisplayLinkRunning)

        host.tearDown()
        #expect(!host.hasDisplayLink)
    }

    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil, "needs a Metal device"))
    func aStaticCanvasMakesNoDisplayLink() async throws {
        let (_, host, folder) = try Self.metalCanvas(continuous: false)
        defer {
            host.tearDown()
            try? FileManager.default.removeItem(at: folder)
        }
        _ = try await host.snapshot()
        let window = Self.window(holding: host.view)
        defer { window.close() }
        #expect(!host.hasDisplayLink)
    }

    // MARK: - Missing drawables

    @Test func drawRetriesBackOffAndStop() throws {
        let delays = (0..<MetalCanvasHost.maxDrawRetries).compactMap { MetalCanvasHost.drawRetryDelay(attempt: $0) }
        #expect(delays.count == MetalCanvasHost.maxDrawRetries)
        #expect(abs(try #require(delays.first) - 1.0 / 60.0) < 1e-9)
        #expect(zip(delays, delays.dropFirst()).allSatisfy { $0 <= $1 })
        #expect(delays.allSatisfy { $0 <= 0.25 })
        #expect(MetalCanvasHost.drawRetryDelay(attempt: MetalCanvasHost.maxDrawRetries) == nil)
        #expect(MetalCanvasHost.drawRetryDelay(attempt: -1) == nil)
        // All the tries together stay within a few seconds.
        #expect(delays.reduce(0, +) < 3)
    }

    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil, "needs a Metal device"))
    func aStaticCanvasThatGetsNoDrawableDrawsOnceOneComes() async throws {
        let (canvas, host, folder) = try Self.metalCanvas(continuous: false)
        defer {
            host.tearDown()
            try? FileManager.default.removeItem(at: folder)
        }
        var frames = 0
        host.onFrame = { frames += 1 }
        let window = Self.window(holding: host.view)
        defer { window.close() }
        _ = try await host.snapshot()
        #expect(await Self.eventually { frames >= 1 })

        // A layer with no device hands out no drawables.
        let layer = try #require(host.view as? MetalCanvasView).metalLayer
        let device = layer.device
        layer.device = nil
        let before = frames
        canvas.set(["a": 0.25])
        #expect(await Self.eventually { host.isDrawRetryPending })
        #expect(frames == before)

        // Drawables come back: the owed picture draws without anything else changing.
        layer.device = device
        #expect(await Self.eventually { frames > before })
        #expect(await Self.eventually { !host.isDrawRetryPending })
    }

    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil, "needs a Metal device"))
    func aStaticCanvasThatRanOutOfRetriesDrawsWhenItsWindowShows() async throws {
        let (canvas, host, folder) = try Self.metalCanvas(continuous: false)
        defer {
            host.tearDown()
            try? FileManager.default.removeItem(at: folder)
        }
        var frames = 0
        host.onFrame = { frames += 1 }
        let window = Self.window(holding: host.view)
        defer { window.close() }
        _ = try await host.snapshot()
        #expect(await Self.eventually { frames >= 1 })

        // No drawables for longer than the retries last: they stop rather than spin.
        let layer = try #require(host.view as? MetalCanvasView).metalLayer
        let device = layer.device
        layer.device = nil
        let before = frames
        canvas.set(["a": 0.25])
        #expect(await Self.eventually { host.isDrawRetryPending })
        #expect(await Self.eventually(10) { !host.isDrawRetryPending })
        layer.device = device
        try await Task.sleep(for: .milliseconds(100))
        #expect(frames == before)

        // The window coming into view draws the owed picture.
        NotificationCenter.default.post(name: NSWindow.didChangeOcclusionStateNotification, object: window)
        #expect(await Self.eventually { frames > before })
    }
}

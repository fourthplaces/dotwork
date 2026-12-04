import LayerThingEngine
import Metal
import XCTest

/// The player's own code against the bundled Currents demo: the presets, the tap/stir states and one
/// frame drawn through `MetalLookPipeline`. Runs on the iOS simulator with no host app.
/// The class is `nonisolated` so XCTestCase's initializers keep their isolation under the target's
/// MainActor default; tests that touch the player's main-actor types opt in with `@MainActor`.
nonisolated final class PlayerTests: XCTestCase {
    private var bundle: Bundle { Bundle(for: PlayerTests.self) }

    @MainActor func testLoadsTheDemoWithClassicFirst() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        XCTAssertEqual(demo.defaultPreset.id, "classic")
        XCTAssertEqual(demo.presets.map(\.id), ["classic", "cyan-wake", "amber-dusk"])
        XCTAssertEqual(demo.defaultPreset.aspect, 1)
        XCTAssertTrue(demo.source.contains("look_main"), "The Metal source should define look_main.")
    }

    @MainActor func testTapCalmsThenStirsTheWater() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        XCTAssertEqual(playback.trigger?.id, "tap")

        let start = playback.frame(at: 0)
        XCTAssertEqual(start.state("water"), "stirred")
        XCTAssertEqual(start.number("stir"), 1)
        XCTAssertTrue(start.isResting)
        XCTAssertFalse(playback.frame(at: 0.5).fresh, "A resting look keeps its values until something changes.")

        XCTAssertTrue(playback.tap(at: 1))
        XCTAssertEqual(playback.seconds(at: 1.25), 0.25, accuracy: 1e-9)
        let halfway = playback.frame(at: 1.8)
        XCTAssertEqual(halfway.state("water"), "calm")
        XCTAssertFalse(halfway.isResting)
        let stir = try XCTUnwrap(halfway.number("stir"))
        XCTAssertTrue(stir > 0 && stir < 1, "Stir should be on its way down, not \(stir).")

        let calm = playback.frame(at: 2.7)
        XCTAssertEqual(calm.state("water"), "calm")
        XCTAssertEqual(calm.number("stir"), 0)
        XCTAssertTrue(calm.isResting)
        XCTAssertEqual(playback.describe(calm), "Calm")

        playback.tap(at: 5)
        let stirred = playback.frame(at: 7.5)
        XCTAssertEqual(stirred.state("water"), "stirred")
        XCTAssertEqual(stirred.number("stir"), 1)
    }

    @MainActor func testAPresetChangesDialsButKeepsTheState() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        playback.tap(at: 0)
        _ = playback.frame(at: 3)
        playback.use(dials: demo.preset("cyan-wake").dials)
        let frame = playback.frame(at: 3.1)
        XCTAssertTrue(frame.fresh)
        XCTAssertEqual(frame.state("water"), "calm")
        XCTAssertEqual(frame.values["ink"]?.string, "#a3d5ea")
        XCTAssertEqual(frame.number("lines"), 132)
    }

    @MainActor func testManualFlowChangesTheRenderedValueAndKeepsPresetAndState() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.preset("cyan-wake").dials)
        playback.tap(at: 0)
        let calm = playback.frame(at: 3)
        XCTAssertTrue(calm.isResting)
        XCTAssertEqual(calm.state("water"), "calm")
        let before = try XCTUnwrap(calm.number("flow"))

        let target = before == 12 ? 13.0 : 12.0
        let fitted = try XCTUnwrap(playback.set(dial: "flow", to: .number(target))?.number)
        XCTAssertEqual(fitted, target, accuracy: 1e-9)

        let frame = playback.frame(at: 3.1)
        XCTAssertTrue(frame.fresh, "A manual dial drops the kept frame.")
        XCTAssertEqual(try XCTUnwrap(frame.number("flow")), target, accuracy: 1e-9)
        XCTAssertEqual(frame.state("water"), "calm")
        XCTAssertEqual(try XCTUnwrap(frame.number("stir")), 0, accuracy: 1e-9)
        XCTAssertEqual(frame.values["ink"]?.string, "#a3d5ea")
        XCTAssertEqual(try XCTUnwrap(frame.number("lines")), 132, accuracy: 1e-9)

        XCTAssertNil(playback.set(dial: "no-such-dial", to: .number(1)))
    }

    /// Feeds 60 Hz frames from `from` until the benchmark returns text or `limit` frames pass.
    /// Returns the text and the frame index it came on.
    @MainActor private func feed(_ benchmark: CurrentsBenchmark, from start: Double, frames limit: Int,
                      width: Int, height: Int) -> (text: String?, index: Int) {
        for index in 0..<limit {
            if let text = benchmark.frame(at: start + Double(index) / 60, width: width, height: height) {
                return (text, index)
            }
        }
        return (nil, limit)
    }

    @MainActor func testBenchmarkMeasuresSixtyHertzAfterWarmup() throws {
        let benchmark = CurrentsBenchmark()
        benchmark.start()
        XCTAssertTrue(benchmark.isRunning)

        let base = 1_000.0
        // Warm-up alone (just under 1 s) yields nothing.
        XCTAssertNil(feed(benchmark, from: base, frames: 60, width: 1170, height: 2532).text)
        XCTAssertTrue(benchmark.isRunning)
        XCTAssertNil(benchmark.lastResult)

        // Continue the same 60 Hz stream through 5 s of sampling (plus slack).
        var finished: String?
        for index in 60..<(60 * 8) {
            if let text = benchmark.frame(at: base + Double(index) / 60, width: 1170, height: 2532) {
                finished = text
                // 1 s warm-up + 5 s of sampling, to within a frame.
                XCTAssertEqual(Double(index) / 60, 6, accuracy: 2.0 / 60)
                break
            }
        }
        XCTAssertNotNil(finished)
        XCTAssertFalse(benchmark.isRunning)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(result.framesPerSecond, 60, accuracy: 0.5)
        XCTAssertEqual(result.sampleSeconds, 5, accuracy: 2.0 / 60)
        XCTAssertEqual(result.frames, 300, accuracy: 2)
        XCTAssertEqual(result.medianIntervalMs, 1000.0 / 60, accuracy: 0.1)
        XCTAssertEqual(result.width, 1170)
        XCTAssertEqual(result.height, 2532)
    }

    @MainActor func testBenchmarkResizeAfterWarmupCancelsWithoutStaleSamples() throws {
        let benchmark = CurrentsBenchmark()
        benchmark.start()
        let base = 50.0
        // 1.5 s at one size: past the warm-up and into sampling.
        XCTAssertNil(feed(benchmark, from: base, frames: 90, width: 800, height: 600).text)
        XCTAssertTrue(benchmark.isRunning)

        let cancelled = benchmark.frame(at: base + 90.0 / 60, width: 600, height: 800)
        XCTAssertNotNil(cancelled, "A resize while sampling ends the run.")
        XCTAssertFalse(benchmark.isRunning)
        XCTAssertNil(benchmark.lastResult, "A cancelled run records nothing.")
        // Frames after a cancel are ignored.
        XCTAssertNil(benchmark.frame(at: base + 91.0 / 60, width: 600, height: 800))

        // A fresh run counts only its own frames, at its own size.
        benchmark.start()
        let rerun = feed(benchmark, from: base + 10, frames: 60 * 8, width: 600, height: 800)
        XCTAssertNotNil(rerun.text)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(result.frames, 300, accuracy: 2)
        XCTAssertEqual(result.framesPerSecond, 60, accuracy: 0.5)
        XCTAssertEqual(result.width, 600)
        XCTAssertEqual(result.height, 800)
    }

    @MainActor func testClockHoldsWhileStopped() {
        var clock = PlayerClock()
        clock.start(now: 10)
        clock.stop(now: 12)
        XCTAssertEqual(clock.time(now: 100), 2)
        clock.start(now: 100)
        XCTAssertEqual(clock.time(now: 101.5), 3.5)
    }

    /// Compiles the bundled look once and draws one Classic frame offscreen.
    @MainActor func testDrawsAClassicFrame() throws {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
            throw XCTSkip("No Metal device here.")
        }
        let demo = try PlayerDemo.load(bundle: bundle)
        let pipeline = try MetalLookPipeline.compile(source: demo.source, device: device,
                                                     pixelFormat: PlayerViewController.pixelFormat)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        let frame = playback.frame(at: 1)
        let side = 64
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: PlayerViewController.pixelFormat,
                                                                  width: side, height: side, mipmapped: false)
        descriptor.usage = [.renderTarget]
        descriptor.storageMode = .shared
        let target = try XCTUnwrap(device.makeTexture(descriptor: descriptor))
        let commands = try XCTUnwrap(queue.makeCommandBuffer())
        try MetalLookPipeline.encode(pipeline: pipeline, target: target, commands: commands, time: 1, seconds: 1,
                                     dials: MetalSource.pack(values: frame.values, specs: demo.look.dials))
        commands.commit()
        commands.waitUntilCompleted()
        XCTAssertNil(commands.error)

        var bytes = [UInt8](repeating: 0, count: side * side * 4)
        target.getBytes(&bytes, bytesPerRow: side * 4, from: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0)
        var lit = 0
        for pixel in stride(from: 0, to: bytes.count, by: 4) where bytes[pixel] > 8 || bytes[pixel + 1] > 8 || bytes[pixel + 2] > 8 {
            lit += 1
        }
        XCTAssertGreaterThan(lit, side * side / 10, "Most of a Currents frame should be lit, not black.")
    }
}

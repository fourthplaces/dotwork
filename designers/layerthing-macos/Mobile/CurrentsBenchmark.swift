import Metal
import QuartzCore
import UIKit

// A frame-pacing benchmark for the Currents player: 1 s of warm-up, then 5 s of frames the player
// actually drew, timed on the monotonic media clock (`CACurrentMediaTime`). It reports what it can
// measure honestly: how often frames were drawn, the spread of the intervals between them, the drawable
// size, and (when Metal reports it for nearly every frame) GPU execution time per command buffer. It
// does not measure display or touch latency.
//
// Use, from the player's view controller:
//
//     let benchmark = CurrentsBenchmark()
//     benchmark.onCancel = { [weak controls] text in controls?.showBenchmark(text) }
//     // Run benchmark tapped:
//     controls.showBenchmark(benchmark.start(), running: true)
//     // In draw(in:), only when a drawable was obtained, before commit:
//     benchmark.trackGPU(commandBuffer)          // optional
//     commandBuffer.present(drawable); commandBuffer.commit()
//     if let text = benchmark.frame(width: Int(view.drawableSize.width), height: Int(view.drawableSize.height)) {
//         controls.showBenchmark(text)
//     }
//
// Runs end three ways, each reported once: `frame` returns the result (or a cancellation it detected:
// a resize or a stall); `onCancel` gets cancellations from outside the draw loop (the app going
// inactive, no frames for 2 s); and `cancel(_:)` returns its own message. A cancelled run keeps no
// samples, and every start begins from nothing, so runs are repeatable.

/// Measures drawn-frame pacing for the Currents player. Main thread only.
@MainActor
final class CurrentsBenchmark: NSObject {
    /// A finished run's numbers. Times are seconds unless the name says otherwise.
    struct Result: Sendable {
        var frames: Int
        var sampleSeconds: Double
        var framesPerSecond: Double
        var medianIntervalMs: Double
        var p95IntervalMs: Double
        var worstIntervalMs: Double
        var width: Int
        var height: Int
        /// Nil when Metal didn't report a GPU time for at least 80 % of the sampled frames.
        var gpuMedianMs: Double?
        var gpuP95Ms: Double?
        var gpuSamples: Int
        var displayMaxFPS: Int?

        /// Lines for the controls panel; every number carries its unit.
        var summary: String {
            var lines = [
                "Drawn: \(frames) frames in \(fixed(sampleSeconds, 2)) s = \(fixed(framesPerSecond, 1)) fps"
                    + (displayMaxFPS.map { " (display max \($0) Hz)" } ?? ""),
                "Frame interval: median \(fixed(medianIntervalMs, 2)) ms, p95 \(fixed(p95IntervalMs, 2)) ms, worst \(fixed(worstIntervalMs, 2)) ms",
                "Drawable: \(width) × \(height) px",
            ]
            if let gpuMedianMs, let gpuP95Ms {
                lines.append("GPU per frame: median \(fixed(gpuMedianMs, 2)) ms, p95 \(fixed(gpuP95Ms, 2)) ms (\(gpuSamples) buffers)")
            } else if gpuSamples > 0 {
                lines.append("GPU per frame: not reported for enough frames (\(gpuSamples) of \(frames))")
            }
            return lines.joined(separator: "\n")
        }
    }

    static let warmupSeconds: Double = 1
    static let sampleSeconds: Double = 5
    /// A gap this long between drawn frames means drawing paused (a hidden view, a stopped loop), not a slow frame.
    static let stallSeconds: Double = 1
    /// With no frame at all for this long, the watchdog cancels the run.
    static let watchdogSeconds: Double = 2

    /// Cancellations that happen outside `frame(...)`: the app leaving the foreground, or no frames.
    var onCancel: ((String) -> Void)?
    /// The last finished run, for logs or tests.
    private(set) var lastResult: Result?

    private enum Phase: Equatable {
        case idle
        case warmup(start: CFTimeInterval?)
        case sampling(start: CFTimeInterval)
    }

    private var phase: Phase = .idle
    /// Bumped by every start, cancel and finish, so a late GPU report from an old run is dropped.
    private var generation = 0
    private var lastTimestamp: CFTimeInterval?
    private var lastFrameWallClock: CFTimeInterval = 0
    private var width = 0
    private var height = 0
    private var intervals: [Double] = []
    private var gpuTimes: [Double] = []
    private var displayMaxFPS: Int?
    private var watchdog: Timer?

    override init() {
        super.init()
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(appLeftForeground(_:)),
                           name: UIApplication.willResignActiveNotification, object: nil)
        center.addObserver(self, selector: #selector(appLeftForeground(_:)),
                           name: UIApplication.didEnterBackgroundNotification, object: nil)
    }

    var isRunning: Bool { phase != .idle }

    /// Where a running benchmark is, for progress text; nil when idle.
    var progress: String? {
        switch phase {
        case .idle: return nil
        case .warmup: return "Warming up (1 s)…"
        case .sampling(let start):
            let elapsed = max(0, (lastTimestamp ?? start) - start)
            return "Sampling \(fixed(min(elapsed, Self.sampleSeconds), 1)) of \(fixed(Self.sampleSeconds, 0)) s…"
        }
    }

    /// Starts a fresh run, dropping any run in progress. Pass the screen's `maximumFramesPerSecond` to
    /// print it beside the result. Returns text to show while it runs. The player must be drawing
    /// continuously: a look that draws on demand gives no frames to time, and the watchdog cancels.
    @discardableResult
    func start(displayMaxFPS: Int? = nil) -> String {
        reset()
        phase = .warmup(start: nil)
        self.displayMaxFPS = displayMaxFPS
        lastFrameWallClock = CACurrentMediaTime()
        let timer = Timer(timeInterval: 0.5, repeats: true) { [weak self] timer in
            // Only the MainActor-isolated (and so Sendable) benchmark crosses into the isolated
            // closure; the non-Sendable Timer stays out here.
            guard let benchmark = self else { timer.invalidate(); return }
            MainActor.assumeIsolated {
                benchmark.checkWatchdog()
            }
        }
        // Common modes, so it still fires while a scroll view is tracking.
        RunLoop.main.add(timer, forMode: .common)
        watchdog = timer
        return "Measuring: 1 s warm-up, then 5 s of drawn frames…"
    }

    /// Call once per frame actually drawn (a drawable was obtained, encoded and committed), with the
    /// drawable's size in pixels. `timestamp` must be on the `CACurrentMediaTime` clock; the default is now.
    /// Returns the result text when the run ends here (finished, or cancelled by a resize or stall),
    /// otherwise nil. Does nothing when idle.
    func frame(at timestamp: CFTimeInterval = CACurrentMediaTime(), width: Int, height: Int) -> String? {
        guard isRunning else { return nil }
        lastFrameWallClock = CACurrentMediaTime()
        guard width > 0, height > 0, timestamp.isFinite else { return nil }
        // A repeated or out-of-order timestamp isn't a new frame.
        if let last = lastTimestamp, timestamp <= last { return nil }
        let gap = lastTimestamp.map { timestamp - $0 } ?? 0
        let resized = width != self.width || height != self.height

        switch phase {
        case .idle:
            return nil

        case .warmup(let start):
            lastTimestamp = timestamp
            // The warm-up restarts on its first frame, a resize, or a pause; none of it is counted anyway.
            guard let start, !resized, gap <= Self.stallSeconds else {
                self.width = width
                self.height = height
                phase = .warmup(start: timestamp)
                return nil
            }
            if timestamp - start >= Self.warmupSeconds {
                phase = .sampling(start: timestamp)
                intervals.removeAll(keepingCapacity: true)
                gpuTimes.removeAll(keepingCapacity: true)
            }
            return nil

        case .sampling(let start):
            if resized {
                return cancel("drawable resized from \(self.width) × \(self.height) px to \(width) × \(height) px")
            }
            if gap > Self.stallSeconds {
                return cancel("drawing paused for \(fixed(gap * 1000, 0)) ms")
            }
            intervals.append(gap)
            lastTimestamp = timestamp
            if timestamp - start >= Self.sampleSeconds {
                return finish(sampleSeconds: timestamp - start)
            }
            return nil
        }
    }

    /// Optional: records the GPU execution time of a frame's command buffer. Call before `commit()`.
    /// Only buffers committed while sampling count, only those that complete without error and report
    /// a sane start and end, and only from this run.
    func trackGPU(_ commandBuffer: MTLCommandBuffer) {
        guard case .sampling = phase else { return }
        commandBuffer.addCompletedHandler(Self.gpuHandler(for: self, generation: generation))
    }

    /// Built outside the main actor: Metal calls it on its own thread, and a closure formed in a
    /// main-actor method would be main-actor isolated and trap there.
    nonisolated private static func gpuHandler(for benchmark: CurrentsBenchmark,
                                                generation: Int) -> @Sendable (MTLCommandBuffer) -> Void {
        { [weak benchmark] buffer in
            guard buffer.status == .completed else { return }
            let start = buffer.gpuStartTime, end = buffer.gpuEndTime
            guard start > 0, end > start, end - start < 1 else { return }
            let seconds = end - start
            Task { @MainActor [weak benchmark] in
                benchmark?.recordGPU(seconds, generation: generation)
            }
        }
    }

    /// Stops a run without a result. Returns "Benchmark cancelled: <reason>." if one was running.
    @discardableResult
    func cancel(_ reason: String) -> String? {
        guard isRunning else { return nil }
        reset()
        return "Benchmark cancelled: \(reason). Nothing was recorded; run it again."
    }

    // MARK: Private

    private func reset() {
        generation += 1
        phase = .idle
        lastTimestamp = nil
        width = 0
        height = 0
        intervals.removeAll(keepingCapacity: true)
        gpuTimes.removeAll(keepingCapacity: true)
        watchdog?.invalidate()
        watchdog = nil
    }

    private func finish(sampleSeconds: Double) -> String {
        let sorted = intervals.sorted()
        let gpuSorted = gpuTimes.sorted()
        let gpuReliable = !gpuSorted.isEmpty && Double(gpuSorted.count) >= 0.8 * Double(sorted.count)
        let result = Result(
            frames: sorted.count,
            sampleSeconds: sampleSeconds,
            framesPerSecond: Double(sorted.count) / sampleSeconds,
            medianIntervalMs: median(sorted) * 1000,
            p95IntervalMs: percentile(sorted, 0.95) * 1000,
            worstIntervalMs: (sorted.last ?? 0) * 1000,
            width: width,
            height: height,
            gpuMedianMs: gpuReliable ? median(gpuSorted) * 1000 : nil,
            gpuP95Ms: gpuReliable ? percentile(gpuSorted, 0.95) * 1000 : nil,
            gpuSamples: gpuSorted.count,
            displayMaxFPS: displayMaxFPS)
        lastResult = result
        reset()
        return result.summary
    }

    private func recordGPU(_ seconds: Double, generation: Int) {
        guard generation == self.generation, case .sampling = phase else { return }
        gpuTimes.append(seconds)
    }

    private func checkWatchdog() {
        guard isRunning else { return }
        let silent = CACurrentMediaTime() - lastFrameWallClock
        guard silent >= Self.watchdogSeconds else { return }
        if let text = cancel("no frames were drawn for \(fixed(Self.watchdogSeconds, 0)) s (is the view drawing continuously?)") {
            onCancel?(text)
        }
    }

    @objc private func appLeftForeground(_ note: Notification) {
        if let text = cancel("the app left the foreground") {
            onCancel?(text)
        }
    }
}

// MARK: - Statistics

/// Middle value of a sorted list (mean of the middle two when even); 0 when empty.
private func median(_ sorted: [Double]) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let mid = sorted.count / 2
    return sorted.count.isMultiple(of: 2) ? (sorted[mid - 1] + sorted[mid]) / 2 : sorted[mid]
}

/// Nearest-rank percentile of a sorted list; 0 when empty.
private func percentile(_ sorted: [Double], _ p: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let rank = Int((p * Double(sorted.count)).rounded(.up))
    return sorted[min(sorted.count - 1, max(0, rank - 1))]
}

private func fixed(_ value: Double, _ places: Int) -> String {
    String(format: "%.\(places)f", value)
}

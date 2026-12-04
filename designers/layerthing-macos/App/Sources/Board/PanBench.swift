#if DEBUG
import AppKit

/// Debug-only pan and zoom sweep, to measure the board with many live canvases.
/// Launch with `--args -LTPanBench YES` (optionally `-LTPanBenchOut /path.txt`). After the board settles
/// it sweeps the viewport for a few seconds on a display link, then writes frame intervals and the
/// main-thread cost of each step to the output file and zooms to fit. A headless run's window is on no
/// screen, so no display link fires there; it steps on a 60 Hz timer instead. Each step's cost includes
/// committing the layer tree, so it counts what the board asks of Core Animation too.
final class PanBench: NSObject {
    private weak var controller: BoardViewController?
    private var link: CADisplayLink?
    private var timer: Timer?
    private var start: CFTimeInterval = 0
    private var last: CFTimeInterval = 0
    private var intervals: [Double] = []
    private var costs: [Double] = []
    private var activeCounts: [Int] = []
    private var liveWebCounts: [Int] = []
    private let duration: CFTimeInterval = 5
    private var origin = CGPoint.zero
    private var baseZoom: CGFloat = 0.3

    static func startIfAsked(_ controller: BoardViewController) {
        guard UserDefaults.standard.bool(forKey: "LTPanBench") else { return }
        let bench = PanBench()
        bench.controller = controller
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(6))
            bench.begin()
        }
    }

    private func begin() {
        guard let board = controller?.boardView else { return }
        origin = board.center
        baseZoom = board.zoom
        if AppDelegate.headless || board.window?.screen == nil {
            // The timer keeps the bench alive until `finish` invalidates it, as a display link does.
            let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { _ in
                MainActor.assumeIsolated { self.step() }
            }
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer
            return
        }
        let link = board.displayLink(target: self, selector: #selector(step))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    @objc private func step() {
        guard let controller else { return }
        let board = controller.boardView
        let now = CACurrentMediaTime()
        if start == 0 { start = now } else { intervals.append(now - last) }
        last = now
        let t = now - start
        let work = CACurrentMediaTime()
        // A wide loop around where the board started, zooming in and out as it goes.
        let r: CGFloat = 1400
        let center = CGPoint(x: origin.x + r * cos(t * 1.3) - r, y: origin.y + r * 0.6 * sin(t * 1.3))
        let zoom = baseZoom * (1 + 0.6 * sin(t * 0.9))
        board.setViewport(center: center, zoom: zoom)
        CATransaction.flush()
        costs.append(CACurrentMediaTime() - work)
        activeCounts.append(controller.awakeCount)
        liveWebCounts.append(controller.liveWebCount)
        if t >= duration { finish() }
    }

    private func finish() {
        let byTimer = timer != nil
        link?.invalidate()
        link = nil
        timer?.invalidate()
        timer = nil
        guard let controller else { return }
        let window = controller.view.window
        let expected = 1.0 / Double(window?.screen?.maximumFramesPerSecond ?? 60)
        let sortedCosts = costs.sorted()
        let late = intervals.filter { $0 > expected * 1.5 }.count
        func ms(_ x: Double) -> String { String(format: "%.2f ms", x * 1000) }
        var out = "canvases \(controller.model.canvases.count), awake min \(activeCounts.min() ?? 0) max \(activeCounts.max() ?? 0), live web views min \(liveWebCounts.min() ?? 0) max \(liveWebCounts.max() ?? 0)\n"
        out += "window visible (not occluded): \(window?.occlusionState.contains(.visible) ?? false), stepped by \(byTimer ? "timer" : "display link")\n"
        out += "display \(Int(1 / expected)) Hz, steps \(costs.count) in \(String(format: "%.2f", duration)) s\n"
        out += "frame interval avg \(ms(intervals.reduce(0, +) / Double(max(1, intervals.count)))) max \(ms(intervals.max() ?? 0)), late (>1.5 frames) \(late)\n"
        out += "main-thread step cost median \(ms(sortedCosts[sortedCosts.count / 2])) p95 \(ms(sortedCosts[Int(Double(sortedCosts.count) * 0.95)])) max \(ms(sortedCosts.last ?? 0))\n"
        let path = UserDefaults.standard.string(forKey: "LTPanBenchOut") ?? "/tmp/layerthing-panbench.txt"
        controller.zoomToFit()
        // Each Metal canvas renders once at full size (a headless window never draws), for its GPU time.
        Task { @MainActor in
            for canvas in controller.model.canvases where canvas.host is MetalCanvasHost {
                _ = try? await canvas.host?.snapshot()
            }
            let times = controller.gpuFrameTimes.values.sorted()
            if !times.isEmpty {
                out += "GPU frame time, full size, \(times.count) Metal canvases: median \(ms(times[times.count / 2])) max \(ms(times.last ?? 0))\n"
            }
            try? out.write(toFile: path, atomically: true, encoding: .utf8)
        }
    }
}
#endif

import Foundation
import LayerThingEngine

extension CanvasModel {
    /// What draws the canvas, in words: "Web Page" for a plain address, else the output kind.
    var kindName: String {
        if spec.url != nil { return "Web Page" }
        switch output?.kind ?? spec.output {
        case .web?: return "Web"
        case .metal?: return "Metal"
        case .webgl2?: return "WebGL 2"
        case .webgpu?: return "WebGPU"
        case .react?: return "React"
        case nil: return "Look"
        }
    }

    /// Width × height in canvas pixels.
    var sizeText: String {
        "\(Self.number(spec.width)) × \(Self.number(spec.height))"
    }

    /// The size preset this canvas is exactly the size of, if any.
    var presetName: String? {
        SizePreset.all.first { $0.width == spec.width && $0.height == spec.height }?.label
    }

    /// The line under a canvas's name: its kind and size.
    var summaryText: String {
        "\(kindName) · \(sizeText)"
    }

    /// Canvas ▸ Reload: load again from disk with the clock restarted, so load animations play. Log lines from
    /// before no longer count against it.
    ///
    /// A look canvas reads look.json first, exactly once, without the host hearing `lookDidReload`; the host
    /// then reloads once, with the look as it is now. If look.json can't be read the canvas fails and the host
    /// keeps what it shows. If the new look.json changes what kind of host the canvas needs (its output kind,
    /// or whether it has one), the board item makes a new host, so the old one isn't reloaded. A canvas with
    /// no host (on another page) restarts its clock and loads when its page shows.
    func requestReload() {
        startStretch()
        let kindBefore = hostKindKey
        if spec.url == nil, lookFolder != nil {
            do {
                try reloadLook(notifyHost: false)
            } catch {
                status = .failed(LookProblem.unreadable(lookFolder, error))
                return
            }
        }
        if look != nil, case .failure(let problem) = hostKind {
            // No host can show it (the output it names is gone); the board item drops any it had.
            status = .failed(problem.message)
            return
        }
        if let host, hostKindKey == kindBefore {
            // Loading until the host says how it went, so `wait` waits for the new load, not the old one.
            status = .loading
            host.reload(restartClock: true)
            return
        }
        stopClock()
        if host != nil {
            // The board item is about to replace the host with one of the new kind, which reports the load
            // and starts the clock once ready.
            status = .loading
        } else {
            // Nothing shows it now. A failure from before (an unreadable look.json, a missing output) no
            // longer holds; it loads when its page shows.
            if status.isFailure { status = .loading }
            startClock()
        }
    }

    /// What `CanvasItem` keys its host on, besides the folder and address: a change means a new host.
    private var hostKindKey: String { String(describing: hostKind) }
}

extension CanvasModel.Status {
    var isFailure: Bool {
        if case .failed = self { return true }
        return false
    }
}

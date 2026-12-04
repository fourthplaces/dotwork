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
    /// before no longer count against it. A look that couldn't be read is read again first.
    func requestReload() {
        startStretch()
        if spec.url == nil, look == nil, lookFolder != nil {
            do {
                try reloadLook()
            } catch {
                status = .failed(LookProblem.unreadable(lookFolder, error))
                return
            }
        }
        if let host {
            // Loading until the host says how it went, so `wait` waits for the new load, not the old one.
            status = .loading
            host.reload(restartClock: true)
        } else {
            stopClock()
            startClock()
        }
    }
}

extension CanvasModel.Status {
    var isFailure: Bool {
        if case .failed = self { return true }
        return false
    }
}

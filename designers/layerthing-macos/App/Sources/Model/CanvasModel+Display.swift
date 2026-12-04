import Foundation
import LayerThingEngine

/// How a canvas names itself in captions, menus and the panel. One formatter, so they all agree.
extension CanvasModel {
    /// "Web", "Metal" or "Web Page".
    var kindName: String {
        if spec.url != nil { return "Web Page" }
        return (output?.kind ?? spec.output) == .metal ? "Metal" : "Web"
    }

    /// "1080 × 1350", in pixels.
    var sizeText: String { "\(Int(pixelSize.width)) × \(Int(pixelSize.height))" }

    /// "Portrait 4:5" when the size is one of the presets.
    var presetName: String? {
        SizePreset.all.first { $0.width == pixelSize.width && $0.height == pixelSize.height }?.label
    }

    /// "Metal · 1080 × 1350".
    var summaryText: String { "\(kindName) · \(sizeText)" }

    /// Same as Canvas ▸ Reload: read look.json and graph.json again, then reload the page or rebuild
    /// the shader. The canvas clock restarts, so load animations play.
    /// A new stretch of log lines starts here, so errors from before the reload stop counting.
    func requestReload() {
        beginLoad()
        reloading = true
        defer { reloading = false }
        if lookFolder != nil {
            do {
                try reloadLook()
            } catch {
                status = .failed("look.json: \(BoardModel.describe(error))")
                return
            }
            reloadGraph()
        }
        host?.reload()
    }
}

extension CanvasModel.Status {
    var isFailure: Bool { if case .failed = self { true } else { false } }
}

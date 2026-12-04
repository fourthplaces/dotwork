import AppKit
import LayerThingEngine

/// A renderer for one canvas: a web page or a Metal shader. The board places `view` at the canvas's
/// board position; the host keeps it at the canvas's size and draws into it.
@MainActor
protocol CanvasHosting: AnyObject {
    /// Sized to the canvas: one point per canvas pixel.
    var view: NSView { get }
    /// False while the canvas is fully off screen. Inactive hosts don't draw.
    var isActive: Bool { get set }
    /// Load again from disk: the page, or the shader source. `restartClock` restarts the canvas clock so
    /// load animations play (Canvas ▸ Reload); live reloads after a file change keep the states where they are.
    func reload(restartClock: Bool)
    /// Some rendered values changed (`CanvasModel.renderedValues`: the dials with states applied).
    /// Push them to the renderer. While a state transition runs this comes once per display frame.
    func dialsDidChange(_ ids: [String])
    /// The canvas took a trigger input (from the page, the Dials pane or `inputs.trigger`), after its
    /// values were pushed. Comes once per trigger, whether or not a state answered it.
    func triggerDidFire(_ input: String)
    /// look.json was read again. `changed` are dial ids whose values moved.
    func lookDidReload(changed: [String])
    /// Files in the look folder changed, as paths relative to it.
    func filesDidChange(_ paths: Set<String>)
    /// The canvas's pixel size changed.
    func sizeDidChange()
    /// The canvas's own pixels at its full size, independent of the board's zoom.
    func snapshot() async throws -> CGImage
    /// A small picture of the canvas, `maxSide` pixels on its long side, for the canvas list.
    func thumbnail(maxSide: CGFloat) async throws -> CGImage
    /// Stop all work. The host is not used again.
    func tearDown()

    // MARK: Freezing (docs/SCOPE.md: off-screen and small canvases freeze to a snapshot)

    /// The host let go of what makes it live (a web page's web view, a Metal canvas's full-size
    /// texture) and shows its last picture. Status, dials and the canvas clock carry on in the model.
    var isFrozen: Bool { get }
    /// Take a picture of what shows now, then let go of the live renderer. A `thaw()` while the picture
    /// is being taken wins: the host stays live.
    func freeze() async
    /// Become live again. A web page loads again with the current values, as after a live reload: the
    /// canvas clock keeps running and states show where they are now. The picture stays over the page
    /// until the page shows its first frame.
    func thaw()
    /// Called when something the canvas shows changed while it was frozen, so its picture is out of date.
    var onStale: (() -> Void)? { get set }
    /// Called when the live renderer shows a frame (a web page's `ready` or `frame`).
    var onFrame: (() -> Void)? { get set }

    /// Device pixels per canvas pixel on screen (zoom × backing scale). Metal sizes its drawable to it.
    func setDisplayScale(_ scale: CGFloat)
    /// GPU seconds of the latest frame drawn, nil for web canvases and before the first draw.
    var gpuFrameTime: Double? { get }
}

extension CanvasHosting {
    /// Canvas ▸ Reload: from disk, with the clock restarted.
    func reload() { reload(restartClock: true) }
    /// Metal reads the time since the last input from the model; only web pages need telling.
    func triggerDidFire(_ input: String) {}
    func setDisplayScale(_ scale: CGFloat) {}
    var gpuFrameTime: Double? { nil }
}

extension CanvasModel {
    var pixelSize: CGSize { CGSize(width: max(1, spec.width.rounded()), height: max(1, spec.height.rounded())) }

    /// What kind of host shows this canvas, or a reason it can't be shown.
    var hostKind: Result<OutputKind, CommandError> {
        if spec.url != nil { return .success(.web) }
        guard let look else { return .failure(CommandError("No look")) }
        guard let output else {
            let kinds = look.outputs.map(\.kind.rawValue).joined(separator: ", ")
            return .failure(CommandError("\(look.name) has no \(spec.output?.rawValue ?? "") output. Outputs: \(kinds)"))
        }
        return .success(output.kind == .metal ? .metal : output.kind)
    }
}

/// One wording for a look.json that can't be read, wherever it shows.
enum LookProblem {
    static func unreadable(_ folder: URL?, _ error: any Error) -> String {
        "Can't read \(folder.map { $0.appendingPathComponent(LookFile.lookName).path } ?? LookFile.lookName): \(BoardModel.describe(error))"
    }

    /// The look folder is gone: moved, renamed or deleted.
    static func folderGone(_ folder: URL) -> String {
        "The look folder \(folder.path) was moved or deleted. Put it back, or close this canvas and add the look from its new place."
    }
}

/// The spice drawer and the bridge script. Development builds read both from the source tree they were
/// built from (`LTSourceRoot`) while it exists, so edits show without a rebuild; otherwise the bundle's copy.
enum AppResources {
    static var spices: URL? {
        (sourceRoot ?? Bundle.main.resourceURL)?.appendingPathComponent("Spices", isDirectory: true)
    }
    static var bridge: URL? {
        (sourceRoot ?? Bundle.main.resourceURL)?.appendingPathComponent("Bridge/layerthing.js")
    }

    /// The source tree, in development builds only.
    static let sourceRoot: URL? = {
        #if DEBUG
        sourceTree(at: Bundle.main.object(forInfoDictionaryKey: "LTSourceRoot") as? String)
        #else
        nil
        #endif
    }()

    /// The folder at `path` when it holds both `Spices/` and `Bridge/layerthing.js`, else nil.
    static func sourceTree(at path: String?) -> URL? {
        guard let path, !path.isEmpty else { return nil }
        let root = URL(fileURLWithPath: path, isDirectory: true)
        var isFolder: ObjCBool = false
        let fm = FileManager.default
        guard fm.fileExists(atPath: root.appendingPathComponent("Spices").path, isDirectory: &isFolder), isFolder.boolValue,
              fm.fileExists(atPath: root.appendingPathComponent("Bridge/layerthing.js").path) else { return nil }
        return root
    }
}

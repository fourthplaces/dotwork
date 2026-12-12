import CoreGraphics
import Foundation

/// Host-owned canvas input passed into native stage surfaces (`PcSwiftUIStageView`,
/// `DotworkWebStageView`). Surfaces read the current tool/selection and only *emit* committed
/// intents through `send`; they never apply tool or selection policy themselves.
public struct NativeCanvasInput {
    /// Effective tool: `"select"`, `"hand"`, `"box"` or `"text"`.
    public var tool: String
    /// Committed stage pan (consumed by the HTML surface; native SwiftUI pan is applied by the host).
    public var pan: CGPoint
    /// Selected virtIds (dragging a selected node moves it; any other drag marquees).
    public var selectedIds: [String]
    /// Preview mode: editing gestures are disabled and events pass through to content.
    public var interact: Bool
    public var send: @MainActor (NativeCanvasAction) -> Void
    /// Shared CSS scrub controller; stages attach as preview hosts.
    public var cssScrub: NativeCssScrub?
    /// Settled world-space content bounds (HTML surface: after load / resize, never per frame). Used by Fit.
    public var onContentBounds: (@MainActor (CGRect) -> Void)?

    public init(
        tool: String = "select",
        pan: CGPoint = .zero,
        selectedIds: [String] = [],
        interact: Bool = false,
        send: @escaping @MainActor (NativeCanvasAction) -> Void = { _ in },
        cssScrub: NativeCssScrub? = nil,
        onContentBounds: (@MainActor (CGRect) -> Void)? = nil
    ) {
        self.tool = tool
        self.pan = pan
        self.selectedIds = selectedIds
        self.interact = interact
        self.send = send
        self.cssScrub = cssScrub
        self.onContentBounds = onContentBounds
    }

    /// Validated content bounds: finite, positive size, within ±1e6.
    public static func validContentBounds(_ rect: CGRect) -> CGRect? {
        let values = [rect.minX, rect.minY, rect.width, rect.height]
        guard values.allSatisfy({ $0.isFinite && abs($0) <= 1_000_000 }), rect.width > 0, rect.height > 0 else { return nil }
        return rect
    }

    /// Sends `action` only if it passes `NativeCanvasAction.validated()`.
    @MainActor
    public func emit(_ action: NativeCanvasAction) {
        if let valid = action.validated() { send(valid) }
    }
}

/// Committed canvas intents. All IDs are virtIds (not source IDs). `move.position` is
/// `"before"`, `"after"` or `"inside"` relative to `target`.
public enum NativeCanvasAction: Equatable, Sendable {
    case viewport(zoom: Double, pan: CGPoint)
    case marquee(ids: [String], additive: Bool)
    case insert(parent: String?, tool: String, size: CGSize)
    case resize(id: String, size: CGSize)
    case move(id: String, target: String, position: String)
    case setText(id: String, value: String)

    /// Tool kinds that may be inserted (`DesignerWorkspaceTool.box` / `.text`).
    public static let insertTools: Set<String> = [DesignerWorkspaceTool.box.rawValue, DesignerWorkspaceTool.text.rawValue]

    /// Size used when an insert tool is clicked rather than dragged.
    public static func defaultInsertSize(tool: String) -> CGSize {
        tool == "text" ? CGSize(width: 120, height: 24) : CGSize(width: 100, height: 100)
    }

    /// Bounds-checked copy: zoom within `DesignerWorkspaceConstants` stage bounds, insert tool in
    /// `insertTools`, finite bounded geometry, non-empty bounded IDs, known move positions.
    /// Click-sized inserts (< 4pt) get the tool's default size. Returns `nil` if malformed.
    public func validated() -> NativeCanvasAction? {
        switch self {
        case let .viewport(zoom, pan):
            guard zoom.isFinite, Self.isFinite(pan.x), Self.isFinite(pan.y),
                  (DesignerWorkspaceConstants.minStageZoom...DesignerWorkspaceConstants.maxStageZoom).contains(zoom)
            else { return nil }
            return self
        case let .marquee(ids, _):
            return ids.count <= 10_000 && ids.allSatisfy(Self.isValidId) ? self : nil
        case let .insert(parent, tool, size):
            guard parent.map(Self.isValidId) ?? true, Self.insertTools.contains(tool),
                  Self.isFinite(size.width), Self.isFinite(size.height) else { return nil }
            let clicked = abs(size.width) < 4 && abs(size.height) < 4
            let resolved = clicked
                ? Self.defaultInsertSize(tool: tool)
                : CGSize(width: max(1, abs(size.width)), height: max(1, abs(size.height)))
            return .insert(parent: parent, tool: tool, size: resolved)
        case let .resize(id, size):
            guard Self.isValidId(id), Self.isFinite(size.width), Self.isFinite(size.height) else { return nil }
            return .resize(id: id, size: CGSize(width: max(1, size.width), height: max(1, size.height)))
        case let .move(id, target, position):
            guard Self.isValidId(id), Self.isValidId(target), id != target,
                  ["before", "after", "inside"].contains(position) else { return nil }
            return self
        case let .setText(id, value):
            return Self.isValidId(id) && value.utf8.count <= 100_000 ? self : nil
        }
    }

    private static func isValidId(_ id: String) -> Bool { !id.isEmpty && id.utf8.count <= 512 }
    private static func isFinite(_ v: CGFloat) -> Bool { v.isFinite && abs(v) <= 1_000_000 }
}

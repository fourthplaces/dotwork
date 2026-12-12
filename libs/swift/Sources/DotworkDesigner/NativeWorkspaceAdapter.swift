import CoreGraphics
import Foundation

/// Pure host <-> Rust workspace (`workspace.rs`) wire mapping. No decisions live here beyond
/// translating host models and server event names into `DesignerWorkspaceEvent` vocabulary.
public enum NativeWorkspaceAdapter {
    public static func wireFiles(_ files: [PcFileEntry]) -> [DesignerWorkspacePcFile] {
        files.map { DesignerWorkspacePcFile(path: PcPath.normalize($0.path), label: $0.label, target: $0.target) }
    }

    public static func wireTab(_ tab: LeftSidebarTab) -> DesignerWorkspaceLeftTab {
        tab == .files ? .files : .layers
    }

    public static func hostTab(_ tab: DesignerWorkspaceLeftTab) -> LeftSidebarTab {
        tab == .files ? .files : .layers
    }

    /// Web Studio `liveSignalTopicsForEvent` (`pc` topic) mapped onto Rust invalidation reasons.
    /// `nil` = ignore (streaming `pc_updated` previews, unrelated topics).
    public static func invalidationReason(for event: DotworkServerEvent) -> DesignerWorkspaceInvalidationReason? {
        switch event.type {
        case "pc_updated":
            return event.streaming ? nil : .pcUpdated
        case "reconcile_committed": return .reconcileCommitted
        case "reconcile_reverted": return .reconcileReverted
        case "undo": return .undo
        case "redo": return .redo
        case "command", "command_applied": return .commandApplied
        // Full resync: session (re)open, history restore, synthesized styles, socket ready / lag.
        case "session_opened", "session_restored", "project_restored", "style_synthesized", "ready", "lagged":
            return .pcUpdated
        default:
            return nil
        }
    }

    /// Canvas-insert size styles for `target` (`px` on HTML, unitless points natively).
    public static func sizeStyles(_ size: CGSize, target: String) -> [NativePcStyleAssignment] {
        let native = NativePcTargetPrimitives.normalizedTarget(target) != "html"
        func len(_ v: CGFloat) -> PcExpr {
            let d = Double(v).rounded()
            return native ? .number(d) : .px(d)
        }
        return [
            NativePcStyleAssignment(property: "width", value: len(size.width)),
            NativePcStyleAssignment(property: "height", value: len(size.height)),
        ]
    }

    /// `NodeRef` as a JSON object for raw Rust selection events.
    static func jsonObject(_ ref: NodeRef) -> Any {
        guard let data = try? JSONEncoder().encode(ref),
              let obj = try? JSONSerialization.jsonObject(with: data) else { return NSNull() }
        return obj
    }
}

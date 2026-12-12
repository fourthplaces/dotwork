import CoreGraphics
import Foundation
import SwiftUI

/// High-frequency 120Hz out-of-band selection overlay channel so moving Brushwork entities
/// update the selection bounding box without invalidating Inspector/Layers/QuickFind SwiftUI views.
@MainActor
public final class NativeStageOverlayTelemetry: ObservableObject {
    @Published public private(set) var overlay: BrushworkAuthoringAdapter.SelectionOverlay?
    @Published public private(set) var fps: Double = 0

    public init() {}

    public func publish(overlay nextOverlay: BrushworkAuthoringAdapter.SelectionOverlay?, fps nextFps: Double) {
        if overlay != nextOverlay {
            overlay = nextOverlay
        }
        if abs(fps - nextFps) >= 1.0 {
            fps = nextFps
        }
    }
}

/// Strict Side-Effect Engine owning both the native Metal surface adapter and the live `dotwork-server` client.
@MainActor
final class NativeStudioSideEffectEngine {
    let adapter: BrushworkAuthoringAdapter
    private let overlayTelemetry: NativeStageOverlayTelemetry
    private var sessionClient: DotworkSessionClient?
    private var asyncTasks: [Task<Void, Never>] = []

    init(adapter: BrushworkAuthoringAdapter, overlayTelemetry: NativeStageOverlayTelemetry) {
        self.adapter = adapter
        self.overlayTelemetry = overlayTelemetry
    }

    deinit {
        sessionClient?.disconnect()
        for t in asyncTasks { t.cancel() }
    }

    func execute(
        _ effect: NativeStudioEffect,
        selection: SelectionState,
        emit: @escaping @MainActor (NativeStudioEvent) -> Void
    ) {
        switch effect {
        case .hitTestStage(let point, let additive):
            let hitRef = adapter.hitTest(at: point)
            emit(.stageHitResolved(ref: hitRef, additive: additive))

        case .syncSelectionOverlay:
            let ov = adapter.selectionOverlay(for: selection)
            overlayTelemetry.publish(overlay: ov, fps: overlayTelemetry.fps)

        case .applyEditSessionEffect(let editEffect):
            adapter.applyEditSessionEffect(editEffect)

        case .resetEntityHostOverrides(let entityId):
            adapter.resetEntityOverrides(entityId: entityId)

        case .openServerSession(let serverURL, let projectPath):
            sessionClient?.disconnect()
            let client = DotworkSessionClient(serverBaseURL: serverURL)
            sessionClient = client
            let t = Task { @MainActor in
                do {
                    let handle = try await client.openSession(projectPath: projectPath)
                    emit(.serverConnected(handle))
                    client.connectWebSocket(sessionId: handle.sessionId) { evType in
                        Task { @MainActor in
                            emit(.serverEventSignaled(evType))
                        }
                    }
                } catch {
                    emit(.serverFailed(error.localizedDescription))
                }
            }
            asyncTasks.append(t)

        case .disconnectServerSession:
            sessionClient?.disconnect()
            sessionClient = nil

        case .refreshServerPcFiles(let sessionId):
            guard let client = sessionClient else { return }
            let t = Task { @MainActor in
                if let files = try? await client.fetchPcFiles(sessionId: sessionId) {
                    emit(.serverPcFilesSynced(files))
                }
            }
            asyncTasks.append(t)

        case .refreshServerPcTree(let sessionId, let entry):
            guard let client = sessionClient else { return }
            let t = Task { @MainActor in
                if let tree = try? await client.fetchPcTree(sessionId: sessionId, entry: entry) {
                    emit(.serverPcTreeSynced(tree))
                }
            }
            asyncTasks.append(t)

        case .inspectServerPcNode(let sessionId, let path, let virtId):
            guard let client = sessionClient else { return }
            let t = Task { @MainActor in
                let inspected = try? await client.inspectPcNode(sessionId: sessionId, path: path, virtId: virtId)
                emit(.serverInspectedNodeSynced(inspected))
            }
            asyncTasks.append(t)

        case .mutateServerPcStyle(let sessionId, let path, let elementId, let property, let value):
            guard let client = sessionClient else { return }
            let t = Task { @MainActor in
                if let rev = try? await client.mutatePcStyle(
                    sessionId: sessionId,
                    path: path,
                    elementId: elementId,
                    property: property,
                    value: value
                ) {
                    emit(.serverMutationCommitted(rev: rev))
                }
            }
            asyncTasks.append(t)

        case .dispatchServerCommand(let sessionId, let command):
            guard let client = sessionClient else { return }
            let t = Task { @MainActor in
                if let rev = try? await client.dispatchCommand(sessionId: sessionId, command: command) {
                    emit(.serverMutationCommitted(rev: rev))
                }
            }
            asyncTasks.append(t)
        }
    }
}

/// Thin single-authority SwiftUI store bridging pure `reduceNativeStudio` and `NativeStudioSideEffectEngine`.
@MainActor
public final class NativeStudioStore: ObservableObject {
    @Published public private(set) var state: NativeStudioState
    public let overlayTelemetry: NativeStageOverlayTelemetry

    private let sideEffectEngine: NativeStudioSideEffectEngine

    var stageAdapter: BrushworkAuthoringAdapter { sideEffectEngine.adapter }

    public init(
        title: String,
        adapter: BrushworkAuthoringAdapter
    ) {
        let telemetry = NativeStageOverlayTelemetry()
        self.overlayTelemetry = telemetry
        self.sideEffectEngine = NativeStudioSideEffectEngine(
            adapter: adapter,
            overlayTelemetry: telemetry
        )
        let scenes = adapter.engine.sceneNames
        let entities = adapter.engine.entityIds
        self.state = NativeStudioState(
            documentTitle: title,
            surfaceId: adapter.surfaceId,
            scenes: scenes,
            activeSceneName: scenes.first ?? "main",
            entities: entities
        )
    }

    public func dispatch(_ event: NativeStudioEvent) {
        let (nextState, effects) = reduceNativeStudio(state: state, event: event)
        state = nextState
        for effect in effects {
            sideEffectEngine.execute(effect, selection: state.selection) { [weak self] followUp in
                self?.dispatch(followUp)
            }
        }
    }
}

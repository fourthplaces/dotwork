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
/// Every async request reports back with its fence id (`requestId`) so the pure reducer / Rust workspace can
/// drop stale responses; errors become explicit failure events (never swallowed).
@MainActor
final class NativeStudioSideEffectEngine {
    let adapter: BrushworkAuthoringAdapter
    private let overlayTelemetry: NativeStageOverlayTelemetry
    private var sessionClient: DotworkSessionClient?
    private var asyncTasks: [UUID: Task<Void, Never>] = [:]

    init(adapter: BrushworkAuthoringAdapter, overlayTelemetry: NativeStageOverlayTelemetry) {
        self.adapter = adapter
        self.overlayTelemetry = overlayTelemetry
    }

    deinit {
        sessionClient?.disconnect()
        for t in asyncTasks.values { t.cancel() }
    }

    /// Bumped on every open/disconnect; callbacks from older generations are dropped.
    private var generation: UInt64 = 0
    /// Session id opened by the current generation (`nil` while connecting).
    private var currentSessionId: String?

    /// Wraps `emit` so it only fires while `gen` is still the live connection generation.
    private func guarded(
        _ emit: @escaping @MainActor (NativeStudioEvent) -> Void
    ) -> @MainActor (NativeStudioEvent) -> Void {
        let gen = generation
        return { [weak self] event in
            guard let self, self.generation == gen else { return }
            emit(event)
        }
    }

    /// Runs session-scoped `work` only if `sessionId` belongs to the current connection.
    private func spawn(
        sessionId: String,
        _ work: @escaping @MainActor (DotworkSessionClient) async -> Void
    ) {
        guard sessionId == currentSessionId else { return }
        spawn(work)
    }

    /// Runs `work` with the current client; finished tasks are pruned.
    private func spawn(_ work: @escaping @MainActor (DotworkSessionClient) async -> Void) {
        guard let client = sessionClient else { return }
        let id = UUID()
        asyncTasks[id] = Task { @MainActor [weak self] in
            await work(client)
            self?.asyncTasks[id] = nil
        }
    }

    func execute(
        _ effect: NativeStudioEffect,
        selection: SelectionState,
        emit rawEmit: @escaping @MainActor (NativeStudioEvent) -> Void
    ) {
        if case .openServerSession = effect {
            generation &+= 1
            currentSessionId = nil
        } else if case .disconnectServerSession = effect {
            generation &+= 1
            currentSessionId = nil
        }
        let emit = guarded(rawEmit)
        switch effect {
        case .hitTestStage(let point, let additive):
            emit(.stageHitResolved(ref: adapter.hitTest(at: point), additive: additive))

        case .syncSelectionOverlay:
            overlayTelemetry.publish(overlay: adapter.selectionOverlay(for: selection), fps: overlayTelemetry.fps)

        case .applyEditSessionEffect(let editEffect):
            adapter.applyEditSessionEffect(editEffect)

        case .resetEntityHostOverrides(let entityId):
            adapter.resetEntityOverrides(entityId: entityId)

        case .openServerSession(let serverURL, let projectPath):
            sessionClient?.disconnect()
            sessionClient = DotworkSessionClient(serverBaseURL: serverURL)
            let gen = generation
            spawn { [weak self] client in
                do {
                    let handle = try await client.openSession(projectPath: projectPath)
                    // A later open/disconnect superseded this attempt: drop it and close its client.
                    guard let self, self.generation == gen else {
                        client.disconnect()
                        return
                    }
                    self.currentSessionId = handle.sessionId
                    emit(.serverConnected(handle))
                    client.connectWebSocket(sessionId: handle.sessionId, onEvent: { ev in
                        // Drop frames for other sessions as well as after a switch (`emit` is generation-guarded).
                        if let evSid = ev.sessionId, evSid != handle.sessionId { return }
                        Task { @MainActor in emit(.serverLiveEvent(ev)) }
                    })
                } catch {
                    emit(.serverFailed(error.localizedDescription))
                }
            }

        case .disconnectServerSession:
            sessionClient?.disconnect()
            sessionClient = nil

        // MARK: Fenced sync

        case .loadServerPcFiles(let rid, let sid):
            spawn(sessionId: sid) { client in
                do {
                    emit(.serverPcFilesLoaded(requestId: rid, sessionId: sid, files: try await client.fetchPcFiles(sessionId: sid)))
                } catch {
                    emit(.serverSyncFailed(channel: .files, requestId: rid, sessionId: sid, message: error.localizedDescription))
                }
            }

        case .loadServerPcTree(let rid, let sid, let entry):
            spawn(sessionId: sid) { client in
                do {
                    emit(.serverPcTreeLoaded(requestId: rid, sessionId: sid, tree: try await client.fetchPcTree(sessionId: sid, entry: entry)))
                } catch {
                    emit(.serverSyncFailed(channel: .tree, requestId: rid, sessionId: sid, message: error.localizedDescription))
                }
            }

        case .loadServerHistory(let rid, let sid):
            spawn(sessionId: sid) { client in
                do {
                    emit(.serverHistoryLoaded(requestId: rid, sessionId: sid, status: try await client.fetchHistory(sessionId: sid)))
                } catch {
                    emit(.serverSyncFailed(channel: .history, requestId: rid, sessionId: sid, message: error.localizedDescription))
                }
            }

        case .loadServerPcInspection(let req):
            spawn(sessionId: req.sessionId) { client in
                do {
                    let node = try await client.inspectPcNode(
                        sessionId: req.sessionId, path: req.entry, virtId: req.virtId, activeVariants: req.activeVariants
                    )
                    emit(.serverInspectedNodeLoaded(requestId: req.requestId, sessionId: req.sessionId, node: node))
                } catch {
                    emit(.serverSyncFailed(channel: .inspect, requestId: req.requestId, sessionId: req.sessionId, message: error.localizedDescription))
                }
            }

        case .mutateServerPc(let command):
            spawn(sessionId: command.sessionId) { client in
                do {
                    emit(.serverPcMutationCompleted(command, try await client.mutatePc(sessionId: command.sessionId, request: command.request)))
                } catch {
                    emit(.serverPcMutationFailed(command, message: error.localizedDescription))
                }
            }

        case .runServerHistoryCommand(let sid, let command):
            spawn(sessionId: sid) { client in
                do {
                    let result: PcCommandResult
                    if command == .undo {
                        result = try await client.undo(sessionId: sid)
                    } else {
                        result = try await client.redo(sessionId: sid)
                    }
                    emit(.serverHistoryCommandCompleted(sessionId: sid, command: command, result: result))
                } catch {
                    emit(.serverHistoryCommandFailed(sessionId: sid, command: command, message: error.localizedDescription))
                }
            }

        case .selectServerPcEntry(let sid, let path):
            spawn(sessionId: sid) { client in
                do {
                    _ = try await client.selectPcEntry(sessionId: sid, path: path)
                } catch {
                    emit(.serverRequestFailed(sessionId: sid, message: error.localizedDescription))
                }
            }

        // MARK: Legacy effects (kept executable for older callers)

        case .refreshServerPcFiles(let sid):
            spawn(sessionId: sid) { client in
                if let files = try? await client.fetchPcFiles(sessionId: sid) { emit(.serverPcFilesSynced(files)) }
            }

        case .refreshServerPcTree(let sid, let entry):
            spawn(sessionId: sid) { client in
                if let tree = try? await client.fetchPcTree(sessionId: sid, entry: entry) { emit(.serverPcTreeSynced(tree)) }
            }

        case .inspectServerPcNode(let sid, let path, let virtId):
            spawn(sessionId: sid) { client in
                emit(.serverInspectedNodeSynced(try? await client.inspectPcNode(sessionId: sid, path: path, virtId: virtId)))
            }

        case .mutateServerPcStyle(let sid, let path, let elementId, let property, let value):
            spawn(sessionId: sid) { client in
                do {
                    let rev = try await client.mutatePcStyle(sessionId: sid, path: path, elementId: elementId, property: property, value: value)
                    emit(.serverMutationCommitted(rev: rev))
                } catch {
                    emit(.serverRequestFailed(sessionId: sid, message: error.localizedDescription))
                }
            }

        case .dispatchServerCommand(let sid, let command):
            spawn(sessionId: sid) { client in
                do {
                    emit(.serverMutationCommitted(rev: try await client.dispatchCommand(sessionId: sid, command: command)))
                } catch {
                    emit(.serverRequestFailed(sessionId: sid, message: error.localizedDescription))
                }
            }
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
        // Per-launch nonce keeps inserted element aliases unique across app sessions.
        let nonce = "n" + String(UUID().uuidString.lowercased().filter { $0.isLetter || $0.isNumber }.prefix(6))
        self.state = NativeStudioState(
            documentTitle: title,
            surfaceId: adapter.surfaceId,
            scenes: scenes,
            activeSceneName: scenes.first ?? "main",
            entities: entities,
            pcIdNonce: nonce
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

    /// Routes a key event through the Rust workspace keymap; `true` when the host should consume it.
    @discardableResult
    public func dispatchWorkspaceKey(_ event: DesignerWorkspaceEvent) -> Bool {
        dispatch(.workspace(event))
        return state.workspaceKeyHandled
    }
}

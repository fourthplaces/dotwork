import DotworkDesigner
import DotworkDesignerWebSurface
import Foundation
import Testing

@Suite("DotworkDesignerWebSurface — Isolated HTML Surface Policy")
struct DotworkDesignerWebSurfaceTests {
    @Test("Allows pinned dotwork-server origin and about:blank while blocking external origins and dangerous schemes")
    func enforcesStrictSameOriginPolicy() {
        let server = URL(string: "http://127.0.0.1:8659")!
        let studioURL = URL(string: "http://127.0.0.1:8659/studio/?session=abc")!
        let blankURL = URL(string: "about:blank")!
        let wrongPortURL = URL(string: "http://127.0.0.1:9999/studio/")!
        let externalURL = URL(string: "https://evil.example.com/phish")!
        let fileURL = URL(string: "file:///etc/passwd")!
        let jsURL = URL(string: "javascript:alert(1)")!

        #expect(DotworkWebSurfacePolicy.shouldAllowNavigation(url: studioURL, allowedOrigin: server))
        #expect(DotworkWebSurfacePolicy.shouldAllowNavigation(url: blankURL, allowedOrigin: server))
        #expect(!DotworkWebSurfacePolicy.shouldAllowNavigation(url: wrongPortURL, allowedOrigin: server))
        #expect(!DotworkWebSurfacePolicy.shouldAllowNavigation(url: externalURL, allowedOrigin: server))
        #expect(!DotworkWebSurfacePolicy.shouldAllowNavigation(url: fileURL, allowedOrigin: server))
        #expect(!DotworkWebSurfacePolicy.shouldAllowNavigation(url: jsURL, allowedOrigin: server))
        #expect(!DotworkWebSurfacePolicy.shouldAllowNavigation(url: nil, allowedOrigin: server))
    }

    @Test("DotworkWebStageView instantiates cleanly with or without a server URL")
    @MainActor
    func instantiatesWebStageViewCleanly() {
        let _ = DotworkWebStageView(url: nil)
        let _ = DotworkWebStageView(
            url: URL(string: "http://127.0.0.1:8659/studio/?session=test"),
            allowedOrigin: URL(string: "http://127.0.0.1:8659")
        )
        let _ = DotworkWebStageView(
            url: URL(string: "http://127.0.0.1:8659/studio/"),
            input: NativeCanvasInput(tool: "hand", pan: CGPoint(x: 10, y: 20), selectedIds: ["a"]),
            onSelectVirtId: { _, _ in }
        )
    }

    @Test("Script-message trust requires the main frame and the pinned server origin")
    func messageOriginPolicyRequiresSameOriginMainFrame() {
        let server = URL(string: "http://127.0.0.1:8659")!
        func trusted(_ main: Bool, _ scheme: String, _ host: String, _ port: Int, _ allowed: URL? = server) -> Bool {
            DotworkWebSurfacePolicy.isTrustedMessageOrigin(
                isMainFrame: main, scheme: scheme, host: host, port: port, allowedOrigin: allowed
            )
        }
        #expect(trusted(true, "http", "127.0.0.1", 8659))
        #expect(!trusted(false, "http", "127.0.0.1", 8659), "subframes are rejected")
        #expect(!trusted(true, "http", "127.0.0.1", 9999))
        #expect(!trusted(true, "https", "127.0.0.1", 8659))
        #expect(!trusted(true, "https", "evil.example.com", 0))
        #expect(!trusted(true, "about", "", 0), "about:blank cannot send intents")
        #expect(!trusted(true, "file", "", 0))
        #expect(trusted(true, "http", "localhost", 80, nil), "no pin → loopback only")
        #expect(!trusted(true, "http", "example.com", 80, nil))
        #expect(trusted(true, "https", "dw.local", 0, URL(string: "https://dw.local")!), "port 0 means default")
    }

    @Test("Committed viewport zoom is bounded by DesignerWorkspaceConstants stage zoom")
    func viewportZoomMatchesWorkspaceBounds() {
        let lo = DesignerWorkspaceConstants.minStageZoom
        let hi = DesignerWorkspaceConstants.maxStageZoom
        #expect(lo == 0.05 && hi == 256)
        for zoom in [lo, 1, hi] {
            #expect(NativeCanvasAction.viewport(zoom: zoom, pan: .zero).validated() != nil)
        }
        for zoom in [0, lo / 2, hi * 2, -1, .nan, .infinity] {
            #expect(NativeCanvasAction.viewport(zoom: zoom, pan: .zero).validated() == nil)
        }
        #expect(NativeCanvasAction.viewport(zoom: 1, pan: CGPoint(x: CGFloat.nan, y: 0)).validated() == nil)
        #expect(NativeCanvasAction.viewport(zoom: 1, pan: CGPoint(x: 0, y: 2_000_000)).validated() == nil)
    }

    @Test("Committed canvas actions are validated before reaching the host")
    func committedActionValidation() {
        // insert: only box/text; click-sized gets the tool default; negative drags normalised
        #expect(NativeCanvasAction.insert(parent: nil, tool: "box", size: .zero).validated()
            == .insert(parent: nil, tool: "box", size: NativeCanvasAction.defaultInsertSize(tool: "box")))
        #expect(NativeCanvasAction.insert(parent: "p", tool: "text", size: CGSize(width: -50, height: 30)).validated()
            == .insert(parent: "p", tool: "text", size: CGSize(width: 50, height: 30)))
        for tool in ["select", "hand", "", "script"] {
            #expect(NativeCanvasAction.insert(parent: nil, tool: tool, size: CGSize(width: 10, height: 10)).validated() == nil)
        }
        #expect(NativeCanvasAction.insert(parent: "", tool: "box", size: .zero).validated() == nil)
        #expect(NativeCanvasAction.insert(parent: nil, tool: "box", size: CGSize(width: CGFloat.infinity, height: 1)).validated() == nil)

        // resize: finite, clamped to ≥ 1
        #expect(NativeCanvasAction.resize(id: "a", size: CGSize(width: 0, height: 40)).validated()
            == .resize(id: "a", size: CGSize(width: 1, height: 40)))
        #expect(NativeCanvasAction.resize(id: "a", size: CGSize(width: CGFloat.nan, height: 1)).validated() == nil)
        #expect(NativeCanvasAction.resize(id: "", size: CGSize(width: 1, height: 1)).validated() == nil)

        // move: known positions, no self-target
        for position in ["before", "after", "inside"] {
            #expect(NativeCanvasAction.move(id: "a", target: "b", position: position).validated() != nil)
        }
        #expect(NativeCanvasAction.move(id: "a", target: "b", position: "over").validated() == nil)
        #expect(NativeCanvasAction.move(id: "a", target: "a", position: "inside").validated() == nil)

        // marquee / setText: bounded ids and text
        #expect(NativeCanvasAction.marquee(ids: [], additive: false).validated() != nil)
        #expect(NativeCanvasAction.marquee(ids: ["a", ""], additive: true).validated() == nil)
        #expect(NativeCanvasAction.marquee(ids: [String(repeating: "x", count: 513)], additive: false).validated() == nil)
        #expect(NativeCanvasAction.setText(id: "t", value: "").validated() != nil)
        #expect(NativeCanvasAction.setText(id: "t", value: String(repeating: "x", count: 100_001)).validated() == nil)
    }

    @Test("NativeCanvasInput.emit forwards only validated actions")
    @MainActor
    func emitDropsInvalidActions() {
        var sent: [NativeCanvasAction] = []
        let input = NativeCanvasInput(send: { sent.append($0) })
        input.emit(.viewport(zoom: 512, pan: .zero))
        input.emit(.insert(parent: nil, tool: "hand", size: .zero))
        input.emit(.move(id: "a", target: "b", position: "inside"))
        #expect(sent == [.move(id: "a", target: "b", position: "inside")])
    }
}

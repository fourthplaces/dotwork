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
    }
}

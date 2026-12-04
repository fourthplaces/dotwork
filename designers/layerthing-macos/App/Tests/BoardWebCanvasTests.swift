import Foundation
import Testing

/// Web canvases keep to their own page, and look files stay inside their folders.
@MainActor
struct BoardWebCanvasTests {
    // MARK: Origins

    @Test func originsCompareLikeBrowsers() {
        func origin(_ s: String) -> WebOrigin? { URL(string: s).flatMap(WebOrigin.init) }
        #expect(origin("http://Localhost:5173/a") == WebOrigin(scheme: "http", host: "localhost", port: 5173))
        #expect(origin("https://a.test/") == origin("https://a.test:443/x"))
        #expect(origin("http://a.test:8080/") != origin("http://a.test/"))
        // WebKit reports a default port as 0.
        #expect(WebOrigin(scheme: "https", host: "a.test", port: 0) == WebOrigin(scheme: "https", host: "a.test", port: 443))
    }

    @Test func aLookCanvasExpectsItsOwnSchemeOrigin() {
        let expected = WebCanvasPolicy.expectedOrigin(canvasID: "c3", url: nil, entry: "outputs/web/index.html")
        #expect(expected == WebOrigin(scheme: "layerthing", host: "c3", port: nil))
        #expect(WebCanvasPolicy.expectedOrigin(canvasID: "c3", url: "http://localhost:5173/", entry: nil)
                == WebOrigin(scheme: "http", host: "localhost", port: 5173))
    }

    @Test func onlyTheCanvasMainFrameReachesTheBridge() {
        let own = WebOrigin(scheme: "layerthing", host: "c3", port: nil)
        #expect(WebCanvasPolicy.acceptsMessage(isMainFrame: true, from: own, expected: own))
        #expect(!WebCanvasPolicy.acceptsMessage(isMainFrame: false, from: own, expected: own))
        #expect(!WebCanvasPolicy.acceptsMessage(isMainFrame: true, from: WebOrigin(scheme: "layerthing", host: "c4", port: nil), expected: own))
        #expect(!WebCanvasPolicy.acceptsMessage(isMainFrame: true, from: WebOrigin(scheme: "https", host: "evil.test", port: nil), expected: own))
        #expect(!WebCanvasPolicy.acceptsMessage(isMainFrame: true, from: own, expected: nil))
    }

    @Test func theMainFrameStaysOnItsOrigin() {
        let own = WebOrigin(scheme: "http", host: "localhost", port: 5173)
        #expect(WebCanvasPolicy.allowsNavigation(to: URL(string: "http://localhost:5173/other"), isMainFrame: true, expected: own))
        #expect(!WebCanvasPolicy.allowsNavigation(to: URL(string: "https://example.com/"), isMainFrame: true, expected: own))
        #expect(!WebCanvasPolicy.allowsNavigation(to: URL(string: "http://localhost:5174/"), isMainFrame: true, expected: own))
        #expect(!WebCanvasPolicy.allowsNavigation(to: nil, isMainFrame: true, expected: own))
        #expect(WebCanvasPolicy.allowsNavigation(to: URL(string: "https://example.com/"), isMainFrame: false, expected: own))
    }

    // MARK: Look files

    /// A look folder with one file, a sibling folder outside it with a secret, and links between them.
    private func makeLook() throws -> (root: URL, look: URL) {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("lt-board-\(UUID().uuidString)")
        let look = root.appendingPathComponent("look")
        try fm.createDirectory(at: look.appendingPathComponent("outputs"), withIntermediateDirectories: true)
        try Data("page".utf8).write(to: look.appendingPathComponent("outputs/index.html"))
        try Data("secret".utf8).write(to: root.appendingPathComponent("secret.txt"))
        try fm.createSymbolicLink(at: look.appendingPathComponent("escape.txt"), withDestinationURL: root.appendingPathComponent("secret.txt"))
        try fm.createSymbolicLink(at: look.appendingPathComponent("inside.html"), withDestinationURL: look.appendingPathComponent("outputs/index.html"))
        return (root, look)
    }

    @Test func lookFilesResolveInsideTheFolder() throws {
        let (root, look) = try makeLook()
        defer { try? FileManager.default.removeItem(at: root) }
        #expect(LookSchemeHandler.file("outputs/index.html", in: look) != nil)
        #expect(LookSchemeHandler.file("inside.html", in: look) != nil)
        #expect(LookSchemeHandler.file("outputs", in: look) == nil)
        #expect(LookSchemeHandler.file("missing.js", in: look) == nil)
    }

    @Test func symlinksAndDotDotCannotLeaveTheFolder() throws {
        let (root, look) = try makeLook()
        defer { try? FileManager.default.removeItem(at: root) }
        #expect(LookSchemeHandler.file("escape.txt", in: look) == nil)
        #expect(LookSchemeHandler.file("../secret.txt", in: look) == nil)
        #expect(LookSchemeHandler.file("outputs/../../secret.txt", in: look) == nil)
        #expect(!LookSchemeHandler.isSafeRelativePath("../noise"))
        #expect(!LookSchemeHandler.isSafeRelativePath("a/../../b"))
        #expect(!LookSchemeHandler.isSafeRelativePath("/etc/passwd"))
        #expect(LookSchemeHandler.isSafeRelativePath("noise"))
        #expect(LookSchemeHandler.isSafeRelativePath("metal/noise.metal"))
    }

    // MARK: Source tree

    @Test func aSourceTreeNeedsSpicesAndTheBridge() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("lt-board-\(UUID().uuidString)")
        defer { try? fm.removeItem(at: root) }
        try fm.createDirectory(at: root.appendingPathComponent("Spices"), withIntermediateDirectories: true)
        #expect(AppResources.sourceTree(at: root.path) == nil)
        try fm.createDirectory(at: root.appendingPathComponent("Bridge"), withIntermediateDirectories: true)
        try Data("//".utf8).write(to: root.appendingPathComponent("Bridge/layerthing.js"))
        #expect(AppResources.sourceTree(at: root.path)?.path == root.path)
        #expect(AppResources.sourceTree(at: nil) == nil)
        #expect(AppResources.sourceTree(at: "") == nil)
    }
}

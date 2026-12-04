import AppKit
import LayerThingEngine
import Testing

/// Canvas ▸ Add Look… and the Add Web Page address parser.
@MainActor
struct ShellAddTests {
    /// A synthetic look folder with a web and a Metal output.
    private func makeLook() throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("shell-add-\(UUID().uuidString)/two-outputs")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let json = #"""
        {"format": "layerthing.look", "version": 1, "name": "Two Outputs",
         "outputs": [{"kind": "web", "entry": "index.html"}, {"kind": "metal", "entry": "look.metal"}],
         "dials": []}
        """#
        try json.write(to: folder.appendingPathComponent("look.json"), atomically: true, encoding: .utf8)
        return folder
    }

    @Test func addLookIsOneUndoStepAndSelectsTheLastCanvas() throws {
        let look = try makeLook()
        defer { try? FileManager.default.removeItem(at: look.deletingLastPathComponent()) }
        let document = BoardDocument()
        let undo = try #require(document.undoManager)

        #expect(AddLookPanel.add([look], to: document) == nil)
        #expect(document.model.canvases.count == 2)
        #expect(document.model.selectedID == document.model.canvases.last?.id)
        #expect(undo.undoActionName == "Add Canvases")

        undo.undo()
        #expect(document.model.canvases.isEmpty)
        #expect(undo.canUndo == false)
    }

    @Test func addLookReportsAFolderWithoutALook() throws {
        let empty = FileManager.default.temporaryDirectory.appendingPathComponent("shell-add-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: empty, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: empty) }
        let report = try #require(AddLookPanel.add([empty], to: BoardDocument()))
        #expect(report.title == "Couldn’t Add “\(empty.lastPathComponent)”")
    }

    @Test(arguments: [
        ("localhost:5173", "http://localhost:5173"),
        ("127.0.0.1:8080/x", "http://127.0.0.1:8080/x"),
        ("[::1]:3000", "http://[::1]:3000"),
        ("studio.local", "http://studio.local"),
        ("app.localhost:5173", "http://app.localhost:5173"),
        ("example.com", "https://example.com"),
        ("example.com/path?q=1", "https://example.com/path?q=1"),
        ("  example.com  ", "https://example.com"),
        ("http://example.com", "http://example.com"),
        ("HTTPS://Example.com/a", "HTTPS://Example.com/a"),
    ])
    func webAddressesGetTheRightScheme(typed: String, expected: String) {
        #expect(WebAddress.url(from: typed)?.absoluteString == expected)
    }

    @Test(arguments: ["", "   ", "localhost 5173", "example", "ftp://example.com", "http://", "javascript:alert(1)",
                      "/no/such/file.html", "file:///no/such/file.html"])
    func notAWebAddress(typed: String) {
        #expect(WebAddress.url(from: typed) == nil)
    }

    @Test func filesAndFoldersMustExistAndFoldersMeanTheirIndex() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("shell-web-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        #expect(WebAddress.url(from: folder.path) == nil)

        let index = folder.appendingPathComponent("index.html")
        try "<p>hi</p>".write(to: index, atomically: true, encoding: .utf8)
        #expect(WebAddress.url(from: folder.path)?.path == index.path)
        #expect(WebAddress.url(from: index.path)?.isFileURL == true)
        #expect(WebAddress.url(from: index.absoluteString)?.path == index.path)
    }

    @Test func tildeMeansHome() throws {
        let home = FileManager.default.homeDirectoryForCurrentUser
        let name = "shell-web-\(UUID().uuidString).html"
        let file = home.appendingPathComponent(name)
        // Only read, never written: a tilde path to a file that isn't there is refused.
        #expect(FileManager.default.fileExists(atPath: file.path) == false)
        #expect(WebAddress.url(from: "~/\(name)") == nil)
    }

    @Test func localHosts() {
        for host in ["localhost", "LOCALHOST", "app.localhost", "studio.local", "192.168.1.2", "[::1]", "::1"] {
            #expect(WebAddress.isLocal(host), "\(host)")
        }
        for host in ["example.com", "localhost.com", "local"] {
            #expect(!WebAddress.isLocal(host), "\(host)")
        }
    }
}

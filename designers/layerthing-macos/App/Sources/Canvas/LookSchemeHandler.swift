import Foundation
import UniformTypeIdentifiers
import WebKit

/// Serves `layerthing://<canvas-id>/...` for one web canvas: files from its look folder, and
/// `/_spices/<lang>/<file>` from the look's own `spices/<lang>/` first, then the app's spice drawer.
/// Remembers every look-relative path the page asked for, so live reload knows which edits matter.
final class LookSchemeHandler: NSObject, WKURLSchemeHandler {
    static let scheme = "layerthing"

    weak var canvas: CanvasModel?
    /// Called with the look-relative path of a request that found no file.
    var onMissing: ((String) -> Void)?
    /// Look-relative paths the page requested since the last load, found or not.
    private(set) var requested: Set<String> = []
    private var stopped: Set<ObjectIdentifier> = []

    init(canvas: CanvasModel) {
        self.canvas = canvas
    }

    func forgetRequests() { requested.removeAll() }

    /// The URL a canvas loads its entry file from.
    static func url(canvasID: String, entry: String) -> URL? {
        var c = URLComponents()
        c.scheme = scheme
        let host = canvasID.lowercased().map { $0.isLetter || $0.isNumber || $0 == "-" ? $0 : "-" }
        c.host = String(host).isEmpty ? "canvas" : String(host)
        c.path = "/" + entry.split(separator: "/").joined(separator: "/")
        return c.url
    }

    /// A path inside a folder never climbs out of it: no `..` part, and not absolute.
    static func isSafeRelativePath(_ path: String) -> Bool {
        !path.hasPrefix("/") && !path.split(separator: "/").contains("..")
    }

    /// The file at `relative` inside `root`, when it exists and stays inside `root` once symlinks on
    /// both sides are resolved. A symlink in a look folder can't reach files outside it.
    static func file(_ relative: String, in root: URL) -> URL? {
        guard isSafeRelativePath(relative) else { return nil }
        let base = root.standardizedFileURL.resolvingSymlinksInPath()
        let file = base.appendingPathComponent(relative).standardizedFileURL.resolvingSymlinksInPath()
        var isFolder: ObjCBool = false
        guard file.path.hasPrefix(base.path + "/"),
              FileManager.default.fileExists(atPath: file.path, isDirectory: &isFolder), !isFolder.boolValue else { return nil }
        return file
    }

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url, let folder = canvas?.lookFolder?.standardizedFileURL else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        var path = url.path.split(separator: "/").joined(separator: "/")
        if path.isEmpty || url.path.hasSuffix("/") { path += path.isEmpty ? "index.html" : "/index.html" }

        // Candidates in order; the first that exists wins. Every candidate must stay inside its root.
        let file: URL?
        if path.hasPrefix("_spices/") {
            let rest = String(path.dropFirst("_spices/".count))
            requested.insert("spices/" + rest)
            file = Self.file("spices/" + rest, in: folder) ?? AppResources.spices.flatMap { Self.file(rest, in: $0) }
        } else {
            requested.insert(path)
            file = Self.file(path, in: folder)
        }

        let key = ObjectIdentifier(task)
        Task {
            let result: Result<Data, any Error> = if let file { await Self.read(file) } else { .failure(URLError(.fileDoesNotExist)) }
            guard !stopped.contains(key) else {
                stopped.remove(key)
                return
            }
            switch result {
            case .success(let data):
                respond(task, url: url, status: 200, mime: Self.mimeType(for: file!), body: data)
            case .failure:
                respond(task, url: url, status: 404, mime: "text/plain", body: Data("Not found: /\(path)\n".utf8))
                onMissing?(path)
            }
        }
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        stopped.insert(ObjectIdentifier(task))
    }

    private func respond(_ task: any WKURLSchemeTask, url: URL, status: Int, mime: String, body: Data) {
        let headers = [
            "Content-Type": mime,
            "Content-Length": String(body.count),
            "Cache-Control": "no-store",
            "Access-Control-Allow-Origin": "*",
        ]
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: headers)!
        task.didReceive(response)
        task.didReceive(body)
        task.didFinish()
    }

    @concurrent
    private static func read(_ file: URL) async -> Result<Data, any Error> {
        Result { try Data(contentsOf: file) }
    }

    /// Module scripts only run with a JavaScript MIME type, so the common web types are fixed here.
    static func mimeType(for file: URL) -> String {
        switch file.pathExtension.lowercased() {
        case "html", "htm": return "text/html; charset=utf-8"
        case "js", "mjs": return "text/javascript; charset=utf-8"
        case "css": return "text/css; charset=utf-8"
        case "json", "map": return "application/json; charset=utf-8"
        case "wasm": return "application/wasm"
        case "svg": return "image/svg+xml"
        case "glsl", "wgsl", "frag", "vert", "metal", "txt", "md": return "text/plain; charset=utf-8"
        default: return UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        }
    }
}

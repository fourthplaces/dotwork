import Foundation
import UniformTypeIdentifiers
import WebKit

/// Serves a look canvas's page through the `layerthing` scheme: `layerthing://<host>/<path>` is the file at
/// `<path>` in the look folder, and `layerthing://<host>/_spices/<lang>/<file>` a spice, the look's own
/// `spices/` copy first, then the drawer. Nothing outside the look folder (or the drawer) is ever served:
/// no `..`, and no symlink that points out.
final class LookSchemeHandler: NSObject, WKURLSchemeHandler {
    static let scheme = "layerthing"
    static let spicePrefix = "_spices/"

    weak var canvas: CanvasModel?
    /// Called with the relative path of a request that found no file.
    var onMissing: ((String) -> Void)?
    /// Relative paths the page asked for since the last `forgetRequests()`, so a file change can tell
    /// whether the page uses the file.
    private(set) var requested: Set<String> = []

    init(canvas: CanvasModel) {
        self.canvas = canvas
        super.init()
    }

    func forgetRequests() {
        requested.removeAll()
    }

    // MARK: - Addresses

    /// The URL host for a canvas id: lowercase, with anything but letters, digits and `-` turned into `-`.
    static func host(for canvasID: String) -> String {
        let allowed = Set("abcdefghijklmnopqrstuvwxyz0123456789-")
        let mapped = String(canvasID.lowercased().map { allowed.contains($0) ? $0 : "-" })
        return mapped.isEmpty ? "canvas" : mapped
    }

    /// `layerthing://<host>/<entry>`, each path part percent-encoded.
    static func url(canvasID: String, entry: String) -> URL? {
        guard isSafeRelativePath(entry) else { return nil }
        var parts = URLComponents()
        parts.scheme = scheme
        parts.host = host(for: canvasID)
        parts.path = "/" + entry
        return parts.url
    }

    // MARK: - Files

    /// A relative path that can't climb out: not empty, not absolute, no `..` part, no NUL.
    static func isSafeRelativePath(_ path: String) -> Bool {
        guard !path.isEmpty, !path.hasPrefix("/"), !path.hasPrefix("~"), !path.contains("\0"), !path.contains("\\") else {
            return false
        }
        return !path.split(separator: "/", omittingEmptySubsequences: false).contains("..")
    }

    /// The regular file at `relative` inside `root`, with every link resolved and still inside `root`;
    /// nil for anything else.
    static func file(_ relative: String, in root: URL) -> URL? {
        guard isSafeRelativePath(relative), let base = realPath(root.path) else { return nil }
        let candidate = root.appendingPathComponent(relative).path
        guard let resolved = realPath(candidate) else { return nil }
        guard resolved.hasPrefix(base.hasSuffix("/") ? base : base + "/") else { return nil }
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: resolved, isDirectory: &isFolder), !isFolder.boolValue else { return nil }
        return URL(fileURLWithPath: resolved)
    }

    private static func realPath(_ path: String) -> String? {
        guard let pointer = realpath(path, nil) else { return nil }
        defer { free(pointer) }
        return String(cString: pointer)
    }

    static func mimeType(for file: URL) -> String {
        switch file.pathExtension.lowercased() {
        case "html", "htm": return "text/html"
        case "js", "mjs": return "text/javascript"
        case "json", "map": return "application/json"
        case "css": return "text/css"
        case "wasm": return "application/wasm"
        case "svg": return "image/svg+xml"
        case "glsl", "frag", "vert", "wgsl", "metal", "txt", "md": return "text/plain"
        default:
            return UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        }
    }

    private static func isText(_ mime: String) -> Bool {
        mime.hasPrefix("text/") || mime == "application/json" || mime == "image/svg+xml"
    }

    /// Where a request's relative path lives on disk, if anywhere.
    private func resolve(_ relative: String) -> URL? {
        guard let canvas else { return nil }
        if relative.hasPrefix(Self.spicePrefix) {
            let spice = String(relative.dropFirst(Self.spicePrefix.count))
            if let folder = canvas.lookFolder, let own = Self.file("spices/" + spice, in: folder) { return own }
            if let drawer = AppResources.spices { return Self.file(spice, in: drawer) }
            return nil
        }
        guard let folder = canvas.lookFolder else { return nil }
        return Self.file(relative, in: folder)
    }

    // MARK: - WKURLSchemeHandler

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url else {
            task.didFailWithError(URLError(.badURL))
            return
        }
        let expectedHost = canvas.map { Self.host(for: $0.id) }
        var relative = url.path(percentEncoded: false)
        while relative.hasPrefix("/") { relative.removeFirst() }
        if relative.isEmpty || relative.hasSuffix("/") { relative += "index.html" }

        guard url.host(percentEncoded: false)?.lowercased() == expectedHost, Self.isSafeRelativePath(relative) else {
            respond(task, url: url, status: 403, mime: "text/plain", body: Data("Not here".utf8))
            return
        }
        requested.insert(relative)
        guard let file = resolve(relative), let data = try? Data(contentsOf: file) else {
            onMissing?(relative)
            respond(task, url: url, status: 404, mime: "text/plain", body: Data("No file \(relative)".utf8))
            return
        }
        respond(task, url: url, status: 200, mime: Self.mimeType(for: file), body: data)
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        // Every response is sent whole inside `start`, so there's nothing left to stop.
    }

    private func respond(_ task: any WKURLSchemeTask, url: URL, status: Int, mime: String, body: Data) {
        let type = Self.isText(mime) ? mime + "; charset=utf-8" : mime
        let headers = [
            "Content-Type": type,
            "Content-Length": String(body.count),
            "Cache-Control": "no-store",
        ]
        let response: URLResponse = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: headers)
            ?? URLResponse(url: url, mimeType: mime, expectedContentLength: body.count, textEncodingName: nil)
        task.didReceive(response)
        task.didReceive(body)
        task.didFinish()
    }
}

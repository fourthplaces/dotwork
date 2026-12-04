import Foundation

/// Where a page comes from, compared the way browsers compare origins: scheme, host and port, with the
/// scheme's default port standing in for a missing one (WebKit reports a default port as 0).
struct WebOrigin: Equatable {
    let scheme: String
    let host: String
    let port: Int?

    init(scheme: String, host: String, port: Int?) {
        let scheme = scheme.lowercased()
        self.scheme = scheme
        self.host = host.lowercased()
        let given = port == 0 ? nil : port
        self.port = given ?? Self.defaultPort(scheme)
    }

    init?(_ url: URL) {
        guard let scheme = url.scheme, !scheme.isEmpty, let host = url.host(percentEncoded: false), !host.isEmpty else {
            return nil
        }
        self.init(scheme: scheme, host: host, port: url.port)
    }

    private static func defaultPort(_ scheme: String) -> Int? {
        switch scheme {
        case "http", "ws": 80
        case "https", "wss": 443
        default: nil
        }
    }
}

/// The rules that keep a web canvas to its own page.
enum WebCanvasPolicy {
    /// The origin a canvas's page must have: its `url`'s, or for a look the `layerthing` scheme with the
    /// canvas id as host. Nil when there's nothing to load.
    static func expectedOrigin(canvasID: String, url: String?, entry: String?) -> WebOrigin? {
        if let url {
            return URL(string: url).flatMap(WebOrigin.init)
        }
        guard entry != nil else { return nil }
        return WebOrigin(scheme: LookSchemeHandler.scheme, host: LookSchemeHandler.host(for: canvasID), port: nil)
    }

    /// Only the page's main frame on the canvas's own origin reaches the app.
    static func acceptsMessage(isMainFrame: Bool, from origin: WebOrigin, expected: WebOrigin?) -> Bool {
        guard isMainFrame, let expected else { return false }
        return origin == expected
    }

    /// Frames inside the page go where they like; the page itself stays on its origin.
    static func allowsNavigation(to url: URL?, isMainFrame: Bool, expected: WebOrigin?) -> Bool {
        guard isMainFrame else { return true }
        guard let url, let expected, let origin = WebOrigin(url) else { return false }
        return origin == expected
    }
}

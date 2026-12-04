import Foundation

/// A web origin: scheme, host and port, compared the way browsers do. Default ports read as nil, so
/// `http://a.test` and `http://a.test:80` are the same origin.
struct WebOrigin: Equatable {
    let scheme: String
    let host: String
    let port: Int?

    init(scheme: String, host: String, port: Int?) {
        let scheme = scheme.lowercased()
        self.scheme = scheme
        self.host = host.lowercased()
        self.port = port == 0 || port == Self.defaultPort(scheme) ? nil : port
    }

    init?(_ url: URL) {
        guard let scheme = url.scheme else { return nil }
        self.init(scheme: scheme, host: url.host() ?? "", port: url.port)
    }

    private static func defaultPort(_ scheme: String) -> Int? {
        switch scheme {
        case "http": 80
        case "https": 443
        default: nil
        }
    }
}

/// What a web canvas's page may do. A canvas is one page: the look's own `layerthing://<id>` origin, or
/// the URL canvas's origin. Only that page's main frame talks to the bridge, and the main frame never
/// leaves that origin, so a link or redirect can't hand the bridge to another site.
enum WebCanvasPolicy {
    /// The origin a canvas's page should have: the look's scheme URL, or the URL canvas's own URL.
    static func expectedOrigin(canvasID: String, url: String?, entry: String?) -> WebOrigin? {
        if let url { return URL(string: url).flatMap(WebOrigin.init) }
        guard let entry, let look = LookSchemeHandler.url(canvasID: canvasID, entry: entry) else { return nil }
        return WebOrigin(look)
    }

    /// A bridge message counts only from the canvas's own page, in its main frame.
    static func acceptsMessage(isMainFrame: Bool, from origin: WebOrigin, expected: WebOrigin?) -> Bool {
        isMainFrame && expected == origin
    }

    /// Main-frame navigation stays on the canvas's own origin. Frames inside the page go where they like;
    /// they never get the bridge.
    static func allowsNavigation(to url: URL?, isMainFrame: Bool, expected: WebOrigin?) -> Bool {
        guard isMainFrame else { return true }
        guard let url, let origin = WebOrigin(url) else { return false }
        return origin == expected
    }
}

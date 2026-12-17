import DotworkDesigner
import Foundation
import SwiftUI
import WebKit

#if os(macOS)
import AppKit
private typealias WebStageRepresentableBase = NSViewRepresentable
#elseif os(iOS)
import UIKit
private typealias WebStageRepresentableBase = UIViewRepresentable
#endif

/// Strict navigation & origin isolation policy for `DotworkDesignerWebSurface`.
/// Ensures the isolated HTML `.pc` stage surface can ONLY load from the paired local/trusted
/// `dotwork-server` origin (plus `about:blank`), blocking arbitrary external origins.
public enum DotworkWebSurfacePolicy {
    public static func shouldAllowNavigation(url: URL?, allowedOrigin: URL?) -> Bool {
        guard let url else { return false }
        let scheme = (url.scheme ?? "").lowercased()
        if scheme == "about" {
            return url.absoluteString == "about:blank"
        }
        guard scheme == "http" || scheme == "https" else {
            return false
        }
        guard let allowedOrigin else {
            let host = (url.host ?? "").lowercased()
            return host == "127.0.0.1" || host == "localhost"
        }
        let sameScheme = (allowedOrigin.scheme ?? "").lowercased() == scheme
        let sameHost = (allowedOrigin.host ?? "").lowercased() == (url.host ?? "").lowercased()
        let samePort = effectivePort(url) == effectivePort(allowedOrigin)
        return sameScheme && sameHost && samePort
    }

    private static func effectivePort(_ url: URL) -> Int {
        if let port = url.port { return port }
        return (url.scheme ?? "").lowercased() == "https" ? 443 : 80
    }
}

/// Isolated `WKWebView` surface for authoring `target html` Paperclip pages (e.g. Mothership)
/// inside a native Apple Designer shell.
///
/// Renders ONLY the pure Paperclip HTML canvas (`/api/dotwork/sessions/<id>/surface/<pcPath>`)
/// with bidirectional click-to-select picking, live `#85aed1` selection outline overlay, and
/// smooth zoom — while all Studio chrome (Layers, Files, Inspector, QuickFind) is 100% native SwiftUI.
public struct DotworkWebStageView: View {
    public let url: URL?
    public let allowedOrigin: URL?
    public let selectedVirtId: String?
    public let zoom: Double
    public let revision: UInt64
    public let onSelectVirtId: (@MainActor (String?, Bool) -> Void)?

    public init(
        url: URL?,
        allowedOrigin: URL? = nil,
        selectedVirtId: String? = nil,
        zoom: Double = 0.85,
        revision: UInt64 = 0,
        onSelectVirtId: (@MainActor (String?, Bool) -> Void)? = nil
    ) {
        self.url = url
        self.allowedOrigin = allowedOrigin ?? url
        self.selectedVirtId = selectedVirtId
        self.zoom = zoom
        self.revision = revision
        self.onSelectVirtId = onSelectVirtId
    }

    public var body: some View {
        if let url {
            IsolatedWebStageRepresentable(
                url: url,
                allowedOrigin: allowedOrigin,
                selectedVirtId: selectedVirtId,
                zoom: zoom,
                revision: revision,
                onSelectVirtId: onSelectVirtId
            )
        } else {
            VStack(spacing: 8) {
                Text("HTML Surface Waiting for Paired Server")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(ThemeTokens.ink)
                Text("Connect to a running dotwork-server session to edit HTML / CSS .pc pages natively.")
                    .font(.system(size: 11))
                    .foregroundColor(ThemeTokens.muted)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(ThemeTokens.bgCanvas)
        }
    }
}

private let surfaceBridgeScript = """
(function() {
  if (window.__dwNativeBridgeInstalled) return;
  window.__dwNativeBridgeInstalled = true;

  var styleEl = document.createElement('style');
  styleEl.textContent =
    'html { background-color: #0f1216 !important; background-image: radial-gradient(rgba(255,255,255,0.065) 1px, transparent 1px); background-size: 20px 20px; overflow: auto !important; }' +
    'body { background: transparent !important; margin: 0 !important; padding: 72px 320px 92px 296px !important; box-sizing: border-box !important; min-width: max-content !important; min-height: 100vh !important; }' +
    '#dw-standalone-hud { display: none !important; }' +
    '#dw-surface-root { display: inline-block; min-width: max-content; }';
  (document.head || document.documentElement).appendChild(styleEl);

  var box = null;
  var hoverBox = null;
  var badge = null;
  var currentId = null;

  function ensureOverlay() {
    if (!hoverBox) {
      hoverBox = document.createElement('div');
      hoverBox.id = '__dw_native_hover_box';
      hoverBox.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483645;border:1px solid rgba(133,174,209,0.55);border-radius:3px;box-sizing:border-box;display:none;';
      document.documentElement.appendChild(hoverBox);
    }
    if (!box) {
      box = document.createElement('div');
      box.id = '__dw_native_sel_box';
      box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;border:2px solid #85aed1;border-radius:3px;box-sizing:border-box;display:none;box-shadow:0 0 0 1px rgba(15,18,22,0.55);';
      document.documentElement.appendChild(box);
    }
    if (!badge) {
      badge = document.createElement('div');
      badge.id = '__dw_native_sel_badge';
      badge.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;background:#85aed1;color:#0f1216;font:700 10px/1.2 ui-monospace,SFMono-Regular,monospace;padding:2px 6px;border-radius:4px;display:none;white-space:nowrap;';
      document.documentElement.appendChild(badge);
    }
  }

  function findElByVirtId(vid) {
    if (!vid) return null;
    var el = document.querySelector('[data-pc-virt-id="' + CSS.escape(vid) + '"]');
    if (el) return el;
    el = document.querySelector('[data-pc-source-id="' + CSS.escape(vid) + '"]');
    if (el) return el;
    var all = document.querySelectorAll('[data-pc-virt-id]');
    for (var i = 0; i < all.length; i++) {
      var v = all[i].getAttribute('data-pc-virt-id') || '';
      if (v.endsWith('::' + vid) || v === vid) return all[i];
    }
    return null;
  }

  function updateHighlight(scrollIntoViewIfNeeded) {
    ensureOverlay();
    if (!currentId) {
      box.style.display = 'none';
      badge.style.display = 'none';
      return;
    }
    var el = findElByVirtId(currentId);
    if (!el) {
      box.style.display = 'none';
      badge.style.display = 'none';
      return;
    }
    if (scrollIntoViewIfNeeded) {
      var pre = el.getBoundingClientRect();
      if (pre.bottom < 0 || pre.top > window.innerHeight || pre.right < 0 || pre.left > window.innerWidth) {
        el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'smooth' });
      }
    }
    var r = el.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = r.left + 'px';
    box.style.top = r.top + 'px';
    box.style.width = Math.max(2, r.width) + 'px';
    box.style.height = Math.max(2, r.height) + 'px';
    var label = el.getAttribute('data-pc-name') || el.tagName.toLowerCase();
    badge.textContent = label + ' · ' + Math.round(r.width) + ' × ' + Math.round(r.height);
    badge.style.display = 'block';
    badge.style.left = Math.max(4, r.left) + 'px';
    badge.style.top = Math.max(4, r.top - 22) + 'px';
  }

  window.__dwHighlight = function(vid) {
    var changed = currentId !== (vid || null);
    currentId = vid || null;
    updateHighlight(changed);
  };

  window.__dwSetZoom = function(z) {
    var scale = Math.max(0.25, Math.min(2.5, Number(z) || 0.65));
    var root = document.getElementById('dw-surface-root');
    if (root) {
      root.style.zoom = '';
      root.style.transformOrigin = '0 0';
      root.style.transform = 'scale(' + scale + ')';
    }
    requestAnimationFrame(function() { updateHighlight(false); });
  };

  document.addEventListener('mousemove', function(e) {
    ensureOverlay();
    var target = e.target;
    while (target && target !== document && target !== document.documentElement) {
      if (target.getAttribute) {
        var vid = target.getAttribute('data-pc-virt-id') || target.getAttribute('data-pc-source-id');
        if (vid && vid !== currentId) {
          var r = target.getBoundingClientRect();
          hoverBox.style.display = 'block';
          hoverBox.style.left = r.left + 'px';
          hoverBox.style.top = r.top + 'px';
          hoverBox.style.width = Math.max(2, r.width) + 'px';
          hoverBox.style.height = Math.max(2, r.height) + 'px';
          return;
        }
      }
      target = target.parentNode;
    }
    hoverBox.style.display = 'none';
  }, true);

  document.addEventListener('click', function(e) {
    var target = e.target;
    while (target && target !== document && target !== document.documentElement) {
      if (target.getAttribute) {
        var vid = target.getAttribute('data-pc-virt-id') || target.getAttribute('data-pc-source-id');
        if (vid) {
          e.preventDefault();
          e.stopPropagation();
          currentId = vid;
          updateHighlight(false);
          if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.dotworkSurface) {
            window.webkit.messageHandlers.dotworkSurface.postMessage({
              type: 'select',
              virtId: vid,
              additive: Boolean(e.shiftKey)
            });
          }
          return;
        }
      }
      target = target.parentNode;
    }
    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.dotworkSurface) {
      window.webkit.messageHandlers.dotworkSurface.postMessage({
        type: 'select',
        virtId: null,
        additive: false
      });
    }
  }, true);

  window.addEventListener('scroll', function() { updateHighlight(false); }, true);
  window.addEventListener('resize', function() { updateHighlight(false); });
})();
"""

private struct IsolatedWebStageRepresentable: WebStageRepresentableBase {
    let url: URL
    let allowedOrigin: URL?
    let selectedVirtId: String?
    let zoom: Double
    let revision: UInt64
    let onSelectVirtId: (@MainActor (String?, Bool) -> Void)?

    func makeCoordinator() -> Coordinator {
        Coordinator(allowedOrigin: allowedOrigin, onSelectVirtId: onSelectVirtId)
    }

    #if os(macOS)
    func makeNSView(context: Context) -> WKWebView {
        let view = makeConfiguredWebView(coordinator: context.coordinator)
        context.coordinator.sync(url: url, selectedVirtId: selectedVirtId, zoom: zoom, revision: revision, in: view)
        return view
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {
        context.coordinator.allowedOrigin = allowedOrigin
        context.coordinator.onSelectVirtId = onSelectVirtId
        context.coordinator.sync(url: url, selectedVirtId: selectedVirtId, zoom: zoom, revision: revision, in: nsView)
    }

    static func dismantleNSView(_ nsView: WKWebView, coordinator: Coordinator) {
        nsView.stopLoading()
        nsView.navigationDelegate = nil
        nsView.configuration.userContentController.removeScriptMessageHandler(forName: "dotworkSurface")
    }
    #elseif os(iOS)
    func makeUIView(context: Context) -> WKWebView {
        let view = makeConfiguredWebView(coordinator: context.coordinator)
        context.coordinator.sync(url: url, selectedVirtId: selectedVirtId, zoom: zoom, revision: revision, in: view)
        return view
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {
        context.coordinator.allowedOrigin = allowedOrigin
        context.coordinator.onSelectVirtId = onSelectVirtId
        context.coordinator.sync(url: url, selectedVirtId: selectedVirtId, zoom: zoom, revision: revision, in: uiView)
    }

    static func dismantleUIView(_ uiView: WKWebView, coordinator: Coordinator) {
        uiView.stopLoading()
        uiView.navigationDelegate = nil
        uiView.configuration.userContentController.removeScriptMessageHandler(forName: "dotworkSurface")
    }
    #endif

    private func makeConfiguredWebView(coordinator: Coordinator) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let ucc = WKUserContentController()
        ucc.addUserScript(WKUserScript(source: surfaceBridgeScript, injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        ucc.add(WeakSurfaceMessageHandler(target: coordinator), name: "dotworkSurface")
        config.userContentController = ucc
        let webView = WKWebView(frame: .zero, configuration: config)
        #if os(macOS)
        webView.setValue(false, forKey: "drawsBackground")
        #endif
        webView.navigationDelegate = coordinator
        return webView
    }

    @MainActor
    private final class WeakSurfaceMessageHandler: NSObject, WKScriptMessageHandler {
        private weak var target: (any WKScriptMessageHandler)?

        init(target: any WKScriptMessageHandler) {
            self.target = target
        }

        func userContentController(
            _ userContentController: WKUserContentController,
            didReceive message: WKScriptMessage
        ) {
            target?.userContentController(userContentController, didReceive: message)
        }
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
        var allowedOrigin: URL?
        var onSelectVirtId: (@MainActor (String?, Bool) -> Void)?
        private var lastLoadedURL: URL?
        private var lastRevision: UInt64 = 0
        private var pendingVirtId: String?
        private var pendingZoom: Double = 0.85

        init(allowedOrigin: URL?, onSelectVirtId: (@MainActor (String?, Bool) -> Void)?) {
            self.allowedOrigin = allowedOrigin
            self.onSelectVirtId = onSelectVirtId
        }

        func sync(url: URL, selectedVirtId: String?, zoom: Double, revision: UInt64, in webView: WKWebView) {
            pendingVirtId = selectedVirtId
            pendingZoom = zoom
            let needsLoad = (lastLoadedURL != url) || (revision != lastRevision && lastRevision != 0)
            if needsLoad {
                guard DotworkWebSurfacePolicy.shouldAllowNavigation(url: url, allowedOrigin: allowedOrigin) else {
                    return
                }
                lastLoadedURL = url
                lastRevision = revision
                var req = URLRequest(url: url)
                req.cachePolicy = .reloadIgnoringLocalCacheData
                webView.load(req)
            } else {
                lastRevision = revision
                applyHighlightAndZoom(in: webView)
            }
        }

        private func applyHighlightAndZoom(in webView: WKWebView) {
            let escaped: String
            if let vid = pendingVirtId,
               let data = try? JSONSerialization.data(withJSONObject: [vid]),
               let arrStr = String(data: data, encoding: .utf8),
               arrStr.count >= 2 {
                escaped = String(arrStr.dropFirst().dropLast())
            } else {
                escaped = "null"
            }
            let js = "window.__dwSetZoom && window.__dwSetZoom(\(pendingZoom)); window.__dwHighlight && window.__dwHighlight(\(escaped));"
            webView.evaluateJavaScript(js, completionHandler: nil)
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            applyHighlightAndZoom(in: webView)
        }

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void
        ) {
            let allowed = DotworkWebSurfacePolicy.shouldAllowNavigation(
                url: navigationAction.request.url,
                allowedOrigin: allowedOrigin
            )
            decisionHandler(allowed ? .allow : .cancel)
        }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.name == "dotworkSurface",
                  let dict = message.body as? [String: Any],
                  (dict["type"] as? String) == "select" else { return }
            let vid = dict["virtId"] as? String
            let additive = (dict["additive"] as? Bool) ?? false
            onSelectVirtId?(vid, additive)
        }
    }
}

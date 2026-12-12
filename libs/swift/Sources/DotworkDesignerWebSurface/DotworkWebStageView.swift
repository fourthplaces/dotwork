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

    /// Whether a script message may send canvas intents: main frame only, and a frame origin
    /// (`WKSecurityOrigin` parts; port 0 = default) passing the navigation rule, so subframes,
    /// `about:blank` and foreign origins are rejected.
    public static func isTrustedMessageOrigin(
        isMainFrame: Bool, scheme: String, host: String, port: Int, allowedOrigin: URL?
    ) -> Bool {
        guard isMainFrame else { return false }
        var parts = URLComponents()
        parts.scheme = scheme
        parts.host = host
        parts.port = port > 0 ? port : nil
        guard !host.isEmpty, let url = parts.url else { return false }
        return shouldAllowNavigation(url: url, allowedOrigin: allowedOrigin)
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
///
/// Canvas gestures (pan/zoom, marquee, insert, move, resize, inline text) run in an isolated
/// `WKContentWorld` and are emitted through `input.send` as committed `NativeCanvasAction`s only.
public struct DotworkWebStageView: View {
    public let url: URL?
    public let allowedOrigin: URL?
    public let selectedVirtId: String?
    public let zoom: Double
    public let revision: UInt64
    public let input: NativeCanvasInput
    public let onSelectVirtId: (@MainActor (String?, Bool) -> Void)?

    public init(
        url: URL?,
        allowedOrigin: URL? = nil,
        selectedVirtId: String? = nil,
        zoom: Double = 0.85,
        revision: UInt64 = 0,
        input: NativeCanvasInput = .init(),
        onSelectVirtId: (@MainActor (String?, Bool) -> Void)? = nil
    ) {
        self.url = url
        self.allowedOrigin = allowedOrigin ?? url
        self.selectedVirtId = selectedVirtId
        self.zoom = zoom
        self.revision = revision
        self.input = input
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
                input: input,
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

/// Runs in the isolated `dotwork-surface` content world: page scripts cannot call these functions,
/// read this world's expandos, or reach `messageHandlers.dotworkSurface`. Every intent requires a
/// trusted (user-generated) event; Swift re-validates origin, frame and geometry.
private let surfaceBridgeScript = """
(function() {
  if (window.__dwNativeBridgeInstalled) return;
  window.__dwNativeBridgeInstalled = true;

  var styleEl = document.createElement('style');
  styleEl.textContent =
    'html { background-color: #0f1216 !important; background-image: radial-gradient(rgba(255,255,255,0.065) 1px, transparent 1px); background-size: 20px 20px; overflow: hidden !important; touch-action: none; -webkit-user-select: none; user-select: none; }' +
    'body { background: transparent !important; margin: 0 !important; padding: 72px 320px 92px 296px !important; box-sizing: border-box !important; min-width: max-content !important; min-height: 100vh !important; }' +
    '#dw-standalone-hud { display: none !important; }' +
    '#dw-surface-root { display: inline-block; min-width: max-content; }';
  (document.head || document.documentElement).appendChild(styleEl);

  function post(msg) { window.webkit.messageHandlers.dotworkSurface.postMessage(msg); }

  var S = { tool: 'select', interact: false, selected: [], minZoom: \(DesignerWorkspaceConstants.minStageZoom), maxZoom: \(DesignerWorkspaceConstants.maxStageZoom) };
  var zoom = 0.85, panX = 0, panY = 0, hostView = null, sentView = null;
  var commitTimer = 0, gesturing = false, pinching = false, pinchScale = 1;
  var drag = null, suppressClick = false, editing = null, lastX = 0, lastY = 0;
  var box = null, hoverBox = null, badge = null, ghost = null, handles = [];
  var currentId = null;

  function overlayDiv(id, css) {
    var d = document.createElement('div');
    d.id = id;
    d.style.cssText = 'position:fixed;z-index:2147483645;box-sizing:border-box;display:none;' + css;
    document.documentElement.appendChild(d);
    return d;
  }

  function ensureOverlay() {
    if (box) return;
    hoverBox = overlayDiv('__dw_native_hover_box', 'pointer-events:none;border:1px solid rgba(133,174,209,0.55);border-radius:3px;');
    box = overlayDiv('__dw_native_sel_box', 'pointer-events:none;z-index:2147483646;border:2px solid #85aed1;border-radius:3px;box-shadow:0 0 0 1px rgba(15,18,22,0.55);');
    badge = overlayDiv('__dw_native_sel_badge', 'pointer-events:none;z-index:2147483647;background:#85aed1;color:#0f1216;font:700 10px/1.2 ui-monospace,SFMono-Regular,monospace;padding:2px 6px;border-radius:4px;white-space:nowrap;');
    ghost = overlayDiv('__dw_native_ghost', 'pointer-events:none;border:1px dashed #85aed1;background:rgba(133,174,209,0.08);');
    [[1, 0, 'ew-resize'], [0, 1, 'ns-resize'], [1, 1, 'nwse-resize']].forEach(function(a) {
      var h = overlayDiv('', 'pointer-events:auto;z-index:2147483647;width:8px;height:8px;background:#0f1216;border:1.5px solid #85aed1;border-radius:2px;cursor:' + a[2] + ';');
      h.__dwAxis = a; // expando lives only in this world; page cannot forge it
      handles.push(h);
    });
  }

  function place(el, l, t, w, h) {
    el.style.display = 'block';
    el.style.left = l + 'px';
    el.style.top = t + 'px';
    el.style.width = Math.max(2, w) + 'px';
    el.style.height = Math.max(2, h) + 'px';
  }

  function hide(el) { if (el) el.style.display = 'none'; }

  function root() { return document.getElementById('dw-surface-root'); }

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

  // Nearest tagged ancestor. virtOnly: mutation intents carry virtIds, never source ids.
  function hitOf(el, virtOnly) {
    for (; el && el !== document && el.getAttribute; el = el.parentNode) {
      var v = el.getAttribute('data-pc-virt-id') || (virtOnly ? null : el.getAttribute('data-pc-source-id'));
      if (v) return { id: v, el: el };
    }
    return null;
  }

  function isTextLeaf(el) { return el.children.length === 0 && (el.textContent || '').trim().length > 0; }

  function editable() { return !S.interact && S.tool === 'select'; }

  function updateHighlight(scrollIntoViewIfNeeded) {
    ensureOverlay();
    var el = currentId ? findElByVirtId(currentId) : null;
    if (!el) {
      hide(box); hide(badge); handles.forEach(hide);
      return;
    }
    var r = el.getBoundingClientRect();
    if (scrollIntoViewIfNeeded && (r.bottom < 0 || r.top > window.innerHeight || r.right < 0 || r.left > window.innerWidth)) {
      panX += window.innerWidth / 2 - (r.left + r.width / 2);
      panY += window.innerHeight / 2 - (r.top + r.height / 2);
      applyView();
      commitSoon(0);
      return;
    }
    place(box, r.left, r.top, r.width, r.height);
    var label = el.getAttribute('data-pc-name') || el.tagName.toLowerCase();
    badge.textContent = label + ' · ' + Math.round(r.width) + ' × ' + Math.round(r.height);
    badge.style.display = 'block';
    badge.style.left = Math.max(4, r.left) + 'px';
    badge.style.top = Math.max(4, r.top - 22) + 'px';
    var showHandles = editable() && el.hasAttribute('data-pc-virt-id');
    handles.forEach(function(h) {
      if (!showHandles) return hide(h);
      var a = h.__dwAxis;
      place(h, (a[0] ? r.right : r.left + r.width / 2) - 4, (a[1] ? r.bottom : r.top + r.height / 2) - 4, 8, 8);
    });
  }

  // ---- Viewport: translate + scale on the surface root; commit only when a gesture settles.
  // Bounds come from DesignerWorkspaceConstants via __dwSync (minZoom/maxZoom).
  function clampZoom(z) { return Math.max(S.minZoom, Math.min(S.maxZoom, Number(z) || zoom)); }

  // Untransformed layout origin of the root (transforms don't affect offsets).
  function layoutOrigin(el) {
    var x = 0, y = 0;
    for (; el; el = el.offsetParent) { x += el.offsetLeft; y += el.offsetTop; }
    return [x, y];
  }

  // Host world space: screen = world * zoom + pan, where world is document layout space, so the
  // root (world origin = its natural layout origin o) renders at o*zoom + pan — at pan 0 / zoom 1
  // exactly where the document places it.
  function applyView() {
    var r = root();
    if (r) {
      var o = layoutOrigin(r);
      r.style.zoom = '';
      r.style.transformOrigin = '0 0';
      r.style.transform = 'translate(' + (panX + o[0] * (zoom - 1)) + 'px,' + (panY + o[1] * (zoom - 1)) + 'px) scale(' + zoom + ')';
    }
    requestAnimationFrame(function() { updateHighlight(false); });
  }

  function commitSoon(delay) {
    gesturing = true;
    clearTimeout(commitTimer);
    commitTimer = setTimeout(function() {
      gesturing = false;
      var v = [zoom, panX, panY].join();
      if (v === sentView) return;
      sentView = v;
      post({ type: 'viewport', zoom: zoom, x: panX, y: panY });
    }, delay);
  }

  function zoomAt(z, cx, cy) {
    var r = root();
    if (!r) return;
    z = clampZoom(z);
    // Keep the world point under the cursor fixed: world = (screen - pan) / zoom.
    var k = z / zoom;
    panX += (cx - panX) * (1 - k);
    panY += (cy - panY) * (1 - k);
    zoom = z;
    applyView();
  }

  window.__dwSync = function(s) {
    S.tool = String(s.tool || 'select');
    S.interact = Boolean(s.interact);
    S.selected = Array.isArray(s.selected) ? s.selected : [];
    var lo = Number(s.minZoom), hi = Number(s.maxZoom);
    if (lo > 0 && hi >= lo && isFinite(hi)) { S.minZoom = lo; S.maxZoom = hi; }
    if (S.interact && editing) endEdit(false);
    var z = clampZoom(s.zoom), px = Number(s.pan && s.pan[0]) || 0, py = Number(s.pan && s.pan[1]) || 0;
    var v = [z, px, py].join();
    if (v !== hostView) {
      hostView = v;
      if (!gesturing && !drag) { zoom = z; panX = px; panY = py; sentView = v; applyView(); }
    }
    var id = s.highlight || null, changed = currentId !== id;
    currentId = id;
    updateHighlight(changed);
  };

  window.addEventListener('wheel', function(e) {
    if (!e.isTrusted) return;
    var zooming = e.ctrlKey || e.metaKey;
    if (S.interact && !zooming) return;
    e.preventDefault();
    if (pinching) return;
    var unit = e.deltaMode === 1 ? 16 : (e.deltaMode === 2 ? window.innerHeight : 1);
    if (zooming) {
      zoomAt(zoom * Math.exp(-e.deltaY * unit * 0.01), e.clientX, e.clientY);
    } else {
      panX -= e.deltaX * unit;
      panY -= e.deltaY * unit;
      applyView();
    }
    commitSoon(160);
  }, { passive: false, capture: true });

  // WebKit trackpad / touch pinch.
  document.addEventListener('gesturestart', function(e) {
    if (!e.isTrusted) return;
    e.preventDefault();
    pinching = true; gesturing = true; pinchScale = 1;
  }, true);
  document.addEventListener('gesturechange', function(e) {
    if (!e.isTrusted || !pinching) return;
    e.preventDefault();
    var s = Number(e.scale) || 1;
    zoomAt(zoom * s / pinchScale, e.clientX == null ? lastX : e.clientX, e.clientY == null ? lastY : e.clientY);
    pinchScale = s;
  }, true);
  document.addEventListener('gestureend', function(e) {
    if (!e.isTrusted || !pinching) return;
    e.preventDefault();
    pinching = false;
    commitSoon(0);
  }, true);

  // ---- Pointer gestures: pan, marquee, insert, move, resize.
  window.addEventListener('pointerdown', function(e) {
    lastX = e.clientX; lastY = e.clientY;
    suppressClick = false;
    if (!e.isTrusted || !e.isPrimary || (editing && editing.el.contains(e.target))) return;
    var mode, hit = null;
    if (e.button === 1 || (e.button === 0 && !S.interact && S.tool === 'hand')) mode = 'pan';
    else if (e.button !== 0 || S.interact) return;
    else if (e.target.__dwAxis) mode = 'resize';
    else if (S.tool === 'box' || S.tool === 'text') mode = 'insert';
    else if (S.tool !== 'select') return;
    else {
      hit = hitOf(e.target, true);
      mode = hit && S.selected.indexOf(hit.id) >= 0 ? 'move' : 'marquee';
    }
    if (mode === 'resize') {
      var el = findElByVirtId(currentId);
      var vid = el && el.getAttribute('data-pc-virt-id');
      if (!vid) return;
      hit = { id: vid, el: el, rect: el.getBoundingClientRect(), axis: e.target.__dwAxis };
    }
    if (editing) endEdit(true);
    drag = { mode: mode, hit: hit, x0: e.clientX, y0: e.clientY, panX: panX, panY: panY, moved: false };
    if (mode !== 'marquee') e.preventDefault();
  }, true);

  window.addEventListener('pointermove', function(e) {
    lastX = e.clientX; lastY = e.clientY;
    var d = drag;
    if (!d || !e.isTrusted || !e.isPrimary) return;
    var dx = e.clientX - d.x0, dy = e.clientY - d.y0;
    if (!d.moved && Math.abs(dx) + Math.abs(dy) < 4) return;
    d.moved = true;
    e.preventDefault();
    ensureOverlay();
    if (d.mode === 'pan') {
      gesturing = true;
      panX = d.panX + dx; panY = d.panY + dy;
      applyView();
    } else if (d.mode === 'resize') {
      var r = d.hit.rect;
      place(ghost, r.left, r.top, Math.max(1, r.width + dx * d.hit.axis[0]), Math.max(1, r.height + dy * d.hit.axis[1]));
    } else if (d.mode === 'move') {
      var m = d.hit.el.getBoundingClientRect();
      place(ghost, m.left + dx, m.top + dy, m.width, m.height);
    } else {
      place(ghost, Math.min(d.x0, e.clientX), Math.min(d.y0, e.clientY), Math.abs(dx), Math.abs(dy));
    }
  }, true);

  window.addEventListener('pointercancel', function() { drag = null; hide(ghost); }, true);

  window.addEventListener('pointerup', function(e) {
    var d = drag;
    if (!d || !e.isTrusted || !e.isPrimary) return;
    drag = null;
    hide(ghost);
    var x = e.clientX, y = e.clientY, dx = x - d.x0, dy = y - d.y0;
    if (d.moved || d.mode === 'insert') suppressClick = true;
    if (d.mode === 'pan') { if (d.moved) commitSoon(0); return; }
    if (d.mode === 'insert') {
      var parent = hitOf(document.elementFromPoint(d.x0, d.y0), true);
      while (parent && isTextLeaf(parent.el)) parent = hitOf(parent.el.parentNode, true);
      post({ type: 'insert', parent: parent ? parent.id : null, tool: S.tool,
             w: d.moved ? Math.abs(dx) / zoom : 0, h: d.moved ? Math.abs(dy) / zoom : 0 });
      return;
    }
    if (!d.moved) return; // plain click → click handler selects
    if (d.mode === 'marquee') {
      post({ type: 'marquee', ids: inside(Math.min(d.x0, x), Math.min(d.y0, y), Math.max(d.x0, x), Math.max(d.y0, y)), additive: e.shiftKey });
    } else if (d.mode === 'resize') {
      var r = d.hit.rect;
      post({ type: 'resize', id: d.hit.id,
             w: Math.max(1, r.width + dx * d.hit.axis[0]) / zoom, h: Math.max(1, r.height + dy * d.hit.axis[1]) / zoom });
    } else if (d.mode === 'move') {
      var t = dropTarget(x, y, d.hit.el);
      if (t) post({ type: 'move', id: d.hit.id, target: t.id, position: t.position });
    }
  }, true);

  // Outermost tagged elements fully inside the client rect.
  function inside(l, t, r, b) {
    var out = [];
    (function walk(el) {
      for (var c = el.firstElementChild; c; c = c.nextElementSibling) {
        var id = c.getAttribute('data-pc-virt-id');
        if (id) {
          var q = c.getBoundingClientRect();
          if (q.width + q.height > 0 && q.left >= l && q.right <= r && q.top >= t && q.bottom <= b) { out.push(id); continue; }
        }
        walk(c);
      }
    })(root() || document.body);
    return out;
  }

  function dropTarget(x, y, dragged) {
    var els = document.elementsFromPoint(x, y);
    for (var i = 0; i < els.length; i++) {
      if (dragged.contains(els[i])) continue;
      var hit = hitOf(els[i], true);
      if (!hit) continue;
      var b = hit.el.getBoundingClientRect(), f = (y - b.top) / Math.max(1, b.height);
      var position = !isTextLeaf(hit.el) && f > 0.25 && f < 0.75 ? 'inside' : (f < 0.5 ? 'before' : 'after');
      return { id: hit.id, position: position };
    }
    return null;
  }

  // ---- Inline text editing: double-click a text leaf; Enter/blur commits, Escape cancels.
  function endEdit(commit) {
    var ed = editing;
    if (!ed) return;
    editing = null; // cleared first: Enter + blur can never double-send
    var el = ed.el, value = el.textContent;
    var changed = commit && value !== ed.original;
    // Restore the exact pre-edit DOM: attributes, inline styles, and (unless committed) children.
    if (ed.editableAttr === null) el.removeAttribute('contenteditable');
    else el.setAttribute('contenteditable', ed.editableAttr);
    el.style.webkitUserSelect = ed.userSelect[0];
    el.style.userSelect = ed.userSelect[1];
    if (!changed) el.replaceChildren.apply(el, ed.children);
    var sel = window.getSelection();
    if (sel && el.contains(sel.anchorNode)) sel.removeAllRanges();
    if (document.activeElement === el) el.blur();
    if (changed) post({ type: 'setText', id: ed.id, value: value });
  }

  document.addEventListener('dblclick', function(e) {
    if (!e.isTrusted || !editable()) return;
    var hit = hitOf(e.target, true);
    if (!hit || !isTextLeaf(hit.el)) return;
    e.preventDefault();
    e.stopPropagation();
    if (editing) endEdit(true);
    editing = {
      id: hit.id, el: hit.el, original: hit.el.textContent,
      children: Array.prototype.map.call(hit.el.childNodes, function(n) { return n.cloneNode(true); }),
      editableAttr: hit.el.getAttribute('contenteditable'),
      userSelect: [hit.el.style.webkitUserSelect, hit.el.style.userSelect]
    };
    hit.el.setAttribute('contenteditable', 'plaintext-only');
    hit.el.style.webkitUserSelect = hit.el.style.userSelect = 'text';
    hit.el.focus();
    var range = document.createRange();
    range.selectNodeContents(hit.el);
    var sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  }, true);

  document.addEventListener('keydown', function(e) {
    if (!editing || !e.isTrusted) return;
    if (e.key === 'Escape' || (e.key === 'Enter' && !e.shiftKey)) {
      e.preventDefault();
      e.stopPropagation();
      endEdit(e.key === 'Enter');
    }
  }, true);

  document.addEventListener('focusout', function(e) {
    if (editing && e.isTrusted && e.target === editing.el) endEdit(true);
  }, true);

  // ---- Hover + click-to-select (original behaviour).
  document.addEventListener('mousemove', function(e) {
    ensureOverlay();
    var hit = drag || S.interact ? null : hitOf(e.target, false);
    if (hit && hit.id !== currentId) {
      var r = hit.el.getBoundingClientRect();
      place(hoverBox, r.left, r.top, r.width, r.height);
    } else {
      hide(hoverBox);
    }
  }, true);

  document.addEventListener('click', function(e) {
    if (!e.isTrusted || S.interact) return;
    if (suppressClick || S.tool !== 'select' || e.target.__dwAxis || (editing && editing.el.contains(e.target))) {
      suppressClick = false;
      if (!editing || !editing.el.contains(e.target)) { e.preventDefault(); e.stopPropagation(); }
      return;
    }
    var hit = hitOf(e.target, false);
    e.preventDefault();
    e.stopPropagation();
    if (hit) {
      currentId = hit.id;
      updateHighlight(false);
    }
    post({ type: 'select', virtId: hit ? hit.id : null, additive: hit ? Boolean(e.shiftKey) : false });
  }, true);

  window.addEventListener('scroll', function() { updateHighlight(false); }, true);
  window.addEventListener('resize', function() { updateHighlight(false); });

  // ---- Fit: report settled world content bounds (debounced; ResizeObserver ignores transforms).
  var sentBounds = null, boundsTimer = 0;
  function reportBounds() {
    clearTimeout(boundsTimer);
    boundsTimer = setTimeout(function() {
      var r = root();
      if (!r || !(r.offsetWidth > 0 && r.offsetHeight > 0)) return;
      var o = layoutOrigin(r);
      var key = [o[0], o[1], r.offsetWidth, r.offsetHeight].join();
      if (key === sentBounds) return;
      sentBounds = key;
      post({ type: 'contentBounds', x: o[0], y: o[1], w: r.offsetWidth, h: r.offsetHeight });
    }, 150);
  }
  if (window.ResizeObserver && root()) new ResizeObserver(reportBounds).observe(root());
  window.addEventListener('load', reportBounds);
  reportBounds();

  // ---- CSS scrub preview: one scalar via setProperty; exact original restored (no cssText).
  var scrubSaved = null;
  function restoreScrub() {
    var s = scrubSaved;
    scrubSaved = null;
    if (!s) return;
    if (s.value) s.el.style.setProperty(s.prop, s.value, s.priority);
    else s.el.style.removeProperty(s.prop);
    if (!s.hadStyle && !s.el.getAttribute('style')) s.el.removeAttribute('style');
    requestAnimationFrame(function() { updateHighlight(false); });
  }
  window.__dwScrub = function(op, id, prop, value) {
    if (typeof id !== 'string' || typeof prop !== 'string' || !/^-?[a-zA-Z][a-zA-Z0-9-]*$/.test(prop)) return;
    if (op === 'restore') return restoreScrub();
    // Committed: still restore the original inline style; the server render (if accepted) supersedes it,
    // and a rejected commit can't leave a stale override behind.
    if (op === 'release') return restoreScrub();
    if (op !== 'apply' || typeof value !== 'string' || value.length > 64 || /[;{}<>]/.test(value)) return;
    if (!scrubSaved || scrubSaved.id !== id || scrubSaved.prop !== prop) {
      restoreScrub();
      var el = document.querySelector('[data-pc-virt-id="' + CSS.escape(id) + '"]');
      if (!el) return;
      scrubSaved = { id: id, prop: prop, el: el, hadStyle: el.hasAttribute('style'),
                     value: el.style.getPropertyValue(prop), priority: el.style.getPropertyPriority(prop) };
    }
    scrubSaved.el.style.setProperty(prop, value);
    requestAnimationFrame(function() { updateHighlight(false); });
  };
})();
"""

private struct IsolatedWebStageRepresentable: WebStageRepresentableBase {
    let url: URL
    let allowedOrigin: URL?
    let selectedVirtId: String?
    let zoom: Double
    let revision: UInt64
    let input: NativeCanvasInput
    let onSelectVirtId: (@MainActor (String?, Bool) -> Void)?

    func makeCoordinator() -> Coordinator {
        Coordinator(allowedOrigin: allowedOrigin, input: input, onSelectVirtId: onSelectVirtId)
    }

    #if os(macOS)
    func makeNSView(context: Context) -> WKWebView {
        let view = makeConfiguredWebView(coordinator: context.coordinator)
        sync(context.coordinator, view)
        return view
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {
        sync(context.coordinator, nsView)
    }

    static func dismantleNSView(_ nsView: WKWebView, coordinator: Coordinator) {
        coordinator.detachScrub()
    }
    #elseif os(iOS)
    func makeUIView(context: Context) -> WKWebView {
        let view = makeConfiguredWebView(coordinator: context.coordinator)
        sync(context.coordinator, view)
        return view
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {
        sync(context.coordinator, uiView)
    }

    static func dismantleUIView(_ uiView: WKWebView, coordinator: Coordinator) {
        coordinator.detachScrub()
    }
    #endif

    private func sync(_ coordinator: Coordinator, _ webView: WKWebView) {
        coordinator.allowedOrigin = allowedOrigin
        coordinator.input = input
        coordinator.onSelectVirtId = onSelectVirtId
        coordinator.attachScrub(input.cssScrub, webView: webView)
        coordinator.sync(url: url, selectedVirtId: selectedVirtId, zoom: zoom, revision: revision, in: webView)
    }

    private func makeConfiguredWebView(coordinator: Coordinator) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let ucc = WKUserContentController()
        ucc.addUserScript(WKUserScript(
            source: surfaceBridgeScript,
            injectionTime: .atDocumentEnd,
            forMainFrameOnly: true,
            in: coordinator.world
        ))
        ucc.add(coordinator, contentWorld: coordinator.world, name: Coordinator.handlerName)
        config.userContentController = ucc
        let webView = WKWebView(frame: .zero, configuration: config)
        #if os(macOS)
        webView.setValue(false, forKey: "drawsBackground")
        #elseif os(iOS)
        webView.scrollView.isScrollEnabled = false // the bridge owns pan/zoom
        #endif
        webView.navigationDelegate = coordinator
        return webView
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
        static let handlerName = "dotworkSurface"
        let world: WKContentWorld
        var allowedOrigin: URL?
        var input: NativeCanvasInput
        var onSelectVirtId: (@MainActor (String?, Bool) -> Void)?
        private var lastLoadedURL: URL?
        private var lastRevision: UInt64 = 0
        private var state = "{}"
        private var appliedState: String?
        private var lastContentBounds: CGRect?
        private weak var attachedScrub: NativeCssScrub?
        private static let scrubHostKey = "html"

        init(allowedOrigin: URL?, input: NativeCanvasInput, onSelectVirtId: (@MainActor (String?, Bool) -> Void)?) {
            self.world = WKContentWorld.world(name: "dotwork-surface")
            self.allowedOrigin = allowedOrigin
            self.input = input
            self.onSelectVirtId = onSelectVirtId
        }

        func sync(url: URL, selectedVirtId: String?, zoom: Double, revision: UInt64, in webView: WKWebView) {
            state = Self.stateJSON(selectedVirtId: selectedVirtId, zoom: zoom, input: input)
            // Any revision change reloads (including 0 → 1); first load is driven by the URL change.
            if lastLoadedURL != url || revision != lastRevision {
                guard DotworkWebSurfacePolicy.shouldAllowNavigation(url: url, allowedOrigin: allowedOrigin) else {
                    return
                }
                lastLoadedURL = url
                lastRevision = revision
                appliedState = nil
                var req = URLRequest(url: url)
                req.cachePolicy = .reloadIgnoringLocalCacheData
                webView.load(req)
            } else {
                push(to: webView)
            }
        }

        /// Pushes highlight/viewport/tool state only when it changed (no per-update JS).
        private func push(to webView: WKWebView) {
            guard state != appliedState else { return }
            appliedState = state
            webView.evaluateJavaScript("window.__dwSync && window.__dwSync(\(state));", in: nil, in: world, completionHandler: nil)
        }

        private static func stateJSON(selectedVirtId: String?, zoom: Double, input: NativeCanvasInput) -> String {
            func finite(_ v: Double, _ fallback: Double) -> Double { v.isFinite ? v : fallback }
            let object: [String: Any] = [
                "highlight": selectedVirtId ?? NSNull(),
                "zoom": min(max(finite(zoom, 1), DesignerWorkspaceConstants.minStageZoom), DesignerWorkspaceConstants.maxStageZoom),
                "minZoom": DesignerWorkspaceConstants.minStageZoom,
                "maxZoom": DesignerWorkspaceConstants.maxStageZoom,
                "pan": [finite(Double(input.pan.x), 0), finite(Double(input.pan.y), 0)],
                "tool": input.tool,
                "interact": input.interact,
                "selected": input.selectedIds,
            ]
            guard JSONSerialization.isValidJSONObject(object),
                  let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]),
                  let json = String(data: data, encoding: .utf8) else { return "{}" }
            return json
        }

        /// Settled root size from the bridge → `input.onContentBounds` (deduped, finite only).
        private func reportContentBounds(_ body: [String: Any]) {
            func number(_ key: String) -> Double? { (body[key] as? NSNumber)?.doubleValue }
            guard let x = number("x"), let y = number("y"), let w = number("w"), let h = number("h"),
                  let rect = NativeCanvasInput.validContentBounds(CGRect(x: x, y: y, width: w, height: h)),
                  rect != lastContentBounds else { return }
            lastContentBounds = rect
            input.onContentBounds?(rect)
        }

        // MARK: CSS scrub host (scalar preview via isolated-world arguments; no script text built from values)

        func attachScrub(_ scrub: NativeCssScrub?, webView: WKWebView) {
            if attachedScrub !== scrub { attachedScrub?.detachHost(Self.scrubHostKey) }
            attachedScrub = scrub
            scrub?.attachHost(Self.scrubHostKey) { [weak self, weak webView] command in
                guard let self, let webView else { return }
                self.applyScrub(command, in: webView)
            }
        }

        /// View going away: cancel any live scrub (restores originals) and stop hosting.
        func detachScrub() {
            attachedScrub?.cancel()
            attachedScrub?.detachHost(Self.scrubHostKey)
            attachedScrub = nil
        }

        private func applyScrub(_ command: NativeCssScrub.HostCommand, in webView: WKWebView) {
            let args: [String: Any]
            switch command {
            case let .apply(id, property, value): args = ["op": "apply", "id": id, "prop": property, "value": value]
            case let .restore(id, property): args = ["op": "restore", "id": id, "prop": property, "value": ""]
            case let .release(id, property): args = ["op": "release", "id": id, "prop": property, "value": ""]
            }
            webView.callAsyncJavaScript(
                "window.__dwScrub && window.__dwScrub(op, id, prop, value);",
                arguments: args, in: nil, in: world, completionHandler: nil
            )
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            appliedState = nil
            push(to: webView)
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
            let origin = message.frameInfo.securityOrigin
            guard message.name == Self.handlerName,
                  message.world == world,
                  DotworkWebSurfacePolicy.isTrustedMessageOrigin(
                      isMainFrame: message.frameInfo.isMainFrame,
                      scheme: origin.`protocol`, host: origin.host, port: origin.port, allowedOrigin: allowedOrigin
                  ),
                  let body = message.body as? [String: Any],
                  let type = body["type"] as? String else { return }
            if type == "select" {
                onSelectVirtId?(body["virtId"] as? String, (body["additive"] as? Bool) ?? false)
            } else if type == "contentBounds" {
                reportContentBounds(body)
            } else if let action = Self.action(type: type, body: body) {
                input.emit(action)
            }
        }

        /// Decodes a bridge message; `NativeCanvasInput.emit` re-validates geometry and IDs.
        private static func action(type: String, body: [String: Any]) -> NativeCanvasAction? {
            func number(_ key: String) -> Double? { (body[key] as? NSNumber)?.doubleValue }
            func string(_ key: String) -> String? { body[key] as? String }
            func size() -> CGSize? {
                guard let w = number("w"), let h = number("h") else { return nil }
                return CGSize(width: w, height: h)
            }
            switch type {
            case "viewport":
                guard let zoom = number("zoom"), let x = number("x"), let y = number("y") else { return nil }
                return .viewport(zoom: zoom, pan: CGPoint(x: x, y: y))
            case "marquee":
                guard let ids = body["ids"] as? [String] else { return nil }
                return .marquee(ids: ids, additive: (body["additive"] as? Bool) ?? false)
            case "insert":
                guard let tool = string("tool"), let size = size() else { return nil }
                return .insert(parent: string("parent"), tool: tool, size: size)
            case "resize":
                guard let id = string("id"), let size = size() else { return nil }
                return .resize(id: id, size: size)
            case "move":
                guard let id = string("id"), let target = string("target"), let position = string("position") else { return nil }
                return .move(id: id, target: target, position: position)
            case "setText":
                guard let id = string("id"), let value = string("value") else { return nil }
                return .setText(id: id, value: value)
            default:
                return nil
            }
        }
    }
}

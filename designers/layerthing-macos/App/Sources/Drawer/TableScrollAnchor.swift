import AppKit
import SwiftUI

/// Keeps the rows on screen where they are when new rows arrive above them, while the table is scrolled
/// down. At the top, new rows push in as they come. SwiftUI's Table has no scroll anchor of its own, so
/// this sits behind the table, finds its NSTableView, and puts the scroll back after each change.
struct TableScrollAnchor: NSViewRepresentable {
    /// The table's row ids, in order.
    let ids: [AnyHashable]

    func makeNSView(context: Context) -> TableScrollAnchorView { TableScrollAnchorView() }

    func updateNSView(_ view: TableScrollAnchorView, context: Context) { view.rowsChanged(ids) }
}

final class TableScrollAnchorView: NSView {
    private weak var table: NSTableView?
    private var ids: [AnyHashable] = []
    /// The first row on screen and how far its top sits above the top of the view. Nil at the top.
    private var anchor: (id: AnyHashable, offset: CGFloat)?

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        DispatchQueue.main.async { [weak self] in self?.record() }
    }

    func rowsChanged(_ fresh: [AnyHashable]) {
        guard fresh != ids else { return }
        let held = anchor
        ids = fresh
        // The table takes its new rows in the same update; put the scroll back once it has.
        DispatchQueue.main.async { [weak self] in self?.restore(held) }
    }

    private func restore(_ held: (id: AnyHashable, offset: CGFloat)?) {
        guard let table = findTable(), let scroll = table.enclosingScrollView else { return }
        if let held, table.numberOfRows == ids.count, let row = ids.firstIndex(of: held.id) {
            let clip = scroll.contentView
            let y = table.rect(ofRow: row).minY - held.offset
            clip.scroll(to: clip.constrainBoundsRect(NSRect(origin: NSPoint(x: clip.bounds.minX, y: y), size: clip.bounds.size)).origin)
            scroll.reflectScrolledClipView(clip)
        }
        record()
    }

    @objc private func scrolled() { record() }

    private func record() {
        guard let table = findTable(), let clip = table.enclosingScrollView?.contentView else { return }
        // Mid-update the table and the ids can disagree for a moment; keep the last anchor until they match.
        guard table.numberOfRows == ids.count, !ids.isEmpty else { return }
        let visible = clip.documentVisibleRect
        if visible.minY <= table.rect(ofRow: 0).minY + 0.5 {
            anchor = nil
            return
        }
        let row = table.row(at: NSPoint(x: visible.midX, y: visible.minY + 0.5))
        guard ids.indices.contains(row) else { return }
        anchor = (ids[row], table.rect(ofRow: row).minY - visible.minY)
    }

    /// The table this view sits behind: the nearest NSTableView that overlaps it.
    private func findTable() -> NSTableView? {
        if let table, table.window != nil { return table }
        guard window != nil else { return nil }
        let frame = convert(bounds, to: nil)
        var ancestor = superview
        while let view = ancestor {
            if let found = Self.table(in: view, overlapping: frame) {
                table = found
                if let clip = found.enclosingScrollView?.contentView {
                    clip.postsBoundsChangedNotifications = true
                    NotificationCenter.default.addObserver(self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: clip)
                }
                return found
            }
            ancestor = view.superview
        }
        return nil
    }

    private static func table(in view: NSView, overlapping frame: NSRect) -> NSTableView? {
        if let table = view as? NSTableView, let scroll = table.enclosingScrollView,
           scroll.convert(scroll.bounds, to: nil).intersects(frame) {
            return table
        }
        for subview in view.subviews {
            if let table = table(in: subview, overlapping: frame) { return table }
        }
        return nil
    }
}

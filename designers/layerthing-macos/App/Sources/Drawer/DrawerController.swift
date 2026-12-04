import AppKit
import SwiftUI

/// The board's pane: the board on top, the drawer below with its Graph, Activity and Log tabs.
/// The drawer starts closed in each new window and opens to the height the designer last dragged it to and the
/// tab it last had, across launches. It slides open and closed like the sidebar, except under Reduce
/// Motion. The window controller owns the menu items that drive it.
final class DrawerController: NSSplitViewController {
    static let heightKey = "DrawerHeight"
    /// Where the height was kept before the drawer had its own name. Read once and moved.
    static let oldHeightKey = "GraphDrawerHeight"
    static let defaultHeight: CGFloat = 320
    /// The board keeps at least this much when the drawer opens.
    static let boardMinimum: CGFloat = 200

    private let boardItem: NSSplitViewItem
    private let drawerItem: NSSplitViewItem
    private let state: DrawerState
    private let defaults: UserDefaults
    /// The drawer is moving because of code, not the designer's drag: don't save its height.
    private var adjusting = false

    init(board: NSViewController, model: BoardModel, defaults: UserDefaults = .standard) {
        let state = DrawerState()
        self.state = state
        self.defaults = defaults
        Self.moveOldHeight(in: defaults)
        let pane = NSHostingController(rootView: DrawerPane(board: model, state: state))
        // No size of its own: the hosting view's fitting-size constraints outrank the divider, so the
        // drawer would open at its content's height instead of the remembered one.
        pane.sizingOptions = []
        drawerItem = NSSplitViewItem(viewController: pane)
        boardItem = NSSplitViewItem(viewController: board)
        super.init(nibName: nil, bundle: nil)
        splitView.isVertical = false
        splitView.dividerStyle = .thin
        boardItem.minimumThickness = Self.boardMinimum
        drawerItem.canCollapse = true
        drawerItem.minimumThickness = 140
        // Above the board's, so a window resize grows the board and leaves the drawer's height alone.
        drawerItem.holdingPriority = NSLayoutConstraint.Priority(NSLayoutConstraint.Priority.defaultLow.rawValue + 10)
        drawerItem.isCollapsed = true
        addSplitViewItem(boardItem)
        addSplitViewItem(drawerItem)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// The tab the drawer shows, or will show when it opens.
    var selectedTab: DrawerTab {
        get { state.tab }
        set { state.tab = newValue }
    }

    /// A tab's shortcut: open the drawer on that tab and move the focus into it, or close the drawer
    /// when that tab is already showing.
    func showTab(_ tab: DrawerTab) {
        if isDrawerShown, state.tab == tab {
            isDrawerShown = false
        } else {
            openTab(tab)
        }
    }

    /// Open the drawer on a tab and move the focus into it. Never closes it (Show Log, the error count).
    func openTab(_ tab: DrawerTab) {
        state.tab = tab
        isDrawerShown = true
        focusDrawer()
    }

    var isDrawerShown: Bool {
        get { !drawerItem.isCollapsed }
        set { setShown(newValue, animated: true) }
    }

    func setShown(_ shown: Bool, animated: Bool) {
        guard shown != isDrawerShown else { return }
        let animate = animated && view.window?.isVisible == true && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        adjusting = true
        guard shown else {
            if focusIsInDrawer { view.window?.makeFirstResponder(boardItem.viewController.view) }
            collapse(true, animated: animate) { [weak self] in self?.adjusting = false }
            return
        }
        // Read before opening: the split view reports sizes while it opens.
        let height = Self.openingHeight(stored: storedHeight, room: room, minimum: drawerItem.minimumThickness)
        // A collapsed pane opens to the size its view had, so give it the size it should open to.
        let drawerView = drawerItem.viewController.view
        drawerView.setFrameSize(NSSize(width: splitView.bounds.width, height: height))
        collapse(false, animated: animate) { [weak self] in
            guard let self else { return }
            // Land exactly on the height, whatever the split view chose.
            splitView.setPosition(room - height, ofDividerAt: 0)
            // Resize now, while the move still counts as the drawer's own.
            splitView.layoutSubtreeIfNeeded()
            adjusting = false
        }
    }

    private func collapse(_ collapsed: Bool, animated: Bool, then done: @escaping @MainActor () -> Void) {
        guard animated else {
            drawerItem.isCollapsed = collapsed
            splitView.layoutSubtreeIfNeeded()
            done()
            return
        }
        NSAnimationContext.runAnimationGroup { context in
            context.allowsImplicitAnimation = true
            drawerItem.animator().isCollapsed = collapsed
        } completionHandler: {
            MainActor.assumeIsolated { done() }
        }
    }

    /// The split view's height less its divider.
    private var room: CGFloat {
        splitView.layoutSubtreeIfNeeded()
        return splitView.bounds.height - splitView.dividerThickness
    }

    /// The drawer's height when it opens: the stored one, at least its minimum, and leaving the board room.
    static func openingHeight(stored: CGFloat, room: CGFloat, minimum: CGFloat) -> CGFloat {
        max(minimum, min(max(stored, minimum), room - boardMinimum))
    }

    /// Save the height only when the designer drags the divider: a window resize, opening, or closing leaves it.
    override func splitViewDidResizeSubviews(_ notification: Notification) {
        super.splitViewDidResizeSubviews(notification)
        guard Self.isDividerDrag(notification, during: NSApp.currentEvent?.type), !adjusting, isDrawerShown,
              view.window?.inLiveResize != true else { return }
        let height = drawerItem.viewController.view.frame.height
        if height >= drawerItem.minimumThickness { defaults.set(Double(height), forKey: Self.heightKey) }
    }

    /// AppKit names a divider in the notification for any move of it, so it must also come while the
    /// mouse is dragging.
    static func isDividerDrag(_ notification: Notification, during event: NSEvent.EventType?) -> Bool {
        notification.userInfo?["NSSplitViewDividerIndex"] != nil && event == .leftMouseDragged
    }

    /// Move a height saved under the old key to the new one, unless the new one has a height already.
    static func moveOldHeight(in defaults: UserDefaults) {
        guard let old = defaults.object(forKey: oldHeightKey) else { return }
        if defaults.object(forKey: heightKey) == nil { defaults.set(old, forKey: heightKey) }
        defaults.removeObject(forKey: oldHeightKey)
    }

    var storedHeight: CGFloat {
        let saved = defaults.double(forKey: Self.heightKey)
        return saved > 0 ? saved : Self.defaultHeight
    }

    // MARK: Focus

    private var focusIsInDrawer: Bool {
        guard let responder = view.window?.firstResponder as? NSView else { return false }
        return responder.isDescendant(of: drawerItem.viewController.view)
    }

    /// Put the focus in the tab that's showing (the graph, or the table), once SwiftUI has built it.
    private func focusDrawer() {
        DispatchQueue.main.async { [weak self] in
            guard let self, isDrawerShown, let window = view.window else { return }
            if let target = Self.focusTarget(in: drawerItem.viewController.view) { window.makeFirstResponder(target) }
        }
    }

    /// The graph's scroll view or the table, whichever the tab shows.
    private static func focusTarget(in view: NSView) -> NSView? {
        if view is GraphScrollNSView || view is NSTableView { return view }
        for subview in view.subviews {
            if let found = focusTarget(in: subview) { return found }
        }
        return nil
    }
}

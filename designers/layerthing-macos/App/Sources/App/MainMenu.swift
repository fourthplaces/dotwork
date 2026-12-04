import AppKit
import LayerThingEngine

/// The menu bar. Board commands go to the first responder, so the pane being worked in answers them:
/// the board, the graph, the split view (sidebar and dials) and, past those, BoardWindowController.
/// Standard document items (Open Recent, Duplicate, Rename…, Move To…, Revert To) are AppKit's.
enum MainMenu {
    static func make() -> NSMenu {
        let main = NSMenu()
        for menu in [appMenu(), fileMenu(), editMenu(), viewMenu(), canvasMenu(), windowMenu(), helpMenu()] {
            let item = NSMenuItem()
            item.submenu = menu
            main.addItem(item)
        }
        return main
    }

    private static func appMenu() -> NSMenu {
        let menu = NSMenu(title: "LayerThing")
        menu.add("About LayerThing", #selector(NSApplication.orderFrontStandardAboutPanel(_:)))
        menu.addItem(.separator())
        menu.add("Settings…", #selector(AppDelegate.showSettings(_:)), ",")
        menu.addItem(.separator())
        let services = NSMenu(title: "Services")
        menu.add("Services", nil).submenu = services
        NSApp.servicesMenu = services
        menu.addItem(.separator())
        menu.add("Hide LayerThing", #selector(NSApplication.hide(_:)), "h")
        menu.add("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option])
        menu.add("Show All", #selector(NSApplication.unhideAllApplications(_:)))
        menu.addItem(.separator())
        menu.add("Quit LayerThing", #selector(NSApplication.terminate(_:)), "q")
        return menu
    }

    private static func fileMenu() -> NSMenu {
        let menu = NSMenu(title: "File")
        menu.add("New Board", #selector(NSDocumentController.newDocument(_:)), "n")
        menu.add("New Page", #selector(BoardWindowController.newPage(_:)), "N")
        menu.add("Open…", #selector(NSDocumentController.openDocument(_:)), "o")
        // AppKit fills a submenu that holds a Clear Menu item with the recent boards.
        let recent = NSMenu(title: "Open Recent")
        recent.add("Clear Menu", #selector(NSDocumentController.clearRecentDocuments(_:)))
        menu.add("Open Recent", nil).submenu = recent
        menu.addItem(.separator())
        menu.add("Close", #selector(NSWindow.performClose(_:)), "w")
        menu.add("Save…", #selector(NSDocument.save(_:)), "s")
        menu.add("Duplicate", #selector(NSDocument.duplicate(_:)), "S")
        let saveAs = menu.add("Save As…", #selector(NSDocument.saveAs(_:)), "S", [.command, .shift, .option])
        saveAs.isAlternate = true
        menu.add("Rename…", #selector(NSDocument.rename(_:)))
        menu.add("Move To…", #selector(NSDocument.move(_:)))
        // AppKit turns this into the Revert To submenu (Last Saved, Last Opened, Browse All Versions…).
        menu.add("Revert to Saved", #selector(NSDocument.revertToSaved(_:)))
        menu.addItem(.separator())
        menu.add("Save Canvas as PNG…", #selector(BoardWindowController.saveCanvasPNG(_:)), "e")
        menu.add("Print…", #selector(BoardWindowController.printCanvas(_:)), "p")
        return menu
    }

    private static func editMenu() -> NSMenu {
        let menu = NSMenu(title: "Edit")
        menu.add("Undo", Selector(("undo:")), "z")
        menu.add("Redo", Selector(("redo:")), "Z")
        menu.addItem(.separator())
        menu.add("Cut", #selector(NSText.cut(_:)), "x")
        menu.add("Copy", #selector(NSText.copy(_:)), "c")
        menu.add("Paste", #selector(NSText.paste(_:)), "v")
        // No key equivalent: a bare Delete here would beat text fields to the key. The board maps the
        // Delete key itself.
        menu.add("Delete", #selector(NSText.delete(_:)))
        menu.add("Select All", #selector(NSText.selectAll(_:)), "a")
        return menu
    }

    private static func viewMenu() -> NSMenu {
        let menu = NSMenu(title: "View")
        menu.add("Hide Toolbar", #selector(NSWindow.toggleToolbarShown(_:)), "t", [.command, .option])
        menu.add("Customize Toolbar…", #selector(NSWindow.runToolbarCustomizationPalette(_:)))
        menu.addItem(.separator())
        // Titles follow the state: NSSplitViewController retitles Show/Hide Sidebar, BoardSplitViewController
        // retitles Show/Hide Dials, BoardWindowController retitles Show/Hide Drawer.
        menu.add("Show Sidebar", #selector(NSSplitViewController.toggleSidebar(_:)), "s", [.command, .control])
        menu.add("Show Dials", #selector(NSSplitViewController.toggleInspector(_:)), "i", [.command, .control])
        menu.add("Show Drawer", #selector(BoardWindowController.toggleDrawer(_:)), "Y")
        for (index, tab) in BoardWindowController.drawerTabs.enumerated() {
            let item = menu.add(tab.title, #selector(BoardWindowController.showDrawerTab(_:)), tab.key, [.command, .option])
            item.tag = index
            item.indentationLevel = 1
        }
        menu.addItem(.separator())
        // BoardWindowController retitles it Show Board while the graph shows.
        menu.add("Show Graph", #selector(BoardWindowController.toggleGraph(_:)), "g", [.command, .option])
        let up = String(UnicodeScalar(NSUpArrowFunctionKey)!), down = String(UnicodeScalar(NSDownArrowFunctionKey)!)
        menu.add("Show Previous Page", #selector(BoardWindowController.showPreviousPage(_:)), up, [.command, .option])
        menu.add("Show Next Page", #selector(BoardWindowController.showNextPage(_:)), down, [.command, .option])
        menu.addItem(.separator())
        // The board and the graph each answer the zoom actions they support, so zoom follows the focus.
        menu.add("Zoom In", #selector(SharedActions.zoomIn(_:)), "+")
        // ⌘= also zooms in, as in Safari, so the unshifted key works on US keyboards.
        let zoomInAlias = menu.add("Zoom In", #selector(SharedActions.zoomIn(_:)), "=")
        zoomInAlias.isHidden = true
        zoomInAlias.allowsKeyEquivalentWhenHidden = true
        menu.add("Zoom Out", #selector(SharedActions.zoomOut(_:)), "-")
        menu.add("Zoom to Fit", #selector(SharedActions.zoomToFit(_:)), "1")
        menu.add("Zoom to Selection", #selector(SharedActions.zoomToSelection(_:)), "2")
        menu.add("Actual Size", #selector(SharedActions.zoomToActualSize(_:)), "0")
        menu.add("Actual Pixels", #selector(SharedActions.zoomToActualPixels(_:)))
        menu.addItem(.separator())
        menu.add("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control])
        return menu
    }

    private static func canvasMenu() -> NSMenu {
        let menu = NSMenu(title: "Canvas")
        menu.add("Add Look…", #selector(BoardWindowController.addLook(_:)))
        menu.add("Add Web Page…", #selector(BoardWindowController.addWebPage(_:)))
        menu.addItem(.separator())
        menu.add("Duplicate Canvas", #selector(BoardWindowController.duplicateCanvas(_:)), "d")
        menu.add("Reload Canvas", #selector(BoardWindowController.reloadCanvas(_:)), "r")
        menu.add("Roll Dials", #selector(BoardWindowController.rollDials(_:)), "R")
        menu.add("Reset Dials", #selector(BoardWindowController.resetDials(_:)), "r", [.command, .option])
        // BoardWindowController retitles it Unlock All Dials when every dial is locked.
        menu.add("Lock All Dials", #selector(BoardWindowController.lockAllDials(_:)), "L")
        menu.addItem(.separator())
        menu.add("Select Next Canvas", #selector(SharedActions.selectNextCanvas(_:)))
        menu.add("Select Previous Canvas", #selector(SharedActions.selectPreviousCanvas(_:)))
        menu.addItem(.separator())
        let sizes = NSMenu(title: "Size")
        for preset in SizePreset.all { sizes.addItem(sizeItem(preset)) }
        menu.add("Size", nil).submenu = sizes
        menu.addItem(.separator())
        // Its own action, so it never deletes text in a focused field the way Edit ▸ Delete can. Undo
        // brings the canvas back.
        menu.add("Close Canvas", #selector(BoardWindowController.closeCanvas(_:)))
        return menu
    }

    /// A Size ▸ item: the preset's name, then its pixels in secondary text on the same line. One title,
    /// so accessibility reads each size once ("Square 1080 × 1080"); a subtitle read as a second entry.
    static func sizeItem(_ preset: SizePreset) -> NSMenuItem {
        let item = NSMenuItem(title: preset.label, action: #selector(BoardWindowController.resizeCanvas(_:)), keyEquivalent: "")
        let title = NSMutableAttributedString(string: preset.label, attributes: [.font: NSFont.menuFont(ofSize: 0)])
        title.append(NSAttributedString(string: "  \(Int(preset.width)) × \(Int(preset.height))",
                                        attributes: [.font: NSFont.menuFont(ofSize: 0), .foregroundColor: NSColor.secondaryLabelColor]))
        item.attributedTitle = title
        item.representedObject = preset.id
        return item
    }

    private static func windowMenu() -> NSMenu {
        let menu = NSMenu(title: "Window")
        menu.add("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m")
        menu.add("Zoom", #selector(NSWindow.performZoom(_:)))
        menu.addItem(.separator())
        menu.add("Bring All to Front", #selector(NSApplication.arrangeInFront(_:)))
        NSApp.windowsMenu = menu
        return menu
    }

    private static func helpMenu() -> NSMenu {
        let menu = NSMenu(title: "Help")
        menu.add("LayerThing Help", #selector(AppDelegate.showLayerThingHelp(_:)), "?")
        NSApp.helpMenu = menu
        return menu
    }
}

/// Board actions that several responders answer (the board, the graph's scroll view, and
/// BoardWindowController as the fallback), declared once so the menu can name their selectors.
@objc protocol SharedActions {
    func zoomIn(_ sender: Any?)
    func zoomOut(_ sender: Any?)
    func zoomToFit(_ sender: Any?)
    func zoomToSelection(_ sender: Any?)
    func zoomToActualSize(_ sender: Any?)
    func zoomToActualPixels(_ sender: Any?)
    func selectNextCanvas(_ sender: Any?)
    func selectPreviousCanvas(_ sender: Any?)
}

private extension NSMenu {
    /// Add an item. A capital letter as the key means Shift, as in AppKit.
    @discardableResult
    func add(_ title: String, _ action: Selector?, _ key: String = "", _ modifiers: NSEvent.ModifierFlags = .command) -> NSMenuItem {
        let item = addItem(withTitle: title, action: action, keyEquivalent: key)
        if !key.isEmpty { item.keyEquivalentModifierMask = modifiers }
        return item
    }
}

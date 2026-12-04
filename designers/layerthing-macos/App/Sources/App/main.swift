import AppKit

// Before AppKit starts, so it never reads the designer's saved windows in a headless run.
AppDelegate.registerDefaults(headless: AppDelegate.headless)
let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.run()

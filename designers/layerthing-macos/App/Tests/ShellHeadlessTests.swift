import AppKit
import Testing

/// Headless runs stay out of the designer's Open Recent and saved windows.
@MainActor
struct ShellHeadlessTests {
    @Test func aControllerThatKeepsNoRecentsNotesNone() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("shell-recent-\(UUID().uuidString).layerthing")
        try Data("{}".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let documents = BoardDocumentController()
        documents.keepsRecents = false
        documents.noteNewRecentDocumentURL(file)
        #expect(!documents.recentDocumentURLs.contains { $0.standardizedFileURL == file.standardizedFileURL })
    }

    @Test func headlessRunsRegisterThatSavedWindowsAreIgnored() {
        let key = "ApplePersistenceIgnoreState"
        let registered = { UserDefaults.standard.volatileDomain(forName: UserDefaults.registrationDomain)[key] as? Bool }
        AppDelegate.registerDefaults(headless: false)
        #expect(registered() != true)
        AppDelegate.registerDefaults(headless: true)
        #expect(registered() == true)
    }
}

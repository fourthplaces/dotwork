import Foundation
import Testing

/// The look watcher hears when the look folder itself is renamed or deleted, and the canvas says so in one
/// plain wording.
@MainActor
struct FreezeWatcherTests {
    private func folder() throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("lt-freeze-watch-\(UUID().uuidString)")
        let look = root.appendingPathComponent("look")
        try FileManager.default.createDirectory(at: look, withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: look.appendingPathComponent("look.json"))
        return look
    }

    /// Wait on the main actor, where the stream delivers, until `done` or a few seconds pass.
    private func wait(until done: () -> Bool) async {
        for _ in 0..<60 where !done() { try? await Task.sleep(for: .milliseconds(50)) }
    }

    @Test func renamingTheLookFolderIsHeard() async throws {
        let look = try folder()
        defer { try? FileManager.default.removeItem(at: look.deletingLastPathComponent()) }
        var moved = 0
        let token = LookWatcher.shared.watch(look, moved: { moved += 1 }) { _ in }
        defer { LookWatcher.shared.cancel(token) }
        try await Task.sleep(for: .milliseconds(200))
        try FileManager.default.moveItem(at: look, to: look.deletingLastPathComponent().appendingPathComponent("renamed"))
        await wait { moved > 0 }
        #expect(moved > 0)
    }

    @Test func deletingTheLookFolderIsHeard() async throws {
        let look = try folder()
        defer { try? FileManager.default.removeItem(at: look.deletingLastPathComponent()) }
        var moved = 0
        let token = LookWatcher.shared.watch(look, moved: { moved += 1 }) { _ in }
        defer { LookWatcher.shared.cancel(token) }
        try await Task.sleep(for: .milliseconds(200))
        try FileManager.default.removeItem(at: look)
        await wait { moved > 0 }
        #expect(moved > 0)
    }

    @Test func fileChangesStillComeThrough() async throws {
        let look = try folder()
        defer { try? FileManager.default.removeItem(at: look.deletingLastPathComponent()) }
        var heard: Set<String> = []
        let token = LookWatcher.shared.watch(look) { heard.formUnion($0) }
        defer { LookWatcher.shared.cancel(token) }
        try await Task.sleep(for: .milliseconds(200))
        try Data("{ }".utf8).write(to: look.appendingPathComponent("look.json"))
        await wait { heard.contains("look.json") }
        #expect(heard.contains("look.json"))
    }

    @Test func lookProblemsReadOneWay() {
        struct Broken: Error, CustomStringConvertible { var description: String { "bad" } }
        let folder = URL(fileURLWithPath: "/looks/flux")
        #expect(LookProblem.unreadable(folder, Broken()).hasPrefix("Can't read /looks/flux/look.json: "))
        #expect(LookProblem.folderGone(folder).contains("/looks/flux was moved or deleted"))
    }
}

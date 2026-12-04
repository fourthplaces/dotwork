import Foundation
import LayerThingEngine

/// A plain message for anything the player can't do.
struct PlayerError: Error, LocalizedError {
    var message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// The demo bundled with the player: its look, the Metal source its output compiles as, and the canvases
/// of its board file as presets. The folder is the repo's `demos/currents`, copied in whole as a folder.
struct PlayerDemo {
    /// One canvas of the board: a name and the dial values it sets over the look's defaults.
    struct Preset: Identifiable {
        var id: String
        var name: String
        var dials: [String: JSONValue]
        /// Width over height of the canvas.
        var aspect: Double
    }

    static let folderName = "currents"
    static let spicesName = "Spices"
    /// The preset that shows first, when the board has it.
    static let defaultPresetID = "classic"

    var look: Look
    var source: String
    var presets: [Preset]

    var defaultPreset: Preset {
        presets.first(where: { $0.id == Self.defaultPresetID }) ?? presets[0]
    }

    func preset(_ id: String?) -> Preset {
        presets.first(where: { $0.id == id }) ?? defaultPreset
    }

    /// Reads the look and builds its Metal source. A board that can't be read leaves one preset at the
    /// look's defaults rather than stopping the player.
    static func load(bundle: Bundle = .main) throws -> PlayerDemo {
        guard let folder = bundle.url(forResource: folderName, withExtension: nil) else {
            throw PlayerError("The \(folderName) demo isn't in the app.")
        }
        let look: Look
        do {
            look = try LookFile.loadLook(folder: folder)
        } catch {
            throw PlayerError("Couldn't read \(folderName)/\(LookFile.lookName): \(error.localizedDescription)")
        }
        guard let output = look.output(.metal) else {
            throw PlayerError("\(look.name) has no Metal output, so the player can't draw it.")
        }
        let source = try MetalSource.build(look: look, output: output, lookFolder: folder,
                                           spicesFolder: bundle.url(forResource: spicesName, withExtension: nil))
        return PlayerDemo(look: look, source: source, presets: presets(look: look, folder: folder))
    }

    /// The board's canvases that show this look, in file order.
    static func presets(look: Look, folder: URL) -> [Preset] {
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        let boardURL = files.filter { $0.pathExtension == LookFile.boardExtension }
            .sorted { $0.lastPathComponent < $1.lastPathComponent }.first
        let board = boardURL.flatMap { try? LookFile.loadBoard($0) }
        let found = (board?.canvases ?? []).compactMap { canvas -> Preset? in
            guard canvas.url == nil, canvas.look == nil || canvas.look == "." || canvas.look == "./" else { return nil }
            let aspect = canvas.width > 0 && canvas.height > 0 ? canvas.width / canvas.height : 1
            return Preset(id: canvas.id, name: canvas.name ?? look.name, dials: canvas.dials ?? [:], aspect: aspect)
        }
        if !found.isEmpty { return found }
        let size = Render.defaultSize(for: look)
        return [Preset(id: defaultPresetID, name: look.name, dials: [:], aspect: Double(size.width) / Double(size.height))]
    }
}

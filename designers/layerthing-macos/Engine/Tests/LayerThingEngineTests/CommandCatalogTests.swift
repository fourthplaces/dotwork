import Foundation
import Testing
@testable import LayerThingEngine

@Test func catalogHasOneEntryPerCommand() {
    let names = CommandCatalog.all.map(\.name)
    #expect(names == CommandName.allCases.map(\.rawValue))
    #expect(Set(names).count == names.count)
    for spec in CommandCatalog.all {
        #expect(!spec.summary.isEmpty)
        #expect(!spec.summary.contains("\n"), "\(spec.name) summary should be one line")
    }
}

@Test func catalogSchemasAreObjects() throws {
    for spec in CommandCatalog.all {
        #expect(spec.params["type"] == "object", "\(spec.name)")
        let properties = try #require(spec.params["properties"]?.object, "\(spec.name) has no properties")
        let required = try #require(spec.params["required"]?.array, "\(spec.name) has no required list")
        for name in required.compactMap(\.string) {
            #expect(properties[name] != nil, "\(spec.name) requires \(name) but doesn't describe it")
        }
        for (name, schema) in properties {
            #expect(schema["type"]?.string != nil, "\(spec.name).\(name) has no type")
            #expect(schema["description"]?.string?.isEmpty == false, "\(spec.name).\(name) has no description")
        }
    }
}

/// The catalog must match the command table in docs/CONTRACT.md: same commands, same params,
/// and a param is required exactly when the table shows it without `?` and without an `or`.
@Test func catalogMatchesContractTable() throws {
    let contract = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().appendingPathComponent("docs/CONTRACT.md")
    let text = try String(contentsOf: contract, encoding: .utf8)
    var table: [String: (all: Set<String>, required: Set<String>)] = [:]
    for line in text.split(separator: "\n") where line.hasPrefix("| `") {
        let cells = line.split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }
        guard cells.count >= 3 else { continue }
        let name = cells[0].trimmingCharacters(in: CharacterSet(charactersIn: "`"))
        guard CommandName(rawValue: name) != nil || name.contains(".") else { continue }
        var all = Set<String>(), required = Set<String>()
        if cells[1] != "–" {
            for group in cells[1].components(separatedBy: ", ") {
                let options = group.components(separatedBy: " or ")
                for token in options {
                    let raw = token.trimmingCharacters(in: CharacterSet(charactersIn: "` "))
                    let param = raw.hasSuffix("?") ? String(raw.dropLast()) : raw
                    all.insert(param)
                    if !raw.hasSuffix("?") && options.count == 1 { required.insert(param) }
                }
            }
        }
        table[name] = (all, required)
    }
    #expect(Set(table.keys) == Set(CommandName.allCases.map(\.rawValue)))
    for spec in CommandCatalog.all {
        let row = try #require(table[spec.name], "\(spec.name) is missing from the contract table")
        let properties = Set(spec.params["properties"]?.object?.keys.map { $0 } ?? [])
        let required = Set(spec.params["required"]?.array?.compactMap(\.string) ?? [])
        #expect(properties == row.all, "\(spec.name) params")
        #expect(required == row.required, "\(spec.name) required params")
    }
}

/// `page.add` doesn't switch pages and `canvas.spawn` doesn't take the selection by default; the catalog
/// tells agents so in the same words as blueprint/layerthing/commands.json.
@Test func catalogStatesTheRealShowAndSelectDefaults() throws {
    let blueprint = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("blueprint/layerthing/commands.json")
    let commands = try JSONDecoder().decode([CommandSpec].self, from: Data(contentsOf: blueprint))
    for (command, param) in [("page.add", "show"), ("canvas.spawn", "select")] {
        let expected = try #require(commands.first { $0.name == command }?.params["properties"]?[param]?["description"]?.string,
                                    "\(command).\(param) is missing from the blueprint")
        let actual = CommandCatalog.named(command)?.params["properties"]?[param]?["description"]?.string
        #expect(actual == expected, "\(command).\(param)")
        #expect(actual?.contains("Defaults to false") == true, "\(command).\(param)")
        #expect(actual?.contains("Default true") == false, "\(command).\(param)")
    }
}

@Test func toolNamesRoundTrip() {
    #expect(CommandCatalog.toolName(.dialsSet) == "dials_set")
    for name in CommandName.allCases {
        #expect(CommandCatalog.command(forTool: CommandCatalog.toolName(name)) == name)
    }
    #expect(CommandCatalog.command(forTool: "dials.set") == nil)
    #expect(CommandCatalog.named("canvas.spawn")?.name == "canvas.spawn")
    #expect(CommandCatalog.named("canvas.explode") == nil)
}

/// Every command on one canvas takes an optional `board`, worded the same everywhere.
@Test func canvasCommandsTakeABoard() throws {
    for spec in CommandCatalog.all {
        let properties = try #require(spec.params["properties"]?.object)
        let required = spec.params["required"]?.array?.compactMap(\.string) ?? []
        guard properties["canvas"] != nil || spec.name.hasPrefix("board.") && spec.name != "board.open" else { continue }
        let board = try #require(properties["board"], "\(spec.name) has no board param")
        #expect(board["description"]?.string?.contains("Needed when several boards are open.") == true, "\(spec.name)")
        #expect(!required.contains("board"), "\(spec.name)")
    }
    for spec in CommandCatalog.all {
        #expect(!spec.summary.contains("front board"), "\(spec.name)")
    }
}

@Test func catalogMarksReadOnlyAndDestructiveCommands() {
    let readOnly = Set(CommandCatalog.all.filter { $0.readOnly == true }.map(\.name))
    #expect(readOnly == ["app.status", "app.commands", "board.list", "page.list", "canvas.logs", "dials.get", "graph.get",
                         "states.get", "activity.list", "look.check"])
    #expect(CommandCatalog.all.filter { $0.destructive == true }.map(\.name) == ["canvas.close"])
    #expect(CommandCatalog.all.allSatisfy { $0.readOnly != nil && $0.destructive != nil })
}

/// A catalog from an app that predates the hints still reads.
@Test func catalogEntriesWithoutHintsDecode() throws {
    let spec = try JSONDecoder().decode(CommandSpec.self, from: Data(#"{"name": "a.b", "summary": "s", "params": {}}"#.utf8))
    #expect(spec.readOnly == nil)
    #expect(spec.destructive == nil)
    let round = try JSONDecoder().decode([CommandSpec].self, from: JSONEncoder().encode(CommandCatalog.all))
    #expect(round == CommandCatalog.all)
}

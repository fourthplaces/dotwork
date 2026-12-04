import Foundation
import Testing
@testable import LayerThingEngine

@Test func looksAndBoardsMayLeaveOutFormatAndVersion() throws {
    let look = try LookFile.decodeLook(Data(#"{"name": "Bare", "outputs": [], "dials": []}"#.utf8))
    #expect(look.format == "layerthing.look")
    #expect(look.version == 1)
    let board = try LookFile.decodeBoard(Data(#"{"canvases": []}"#.utf8))
    #expect(board.format == "layerthing.board")
}

@Test func sizePresetsReadFromSizesOrPresets() throws {
    let new = try LookFile.decodeLook(Data(#"{"name": "A", "outputs": [], "dials": [], "sizes": ["4:5", "1:1"]}"#.utf8))
    #expect(new.presets == ["4:5", "1:1"])
    let old = try LookFile.decodeLook(Data(#"{"name": "A", "outputs": [], "dials": [], "presets": ["og"]}"#.utf8))
    #expect(old.presets == ["og"])
    let both = try LookFile.decodeLook(Data(#"{"name": "A", "outputs": [], "dials": [], "sizes": ["1:1"], "presets": ["og"]}"#.utf8))
    #expect(both.presets == ["1:1"])
    let none = try LookFile.decodeLook(Data(#"{"name": "A", "outputs": [], "dials": []}"#.utf8))
    #expect(none.presets == nil)
    // Written under the new name, and read back the same.
    let text = String(decoding: try JSONEncoder().encode(new), as: UTF8.self)
    #expect(text.contains("\"sizes\"") && !text.contains("\"presets\""))
    #expect(try LookFile.decodeLook(Data(text.utf8)) == new)
}

@Test func inputKindsKeepTheirStringsOnDisk() throws {
    let json = #"[{"id": "tap", "kind": "trigger"}, {"id": "mic", "kind": "audio"}]"#
    let inputs = try JSONDecoder().decode([InputSpec].self, from: Data(json.utf8))
    #expect(inputs.map(\.kind) == [.trigger, .unknown("audio")])
    let written = try JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(inputs))
    #expect(written.array?.compactMap { $0["kind"]?.string } == ["trigger", "audio"])
    #expect(InputKind.known.map(\.text) == ["image", "number", "choice", "trigger", "bool"])
}

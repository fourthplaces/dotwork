import DotworkCompiler
import DotworkPlayer
import Foundation
import Testing

private func repoRoot() -> URL {
    // libs/swift/Tests/DotworkCompilerTests/DotworkCompilerTests.swift -> repo root
    URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
}

@Test func compilerInspectsCurrentsAndOmonoWithoutCompiling() throws {
    let currentsDir = repoRoot().appendingPathComponent("libs/render-host/assets/modules/currents-wgsl")
    let inspected = try DotworkCompiler.inspect(path: currentsDir)
    #expect(inspected.ok)
    #expect(inspected.name?.contains("Currents") == true)
    let iface = try #require(inspected.interface)
    #expect(iface.params.count >= 20)
    #expect(!iface.roles.isEmpty)
    #expect(!iface.scenes.isEmpty)
    #expect(!iface.cues.isEmpty)
    #expect(!inspected.passes.isEmpty)
    #expect(inspected.defaultRoles["ink"] != nil)

    let omonoDir = repoRoot().appendingPathComponent("libs/render-host/assets/modules/omono-icon-wgsl")
    let omono = try DotworkCompiler.inspect(path: omonoDir)
    #expect(omono.ok)
    let omonoIface = try #require(omono.interface)
    #expect(omonoIface.slots.contains(where: { $0.id == "source" && $0.kind == "image" }))
}

@Test func compilerChecksAndCompilesCurrentsToPlayableMetalBundle() throws {
    let currentsDir = repoRoot().appendingPathComponent("libs/render-host/assets/modules/currents-wgsl")

    let checkResult = try DotworkCompiler.check(path: currentsDir)
    #expect(checkResult.ok)

    let outURL = FileManager.default.temporaryDirectory
        .appendingPathComponent("dotwork-compiler-test-\(UUID().uuidString).dotwork")
    defer { try? FileManager.default.removeItem(at: outURL) }

    let compileResult = try DotworkCompiler.compile(
        DotworkCompileRequest(
            input: currentsDir.path,
            targets: ["web", "ios", "android"],
            set: ["wake": .number(0.22)],
            outPath: outURL.path
        )
    )
    #expect(compileResult.ok)
    #expect((compileResult.bytes ?? 0) > 10_000)

    let bundle = try DotworkBundle(url: outURL)
    let session = try DotworkSession(bundle: bundle, options: DotworkOptions(allowOutsideSweet: true))
    let renderer = try DotworkMetalRenderer(session: session)
    let img = try renderer.renderOffscreen(width: 128, height: 128, scale: 1.0)
    #expect(img.width == 128)
    #expect(img.height == 128)
}

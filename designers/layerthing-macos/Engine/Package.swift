// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "LayerThingEngine",
    platforms: [.macOS(.v26)],
    products: [
        .library(name: "LayerThingEngine", targets: ["LayerThingEngine"]),
        .executable(name: "layerthing", targets: ["layerthing"]),
    ],
    targets: [
        .target(name: "LayerThingEngine"),
        .executableTarget(name: "layerthing", dependencies: ["LayerThingEngine"]),
        // RenderGolden/ holds the golden PNGs; the tests read them by path, not as bundle resources.
        .testTarget(name: "LayerThingEngineTests", dependencies: ["LayerThingEngine"], exclude: ["RenderGolden"]),
    ]
)

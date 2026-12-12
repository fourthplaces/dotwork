// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Dotwork",
    platforms: [
        .macOS(.v14),
        .iOS(.v15),
    ],
    products: [
        .library(
            name: "DotworkPlayer",
            targets: ["DotworkPlayer"]
        ),
        .library(
            name: "DotworkDesigner",
            targets: ["DotworkDesigner"]
        ),
        .library(
            name: "DotworkDesignerWebSurface",
            targets: ["DotworkDesignerWebSurface"]
        ),
        .library(
            name: "DotworkBrushworkWeb",
            targets: ["DotworkBrushworkWeb"]
        ),
        .library(
            name: "DotworkCompiler",
            targets: ["DotworkCompiler"]
        ),
        .executable(
            name: "dotwork-metal-preview",
            targets: ["DotworkMetalPreview"]
        ),
        .executable(
            name: "dotwork-native-designer",
            targets: ["DotworkNativeDesigner"]
        ),
    ],
    targets: [
        .binaryTarget(
            name: "DotworkPlayerFFI",
            path: "Artifacts/DotworkPlayerFFI.xcframework"
        ),
        .binaryTarget(
            name: "DotworkDesignerFFI",
            path: "Artifacts/DotworkDesignerFFI.xcframework"
        ),
        .binaryTarget(
            name: "DotworkCompilerFFI",
            path: "Artifacts/DotworkCompilerFFI.xcframework"
        ),
        .target(
            name: "DotworkPlayer",
            dependencies: [
                "DotworkPlayerFFI",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .target(
            name: "DotworkDesigner",
            dependencies: [
                "DotworkDesignerFFI",
                "DotworkPlayer",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .target(
            name: "DotworkDesignerWebSurface",
            dependencies: [
                "DotworkDesigner",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .target(
            name: "DotworkBrushworkWeb",
            dependencies: [
                "DotworkPlayer",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .target(
            name: "DotworkCompiler",
            dependencies: [
                "DotworkPlayer",
                .target(name: "DotworkCompilerFFI", condition: .when(platforms: [.macOS])),
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .executableTarget(
            name: "DotworkMetalPreview",
            dependencies: [
                "DotworkPlayer",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .executableTarget(
            name: "DotworkNativeDesigner",
            dependencies: [
                "DotworkDesigner",
                "DotworkDesignerWebSurface",
                "DotworkPlayer",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "DotworkPlayerTests",
            dependencies: ["DotworkPlayer"],
            resources: [
                .copy("Resources"),
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "DotworkBrushworkWebTests",
            dependencies: ["DotworkBrushworkWeb", "DotworkPlayer"],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "DotworkCompilerTests",
            dependencies: ["DotworkCompiler", "DotworkPlayer"],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "DotworkDesignerTests",
            dependencies: ["DotworkDesigner", "DotworkPlayer"],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "DotworkDesignerWebSurfaceTests",
            dependencies: ["DotworkDesignerWebSurface", "DotworkDesigner"],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
    ]
)

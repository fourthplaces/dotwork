// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "SwiftUIArcade",
    platforms: [
        .macOS(.v14),
        .iOS(.v17),
    ],
    products: [
        .library(name: "SwiftUIArcadeLib", targets: ["SwiftUIArcadeLib"]),
        .executable(name: "swiftui-arcade-demo", targets: ["SwiftUIArcadeDemo"]),
    ],
    dependencies: [
        .package(path: "../../libs/swift"),
    ],
    targets: [
        .target(
            name: "SwiftUIArcadeLib",
            dependencies: [
                .product(name: "DotworkPlayer", package: "swift"),
            ],
            path: "Sources/SwiftUIArcadeLib",
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .executableTarget(
            name: "SwiftUIArcadeDemo",
            dependencies: [
                "SwiftUIArcadeLib",
                .product(name: "DotworkPlayer", package: "swift"),
            ],
            path: "Sources/SwiftUIArcadeDemo",
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
        .testTarget(
            name: "SwiftUIArcadeTests",
            dependencies: ["SwiftUIArcadeLib"],
            path: "Tests/SwiftUIArcadeTests",
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
    ]
)

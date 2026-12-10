// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "PrismPhone",
    platforms: [
        .iOS(.v17),
        .macOS(.v14),
    ],
    products: [
        .library(name: "PrismPhoneLib", targets: ["PrismPhoneLib"]),
    ],
    dependencies: [
        .package(path: "../../libs/swift"),
    ],
    targets: [
        .target(
            name: "PrismPhoneLib",
            dependencies: [
                .product(name: "DotworkPlayer", package: "swift"),
            ],
            path: ".",
            exclude: [
                "README.md",
                "dotwork.toml",
                "ios-app",
                "pc/tokens.pc",
                "pc/props.pc",
                "pc/ios/app.pc",
                "pc/web",
                "Sources/PrismPhoneApp/Generated/Props.swift",
            ],
            sources: [
                "Sources/PrismPhoneApp/Generated/App.swift",
                "pc/ios/PrismPhoneController.swift",
                "pc/ios/PrismMarkerView.swift",
            ],
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
    ]
)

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
            path: "Sources/PrismPhoneLib",
            swiftSettings: [
                .swiftLanguageMode(.v6),
            ]
        ),
    ]
)

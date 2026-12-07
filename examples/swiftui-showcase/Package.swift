// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "SwiftUIShowcase",
    platforms: [
        .macOS(.v14),
        .iOS(.v17),
    ],
    products: [
        .library(name: "SwiftUIShowcase", targets: ["SwiftUIShowcase"]),
    ],
    targets: [
        .target(
            name: "SwiftUIShowcase",
            path: "Sources/SwiftUIShowcase"
        ),
    ]
)

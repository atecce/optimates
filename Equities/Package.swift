// swift-tools-version:5.9
// The swift-tools-version declares the minimum version of Swift required to build this package.
// Swift Package: Equities

import PackageDescription;

let package = Package(
    name: "Equities",
    platforms: [
        .macOS(.v14), .iOS(.v17)
    ],
    products: [
        .library(
            name: "Equities",
            targets: ["Equities"]
        )
    ],
    dependencies: [ ],
    targets: [
        .binaryTarget(
            name: "equities_appleFFI",
            // release-library.sh in atecce/optimates, equities-20261212-4cca44e (4cca44e7062f6c2984d85d23d64071fb06590640)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261212-4cca44e/equities_appleFFI.xcframework.zip",
            checksum: "ea5cfaaf8b40e64a4a354538ea494808966664db7b0f699c4d317f54f247af78"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
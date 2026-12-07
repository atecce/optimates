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
            // release-library.sh in atecce/optimates, equities-20261206-7225860 (722586062e0779bd27be9896c91175fbeb11a885)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-7225860/equities_appleFFI.xcframework.zip",
            checksum: "9be7f03bd95e69a1e7c20408fcb951e4e9d9eacb547e69e463b4a49f1fa77942"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
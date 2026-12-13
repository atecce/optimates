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
            // release-library.sh in atecce/optimates, equities-20261213-0c23c55 (0c23c55f77a3620d34cdc6c3f41d4760699e1123)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-0c23c55/equities_appleFFI.xcframework.zip",
            checksum: "afdb729141cfee14e19ef144f9e62812d18580add51287fc050eb22150b73fcc"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
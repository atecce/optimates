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
            // release-library.sh in atecce/optimates, equities-20261130-8599f08 (8599f0890030793bddc31f8bab26dad84c75fedb)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-8599f08/equities_appleFFI.xcframework.zip",
            checksum: "bcef4c96d122e68953059ee73e1ec7392f3d15da116ac339d313d5d32996ef46"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
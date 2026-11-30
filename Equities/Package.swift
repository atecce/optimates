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
            // release-library.sh in atecce/optimates, equities-20261130-3629a93 (3629a93eeb70bb4739a6e73dd115ff3a69bc5976)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-3629a93/equities_appleFFI.xcframework.zip",
            checksum: "30a6953f9a4aa82f1364049b128f0aa6477faaa5b77c037993fcd6a366665fa3"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
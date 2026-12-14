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
            // release-library.sh in atecce/optimates, equities-20261214-4a2db9f (4a2db9f7e8e1ca9e574b0c98d2c6ea73aab6e7c0)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-4a2db9f/equities_appleFFI.xcframework.zip",
            checksum: "606ba283d419161005ef64fc1f05e92fc7ef3cfe83f317b090195b801fab63a4"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261213-4d60e67 (4d60e6755bb185c4407724762e07f41e0f0e57ce)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-4d60e67/equities_appleFFI.xcframework.zip",
            checksum: "e652c800588a3900f8a8c5123fc9332bd8208b8c3c6ffcc97df5e91890284adb"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
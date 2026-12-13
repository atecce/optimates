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
            // release-library.sh in atecce/optimates, equities-20261213-1f4294e (1f4294e58e4c2fa7d3aa8fbd046b4efeb971bfe8)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-1f4294e/equities_appleFFI.xcframework.zip",
            checksum: "4e6dc3252443bea8e96deb7a42c63cb11c5899d1f97cf073b2db4147d7b8a953"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
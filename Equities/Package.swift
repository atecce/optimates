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
            // release-library.sh in atecce/optimates, equities-20261215-32a1bb6 (32a1bb6f7cc7643125ce3521b1b6c813dadb6d7e)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-32a1bb6/equities_appleFFI.xcframework.zip",
            checksum: "aec32e0f8e6f4673125fb912e98e0abcce6b790ab40cfc52cc0f8c67528f9047"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
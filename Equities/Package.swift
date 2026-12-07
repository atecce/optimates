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
            // release-library.sh in atecce/optimates, equities-20261207-95ebf9e (95ebf9e6111ebaf15d8bb2b34fba81a32354ffd1)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-95ebf9e/equities_appleFFI.xcframework.zip",
            checksum: "7f3608dab60d32cfe665e8f46bd14e71dc9c3a8325f99f5dc582b934cf568f85"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
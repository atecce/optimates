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
            // release-library.sh in atecce/optimates, equities-20261215-18eeaa7 (18eeaa72c9b0187cdf8757f99e8f996d6b9b3746)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-18eeaa7/equities_appleFFI.xcframework.zip",
            checksum: "297e21ba41db8ab8acbd0c36e83102e89cb0d5056d2c3674f7f8250dbf80fc98"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
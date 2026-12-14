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
            // release-library.sh in atecce/optimates, equities-20261214-88a10b6 (88a10b6385384029e27942845f75513f6ce1e7f1)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-88a10b6/equities_appleFFI.xcframework.zip",
            checksum: "0eebe62ecb0f0f6532b23a6296a0c2b89edcdd139a0e8ee96ebb6104b9e93b15"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261209-c8ddbaf (c8ddbaf43db71f4566955d69b66507f338de8bc2)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261209-c8ddbaf/equities_appleFFI.xcframework.zip",
            checksum: "9eeea090664ce636409bcfe9a327b4b7c589baf53b46f68d4d0d30bc99388cca"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
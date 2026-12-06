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
            // release-library.sh in atecce/optimates, equities-20261206-4237ce3 (4237ce37ddb20db87ae548161e0d6bfcf518b098)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-4237ce3/equities_appleFFI.xcframework.zip",
            checksum: "faf5080a0009a2ec7c538f596d2789886bd3bcbac6a31be2a4cd266ea9c26770"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
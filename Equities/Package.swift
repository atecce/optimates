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
            // release-library.sh in atecce/optimates, equities-20261213-be2ee6f (be2ee6f58c010b8d260827ad8bca33552d20821d)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-be2ee6f/equities_appleFFI.xcframework.zip",
            checksum: "d91299563d9c42833cb591c81204799a520671b7d6589d6238c48ad710c02cbb"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
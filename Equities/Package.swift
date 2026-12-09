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
            // release-library.sh in atecce/optimates, equities-20261208-812f90d (812f90d7c67df939e35eb9c6a7b1d42d9fcc39cf)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261208-812f90d/equities_appleFFI.xcframework.zip",
            checksum: "d1264c60aeecc5dc6da66d63d01bc31e995b7114d0245dd522aef7d3d21cb9f1"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
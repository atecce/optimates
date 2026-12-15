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
            // release-library.sh in atecce/optimates, equities-20261214-08c5882 (08c588238d0f477c3c60ccc3f3105178f617a64a)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-08c5882/equities_appleFFI.xcframework.zip",
            checksum: "5a6f2796550e3858da9089ddbb97ee366af66a0f64e7909a07729d895d777cfa"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261206-fe1253b (fe1253b3f8812cf06f37b9cf3085eb6a06f25966)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-fe1253b/equities_appleFFI.xcframework.zip",
            checksum: "afd4db09a90da6326aa3f5b2e7f92fcd7012ef061d55e5681767ea386f392d9f"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
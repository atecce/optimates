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
            // release-library.sh in atecce/optimates, equities-20261213-4d3d0f8 (4d3d0f8490bfdff18e0d5b2844363f1f9da814a0)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-4d3d0f8/equities_appleFFI.xcframework.zip",
            checksum: "03abe6a3e57f1110c07324e8300dd20c94c95356d14129cff8ec0375bcae7f60"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
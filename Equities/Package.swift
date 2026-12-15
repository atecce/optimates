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
            // release-library.sh in atecce/optimates, equities-20261215-4097ddc (4097ddcc2d92e6caaf468f7d18b14eb50a5f8185)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-4097ddc/equities_appleFFI.xcframework.zip",
            checksum: "9b39a2a7395511de7a2d52ee01c14a7e45c8bd82a30eb8e67d14b497ce3c0441"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
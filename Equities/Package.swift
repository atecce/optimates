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
            // release-library.sh in atecce/optimates, equities-20261215-e0c1e44 (e0c1e44b267c53ceae75fa8366a67a10f4e18e49)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-e0c1e44/equities_appleFFI.xcframework.zip",
            checksum: "053ed4742e26e55d75905fb5d551152d468dd272056bec43d89811988c9c4312"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
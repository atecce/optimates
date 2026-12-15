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
            // release-library.sh in atecce/optimates, equities-20261215-3dcb118 (3dcb118faa4b39da6f6153fb4122635a8a3f1f8d)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-3dcb118/equities_appleFFI.xcframework.zip",
            checksum: "5e43e59a5f14cd42379c8dd0c3a977483faddc7d552980136a96ba2e7a82d469"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
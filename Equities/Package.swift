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
            // release-library.sh in atecce/optimates, equities-20261130-1ab2008 (1ab200879459bd0ef049d7c64c762661f5028cb2)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-1ab2008/equities_appleFFI.xcframework.zip",
            checksum: "96e2dff7fa7ed992f88f4816e316ebfa20e19cfaa44557a7a26765859687ac85"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261215-6c23b37 (6c23b37b3b7f2cd77362d67bc9f31444405a4681)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-6c23b37/equities_appleFFI.xcframework.zip",
            checksum: "866dd8ad4c515fc43d135eb15a18396f285927ae1dc509fe24ee7041f1a18cbd"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
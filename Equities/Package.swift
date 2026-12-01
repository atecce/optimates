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
            // release-library.sh in atecce/optimates, equities-20261130-c502567 (c50256738be4324c737caf1ace8f32eaef44af16)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-c502567/equities_appleFFI.xcframework.zip",
            checksum: "33e2cbaab5bd83b414960d23d80b681c2d0150e7c58482e9f08191f1b226e468"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
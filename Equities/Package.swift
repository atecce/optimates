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
            // release-library.sh in atecce/optimates, equities-20261215-155ee76 (155ee767b07c7ae7ea152a3d4a20d0eb79e8b71c)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-155ee76/equities_appleFFI.xcframework.zip",
            checksum: "16d04b86637ec609623c491bfa92283e4e6db298e3e18d1672341d551fb5eed0"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
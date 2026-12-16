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
            // release-library.sh in atecce/optimates, equities-20261215-eabdd2d (eabdd2d6e1fb1d8e49345777626595d9689d5f52)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-eabdd2d/equities_appleFFI.xcframework.zip",
            checksum: "0f5a450ec3b6e1b08623ca1cc62e8050685d74594367d650ee176d30ce412818"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
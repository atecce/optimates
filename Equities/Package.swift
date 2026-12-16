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
            // release-library.sh in atecce/optimates, equities-20261215-b2d560f (b2d560fc11f46a38a53a300c85e46f241da0b4ab)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-b2d560f/equities_appleFFI.xcframework.zip",
            checksum: "183bc902fd63a01b852c1cf59feea167cccb94d5ae4ccda349b441d1ffa49eb7"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
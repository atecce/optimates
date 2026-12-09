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
            // release-library.sh in atecce/optimates, equities-20261208-6e6fcc5 (6e6fcc53567b97193570abac1fa2c33fa8b7b2f1)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261208-6e6fcc5/equities_appleFFI.xcframework.zip",
            checksum: "1b1e68a334d54e8e13d4d55600c63652b9da9ce51497217f9b69a19268ae8fba"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
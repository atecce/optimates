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
            // release-library.sh in atecce/optimates, equities-20261215-14c80c1 (14c80c1ec10052749ba927b786a358f19e514c0d)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-14c80c1/equities_appleFFI.xcframework.zip",
            checksum: "edefb75b87e3da8eaf382fb40dc2399a02a869d2f8a85c32dcc865f33da2b6b7"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
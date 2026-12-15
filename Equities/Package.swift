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
            // release-library.sh in atecce/optimates, equities-20261214-29035e9 (29035e951c6d136db367857ac7ba80ba04fb9c55)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-29035e9/equities_appleFFI.xcframework.zip",
            checksum: "0ad18a886396c55743cf6001833e843d94b441a92036c539bfb2e0aef17e3b79"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
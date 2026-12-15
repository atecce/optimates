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
            // release-library.sh in atecce/optimates, equities-20261215-67d1a82 (67d1a827b47a6750530fa0c36ee539181e43072d)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-67d1a82/equities_appleFFI.xcframework.zip",
            checksum: "f488b845a061a906ce995fa83ec8c4df7eca44e318ebcdfc6672b6edb3451389"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
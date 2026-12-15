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
            // release-library.sh in atecce/optimates, equities-20261215-9f21f72 (9f21f720fcd09146bcb95c572afda420fe4a9028)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-9f21f72/equities_appleFFI.xcframework.zip",
            checksum: "4ef80fdbedaf36054f13012715b90c9fa61b0c90312a17fa351944fe8b282140"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
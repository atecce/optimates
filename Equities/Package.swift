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
            // release-library.sh in atecce/optimates, equities-20261207-6e33182 (6e33182f7a6f0a05d85aea038f01d472d78fb6a2)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-6e33182/equities_appleFFI.xcframework.zip",
            checksum: "4969006ec6011f1e8590c96a563036559512b826a356c406048c28f1354496a5"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
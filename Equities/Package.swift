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
            // release-library.sh in atecce/optimates, equities-20261214-7c2afc3 (7c2afc3a2bfeb855507f72960a8270ef2b8f06db)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-7c2afc3/equities_appleFFI.xcframework.zip",
            checksum: "38e41a5f8bec9824bccaab51d15f90d29b7b522155faafc71964630942d301bf"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261213-e3071d6 (e3071d6d71827fe78bb353ad5bd9fe10fe3cfcb0)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-e3071d6/equities_appleFFI.xcframework.zip",
            checksum: "6fc0c6598652923f4005652f87f36f0f0a2ddbc3e1402853c8499f8ce0976402"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
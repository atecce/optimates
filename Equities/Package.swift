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
            // release-library.sh in atecce/optimates, equities-20261207-b25f268 (b25f2685708e913b901589e8b5afcd36dcc2fc8b)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-b25f268/equities_appleFFI.xcframework.zip",
            checksum: "194247d692adf113f1a9f7294a8cc9ef3f934b6b834acbf58bfe860e19d912a2"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            name: "equitiesFFI",
            // release-library.sh in atecce/lib, equities-20261129-e2e02e9 (e2e02e9bc44f8367767599c76109863a1459d0c0)
            url: "https://github.com/atecce/lib/releases/download/equities-20261129-e2e02e9/equitiesFFI.xcframework.zip",
            checksum: "b689e0c5b44da3b686a3118ce2eb2c89d99a2e19f71a94a4b0f0f4adac801392"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equitiesFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261212-7a80779 (7a8077909cd40a8b84ac4431ebbf584176ea33e8)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261212-7a80779/equities_appleFFI.xcframework.zip",
            checksum: "dee09dfbecb8eb0598a101bb12a01b21ef74f5410eb60316884ec874219f7415"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
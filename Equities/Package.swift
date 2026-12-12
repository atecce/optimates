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
            // release-library.sh in atecce/optimates, equities-20261212-85607b7 (85607b79964ab215d1272e7cad6ed6537db059e7)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261212-85607b7/equities_appleFFI.xcframework.zip",
            checksum: "f34a7516029e39f8ff3ea4bc5234f3f05c67452c312d116da53d21da79698519"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
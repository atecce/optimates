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
            // release-library.sh in atecce/lib, equities-20261129-de96d31 (de96d318bddc9c0639f087753070deb46f1929ec)
            url: "https://github.com/atecce/lib/releases/download/equities-20261129-de96d31/equities_appleFFI.xcframework.zip",
            checksum: "a06a195c1da2220e2838be8e8d41c526941706fef5d5e56681e5214028040057"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
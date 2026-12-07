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
            // release-library.sh in atecce/optimates, equities-20261207-a4b3db5 (a4b3db5d03045e2c034ed318cfd060a6e65ff039)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-a4b3db5/equities_appleFFI.xcframework.zip",
            checksum: "7a8b4f433f442802165aa85c9fb2388902439f26eae301a66b4ad65ab7bf15af"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
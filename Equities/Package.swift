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
            // release-library.sh in atecce/optimates, equities-20261213-16f1c0d (16f1c0d836a92db93f29b83b5c1ce14e9ba1d0f0)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-16f1c0d/equities_appleFFI.xcframework.zip",
            checksum: "74351050d8fd690b1034926328ed6462eeb58a6164593d0fce8a068a809c9a14"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
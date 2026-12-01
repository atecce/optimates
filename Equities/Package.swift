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
            // release-library.sh in atecce/optimates, equities-20261130-d679f2d (d679f2dc076cf5d5dbb1d906545c0cabad5d1d23)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-d679f2d/equities_appleFFI.xcframework.zip",
            checksum: "13ed5c97d3a2f72758703d8f713233afbdf883a2978158865957b5e75cc4106f"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
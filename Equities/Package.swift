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
            // release-library.sh in atecce/optimates, equities-20261215-b7f1363 (b7f13639f4a1be90c0422cce05303c1869846b5e)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-b7f1363/equities_appleFFI.xcframework.zip",
            checksum: "7f1fed241f5cffdde2e132b8d83c8a0143b37a6b75c6fe12c1be3f5fd4e3896e"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
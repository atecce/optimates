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
            // release-library.sh in atecce/optimates, equities-20261206-bf7ce21 (bf7ce2108e289cb23e384045278d287f29547574)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-bf7ce21/equities_appleFFI.xcframework.zip",
            checksum: "07e20a3052d74125585b718bf0ee529037a5290293aaf5654e28c9f88143b1af"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
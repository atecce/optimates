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
            // release-library.sh in atecce/optimates, equities-20261206-508cb57 (508cb5732dc50c73bfb4e0cc4b14f010f900e6db)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-508cb57/equities_appleFFI.xcframework.zip",
            checksum: "992f4ebce88b1f8fa59574b25172473fbafbfcc4de76ef4505a566bcd1e642ec"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
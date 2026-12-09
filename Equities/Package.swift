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
            // release-library.sh in atecce/optimates, equities-20261209-73e7b36 (73e7b3656a7866898dd2ffda39906d2524909d8e)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261209-73e7b36/equities_appleFFI.xcframework.zip",
            checksum: "f642637db986c6427efe4b682dbcf7ee2452d3efba215b18c4317871e6a7a643"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
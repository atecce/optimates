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
            // release-library.sh in atecce/optimates, equities-20261207-ae13631 (ae13631ddb1ce24a31f9e334de195f5c75229e96)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-ae13631/equities_appleFFI.xcframework.zip",
            checksum: "6b639e2a1193a7308278a7d1d77a9baa7d8da346de8a80e55ad93a576a380e36"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261209-12600bf (12600bf6212913b140e9cab410b0fb26199b66e3)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261209-12600bf/equities_appleFFI.xcframework.zip",
            checksum: "34e1e721b51a6b38727edaed24bbc2790fbead4876d45a7869ba3fdd447ae014"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
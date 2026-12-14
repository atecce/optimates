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
            // release-library.sh in atecce/optimates, equities-20261214-ceb279e (ceb279eedae927db7f4095f7e464d0aba3bb14b7)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-ceb279e/equities_appleFFI.xcframework.zip",
            checksum: "d0124b5d76fe147908d5e8556527a91eb3bcb578c10b85e625339cdcbb5ba244"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
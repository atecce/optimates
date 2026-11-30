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
            // release-library.sh in atecce/lib, equities-20261130-37ebaad (37ebaad892f3b9992d3df03433d79a57f723d5f5)
            url: "https://github.com/atecce/lib/releases/download/equities-20261130-37ebaad/equities_appleFFI.xcframework.zip",
            checksum: "45b24796a1330bc7236a51964737fca0e0187699d105f0831b9a8aa6dafca4f1"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
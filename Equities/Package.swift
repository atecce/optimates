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
            // release-library.sh in atecce/optimates, equities-20261130-e64334e (e64334e32f6c3e1572ecf72d4cc0b442cefb8f0f)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261130-e64334e/equities_appleFFI.xcframework.zip",
            checksum: "34520c748d401d0ee408b7e9ed25a6d7813ce3552ae01f6688b380fefe826234"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
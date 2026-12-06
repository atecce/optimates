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
            // release-library.sh in atecce/optimates, equities-20261205-b328d19 (b328d194426d9ae41b2d898f3414e05691f68596)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261205-b328d19/equities_appleFFI.xcframework.zip",
            checksum: "dfb87ba64a0a445f7fa42e9253ed05a5037363ab65c0f72f3c93cbd64e5a0ee8"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
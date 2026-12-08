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
            // release-library.sh in atecce/optimates, equities-20261208-6e597b8 (6e597b88bbac8f9a7601d698d5549096a51f51af)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261208-6e597b8/equities_appleFFI.xcframework.zip",
            checksum: "ac6c679fcc2d70df01eaa364be2bbb001beab41401b9baf12a639bfa812ff555"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
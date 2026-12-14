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
            // release-library.sh in atecce/optimates, equities-20261214-a397970 (a3979701880e718b8d77224e260c75fe7b0d36f2)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-a397970/equities_appleFFI.xcframework.zip",
            checksum: "017d9c593eb490e2219692fed84f8e4abcf54e3fccc3132389869ecf918813b6"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
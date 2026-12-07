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
            // release-library.sh in atecce/optimates, equities-20261207-ca130d7 (ca130d7aabe49e9f99e98bed4cf3fc33801e9725)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-ca130d7/equities_appleFFI.xcframework.zip",
            checksum: "928f098f4a16701a7e6d294582cc2555c3ecb0e5aefa75665beb67c4fb7c3901"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
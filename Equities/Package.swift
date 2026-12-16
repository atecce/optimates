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
            // release-library.sh in atecce/optimates, equities-20261215-849e0cd (849e0cd8d2425259ade12f34fabf0cebd5401336)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-849e0cd/equities_appleFFI.xcframework.zip",
            checksum: "3b7e753b2f780fa96eb34d5f440aaae4be05805dbe4481a508a3042751167c41"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
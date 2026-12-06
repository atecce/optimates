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
            // release-library.sh in atecce/optimates, equities-20261206-78cd38e (78cd38e14d7c59e7be423bac36820ded277caec1)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261206-78cd38e/equities_appleFFI.xcframework.zip",
            checksum: "bdf4dc5734e29549930921e92fb3dc54a5002a9e046159d4284aeb1f2f3551d0"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
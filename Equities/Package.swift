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
            name: "equitiesFFI",
            // release-library.sh in atecce/equities, equities-20261128-5c3a120 (5c3a120b42aec1cfc2602a12da0042b8fb56e627)
            url: "https://github.com/atecce/equities/releases/download/equities-20261128-5c3a120/equitiesFFI.xcframework.zip",
            checksum: "ab03cbd337836b2722b4db3871de1988841076dfb423c3dac6de4f4d72cd764e"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equitiesFFI")
            ]
        ),
    ]
)
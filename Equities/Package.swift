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
            // release-library.sh in atecce/lib, equities-20261129-334782b (334782b16af61002088cc1a9623c25b10bf48a50)
            url: "https://github.com/atecce/lib/releases/download/equities-20261129-334782b/equitiesFFI.xcframework.zip",
            checksum: "aded2b349da7da79cdc2cff181cf9f69163fd5d5927ff3a97979199129fa1d6c"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equitiesFFI")
            ]
        ),
    ]
)
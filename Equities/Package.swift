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
            // release-library.sh in atecce/equities, equities-20261128-58f90ba (58f90bad0a8cefdeb79a551b4fc9fc874285b015)
            url: "https://github.com/atecce/equities/releases/download/equities-20261128-58f90ba/equitiesFFI.xcframework.zip",
            checksum: "45aa89d52125c85e07e4053c5e673820ebdcb2fc7e1ee2af0b61676f3fed6ec8"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equitiesFFI")
            ]
        ),
    ]
)
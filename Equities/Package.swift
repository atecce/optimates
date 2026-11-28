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
            // release-library.sh in atecce/equities, equities-20261128-3fda0c4 (3fda0c424a90e14cdabad53b2421854fd4d902c9)
            url: "https://github.com/atecce/equities/releases/download/equities-20261128-3fda0c4/equitiesFFI.xcframework.zip",
            checksum: "23e78094440dad31efb2ebdab410558f71d4dc632ab62583e78824337f23765c"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equitiesFFI")
            ]
        ),
    ]
)
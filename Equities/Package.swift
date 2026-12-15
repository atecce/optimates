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
            // release-library.sh in atecce/optimates, equities-20261215-cd1d8d1 (cd1d8d140a8c53c01a251559d0fa4b23a798a35a)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-cd1d8d1/equities_appleFFI.xcframework.zip",
            checksum: "875ebff64f60bc38af393db2c94080744a520a80964968055971165e36aacfba"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
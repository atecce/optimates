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
            // release-library.sh in atecce/optimates, equities-20261213-8c8cd28 (8c8cd28f74ceda104c4818cf1e082d8ccb8f2609)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261213-8c8cd28/equities_appleFFI.xcframework.zip",
            checksum: "a12b8dd4c2a238bf26c4a97ee54972fa01955e7b616b77274989029b29ab330d"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
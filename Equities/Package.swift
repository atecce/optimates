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
            // release-library.sh in atecce/optimates, equities-20261215-9bc0702 (9bc07022d63e35da5b4790bebd63448ab7905358)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-9bc0702/equities_appleFFI.xcframework.zip",
            checksum: "a880acdba84d38da442a16d1e6cc50a80f3bfe74ae2823bbafd0949b87df315f"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
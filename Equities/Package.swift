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
            // release-library.sh in atecce/optimates, equities-20261215-d5edbce (d5edbce26e0846f9404699fd21d0ad40afbb30cc)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261215-d5edbce/equities_appleFFI.xcframework.zip",
            checksum: "355a2c97e38cb351cdcaf303f8467f89226f60d97c5cc39831799eba824eaff1"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
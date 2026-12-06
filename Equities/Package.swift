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
            // release-library.sh in atecce/optimates, equities-20261205-173b027 (173b0271b8479348394ce70d6baa977078a71733)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261205-173b027/equities_appleFFI.xcframework.zip",
            checksum: "8c5d82f11241578a083c292bfee51f7f9bb697a92ea843c3d5b2497b7ae5a92c"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
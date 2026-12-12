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
            // release-library.sh in atecce/optimates, equities-20261212-225f092 (225f0923b04f1c374aecb567c9e6d37dac1e31c0)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261212-225f092/equities_appleFFI.xcframework.zip",
            checksum: "393155b252f6e259b0a2439cc52161e0bdec86ac7a498e64978a4896681e9470"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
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
            // release-library.sh in atecce/optimates, equities-20261205-8c3bd96 (8c3bd96d1b6af80f272bed16589e9cc8b34865c1)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261205-8c3bd96/equities_appleFFI.xcframework.zip",
            checksum: "aa712a26008c8d19ea5a6ffe4736d937454f8e33d4919bf014ba266f5726032f"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
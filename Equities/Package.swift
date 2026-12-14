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
            // release-library.sh in atecce/optimates, equities-20261214-cdb575f (cdb575f1a88adb4be069007712010b6ab40dd0de)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261214-cdb575f/equities_appleFFI.xcframework.zip",
            checksum: "bd74062f548a017c4c9ecadcdb3a9fefddae3bb43798be01df6e893d64be960d"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
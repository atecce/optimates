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
            // release-library.sh in atecce/optimates, equities-20261207-2980892 (29808924618ae62b78200b34688b1187c1213668)
            url: "https://github.com/atecce/optimates/releases/download/equities-20261207-2980892/equities_appleFFI.xcframework.zip",
            checksum: "bdbd40d76e7f060592165ba1bb8a8d6c637f0079b8bcbc4f69b795df24e996eb"
        ),
        .target(
            name: "Equities",
            dependencies: [
                .target(name: "equities_appleFFI")
            ]
        ),
    ]
)
// swift-tools-version:5.9
// Optimates, the equities dashboards as an app, reading the equities API (atecce/equities)
// (equities/api, at api.atec.pub behind Cloudflare Access) over Connect
// (a protobuf message POSTed, Sources/Optimates/Series.swift):
// Proto/equities/v1/equities.proto, compiled to Sources/Optimates/Generated
// by proto.sh. This package is the macOS app; Optimates.xcodeproj builds the
// same sources for iOS.
//
//     set -a; source ~/.cloudflared/equities-app.env; set +a; swift run Optimates

import Foundation
import PackageDescription

// swift-protobuf: the newest release, as Xcode Cloud builds it
// (ci_scripts/ci_post_clone.sh raises it when a newer one is out). A Mac whose
// Swift is older than 6 (Xcode 15.4, Swift 5.10) can't build those: there,
// OPTIMATES_SWIFT_5_10=1 (mac.sh and proto.sh set it themselves) builds the
// last release it can, 1.34.1. The flag is the Mac's; nothing committed
// depends on it.
let swift510 = ProcessInfo.processInfo.environment["OPTIMATES_SWIFT_5_10"] != nil
let protobuf: Package.Dependency = swift510
    ? .package(url: "https://github.com/apple/swift-protobuf", exact: "1.34.1")
    : .package(url: "https://github.com/apple/swift-protobuf", from: "1.41.0")

let package = Package(
    name: "Optimates",
    platforms: [.macOS(.v14)],
    dependencies: [
        // The same in Optimates.xcodeproj; proto.sh builds the code generator
        // from it, so generated code and runtime match.
        protobuf,
        // atecce/lib's equities (pure Rust) as an xcframework released on
        // GitHub: equities/release-library.sh --into . in atecce/lib writes
        // Equities/. The same in Optimates.xcodeproj. OPTIMATES_EQUITIES_LOCAL
        // points at a package built on this Mac instead (lib's
        // equities/local-library.sh), to try a change to the Rust before it
        // is released; unset, as committed.
        .package(path: ProcessInfo.processInfo.environment["OPTIMATES_EQUITIES_LOCAL"] ?? "Equities"),
    ],
    targets: [
        .executableTarget(
            name: "Optimates",
            dependencies: [
                .product(name: "Equities", package: "Equities"),
                .product(name: "SwiftProtobuf", package: "swift-protobuf"),
            ]
        ),
        .testTarget(
            name: "OptimatesTests",
            dependencies: [
                "Optimates",
                .product(name: "SwiftProtobuf", package: "swift-protobuf"),
            ]
        ),
    ]
)

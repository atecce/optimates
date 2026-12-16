// swift-tools-version:5.9
// Optimates, the equities dashboards as an app, reading the equities API (src/, this repository)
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

// Apple's MLX (mlx-swift), for the benchmark's neural network: gated, off
// unless OPTIMATES_MLX is set (December 2026: its Metal kernels were most of
// the app's warnings and, likely, of its size and build time). To run the
// benchmark on the phone again, set it and add the package and its MLX,
// MLXNN and MLXOptimizers products back to Optimates.xcodeproj's target
// (as before commit "Gate MLX"); Benchmark.swift's MLX code is under
// canImport(MLX). Xcode Cloud writes the project's resolved file from this
// package's resolution (ci_scripts/ci_post_clone.sh). Its manifest needs
// tools 6.3, so never with OPTIMATES_SWIFT_5_10.
let mlx: [Package.Dependency] = !swift510 && ProcessInfo.processInfo.environment["OPTIMATES_MLX"] != nil
    ? [.package(url: "https://github.com/ml-explore/mlx-swift", from: "0.33.1")] : []

let package = Package(
    name: "Optimates",
    platforms: [.macOS(.v14)],
    dependencies: [
        // The same in Optimates.xcodeproj; proto.sh builds the code generator
        // from it, so generated code and runtime match.
        protobuf,
        // The apps' Rust (apple/: lib's equities and data/sqlite) as an
        // xcframework released on GitHub: ./release-library.sh --into .
        // writes Equities/. The same in Optimates.xcodeproj.
        // OPTIMATES_EQUITIES_LOCAL points at a package built on this Mac
        // instead (./local-library.sh), to try a change to the Rust before it
        // is released; unset, as committed.
        .package(path: ProcessInfo.processInfo.environment["OPTIMATES_EQUITIES_LOCAL"] ?? "Equities"),
        // Keybase's client library, released on GitHub (KeybaseLibrary/).
        .package(path: "KeybaseLibrary"),
    ] + mlx,
    targets: [
        .executableTarget(
            name: "Optimates",
            dependencies: [
                .product(name: "Equities", package: "Equities"),
                .product(name: "SwiftProtobuf", package: "swift-protobuf"),
                .product(name: "Keybase", package: "KeybaseLibrary"),
            ],
            // What Keybase's library uses of the system: Go's resolver, and
            // AVFoundation and CoreMedia (its chat's audio and video).
            linkerSettings: [.linkedLibrary("resolv"), .linkedFramework("AVFoundation"), .linkedFramework("CoreMedia")]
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

// swift-tools-version:5.9
// Keybase's client library (keybase/client's go/bind, built with gomobile):
// the whole Keybase service, in process. The apps log in to it with the
// service account's paper key and read their keys from Keybase (lib's
// equities::keybase speaks to it). Released on GitHub, as its notes say how
// it was built; the same in Optimates.xcodeproj. OPTIMATES_KEYBASE_LOCAL
// points at an xcframework built on this Mac instead, to try one; unset, as
// committed. It is relative to this folder: ../target/local/Keybase.xcframework.

import Foundation
import PackageDescription

let keybase: Target = if let local = ProcessInfo.processInfo.environment["OPTIMATES_KEYBASE_LOCAL"] {
    .binaryTarget(name: "Keybase", path: local)
} else {
    .binaryTarget(
        name: "Keybase",
        // keybase/client 59b24b9, arm64 only, Go's async preemption off
        url: "https://github.com/atecce/optimates/releases/download/keybase-59b24b9-1/Keybase.xcframework.zip",
        checksum: "9c9df7d025c5ce0adcad481a70fe4cbc58b743a5452589d8c711f9433b9dbe75"
    )
}

let package = Package(
    name: "KeybaseLibrary",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "Keybase", targets: ["Keybase"]),
    ],
    targets: [keybase]
)

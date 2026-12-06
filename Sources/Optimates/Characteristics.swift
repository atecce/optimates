import Foundation
import Equities

// Where a company sits among the listings: the characteristics' breakpoints
// the batch publishes (data/load's load-characteristics, the
// `breakpoints` release of atecce/optimates), read by equities' Rust.

/// The published breakpoints: fetched at most once a day into Caches, kept
/// when the fetch fails.
enum PublishedBreakpoints {
    static let url = URL(string: "https://github.com/atecce/optimates/releases/download/breakpoints/characteristics.json")!

    static var file: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("characteristics.json")
    }

    /// The latest month-end's, if any were ever fetched.
    static func latest() async -> Equities.Breakpoints? {
        let modified = (try? FileManager.default.attributesOfItem(atPath: file.path)[.modificationDate]) as? Date
        if modified.map({ -$0.timeIntervalSinceNow > 86_400 }) ?? true,
           let (data, response) = try? await URLSession.shared.data(from: url),
           (response as? HTTPURLResponse)?.statusCode == 200 {
            try? data.write(to: file)
        }
        guard let text = try? String(contentsOf: file, encoding: .utf8) else { return nil }
        return readBreakpoints(file: text).last
    }
}

/// "1st", "2nd", "3rd", "11th", "42nd".
func ordinal(_ n: Int) -> String {
    let suffix: String
    switch (n % 10, n % 100) {
    case (_, 11...13): suffix = "th"
    case (1, _): suffix = "st"
    case (2, _): suffix = "nd"
    case (3, _): suffix = "rd"
    default: suffix = "th"
    }
    return "\(n)\(suffix)"
}

/// The published valuation models (load-valuation's fit of the last full
/// month-end: models.json beside the breakpoints): fetched at most once a
/// day into Caches, kept when the fetch fails; the JSON as published, for
/// the local store (lib's valuation::Published).
enum PublishedModels {
    static let url = URL(string: "https://github.com/atecce/optimates/releases/download/breakpoints/models.json")!

    static var file: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("models.json")
    }

    static func latest() async -> String? {
        let modified = (try? FileManager.default.attributesOfItem(atPath: file.path)[.modificationDate]) as? Date
        if modified.map({ -$0.timeIntervalSinceNow > 86_400 }) ?? true,
           let (data, response) = try? await URLSession.shared.data(from: url),
           (response as? HTTPURLResponse)?.statusCode == 200 {
            try? data.write(to: file)
        }
        return try? String(contentsOf: file, encoding: .utf8)
    }
}

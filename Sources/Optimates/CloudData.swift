import Equities
import Foundation
#if os(iOS)
import CloudKit
#endif

// Public data from CloudKit's public database: the files the Mac uploads
// each morning (data/cloudkit: FRED's series, HUD's rents, Stooq's daily
// closes) as DataFile records named for their source and file
// ("fred/UNRATE.csv"). The read layers: the device first, then the clouds,
// then the server, then the sources themselves. The files are read by the
// same Rust that reads the sources (lib's fred_series, through Http), so
// a file from iCloud and one from FRED come out the same. The phone only,
// for now: the Mac app has no iCloud entitlement yet.

/// FRED's series from iCloud: those it has, by id.
func fredFromCloud(_ ids: [String]) async -> [String: [Point]] {
    #if os(iOS)
    let files = await PublicFiles.fetch(ids.map { "fred/\($0).csv" })
    guard !files.isEmpty else { return [:] }
    let fetched = await fredSeries(http: files, ids: ids)
    return Dictionary(fetched.filter { $0.error == nil && !$0.points.isEmpty }.map { s in
        (s.id, s.points.map { Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value) })
    }, uniquingKeysWith: { a, _ in a })
    #else
    return [:]
    #endif
}

#if os(iOS)
/// Files fetched from the public database in one request, served to lib's
/// readers as if from the source: FRED's address for a series answers
/// with its file, an address without one with 404.
final class PublicFiles: Http, @unchecked Sendable {
    private let files: [String: Data]

    private init(_ files: [String: Data]) { self.files = files }

    static func fetch(_ names: [String]) async -> PublicFiles {
        let database = CKContainer(identifier: HabitMirror.container).publicCloudDatabase
        var files: [String: Data] = [:]
        do {
            let results = try await database.records(for: names.map { CKRecord.ID(recordName: $0) }, desiredKeys: ["file"])
            for (id, result) in results {
                guard case .success(let record) = result, let asset = record["file"] as? CKAsset,
                      let url = asset.fileURL, let data = try? Data(contentsOf: url) else { continue }
                files[id.recordName] = data
            }
        } catch {
            print("public files: \(error)")
        }
        return PublicFiles(files)
    }

    var isEmpty: Bool { files.isEmpty }

    /// A fetched file's bytes, by its record name.
    func file(_ name: String) -> Data? { files[name] }

    /// The record a source's address is mirrored as: FRED's `?id=X`, fred/X.csv.
    private func name(_ url: String) -> String? {
        guard let components = URLComponents(string: url), components.host?.hasSuffix("stlouisfed.org") == true,
              let id = components.queryItems?.first(where: { $0.name == "id" })?.value else { return nil }
        return "fred/\(id).csv"
    }

    func get(url: String, headers: [Header]) async throws -> HttpReply {
        guard let name = name(url), let data = files[name] else { return HttpReply(status: 404, body: Data()) }
        return HttpReply(status: 200, body: data)
    }
}
#endif

/// A company's whole dashboard from iCloud: the API's reply as the Mac
/// exported it this morning (export-dashboards: every item, period, market
/// day, valuation model, people and metrics), nil when iCloud lacks it or
/// can't be reached. The layer after the device's own copy, before the API.
func dashboardFromCloud(_ ticker: String) async -> Equities_V1_DashboardResponse? {
    #if os(iOS)
    let name = "dashboard/\(ticker.uppercased()).pb"
    guard let bytes = await PublicFiles.fetch([name]).file(name) else { return nil }
    return try? Equities_V1_DashboardResponse(serializedBytes: bytes)
    #else
    return nil
    #endif
}

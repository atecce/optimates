import Foundation
import Equities

// Reading the sources directly, when api.atec.pub can't be reached: the
// sources' logic is Rust (atecce/lib's equities::sources, through uniffi),
// and the app lends it the network, URLSession, through equities' `Http`.
// OPTIMATES_DIRECT=1 skips the API altogether (to try this path on the Mac).

/// Whether to skip the API and read the sources directly.
let directOnly = ProcessInfo.processInfo.environment["OPTIMATES_DIRECT"] != nil

/// equities' `Http`, by URLSession: a blocking GET, as the Rust calls it,
/// which is never on the main thread (`direct` detaches).
final class URLSessionHttp: Http, @unchecked Sendable {
    func get(url: String, headers: [Header]) throws -> HttpReply {
        guard let u = URL(string: url) else { throw HttpError.Transport(message: "not a URL: \(url)") }
        var request = URLRequest(url: u, timeoutInterval: 60)
        for h in headers { request.setValue(h.value, forHTTPHeaderField: h.name) }
        let done = DispatchSemaphore(value: 0)
        var result: Result<HttpReply, Error> = .failure(HttpError.Transport(message: "no reply"))
        URLSession.shared.dataTask(with: request) { data, response, error in
            if let error {
                result = .failure(HttpError.Transport(message: error.localizedDescription))
            } else {
                result = .success(HttpReply(status: UInt16((response as? HTTPURLResponse)?.statusCode ?? 0), body: data ?? Data()))
            }
            done.signal()
        }.resume()
        done.wait()
        return try result.get()
    }
}

/// Whom the SEC should contact about this client's requests (its fair
/// access rules ask every client to say).
let edgarContact = "Alessandro Tecce root@atec.pub"

/// The companies kept on this device: equities' local store, a SQLite file
/// in Application Support (LRU.md in atecce/lib's equities).
enum LocalCompanies {
    static let store: LocalStore? = {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent(Bundle.main.bundleIdentifier ?? "Optimates", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return try? LocalStore.open(path: dir.appendingPathComponent("companies.sqlite").path)
    }()
}

/// A sync's progress lines, handed to `report` on the main actor.
final class ProgressLines: SyncProgress, @unchecked Sendable {
    let report: @MainActor (String) -> Void
    init(_ report: @escaping @MainActor (String) -> Void) { self.report = report }
    func line(text: String) { Task { @MainActor in report(text) } }
}

/// equities' name for an item ("TotalAssets"), from the .proto's case
/// (`totalAssets`): the same name, its first letter capitalized.
func itemName(_ item: Equities_V1_Item) -> String {
    let s = String(describing: item)
    return s.prefix(1).uppercased() + s.dropFirst()
}

/// The store's names for periods, and back.
let periodNames: [(Equities_V1_Period, String)] = [
    (.quarter, "3m"), (.halfYear, "6m"), (.nineMonths, "9m"), (.year, "12m"), (.pointInTime, "pit"),
]

/// A company's dashboard from the local store, syncing it from EDGAR first
/// if it isn't kept: the reported lines of `sources` (market and valuation
/// series aren't kept locally), as the charts read them. Off the main
/// thread; `progress` hears each filing a sync reads.
func companyDirect(_ ticker: String, sources: [Source], periods: [Equities_V1_Period],
                   progress: @escaping @MainActor (String) -> Void) async throws -> CompanyData {
    guard let store = LocalCompanies.store else { throw APIError.server("the local store couldn't be opened") }
    var items: [String: Equities_V1_Item] = [:]
    for case let .reported(item, _) in sources { items[itemName(item)] = item }
    let periodOf = Dictionary(uniqueKeysWithValues: periodNames.map { ($0.1, $0.0) })
    let wanted = periodNames.filter { periods.contains($0.0) }.map(\.1)
    let names = Array(items.keys)
    let series = try await Task.detached {
        if !(try store.has(ticker: ticker)) {
            _ = try store.syncEdgar(http: URLSessionHttp(), contact: edgarContact, ticker: ticker, progress: ProgressLines(progress))
        }
        return try store.series(ticker: ticker, items: names, periods: wanted)
    }.value
    var data = CompanyData()
    for s in series {
        guard let item = items[s.item], let period = periodOf[s.period] else { continue }
        data[s.currency, default: [:]][.reported(item, period)] = s.points.map {
            Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value)
        }
    }
    return data
}

/// FRED's series `ids`, read directly, off the main thread: those that
/// came, by id (the API's other series, Zillow's or the macrohistory's,
/// aren't FRED's and don't come this way).
func fredDirect(_ ids: [String]) async -> [String: [Point]] {
    let fetched = await Task.detached { fredSeries(http: URLSessionHttp(), ids: ids) }.value
    return Dictionary(fetched.filter { $0.error == nil }.map { s in
        (s.id, s.points.map { Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value) })
    }, uniquingKeysWith: { a, _ in a })
}

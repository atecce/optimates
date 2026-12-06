import Foundation
import Equities
import SwiftUI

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

/// A company's dashboard from the local store: the reported lines of
/// `sources`, and, with a Tiingo key, its market lines from its prices,
/// valued here as the server values them (equities::local::market), as the
/// charts read them, and what to say of where they're from. With `sync`
/// (the default), brought up to date from the sources first: EDGAR's
/// filings the device lacks, and the days of prices since; without it,
/// only what's kept is read (no network for the filings and prices; a
/// company not kept is still synced, there being nothing to read). Off the
/// main thread; `progress` hears each filing a sync reads, and the prices.
func companyDirect(_ ticker: String, sources: [Source], periods: [Equities_V1_Period], sync: Bool = true,
                   progress: @escaping @MainActor (String) -> Void) async throws -> (CompanyData, String) {
    guard let store = LocalCompanies.store else { throw APIError.server("the local store couldn't be opened") }
    var items: [String: Equities_V1_Item] = [:]
    for case let .reported(item, _) in sources { items[itemName(item)] = item }
    let periodOf = Dictionary(uniqueKeysWithValues: periodNames.map { ($0.1, $0.0) })
    let wanted = periodNames.filter { periods.contains($0.0) }.map(\.1)
    let names = Array(items.keys)
    // Tiingo prices US listings only.
    let source = register(of: ticker)
    let key = source == "EDGAR" ? TiingoKey.value : nil
    let lines = ProgressLines(progress)
    let (series, market, note) = try await Task.detached {
        // EDINET lists by day: the index finds a Tokyo company's reports,
        // the last 400 days the first time (its latest annual and half-year
        // reports), the newest days since on later syncs.
        let kept = try store.has(ticker: ticker)
        if source == "EDINET", sync || !kept, let edinetKey = EdinetKey.value {
            let first = !kept
            if first { lines.line(text: "EDINET's day lists, the last year… (a few minutes, once)") }
            do { _ = try store.indexEdinet(http: URLSessionHttp(), key: edinetKey, days: first ? 400 : 14) }
            catch { lines.line(text: "EDINET not reached: \(error)") }
        }
        if !(try store.has(ticker: ticker)) {
            _ = try store.sync(http: URLSessionHttp(), contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: lines)
        } else if sync {
            // Only the filings it lacks; offline, what's kept is read.
            do { _ = try store.sync(http: URLSessionHttp(), contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: lines) }
            catch { lines.line(text: "\(source) not reached: \(error)") }
        }
        let series = try store.series(ticker: ticker, items: names, periods: wanted)
        guard let key else { return (series, [Market](), source == "EDGAR" ? "from EDGAR, kept on this device; prices need a Tiingo key" : "from \(source), kept on this device") }
        // Prices are worth having without being current: a failed sync
        // (offline, a limit reached) still values what's kept.
        var note = "from EDGAR and Tiingo, kept on this device"
        if sync {
            lines.line(text: "prices from Tiingo…")
            do { _ = try store.syncPrices(http: URLSessionHttp(), key: key, ticker: ticker) }
            catch { note = "from EDGAR, kept on this device; prices not updated: \(error)" }
        }
        return (series, try store.market(http: URLSessionHttp(), ticker: ticker), note)
    }.value
    var data = CompanyData()
    for s in series {
        guard let item = items[s.item], let period = periodOf[s.period] else { continue }
        data[s.currency, default: [:]][.reported(item, period)] = s.points.map {
            Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value)
        }
    }
    // The market lines, each a day's value where it has one: the stored
    // values, and the ratios computed from them by the record's own methods
    // (lib's valuation::Market, the server's record too).
    let fields: [(Equities_V1_MarketField, (Market) -> Double?)] = [
        (.close, { $0.close }), (.marketCap, { $0.marketCap }), (.priceToBook, { $0.priceToBook() }),
        (.returnOnEquity, { $0.returnOnEquity() }), (.earningsYield, { $0.earningsYield() }), (.costOfEquity, { $0.costOfEquity }),
        (.persistence, { $0.persistence }), (.fairPriceToBook, { $0.fairPriceToBook() }), (.modelPremium, { $0.modelPremium() }),
    ]
    for m in market {
        // Days since 1970, and the currency's code ("USD").
        let time = Date(timeIntervalSince1970: TimeInterval(m.date) * 86_400)
        let currency = String(describing: m.currency).uppercased()
        for (field, value) in fields {
            guard let v = value(m) else { continue }
            data[currency, default: [:]][.market(field), default: []].append(Point(time: time, value: v))
        }
    }
    return (data, note)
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

// The device's cache (LRU.md in atecce/lib's equities): which companies it
// keeps, by lib's rule, the same on every device.
extension LocalCompanies {
    /// The store's budget on disk.
    static var budget: UInt64 { defaultCacheBudget() }

    /// Whether the device keeps the company.
    static func has(_ ticker: String) async -> Bool {
        guard let store else { return false }
        return await Task.detached { (try? store.has(ticker: ticker)) ?? false }.value
    }

    /// After a visit to the company's screen, however it was shown: the
    /// company kept on the device, brought up to date from EDGAR (only the
    /// filings it hasn't), and its prices with a Tiingo key; the visit
    /// counted; and the store kept under budget. Off the main thread; a
    /// company EDGAR doesn't have (a Taipei or Tokyo listing) isn't kept yet.
    static func keep(_ ticker: String) async {
        guard let store else { return }
        await Credentials.refresh()
        let key = TiingoKey.value
        await Task.detached {
            // EDINET's index reaches back 60 more days a visit: the history
            // fills in (and every Tokyo company gains from it).
            if register(of: ticker) == "EDINET", let edinetKey = EdinetKey.value {
                _ = try? store.indexEdinet(http: URLSessionHttp(), key: edinetKey, days: 60)
            }
            _ = try? store.sync(http: URLSessionHttp(), contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: ProgressLines { _ in })
            if let key, register(of: ticker) == "EDGAR" { _ = try? store.syncPrices(http: URLSessionHttp(), key: key, ticker: ticker) }
            try? store.visit(ticker: ticker)
            _ = try? store.evict(budget: budget)
        }.value
    }

    /// The company's pin, if it's kept here.
    static func pin(_ ticker: String) async -> Pin? {
        guard let store else { return nil }
        return await Task.detached { try? store.pin(ticker: ticker, budget: budget) }.value
    }

    static func setMark(_ ticker: String, _ mark: Bool?) async {
        guard let store else { return }
        await Task.detached { try? store.setMark(ticker: ticker, mark: mark) }.value
    }
}

/// A company's pin in the device's cache: filled and yellow when the cache
/// keeps it (two visits or more, within the budget; or marked to keep),
/// plain otherwise. Tapping a filled pin marks the company to go first;
/// tapping a plain one marks it to keep.
struct LocalPinButton: View {
    let ticker: String
    /// Changes when the screen loads from the store, so the pin reads again.
    let loads: Int
    @State private var pin: Pin?

    var body: some View {
        let kept = pin?.kept == true
        Button {
            Task {
                await LocalCompanies.setMark(ticker, !kept)
                pin = await LocalCompanies.pin(ticker)
            }
        } label: {
            Label(kept ? "Kept on this device: let it go first" : "Keep on this device",
                  systemImage: kept ? "star.fill" : "star")
        }
        .foregroundStyle(kept ? Color.yellow : Color.primary)
        .disabled(pin == nil)
        .task(id: "\(ticker) \(loads)") { pin = await LocalCompanies.pin(ticker) }
    }
}

/// The register a company's reports come from on the device: MOPS for a
/// Taipei listing ("2330.TW"), EDGAR for the rest (the store's `sync`
/// picks the same way).
func register(of ticker: String) -> String {
    let t = ticker.uppercased()
    return t.hasSuffix(".TW") ? "MOPS" : t.hasSuffix(".T") ? "EDINET" : "EDGAR"
}

extension LocalCompanies {
    /// The company valued by each published model, on this device: empty
    /// without the published models, or without market values kept (prices
    /// need a Tiingo key). Off the main thread.
    static func modelValues(_ ticker: String) async -> [ModelValue] {
        guard let store, let published = await PublishedModels.latest() else { return [] }
        return await Task.detached { (try? store.modelValues(http: URLSessionHttp(), published: published, ticker: ticker)) ?? [] }.value
    }
}

extension NaiveDate {
    /// Days since 1970 as a calendar day: "Dec 3, 2026".
    var formattedDay: String {
        var style = Date.FormatStyle.dateTime.month(.abbreviated).day().year()
        style.timeZone = TimeZone(identifier: "UTC")!
        return Date(timeIntervalSince1970: TimeInterval(self) * 86_400).formatted(style)
    }
}

/// "Fitted to prices (…): $1.5tn · the market ×3.47".
func deviceLine(_ m: ModelValue) -> String {
    guard let value = m.value else { return m.description }
    let ratio = (m.marketValue / value).formatted(.number.precision(.fractionLength(2)))
    return "\(m.description): \(compactDollars(value)) · the market ×\(ratio)"
}

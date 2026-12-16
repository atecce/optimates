import Foundation
import Equities
import SwiftUI

// Reading the sources directly, when api.atec.pub can't be reached: the
// sources' logic is Rust (atecce/lib's equities::sources, through uniffi),
// and the app lends it the network, URLSession, through equities' `Http`.
// OPTIMATES_DIRECT=1 skips the API altogether (to try this path on the Mac).

/// Whether to skip the API and read the sources directly.
let directOnly = ProcessInfo.processInfo.environment["OPTIMATES_DIRECT"] != nil

/// equities' `Http`, by URLSession's async API: Rust awaits it (its syncs
/// on threads of their own), and no thread here waits. Errors don't quote
/// the URL (EDINET's holds the user's key).
final class URLSessionHttp: Http, @unchecked Sendable {
    func get(url: String, headers: [Header]) async throws -> HttpReply {
        guard let u = URL(string: url) else { throw HttpError.Transport(message: "not a URL") }
        var request = URLRequest(url: u, timeoutInterval: 60)
        for h in headers { request.setValue(h.value, forHTTPHeaderField: h.name) }
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            return HttpReply(status: UInt16((response as? HTTPURLResponse)?.statusCode ?? 0), body: data)
        } catch {
            throw HttpError.Transport(message: (error as? URLError).map { "network error \($0.code.rawValue)" } ?? "no reply")
        }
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
func itemName(_ item: Equities_Records_V1_Item) -> String {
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
    var items: [String: Equities_Records_V1_Item] = [:]
    for case let .reported(item, _) in sources { items[itemName(item)] = item }
    let periodOf = Dictionary(uniqueKeysWithValues: periodNames.map { ($0.1, $0.0) })
    let wanted = periodNames.filter { periods.contains($0.0) }.map(\.1)
    let names = Array(items.keys)
    // Tiingo prices US listings only.
    let source = register(of: ticker)
    let key = source == "EDGAR" ? TiingoKey.value : nil
    let lines = ProgressLines(progress)
    // The store's fetching methods are async: their work runs on threads of
    // Rust's own, so nothing here waits on a Swift thread.
    let http = URLSessionHttp()
    let kept = try store.has(ticker: ticker)
    // EDINET lists by day: the index finds a Tokyo company's reports, the
    // last 400 days the first time (its latest annual and half-year
    // reports), the newest days since on later syncs.
    if source == "EDINET", sync || !kept, let edinetKey = EdinetKey.value {
        if !kept { lines.line(text: "EDINET's day lists, the last year… (a few minutes, once)") }
        do { _ = try await store.indexEdinet(http: http, key: edinetKey, days: kept ? 14 : 400) }
        catch { lines.line(text: "EDINET not reached: \(error)") }
    }
    if !kept && libraryCarries(ticker: ticker) {
        // The library carries its statements and closes: a sync adds the
        // rest (cover pages' shares, other items) when it can.
        do { _ = try await store.sync(http: http, contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: lines) }
        catch { lines.line(text: "\(source) not reached: the library's own statements and closes") }
    } else if !kept {
        _ = try await store.sync(http: http, contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: lines)
    } else if sync {
        // Only the filings it lacks; offline, what's kept is read.
        do { _ = try await store.sync(http: http, contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker, progress: lines) }
        catch { lines.line(text: "\(source) not reached: \(error)") }
    }
    let series = try store.series(ticker: ticker, items: names, periods: wanted)
    var market: [Market] = []
    var note = source == "EDGAR" ? "from EDGAR, kept on this device; prices need a Tiingo key" : "from \(source), kept on this device"
    if let key {
        // Prices are worth having without being current: a failed sync
        // (offline, a limit reached) still values what's kept.
        note = "from EDGAR and Tiingo, kept on this device"
        if sync {
            lines.line(text: "prices from Tiingo…")
            do { _ = try await store.syncPrices(http: http, key: key, ticker: ticker) }
            catch { note = "from EDGAR, kept on this device; prices not updated: \(error)" }
        }
        market = try await store.market(http: http, ticker: ticker)
    }
    // The market lines as from the API: the same records, the same lines.
    var data = marketLines(market)
    for s in series {
        guard let item = items[s.item], let period = periodOf[s.period] else { continue }
        data[s.currency, default: [:]][.reported(item, period)] = s.points.map {
            Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value)
        }
    }
    return (data, note)
}

/// FRED's series `ids`, read directly, off the main thread: those that
/// came, by id (the API's other series, Zillow's or the macrohistory's,
/// aren't FRED's and don't come this way).
func fredDirect(_ ids: [String]) async -> [String: [Point]] {
    let fetched = await fredSeries(http: URLSessionHttp(), ids: ids)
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

    /// Whether the device can show the company without a network: it keeps
    /// it, or the library carries it (Apple, NVIDIA, Tesla).
    static func available(_ ticker: String) async -> Bool {
        if libraryCarries(ticker: ticker) { return store != nil }
        return await has(ticker)
    }

    /// After a visit to the company's screen, however it was shown: the
    /// store's `keep`, in Rust, in the background (the EDINET index a little
    /// further back, the company brought up to date from its register, its
    /// prices, the visit counted, the store kept under budget), with the
    /// keys the device has.
    /// A visit counted, nothing fetched: when the company came from the
    /// device, iCloud or the API, so the sources aren't asked.
    static func visit(_ ticker: String) async {
        guard let store else { return }
        await Task.detached { try? store.visit(ticker: ticker) }.value
    }

    static func keep(_ ticker: String) async {
        guard let store else { return }
        await Credentials.refresh()
        _ = await store.keep(http: URLSessionHttp(), contact: edgarContact, edinetKey: EdinetKey.value,
                             tiingoKey: TiingoKey.value, ticker: ticker, budget: budget)
        // The visit counted: to the other devices; and any of their habits
        // waiting for this company, folded in.
        _ = await Task.detached { try? store.foldPendingHabits() }.value
        Habits.changed(ticker)
    }

    /// A company marked to keep on another device: brought here without
    /// counting a visit, from iCloud (this morning's export of the API's
    /// reply, kept as the device's copy) when it's there, else from its
    /// register, with its prices.
    static func fetch(_ ticker: String) async {
        guard let store else { return }
        if let cloud = await dashboardFromCloud(ticker) {
            await MainActor.run { ReplyCache.shared.put("dashboard/\(ticker.uppercased())", cloud) }
            _ = await Task.detached { try? store.foldPendingHabits() }.value
            return
        }
        await Credentials.refresh()
        let http = URLSessionHttp()
        _ = try? await store.sync(http: http, contact: edgarContact, edinetKey: EdinetKey.value, ticker: ticker,
                                  progress: ProgressLines { _ in })
        if let key = TiingoKey.value { _ = try? await store.syncPrices(http: http, key: key, ticker: ticker) }
        _ = await Task.detached { try? store.foldPendingHabits() }.value
    }

    /// The company's pin, if it's kept here.
    static func pin(_ ticker: String) async -> Pin? {
        guard let store else { return nil }
        return await Task.detached { try? store.pin(ticker: ticker, budget: budget) }.value
    }

    static func setMark(_ ticker: String, _ mark: Bool?) async {
        guard let store else { return }
        await Task.detached { try? store.setMark(ticker: ticker, mark: mark) }.value
        Habits.changed(ticker)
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
        return (try? await store.modelValues(http: URLSessionHttp(), published: published, ticker: ticker)) ?? []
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

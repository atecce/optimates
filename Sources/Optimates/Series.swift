import SwiftProtobuf
import Equities
import Foundation

/// A value at a date.
struct Point {
    let time: Date
    let value: Double
}

/// A named line on a chart.
struct Series: Identifiable {
    let name: String
    let points: [Point]
    var id: String { name }
}

/// What a chart line draws: the API's own terms (Generated/equities.pb.swift,
/// from Proto/equities/v1/equities.proto), so the compiler checks every line against it.
enum Source: Hashable {
    /// A reported item for a period.
    case reported(Equities_Records_V1_Item, Equities_V1_Period)
    /// A market line: a stored value of a market day, or a ratio of it.
    case market(MarketField)
    /// A valuation model's market value, by the model's name.
    case valuation(String)
    /// What the company says about its people (its filings' labor readings),
    /// or what's computed from them here.
    case labor(LaborField)
    /// An operating metric the company reports in prose, by name
    /// (company_metric: "long_term_stay_share").
    case metric(String)
}

/// A people line: a 10-K's headcount, a proxy's median pay and pay ratio,
/// and revenue per employee, computed here from the year's revenue.
enum LaborField: Hashable {
    case employees, medianPay, payRatio, revenuePerEmployee
}

/// The labor readings as lines, under USD: each 10-K's headcount at its
/// report date, each proxy's median pay and ratio at its filing date, and
/// revenue per employee where a fiscal year's revenue ends within two
/// months of a headcount's date.
func laborLines(_ facts: [Equities_V1_LaborFact], revenue: [Point]) -> [Source: [Point]] {
    let day = { (d: Int32) in Date(timeIntervalSince1970: TimeInterval(d) * 86_400) }
    var out: [Source: [Point]] = [:]
    for f in facts {
        if f.hasEmployees, f.reportEpochDay > 0 {
            let at = day(f.reportEpochDay)
            out[.labor(.employees), default: []].append(Point(time: at, value: f.employees))
            if let r = revenue.min(by: { abs($0.time.timeIntervalSince(at)) < abs($1.time.timeIntervalSince(at)) }),
               abs(r.time.timeIntervalSince(at)) < 62 * 86_400, f.employees > 0 {
                out[.labor(.revenuePerEmployee), default: []].append(Point(time: at, value: r.value / f.employees))
            }
        }
        if f.hasMedianPay { out[.labor(.medianPay), default: []].append(Point(time: day(f.filedEpochDay), value: f.medianPay)) }
        if f.hasPayRatio { out[.labor(.payRatio), default: []].append(Point(time: day(f.filedEpochDay), value: f.payRatio)) }
    }
    return out.mapValues { $0.sorted { $0.time < $1.time } }
}

/// A market line: of lib's valuation::Market, the stored values (close,
/// market cap, cost of equity, persistence) and the ratios its methods
/// compute (price-to-book, ROE, earnings yield, the model's price-to-book
/// and premium). The wire carries the records; these are drawn from them.
enum MarketField: CaseIterable, Hashable {
    case close, marketCap, priceToBook, returnOnEquity, earningsYield, costOfEquity, persistence, fairPriceToBook, modelPremium
    /// The last four quarters' price-to-earnings, the market's and Ohlson's
    /// (its fair market value over the same earnings): only where earnings
    /// are positive, and not past 500 (earnings near nothing).
    case priceToEarnings, fairPriceToEarnings

    /// The line's value on a market day, where it has one.
    func value(_ m: Market) -> Double? {
        if self == .priceToEarnings || self == .fairPriceToEarnings {
            guard let ey = m.earningsYield(), ey > 1.0 / 500 else { return nil }
            if self == .priceToEarnings { return 1 / ey }
            guard let pb = m.priceToBook(), pb > 0, let fair = m.fairPriceToBook() else { return nil }
            return fair / pb / ey
        }
        return switch self {
        case .priceToEarnings, .fairPriceToEarnings: nil
        case .close: m.close
        case .marketCap: m.marketCap
        case .priceToBook: m.priceToBook()
        case .returnOnEquity: m.returnOnEquity()
        case .earningsYield: m.earningsYield()
        case .costOfEquity: m.costOfEquity
        case .persistence: m.persistence
        case .fairPriceToBook: m.fairPriceToBook()
        case .modelPremium: m.modelPremium()
        }
    }
}

/// A company's dashboard data, by currency, then by line.
typealias CompanyData = [String: [Source: [Point]]]

/// Market days as the charts read them: every market line, each day's value
/// where it has one, under the day's currency. The same for the API's
/// records and the device's own (lib's valuation::Market either way).
func marketLines(_ days: [Market]) -> CompanyData {
    var data = CompanyData()
    for m in days {
        let time = Date(timeIntervalSince1970: TimeInterval(m.date) * 86_400)
        let currency = String(describing: m.currency).uppercased()
        for field in MarketField.allCases {
            guard let v = field.value(m) else { continue }
            data[currency, default: [:]][.market(field), default: []].append(Point(time: time, value: v))
        }
    }
    return data
}

/// Everything the given lines need, each item in each of `periods`, every
/// currency, in one call.
/// The request for those lines: each item once, in the .proto's order, and
/// the market days if any market line is wanted.
func dashboardRequest(_ ticker: String, sources: [Source], periods: [Equities_V1_Period]) -> Equities_V1_DashboardRequest {
    var request = Equities_V1_DashboardRequest()
    request.ticker = ticker
    request.periods = periods
    var items = Set<Equities_Records_V1_Item>()
    for source in sources {
        switch source {
        case let .reported(item, _): items.insert(item)
        case .market: request.marketDays = true
        case .valuation: request.valuationModels = true
        case .labor: request.labor = true
        case .metric: request.metrics = true
        }
    }
    // Small, and every company page shows them: the factor model's
    // reading, and the metrics (product lines' revenue and cost, for any
    // company whose filings tag them).
    request.factorModel = true
    request.metrics = true
    request.items = items.sorted { $0.rawValue < $1.rawValue }
    return request
}

/// A dashboard reply as the charts read it: each series under its currency and
/// line, its days as dates; the market days' lines (marketLines).
func companyData(_ response: Equities_V1_DashboardResponse) -> CompanyData {
    var data = marketLines(response.market.map(Market.init(record:)))
    for series in response.series {
        let source: Source
        switch series.of {
        case let .reported(r)?: source = .reported(r.item, r.period)
        case let .valuationModel(name)?: source = .valuation(name)
        // A kind of series newer than this app: not drawn.
        case nil: continue
        }
        data[series.currency, default: [:]][source] = series.points.map {
            Point(time: Date(timeIntervalSince1970: TimeInterval($0.epochDay) * 86_400), value: $0.value)
        }
    }
    // The operating metrics, each at its quarter's end ("Q1 2024"), in order.
    var metrics: [Source: [Point]] = [:]
    for m in response.metrics {
        let parts = m.period.split(separator: " ")
        guard parts.count == 2, let q = Int(parts[0].dropFirst()), let y = Int(parts[1]), (1...4).contains(q),
              let end = Calendar(identifier: .gregorian).date(from: DateComponents(timeZone: TimeZone(identifier: "UTC"), year: y, month: q * 3 + 1, day: 1))?.addingTimeInterval(-86_400)
        else { continue }
        metrics[.metric(m.metric), default: []].append(Point(time: end, value: m.value))
    }
    // Vehicles built and not delivered, where a maker reports both: each
    // quarter's production less its deliveries, and their running total.
    if let made = metrics[.metric("vehicles_produced")], let sold = metrics[.metric("vehicles_delivered")] {
        let delivered = Dictionary(sold.map { ($0.time, $0.value) }, uniquingKeysWith: { a, _ in a })
        var total = 0.0
        var quarter: [Point] = [], running: [Point] = []
        for p in made.sorted(by: { $0.time < $1.time }) {
            guard let d = delivered[p.time] else { continue }
            total += p.value - d
            quarter.append(Point(time: p.time, value: p.value - d))
            running.append(Point(time: p.time, value: total))
        }
        metrics[.metric(AutomakerPage.unsoldQuarter)] = quarter
        metrics[.metric(AutomakerPage.unsoldTotal)] = running
    }
    // Each product line's gross margin, where its filings give both its
    // revenue and its cost: "margin:<line>", in percent.
    for case let (.metric(name), revenue) in metrics where name.hasPrefix("revenue:") {
        let line = name.dropFirst("revenue:".count)
        guard let cost = metrics[.metric("cost:\(line)")] else { continue }
        let costs = Dictionary(cost.map { ($0.time, $0.value) }, uniquingKeysWith: { a, _ in a })
        metrics[.metric("margin:\(line)")] = revenue.compactMap { r in
            guard let c = costs[r.time], r.value > 0 else { return nil }
            return Point(time: r.time, value: (r.value - c) / r.value * 100)
        }
    }
    for (source, points) in metrics {
        data["USD", default: [:]][source] = points.sorted { $0.time < $1.time }
    }
    // The people lines, revenue per employee from the dollar revenue.
    if !response.labor.isEmpty {
        let revenue = data["USD"]?[.reported(.revenue, .year)] ?? []
        data["USD", default: [:]].merge(laborLines(response.labor, revenue: revenue)) { _, new in new }
    }
    return data
}

extension Market {
    /// The wire's record (records.proto, generated from this very type) as
    /// the type itself.
    init(record r: Equities_Records_V1_Market) {
        let currency: Currency = switch r.currency {
        case .twd: .twd
        case .eur: .eur
        case .gbp: .gbp
        case .jpy: .jpy
        case .cny: .cny
        default: .usd
        }
        self.init(ticker: r.ticker, date: r.date, currency: currency, close: r.close, marketCap: r.marketCap,
                  book: r.hasBook ? r.book : nil, income: r.hasIncome ? r.income : nil,
                  averageBook: r.hasAverageBook ? r.averageBook : nil,
                  costOfEquity: r.hasCostOfEquity ? r.costOfEquity : nil, persistence: r.hasPersistence ? r.persistence : nil)
    }
}

enum APIError: Error {
    /// Cloudflare Access wants a sign-in: none yet, or it expired.
    case signIn
    /// The API refused the call or failed: its message.
    case server(String)
}

/// A call of the .proto's `Equities` service: its path, and the message
/// types it takes and returns, so a call can't send or expect the wrong one.
/// One per rpc; the messages themselves are generated (proto.sh).
struct Method<Input: SwiftProtobuf.Message, Output: SwiftProtobuf.Message> {
    let path: String

    static var tickers: Method<Equities_V1_TickersRequest, Equities_V1_TickersResponse> {
        .init(path: "equities.v1.Equities/Tickers")
    }
    static var dashboard: Method<Equities_V1_DashboardRequest, Equities_V1_DashboardResponse> {
        .init(path: "equities.v1.Equities/Dashboard")
    }
    static var holdings: Method<Equities_V1_HoldingsRequest, Equities_V1_HoldingsResponse> {
        .init(path: "equities.v1.Equities/Holdings")
    }
    static var macro: Method<Equities_V1_MacroRequest, Equities_V1_MacroResponse> {
        .init(path: "equities.v1.Equities/Macro")
    }
    /// The owner's records: never through ReplyCache, they belong in iCloud
    /// and the device, not a cache.
    static var transactions: Method<Equities_V1_TransactionsRequest, Equities_V1_TransactionsResponse> {
        .init(path: "equities.v1.Equities/Transactions")
    }
    static var leaseTerms: Method<Equities_V1_LeaseTermsRequest, Equities_V1_LeaseTermsResponse> {
        .init(path: "equities.v1.Equities/LeaseTerms")
    }
    static var leases: Method<Equities_V1_LeasesRequest, Equities_V1_LeasesResponse> {
        .init(path: "equities.v1.Equities/Leases")
    }
    static var rents: Method<Equities_V1_RentsRequest, Equities_V1_RentsResponse> {
        .init(path: "equities.v1.Equities/Rents")
    }
    static var prices: Method<Equities_V1_PricesRequest, Equities_V1_PricesResponse> {
        .init(path: "equities.v1.Equities/Prices")
    }
    static var fund: Method<Equities_V1_FundRequest, Equities_V1_FundResponse> {
        .init(path: "equities.v1.Equities/Fund")
    }
    /// Never through ReplyCache: keys belong in the Keychain, not on disk.
    static var credentials: Method<Equities_V1_CredentialsRequest, Equities_V1_CredentialsResponse> {
        .init(path: "equities.v1.Equities/Credentials")
    }
}

/// The equities API (lib's `equities/api`), at api.atec.pub behind
/// Cloudflare Access. A person is let through with their Access session
/// (`cf-access-token`), the Mac and scripts with the service token's headers.
///
/// Calls are the Connect protocol's unary calls (connectrpc.com/docs/protocol):
/// the request message POSTed as protobuf to `/<package>.<Service>/<Method>`,
/// the reply the response message, or a status with `{"code", "message"}`.
struct API {
    let base: URL
    let headers: [String: String]

    /// From the settings (the Keychain, else the environment).
    static func current() -> API {
        let s = ServerSettings.load()
        var headers: [String: String] = [:]
        if let session = s.session, !session.isExpired {
            headers["cf-access-token"] = session.token
        } else if let token = s.serviceToken {
            headers["CF-Access-Client-Id"] = token.id
            headers["CF-Access-Client-Secret"] = token.secret
        }
        return API(base: s.serverURL, headers: headers)
    }

    func call<Input, Output>(_ method: Method<Input, Output>, _ input: Input) async throws -> Output {
        try Output(serializedBytes: try await raw(method.path, try input.serializedData()))
    }

    /// A call as bytes: the request message in, the reply message out. What
    /// `call` does once typed; on its own, it replays a kept request (pinned
    /// replies, refreshed at launch) without knowing its messages' types.
    func raw(_ path: String, _ body: Data) async throws -> Data {
        // No credentials: Access would only send us to its login page.
        guard !headers.isEmpty else { throw APIError.signIn }
        var request = URLRequest(url: base.appendingPathComponent(path), timeoutInterval: 30)
        request.httpMethod = "POST"
        request.setValue("application/proto", forHTTPHeaderField: "Content-Type")
        request.setValue("1", forHTTPHeaderField: "Connect-Protocol-Version")
        request.setValue("30000", forHTTPHeaderField: "Connect-Timeout-Ms")
        for (k, v) in headers { request.setValue(v, forHTTPHeaderField: k) }
        request.httpBody = body

        // In a task of its own: SwiftUI cancels a view's task when it thinks
        // the view went away (on iPhone, while opening a company), and
        // URLSession would drop the call half done. Finished, its result goes
        // to whoever still waits.
        let sent = request
        let (data, response) = try await Task { try await API.session.data(for: sent) }.value
        let http = response as? HTTPURLResponse
        let status = http?.statusCode ?? 0
        if status == 200, http?.value(forHTTPHeaderField: "Content-Type")?.hasPrefix("application/proto") == true {
            return data
        }
        // A redirect is Access sending us to its login page (not followed:
        // see NoRedirects): the session is gone or no longer accepted.
        if (300..<400).contains(status) { throw APIError.signIn }
        let error = try? JSONDecoder().decode(ConnectError.self, from: data)
        switch error?.code {
        case "unauthenticated", "permission_denied": throw APIError.signIn
        case _ where status == 401 || status == 403: throw APIError.signIn
        default: throw APIError.server(error?.message ?? "\(base.host ?? "the server"): HTTP \(status)")
        }
    }

    /// A Connect error's body.
    private struct ConnectError: Decodable {
        let code: String
        let message: String?
    }

    private static let session = URLSession(configuration: .ephemeral, delegate: NoRedirects(), delegateQueue: nil)

    private final class NoRedirects: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
            completionHandler(nil)
        }
    }
}

/// A line's value at `date`: its last point on or before it, as a dashboard
/// reads a quarter's figure until the next. nil before its first point, and
/// over a year after its last (a delisting, a change of currency).
extension Series {
    func value(at date: Date) -> Double? {
        guard let p = points.last(where: { $0.time <= date }),
              date.timeIntervalSince(p.time) < 400 * 86_400 else { return nil }
        return p.value
    }
}

/// Whether `error` is only a cancellation: nothing to show.
func isCancellation(_ error: Error) -> Bool {
    error is CancellationError || (error as? URLError)?.code == .cancelled
}

/// A message for an error.
func describe(_ error: Error) -> String {
    switch error {
    case APIError.signIn: return "Sign in to Cloudflare Access: Server settings, Sign in with email."
    case let APIError.server(message): return message
    default: return error.localizedDescription
    }
}

/// `data` with the library's own breakdowns of `ticker` (Apple's, NVIDIA's,
/// Tesla's revenue by product, region and segment, read from their filed
/// tables, compiled in: library_breakdowns) in the dollars, in place of the
/// lines their filings' XBRL tags gave for the same: the same charts, on
/// any device, offline included. Others' data as it was.
func withLibraryBreakdowns(_ ticker: String, _ data: CompanyData) -> CompanyData {
    let found = libraryBreakdowns(ticker: ticker)
    guard !found.isEmpty else { return data }
    var usd = data["USD"] ?? [:]
    // The tagged lines the library's replace: revenue, margin and income
    // by product, geography or segment.
    for source in usd.keys {
        guard case let .metric(name) = source, let colon = name.firstIndex(of: ":") else { continue }
        if ["revenue", "margin", "income"].contains(String(name[..<colon])) { usd[source] = nil }
    }
    for s in found {
        usd[.metric(s.name)] = zip(s.times, s.values).map { Point(time: Date(timeIntervalSince1970: TimeInterval($0)), value: $1) }
    }
    var out = data
    out["USD"] = usd
    return out
}

/// A product line's member name, as a company tags it in XBRL, for people:
/// its words split at the capitals ("AutomotiveRegulatoryCredits" →
/// "Automotive Regulatory Credits", "US" whole), a leading lone I joined
/// and lowercased ("IPhone" → "iPhone"), a trailing "Segment" dropped. A member whose words run together, where the
/// split can't tell ("Homeand"), is named here.
func productLineName(_ member: String) -> String {
    let named = ["WearablesHomeandAccessories": "Wearables, Home and Accessories"]
    if let name = named[member] { return name }
    // A line as a filing's table prints it (the library's breakdowns,
    // withLibraryBreakdowns): already for people.
    if member.contains(" ") || member.first?.isLowercase == true { return member }
    // A word starts at a capital after a small letter ("GreaterChina"), or
    // at the last capital of a run before a small letter ("USSales" → "US
    // Sales"); a run of capitals ("US") stays whole.
    let chars = Array(member)
    var words: [String] = []
    var word = ""
    for (i, c) in chars.enumerated() {
        let previous = i > 0 ? chars[i - 1] : nil
        let next = i + 1 < chars.count ? chars[i + 1] : nil
        let starts = c.isUppercase && !word.isEmpty
            && (previous?.isLowercase == true || (previous?.isUppercase == true && next?.isLowercase == true))
        if starts { words.append(word); word = "" }
        word.append(c)
    }
    if !word.isEmpty { words.append(word) }
    // Apple's "iPhone", "iPad": a lone leading I, lowercased and joined.
    if words.count > 1, words[0] == "I" { words = ["i" + words[1]] + words.dropFirst(2) }
    // Apple's geographic segments: "Americas Segment" → "Americas".
    if words.count > 1, words.last == "Segment" { words.removeLast() }
    return words.joined(separator: " ")
}

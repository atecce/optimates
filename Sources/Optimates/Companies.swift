import Equities
import SwiftUI

/// The view model's contract, beside the data model's (lib's uniffi
/// records): what a company's screen offers beyond its statements and how.
/// Every ticker has the default page; a company that needs more gets a type
/// of its own, found by ticker, as lib's equities::company finds a
/// company's accounting module by issuer.
protocol CompanyPage {
    var ticker: String { get }
    /// A line under the title, saying what the company is, if it says
    /// something the ticker doesn't.
    var tagline: String? { get }
    /// What branches off the company's view, in order.
    var branches: [CompanyBranch] { get }
    /// Charts of what sets this company apart on its books, first on their
    /// tab (a stock's on Stocks, a flow's on Flows): the dashboard's panels
    /// for everyone come after.
    var panels: [CompanyPanel] { get }
    /// Charts of the operating metrics it reports in prose (company_metric),
    /// first of all on the Flows tab: what the company is about, by its own
    /// account, when no statement carries it.
    var metricPanels: [MetricPanel] { get }
    /// What Apple's on-device model is told the company is before it reads
    /// the figures (the brief, Brief.swift): its business, and what matters
    /// in its numbers.
    var briefContext: String? { get }
    /// The brief's figures beyond the statements and the market: the
    /// company's own operating metrics, each its latest and a year before.
    func briefExtras(_ lines: [Source: [Point]]) -> [String]
    /// What the page says about the company that might draw the owner to it,
    /// as features for the attention model learned on the device
    /// (Attention.swift), by name: the same names for every company.
    var attentionSignals: [String: Double] { get }
    /// Models fitted on the device to this company's own series
    /// (Learners.swift): each a target predicted from features a quarter
    /// or more before it.
    var learners: [CompanyLearner] { get }
    /// What kind of business it is, as far as we know it: its kind's
    /// panels come before its own (kindPanels).
    var kind: CompanyKind { get }
}

/// Kinds of business, which read differently on the books. Unknown until a
/// company is studied; then the general assumptions give way to its
/// kind's, and as it's learned, to its own page.
enum CompanyKind {
    case unknown
    /// An operation that keeps little book and returns its cash to its
    /// shareholders at once (Apple): earnings against what's returned.
    case operation
    /// A book that grows and is managed as securities, with little leverage
    /// (Berkshire) or a lot (JPMorgan, Goldman Sachs).
    case bookAccumulator(leveraged: Bool)
    /// A maker of vehicles, which may also lend to the buyers (a captive
    /// lender: GM, Ford) or not (Tesla).
    case automaker(financier: Bool)
}

/// What a model learned on the device predicts, and from what: the target
/// series, the features, how many quarters the features lead it.
struct CompanyLearner {
    let title: String
    let target: (String, Source)
    let features: [(String, Source)]
    var lag: UInt32 = 1

    var sources: [Source] { [target.1] + features.map(\.1) }
}

/// A chart of one company's: its lines by item, each a stock (balance
/// sheet, at a point in time) or a flow (over the period chosen).
struct CompanyPanel {
    enum Kind { case stock, flow }
    let title: String
    let kind: Kind
    let lines: [(String, Equities_Records_V1_Item)]
    var log = false
}

// The defaults every page has (Swift's way of an abstract base: a protocol
// whose extension implements it; a page overrides only what's its own).
extension CompanyPage {
    var tagline: String? { nil }
    var panels: [CompanyPanel] { [] }
    var metricPanels: [MetricPanel] { [] }
    var briefContext: String? { tagline }

    /// By default: next quarter's revenue, from this quarter's revenue,
    /// operating cash flow and research and development.
    var learners: [CompanyLearner] { [Self.revenueLearner] }
    var kind: CompanyKind { .unknown }

    /// Its kind's panels, then its own: what the dashboard draws first.
    var allPanels: [CompanyPanel] { kindPanels + panels }

    /// The panels every company of its kind shares.
    var kindPanels: [CompanyPanel] {
        switch kind {
        case .unknown:
            return []
        case .operation:
            return [
                CompanyPanel(title: "an operation: earnings against what's returned to shareholders", kind: .flow, lines: [
                    ("net income", .netIncome),
                    ("buybacks", .paymentsRelatedToRepurchasesOfCommonStock),
                    ("dividends", .dividendsPaid),
                    ("operating cash flow", .netCashProvidedByOperatingActivities),
                ]),
                CompanyPanel(title: "the book it keeps, against its cash and securities", kind: .stock, lines: [
                    ("stockholders' equity", .stockholdersEquity),
                    ("cash", .cashAndCashEquivalents),
                    ("marketable securities", .marketableSecurities),
                    ("total debt", .totalDebt),
                ]),
            ]
        case let .bookAccumulator(leveraged):
            return [
                CompanyPanel(title: leveraged ? "a leveraged book: equity against the liabilities it carries" : "a book that accumulates: equity against what it holds",
                             kind: .stock, lines: [
                    ("stockholders' equity", .stockholdersEquity),
                    ("marketable securities", .marketableSecurities),
                    ("total assets", .totalAssets),
                    ("total liabilities", .totalLiabilities),
                ], log: true),
                CompanyPanel(title: leveraged ? "what the book earns: interest and the rest" : "what the book earns, and what it pays out", kind: .flow, lines:
                    leveraged ? [("net interest income", .netInterestIncome), ("noninterest income", .noninterestIncome), ("net income", .netIncome)]
                              : [("net income", .netIncome), ("operating cash flow", .netCashProvidedByOperatingActivities), ("buybacks", .paymentsRelatedToRepurchasesOfCommonStock), ("dividends", .dividendsPaid)]),
            ]
        case let .automaker(financier):
            var p = [
                CompanyPanel(title: "what it makes and sells, against its margin", kind: .flow, lines: [
                    ("automotive revenue", .automotiveRevenue),
                    ("revenue", .revenue),
                    ("gross profit", .grossProfit),
                ]),
            ]
            if financier {
                p.append(CompanyPanel(title: "a lender too: what it's owed by buyers, against what it borrowed to lend", kind: .stock, lines: [
                    ("finance receivables, current", .financeReceivablesCurrent),
                    ("finance receivables, later", .financeReceivablesNonCurrent),
                    ("financial-services debt", .financialServicesDebt),
                    ("automotive debt", .automotiveDebt),
                ]))
            }
            return p
        }
    }

    static var revenueLearner: CompanyLearner {
        CompanyLearner(title: "revenue next quarter, from this quarter's revenue, cash flow and R&D",
                       target: ("revenue", .reported(.revenue, .quarter)),
                       features: [("revenue", .reported(.revenue, .quarter)),
                                  ("operating cash flow", .reported(.netCashProvidedByOperatingActivities, .quarter)),
                                  ("R&D", .reported(.researchAndDevelopment, .quarter))])
    }

    /// By default: whether a report is written about it, and whether it has
    /// a page of its own.
    var attentionSignals: [String: Double] {
        ["report": branches.isEmpty ? 0 : 1, "ownPage": CompanyPages.hasOwnPage(ticker) ? 1 : 0]
    }

    /// By default: every line of its metric panels, the latest reading and
    /// the one about a year before it.
    func briefExtras(_ lines: [Source: [Point]]) -> [String] {
        metricPanels.flatMap(\.lines).compactMap { name, metric in
            guard let points = lines[.metric(metric)], let last = points.last else { return nil }
            let value = last.value.formatted(.number.precision(.fractionLength(0...1)))
            var line = "\(name): \(value) (\(last.time.formatted(.dateTime.year().quarter())))"
            if let before = points.last(where: { $0.time <= last.time.addingTimeInterval(-330 * 86_400) }), before.value != 0 {
                let change = (last.value / before.value - 1) * 100
                line += ", against \(before.value.formatted(.number.precision(.fractionLength(0...1)))) a year before (\(change >= 0 ? "+" : "")\(change.formatted(.number.precision(.fractionLength(0))))%)"
            }
            return line
        }
    }

    /// By default: its report, if one's been written (lib's reports), then
    /// every report that names it (a pair, a thesis).
    var branches: [CompanyBranch] {
        let t = ticker.uppercased()
        return CompanyPages.reports
            .filter { $0.ticker == t || $0.companies.contains(t) }
            .sorted { ($0.ticker != t ? 1 : 0, $0.ticker) < ($1.ticker != t ? 1 : 0, $1.ticker) }
            .map { .report($0) }
    }
}

/// A view off a company's: a screen of its own, reached from a row.
enum CompanyBranch: Identifiable {
    case report(Report)

    var id: String {
        switch self {
        case let .report(r): "report/\(r.ticker)"
        }
    }

    var title: String {
        switch self {
        case let .report(r): r.title
        }
    }

    var subtitle: String {
        switch self {
        case let .report(r): "Report · \(r.date)"
        }
    }

    var systemImage: String {
        switch self {
        case .report: "doc.text"
        }
    }

    @ViewBuilder var destination: some View {
        switch self {
        case let .report(r): ReportView(report: r)
        }
    }
}

/// The page every ticker has.
struct DefaultPage: CompanyPage {
    let ticker: String
}

/// Intuit: its report first, what it sells under the title, and what sets
/// it apart on its books: equity that is mostly goodwill from Credit Karma
/// and Mailchimp; a year made in the tax season (the quarter to April);
/// cash earned well above net income, and more of it returned than earned.
struct IntuitPage: CompanyPage {
    let ticker = "INTU"
    var tagline: String? { "TurboTax, Credit Karma, QuickBooks" }

    var panels: [CompanyPanel] {[
        CompanyPanel(title: "equity, mostly goodwill (Credit Karma 2020, Mailchimp 2021)", kind: .stock, lines: [
            ("stockholders' equity", .stockholdersEquity),
            ("goodwill", .goodwill),
            ("intangible assets", .intangibleAssetsNet),
        ]),
        CompanyPanel(title: "the tax season: revenue and operating income (by quarter, the one to April)", kind: .flow, lines: [
            ("revenue", .revenue),
            ("operating income", .operatingIncome),
        ]),
        CompanyPanel(title: "cash earned and returned", kind: .flow, lines: [
            ("operating cash flow", .netCashProvidedByOperatingActivities),
            ("net income", .netIncome),
            ("buybacks", .paymentsRelatedToRepurchasesOfCommonStock),
            ("dividends", .dividendsPaid),
        ]),
        CompanyPanel(title: "research and stock pay", kind: .flow, lines: [
            ("research and development", .researchAndDevelopment),
            ("stock-based compensation", .stockBasedCompensationExpense),
        ]),
    ]}
}

/// Robinhood: a broker-dealer paid in spreads (its report): interest
/// against the rest of revenue; a balance sheet that grows with its
/// customers' money on thin equity; earnings against stock pay and buybacks.
struct RobinhoodPage: CompanyPage {
    let ticker = "HOOD"
    var tagline: String? { "A broker-dealer: order flow, interest, crypto, prediction markets" }
    var briefContext: String? { "A retail broker-dealer paid per trade (order flow on options, equities, crypto, event contracts) and in interest on customers' cash and margin loans: what matters is the mix between them and the customers' money." }

    var panels: [CompanyPanel] {[
        CompanyPanel(title: "revenue: interest against everything else (order flow, crypto, subscriptions)", kind: .flow, lines: [
            ("revenue", .revenue),
            ("net interest", .netInterestIncome),
        ]),
        CompanyPanel(title: "a dealer's balance sheet: customers' money on thin equity", kind: .stock, lines: [
            ("total assets", .totalAssets),
            ("total liabilities", .totalLiabilities),
            ("stockholders' equity", .stockholdersEquity),
        ]),
        CompanyPanel(title: "earnings, stock pay and buybacks", kind: .flow, lines: [
            ("net income", .netIncome),
            ("stock-based compensation", .stockBasedCompensationExpense),
            ("buybacks", .paymentsRelatedToRepurchasesOfCommonStock),
        ]),
    ]}
}

/// Duolingo: a free app paid for by the few who subscribe (its report).
/// Its users and subscribers lead, from its shareholder letters: daily
/// against monthly users is how habitual the app is, subscribers against
/// users how many pay; then what it books, what it spends building, and
/// the cash.
struct DuolingoPage: CompanyPage {
    let ticker = "DUOL"
    var tagline: String? { "A free language app, paid for by its subscribers" }
    var briefContext: String? { "A free language-learning app paid for by the minority who subscribe: what matters is daily users against paid subscribers and bookings, and whether money keeps up with users." }
    var learners: [CompanyLearner] {[
        CompanyLearner(title: "bookings next quarter, from this quarter's daily users and paid subscribers",
                       target: ("total bookings", .metric("total_bookings")),
                       features: [("daily active users", .metric("daily_active_users")), ("paid subscribers", .metric("paid_subscribers"))]),
        Self.revenueLearner,
    ]}

    var metricPanels: [MetricPanel] {[
        MetricPanel(title: "users: daily and monthly active (millions)", lines: [
            ("daily active users", "daily_active_users"),
            ("monthly active users", "monthly_active_users"),
        ]),
        MetricPanel(title: "paid subscribers, at the quarter's end (millions)", lines: [
            ("paid subscribers", "paid_subscribers"),
        ]),
        MetricPanel(title: "bookings ($ millions)", lines: [
            ("total bookings", "total_bookings"),
            ("subscription bookings", "subscription_bookings"),
        ]),
    ]}

    var panels: [CompanyPanel] {[
        CompanyPanel(title: "revenue, gross profit and what's spent building it", kind: .flow, lines: [
            ("revenue", .revenue),
            ("gross profit", .grossProfit),
            ("research and development", .researchAndDevelopment),
            ("stock-based compensation", .stockBasedCompensationExpense),
        ]),
        CompanyPanel(title: "earnings and cash: net income (a tax benefit in 2025) against operating cash flow", kind: .flow, lines: [
            ("net income", .netIncome),
            ("operating income", .operatingIncome),
            ("operating cash flow", .netCashProvidedByOperatingActivities),
        ]),
        CompanyPanel(title: "cash, and subscriptions paid ahead (deferred revenue)", kind: .stock, lines: [
            ("cash", .cashAndCashEquivalents),
            ("deferred revenue", .deferredRevenue),
        ]),
    ]}
}

enum CompanyPages {
    /// The companies with a page of their own.
    private static let special: [String: CompanyPage] = [
        "INTU": IntuitPage(),
        "HOOD": RobinhoodPage(),
        "ABNB": AirbnbPage(),
        "DUOL": DuolingoPage(),
        "AAPL": ApplePage(),
        "BRK-B": BerkshirePage(),
        "JPM": BankPage(ticker: "JPM", tagline: "A bank: a book accumulated on a lot of leverage, deposits lent and traded"),
        "GS": BankPage(ticker: "GS", tagline: "A bank: a book accumulated on a lot of leverage, mostly trading and advising"),
        "TSLA": AutomakerPage(ticker: "TSLA", tagline: "An automaker that mostly doesn't lend: it sells, and leases a few", financier: false),
        "GM": AutomakerPage(ticker: "GM", tagline: "An automaker and a lender: GM Financial", financier: true),
        "F": AutomakerPage(ticker: "F", tagline: "An automaker and a lender: Ford Credit", financier: true),
        "RIVN": AutomakerPage(ticker: "RIVN", tagline: "An electric automaker still building to scale", financier: false),
        "LCID": AutomakerPage(ticker: "LCID", tagline: "An electric automaker still building to scale", financier: false),
    ]

    /// Every report there is (lib's, compiled in).
    static let reports: [Report] = reportTickers().compactMap { report(ticker: $0) }

    /// The tickers the view model knows that the data model may not: a
    /// report's own (when it's a ticker) and every company a report names.
    static let reportedTickers: [String] = Array(Set(reports.flatMap { r in
        r.companies + (r.ticker.contains("-") ? [] : [r.ticker])
    })).sorted()

    static func page(for ticker: String) -> CompanyPage {
        special[ticker.uppercased()] ?? DefaultPage(ticker: ticker.uppercased())
    }

    /// Whether the company has a page of its own, beyond the default.
    static func hasOwnPage(_ ticker: String) -> Bool { special[ticker.uppercased()] != nil }
}

/// A company's branches as rows, at the top of its view.
struct CompanyBranches: View {
    let page: CompanyPage
    var body: some View {
        if page.tagline != nil || !page.branches.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                if let tagline = page.tagline {
                    Text(tagline).font(.subheadline).foregroundStyle(.secondary)
                }
                ForEach(page.branches) { branch in
                    NavigationLink {
                        branch.destination
                    } label: {
                        HStack {
                            Image(systemName: branch.systemImage).foregroundStyle(.tint)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(branch.title).font(.headline).foregroundStyle(.primary)
                                Text(branch.subtitle).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
                        }
                        .padding(12)
                        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}

/// Something that sets a company apart among the listings, every company's
/// page's first section: a characteristic in the outer tenth of the
/// listings, or the market far from the model that fits the company best.
/// Its chart (by the start of the chart's title) goes first on its tab.
struct Standout: Identifiable {
    let id: String
    let headline: String
    let detail: String
    /// The start of the title of the chart that shows it.
    let chart: String
    let side: Side
}

enum StandoutCharts {
    static let marketValue = "market value"
    static let priceToBook = "price-to-book"
    static let returns = "return on equity"
    static let investment = "investment"
}

/// What stands out about a company: from its percentiles among the
/// listings (Placement: size, book to market, profitability, investment),
/// those at or below the 10th or at or above the 90th; and the market's
/// value against the best-fitting model's, where one is off by half again.
func standouts(placement p: Placement?, bestFit: ModelFit?, bestName: String?) -> [Standout] {
    var out: [Standout] = []
    func ord(_ x: Double) -> String { ordinal(Int(x.rounded())) }
    if let s = p?.size, s >= 90 || s <= 10 {
        out.append(Standout(id: "size", headline: s >= 90 ? "Among the largest" : "Among the smallest",
                            detail: "size, the \(ord(s)) percentile of listings by market value", chart: StandoutCharts.marketValue, side: .stocks))
    }
    if let v = p?.bookToMarket, v >= 90 || v <= 10 {
        out.append(Standout(id: "value", headline: v >= 90 ? "Priced near its books" : "Priced far above its books",
                            detail: "book to market, the \(ord(v)) percentile: \(v >= 90 ? "a value stock" : "a growth stock")", chart: StandoutCharts.priceToBook, side: .stocks))
    }
    if let r = p?.profitability, r >= 90 || r <= 10 {
        out.append(Standout(id: "profitability", headline: r >= 90 ? "Among the most profitable" : "Among the least profitable",
                            detail: "operating profitability, the \(ord(r)) percentile", chart: StandoutCharts.returns, side: .flows))
    }
    if let i = p?.investment, i >= 90 || i <= 10 {
        out.append(Standout(id: "investment", headline: i >= 90 ? "Growing its assets fast" : "Shrinking its assets",
                            detail: "asset growth, the \(ord(i)) percentile", chart: StandoutCharts.investment, side: .flows))
    }
    if let f = bestFit, abs(f.bias) >= log(1.5) {
        // bias: the mean log(model / market).
        let times = exp(-f.bias)
        let ratio = times >= 1 ? times : 1 / times
        out.append(Standout(id: "premium", headline: times >= 1 ? "Priced above what fits it" : "Priced below what fits it",
                            detail: "the market at \(ratio.formatted(.number.precision(.fractionLength(1))))× \(times >= 1 ? "" : "below ")its best-fitting model's value on average (\(bestName ?? f.name))",
                            chart: StandoutCharts.marketValue, side: .stocks))
    }
    return out
}

/// The standouts as the page's first section.
struct StandoutsView: View {
    let standouts: [Standout]
    var body: some View {
        if !standouts.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text("What stands out").font(.headline)
                ForEach(standouts) { s in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(s.headline).font(.subheadline.weight(.semibold))
                        Text(s.detail).font(.caption).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
                    .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
                }
            }
        }
    }
}

/// Which backtested models value this company best (equities'
/// rank_models over its own month-ends): each one's typical error and
/// which way it leans; a tap shows it on the charts.
struct ModelFitsView: View {
    let fits: [ModelFit]
    let describe: (String) -> String
    @Binding var chosen: String
    @State private var all = false

    var body: some View {
        if !fits.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text("Which models fit").font(.headline)
                Text("Each valuation model's typical error against this company's market value, over the month-ends it valued it, best first. A tap charts it. Choosing a company's model by its own record beats one model for every company, out of sample: 1.50× typical error against 1.58× across 442 companies, 1.30× against 1.45× for financials (the Machine learning report).")
                    .font(.caption).foregroundStyle(.secondary)
                ForEach(Array((all ? fits : Array(fits.prefix(4))).enumerated()), id: \.element.name) { i, f in
                    Button { chosen = f.name } label: {
                        HStack(alignment: .firstTextBaseline) {
                            Text("\(i + 1)").font(.caption).foregroundStyle(.secondary).frame(width: 16, alignment: .leading)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(describe(f.name)).font(.subheadline).foregroundStyle(.primary).multilineTextAlignment(.leading)
                                Text(lean(f) + " · \(f.months) months").font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Text("×\(f.typical.formatted(.number.precision(.fractionLength(2))))").monospacedDigit().bold()
                            if f.name == chosen { Image(systemName: "checkmark").font(.caption).foregroundStyle(.tint) }
                        }
                        .padding(.vertical, 4)
                    }
                    .buttonStyle(.plain)
                }
                if fits.count > 4 {
                    Button(all ? "The best four" : "All \(fits.count)") { all.toggle() }.font(.caption)
                }
            }
        }
    }

    /// Which way a model leans: its mean log(model / market).
    private func lean(_ f: ModelFit) -> String {
        let m = exp(f.bias)
        if abs(f.bias) < 0.05 { return "no lean" }
        return m < 1 ? "values it \(Int(((1 - m) * 100).rounded()))% below the market" : "values it \(Int(((m - 1) * 100).rounded()))% above the market"
    }
}

/// A chart of a company's operating metrics, its lines by metric name.
struct MetricPanel {
    let title: String
    let lines: [(String, String)]
}

/// Airbnb: a marketplace taking a fee on each booking. Its long-term stays
/// (28 nights or more) lead: the share of nights they make up, from its
/// shareholder letters, says whether short lets are becoming leases.
/// Apple: an operation, not financial administration. It keeps almost no
/// book and returns its cash at once; it buys components for its
/// assemblers with its scale, and what they owe it for them (vendor
/// non-trade receivables) may say where its margins are going. The
/// learners test that, with the receivables and without.
struct ApplePage: CompanyPage {
    let ticker = "AAPL"
    var tagline: String? { "An operation that returns its cash at once; its suppliers' assemblers owe it for the parts it buys" }
    var kind: CompanyKind { .operation }
    var briefContext: String? { "A hardware and services operator that keeps almost no book: it returns nearly all its earnings through buybacks and dividends, and buys components in bulk for its assemblers, who owe it for them (vendor non-trade receivables)." }

    var panels: [CompanyPanel] {[
        CompanyPanel(title: "what its assemblers owe it (vendor non-trade receivables), against what it sells", kind: .stock, lines: [
            ("vendor non-trade receivables", .vendorNonTradeReceivables),
            ("trade receivables", .accountsReceivableNet),
            ("inventories", .inventories),
            ("payables", .accountsPayable),
        ]),
    ]}

    var learners: [CompanyLearner] {[
        CompanyLearner(title: "operating income next quarter, with what its assemblers owe it",
                       target: ("operating income", .reported(.operatingIncome, .quarter)),
                       features: [("operating income", .reported(.operatingIncome, .quarter)),
                                  ("revenue", .reported(.revenue, .quarter)),
                                  ("vendor non-trade receivables", .reported(.vendorNonTradeReceivables, .pointInTime))]),
        CompanyLearner(title: "operating income next quarter, without them",
                       target: ("operating income", .reported(.operatingIncome, .quarter)),
                       features: [("operating income", .reported(.operatingIncome, .quarter)),
                                  ("revenue", .reported(.revenue, .quarter))]),
    ]}
}

/// Berkshire Hathaway: a book that accumulates, with little leverage; a
/// price-to-book model fits it best of the general ones.
struct BerkshirePage: CompanyPage {
    let ticker = "BRK-B"
    var tagline: String? { "A book that accumulates: insurance float and operating companies, managed as securities, with little leverage" }
    var kind: CompanyKind { .bookAccumulator(leveraged: false) }
}

/// A bank's book, accumulated on a lot of leverage.
struct BankPage: CompanyPage {
    let ticker: String
    let tagline: String?
    var kind: CompanyKind { .bookAccumulator(leveraged: true) }
}

/// An automaker, which lends to its buyers or doesn't. Its vehicles each
/// quarter, from its 10-Qs and 10-Ks (lib's metrics::read_filing): what it
/// built and delivered (Tesla, Rivian, Lucid), or shipped to its dealers
/// (GM, Ford: wholesale; neither reports production or dealer stocks);
/// and where it reports both, what it built and didn't deliver, its own
/// inventory's change.
struct AutomakerPage: CompanyPage {
    let ticker: String
    let tagline: String?
    let financier: Bool
    var kind: CompanyKind { .automaker(financier: financier) }
    /// Shipped to dealers, not delivered to buyers.
    private var wholesale: Bool { ["GM", "F"].contains(ticker) }
    var metricPanels: [MetricPanel] {
        wholesale ? [
            MetricPanel(title: "vehicles shipped to dealers each quarter (wholesale)", lines: [
                ("wholesale", "wholesale_units"),
            ]),
        ] : [
            MetricPanel(title: "vehicles each quarter: produced and delivered", lines: [
                ("produced", "vehicles_produced"),
                ("delivered", "vehicles_delivered"),
            ]),
            MetricPanel(title: "vehicles built and not delivered: each quarter's, and the total since the first quarter on record", lines: [
                ("this quarter", Self.unsoldQuarter),
                ("since the first", Self.unsoldTotal),
            ]),
        ]
    }
    /// Derived where both are reported (Series.swift).
    static let unsoldQuarter = "vehicles_built_not_delivered"
    static let unsoldTotal = "vehicles_built_not_delivered_total"
}

struct AirbnbPage: CompanyPage {
    let ticker = "ABNB"
    var tagline: String? { "A marketplace for stays, paid a fee on each booking" }
    var metricPanels: [MetricPanel] {[
        MetricPanel(title: "long-term stays: share of nights booked from stays of 28 nights or more (%)", lines: [
            ("long-term stays", "long_term_stay_share"),
        ]),
    ]}
}

/// Every company's people at a glance, at the top of its page: employees
/// (each 10-K) and their change on the year before, revenue per employee,
/// the median employee's pay (each proxy), the payroll that implies as a
/// share of revenue (median pay × employees: a floor on what labor costs
/// it), and the CEO's pay over the median employee's.
struct PeopleCard: View {
    let lines: [Source: [Point]]

    var body: some View {
        let employees = lines[.labor(.employees)] ?? []
        if let last = employees.last {
            let before = employees.last { $0.time <= last.time.addingTimeInterval(-300 * 86_400) }
            let pay = lines[.labor(.medianPay)]?.last
            let perHead = lines[.labor(.revenuePerEmployee)]?.last
            let ratio = lines[.labor(.payRatio)]?.last
            let revenue = lines[.reported(.revenue, .year)]?.last
            VStack(alignment: .leading, spacing: 6) {
                Label("People", systemImage: "person.3").font(.headline)
                HStack(alignment: .firstTextBaseline) {
                    Text(last.value.formatted(.number.notation(.compactName))).font(.title2.bold()).monospacedDigit()
                    Text("employees (\(last.time.formatted(.dateTime.year())))").font(.subheadline).foregroundStyle(.secondary)
                    if let before, before.value > 0 {
                        let change = last.value / before.value - 1
                        Text("\(change >= 0 ? "+" : "")\(change.formatted(.percent.precision(.fractionLength(0)))) on the year before")
                            .font(.subheadline).foregroundStyle(change < 0 ? .orange : .secondary)
                    }
                }
                Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 3) {
                    if let perHead {
                        GridRow { Text("revenue per employee").foregroundStyle(.secondary); Text(compactDollars(perHead.value)).monospacedDigit() }
                    }
                    if let pay {
                        GridRow { Text("median employee's pay").foregroundStyle(.secondary); Text(compactDollars(pay.value)).monospacedDigit() }
                        if let revenue, revenue.value > 0 {
                            let share = pay.value * last.value / revenue.value
                            GridRow { Text("median pay × employees, of revenue").foregroundStyle(.secondary); Text(share.formatted(.percent.precision(.fractionLength(0)))).monospacedDigit() }
                        }
                    }
                    if let ratio {
                        GridRow { Text("CEO's pay over the median's").foregroundStyle(.secondary); Text("\(ratio.value.formatted(.number.precision(.fractionLength(0))))×").monospacedDigit() }
                    }
                }
                .font(.subheadline)
            }
            .padding(12)
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
        }
    }
}

/// Every company's conditional factor model reading (lib's backtest::ipca,
/// data/load's load-factors, fitted on the Mac each month): its expected
/// excess return over the next month, where that ranks among the companies
/// scored, and the characteristics pushing it up and pulling it down (each
/// one's rank times what the model pays for it). The model's own record
/// says how far to trust it: it explains a good part of each month's
/// returns once the month's factors are known, and little ahead of them.
struct FactorModelCard: View {
    let reading: Equities_V1_FactorReading

    /// Read from the stock's trading, not its filings: load's factors::PRICE_ACTION.
    static let priceAction: Set<String> = [
        "size", "momentum (12 to 2 months)", "last month's return", "volatility",
        "six-month momentum", "long-term reversal", "dollar volume",
    ]

    private func percent(_ v: Double, digits: Int = 2) -> String {
        (v >= 0 ? "+" : "") + v.formatted(.percent.precision(.fractionLength(digits)))
    }

    /// What the model is and how well it did: what the characteristics add
    /// over the market alone, where the reading says (from December 2026).
    private var footer: String {
        let n = reading.characteristics > 0 ? Int(reading.characteristics) : 34
        let r2 = { (v: Double, d: Int) in v.formatted(.percent.precision(.fractionLength(d))) }
        let what = "\(reading.factors) factors whose loadings follow from \(n) characteristics (IPCA)"
            + (n < 34 ? ", the fundamentals: the price action left out, as it added nothing out of sample" : "")
        let explained = "Out of sample since 2017 they explain \(r2(reading.totalR2, 0)) of a month's returns once the month's factors are known."
        guard reading.marketR2 != 0 else {
            return "\(what). \(explained) Ahead of them, \(r2(reading.predictiveR2, 1)): a tilt, not a forecast."
        }
        let added = reading.predictiveR2 - reading.marketR2
        return "\(what). \(explained) As a forecast, \(r2(reading.predictiveR2, 2)), of which the market alone (every company the same) gets \(r2(reading.marketR2, 2)): the characteristics add \(r2(added, 2)). A tilt, not a forecast."
    }

    var body: some View {
        let month = Date(timeIntervalSince1970: Double(reading.monthEpochDay) * 86_400)
        let market = reading.contributions.first { $0.characteristic == "the market" }
        // Price action (load's factors::PRICE_ACTION) is shown as one part, not ranked.
        let priceAction = reading.contributions.filter { Self.priceAction.contains($0.characteristic) }
        let all = reading.contributions.filter { $0.characteristic != "the market" && !Self.priceAction.contains($0.characteristic) }
        // The three fundamentals the model pays most for, across every company.
        let heaviest = Array(all.sorted { abs($0.premium) > abs($1.premium) }.prefix(3))
        let own = all.filter { c in !heaviest.contains { $0.characteristic == c.characteristic } }
        let up = own.filter { $0.contribution > 0 }.prefix(3)
        let down = own.filter { $0.contribution < 0 }.prefix(3)
        let priceTotal = priceAction.reduce(0) { $0 + $1.contribution }
        let widest = max((heaviest + own.prefix(6)).map { abs($0.contribution) }.max() ?? 0, abs(priceTotal), 1e-9)
        VStack(alignment: .leading, spacing: 6) {
            Label("Conditional factor model", systemImage: "function").font(.headline)
            HStack(alignment: .firstTextBaseline) {
                Text(percent(reading.expected)).font(.title2.bold()).monospacedDigit()
                Text("expected over the bill next month").font(.subheadline).foregroundStyle(.secondary)
            }
            Text("\(ordinal(Int((reading.percentile * 100).rounded()))) percentile of \(reading.companies) companies, as of \(month.formatted(.dateTime.month(.wide).year()))"
                 + (market.map { "; \(percent($0.contribution)) of it is every company's" } ?? ""))
                .font(.subheadline).foregroundStyle(.secondary)
            if !heaviest.isEmpty && heaviest[0].premium != 0 {
                Text("What the model weighs most").font(.subheadline.bold()).padding(.top, 4)
                ForEach(heaviest, id: \.characteristic) { c in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(alignment: .firstTextBaseline) {
                            Text(c.characteristic.prefix(1).uppercased() + c.characteristic.dropFirst()).font(.body.weight(.semibold))
                            Spacer()
                            RoundedRectangle(cornerRadius: 2)
                                .fill(c.contribution > 0 ? Color.green : Color.orange)
                                .frame(width: 60 * abs(c.contribution) / widest, height: 8)
                            Text(percent(c.contribution)).monospacedDigit()
                        }
                        Text("\(ordinal(Int(((c.rank + 0.5) * 100).rounded()))) percentile here; bottom to top of every company is worth \(percent(c.premium)) a month")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                Text("And its other largest parts").font(.subheadline.bold()).padding(.top, 4)
            }
            if !priceAction.isEmpty {
                HStack(alignment: .firstTextBaseline) {
                    Text("Price action, its \(priceAction.count) together").foregroundStyle(.secondary)
                    Spacer()
                    RoundedRectangle(cornerRadius: 2)
                        .fill(priceTotal > 0 ? Color.green : Color.orange)
                        .frame(width: 60 * abs(priceTotal) / widest, height: 8)
                    Text(percent(priceTotal)).monospacedDigit()
                }
                .font(.subheadline)
            }
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 3) {
                ForEach(Array(up) + Array(down), id: \.characteristic) { c in
                    GridRow {
                        Text(c.characteristic).foregroundStyle(.secondary).lineLimit(1)
                        Text("\(ordinal(Int(((c.rank + 0.5) * 100).rounded()))) pct").foregroundStyle(.tertiary).monospacedDigit()
                        HStack(spacing: 4) {
                            RoundedRectangle(cornerRadius: 2)
                                .fill(c.contribution > 0 ? Color.green : Color.orange)
                                .frame(width: 60 * abs(c.contribution) / widest, height: 8)
                            Text(percent(c.contribution, digits: 2)).monospacedDigit()
                        }
                    }
                }
            }
            .font(.subheadline)
            Text(footer)
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(12)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }
}

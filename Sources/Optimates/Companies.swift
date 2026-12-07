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

extension CompanyPage {
    var tagline: String? { nil }
    var panels: [CompanyPanel] { [] }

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

enum CompanyPages {
    /// The companies with a page of their own.
    private static let special: [String: CompanyPage] = [
        "INTU": IntuitPage(),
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

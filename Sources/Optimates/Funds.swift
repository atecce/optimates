import Equities
import Foundation
import SwiftUI

// Funds: a fund's portfolio from its latest N-PORT report (the API's Fund;
// load-funds, data/load), broken down and listed holding by
// holding. A stock whose ticker matches a listing opens that company.

/// N-PORT's asset categories, in words.
private let assetCategories = [
    "EC": "common stock", "EP": "preferred stock", "DBT": "bonds and notes",
    "ABS-MBS": "mortgage-backed", "ABS-O": "other asset-backed", "ABS-CBDO": "CLOs and CDOs",
    "ABS-APCP": "asset-backed commercial paper", "STIV": "short-term vehicles (money funds)",
    "RA": "repurchase agreements", "DIR": "interest rate derivatives", "DE": "equity derivatives",
    "DFE": "currency derivatives", "DCR": "credit derivatives", "LON": "loans", "OTHER": "other",
]

/// N-PORT's issuer types, in words.
private let issuerTypes = [
    "CORP": "corporate", "UST": "US Treasury", "USGA": "US government agencies",
    "USGSE": "Fannie Mae, Freddie Mac (sponsored enterprises)", "NUSS": "foreign sovereigns",
    "MUN": "municipal", "RF": "funds", "PF": "private funds", "OTHER": "other",
]

struct FundsView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ funds"

    /// Opens a company's dashboard (a holding's listing).
    let open: (String) -> Void

    @AppStorage("fund") private var fund = "IVV"
    @State private var funds: [String] = []
    @State private var reply: Equities_V1_FundResponse?
    @State private var error: String?
    @State private var showAll = false

    var body: some View {
        List {
            if !funds.isEmpty {
                Picker("Fund", selection: $fund) {
                    ForEach(funds, id: \.self) { Text($0).tag($0) }
                }
                .pickerStyle(.menu)
            }
            if let error {
                Text(error).foregroundStyle(.red).font(.callout)
            }
            if let reply, !reply.holdings.isEmpty {
                summary(reply)
                if !reply.figures.isEmpty { figures(reply.figures) }
                if reply.hasTilt { tilt(reply.tilt) }
                breakdown("Asset class", reply.holdings, by: { assetCategories[$0.assetCategory] ?? $0.assetCategory })
                breakdown("Issuer", reply.holdings, by: { issuerTypes[$0.issuerType] ?? $0.issuerType })
                breakdown("Country", reply.holdings, by: { $0.country.isEmpty ? "unknown" : $0.country }, top: 8)
                let debt = reply.holdings.filter { !$0.couponType.isEmpty }
                if !debt.isEmpty {
                    breakdown("Debt by coupon", debt, by: { $0.couponType })
                    breakdown("Fixed-rate debt by time to maturity", debt.filter { $0.couponType.lowercased() == "fixed" },
                              by: { maturityBucket($0, from: reply.reportEpochDay) }, sorted: false)
                }
                holdings(reply)
            } else if reply == nil && error == nil {
                ProgressView()
            }
        }
        .navigationTitle("Funds")
        .task(id: fund) { await load() }
        .refreshable { await load() }
    }

    private func load() async {
        do {
            var request = Equities_V1_FundRequest()
            request.ticker = fund
            let r = try await ReplyCache.shared.fetch("fund-" + fund, .fund, request)
            reply = r
            funds = r.funds
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }

    private func summary(_ r: Equities_V1_FundResponse) -> some View {
        let linked = r.holdings.filter { !$0.listing.isEmpty }
        return Section {
            LabeledContent("Net assets", value: compactDollars(r.netAssets))
            LabeledContent("Report", value: epochDay(r.reportEpochDay))
            LabeledContent("Holdings", value: "\(r.holdings.count)")
            if !linked.isEmpty {
                LabeledContent("In this app", value: "\(linked.count), \(linked.map(\.percent).reduce(0, +).formatted(.number.precision(.fractionLength(1))))% of assets")
            }
        } header: {
            Text(fund)
        } footer: {
            Text("N-PORT, filed with the SEC each quarter. SPY and QQQ are unit investment trusts and file none: IVV and VOO hold the S&P 500.")
        }
    }

    /// What its stocks are, as percentiles among the listings: 50 the
    /// middle, each with what its ends mean.
    private func tilt(_ t: Equities_V1_FundTilt) -> some View {
        Section {
            TiltRow(name: "Size", low: "small", high: "large", percentile: t.size)
            TiltRow(name: "Value", low: "growth", high: "value", percentile: t.value)
            TiltRow(name: "Profitability", low: "less", high: "more", percentile: t.profitability)
        } header: {
            Text("What its stocks are")
        } footer: {
            Text("Money-weighted percentiles among the listings in this app: size by market value, value by book to market, profitability by return on equity. Of \(t.matchedPercent.formatted(.number.precision(.fractionLength(0))))% of its stocks, those matched to a listing.")
        }
    }

    /// Its return and risk over 3 and 10 years, and the Sharpe ratio.
    private func figures(_ figures: [Equities_V1_FundFigures]) -> some View {
        Section {
            Grid(alignment: .trailing, horizontalSpacing: 16, verticalSpacing: 6) {
                GridRow {
                    Text("").gridColumnAlignment(.leading)
                    Text("Return")
                    Text("Volatility")
                    Text("Sharpe")
                }
                .font(.caption).foregroundStyle(.secondary)
                ForEach(figures, id: \.years) { f in
                    GridRow {
                        Text("\(f.years) years")
                        Text("\(f.returnPercent.formatted(.number.precision(.fractionLength(1))))%")
                        Text("\(f.volatilityPercent.formatted(.number.precision(.fractionLength(1))))%")
                        Text(f.sharpe.formatted(.number.precision(.fractionLength(2)))).bold()
                    }
                    .monospacedDigit()
                }
            }
            if let explainer = report(ticker: "SHARPE-RATIO") {
                NavigationLink {
                    ReportView(report: explainer)
                } label: {
                    Label(explainer.title, systemImage: "function")
                }
            }
        } header: {
            Text("Return and risk, a year")
        } footer: {
            Text("From month-end prices with dividends reinvested (Stooq). Sharpe: return over T-bills' (SHV), per unit of volatility.")
        }
    }

    /// Percent of net assets by `key`, largest first (or in key order).
    private func breakdown(_ title: String, _ holdings: [Equities_V1_FundHolding], by key: (Equities_V1_FundHolding) -> String,
                           top: Int = 12, sorted: Bool = true) -> some View {
        var sums: [String: (Double, Int)] = [:]
        for h in holdings {
            let k = key(h)
            sums[k, default: (0, 0)].0 += h.percent
            sums[k, default: (0, 0)].1 += 1
        }
        let rows = sorted ? sums.sorted { $0.value.0 > $1.value.0 } : sums.sorted { $0.key < $1.key }
        return Section(title) {
            ForEach(rows.prefix(top), id: \.key) { k, v in
                HStack {
                    Text(k)
                    Spacer()
                    Text("\(v.1)").foregroundStyle(.secondary).font(.caption)
                    Text("\(v.0.formatted(.number.precision(.fractionLength(1))))%").monospacedDigit().frame(minWidth: 56, alignment: .trailing)
                }
            }
        }
    }

    private func holdings(_ r: Equities_V1_FundResponse) -> some View {
        let shown = showAll ? r.holdings : Array(r.holdings.prefix(50))
        return Section {
            ForEach(Array(shown.enumerated()), id: \.offset) { _, h in
                Button {
                    if !h.listing.isEmpty { open(h.listing) }
                } label: {
                    HoldingRow(holding: h)
                }
                .buttonStyle(.plain)
                .disabled(h.listing.isEmpty)
            }
            if r.holdings.count > 50 {
                Button(showAll ? "Show the largest 50" : "Show all \(r.holdings.count)") { showAll.toggle() }
            }
        } header: {
            Text("Holdings, largest first")
        } footer: {
            Text("A stock in this app's list opens its company. Tickers come from OpenFIGI's map of the holdings' ISINs.")
        }
    }
}

/// Fixed-rate debt by time to maturity from the report date.
private func maturityBucket(_ h: Equities_V1_FundHolding, from reportDay: Int32) -> String {
    guard h.hasMaturityEpochDay else { return "no maturity given" }
    let years = Double(h.maturityEpochDay - reportDay) / 365.25
    switch years {
    case ..<1: return "1. within a year"
    case ..<2: return "2. 1–2 years"
    case ..<5: return "3. 2–5 years"
    case ..<10: return "4. 5–10 years"
    case ..<20: return "5. 10–20 years"
    default: return "6. over 20 years"
    }
}

private struct HoldingRow: View {
    let holding: Equities_V1_FundHolding

    var body: some View {
        let h = holding
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(h.issuer).lineLimit(1)
                    if !h.ticker.isEmpty {
                        Text(h.ticker).font(.caption.monospaced())
                            .foregroundStyle(h.listing.isEmpty ? Color.secondary : Color.accentColor)
                    }
                }
                Text(detail(h)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 2) {
                Text("\(h.percent.formatted(.number.precision(.fractionLength(2))))%").monospacedDigit()
                Text(compactDollars(h.valueUsd)).font(.caption).foregroundStyle(.secondary)
            }
        }
        .contentShape(Rectangle())
    }

    /// The security: its title, and for debt its coupon and maturity.
    private func detail(_ h: Equities_V1_FundHolding) -> String {
        var parts = [h.title.isEmpty ? (assetCategories[h.assetCategory] ?? h.assetCategory) : h.title]
        if h.hasCoupon { parts.append("\(h.coupon.formatted(.number.precision(.fractionLength(2))))% \(h.couponType.lowercased())") }
        if h.hasMaturityEpochDay {
            parts.append("due " + epochDay(h.maturityEpochDay))
        }
        return parts.joined(separator: " · ")
    }
}

/// Dollars, short: "$888.1bn", "$41.2m", "$950k".
func compactDollars(_ v: Double) -> String {
    let (scale, unit): (Double, String) = switch abs(v) {
    case 1e12...: (1e12, "tn")
    case 1e9...: (1e9, "bn")
    case 1e6...: (1e6, "m")
    case 1e3...: (1e3, "k")
    default: (1, "")
    }
    return (v < 0 ? "−$" : "$") + (abs(v) / scale).formatted(.number.precision(.fractionLength(scale == 1 ? 0 : 1))) + unit
}

/// A day since 1970 as a date, in UTC: the day the API means, wherever the
/// device is.
private func epochDay(_ day: Int32) -> String {
    var style = Date.FormatStyle(date: .abbreviated, time: .omitted)
    style.timeZone = TimeZone(identifier: "UTC")!
    return Date(timeIntervalSince1970: TimeInterval(day) * 86_400).formatted(style)
}

/// One percentile on a bar from 0 to 100, its ends named.
private struct TiltRow: View {
    let name: String
    let low: String
    let high: String
    let percentile: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(name)
                Spacer()
                Text(percentile.formatted(.number.precision(.fractionLength(0)))).monospacedDigit().bold()
            }
            GeometryReader { g in
                ZStack(alignment: .leading) {
                    Capsule().fill(.quaternary)
                    Rectangle().fill(.secondary).frame(width: 1).offset(x: g.size.width / 2)
                    Circle().fill(.tint).frame(width: 10, height: 10)
                        .offset(x: max(0, min(g.size.width - 10, g.size.width * percentile / 100 - 5)))
                }
            }
            .frame(height: 10)
            HStack {
                Text(low)
                Spacer()
                Text(high)
            }
            .font(.caption2).foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
    }
}

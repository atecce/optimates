import Charts
import SwiftUI

// The auto market from FRED: units sold, prices, loans, production and
// inventories. The car makers' own lenders, taken out of their statements,
// are industries/auto/FINANCE.md in atecce/lib's equities; the notes above the charts sum it up.

struct AutoView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ auto"

    var body: some View {
        FREDScreen(title: "Auto", cacheKey: "auto",
                   series: ["TOTALSA", "ALTSALES", "LAUTOSA", "LTRUCKSA", "HTRUCKSSAAR",
                            "CUSR0000SETA01", "CUSR0000SETA02", "CPIAUCSL",
                            "TERMCBAUTO48NS", "RIFLPBCIANM60NM", "FEDFUNDS",
                            "MVLOAS", "DAUPSA", "AISRSA"],
                   source: "BEA (unit sales), BLS (prices), the Fed (G.19 consumer credit, rates), the Census Bureau (inventories)",
                   header: { _ in AnyView(VStack(alignment: .leading, spacing: 16) { AutoNotes(); MakersVehicles() }) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            return [
                FREDPanel(title: "vehicles sold in the US (millions a year, seasonally adjusted)", lines: [
                    Series(name: "all vehicles", points: s("TOTALSA")),
                    Series(name: "light trucks (pickups, SUVs, vans)", points: s("LTRUCKSA")),
                    Series(name: "cars", points: s("LAUTOSA")),
                    Series(name: "heavy trucks", points: s("HTRUCKSSAAR")),
                ], format: .ratio),
                FREDPanel(title: "light trucks' share of light vehicles sold (%)", lines: [
                    Series(name: "light trucks", points: percentOf(s("LTRUCKSA"), s("ALTSALES"))),
                ]),
                FREDPanel(title: "prices over a year (%)", lines: [
                    Series(name: "new vehicles", points: yearOverYear(s("CUSR0000SETA01"))),
                    Series(name: "used cars and trucks", points: yearOverYear(s("CUSR0000SETA02"))),
                    Series(name: "all items (CPI)", points: yearOverYear(s("CPIAUCSL"))),
                ]),
                FREDPanel(title: "new car loans at banks, and the fed funds rate (%)", lines: [
                    Series(name: "48 months", points: s("TERMCBAUTO48NS")),
                    Series(name: "60 months", points: s("RIFLPBCIANM60NM")),
                    Series(name: "fed funds", points: s("FEDFUNDS")),
                ]),
                FREDPanel(title: "motor vehicle loans outstanding ($ trillions)", lines: [
                    Series(name: "owned and securitized", points: scaled(s("MVLOAS"), by: 1e-6)),
                ], format: .ratio),
                FREDPanel(title: "domestic auto production (thousands a month)", lines: [
                    Series(name: "production", points: s("DAUPSA")),
                ], format: .ratio),
                FREDPanel(title: "inventories: months of sales on dealers' lots", lines: [
                    Series(name: "inventory to sales", points: s("AISRSA")),
                ], format: .ratio),
            ]
        }
    }
}

/// The car makers with their lenders taken out, short (auto/FINANCE.md).
struct AutoNotes: View {
    @State private var open = false

    private let rows: [(String, String)] = [
        ("The lenders look alike",
         "Ford Credit, GM Financial, Toyota Financial Services and Honda's finance subsidiaries each hold about half their group's assets and earn low teens on their equity. Consolidated, a car maker's leverage averages a lightly levered manufacturer and a bank: most of the debt that makes Ford look fragile, about $140bn, is Ford Credit's."),
        ("The car businesses don't",
         "Toyota's and Honda's carry almost no debt and earn steadily: Toyota's lost money in one fiscal year of 23. Ford's and GM's carry more debt and swing far more, Ford's from −33% to +90% return on equity."),
        ("Persistence follows the car business",
         "Toyota's car business carries its residual income from year to year (ω 0.56); Ford's and GM's don't at all, and at Ford and GM it is the lender that persists. Tesla, with no lender, is above all of them (0.91), though nine of its fourteen years are losses."),
        ("The market",
         "16 million vehicles a year, five in six of the light ones trucks: cars were most of it until 1999. Used car prices rose 45% in the year to June 2021, new ones as much as 13% (April 2022)."),
    ]

    var body: some View {
        DisclosureGroup(isExpanded: $open) {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(rows, id: \.0) { title, text in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(title).font(.subheadline.weight(.semibold))
                        Text(text).font(.callout).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .padding(.top, 8)
        } label: {
            Text("The car makers and their lenders").font(.headline)
        }
    }
}

/// Each automaker's vehicles each quarter, side by side, from its 10-Qs
/// and 10-Ks (the company pages' metrics): delivered to buyers where a
/// maker reports it (Tesla, Rivian, Lucid), shipped to dealers where it
/// doesn't (GM, Ford: wholesale); the latest quarter against a year
/// before, and what the makers that report production built and didn't
/// deliver.
struct MakersVehicles: View {
    /// Each maker, and the metric that counts its vehicles.
    private static let makers: [(ticker: String, metric: String, what: String)] = [
        ("TSLA", "vehicles_delivered", "delivered"),
        ("GM", "wholesale_units", "to dealers"),
        ("F", "wholesale_units", "to dealers"),
        ("RIVN", "vehicles_delivered", "delivered"),
        ("LCID", "vehicles_delivered", "delivered"),
    ]
    @State private var quarters: [String: [Point]] = [:]
    @State private var unsold: [String: Point] = [:]

    private func thousands(_ v: Double) -> String {
        (v / 1000).formatted(.number.precision(.fractionLength(abs(v) < 10_000 ? 1 : 0))) + "k"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("The makers' vehicles each quarter (thousands)").font(.headline)
            if quarters.isEmpty {
                ProgressView()
            } else {
                Chart {
                    ForEach(Self.makers, id: \.ticker) { m in
                        ForEach(quarters[m.ticker] ?? [], id: \.time) { p in
                            LineMark(x: .value("quarter", p.time), y: .value("vehicles", p.value / 1000))
                                .foregroundStyle(by: .value("maker", "\(m.ticker), \(m.what)"))
                            PointMark(x: .value("quarter", p.time), y: .value("vehicles", p.value / 1000))
                                .foregroundStyle(by: .value("maker", "\(m.ticker), \(m.what)"))
                                .symbolSize(12)
                        }
                    }
                }
                .frame(height: 220)
                Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 3) {
                    GridRow {
                        Text("")
                        Text("latest").foregroundStyle(.secondary)
                        Text("a year before").foregroundStyle(.secondary)
                        Text("change").foregroundStyle(.secondary)
                        Text("built, not delivered").foregroundStyle(.secondary)
                    }
                    ForEach(Self.makers, id: \.ticker) { m in
                        if let points = quarters[m.ticker], let last = points.last {
                            let before = points.last { abs(last.time.timeIntervalSince($0.time) - 365 * 86_400) < 20 * 86_400 }
                            GridRow {
                                Text("\(m.ticker), \(m.what)")
                                Text("\(thousands(last.value)) (\(last.time.formatted(.dateTime.year().quarter())))").monospacedDigit()
                                Text(before.map { thousands($0.value) } ?? "–").monospacedDigit()
                                Text(before.map { b in ((last.value / b.value - 1) * 100).formatted(.number.precision(.fractionLength(0))) + "%" } ?? "–").monospacedDigit()
                                Text(unsold[m.ticker].map { thousands($0.value) } ?? "–").monospacedDigit()
                            }
                        }
                    }
                }
                .font(.caption)
                Text("From each maker's 10-Qs and 10-Ks. Delivered is to buyers; to dealers is wholesale, which GM and Ford report instead (neither reports production or dealer stocks). Built, not delivered: the latest quarter's production less its deliveries, the maker's own inventory's change. Lucid's 10-Qs give its vehicles only from 2025.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
        }
        .task { await load() }
    }

    private func load() async {
        var found: [String: [Point]] = [:]
        var built: [String: Point] = [:]
        for m in Self.makers {
            guard let reply = await Self.dashboard(m.ticker) else { continue }
            let byMetric = { (name: String) in reply.metrics.filter { $0.metric == name }.compactMap { Self.point($0) }.sorted { $0.time < $1.time } }
            let points = byMetric(m.metric)
            if !points.isEmpty { found[m.ticker] = points }
            let produced = byMetric("vehicles_produced")
            if let p = produced.last, let d = points.last(where: { $0.time == p.time }), m.metric == "vehicles_delivered" {
                built[m.ticker] = Point(time: p.time, value: p.value - d.value)
            }
        }
        (quarters, unsold) = (found, built)
    }

    /// A metric at its quarter's end ("Q3 2026"); nil for a total ("Q1–Q3 2026").
    private static func point(_ m: Equities_V1_CompanyMetric) -> Point? {
        let parts = m.period.split(separator: " ")
        guard parts.count == 2, let q = Int(parts[0].dropFirst()), let y = Int(parts[1]), (1...4).contains(q),
              let end = Calendar(identifier: .gregorian).date(from: DateComponents(timeZone: TimeZone(identifier: "UTC"), year: y, month: q * 3 + 1, day: 1))?.addingTimeInterval(-86_400)
        else { return nil }
        return Point(time: end, value: m.value)
    }

    /// iCloud's dashboard first, then the API's metrics alone.
    private static func dashboard(_ ticker: String) async -> Equities_V1_DashboardResponse? {
        if let cloud = await dashboardFromCloud(ticker), !cloud.metrics.isEmpty { return cloud }
        var request = Equities_V1_DashboardRequest()
        request.ticker = ticker
        request.metrics = true
        return try? await ReplyCache.shared.fetch("metrics-\(ticker)", .dashboard, request)
    }
}

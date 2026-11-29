import Charts
import Foundation
import SwiftUI

// Housing beside stocks (atecce/equities backtest examples metros.rs and
// everything.rs): Zillow's 50 largest metros against the 30-year rate, and
// the Jordà-Schularick-Taylor returns since 1870, both from store-housing's
// series, which the API's Macro serves beside FRED's.

/// The JST countries (ISO codes); those without housing returns are left
/// out of the reply.
let jstCountries = ["AUS", "BEL", "CAN", "CHE", "DEU", "DNK", "ESP", "FIN", "FRA",
                    "GBR", "IRL", "ITA", "JPN", "NLD", "NOR", "PRT", "SWE", "USA"]
/// Zillow's ranks: 0 the country, then the metros by size.
let zillowRanks = 0...50

/// A metro priced against the 30-year rate.
struct Metro: Identifiable {
    let name: String
    /// Gross rent yield, the rent growth prices assume at the 30-year rate,
    /// and rents' and prices' growth a year over five years: percent.
    let gross, implied, rents5, prices5: Double
    /// Affordability (Zillow): the mortgage payment on the typical home, 20%
    /// down, as a percent of the median household income; the typical rent
    /// as a percent of the median renter household's.
    var owning: Double? = nil
    var renting: Double? = nil
    /// In dollars: the typical home's value, its monthly payment (principal
    /// and interest, 20% down at today's 30-year rate), the typical rent.
    var value = 0.0, payment = 0.0, rent = 0.0
    var id: String { name }
    var isCountry: Bool { name == "United States" }
}

/// Real returns' mean and standard deviation (percent) for one asset in one
/// country, or pooled across them.
struct RiskReturn: Identifiable {
    let place, asset: String
    let mean, sd: Double
    var id: String { place + asset }
    var pooled: Bool { place == "All, pooled" }
}

/// Growth a year (fraction) from `years` before the last point to it.
func growth(_ points: [Point], years: Int) -> Double? {
    guard let last = points.last,
          let start = Calendar(identifier: .gregorian).date(byAdding: .year, value: -years, to: last.time),
          let first = asOf(points, start), first > 0 else { return nil }
    return pow(last.value / first, 1 / Double(years)) - 1
}

/// The metros at the latest month both series have, against `rate` (%).
func metros(values: [String: [Point]], titles: [String: String], rate: Double) -> [Metro] {
    zillowRanks.compactMap { rank in
        let (v, r) = (values["ZILLOW_ZHVI_\(rank)"] ?? [], values["ZILLOW_ZORI_\(rank)"] ?? [])
        guard let last = r.last, let price = asOf(v, last.time), price > 0,
              let name = titles["ZILLOW_ZORI_\(rank)"],
              let rents5 = growth(r, years: 5), let prices5 = growth(v, years: 5) else { return nil }
        let gross = 100 * 12 * last.value / price
        return Metro(name: name, gross: gross, implied: rate - (gross - 100 * ownershipCosts),
                     rents5: 100 * rents5, prices5: 100 * prices5,
                     owning: values["ZILLOW_OWN_\(rank)"]?.last?.value, renting: values["ZILLOW_RENT_\(rank)"]?.last?.value,
                     value: price, payment: monthlyPayment(principal: 0.8 * price, annualRate: rate), rent: last.value)
    }
}

private func meanSD(_ v: [Double]) -> (Double, Double) {
    let m = v.reduce(0, +) / Double(v.count)
    return (m, (v.map { ($0 - m) * ($0 - m) }.reduce(0, +) / Double(v.count - 1)).squareRoot())
}

/// Each country's housing and equities, and both pooled.
func riskReturns(values: [String: [Point]], titles: [String: String]) -> [RiskReturn] {
    var out: [RiskReturn] = []
    var pooled: [String: [Double]] = [:]
    for iso in jstCountries {
        for (asset, id) in [("Housing", "JST_HOUSING_\(iso)"), ("Equities", "JST_EQUITY_\(iso)")] {
            let v = (values[id] ?? []).map(\.value)
            guard v.count >= 10 else { continue }
            let (m, s) = meanSD(v)
            out.append(RiskReturn(place: titles[id] ?? iso, asset: asset, mean: m, sd: s))
            pooled[asset, default: []] += v
        }
    }
    for asset in ["Housing", "Equities"] where (pooled[asset]?.count ?? 0) > 1 {
        let (m, s) = meanSD(pooled[asset]!)
        out.append(RiskReturn(place: "All, pooled", asset: asset, mean: m, sd: s))
    }
    return out
}

/// What a real dollar became, year by year, from yearly returns (%).
func cumulative(_ returns: [Point]) -> [Point] {
    var total = 1.0
    return returns.map { total *= 1 + $0.value / 100; return Point(time: $0.time, value: total) }
}

/// The charts, with their own fetch: the scatters need the series' titles
/// (the metros' and countries' names), which FREDScreen doesn't keep.
struct HousingComparison: View {
    @State private var reply: Equities_V1_MacroResponse?
    @State private var error: String?
    @State private var metro: Metro?
    @State private var point: RiskReturn?
    /// What the metros' list is sorted by, most affordable first.
    @AppStorage("housing.sort") private var sort = AffordabilitySort.owning

    private var request: Equities_V1_MacroRequest {
        var r = Equities_V1_MacroRequest()
        r.series = ["MORTGAGE30US"]
            + zillowRanks.flatMap { ["ZILLOW_ZHVI_\($0)", "ZILLOW_ZORI_\($0)", "ZILLOW_OWN_\($0)", "ZILLOW_RENT_\($0)"] }
            + jstCountries.flatMap { ["JST_HOUSING_\($0)", "JST_EQUITY_\($0)"] }
        return r
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            if let error { Text(error).foregroundStyle(.red).font(.callout) }
            if let reply {
                let values = macroData(reply)
                let titles = Dictionary(reply.series.map { ($0.id, $0.title) }, uniquingKeysWith: { a, _ in a })
                if let rate = values["MORTGAGE30US"]?.last?.value {
                    let ms = metros(values: values, titles: titles, rate: rate)
                    metroChart(ms, rate: rate)
                    affordability(ms)
                }
                riskChart(riskReturns(values: values, titles: titles))
                dollarChart(housing: values["JST_HOUSING_USA"] ?? [], equities: values["JST_EQUITY_USA"] ?? [])
            } else if error == nil {
                ProgressView()
            }
        }
        .task {
            if reply == nil, let (kept, _) = ReplyCache.shared.get(Equities_V1_MacroResponse.self, "housing") { reply = kept }
            do { reply = try await ReplyCache.shared.fetch("housing", .macro, request) }
            catch where isCancellation(error) {}
            catch { if reply == nil { self.error = describe(error) } }
        }
    }

    private func heading(_ title: String, _ note: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline)
            Text(note).font(.caption).foregroundStyle(.secondary)
        }
    }

    /// The point nearest the pointer, in the chart's own units.
    private func nearest<T>(_ items: [T], _ x: Double, _ y: Double, _ px: (T) -> Double, _ py: (T) -> Double,
                            xSpan: Double, ySpan: Double) -> T? {
        items.min { a, b in
            let da = pow((px(a) - x) / xSpan, 2) + pow((py(a) - y) / ySpan, 2)
            let db = pow((px(b) - x) / xSpan, 2) + pow((py(b) - y) / ySpan, 2)
            return da < db
        }
    }

    private func metroChart(_ ms: [Metro], rate: Double) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            heading("By metro: the rent growth prices assume, against what rents did",
                    "The 50 largest metros at a \(rate.formatted(.number.precision(.fractionLength(2))))% 30-year rate. Above the diagonal, prices assume faster rent growth than the last five years delivered: dear against the rate. Zillow.")
            Chart {
                LineMark(x: .value("rents", -2.0), y: .value("assumed", -2.0), series: .value("line", "diagonal"))
                    .foregroundStyle(.secondary).lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 4]))
                LineMark(x: .value("rents", 8.0), y: .value("assumed", 8.0), series: .value("line", "diagonal"))
                    .foregroundStyle(.secondary).lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 4]))
                ForEach(ms) { m in
                    PointMark(x: .value("rents", m.rents5), y: .value("assumed", m.implied))
                        .foregroundStyle(m.isCountry ? Color.orange : Color.blue)
                        .symbolSize(m.id == metro?.id ? 120 : m.isCountry ? 90 : 45)
                        .annotation(position: .trailing, spacing: 4) {
                            if m.isCountry || m.id == metro?.id {
                                Text(m.name).font(.caption2).foregroundStyle(.secondary)
                            }
                        }
                }
            }
            .chartXScale(domain: -2...8)
            .chartYScale(domain: -2...8)
            .chartXAxisLabel("rent growth a year, last five years (%)")
            .chartYAxisLabel("rent growth prices assume (%)")
            .frame(height: 320)
            .chartOverlay { proxy in
                GeometryReader { _ in
                    Rectangle().fill(.clear).contentShape(Rectangle())
                        .onContinuousHover { phase in
                            if case .active(let p) = phase, let x: Double = proxy.value(atX: p.x), let y: Double = proxy.value(atY: p.y) {
                                metro = nearest(ms, x, y, \.rents5, \.implied, xSpan: 10, ySpan: 10)
                            } else { metro = nil }
                        }
                }
            }
            Text(metro.map { m in
                "\(m.name): gross rent yield \(pct(m.gross)), prices assume rents grow \(signed(m.implied)) a year; rents grew \(signed(m.rents5)) and prices \(signed(m.prices5)) a year over five years."
            } ?? "Point at a metro for its numbers.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    /// The metros, most affordable first by `sort`; the country among them
    /// for reference.
    private func affordability(_ ms: [Metro]) -> some View {
        let key: (Metro) -> Double = { m in
            switch sort {
            case .owning: m.owning ?? .infinity
            case .renting: m.renting ?? .infinity
            case .yield: -m.gross
            case .price: m.value
            }
        }
        let sorted = ms.sorted { key($0) < key($1) }
        return VStack(alignment: .leading, spacing: 8) {
            heading("Affordability by metro",
                    "Home and rent: Zillow's typical home value and monthly rent. Payment: principal and interest on that home, 20% down at today's 30-year rate. Owning: Zillow's mortgage payment on the typical home as a share of the median household income. Renting: the typical rent as a share of the median renter household's income. October 2026.")
            Picker("Sort by", selection: $sort) {
                ForEach(AffordabilitySort.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            ScrollView(.horizontal) {
            Grid(alignment: .trailing, horizontalSpacing: 16, verticalSpacing: 4) {
                GridRow {
                    Text("").gridColumnAlignment(.trailing)
                    Text("metro").gridColumnAlignment(.leading)
                    Text("home")
                    Text("payment / mo")
                    Text("rent / mo")
                    Text("owning, of income")
                    Text("renting, of income")
                    Text("rent yield")
                }
                .font(.caption.bold()).foregroundStyle(.secondary)
                Divider()
                ForEach(Array(sorted.enumerated()), id: \.element.id) { i, m in
                    GridRow {
                        Text(m.isCountry ? "" : "\(sorted[..<i].filter { !$0.isCountry }.count + 1)").foregroundStyle(.secondary)
                        Text(m.name).fontWeight(m.isCountry ? .semibold : .regular)
                        Text(dollars(m.value))
                        Text(dollars(m.payment))
                        Text(dollars(m.rent))
                        Text(m.owning.map(pct) ?? "—")
                        Text(m.renting.map(pct) ?? "—")
                        Text(pct(m.gross))
                    }
                    .foregroundStyle(m.isCountry ? Color.orange : Color.primary)
                }
            }
            .font(.callout.monospacedDigit())
            }
        }
    }

    private func riskChart(_ rs: [RiskReturn]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            heading("Since 1870, 16 countries: real return against risk",
                    "Mean real return a year against its standard deviation, per country; the large points pool all countries. Jordà, Schularick and Taylor, to 2020.")
            Chart(rs) { r in
                PointMark(x: .value("sd", r.sd), y: .value("mean", r.mean))
                    .foregroundStyle(by: .value("asset", r.asset))
                    .symbolSize(r.id == point?.id ? 120 : r.pooled ? 110 : 45)
                    .annotation(position: .trailing, spacing: 4) {
                        if r.pooled || r.id == point?.id {
                            Text(r.pooled ? "\(r.asset.lowercased()), pooled" : r.place).font(.caption2).foregroundStyle(.secondary)
                        }
                    }
            }
            .chartForegroundStyleScale(["Housing": Color.blue, "Equities": Color.orange])
            .chartXScale(domain: 0...35)
            .chartYScale(domain: 0...12)
            .chartXAxisLabel("standard deviation (%)")
            .chartYAxisLabel("mean real return a year (%)")
            .frame(height: 300)
            .chartOverlay { proxy in
                GeometryReader { _ in
                    Rectangle().fill(.clear).contentShape(Rectangle())
                        .onContinuousHover { phase in
                            if case .active(let p) = phase, let x: Double = proxy.value(atX: p.x), let y: Double = proxy.value(atY: p.y) {
                                point = nearest(rs, x, y, \.sd, \.mean, xSpan: 35, ySpan: 12)
                            } else { point = nil }
                        }
                }
            }
            Text(point.map { "\($0.place), \($0.asset.lowercased()): \(pct($0.mean)) a year, standard deviation \(pct($0.sd))." }
                 ?? "Point at a country for its numbers.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func dollarChart(housing: [Point], equities: [Point]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            heading("What a real dollar became in the US since 1890",
                    "Housing and equities, total returns after inflation, on a log scale. Housing unlevered, before costs of buying and selling.")
            Chart {
                ForEach(Array(cumulative(housing).enumerated()), id: \.offset) { _, p in
                    LineMark(x: .value("year", p.time), y: .value("dollars", p.value))
                        .foregroundStyle(by: .value("asset", "Housing"))
                }
                ForEach(Array(cumulative(equities).enumerated()), id: \.offset) { _, p in
                    LineMark(x: .value("year", p.time), y: .value("dollars", p.value))
                        .foregroundStyle(by: .value("asset", "Equities"))
                }
            }
            .chartForegroundStyleScale(["Housing": Color.blue, "Equities": Color.orange])
            .chartYScale(type: .log)
            .frame(height: 260)
        }
    }

    private func pct(_ v: Double) -> String { v.formatted(.number.precision(.fractionLength(1))) + "%" }
    private func signed(_ v: Double) -> String { (v > 0 ? "+" : "") + pct(v) }
    private func dollars(_ v: Double) -> String { v.formatted(.currency(code: "USD").precision(.fractionLength(0))) }
}

/// How the metros' affordability list is sorted, most affordable first.
enum AffordabilitySort: String, CaseIterable, Identifiable {
    case owning, renting, yield, price
    var id: String { rawValue }
    var label: String {
        switch self {
        case .owning: "owning, of income"
        case .renting: "renting, of income"
        case .yield: "rent yield"
        case .price: "home price"
        }
    }
}

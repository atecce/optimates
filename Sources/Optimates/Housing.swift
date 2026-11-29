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
    /// BEA's price level for the metro, all items, US = 100 (2024).
    var prices: Double? = nil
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
                     value: price, payment: monthlyPayment(principal: 0.8 * price, annualRate: rate), rent: last.value,
                     prices: values["BEA_RPP_\(rank)"]?.last?.value)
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
        var ids: [String] = ["MORTGAGE30US", "FEDMINNFRWG"]
        for rank in zillowRanks {
            ids += ["ZILLOW_ZHVI_\(rank)", "ZILLOW_ZORI_\(rank)", "ZILLOW_OWN_\(rank)", "ZILLOW_RENT_\(rank)", "BEA_RPP_\(rank)"]
        }
        for iso in jstCountries {
            ids += ["JST_HOUSING_\(iso)", "JST_EQUITY_\(iso)"]
        }
        for st in stateFIPS {
            for kind in ["RPP", "RPPHOUSING", "METRO", "RURAL", "REALPCI"] { ids.append("BEA_STATE_\(kind)_\(st)") }
            if let postal = statePostal[st] { ids.append("STTMINWG\(postal)") }
        }
        r.series = ids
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
                stateTable(states(values: values, titles: titles))
                payFloors(values)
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
            case .prices: m.prices ?? .infinity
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
                    Text("prices, US = 100")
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
                        Text(m.prices.map { $0.formatted(.number.precision(.fractionLength(1))) } ?? "—")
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
    case owning, renting, yield, price, prices
    var id: String { rawValue }
    var label: String {
        switch self {
        case .owning: "owning, of income"
        case .renting: "renting, of income"
        case .yield: "rent yield"
        case .price: "home price"
        case .prices: "cost of living"
        }
    }
}

/// The states' FIPS codes, with DC and the country (00).
let stateFIPS = ["00", "01", "02", "04", "05", "06", "08", "09", "10", "11", "12", "13", "15", "16", "17", "18",
                 "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32", "33", "34",
                 "35", "36", "37", "38", "39", "40", "41", "42", "44", "45", "46", "47", "48", "49", "50", "51",
                 "53", "54", "55", "56"]

/// A state's cost of living (BEA, US = 100) and real income per person.
struct StateCost: Identifiable {
    let name: String
    /// All items and housing; the state's metropolitan and nonmetropolitan
    /// portions, all items.
    let prices: Double
    let housing, metro, rural: Double?
    /// Personal income per person in 2017 dollars, at the state's prices.
    let realIncome: Double?
    /// The minimum wage in force: the state's or the federal, whichever is
    /// higher (dollars an hour); and at US prices (over the price level).
    var minimum: Double? = nil
    var realMinimum: Double? { minimum.map { $0 * 100 / prices } }
    var id: String { name }
    var isCountry: Bool { name == "United States" }
}

/// The states, from BEA's latest year.
func states(values: [String: [Point]], titles: [String: String]) -> [StateCost] {
    let federal = values["FEDMINNFRWG"]?.last?.value
    return stateFIPS.compactMap { st -> StateCost? in
        let last = { (id: String) in values["BEA_STATE_\(id)_\(st)"]?.last?.value }
        guard let prices = last("RPP"), let name = titles["BEA_STATE_RPP_\(st)"] else { return nil }
        let own: Double? = statePostal[st].flatMap { values["STTMINWG\($0)"]?.last?.value }
        let minimum: Double? = federal.map { max($0, own ?? 0) }
        return StateCost(name: name, prices: prices, housing: last("RPPHOUSING"), metro: last("METRO"),
                         rural: last("RURAL"), realIncome: last("REALPCI"), minimum: minimum)
    }
}

/// How the states' list is sorted.
enum StateSort: String, CaseIterable, Identifiable {
    case prices, housing, income, minimum
    var id: String { rawValue }
    var label: String {
        switch self {
        case .prices: "cost of living"
        case .housing: "housing costs"
        case .income: "real income"
        case .minimum: "real minimum wage"
        }
    }
}

extension HousingComparison {
    func stateTable(_ ss: [StateCost]) -> some View {
        StateTable(states: ss)
    }
}

/// The states, cheapest first (or richest, by real income).
struct StateTable: View {
    let states: [StateCost]
    @AppStorage("housing.stateSort") private var sort = StateSort.prices

    private func number(_ v: Double?) -> String { v.map { $0.formatted(.number.precision(.fractionLength(1))) } ?? "—" }

    var body: some View {
        let sorted = states.sorted { a, b in
            switch sort {
            case .prices: a.prices < b.prices
            case .housing: (a.housing ?? .infinity) < (b.housing ?? .infinity)
            case .income: (a.realIncome ?? 0) > (b.realIncome ?? 0)
            case .minimum: (a.realMinimum ?? 0) > (b.realMinimum ?? 0)
            }
        }
        VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Cost of living by state, in its cities and outside them").font(.headline)
                Text("BEA's regional price parities, 2024: price levels with the US at 100, for everything and for housing (rents), and for each state's metropolitan and nonmetropolitan (rural) areas. Real income: personal income per person in 2017 dollars, adjusted for the state's prices.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Picker("Sort by", selection: $sort) {
                ForEach(StateSort.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            ScrollView(.horizontal) {
                Grid(alignment: .trailing, horizontalSpacing: 16, verticalSpacing: 4) {
                    GridRow {
                        Text("").gridColumnAlignment(.trailing)
                        Text("state").gridColumnAlignment(.leading)
                        Text("all prices")
                        Text("housing")
                        Text("in metros")
                        Text("outside metros")
                        Text("real income / person")
                        Text("minimum wage")
                        Text("at US prices")
                    }
                    .font(.caption.bold()).foregroundStyle(.secondary)
                    Divider()
                    ForEach(Array(sorted.enumerated()), id: \.element.id) { i, s in
                        GridRow {
                            Text(s.isCountry ? "" : "\(sorted[..<i].filter { !$0.isCountry }.count + 1)").foregroundStyle(.secondary)
                            Text(s.name).fontWeight(s.isCountry ? .semibold : .regular)
                            Text(number(s.prices))
                            Text(number(s.housing))
                            Text(number(s.metro))
                            Text(number(s.rural))
                            Text(s.realIncome.map { $0.formatted(.currency(code: "USD").precision(.fractionLength(0))) } ?? "—")
                            Text(s.minimum.map { $0.formatted(.currency(code: "USD")) } ?? "—")
                            Text(s.realMinimum.map { $0.formatted(.currency(code: "USD")) } ?? "—")
                        }
                        .foregroundStyle(s.isCountry ? Color.orange : Color.primary)
                    }
                }
                .font(.callout.monospacedDigit())
            }
        }
    }
}

/// The states' postal codes by FIPS code, for FRED's minimum wages
/// (STTMINWGCA). Alabama, Louisiana, Mississippi, South Carolina and
/// Tennessee have no minimum of their own: FRED has no series, and the
/// federal one applies.
let statePostal: [String: String] = [
    "01": "AL", "02": "AK", "04": "AZ", "05": "AR", "06": "CA", "08": "CO", "09": "CT", "10": "DE", "11": "DC",
    "12": "FL", "13": "GA", "15": "HI", "16": "ID", "17": "IL", "18": "IN", "19": "IA", "20": "KS", "21": "KY",
    "22": "LA", "23": "ME", "24": "MD", "25": "MA", "26": "MI", "27": "MN", "28": "MS", "29": "MO", "30": "MT",
    "31": "NE", "32": "NV", "33": "NH", "34": "NJ", "35": "NM", "36": "NY", "37": "NC", "38": "ND", "39": "OH",
    "40": "OK", "41": "OR", "42": "PA", "44": "RI", "45": "SC", "46": "SD", "47": "TN", "48": "TX", "49": "UT",
    "50": "VT", "51": "VA", "53": "WA", "54": "WV", "55": "WI", "56": "WY",
]

/// A legal pay floor for app-based delivery work, per hour of engaged time
/// (from accepting an offer to completing it), before tips.
struct PayFloor: Identifiable {
    let place, law: String
    let hourly: Double
    let mileage, note: String
    var id: String { place }
}

/// The floors, as of 2026: California's from its minimum wage in the data
/// (Prop 22: 120% of it, more where a city's minimum is higher); Seattle's
/// and New York's as the cities publish them (seattle.gov/laborstandards,
/// nyc.gov/dca), to be updated by hand each year.
func payFloors(californiaMinimum: Double?) -> [PayFloor] {
    var floors: [PayFloor] = []
    if let ca = californiaMinimum {
        floors.append(PayFloor(place: "California", law: "Prop 22 (2020)", hourly: 1.2 * ca,
                               mileage: "about 37¢ a mile", note: "120% of the minimum wage (more in cities with higher minimums); engaged time only"))
    }
    floors.append(PayFloor(place: "Seattle", law: "App-Based Worker Minimum Payment (2024)", hourly: 0.47 * 60,
                           mileage: "80¢ a mile", note: "47¢ a minute, or $5.34 an offer if higher (2026)"))
    floors.append(PayFloor(place: "New York City", law: "Delivery worker minimum pay (2023)", hourly: 22.13,
                           mileage: "none", note: "restaurant and grocery apps, since April 2026"))
    return floors
}

extension HousingComparison {
    func payFloors(_ values: [String: [Point]]) -> some View {
        let floors = Optimates.payFloors(californiaMinimum: values["STTMINWGCA"]?.last?.value)
        let federal = values["FEDMINNFRWG"]?.last?.value
        return VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Pay floors for app delivery work").font(.headline)
                Text("Per hour of engaged time, from accepting an offer to completing it, before tips and before the driver's own costs; waiting between offers is unpaid. Tracked earnings run well below these floors per hour online. The federal minimum wage is \(federal.map { $0.formatted(.currency(code: "USD")) } ?? "—").")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 6) {
                GridRow {
                    Text("place"); Text("floor / hr").gridColumnAlignment(.trailing); Text("mileage"); Text("rule")
                }
                .font(.caption.bold()).foregroundStyle(.secondary)
                Divider()
                ForEach(floors) { f in
                    GridRow {
                        VStack(alignment: .leading) { Text(f.place); Text(f.law).font(.caption).foregroundStyle(.secondary) }
                        Text(f.hourly.formatted(.currency(code: "USD"))).monospacedDigit()
                        Text(f.mileage)
                        Text(f.note).font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            .font(.callout)
        }
    }
}

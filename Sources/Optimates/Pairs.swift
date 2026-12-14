import Charts
import Equities
import SwiftUI

// Pairs: one company long, another short, hedged so the market cancels.
// Each company's beta to the market (SPY's daily returns, Stooq's adjusted
// closes through the API's Prices) over the year before the pair opens
// sets the hedge: short β_long / β_short dollars of the second for each
// dollar of the first. The view follows the pair from that day, held as
// opened, beside the two companies and the market; says how far the hedge
// has drifted with the betas since; and sets the factor model's readings
// side by side, where a dollar-neutral pair's market part cancels exactly
// and only the characteristics' differences are left.

struct PairsView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ pairs"

    @AppStorage("pair.long") private var long = "AAPL"
    @AppStorage("pair.short") private var short = "MSFT"
    @AppStorage("pair.opened") private var openedDay = Self.thisYear
    @State private var longField = ""
    @State private var shortField = ""
    @State private var series: [String: [Equities_V1_Point]] = [:]
    @State private var readings: [String: Equities_V1_FactorReading] = [:]
    @State private var error: String?
    @State private var loading = false

    private static let market = "SPY"
    /// The year a beta is fitted on, and the fewest days it needs.
    private static let window = 252, fewest = 150

    private static var thisYear: Int {
        let c = Calendar(identifier: .gregorian)
        let jan1 = c.date(from: DateComponents(timeZone: .gmt, year: c.component(.year, from: .now), month: 1, day: 1)) ?? .now
        return Int(jan1.timeIntervalSince1970 / 86_400)
    }

    private var opened: Binding<Date> {
        // The day is a UTC calendar day; the picker shows and sets it as the same date here.
        var utc = Calendar(identifier: .gregorian)
        utc.timeZone = .gmt
        let local = Calendar.current
        return Binding(get: {
            let c = utc.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: TimeInterval(openedDay) * 86_400))
            return local.date(from: c) ?? .now
        }, set: {
            let c = local.dateComponents([.year, .month, .day], from: $0)
            openedDay = Int((utc.date(from: c) ?? $0).timeIntervalSince1970 / 86_400)
        })
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                header
                if let error { Text(error).font(.caption).foregroundStyle(.red) }
                if let pair = Pair(long: series[long] ?? [], short: series[short] ?? [], market: series[Self.market] ?? [],
                                   opened: openedDay, window: Self.window, fewest: Self.fewest) {
                    hedge(pair)
                    chart(pair)
                    model(pair)
                } else if !loading && error == nil && !series.isEmpty {
                    Text("Not enough daily closes for \(long) and \(short) in the year before \(opened.wrappedValue.formatted(date: .abbreviated, time: .omitted)).")
                        .foregroundStyle(.secondary)
                }
                if loading { ProgressView() }
                Text("Daily closes from Stooq (adjusted), the market as SPY. Betas by least squares on a year of daily returns. The pair is held as opened, not rebalanced. Not advice: a description of what the pair did and what the model reads.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
            .padding()
        }
        .navigationTitle("Pairs")
        .onAppear { (longField, shortField) = (long, short) }
        .task(id: "\(long)|\(short)|\(openedDay)") { await load() }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 12) {
                LabeledContent("Long") {
                    TextField("ticker", text: $longField).frame(maxWidth: 90).onSubmit { submit() }
                }
                LabeledContent("Short") {
                    TextField("ticker", text: $shortField).frame(maxWidth: 90).onSubmit { submit() }
                }
                Button("Swap") { (longField, shortField) = (shortField, longField); submit() }
            }
            DatePicker("Opened", selection: opened, displayedComponents: .date)
                .fixedSize()
        }
        .textFieldStyle(.roundedBorder)
        #if os(iOS)
        .textInputAutocapitalization(.characters)
        #endif
    }

    private func submit() {
        let (l, s) = (longField.trimmingCharacters(in: .whitespaces).uppercased(), shortField.trimmingCharacters(in: .whitespaces).uppercased())
        guard !l.isEmpty, !s.isEmpty, l != s else { return }
        (long, short) = (l, s)
    }

    private func percent(_ v: Double, digits: Int = 1) -> String {
        (v >= 0 ? "+" : "") + v.formatted(.percent.precision(.fractionLength(digits)))
    }

    private func number(_ v: Double) -> String { v.formatted(.number.precision(.fractionLength(2))) }

    // MARK: the hedge

    private func hedge(_ p: Pair) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("The hedge", systemImage: "scalemass").font(.headline)
            Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 4) {
                GridRow {
                    Text("")
                    Text("β \(long)").foregroundStyle(.secondary)
                    Text("β \(short)").foregroundStyle(.secondary)
                    Text("\(short) short per $1 of \(long)").foregroundStyle(.secondary)
                }
                GridRow {
                    Text("The year before it opened")
                    Text(number(p.atOpen.betaLong)).monospacedDigit()
                    Text(number(p.atOpen.betaShort)).monospacedDigit()
                    Text("$" + number(p.hedge)).monospacedDigit().bold()
                }
                if let now = p.now {
                    GridRow {
                        Text("The last year")
                        Text(number(now.betaLong)).monospacedDigit()
                        Text(number(now.betaShort)).monospacedDigit()
                        Text("$" + number(now.betaLong / now.betaShort)).monospacedDigit()
                    }
                }
            }
            .font(.subheadline)
            Text("The two moved together at \(number(p.atOpen.correlation)) before it opened, and their own moves (each with the market taken out) at \(number(p.atOpen.ownCorrelation)). "
                 + "Since then the pair has swung \(p.spreadVolatility.formatted(.percent.precision(.fractionLength(0)))) a year (its daily changes' spread, annualized), "
                 + "\(p.marketShare.formatted(.percent.precision(.fractionLength(0)))) of that day to day the market's.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(12)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }

    // MARK: the chart

    private func chart(_ p: Pair) -> some View {
        let last = p.path.last
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                Text("Since it opened").font(.headline)
                Spacer()
                if let last {
                    Text("the pair " + percent(last.pair)).font(.title3.bold()).monospacedDigit()
                }
            }
            Chart {
                ForEach(p.path, id: \.day) { d in
                    let x = Date(timeIntervalSince1970: TimeInterval(d.day) * 86_400)
                    LineMark(x: .value("day", x), y: .value("return", d.long), series: .value("line", long))
                        .foregroundStyle(by: .value("line", "\(long), long"))
                        .lineStyle(StrokeStyle(lineWidth: 1))
                    LineMark(x: .value("day", x), y: .value("return", d.short), series: .value("line", short))
                        .foregroundStyle(by: .value("line", "\(short), short"))
                        .lineStyle(StrokeStyle(lineWidth: 1))
                    LineMark(x: .value("day", x), y: .value("return", d.market), series: .value("line", "market"))
                        .foregroundStyle(by: .value("line", "the market (SPY)"))
                        .lineStyle(StrokeStyle(lineWidth: 1, dash: [3, 3]))
                    LineMark(x: .value("day", x), y: .value("return", d.pair), series: .value("line", "pair"))
                        .foregroundStyle(by: .value("line", "the pair, hedged"))
                        .lineStyle(StrokeStyle(lineWidth: 2.5))
                }
                RuleMark(y: .value("zero", 0)).foregroundStyle(.secondary.opacity(0.4))
            }
            .chartYAxis { AxisMarks { v in AxisGridLine(); AxisValueLabel { if let r = v.as(Double.self) { Text(r.formatted(.percent.precision(.fractionLength(0)))) } } } }
            .frame(height: 260)
            if let last {
                Text("\(long) \(percent(last.long)), \(short) \(percent(last.short)), the market \(percent(last.market)). The pair: $1 of \(long) bought and $\(number(p.hedge)) of \(short) sold short, as a return on the $1.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    // MARK: the factor model

    @ViewBuilder
    private func model(_ p: Pair) -> some View {
        if let a = readings[long], let b = readings[short] {
            let parts = differences(a, b)
            let price = parts.filter { FactorModelCard.priceAction.contains($0.name) }.reduce(0) { $0 + $1.gap }
            let fundamentals = parts.filter { !FactorModelCard.priceAction.contains($0.name) && $0.name != "the market" }
            let top = Array(fundamentals.sorted { abs($0.gap) > abs($1.gap) }.prefix(5))
            let widest = max((top.map { abs($0.gap) } + [abs(price)]).max() ?? 0, 1e-9)
            VStack(alignment: .leading, spacing: 6) {
                Label("What the factor model reads", systemImage: "function").font(.headline)
                HStack(alignment: .firstTextBaseline) {
                    Text(percent(a.expected - b.expected, digits: 2)).font(.title2.bold()).monospacedDigit()
                    Text("a month, \(long) over \(short), dollar for dollar").font(.subheadline).foregroundStyle(.secondary)
                }
                Text("\(long) \(percent(a.expected, digits: 2)) and \(short) \(percent(b.expected, digits: 2)) expected next month; the market's part is every company's, so it cancels. Hedged at $\(number(p.hedge)), the pair would expect \(percent(a.expected - p.hedge * b.expected, digits: 2)), the market's part not cancelled.")
                    .font(.subheadline).foregroundStyle(.secondary)
                Text("Where they differ most").font(.subheadline.bold()).padding(.top, 4)
                Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 3) {
                    ForEach(top, id: \.name) { d in
                        GridRow {
                            Text(d.name).foregroundStyle(.secondary).lineLimit(1)
                            Text("\(ordinal(d.longPercentile)) vs \(ordinal(d.shortPercentile)) pct").foregroundStyle(.tertiary).monospacedDigit()
                            bar(d.gap, widest)
                        }
                    }
                    GridRow {
                        Text("price action, its 7 together").foregroundStyle(.secondary)
                        Text("")
                        bar(price, widest)
                    }
                }
                .font(.subheadline)
                Text("Over the bill and out of sample since 2017, the market alone forecasts 1.5% of a month's returns and the characteristics add about 0.2 of a point: a long-short pair keeps only that 0.2, so the gap is a tilt, small beside the pair's own swings.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding(12)
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
        } else if !loading {
            Text("The factor model hasn't scored \([long, short].filter { readings[$0] == nil }.joined(separator: " or ")).")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func bar(_ v: Double, _ widest: Double) -> some View {
        HStack(spacing: 4) {
            RoundedRectangle(cornerRadius: 2)
                .fill(v > 0 ? Color.green : Color.orange)
                .frame(width: 60 * abs(v) / widest, height: 8)
            Text(percent(v, digits: 2)).monospacedDigit()
        }
    }

    private struct Difference {
        let name: String
        let gap: Double
        let longPercentile: Int
        let shortPercentile: Int
    }

    /// Each characteristic's part of the long's expected return less the short's.
    private func differences(_ a: Equities_V1_FactorReading, _ b: Equities_V1_FactorReading) -> [Difference] {
        let theirs = Dictionary(b.contributions.map { ($0.characteristic, $0) }, uniquingKeysWith: { x, _ in x })
        return a.contributions.compactMap { c in
            guard let d = theirs[c.characteristic] else { return nil }
            return Difference(name: c.characteristic, gap: c.contribution - d.contribution,
                              longPercentile: Int(((c.rank + 0.5) * 100).rounded()), shortPercentile: Int(((d.rank + 0.5) * 100).rounded()))
        }
    }

    // MARK: loading

    @MainActor private func load() async {
        loading = true
        defer { loading = false }
        let symbols = [long, short, Self.market]
        let key = "prices-pair-\(symbols.joined(separator: "-"))-\(openedDay)"
        // The device's copy of this pair first, if it has one; never the last pair's.
        if let (kept, _) = ReplyCache.shared.get(Equities_V1_PricesResponse.self, key) {
            series = Dictionary(kept.series.map { ($0.symbol, $0.closes) }, uniquingKeysWith: { x, _ in x })
        } else {
            series = [:]
        }
        do {
            var request = Equities_V1_PricesRequest()
            request.symbols = symbols
            // Two years before it opened: the year the hedge is fitted on, and room.
            request.sinceEpochDay = Int32(openedDay - 2 * 366)
            let reply = try await ReplyCache.shared.fetch(key, .prices, request)
            series = Dictionary(reply.series.map { ($0.symbol, $0.closes) }, uniquingKeysWith: { x, _ in x })
            let missing = [long, short].filter { (series[$0] ?? []).isEmpty }
            error = missing.isEmpty ? nil : "No daily closes for \(missing.joined(separator: " or "))."
        } catch where isCancellation(error) {
            return
        } catch {
            self.error = series.isEmpty ? describe(error) : "Not updated (\(describe(error))): this device's copy."
        }
        for ticker in [long, short] where readings[ticker] == nil {
            if let reading = await Self.reading(ticker) { readings[ticker] = reading }
        }
    }

    /// The factor model's reading of a company: iCloud's dashboard first, then the API's.
    private static func reading(_ ticker: String) async -> Equities_V1_FactorReading? {
        if let cloud = await dashboardFromCloud(ticker), cloud.hasFactorModel { return cloud.factorModel }
        var request = Equities_V1_DashboardRequest()
        request.ticker = ticker
        request.factorModel = true
        guard let reply = try? await ReplyCache.shared.fetch("factor-\(ticker)", .dashboard, request), reply.hasFactorModel else { return nil }
        return reply.factorModel
    }
}

/// The pair's numbers from the three series of daily closes.
struct Pair {
    struct Fit {
        let betaLong, betaShort, correlation, ownCorrelation: Double
    }
    /// A day's closes, or returns: the long, the short, the market.
    struct Row {
        let day: Int
        let a, b, m: Double
    }
    struct Day {
        let day: Int
        let long, short, market, pair: Double
    }

    /// Fitted on the year before it opened, and on the last year.
    let atOpen: Fit
    let now: Fit?
    /// Dollars of the short per dollar of the long: β_long / β_short.
    let hedge: Double
    /// Each day from the open, as returns on it.
    let path: [Day]
    /// The hedged pair's daily changes, annualized; and the share of their
    /// variance the market's moves explain.
    let spreadVolatility: Double
    let marketShare: Double

    init?(long: [Equities_V1_Point], short: [Equities_V1_Point], market: [Equities_V1_Point], opened: Int, window: Int, fewest: Int) {
        let (b, m) = (Dictionary(short.map { ($0.epochDay, $0.value) }, uniquingKeysWith: { x, _ in x }),
                      Dictionary(market.map { ($0.epochDay, $0.value) }, uniquingKeysWith: { x, _ in x }))
        // The days all three closed, oldest first.
        var days: [Row] = []
        for p in long {
            guard let bv = b[p.epochDay], let mv = m[p.epochDay], p.value > 0, bv > 0, mv > 0 else { continue }
            days.append(Row(day: Int(p.epochDay), a: p.value, b: bv, m: mv))
        }
        guard days.count > 2 else { return nil }
        var returns: [Row] = []
        for i in 1..<days.count {
            let (p, q) = (days[i - 1], days[i])
            returns.append(Row(day: q.day, a: q.a / p.a - 1, b: q.b / p.b - 1, m: q.m / p.m - 1))
        }
        let before = Array(returns.filter { $0.day < opened }.suffix(window))
        guard before.count >= fewest, let fit = Self.fit(before), fit.betaShort > 0.05,
              let start = days.lastIndex(where: { $0.day < opened }) ?? days.indices.first else { return nil }
        atOpen = fit
        hedge = fit.betaLong / fit.betaShort
        let recent = Array(returns.suffix(window))
        now = recent.count >= fewest ? Self.fit(recent) : nil
        let base = days[start]
        path = days[start...].map { d in
            let (ra, rb) = (d.a / base.a - 1, d.b / base.b - 1)
            return Day(day: d.day, long: ra, short: rb, market: d.m / base.m - 1, pair: ra - fit.betaLong / fit.betaShort * rb)
        }
        guard path.count >= 2 else { return nil }
        // Daily changes of the pair as held, on the $1.
        let changes = zip(path, path.dropFirst()).map { $0.1.pair - $0.0.pair }
        let marketDays = zip(path, path.dropFirst()).map { (1 + $0.1.market) / (1 + $0.0.market) - 1 }
        spreadVolatility = Self.deviation(changes) * Double(252).squareRoot()
        let r = Self.correlation(changes, marketDays)
        marketShare = r * r
    }

    private static func mean(_ x: [Double]) -> Double { x.reduce(0, +) / Double(max(x.count, 1)) }

    private static func deviation(_ x: [Double]) -> Double {
        let m = mean(x)
        return (x.reduce(0) { $0 + ($1 - m) * ($1 - m) } / Double(max(x.count - 1, 1))).squareRoot()
    }

    private static func covariance(_ x: [Double], _ y: [Double]) -> Double {
        let (mx, my) = (mean(x), mean(y))
        return zip(x, y).reduce(0) { $0 + ($1.0 - mx) * ($1.1 - my) } / Double(max(x.count - 1, 1))
    }

    private static func correlation(_ x: [Double], _ y: [Double]) -> Double {
        let d = deviation(x) * deviation(y)
        return d > 0 ? covariance(x, y) / d : 0
    }

    /// Betas on the market, by least squares, and the correlations of the
    /// two companies' returns and of their own moves.
    private static func fit(_ r: [Row]) -> Fit? {
        let (a, b, m) = (r.map(\.a), r.map(\.b), r.map(\.m))
        let vm = covariance(m, m)
        guard vm > 0 else { return nil }
        let (ba, bb) = (covariance(a, m) / vm, covariance(b, m) / vm)
        let (aa, ab) = (mean(a) - ba * mean(m), mean(b) - bb * mean(m))
        let ownA = zip(a, m).map { $0.0 - aa - ba * $0.1 }
        let ownB = zip(b, m).map { $0.0 - ab - bb * $0.1 }
        return Fit(betaLong: ba, betaShort: bb, correlation: correlation(a, b), ownCorrelation: correlation(ownA, ownB))
    }
}

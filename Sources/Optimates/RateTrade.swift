import Charts
import Equities
import SwiftUI

// A rate trade in a long-duration Treasury fund: long in one account (an
// IRA's, held for the long run) and short in another (the taxable one,
// against rates rising for a while). From the owner's brokerage records
// (lib's lots::holdings): each account's shares, cost, gain at the last
// close and the distributions it received, or, short, paid; the net. From
// the fund's daily closes and the 30-year Treasury yield: its duration as
// the market shows it (its daily return against the yield's daily change
// over the last year), and so the carry, what a short pays for each year
// it's held (about the yield), and the rise in yields a year it needs to
// break even (the yield over the duration). A description, not advice;
// the taxes are lopsided: the short's gain is taxed, the IRA's loss isn't
// deductible.

struct RateTradeView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ rate trade"

    @AppStorage("rateTrade.symbol") private var symbol = "ZROZ"
    @State private var field = ""
    @State private var holdings: [AccountHolding]?
    @State private var closes: [Point] = []
    @State private var yields: [Point] = []
    @State private var error: String?

    private static let yield = "DGS30"

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    LabeledContent("Fund") {
                        TextField("ticker", text: $field).frame(maxWidth: 90).textFieldStyle(.roundedBorder)
                            .onSubmit { let s = field.trimmingCharacters(in: .whitespaces).uppercased(); if !s.isEmpty { symbol = s } }
                    }
                }
                if let error { Text(error).font(.caption).foregroundStyle(.red) }
                legs
                rates
                chart
                Text("Your brokerage records for the legs; Stooq's daily closes (adjusted) for the fund; FRED's DGS30 for the 30-year yield. Margin interest is the account's, not this trade's, so it isn't counted here. Not advice: the short's gains are taxed while the IRA's losses aren't deductible, and holding the same fund long and short can raise a constructive sale (§1259) or a wash sale: a CPA's question.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
            .padding()
        }
        .navigationTitle("Rate trade")
        .onAppear { field = symbol }
        .task(id: symbol) { await load() }
    }

    private var last: Double? { closes.last?.value }

    private func money(_ v: Double) -> String { v.formatted(.currency(code: "USD")) }
    private func signed(_ v: Double) -> String { (v >= 0 ? "+" : "") + money(v) }
    private func number(_ v: Double, _ d: Int = 2) -> String { v.formatted(.number.precision(.fractionLength(d))) }

    // MARK: the legs

    @ViewBuilder private var legs: some View {
        if let holdings {
            VStack(alignment: .leading, spacing: 6) {
                Label("The legs", systemImage: "arrow.up.arrow.down").font(.headline)
                if holdings.isEmpty {
                    Text("No \(symbol) in the brokerage records.").foregroundStyle(.secondary)
                } else {
                    Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 4) {
                        GridRow {
                            Text("account").foregroundStyle(.secondary)
                            Text("shares").foregroundStyle(.secondary)
                            Text("cost").foregroundStyle(.secondary)
                            if last != nil { Text("gain").foregroundStyle(.secondary) }
                            Text("distributions").foregroundStyle(.secondary)
                        }
                        ForEach(holdings, id: \.account) { h in
                            GridRow {
                                Text(h.account + (h.ira ? " (IRA)" : ""))
                                Text((h.shares < 0 ? "short " : "") + number(abs(h.shares), 4)).monospacedDigit()
                                Text(money(abs(h.cost))).monospacedDigit()
                                if let p = last {
                                    let g = h.shares * p - h.cost
                                    Text(signed(g)).monospacedDigit().foregroundStyle(g >= 0 ? .green : .orange)
                                }
                                Text(signed(h.distributions)).monospacedDigit()
                            }
                        }
                    }
                    .font(.subheadline)
                    let net = holdings.map(\.shares).reduce(0, +)
                    if let p = last {
                        Text("Net \(number(net, 4)) shares, \(money(net * p)) at the last close (\(number(p))): "
                             + (abs(net) < 1e-6 ? "flat, the legs cancel." : net > 0 ? "net long." : "net short."))
                            .font(.subheadline)
                    }
                }
            }
            .padding(12)
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
        } else {
            Text("The legs come from the brokerage records, on the owner's devices.").font(.caption).foregroundStyle(.secondary)
        }
    }

    // MARK: duration, carry, break-even

    /// The fund's duration as the market shows it: minus the slope of its
    /// daily return on the yield's daily change (in decimal), over the last
    /// year of days both have.
    private var duration: Double? {
        let y = Dictionary(yields.map { (Calendar.current.startOfDay(for: $0.time), $0.value) }, uniquingKeysWith: { a, _ in a })
        var pairs: [(Double, Double)] = []
        let shown = closes.suffix(260)
        for (a, b) in zip(shown, shown.dropFirst()) {
            guard let ya = y[Calendar.current.startOfDay(for: a.time)], let yb = y[Calendar.current.startOfDay(for: b.time)], a.value > 0 else { continue }
            pairs.append(((yb - ya) / 100, b.value / a.value - 1))
        }
        guard pairs.count >= 120 else { return nil }
        let (mx, my) = (pairs.map(\.0).reduce(0, +) / Double(pairs.count), pairs.map(\.1).reduce(0, +) / Double(pairs.count))
        let cov = pairs.reduce(0) { $0 + ($1.0 - mx) * ($1.1 - my) }
        let varx = pairs.reduce(0) { $0 + ($1.0 - mx) * ($1.0 - mx) }
        return varx > 0 ? -cov / varx : nil
    }

    @ViewBuilder private var rates: some View {
        if let y = yields.last {
            VStack(alignment: .leading, spacing: 6) {
                Label("What the short costs, and what it needs", systemImage: "percent").font(.headline)
                Text("30-year Treasury: \(number(y.value))%, \(y.time.formatted(date: .abbreviated, time: .omitted))").font(.subheadline)
                if let d = duration {
                    let breakEven = y.value / d
                    Text("\(symbol)'s duration, from its daily moves against the 30-year over the last year: about \(number(d, 1)). A 1-point rise in long yields takes about \(number(d, 0))% off its price; a 1-point fall adds it.")
                        .font(.subheadline)
                    Text("A short pays about the yield for each year it's held (the fund's accrual, as distributions, plus the borrow fee): about \(number(y.value, 1))% a year of what's shorted. So yields have to rise about \(number(breakEven, 2)) points a year (\(number(y.value, 1))% ÷ \(number(d, 1))) for the short to break even, before the borrow fee and taxes.")
                        .font(.subheadline)
                    if let h = holdings, let p = last {
                        let short = h.filter { $0.shares < 0 }.map { -$0.shares * p }.reduce(0, +)
                        if short > 0 {
                            Text("On the short's \(money(short)): about \(money(short * y.value / 100)) a year.").font(.subheadline)
                        }
                    }
                } else {
                    Text("Not enough days of the fund and the yield together to read its duration.").font(.caption).foregroundStyle(.secondary)
                }
            }
            .padding(12)
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
        }
    }

    // MARK: the chart

    @ViewBuilder private var chart: some View {
        if !closes.isEmpty {
            let from = holdings?.compactMap(\.opened).min().map { Date(timeIntervalSince1970: TimeInterval($0) * 86_400) }
                ?? closes.first!.time
            let start = min(from, Date.now.addingTimeInterval(-365 * 86_400))
            let shownCloses = closes.filter { $0.time >= start }
            let shownYields = yields.filter { $0.time >= start }
            VStack(alignment: .leading, spacing: 6) {
                Text("\(symbol) and the 30-year yield").font(.headline)
                Chart {
                    ForEach(shownCloses, id: \.time) { p in
                        LineMark(x: .value("day", p.time), y: .value("close", p.value), series: .value("line", symbol))
                            .foregroundStyle(by: .value("line", "\(symbol) close ($)"))
                    }
                }
                .frame(height: 180)
                Chart {
                    ForEach(shownYields, id: \.time) { p in
                        LineMark(x: .value("day", p.time), y: .value("yield", p.value), series: .value("line", "yield"))
                            .foregroundStyle(by: .value("line", "30-year yield (%)"))
                    }
                    ForEach(holdings ?? [], id: \.account) { h in
                        if let o = h.opened {
                            RuleMark(x: .value("opened", Date(timeIntervalSince1970: TimeInterval(o) * 86_400)))
                                .foregroundStyle(.secondary.opacity(0.5))
                                .annotation(position: .top, alignment: .leading) {
                                    Text(h.shares < 0 ? "short opened" : "long opened").font(.caption2).foregroundStyle(.secondary)
                                }
                        }
                    }
                }
                .chartYScale(domain: .automatic(includesZero: false))
                .frame(height: 160)
            }
        }
    }

    // MARK: loading

    /// The read layers, each as far as it gets: the legs from the
    /// brokerage records on the device; the fund's closes and the yield
    /// from the device's last copy, then iCloud's (the files the Mac uploads
    /// each morning: Stooq's, read by lib's stooq_daily; FRED's), then the
    /// server. What one layer found stays when a later one fails.
    private func load() async {
        let s = symbol
        holdings = await PortfolioMirror.holdings(s)
        let pricesKey = "prices-rate-\(s)", macroKey = "macro-\(Self.yield)"
        let day = { (d: Int32) in Date(timeIntervalSince1970: TimeInterval(d) * 86_400) }
        // The device.
        if let (kept, _) = await ReplyCache.shared.get(Equities_V1_PricesResponse.self, pricesKey) {
            closes = (kept.series.first { $0.symbol == s }?.closes ?? []).map { Point(time: day($0.epochDay), value: $0.value) }
        } else {
            closes = []
        }
        if let (kept, _) = await ReplyCache.shared.get(Equities_V1_MacroResponse.self, macroKey) {
            yields = macroData(kept)[Self.yield] ?? []
        }
        // iCloud.
        #if os(iOS)
        let name = "stooq/\(s.lowercased()).us.txt"
        if let bytes = await PublicFiles.fetch([name]).file(name), let text = String(data: bytes, encoding: .utf8) {
            let cloud = stooqDaily(text: text).map { Point(time: day($0.day), value: $0.close) }
            if (cloud.last?.time ?? .distantPast) > (closes.last?.time ?? .distantPast) { closes = cloud }
        }
        if let cloud = await fredFromCloud([Self.yield])[Self.yield], (cloud.last?.time ?? .distantPast) > (yields.last?.time ?? .distantPast) {
            yields = cloud
        }
        #endif
        // The server.
        var prices = Equities_V1_PricesRequest()
        prices.symbols = [s]
        prices.sinceEpochDay = Int32(Date.now.timeIntervalSince1970 / 86_400) - 4 * 366
        var macro = Equities_V1_MacroRequest()
        macro.series = [Self.yield]
        do {
            let p = try await ReplyCache.shared.fetch(pricesKey, .prices, prices)
            let fetched = (p.series.first { $0.symbol == s }?.closes ?? []).map { Point(time: day($0.epochDay), value: $0.value) }
            if !fetched.isEmpty { closes = fetched }
            let m = try await ReplyCache.shared.fetch(macroKey, .macro, macro)
            if let fetched = macroData(m)[Self.yield], !fetched.isEmpty { yields = fetched }
            error = closes.isEmpty ? "No daily closes for \(s)." : nil
        } catch where isCancellation(error) {
            return
        } catch {
            self.error = closes.isEmpty ? describe(error) : "Not updated from the server (\(describe(error))): the device's and iCloud's copies."
        }
    }
}

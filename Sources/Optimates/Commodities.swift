import Charts
import Equities
import SwiftUI

// Commodities: oil and gas from FRED (EIA's daily spot prices), and from
// Stooq's daily closes (the API's Prices) tanker freight (BWET) beside oil
// (BNO), gold (GLD) and a tanker owner (FRO), with what each did around the
// Israel–Iran war's escalations (lib's events: the move from the close
// before to six closes after, in standard deviations of the year before).

struct CommoditiesView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ commodities"

    var body: some View {
        FREDScreen(title: "Commodities", cacheKey: "commodities",
                   series: ["DCOILBRENTEU", "DCOILWTICO", "DHHNGSP"],
                   source: "EIA through FRED (spot prices); Stooq (the funds' daily closes)",
                   header: { _ in AnyView(ShippingAndWar()) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            return [
                FREDPanel(title: "oil ($ a barrel)", lines: [
                    Series(name: "Brent", points: s("DCOILBRENTEU")),
                    Series(name: "West Texas Intermediate", points: s("DCOILWTICO")),
                ], format: .money("USD")),
                FREDPanel(title: "natural gas, Henry Hub ($ per million Btu)", lines: [
                    Series(name: "Henry Hub", points: s("DHHNGSP")),
                ], format: .money("USD")),
            ]
        }
    }
}

/// Tanker freight beside oil, gold and a tanker owner since BWET listed,
/// each at 100 on its first day; and the war's escalations.
private struct ShippingAndWar: View {
    private static let symbols = ["BWET", "BNO", "FRO", "GLD"]
    private static let names = ["BWET": "tanker freight (BWET)", "BNO": "Brent oil (BNO)", "FRO": "Frontline, tankers (FRO)", "GLD": "gold (GLD)"]
    @State private var series: [Equities_V1_PriceSeries] = []
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Shipping and the war").font(.headline)
            if let error { Text(error).font(.caption).foregroundStyle(.red) }
            if !series.isEmpty {
                let start = series.first { $0.symbol == "BWET" }?.closes.first?.epochDay ?? 0
                Chart {
                    ForEach(series, id: \.symbol) { s in
                        let shown = s.closes.filter { $0.epochDay >= start }
                        let base = shown.first?.value ?? 1
                        ForEach(Array(shown.enumerated()), id: \.offset) { _, p in
                            LineMark(x: .value("day", Date(timeIntervalSince1970: TimeInterval(p.epochDay) * 86_400)),
                                     y: .value("index", 100 * p.value / base))
                                .foregroundStyle(by: .value("fund", Self.names[s.symbol] ?? s.symbol))
                        }
                    }
                }
                .chartYScale(type: .log)
                .frame(height: 220)
                Text("Each at 100 on BWET's first day (May 2023), log scale.").font(.caption2).foregroundStyle(.secondary)
                events
            }
        }
        .task { await load() }
    }

    /// Each escalation, and what freight, oil and a tanker owner did in the
    /// six closes after it.
    private var events: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("The Israel–Iran war's escalations: the move over six trading days, and in standard deviations of the year before")
                .font(.caption).foregroundStyle(.secondary)
            ForEach(israelIran(), id: \.date) { e in
                let moves = ["BWET", "BNO", "FRO"].compactMap { sym -> String? in
                    guard let s = series.first(where: { $0.symbol == sym }) else { return nil }
                    let dates = s.closes.map { Date(timeIntervalSince1970: TimeInterval($0.epochDay) * 86_400).formatted(.iso8601.year().month().day()) }
                    guard let m = moveAround(dates: dates, closes: s.closes.map(\.value), date: e.date, after: 6) else { return nil }
                    return "\(sym) \(m.change >= 0 ? "+" : "")\((m.change * 100).formatted(.number.precision(.fractionLength(1))))% (\(m.sigmas.formatted(.number.precision(.fractionLength(1))))σ)"
                }
                VStack(alignment: .leading, spacing: 1) {
                    Text("\(e.date) · \(e.what)").font(.caption.weight(.semibold))
                    Text(moves.joined(separator: " · ")).font(.caption).monospacedDigit()
                }
            }
        }
    }

    private func load() async {
        do {
            var request = Equities_V1_PricesRequest()
            request.symbols = Self.symbols
            // From BWET's listing, May 2023, less the year the sigmas need.
            request.sinceEpochDay = 18_900
            let reply = try await ReplyCache.shared.fetch("prices-shipping", .prices, request)
            series = reply.series.filter { !$0.closes.isEmpty }
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }
}

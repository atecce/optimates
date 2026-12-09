import Equities
import SwiftUI

/// The owner's brokerage accounts (the API's Holdings, from Plaid): each
/// position's value and unrealized gain. Options are shown by value only, for
/// now; cash and a margin debit by value.
struct PortfolioView: View {
    /// The sidebar's tag for this screen (no ticker looks like it).
    static let tag = "★ portfolio"

    @State private var reply: Equities_V1_HoldingsResponse?
    @State private var keptFrom: Date?
    @State private var notUpdated: String?
    @State private var error: String?
    /// Accounts showing every position, not just the largest.
    @State private var expanded: Set<String> = []
    /// The wash watch computed on this device from the records mirrored in
    /// iCloud (lib's wash_watch); the server's until it's ready.
    @State private var deviceWatch: [Equities_V1_WashWatch]?

    private static let shownAtFirst = 15

    var body: some View {
        List {
            if let error {
                Text(error).foregroundStyle(.red).font(.callout)
            }
            if let keptFrom {
                Text("Saved \(keptFrom.formatted(.relative(presentation: .named)))" + (notUpdated.map { ": not updated, " + $0 } ?? ", updating…"))
                    .font(.caption).foregroundStyle(.secondary)
            }
            if let reply {
                Section {
                    Totals(positions: reply.accounts.flatMap(\.positions), balance: reply.accounts.map(\.balance).reduce(0, +), baseline: reply.baseline, market: reply.market,
                           rates: reply.rates)
                } footer: {
                    if reply.syncedUnix > 0 {
                        Text("Synced with the brokerage \(Date(timeIntervalSince1970: TimeInterval(reply.syncedUnix)).formatted(.relative(presentation: .named))). Pull to refresh.")
                    }
                }
                WashSales(watch: deviceWatch ?? reply.washWatch, onDevice: deviceWatch != nil)
                ForEach(reply.accounts, id: \.name) { account in
                    Section {
                        Totals(positions: account.positions, balance: account.balance, baseline: reply.baseline, market: reply.market,
                               rates: account.rates)
                        let positions = ordered(account.positions)
                        let all = expanded.contains(account.name)
                        ForEach(Array((all ? positions : Array(positions.prefix(Self.shownAtFirst))).enumerated()), id: \.offset) { _, p in
                            PositionRow(position: p, wash: (deviceWatch ?? reply.washWatch).first { $0.security == p.ticker }?.flag)
                        }
                        if positions.count > Self.shownAtFirst {
                            Button(all ? "Show the largest \(Self.shownAtFirst)" : "Show all \(positions.count)") {
                                if all { expanded.remove(account.name) } else { expanded.insert(account.name) }
                            }
                        }
                    } header: {
                        Text(account.name)
                    }
                }
            } else if error == nil {
                ProgressView()
            }
        }
        .navigationTitle("Portfolio")
        .refreshable { await load(refresh: true); deviceWatch = await PortfolioMirror.washWatch() }
        .task {
            TenYear.keep()
            if reply == nil, let (kept, fetched) = ReplyCache.shared.get(Equities_V1_HoldingsResponse.self, "holdings") {
                reply = kept
                keptFrom = fetched
            }
            await load(refresh: false)
            deviceWatch = await PortfolioMirror.washWatch()
        }
    }

    /// Shares and shorts by size, then options, then cash.
    private func ordered(_ positions: [Equities_V1_Position]) -> [Equities_V1_Position] {
        func rank(_ k: Equities_V1_PositionKind) -> Int {
            switch k { case .long, .short: return 0; case .option: return 1; default: return 2 }
        }
        return positions.sorted { (rank($0.kind), -abs($0.value)) < (rank($1.kind), -abs($1.value)) }
    }

    @MainActor
    private func load(refresh: Bool) async {
        var request = Equities_V1_HoldingsRequest()
        request.refresh = refresh
        do {
            // The yields first, so the positions' r10 is computed with them
            // when the reply is shown.
            await TenYear.load()
            let fresh = try await ReplyCache.shared.fetch("holdings", .holdings, request)
            reply = fresh
            (keptFrom, notUpdated, error) = (nil, nil, nil)
        } catch where isCancellation(error) {
        } catch {
            if reply == nil { self.error = describe(error) } else { notUpdated = describe(error) }
        }
    }
}

/// Unrealized gain of positions with a known cost: value - cost. Shorts'
/// costs are negative (what the sale brought in), so a short gains as its
/// price falls.
func unrealized(_ positions: [Equities_V1_Position]) -> (gain: Double, cost: Double)? {
    let known = positions.filter { $0.hasCost && ($0.kind == .long || $0.kind == .short) }
    guard !known.isEmpty else { return nil }
    return (known.map { $0.value - $0.cost }.reduce(0, +), known.map { abs($0.cost) }.reduce(0, +))
}

/// Long positions measured against the baseline (the portfolio's r, MINT):
/// their total return, dividends included, against what the baseline made
/// over the same days, distributions included; and how many of the long
/// positions that covers (buys older than Plaid's two years can't be
/// measured).
///
/// Both on the brokerage's cost: it holds every dollar the position took,
/// premiums of exercised options and wash-sale adjustments too, which the
/// buys alone miss. The baseline's growth over the buys' days is applied to
/// it, as if those dollars went in when the shares were bought.
func overBaseline(_ positions: [Equities_V1_Position]) -> (gain: Double, baseline: Double, measured: Int, of: Int)? {
    let longs = positions.filter { $0.kind == .long }
    let measured = longs.filter { $0.hasCost && $0.hasBaselineCost && $0.hasBaselineValue && $0.baselineCost > 0 }
    guard !measured.isEmpty else { return nil }
    return (measured.map { $0.value + $0.dividends - $0.cost }.reduce(0, +),
            measured.map { $0.cost * ($0.baselineValue / $0.baselineCost - 1) }.reduce(0, +),
            measured.count, longs.count)
}

/// The same, against r10: the same dollars compounding at the 10-year
/// Treasury yield of each buy day, the long-run hurdle (no price risk).
func overR10(_ positions: [Equities_V1_Position]) -> (gain: Double, r10: Double)? {
    let measured = positions.compactMap { p -> (Equities_V1_Position, Double)? in
        guard p.kind == .long, p.hasCost, p.hasBaselineCost, p.baselineCost > 0, let r10 = p.r10Value else { return nil }
        return (p, r10)
    }
    guard !measured.isEmpty else { return nil }
    return (measured.map { $0.0.value + $0.0.dividends - $0.0.cost }.reduce(0, +),
            measured.map { $0.0.cost * ($0.1 / $0.0.baselineCost - 1) }.reduce(0, +))
}

/// "over r₁₀ +$12.00 · +3.3 pts/yr".
func againstR10(_ excess: Double, rate: Double? = nil, base: Double? = nil) -> String {
    against("r₁₀", excess, rate, base)
}

/// The same, against the market (SPY): what the same dollars made in the
/// S&P 500 over the same days, dividends included. Over market less over r
/// is the equity premium those days paid; over market itself is skill, or
/// luck, with beta taken as 1 (Jensen's alpha, in dollars).
func overMarket(_ positions: [Equities_V1_Position]) -> (gain: Double, market: Double, measured: Int, of: Int)? {
    let longs = positions.filter { $0.kind == .long }
    let measured = longs.filter { $0.hasCost && $0.hasBaselineCost && $0.hasMarketValue && $0.baselineCost > 0 }
    guard !measured.isEmpty else { return nil }
    return (measured.map { $0.value + $0.dividends - $0.cost }.reduce(0, +),
            measured.map { $0.cost * ($0.marketValue / $0.baselineCost - 1) }.reduce(0, +),
            measured.count, longs.count)
}

/// "over r +$12.00", or with annual rates "over r +$12.00 · +3.1 pts/yr":
/// the premium on r, your annual rate minus r's (XIRR, CAPITAL.md).
func againstR(_ excess: Double, rate: Double? = nil, base: Double? = nil) -> String {
    against("r", excess, rate, base)
}

/// "over market +$12.00" or "under market -$3.00 · -1.8 pts/yr".
func againstMarket(_ excess: Double, rate: Double? = nil, base: Double? = nil) -> String {
    against("market", excess, rate, base)
}

/// The premium in percentage points a year, "+3.1 pts/yr", when both rates are known.
func premium(_ rate: Double?, _ base: Double?) -> String? {
    guard let rate, let base else { return nil }
    // equities::returns::premium_per_year, the Rust the server runs.
    return premiumPerYear(rate: rate, base: base)
}

private func against(_ what: String, _ excess: Double, _ rate: Double?, _ base: Double?) -> String {
    (excess >= 0 ? "over \(what) +" : "under \(what) ") + excess.formatted(.currency(code: "USD"))
        + (premium(rate, base).map { " · " + $0 } ?? "")
}

private func dollars(_ v: Double) -> String { v.formatted(.currency(code: "USD")) }

private func signedDollars(_ v: Double) -> String { (v >= 0 ? "+" : "") + dollars(v) }

private func signedPercent(_ v: Double) -> String {
    v.formatted(.percent.precision(.fractionLength(1)).sign(strategy: .always()))
}

private struct Totals: View {
    let positions: [Equities_V1_Position]
    let balance: Double
    let baseline: String
    let market: String
    /// Annual rates: yours, r's, the market's, r10's.
    var rates = Rates(own: nil, baseline: nil, market: nil, r10: nil)

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                Text(dollars(balance)).font(.title3.bold()).monospacedDigit()
                Spacer()
                if let (gain, cost) = unrealized(positions) {
                    VStack(alignment: .trailing) {
                        Text(signedDollars(gain)).monospacedDigit()
                        if cost > 0 { Text(signedPercent(gain / cost)).font(.caption).monospacedDigit() }
                    }
                    .foregroundStyle(gain >= 0 ? Color.green : Color.red)
                }
            }
            if let m = overBaseline(positions) {
                // r: what the same dollars made in the baseline, and the
                // gain over it.
                HStack(alignment: .firstTextBaseline) {
                    Text("\(baseline) would have made \(signedDollars(m.baseline))")
                        .foregroundStyle(.secondary)
                        .lineLimit(1).minimumScaleFactor(0.75)
                    Spacer()
                    Text(againstR(m.gain - m.baseline, rate: rates.own, base: rates.baseline)).monospacedDigit()
                        .foregroundStyle(m.gain - m.baseline >= 0 ? Color.green : Color.red)
                }
                .font(.caption)
                if let t = overR10(positions) {
                    // r10: the 10-year yield locked in on each buy day.
                    HStack(alignment: .firstTextBaseline) {
                        Text("10-year Treasuries would have made \(signedDollars(t.r10))")
                            .foregroundStyle(.secondary)
                            .lineLimit(1).minimumScaleFactor(0.75)
                        Spacer()
                        Text(againstR10(t.gain - t.r10, rate: rates.own, base: rates.r10)).monospacedDigit()
                            .foregroundStyle(t.gain - t.r10 >= 0 ? Color.green : Color.red)
                    }
                    .font(.caption)
                }
                if let k = overMarket(positions) {
                    // The market: what the same dollars made in the S&P 500.
                    HStack(alignment: .firstTextBaseline) {
                        Text("\(market) would have made \(signedDollars(k.market))")
                            .foregroundStyle(.secondary)
                            .lineLimit(1).minimumScaleFactor(0.75)
                        Spacer()
                        Text(againstMarket(k.gain - k.market, rate: rates.own, base: rates.market)).monospacedDigit()
                            .foregroundStyle(k.gain - k.market >= 0 ? Color.green : Color.red)
                    }
                    .font(.caption)
                }
                Text("Dividends and distributions on all sides, on \(m.measured) of \(m.of) positions: the ones whose buys are all on record (Plaid's two years, and the brokerage's reports before them). Points a year: the premium of your annual rate (XIRR) over theirs, on positions held a year or more.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
        }
    }
}

private struct PositionRow: View {
    let position: Equities_V1_Position
    /// Its open wash-sale windows, shortly (Washes.swift).
    var wash: String? = nil

    private var note: String {
        switch position.kind {
        case .short: return "short \(abs(position.quantity).formatted())"
        case .option: return "option, value only"
        case .cash: return position.value < 0 ? "margin debit" : "cash"
        default: return position.quantity.formatted(.number.precision(.fractionLength(0...4))) + " @ " + dollars(position.price)
        }
    }

    var body: some View {
        let rates = position.rates
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text(position.ticker.isEmpty ? position.name : position.ticker).font(.body.bold())
                Text(note).font(.caption).foregroundStyle(.secondary)
                if let wash {
                    Label(wash, systemImage: "exclamationmark.triangle").font(.caption2).foregroundStyle(.orange)
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 2) {
                Text(dollars(position.value)).monospacedDigit()
                if let (gain, cost) = unrealized([position]) {
                    Text(signedDollars(gain) + (cost > 0 ? "  " + signedPercent(gain / cost) : ""))
                        .font(.caption).monospacedDigit()
                        .foregroundStyle(gain >= 0 ? Color.green : Color.red)
                }
                if let m = overBaseline([position]) {
                    Text(againstR(m.gain - m.baseline, rate: rates.own, base: rates.baseline))
                        .font(.caption2).monospacedDigit()
                        .foregroundStyle(m.gain - m.baseline >= 0 ? Color.green : Color.red)
                }
                if let t = overR10([position]) {
                    Text(againstR10(t.gain - t.r10, rate: rates.own, base: rates.r10))
                        .font(.caption2).monospacedDigit()
                        .foregroundStyle(t.gain - t.r10 >= 0 ? Color.green : Color.red)
                }
                if let k = overMarket([position]) {
                    Text(againstMarket(k.gain - k.market, rate: rates.own, base: rates.market))
                        .font(.caption2).monospacedDigit()
                        .foregroundStyle(k.gain - k.market >= 0 ? Color.green : Color.red)
                }
            }
        }
    }
}

// The annual rates (XIRR) and r10's value are computed here, never sent:
// from the buys and dividends the server sends with each position and the
// 10-year yield, by lib's equities::returns (rates, r10_value), for a
// position, an account, or the portfolio pooled. Rates are set only when
// solvable over a year or more.

/// Today as the protos count days: since 1970-01-01, here.
private var today: Int32 {
    Int32(((Date().timeIntervalSince1970 + Double(TimeZone.current.secondsFromGMT())) / 86_400).rounded(.down))
}

/// The 10-year Treasury yield by day (FRED's DGS10, percent), for r10:
/// fetched beside the holdings through the API's Macro, kept like any
/// reply. Empty until loaded: r10 is then unknown.
enum TenYear {
    private static let key = "macro/DGS10"
    /// Written on the main actor only (keep, load); read by the views.
    nonisolated(unsafe) private(set) static var flows: [Flow] = []

    /// The kept copy, at once.
    @MainActor static func keep() {
        if flows.isEmpty, let (kept, _) = ReplyCache.shared.get(Equities_V1_MacroResponse.self, key) { use(kept) }
    }

    @MainActor static func load() async {
        var request = Equities_V1_MacroRequest()
        request.series = ["DGS10"]
        if let fresh = try? await ReplyCache.shared.fetch(key, .macro, request) { use(fresh) }
    }

    @MainActor private static func use(_ reply: Equities_V1_MacroResponse) {
        guard let s = reply.series.first(where: { $0.id == "DGS10" }) else { return }
        flows = s.points.map { Flow(epochDay: $0.epochDay, amount: $0.value) }
    }
}

/// The pooled rates of `positions`.
private func solved(_ positions: [Equities_V1_Position]) -> Rates {
    Equities.rates(positions: positions.compactMap(\.held), today: today)
}

private func flows(_ f: [Equities_V1_Flow]) -> [Flow] {
    f.map { Flow(epochDay: $0.epochDay, amount: $0.amount) }
}

extension Equities_V1_Position {
    /// What the dollars behind the shares held would be worth at each buy
    /// day's 10-year yield: nil without the buys, or the yields.
    var r10Value: Double? {
        guard !lots.isEmpty, !TenYear.flows.isEmpty else { return nil }
        return Equities.r10Value(lots: flows(lots), yields: TenYear.flows, today: today)
    }

    /// What its rates are solved from: nil without the buys behind it, or
    /// the brokerage's cost they're scaled to.
    var held: Held? {
        guard !lots.isEmpty, hasCost, hasBaselineCost, hasBaselineValue else { return nil }
        return Held(lots: flows(lots), dividends: flows(dividendPayments), cost: cost, lotsCost: baselineCost,
                    value: value, baselineValue: baselineValue,
                    marketValue: hasMarketValue ? marketValue : nil, r10Value: r10Value)
    }
    var rates: Rates { solved([self]) }
}
extension Equities_V1_Account {
    var rates: Rates { solved(positions) }
}
extension Equities_V1_HoldingsResponse {
    var rates: Rates { solved(accounts.flatMap(\.positions)) }
}

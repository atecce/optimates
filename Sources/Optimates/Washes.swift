import Equities
import SwiftUI

// Wash sales on the Portfolio screen (the API's WashWatch, lib's
// lots::watch): what not to buy, what not to sell at a loss, and until
// when; the washed losses still riding in shares held; this year's. A
// purchase in any account washes a loss: the IRA's and the managed
// account's too.

extension Equities_V1_WashWatch {
    private func day(_ d: Int32) -> Date? { d > 0 ? Date(timeIntervalSince1970: TimeInterval(d) * 86_400) : nil }

    /// The first day it can be bought without washing a recent loss, if
    /// that's still ahead.
    var noBuyUntil: Date? { day(noBuyUntilEpochDay).flatMap { $0 > .now ? $0 : nil } }
    /// The first day it can be sold at a loss without a recent purchase
    /// washing it, if that's still ahead.
    var noLossSaleUntil: Date? { day(noLossSaleUntilEpochDay).flatMap { $0 > .now ? $0 : nil } }
    var isOpen: Bool { noBuyUntil != nil || noLossSaleUntil != nil }

    /// A position row's flag: the windows, shortly.
    var flag: String? {
        var parts: [String] = []
        if let d = noBuyUntil { parts.append("don't buy before \(d.formatted(.dateTime.month(.abbreviated).day()))") }
        if let d = noLossSaleUntil { parts.append("no loss sale before \(d.formatted(.dateTime.month(.abbreviated).day()))") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

/// The wash-sale section: open windows first, then the deferred losses
/// still claimable, then this year's total.
struct WashSales: View {
    let watch: [Equities_V1_WashWatch]
    /// Computed on this device, from the records mirrored in iCloud.
    var onDevice = false
    @State private var showDeferred = false

    var body: some View {
        let open = watch.filter(\.isOpen).sorted { ($0.noBuyUntil ?? $0.noLossSaleUntil ?? .distantFuture) < ($1.noBuyUntil ?? $1.noLossSaleUntil ?? .distantFuture) }
        let deferred = watch.filter { $0.deferred >= 1 }.sorted { $0.deferred > $1.deferred }
        let washed = watch.map(\.washedThisYear).reduce(0, +)
        if !open.isEmpty || !deferred.isEmpty || washed > 0 {
            Section {
                ForEach(open, id: \.security) { w in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            Image(systemName: "exclamationmark.triangle").foregroundStyle(.orange)
                            Text(w.security).font(.body.bold())
                        }
                        if let d = w.noBuyUntil {
                            Text("Don't buy in any account before \(d.formatted(date: .abbreviated, time: .omitted)): it would wash a \(money(w.recentLoss)) loss sold in the last 30 days.")
                                .font(.caption)
                        }
                        if let d = w.noLossSaleUntil {
                            Text("Don't sell at a loss before \(d.formatted(date: .abbreviated, time: .omitted)): bought in the last 30 days (\(w.boughtIn.joined(separator: ", "))).")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                if !deferred.isEmpty {
                    DisclosureGroup(isExpanded: $showDeferred) {
                        ForEach(deferred, id: \.security) { w in
                            HStack {
                                Text(w.security)
                                Spacer()
                                Text(money(w.deferred)).monospacedDigit()
                            }
                        }
                    } label: {
                        Text("Washed losses still claimable: \(money(deferred.map(\.deferred).reduce(0, +))) in \(deferred.count) holdings")
                    }
                }
            } header: {
                Text("Wash sales")
            } footer: {
                Text("A loss is washed by a purchase of the same security 30 days either side, in any account (the IRA and the managed account too); washed, it rides in the new shares until they're sold clean. Washed this year: \(money(washed)). From the brokerage records\(onDevice ? ", computed on this device" : ""); the 1099-B is the record.")
            }
        }
    }
}

private func money(_ v: Double) -> String { v.formatted(.currency(code: "USD")) }

/// The owner's position in one company, on its page: shown only where
/// there are brokerage records (lib's lots::position), so only to the owner.
/// Stocks for now: options are securities of their own (their OCC symbols),
/// and pairs come later.
struct PositionCard: View {
    let position: Equities.Position
    let price: Double?
    @State private var allLots = false

    private func day(_ d: Int32) -> Date { Date(timeIntervalSince1970: TimeInterval(d) * 86_400) }
    private func date(_ d: Int32) -> String { day(d).formatted(date: .abbreviated, time: .omitted) }
    private func signed(_ v: Double) -> String { (v >= 0 ? "+" : "") + money(v) }
    private func shares(_ v: Double) -> String { v.formatted(.number.precision(.fractionLength(0...4))) }

    var body: some View {
        let p = position
        let today = Int32(Date.now.timeIntervalSince1970 / 86_400)
        let unrealized = p.unrealizedShort + p.unrealizedLong
        VStack(alignment: .leading, spacing: 6) {
            Label("Your position", systemImage: "briefcase").font(.headline)
            if !p.lots.isEmpty {
                HStack(alignment: .firstTextBaseline) {
                    Text("\(shares(p.shares)) shares").font(.title3.bold()).monospacedDigit()
                    if let price {
                        Text("worth \(money(p.shares * price)), cost \(money(p.cost))").foregroundStyle(.secondary)
                    } else {
                        Text("cost \(money(p.cost))").foregroundStyle(.secondary)
                    }
                }
                if price != nil {
                    Text("Unrealized \(signed(unrealized)): short-term \(signed(p.unrealizedShort)), long-term \(signed(p.unrealizedLong))")
                        .font(.subheadline).monospacedDigit()
                }
            }
            if p.iraShares > 1e-9 {
                Text("And \(shares(p.iraShares)) shares in the IRA, not taxed.").font(.subheadline).foregroundStyle(.secondary)
            }
            if p.realizedShortThisYear != 0 || p.realizedLongThisYear != 0 {
                Text("Realized this year: short-term \(signed(p.realizedShortThisYear)), long-term \(signed(p.realizedLongThisYear))")
                    .font(.subheadline).monospacedDigit()
            }
            if let w = p.watch {
                if let d = w.noBuyUntil, d > today {
                    note("exclamationmark.triangle", .orange, "Sold at a loss of \(money(w.recentLoss)) in the last 30 days: a purchase in any account before \(date(d)) washes it.")
                }
                if let d = w.noLossSaleUntil, d > today {
                    note("exclamationmark.triangle", .orange, "Bought in the last 30 days (\(w.boughtIn.joined(separator: ", "))): a sale at a loss before \(date(d)) would be washed.")
                }
                if w.deferred >= 1 {
                    note("arrow.uturn.forward", .secondary, "\(money(w.deferred)) of washed losses ride in these shares, claimed when they're sold with no purchase 30 days either side.")
                }
                if w.washedThisYear >= 1 {
                    note("drop", .secondary, "Washed this year: \(money(w.washedThisYear)).")
                }
            }
            if !p.lots.isEmpty {
                let shown = allLots ? p.lots : Array(p.lots.prefix(6))
                Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 3) {
                    GridRow {
                        Text("bought").foregroundStyle(.secondary)
                        Text("shares").foregroundStyle(.secondary)
                        Text("cost").foregroundStyle(.secondary)
                        if price != nil { Text("gain").foregroundStyle(.secondary) }
                        Text("long-term").foregroundStyle(.secondary)
                    }
                    ForEach(Array(shown.enumerated()), id: \.offset) { _, l in
                        GridRow {
                            Text(date(l.acquired))
                            Text(shares(l.quantity)).monospacedDigit()
                            Text(money(l.cost)).monospacedDigit()
                            if let g = l.gain {
                                Text(signed(g)).monospacedDigit().foregroundStyle(g >= 0 ? .green : .orange)
                            }
                            Text(l.longTermFrom <= today ? "yes" : "from \(date(l.longTermFrom))")
                                .foregroundStyle(l.longTermFrom <= today ? .secondary : .primary)
                        }
                    }
                }
                .font(.caption)
                if p.lots.count > 6 {
                    Button(allLots ? "Fewer lots" : "All \(p.lots.count) lots") { allLots.toggle() }
                        .font(.caption).buttonStyle(.borderless)
                }
            }
            if !p.options.isEmpty || p.optionsRealizedThisYear != 0 || p.optionsDeferred >= 1 {
                Text("Its options").font(.subheadline.bold()).padding(.top, 4)
                if !p.options.isEmpty {
                    Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 3) {
                        GridRow {
                            Text("contract").foregroundStyle(.secondary)
                            Text("contracts").foregroundStyle(.secondary)
                            Text("cost").foregroundStyle(.secondary)
                            Text("bought").foregroundStyle(.secondary)
                        }
                        ForEach(Array(p.options.enumerated()), id: \.offset) { _, o in
                            GridRow {
                                Text("\(o.call ? "call" : "put") \(money(o.strike)), \(date(o.expires))")
                                    .foregroundStyle(o.expires < today ? .secondary : .primary)
                                // The records count the shares a contract covers, 100 each.
                                Text((o.quantity < 0 ? "written " : "") + shares(abs(o.quantity) / 100)).monospacedDigit()
                                Text(money(o.cost)).monospacedDigit()
                                Text(date(o.acquired))
                            }
                        }
                    }
                    .font(.caption)
                    if p.options.contains(where: { $0.expires < today }) {
                        Text("A contract past its expiry is still open in the records: its expiry wasn't recorded, so the 1099-B is the one to check.")
                            .font(.caption2).foregroundStyle(.secondary)
                    }
                }
                if p.optionsRealizedThisYear != 0 {
                    Text("Realized on them this year: \(signed(p.optionsRealizedThisYear))").font(.caption).monospacedDigit()
                }
                if p.optionsDeferred >= 1 {
                    note("arrow.uturn.forward", .secondary, "\(money(p.optionsDeferred)) of washed losses ride in them.")
                }
            }
            Text("Your brokerage records, first in, first out\(p.incomplete ? "; they miss some of the stock's trades, so the broker's basis is the one to trust" : ""). A purchase of its options can wash a loss on the stock, which these records don't yet count. The 1099-B is the record. Not tax advice.")
                .font(.caption2).foregroundStyle(.secondary)
        }
        .padding(12)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }

    private func note(_ symbol: String, _ color: Color, _ text: String) -> some View {
        Label { Text(text).font(.caption) } icon: { Image(systemName: symbol).foregroundStyle(color) }
    }
}

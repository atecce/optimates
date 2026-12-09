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

import Equities
import SwiftUI

// Rents by metro, every source side by side (the API's Rents: the
// landlords' own tables, HUD's Fair Market Rents, Inside Airbnb's cities),
// keyed on the device by lib's rent::metro_key. Location, location,
// location: many sources for one metro's rent corroborate each other.

/// What one metro's sources say.
private struct MetroReadings: Identifiable {
    let id: String
    var readings: [Equities_V1_MarketRent] = []

    func value(_ source: String, _ metric: String) -> Double? {
        readings.first { $0.source == source && $0.metric == metric }?.value
    }
    /// A kind of rent across the landlords who report it, each named.
    func rents(_ sources: [String], _ metrics: [String]) -> [(String, Double)] {
        sources.compactMap { s in metrics.lazy.compactMap { value(s, $0) }.first.map { (s, $0) } }
    }
    var sources: Int { Set(readings.map(\.source)).count }
    var name: String { id.split(separator: " ").map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: " ") }
}

struct MetroRents: View {
    @State private var metros: [MetroReadings] = []
    @State private var error: String?
    @State private var all = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Rents by metro").font(.headline)
            Text("Each source's latest: HUD's two-bedroom Fair Market Rent; apartment landlords' average rents (EQR, AVB, MAA, CPT); single-family (INVH, AMH); at renewal against a new tenant (AMH); Airbnb listings asking 30 nights or more (Inside Airbnb).")
                .font(.caption).foregroundStyle(.secondary)
            if let error { Text(error).font(.caption).foregroundStyle(.red) }
            ForEach(all ? metros : Array(metros.prefix(12))) { m in row(m) }
            if metros.count > 12 {
                Button(all ? "The first 12" : "All \(metros.count) metros") { all.toggle() }.font(.caption)
            }
        }
        .task { await load() }
    }

    private func money(_ v: Double) -> String { v.formatted(.currency(code: "USD").precision(.fractionLength(0))) }
    private func pct(_ v: Double) -> String { (v >= 0 ? "+" : "") + v.formatted(.number.precision(.fractionLength(1))) + "%" }

    @ViewBuilder private func row(_ m: MetroReadings) -> some View {
        let apartments = m.rents(["EQR", "AVB", "MAA", "CPT"], ["average_rent", "average_effective_rent", "revenue_per_occupied_home"])
        let houses = m.rents(["INVH", "AMH"], ["average_rent"])
        let first = [
            m.value("HUD", "two_bedroom").map { "HUD 2-bed \(money($0))" },
            apartments.isEmpty ? nil : "apartments " + apartments.map { "\(money($0.1)) \($0.0)" }.joined(separator: ", "),
            houses.isEmpty ? nil : "houses " + houses.map { "\(money($0.1)) \($0.0)" }.joined(separator: ", "),
        ].compactMap { $0 }
        let second = [
            m.value("AMH", "rent_change_renewal").flatMap { r in m.value("AMH", "rent_change_new_lease").map { "renewals \(pct(r)), new tenants \(pct($0))" } },
            m.value("Inside Airbnb", "share_30_nights").map { s in
                "Airbnb: \(Int(s.rounded()))% ask 30+ nights" + (m.value("Inside Airbnb", "median_price").map { ", median \(money($0))/night" } ?? "")
            },
        ].compactMap { $0 }
        VStack(alignment: .leading, spacing: 2) {
            Text(m.name).font(.subheadline.weight(.semibold))
            Text(first.joined(separator: " · ")).font(.caption).monospacedDigit()
            if !second.isEmpty { Text(second.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(8)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 8))
    }

    private func load() async {
        do {
            let reply = try await ReplyCache.shared.fetch("rents", .rents, Equities_V1_RentsRequest())
            var by: [String: MetroReadings] = [:]
            for r in reply.rents {
                let key = metroKey(name: r.market)
                by[key, default: MetroReadings(id: key)].readings.append(r)
            }
            // Metros at least two sources speak for, dearest first by HUD's.
            metros = by.values.filter { $0.sources >= 2 }
                .sorted { ($0.value("HUD", "two_bedroom") ?? 0) > ($1.value("HUD", "two_bedroom") ?? 0) }
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }
}

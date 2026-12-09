import Equities
import MapKit
import SwiftUI

// Places to live on a short lease, on a map (the API's Leases): landlords'
// units quoted at three months or less, each beside the same unit's
// 12-month rent (Equity Residential's and AvalonBay's pages), and Airbnb's
// listings taking stays of a month to three (Inside Airbnb's snapshots).
// The cheapest in the area shown, and a list of them below, each linking
// to its page to apply.

struct ShortLeasesView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ short leases"

    @State private var listings: [Equities_V1_LeaseListing] = []
    @State private var error: String?
    @State private var position = MapCameraPosition.region(MKCoordinateRegion(
        center: CLLocationCoordinate2D(latitude: 34.05, longitude: -118.35),
        span: MKCoordinateSpan(latitudeDelta: 0.6, longitudeDelta: 0.6)))
    @State private var region: MKCoordinateRegion?
    @State private var selected: String?
    @State private var landlords = true
    @State private var airbnb = true
    @State private var entireHomes = true
    @State private var maxPrice = 6_000.0

    private static let shownAtMost = 150

    /// What's in the area shown and the filters, cheapest first.
    private var shown: [Equities_V1_LeaseListing] {
        let r = region
        return listings.filter { l in
            (l.source == "airbnb" ? airbnb : landlords)
                && (l.source != "airbnb" || !entireHomes || l.roomType == "Entire home/apt")
                && l.price <= maxPrice
                && r.map { abs(l.latitude - $0.center.latitude) <= $0.span.latitudeDelta / 2
                    && abs(l.longitude - $0.center.longitude) <= $0.span.longitudeDelta / 2 } ?? true
        }
        .sorted { $0.price < $1.price }
        .prefix(Self.shownAtMost).map { $0 }
    }

    var body: some View {
        let shown = shown
        VStack(spacing: 0) {
            Map(position: $position, selection: $selected) {
                ForEach(shown, id: \.key) { l in
                    Marker(money(l.price), systemImage: l.source == "airbnb" ? "bed.double" : "building.2",
                           coordinate: CLLocationCoordinate2D(latitude: l.latitude, longitude: l.longitude))
                        .tint(l.source == "airbnb" ? .pink : .blue)
                        .tag(l.key)
                }
            }
            .onMapCameraChange(frequency: .onEnd) { region = $0.region }
            .frame(minHeight: 320)
            List {
                if let error { Text(error).foregroundStyle(.red).font(.callout) }
                Section {
                    Toggle("Landlords' units (Equity Residential, AvalonBay, UDR, Essex), 3 months or less", isOn: $landlords)
                    Toggle("Airbnb, monthly stays", isOn: $airbnb)
                    if airbnb { Toggle("Airbnb: entire homes only", isOn: $entireHomes) }
                    VStack(alignment: .leading) {
                        Text("Up to \(money(maxPrice)) a month").font(.caption)
                        Slider(value: $maxPrice, in: 1_000...15_000, step: 250)
                    }
                } footer: {
                    Text("The \(shown.count) cheapest in the area shown\(listings.isEmpty ? "" : ", of \(listings.count) in California"). Move the map to look elsewhere.")
                }
                if let explainer = report(ticker: "LEASES") {
                    NavigationLink {
                        ReportView(report: explainer)
                    } label: {
                        Label(explainer.title, systemImage: "doc.text")
                    }
                }
                LeaseTermsSections(state: "CA")
                Section {
                    ForEach(selectedFirst(shown), id: \.key) { l in
                        LeaseRow(listing: l, isSelected: l.key == selected)
                    }
                }
            }
        }
        .navigationTitle("Short leases")
        .task { await load() }
    }

    private func selectedFirst(_ shown: [Equities_V1_LeaseListing]) -> [Equities_V1_LeaseListing] {
        guard let selected, let i = shown.firstIndex(where: { $0.key == selected }) else { return shown }
        var out = shown
        out.insert(out.remove(at: i), at: 0)
        return out
    }

    @MainActor
    private func load() async {
        var request = Equities_V1_LeasesRequest()
        request.state = "CA"
        request.maxMonths = 3
        if let (kept, _) = ReplyCache.shared.get(Equities_V1_LeasesResponse.self, "leases-CA") {
            listings = kept.listings
        }
        do {
            listings = try await ReplyCache.shared.fetch("leases-CA", .leases, request).listings
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }
}

private struct LeaseRow: View {
    static let site = ["airbnb": "Airbnb", "eqr": "Equity Residential's site", "avb": "AvalonBay's site", "udr": "UDR's site", "ess": "Essex's site"]
    let listing: Equities_V1_LeaseListing
    let isSelected: Bool

    var body: some View {
        let l = listing
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline) {
                Text(l.name.isEmpty ? l.city : l.name).font(.body.bold()).lineLimit(1)
                Spacer()
                Text(money(l.price)).font(.body.bold()).monospacedDigit()
            }
            Text(details).font(.caption).foregroundStyle(.secondary)
            if l.yearPrice > 0 {
                let premium = l.price / l.yearPrice - 1
                Text("12 months: \(money(l.yearPrice)), so \(premium >= 0 ? "+" : "")\(premium.formatted(.percent.precision(.fractionLength(0)))) for \(l.months) months")
                    .font(.caption).foregroundStyle(premium > 0.005 ? .orange : .green)
            }
            if let url = URL(string: l.url) {
                Link(Self.site[l.source].map { "On " + $0 } ?? "Its page", destination: url).font(.caption)
            }
        }
        .padding(.vertical, 2)
        .listRowBackground(isSelected ? Color.accentColor.opacity(0.12) : nil)
    }

    private var details: String {
        let l = listing
        var parts: [String] = []
        if l.source == "airbnb" {
            parts.append(l.roomType)
            parts.append("\(l.minimumNights) nights at least")
            parts.append("nightly × 30, before monthly discounts")
        } else {
            parts.append(l.bedrooms == 0 ? "studio" : "\(l.bedrooms) bed")
            if l.sqft > 0 { parts.append("\(Int(l.sqft)) sq ft") }
            parts.append("unit \(l.unit)")
            parts.append("\(l.months) months")
            if l.furnished { parts.append("furnished") }
            if l.availableEpochDay > 0 {
                parts.append("from \(Date(timeIntervalSince1970: TimeInterval(l.availableEpochDay) * 86_400).formatted(.dateTime.month(.abbreviated).day()))")
            }
        }
        if !l.city.isEmpty { parts.append(l.city) }
        return parts.joined(separator: " · ")
    }
}

extension Equities_V1_LeaseListing {
    /// One listing at one term: its page, unit, move-in day and term.
    var key: String { "\(url)|\(unit)|\(availableEpochDay)|\(months)|\(furnished)" }
}

private func money(_ v: Double) -> String { v.formatted(.currency(code: "USD").precision(.fractionLength(0))) }

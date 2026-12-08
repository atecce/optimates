import Charts
import SwiftUI

// The term structure of rents (the API's LeaseTerms, lib's leases): a lease
// is the tenant's debt, so its rent at each term reads like a bond's yield
// at each maturity. Shown: the latest reading's curve (the premium over
// the same unit's 12-month rent, by term), the fit that splits it into
// the term's part and the season's (the month the lease would end), the
// forward rent, and every reading's cheapest 3-month leases, so the
// history builds week by week.

struct LeaseTermsSections: View {
    let state: String
    @State private var snapshots: [Equities_V1_LeaseSnapshot] = []
    @State private var error: String?

    var body: some View {
        Group {
            if let error { Text(error).font(.caption).foregroundStyle(.red) }
            if let latest = snapshots.last {
                Section {
                    curve(latest)
                } header: {
                    Text("The rent curve")
                } footer: {
                    Text("The median premium of each term over the same unit's 12-month rent, moving in the same day, \(day(latest.snapshotEpochDay)): \(latest.quotes.formatted()) quotes. Like a yield curve, with the slope the other way: the tenant pays more for committing less, the landlord's price for re-leasing the unit sooner. Months 4–12 as a 3-month and a year's lease price them run \(percent(latest.forwardDiscount)) against the 12-month rent.")
                }
                Section {
                    season(latest)
                } header: {
                    Text("The season")
                } footer: {
                    Text("Fitted: the premium as a term's part plus the part of the month the lease would end, over the average month. The quotes move in over \(latest.moveInMonths) month\(latest.moveInMonths == 1 ? "" : "s"), so a term nearly fixes its end month; the split sharpens as the weekly readings span the year.")
                }
                Section {
                    history
                    ForEach(latest.cheapest, id: \.key) { l in
                        VStack(alignment: .leading, spacing: 2) {
                            HStack {
                                Text(l.name).font(.body.bold()).lineLimit(1)
                                Spacer()
                                Text(money(l.price)).monospacedDigit().bold()
                            }
                            Text("\(l.bedrooms == 0 ? "studio" : "\(l.bedrooms) bed") · unit \(l.unit) · from \(day(l.availableEpochDay)) · \(l.city)\(l.yearPrice > 0 ? " · 12 months \(money(l.yearPrice))" : "")")
                                .font(.caption).foregroundStyle(.secondary)
                            if let url = URL(string: l.url) { Link("Its page", destination: url).font(.caption) }
                        }
                    }
                } header: {
                    Text("The cheapest 3-month leases")
                } footer: {
                    Text("Unfurnished, each reading (weekly, Sundays): the cheapest and the median; the ten cheapest of the latest listed.")
                }
            }
        }
        .task { await load() }
    }

    private func curve(_ s: Equities_V1_LeaseSnapshot) -> some View {
        Chart {
            ForEach(s.curve, id: \.months) { p in
                LineMark(x: .value("months", p.months), y: .value("premium", p.value))
                    .foregroundStyle(by: .value("", "median, as quoted"))
                PointMark(x: .value("months", p.months), y: .value("premium", p.value))
                    .foregroundStyle(by: .value("", "median, as quoted"))
            }
            ForEach(s.terms, id: \.months) { p in
                LineMark(x: .value("months", p.months), y: .value("premium", p.value))
                    .foregroundStyle(by: .value("", "the term's part (fitted)"))
                    .lineStyle(StrokeStyle(lineWidth: 1.5, dash: [4, 3]))
            }
            RuleMark(y: .value("12 months", 0)).foregroundStyle(.secondary)
        }
        .chartXAxisLabel("lease, months")
        .chartYAxis { AxisMarks { v in AxisGridLine(); AxisValueLabel { if let d = v.as(Double.self) { Text(percent(d)) } } } }
        .frame(height: 200)
    }

    private func season(_ s: Equities_V1_LeaseSnapshot) -> some View {
        let names = Calendar.current.shortMonthSymbols
        return Chart(s.months, id: \.months) { p in
            BarMark(x: .value("month", names[Int(p.months) - 1]), y: .value("premium", p.value))
                .foregroundStyle(p.value > 0 ? .orange : .green)
        }
        .chartXScale(domain: names)
        .chartYAxis { AxisMarks { v in AxisGridLine(); AxisValueLabel { if let d = v.as(Double.self) { Text(percent(d)) } } } }
        .frame(height: 160)
    }

    private var history: some View {
        Chart {
            ForEach(snapshots, id: \.snapshotEpochDay) { s in
                let date = Date(timeIntervalSince1970: TimeInterval(s.snapshotEpochDay) * 86_400)
                if let low = s.cheapest.first {
                    LineMark(x: .value("week", date), y: .value("rent", low.price)).foregroundStyle(by: .value("", "cheapest"))
                    PointMark(x: .value("week", date), y: .value("rent", low.price)).foregroundStyle(by: .value("", "cheapest"))
                }
                LineMark(x: .value("week", date), y: .value("rent", s.medianThreeMonth)).foregroundStyle(by: .value("", "median"))
                PointMark(x: .value("week", date), y: .value("rent", s.medianThreeMonth)).foregroundStyle(by: .value("", "median"))
            }
        }
        .chartYAxis { AxisMarks { v in AxisGridLine(); AxisValueLabel { if let d = v.as(Double.self) { Text(money(d)) } } } }
        .frame(height: 160)
    }

    @MainActor
    private func load() async {
        var request = Equities_V1_LeaseTermsRequest()
        request.state = state
        let key = "lease-terms-\(state)"
        if let (kept, _) = ReplyCache.shared.get(Equities_V1_LeaseTermsResponse.self, key) { snapshots = kept.snapshots }
        do {
            snapshots = try await ReplyCache.shared.fetch(key, .leaseTerms, request).snapshots
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }
}

private func day(_ d: Int32) -> String {
    Date(timeIntervalSince1970: TimeInterval(d) * 86_400).formatted(.dateTime.month(.abbreviated).day())
}
private func money(_ v: Double) -> String { v.formatted(.currency(code: "USD").precision(.fractionLength(0))) }
private func percent(_ v: Double) -> String { (v >= 0 ? "+" : "") + v.formatted(.percent.precision(.fractionLength(0))) }

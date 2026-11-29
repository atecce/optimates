import Charts
import Foundation
import SwiftUI

// How well valuation predicts market value, across every listing (the
// API's Valuation): predicted against actual price-to-book, and the typical
// error of each prediction at each year-end. A prediction that matched the
// market would put every point on the diagonal.

/// What predicts a listing's price-to-book.
private enum Predictor: String, CaseIterable, Identifiable {
    case model = "Ohlson's model"
    case industry = "Industry median"
    var id: String { rawValue }

    func value(_ p: Equities_V1_ValuationPoint) -> Double? {
        switch self {
        case .model: p.hasModelPriceToBook ? p.modelPriceToBook : nil
        case .industry: p.hasIndustryPriceToBook ? p.industryPriceToBook : nil
        }
    }
}

struct ValuationView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ valuation"

    /// Opens a company's dashboard.
    let open: (String) -> Void

    @State private var reply: Equities_V1_ValuationResponse?
    @State private var error: String?
    @State private var predictor = Predictor.model
    @State private var selected: Double?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                if let error {
                    Text(error).foregroundStyle(.red).font(.callout)
                }
                if let reply {
                    scatter(reply)
                    comparison(reply)
                    errorsByYear(reply)
                } else if error == nil {
                    ProgressView()
                }
            }
            .padding()
        }
        .navigationTitle("Valuation")
        .task { await load() }
        .refreshable { await load() }
    }

    private func load() async {
        do {
            reply = try await ReplyCache.shared.fetch("valuation", .valuation, Equities_V1_ValuationRequest())
            error = nil
        } catch where isCancellation(error) {
        } catch {
            self.error = describe(error)
        }
    }

    /// (ticker, predicted, actual) for the listings the predictor covers.
    private func pairs(_ r: Equities_V1_ValuationResponse) -> [(ticker: String, predicted: Double, actual: Double)] {
        r.points.compactMap { p in
            guard let v = predictor.value(p), v > 0 else { return nil }
            return (p.ticker, v, p.priceToBook)
        }
    }

    private func scatter(_ r: Equities_V1_ValuationResponse) -> some View {
        let points = pairs(r)
        let all = points.flatMap { [$0.predicted, $0.actual] }
        let lo = max(all.min() ?? 0.1, 0.05), hi = min(all.max() ?? 100, 200)
        let nearest = selected.flatMap { x in points.min { abs(log($0.predicted / x)) < abs(log($1.predicted / x)) } }
        return VStack(alignment: .leading, spacing: 8) {
            Text("predicted against actual price-to-book, every listing").font(.headline)
            Picker("Prediction", selection: $predictor) {
                ForEach(Predictor.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            Chart {
                // Where a perfect prediction would put every point.
                LineMark(x: .value("Predicted", lo), y: .value("Actual", lo))
                    .foregroundStyle(.secondary)
                LineMark(x: .value("Predicted", hi), y: .value("Actual", hi))
                    .foregroundStyle(.secondary)
                ForEach(points, id: \.ticker) { p in
                    PointMark(x: .value("Predicted", p.predicted), y: .value("Actual", p.actual))
                        .symbolSize(18)
                        .opacity(0.7)
                }
                if let n = nearest {
                    PointMark(x: .value("Predicted", n.predicted), y: .value("Actual", n.actual))
                        .symbolSize(80)
                        .foregroundStyle(.orange)
                        .annotation(position: .top, alignment: .leading) {
                            Text("\(n.ticker): market \(n.actual.formatted(.number.precision(.fractionLength(1)))), predicted \(n.predicted.formatted(.number.precision(.fractionLength(1))))")
                                .font(.caption).padding(4).background(.thinMaterial, in: RoundedRectangle(cornerRadius: 4))
                        }
                }
            }
            .chartXScale(domain: lo...hi, type: .log)
            .chartYScale(domain: lo...hi, type: .log)
            .chartXAxisLabel("predicted price-to-book")
            .chartYAxisLabel("the market's price-to-book")
            .chartXSelection(value: $selected)
            .frame(height: 420)
            Text("Log scales; the diagonal is a perfect prediction. Above it the market pays more than predicted, below it less. Hover or touch for a company.")
                .font(.caption).foregroundStyle(.secondary)
            if let n = nearest {
                Button("Open \(n.ticker)") { open(n.ticker) }.font(.callout)
            }
        }
    }

    /// The latest day's errors: typical (median absolute log), within 25%,
    /// and R² of log price-to-book, over the listings both predictions cover.
    private func comparison(_ r: Equities_V1_ValuationResponse) -> some View {
        let both = r.points.filter { $0.hasModelPriceToBook && $0.hasIndustryPriceToBook && $0.modelPriceToBook > 0 }
        let actual = both.map { log($0.priceToBook) }
        let mean = actual.reduce(0, +) / Double(max(actual.count, 1))
        let total = actual.map { ($0 - mean) * ($0 - mean) }.reduce(0, +)
        let marketMedian = median(both.map(\.priceToBook))
        let rows: [(String, [Double])] = [
            ("Ohlson's model", both.map { log($0.priceToBook / $0.modelPriceToBook) }),
            ("Industry median", both.map { log($0.priceToBook / $0.industryPriceToBook) }),
            ("Market median", both.map { log($0.priceToBook / marketMedian) }),
            ("Book value (price-to-book 1)", both.map { log($0.priceToBook) }),
        ]
        return VStack(alignment: .leading, spacing: 8) {
            Text("how close each prediction comes, \(both.count) listings").font(.headline)
            Grid(alignment: .trailing, horizontalSpacing: 16, verticalSpacing: 6) {
                GridRow {
                    Text("prediction").gridColumnAlignment(.leading)
                    Text("typical error")
                    Text("within 25%")
                    Text("R²")
                }
                .font(.caption).foregroundStyle(.secondary)
                ForEach(rows, id: \.0) { name, errors in
                    let typical = exp(median(errors.map(abs)))
                    let within = Double(errors.filter { abs($0) < log(1.25) }.count) / Double(max(errors.count, 1))
                    let r2 = total > 0 ? 1 - errors.map { $0 * $0 }.reduce(0, +) / total : .nan
                    GridRow {
                        Text(name).gridColumnAlignment(.leading)
                        Text("×\(typical.formatted(.number.precision(.fractionLength(2))))")
                        Text(within.formatted(.percent.precision(.fractionLength(0))))
                        Text(r2.formatted(.number.precision(.fractionLength(2))))
                    }
                    .monospacedDigit()
                }
            }
            Text("Typical error: the median factor between predicted and actual (×2 is off by half or double). R² below zero predicts worse than calling every company average.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func errorsByYear(_ r: Equities_V1_ValuationResponse) -> some View {
        let lines: [(String, KeyPath<Equities_V1_ValuationYear, Double>)] = [
            ("Ohlson's model", \.modelError), ("Industry median", \.industryError),
            ("Market median", \.marketError), ("Book value", \.bookError),
        ]
        return VStack(alignment: .leading, spacing: 8) {
            Text("the typical error at each year-end (factor off)").font(.headline)
            Chart {
                ForEach(lines, id: \.0) { name, path in
                    ForEach(r.years, id: \.epochDay) { y in
                        LineMark(x: .value("Year", Date(timeIntervalSince1970: TimeInterval(y.epochDay) * 86_400)),
                                 y: .value("Factor", exp(y[keyPath: path])))
                            .foregroundStyle(by: .value("Prediction", name))
                        PointMark(x: .value("Year", Date(timeIntervalSince1970: TimeInterval(y.epochDay) * 86_400)),
                                  y: .value("Factor", exp(y[keyPath: path])))
                            .foregroundStyle(by: .value("Prediction", name))
                    }
                }
            }
            .chartYScale(domain: 1...max(2, r.years.flatMap { y in lines.map { exp(y[keyPath: $0.1]) } }.max() ?? 2))
            .frame(height: 260)
            Text("Each December, over the listings with every prediction (\(r.years.last.map { "\($0.listings)" } ?? "–") in the latest).")
                .font(.caption).foregroundStyle(.secondary)
        }
    }
}

private func median(_ v: [Double]) -> Double {
    let s = v.sorted()
    guard !s.isEmpty else { return .nan }
    return s.count % 2 == 1 ? s[s.count / 2] : (s[s.count / 2 - 1] + s[s.count / 2]) / 2
}
